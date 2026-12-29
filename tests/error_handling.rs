use std::{env, fs, io, path::PathBuf};

use assert_cmd::Command;
use dds::{error::DdsError, single, threaded, utils::validate_paths, Dds};

type Controller = fn(Dds) -> Result<(), DdsError>;
const MODES: [(bool, Controller); 2] = [(false, single::controller), (true, threaded::controller)];

struct Files {
    dir: PathBuf,
    input: PathBuf,
    output: PathBuf,
    restore_permissions: Option<fs::Permissions>,
}

impl Files {
    fn new() -> Self {
        let dir = env::temp_dir().join(format!("dds-{}", rand::random::<u64>()));
        fs::create_dir(&dir).unwrap();
        Self {
            input: dir.join("input"),
            output: dir.join("output"),
            dir,
            restore_permissions: None,
        }
    }

    fn config(&self, threaded: bool) -> Dds {
        Dds {
            input: self.input.to_str().unwrap().to_owned(),
            output: self.output.to_str().unwrap().to_owned(),
            threaded,
            generate: None,
        }
    }

    fn cli(&self, threaded: bool) -> Command {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_dds"));
        cmd.arg("-i").arg(&self.input).arg("-o").arg(&self.output);
        if threaded {
            cmd.arg("--threaded");
        }
        cmd
    }

    fn assert_cli_error(&self, threaded: bool, stdin: &str, expected: &str) {
        let result = self.cli(threaded).write_stdin(stdin).assert().code(1);
        // The entire diagnostic must fit on one line, with no panic report.
        let stderr = String::from_utf8_lossy(&result.get_output().stderr);
        assert_eq!(stderr.trim(), expected);
    }
}

impl Drop for Files {
    fn drop(&mut self) {
        if let Some(permissions) = self.restore_permissions.take() {
            let _ = fs::set_permissions(&self.output, permissions);
        }
        let _ = fs::remove_dir_all(&self.dir);
    }
}

#[test]
fn missing_input_is_reported() {
    let files = Files::new();
    fs::write(&files.output, []).unwrap();
    let expected = format!("dds: Input file does not exist: {}", files.input.display());

    assert!(
        matches!(validate_paths(&files.config(false)), Err(DdsError::MissingInput(path)) if path == files.input)
    );
    for (threaded, run) in MODES {
        assert!(
            matches!(run(files.config(threaded)), Err(DdsError::MissingInput(path)) if path == files.input)
        );
        files.assert_cli_error(threaded, "y\n", &expected);
    }
}

#[test]
fn missing_output_is_reported() {
    let files = Files::new();
    fs::write(&files.input, []).unwrap();
    let expected = format!(
        "dds: Output file does not exist: {}",
        files.output.display()
    );

    assert!(
        matches!(validate_paths(&files.config(false)), Err(DdsError::MissingOutput(path)) if path == files.output)
    );
    for (threaded, run) in MODES {
        assert!(
            matches!(run(files.config(threaded)), Err(DdsError::MissingOutput(path)) if path == files.output)
        );
        files.assert_cli_error(threaded, "y\n", &expected);
    }
}

#[test]
fn unwritable_output_reports_open_error_even_if_reader_loses_the_channel() {
    let mut files = Files::new();
    // More differences than the bounded queue can hold force a send failure.
    let size = 5120 * 101;
    fs::write(&files.input, vec![1; size]).unwrap();
    fs::write(&files.output, vec![0; size]).unwrap();

    let mut permissions = fs::metadata(&files.output).unwrap().permissions();
    files.restore_permissions = Some(permissions.clone());
    permissions.set_readonly(true);
    fs::set_permissions(&files.output, permissions).unwrap();

    // Privileged Unix processes can write read-only files. Use a directory instead.
    if fs::OpenOptions::new()
        .write(true)
        .open(&files.output)
        .is_ok()
    {
        files.restore_permissions = None;
        fs::remove_file(&files.output).unwrap();
        fs::create_dir(&files.output).unwrap();
    }

    for (threaded, run) in MODES {
        let err = run(files.config(threaded)).unwrap_err();
        assert!(
            matches!(&err, DdsError::OpenOutput { path, .. } if path == &files.output),
            "{err}"
        );
    }
}

#[test]
fn both_modes_sync_modified_blocks_and_partial_tail() {
    let files = Files::new();
    let input = vec![42; 12_345];
    fs::write(&files.input, &input).unwrap();
    let mut changed = input.clone();
    changed[0] = 1;
    changed[5120] = 2;
    changed[12_344] = 3;

    for (threaded, run) in MODES {
        fs::write(&files.output, &changed).unwrap();
        run(files.config(threaded)).unwrap();
        assert_eq!(fs::read(&files.output).unwrap(), input);

        // An unchanged short tail must ignore bytes left from the prior block.
        files.cli(threaded).write_stdin("y\n").assert().success();
        assert_eq!(fs::read(&files.output).unwrap(), input);
    }
}

#[test]
fn premature_output_eof_is_a_read_error() {
    let files = Files::new();
    fs::write(&files.input, b"more data").unwrap();
    fs::write(&files.output, b"more").unwrap();
    for (threaded, run) in MODES {
        assert!(matches!(
            run(files.config(threaded)),
            Err(DdsError::ReadOutput { path, source })
                if path == files.output && source.kind() == io::ErrorKind::UnexpectedEof
        ));
    }
}

#[test]
fn eof_or_negative_confirmation_leaves_output_untouched() {
    let files = Files::new();
    fs::write(&files.input, b"new").unwrap();
    fs::write(&files.output, b"old").unwrap();
    for reply in ["", "n\n"] {
        files.assert_cli_error(false, reply, "Aborting");
        assert_eq!(fs::read(&files.output).unwrap(), b"old");
    }
}

#[test]
fn invalid_utf8_confirmation_is_a_clean_read_error() {
    let files = Files::new();
    fs::write(&files.input, b"new").unwrap();
    fs::write(&files.output, b"old").unwrap();

    let result = files
        .cli(false)
        .write_stdin(vec![0xff, b'\n'])
        .assert()
        .code(1);
    let stderr = String::from_utf8_lossy(&result.get_output().stderr);
    assert!(
        stderr.starts_with("dds: Cannot read confirmation: "),
        "{stderr}"
    );
    assert_eq!(stderr.lines().count(), 1);
    assert_eq!(fs::read(&files.output).unwrap(), b"old");
}
