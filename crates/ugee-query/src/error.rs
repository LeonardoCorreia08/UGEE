use std::{error::Error, fmt};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum QueryError {
    IndexCatalogMismatch,
}

impl fmt::Display for QueryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::IndexCatalogMismatch => write!(
                f,
                "o índice da biblioteca não corresponde ao catálogo atual; reconstrua o índice"
            ),
        }
    }
}

impl Error for QueryError {}
