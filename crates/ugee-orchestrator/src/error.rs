use std::{error::Error, fmt};

use ugee_launch::LaunchPlanError;
use ugee_runtime::RuntimeError;
use ugee_session::SessionError;

/// Erros da camada de coordenação da aplicação.
#[derive(Debug)]
pub enum CoordinatorError {
    PlatformNotFound {
        platform_key: String,
    },
    GameCatalogPlatformMismatch {
        catalog_platform_id: String,
        selected_platform_id: String,
    },
    GameEntryIndexOutOfRange {
        index: usize,
        entries: usize,
    },
    LaunchPlan(LaunchPlanError),
    Runtime(RuntimeError),
    Session(SessionError),
}

impl fmt::Display for CoordinatorError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PlatformNotFound { platform_key } => {
                write!(
                    f,
                    "a plataforma '{platform_key}' não foi encontrada no catálogo"
                )
            }
            Self::GameCatalogPlatformMismatch {
                catalog_platform_id,
                selected_platform_id,
            } => write!(
                f,
                "a gamelist pertence à plataforma '{catalog_platform_id}', mas foi selecionada '{selected_platform_id}'"
            ),
            Self::GameEntryIndexOutOfRange { index, entries } => write!(
                f,
                "o índice da entrada {index} está fora do catálogo, que possui {entries} entradas"
            ),
            Self::LaunchPlan(source) => write!(f, "não foi possível criar o plano: {source}"),
            Self::Runtime(source) => write!(f, "não foi possível preparar o lançamento: {source}"),
            Self::Session(source) => write!(f, "falha no gerenciamento da sessão: {source}"),
        }
    }
}

impl Error for CoordinatorError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::LaunchPlan(source) => Some(source),
            Self::Runtime(source) => Some(source),
            Self::Session(source) => Some(source),
            _ => None,
        }
    }
}

impl From<LaunchPlanError> for CoordinatorError {
    fn from(value: LaunchPlanError) -> Self {
        Self::LaunchPlan(value)
    }
}

impl From<RuntimeError> for CoordinatorError {
    fn from(value: RuntimeError) -> Self {
        Self::Runtime(value)
    }
}

impl From<SessionError> for CoordinatorError {
    fn from(value: SessionError) -> Self {
        Self::Session(value)
    }
}
