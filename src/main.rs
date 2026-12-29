#![cfg_attr(not(test), deny(clippy::unwrap_used))]

use std::{
    io::{self, Write},
    process::ExitCode,
};

use clap::{CommandFactory, Parser};
use dds::{error::DdsError, print_completions, single, threaded, utils::validate_paths, Dds};
use human_panic::setup_panic;

fn main() -> ExitCode {
    setup_panic!();

    match run() {
        Ok(code) => code,
        Err(err) => {
            let _ = writeln!(io::stderr(), "dds: {err}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<ExitCode, DdsError> {
    let opt = Dds::parse();

    if let Some(shell) = opt.generate {
        let mut cmd = Dds::command();
        print_completions(shell, &mut cmd).map_err(DdsError::TerminalOutput)?;
        return Ok(ExitCode::SUCCESS);
    }

    validate_paths(&opt)?;
    writeln!(
        io::stdout(),
        "Are you sure you want to overwrite {}? (y/n)",
        opt.output
    )
    .map_err(DdsError::TerminalOutput)?;
    let mut input = String::new();
    let bytes = io::stdin()
        .read_line(&mut input)
        .map_err(DdsError::ReadConfirmation)?;
    if bytes == 0 || input.trim() != "y" {
        writeln!(io::stderr(), "Aborting").map_err(DdsError::TerminalOutput)?;
        return Ok(ExitCode::FAILURE);
    }

    if opt.threaded {
        threaded::controller(opt)?;
    } else {
        single::controller(opt)?;
    }
    Ok(ExitCode::SUCCESS)
}
