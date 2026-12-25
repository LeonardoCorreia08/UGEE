use std::{error::Error, fmt};

use ugee_reconcile::ReconcileError;

/// Erros ao criar uma proposta de atualização da gamelist.
#[derive(Debug, PartialEq, Eq)]
pub enum GamelistDraftError {
    Reconcile(ReconcileError),
    PlanDoesNotMatchCatalogs,
    Conflicts { count: usize },
}

impl fmt::Display for GamelistDraftError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Reconcile(source) => {
                write!(f, "não foi possível validar a reconciliação: {source}")
            }
            Self::PlanDoesNotMatchCatalogs => write!(
                f,
                "o plano de reconciliação não corresponde aos catálogos recebidos"
            ),
            Self::Conflicts { count } => write!(
                f,
                "a proposta foi bloqueada: existem {count} conflito(s) de caminho"
            ),
        }
    }
}

impl Error for GamelistDraftError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Reconcile(source) => Some(source),
            _ => None,
        }
    }
}

impl From<ReconcileError> for GamelistDraftError {
    fn from(value: ReconcileError) -> Self {
        Self::Reconcile(value)
    }
}
