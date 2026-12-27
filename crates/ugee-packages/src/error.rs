use std::{error::Error, fmt, io};

#[derive(Debug)]
pub enum PackageError {
    Io(io::Error),
    Json(serde_json::Error),
    InvalidManifest(String),
    InvalidArchive(String),
    IntegrityMismatch {
        path: String,
        expected: String,
        actual: String,
    },
    MissingDependency {
        package_id: String,
        minimum_version: Option<String>,
    },
    PackageNotInstalled {
        package_id: String,
        version: String,
    },
    AlreadyInstalled {
        package_id: String,
        version: String,
    },
    ActivePackage {
        package_id: String,
        version: String,
    },
    ProfileNotFound(String),
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "erro de I/O: {error}"),
            Self::Json(error) => write!(f, "JSON inválido: {error}"),
            Self::InvalidManifest(message) => write!(f, "manifesto inválido: {message}"),
            Self::InvalidArchive(message) => write!(f, "pacote HD inválido: {message}"),
            Self::IntegrityMismatch {
                path,
                expected,
                actual,
            } => write!(
                f,
                "integridade divergente em {path}: esperado {expected}, encontrado {actual}"
            ),
            Self::MissingDependency {
                package_id,
                minimum_version,
            } => {
                if let Some(version) = minimum_version {
                    write!(
                        f,
                        "dependência ausente ou incompatível: {package_id} >= {version}"
                    )
                } else {
                    write!(f, "dependência ausente: {package_id}")
                }
            }
            Self::PackageNotInstalled {
                package_id,
                version,
            } => {
                write!(f, "pacote não instalado: {package_id}@{version}")
            }
            Self::AlreadyInstalled {
                package_id,
                version,
            } => {
                write!(f, "pacote já instalado: {package_id}@{version}")
            }
            Self::ActivePackage {
                package_id,
                version,
            } => {
                write!(
                    f,
                    "não é possível remover pacote ativo: {package_id}@{version}"
                )
            }
            Self::ProfileNotFound(key) => write!(f, "perfil não encontrado: {key}"),
        }
    }
}

impl Error for PackageError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for PackageError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<serde_json::Error> for PackageError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}
