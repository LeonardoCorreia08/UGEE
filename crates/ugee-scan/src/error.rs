use std::{error::Error, fmt, io, path::PathBuf};

#[derive(Debug)]
pub enum ScanError {
    Io {
        operation: &'static str,
        path: PathBuf,
        source: io::Error,
    },
    RootIsNotDirectory {
        path: PathBuf,
    },
}

impl fmt::Display for ScanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io {
                operation,
                path,
                source,
            } => write!(
                f,
                "não foi possível {operation} '{}': {source}",
                path.display()
            ),
            Self::RootIsNotDirectory { path } => write!(
                f,
                "o caminho raiz da biblioteca não é um diretório: '{}'",
                path.display()
            ),
        }
    }
}

impl Error for ScanError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::RootIsNotDirectory { .. } => None,
        }
    }
}
