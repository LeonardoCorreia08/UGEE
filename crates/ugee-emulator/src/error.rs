use std::{error::Error, fmt};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EmulatorProfileError {
    Io(String),
    Json(String),
    UnsupportedSchemaVersion {
        found: u32,
        supported: u32,
    },
    EmptyProfileId {
        index: usize,
    },
    DuplicateProfileId {
        id: String,
    },
    EmptyDisplayName {
        id: String,
    },
    EmptyCommandTemplate {
        id: String,
    },
    EmptyRestrictionValue {
        profile_id: String,
    },
    DuplicateRestrictionValue {
        profile_id: String,
        value: String,
    },
    ProfileNotFound {
        id: String,
    },
    EmulatorNotBoundToPlatform {
        platform_id: String,
        emulator_id: String,
    },
    CoreRequired {
        emulator_id: String,
    },
    CoreUnexpected {
        emulator_id: String,
        core_id: String,
    },
    CoreNotBoundToEmulator {
        emulator_id: String,
        core_id: String,
    },
    PlatformNotSupported {
        profile_id: String,
        platform_id: String,
    },
    CoreNotSupported {
        profile_id: String,
        core_id: String,
    },
}

impl fmt::Display for EmulatorProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(message) => write!(f, "falha ao ler perfis de emuladores: {message}"),
            Self::Json(message) => write!(f, "JSON de perfis de emuladores inválido: {message}"),
            Self::UnsupportedSchemaVersion { found, supported } => write!(
                f,
                "versão de esquema {found} não suportada (versão atual: {supported})"
            ),
            Self::EmptyProfileId { index } => {
                write!(f, "perfil na posição {index} sem identificador")
            }
            Self::DuplicateProfileId { id } => write!(f, "identificador de perfil duplicado: {id}"),
            Self::EmptyDisplayName { id } => write!(f, "perfil {id} sem nome de exibição"),
            Self::EmptyCommandTemplate { id } => {
                write!(f, "perfil {id} possui template de comando vazio")
            }
            Self::EmptyRestrictionValue { profile_id } => {
                write!(f, "perfil {profile_id} possui restrição vazia")
            }
            Self::DuplicateRestrictionValue { profile_id, value } => {
                write!(f, "perfil {profile_id} repete a restrição {value}")
            }
            Self::ProfileNotFound { id } => write!(f, "perfil de emulador não encontrado: {id}"),
            Self::EmulatorNotBoundToPlatform {
                platform_id,
                emulator_id,
            } => write!(
                f,
                "emulador {emulator_id} não está associado à plataforma {platform_id}"
            ),
            Self::CoreRequired { emulator_id } => {
                write!(f, "o emulador {emulator_id} exige um núcleo")
            }
            Self::CoreUnexpected {
                emulator_id,
                core_id,
            } => write!(
                f,
                "o emulador {emulator_id} não utiliza núcleo, mas recebeu {core_id}"
            ),
            Self::CoreNotBoundToEmulator {
                emulator_id,
                core_id,
            } => write!(
                f,
                "o núcleo {core_id} não está associado ao emulador {emulator_id}"
            ),
            Self::PlatformNotSupported {
                profile_id,
                platform_id,
            } => write!(
                f,
                "o perfil {profile_id} não oferece suporte à plataforma {platform_id}"
            ),
            Self::CoreNotSupported {
                profile_id,
                core_id,
            } => write!(
                f,
                "o perfil {profile_id} não oferece suporte ao núcleo {core_id}"
            ),
        }
    }
}

impl Error for EmulatorProfileError {}
