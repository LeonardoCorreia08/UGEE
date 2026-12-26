use std::{error::Error, fmt};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InputProfileError {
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
    DeadzoneOutOfRange {
        id: String,
        value: u8,
    },
    NoBindings {
        id: String,
    },
    InvalidPlatformRestriction {
        profile_id: String,
        platform_id: String,
    },
    EmptyDeviceMatcher {
        id: String,
    },
    DuplicateLogicalControl {
        id: String,
        control: String,
    },
    DuplicatePhysicalSource {
        id: String,
        source: String,
    },
}

impl fmt::Display for InputProfileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(message) => write!(f, "falha ao ler perfis de controle: {message}"),
            Self::Json(message) => write!(f, "JSON de perfis de controle inválido: {message}"),
            Self::UnsupportedSchemaVersion { found, supported } => write!(
                f,
                "versão de esquema {found} não suportada (versão atual: {supported})"
            ),
            Self::EmptyProfileId { index } => {
                write!(f, "perfil na posição {index} sem identificador")
            }
            Self::DuplicateProfileId { id } => write!(f, "identificador de perfil duplicado: {id}"),
            Self::EmptyDisplayName { id } => write!(f, "perfil {id} sem nome de exibição"),
            Self::DeadzoneOutOfRange { id, value } => write!(
                f,
                "zona morta inválida ({value}%) no perfil {id}; faixa permitida: 0 a 50%"
            ),
            Self::NoBindings { id } => write!(f, "perfil {id} não possui mapeamentos"),
            Self::InvalidPlatformRestriction {
                profile_id,
                platform_id,
            } => write!(
                f,
                "restrição de plataforma inválida ({platform_id}) no perfil {profile_id}"
            ),
            Self::EmptyDeviceMatcher { id } => write!(
                f,
                "perfil {id} possui critério de identificação de dispositivo vazio"
            ),
            Self::DuplicateLogicalControl { id, control } => {
                write!(f, "controle lógico {control} repetido no perfil {id}")
            }
            Self::DuplicatePhysicalSource { id, source } => {
                write!(f, "entrada física {source} repetida no perfil {id}")
            }
        }
    }
}

impl Error for InputProfileError {}
