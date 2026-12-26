use std::{error::Error, fmt, io};

#[derive(Debug)]
pub enum GamelistImportError {
    Io(io::Error),
    Xml(roxmltree::Error),
    UnexpectedRoot {
        actual: String,
    },
    MissingPath {
        entry_index: usize,
        entry_kind: String,
    },
    InvalidBoolean {
        entry_index: usize,
        field: String,
        value: String,
    },
}

impl fmt::Display for GamelistImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "falha ao ler gamelist.xml: {error}"),
            Self::Xml(error) => write!(f, "gamelist.xml inválido: {error}"),
            Self::UnexpectedRoot { actual } => {
                write!(
                    f,
                    "raiz XML inesperada: esperado <gameList>, recebido <{actual}>"
                )
            }
            Self::MissingPath {
                entry_index,
                entry_kind,
            } => write!(
                f,
                "elemento <{entry_kind}> sem <path> na entrada #{entry_index}"
            ),
            Self::InvalidBoolean {
                entry_index,
                field,
                value,
            } => write!(
                f,
                "valor booleano inválido em <{field}> na entrada #{entry_index}: {value}"
            ),
        }
    }
}

impl Error for GamelistImportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Xml(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for GamelistImportError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<roxmltree::Error> for GamelistImportError {
    fn from(value: roxmltree::Error) -> Self {
        Self::Xml(value)
    }
}
