use std::{error::Error, fmt, io};

use ugee_library::GamelistImportError;

/// Erros ao instalar uma proposta de gamelist.
#[derive(Debug)]
pub enum ApplyError {
    Io(io::Error),
    GamelistImport(GamelistImportError),
    MissingSourceSnapshot,
    PlatformMismatch,
    SourceChanged,
    TargetIsNotRegularFile,
    TargetIsSymlink,
    InvalidProposal(String),
    BackupPathIsTarget,
    ReplacementFailed {
        replacement_error: String,
        rollback_error: String,
        recovery_path: String,
    },
}

impl fmt::Display for ApplyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(source) => write!(f, "falha de acesso a arquivo: {source}"),
            Self::GamelistImport(source) => {
                write!(f, "XML da gamelist inválido: {source}")
            }
            Self::MissingSourceSnapshot => write!(
                f,
                "o resumo da proposta não contém o snapshot da gamelist original; gere novamente a proposta na etapa 15"
            ),
            Self::PlatformMismatch => write!(
                f,
                "a plataforma da proposta não corresponde à plataforma do snapshot original"
            ),
            Self::SourceChanged => write!(
                f,
                "a gamelist original foi alterada desde a geração da proposta; aplicação cancelada"
            ),
            Self::TargetIsNotRegularFile => {
                write!(f, "o destino precisa ser um arquivo regular")
            }
            Self::TargetIsSymlink => {
                write!(
                    f,
                    "o destino é um link simbólico; aplicação bloqueada por segurança"
                )
            }
            Self::InvalidProposal(message) => {
                write!(f, "a proposta não corresponde ao resumo JSON: {message}")
            }
            Self::BackupPathIsTarget => {
                write!(
                    f,
                    "o caminho do backup não pode ser o próprio arquivo original"
                )
            }
            Self::ReplacementFailed {
                replacement_error,
                rollback_error,
                recovery_path,
            } => write!(
                f,
                "não foi possível instalar a proposta ({replacement_error}); a restauração também falhou ({rollback_error}). O original foi preservado no caminho de recuperação: {recovery_path}"
            ),
        }
    }
}

impl Error for ApplyError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(source) => Some(source),
            Self::GamelistImport(source) => Some(source),
            _ => None,
        }
    }
}

impl From<io::Error> for ApplyError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<GamelistImportError> for ApplyError {
    fn from(value: GamelistImportError) -> Self {
        Self::GamelistImport(value)
    }
}
