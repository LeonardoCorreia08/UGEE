use std::{error::Error, fmt, io, path::PathBuf};

#[derive(Debug)]
pub enum BinaryInspectError {
    Io { path: PathBuf, source: io::Error },
    NotRegularFile { path: PathBuf },
}

impl fmt::Display for BinaryInspectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(
                    f,
                    "não foi possível inspecionar '{}': {source}",
                    path.display()
                )
            }
            Self::NotRegularFile { path } => {
                write!(f, "'{}' não é um arquivo regular", path.display())
            }
        }
    }
}

impl Error for BinaryInspectError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::NotRegularFile { .. } => None,
        }
    }
}
