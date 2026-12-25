use std::{error::Error, fmt};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MediaResolveError {
    EmptyPath,
    HomeDirectoryUnavailable { original_path: String },
}

impl fmt::Display for MediaResolveError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyPath => write!(f, "referência de mídia vazia"),
            Self::HomeDirectoryUnavailable { original_path } => write!(
                f,
                "não foi possível resolver '{original_path}': diretório HOME não informado"
            ),
        }
    }
}

impl Error for MediaResolveError {}
