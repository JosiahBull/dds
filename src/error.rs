use std::{error::Error, fmt, io, path::PathBuf};

use indicatif::style::TemplateError;

#[derive(Debug)]
pub enum DdsError {
    MissingInput(PathBuf),
    MissingOutput(PathBuf),
    OpenInput {
        path: PathBuf,
        source: io::Error,
    },
    OpenOutput {
        path: PathBuf,
        source: io::Error,
    },
    Metadata {
        path: PathBuf,
        source: io::Error,
    },
    ReadInput {
        path: PathBuf,
        source: io::Error,
    },
    ReadOutput {
        path: PathBuf,
        source: io::Error,
    },
    WriteOutput {
        path: PathBuf,
        source: io::Error,
    },
    ProgressTemplate(TemplateError),
    TerminalOutput(io::Error),
    ReadConfirmation(io::Error),
    ThreadSpawn {
        worker: &'static str,
        source: io::Error,
    },
    ThreadPanicked {
        worker: &'static str,
    },
    ChannelClosed,
}

impl fmt::Display for DdsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingInput(path) => write!(f, "Input file does not exist: {}", path.display()),
            Self::MissingOutput(path) => {
                write!(f, "Output file does not exist: {}", path.display())
            }
            Self::OpenInput { path, source } => {
                write!(f, "Cannot open input file {}: {source}", path.display())
            }
            Self::OpenOutput { path, source } => {
                write!(f, "Cannot open output file {}: {source}", path.display())
            }
            Self::Metadata { path, source } => {
                write!(f, "Cannot read metadata for {}: {source}", path.display())
            }
            Self::ReadInput { path, source } => {
                write!(f, "Cannot read input file {}: {source}", path.display())
            }
            Self::ReadOutput { path, source } if source.kind() == io::ErrorKind::UnexpectedEof => {
                write!(
                    f,
                    "Output file {} is shorter than the input",
                    path.display()
                )
            }
            Self::ReadOutput { path, source } => {
                write!(f, "Cannot read output file {}: {source}", path.display())
            }
            Self::WriteOutput { path, source } => {
                write!(
                    f,
                    "Cannot write to output file {}: {source}",
                    path.display()
                )
            }
            Self::ProgressTemplate(source) => write!(f, "Invalid progress bar template: {source}"),
            Self::TerminalOutput(source) => write!(f, "Cannot write to terminal: {source}"),
            Self::ReadConfirmation(source) => write!(f, "Cannot read confirmation: {source}"),
            Self::ThreadSpawn { worker, source } => {
                write!(f, "Cannot start {worker} thread: {source}")
            }
            Self::ThreadPanicked { worker } => write!(f, "The {worker} thread panicked"),
            Self::ChannelClosed => write!(f, "Writer stopped before all blocks could be queued"),
        }
    }
}

impl Error for DdsError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::OpenInput { source, .. }
            | Self::OpenOutput { source, .. }
            | Self::Metadata { source, .. }
            | Self::ReadInput { source, .. }
            | Self::ReadOutput { source, .. }
            | Self::WriteOutput { source, .. }
            | Self::TerminalOutput(source)
            | Self::ReadConfirmation(source)
            | Self::ThreadSpawn { source, .. } => Some(source),
            Self::ProgressTemplate(source) => Some(source),
            Self::MissingInput(_)
            | Self::MissingOutput(_)
            | Self::ThreadPanicked { .. }
            | Self::ChannelClosed => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::WriteJob;

    #[test]
    fn write_error_keeps_path_and_io_cause() {
        let job = WriteJob::break_into_blocks(vec![1, 2], &[0, 0], 2, 0, 2);
        // A fixed-size slice cannot grow to accommodate the full block.
        let mut storage = [0u8; 1];
        let mut output = io::Cursor::new(&mut storage[..]);
        let err = job.write_output(&mut output, "device.img").unwrap_err();
        assert!(matches!(err, DdsError::WriteOutput { .. }));
        assert!(err.to_string().contains("device.img"));
        let cause = err.source().unwrap().downcast_ref::<io::Error>().unwrap();
        assert_eq!(cause.kind(), io::ErrorKind::WriteZero);
    }
}
