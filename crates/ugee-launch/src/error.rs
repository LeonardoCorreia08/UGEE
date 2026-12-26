use std::{error::Error, fmt};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LaunchPlanError {
    FolderCannotBeLaunched {
        path: String,
    },
    EmulatorNotFound {
        platform_id: String,
        emulator_id: String,
    },
    CoreRequired {
        emulator_id: String,
    },
    CoreNotSupported {
        emulator_id: String,
        core_id: String,
    },
    CoreUnexpected {
        emulator_id: String,
        core_id: String,
    },
    EmptyCommandTemplate,
}

impl fmt::Display for LaunchPlanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::FolderCannotBeLaunched { path } => {
                write!(f, "a entrada '{path}' é uma pasta, não um jogo")
            }
            Self::EmulatorNotFound {
                platform_id,
                emulator_id,
            } => write!(
                f,
                "o emulador '{emulator_id}' não está associado à plataforma '{platform_id}'"
            ),
            Self::CoreRequired { emulator_id } => {
                write!(f, "o emulador '{emulator_id}' exige a seleção de um núcleo")
            }
            Self::CoreNotSupported {
                emulator_id,
                core_id,
            } => write!(
                f,
                "o núcleo '{core_id}' não está associado ao emulador '{emulator_id}'"
            ),
            Self::CoreUnexpected {
                emulator_id,
                core_id,
            } => write!(
                f,
                "o emulador '{emulator_id}' não declara núcleos; não é possível associar '{core_id}'"
            ),
            Self::EmptyCommandTemplate => {
                write!(f, "o comando de inicialização está vazio")
            }
        }
    }
}

impl Error for LaunchPlanError {}
