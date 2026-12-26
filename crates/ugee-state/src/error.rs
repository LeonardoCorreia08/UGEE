use std::{error::Error, fmt, io};

#[derive(Debug)]
pub enum StateStoreError {
    Io {
        operation: &'static str,
        source: io::Error,
    },
    Serialization(serde_json::Error),
    UnsupportedSchema {
        found: u32,
        supported: u32,
    },
    InvalidGameIdentity,
    InvalidPlatformKey,
}

impl fmt::Display for StateStoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { operation, source } => {
                write!(f, "falha ao {operation} o estado do UGEE: {source}")
            }
            Self::Serialization(source) => {
                write!(f, "arquivo de estado inválido: {source}")
            }
            Self::UnsupportedSchema { found, supported } => write!(
                f,
                "versão de estado {found} não suportada; versão atual: {supported}"
            ),
            Self::InvalidGameIdentity => {
                write!(
                    f,
                    "a identidade do jogo exige plataforma e caminho não vazios"
                )
            }
            Self::InvalidPlatformKey => {
                write!(f, "a chave da plataforma não pode ser vazia")
            }
        }
    }
}

impl Error for StateStoreError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            Self::Serialization(source) => Some(source),
            Self::UnsupportedSchema { .. }
            | Self::InvalidGameIdentity
            | Self::InvalidPlatformKey => None,
        }
    }
}

impl From<serde_json::Error> for StateStoreError {
    fn from(value: serde_json::Error) -> Self {
        Self::Serialization(value)
    }
}

pub(crate) fn io_error(operation: &'static str, source: io::Error) -> StateStoreError {
    StateStoreError::Io { operation, source }
}
