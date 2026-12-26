use std::{error::Error, fmt, io};

#[derive(Debug)]
pub enum PlatformImportError {
    Io(io::Error),
    Xml(roxmltree::Error),
    UnexpectedRoot {
        actual: String,
    },
    MissingRequiredField {
        system_index: usize,
        field: &'static str,
    },
    MissingEmulatorName {
        system_index: usize,
        emulator_index: usize,
    },
}

impl fmt::Display for PlatformImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "falha ao ler arquivo: {error}"),
            Self::Xml(error) => write!(f, "XML inválido: {error}"),
            Self::UnexpectedRoot { actual } => {
                write!(
                    f,
                    "raiz XML inesperada: esperado <systemList>, recebido <{actual}>"
                )
            }
            Self::MissingRequiredField {
                system_index,
                field,
            } => write!(
                f,
                "campo obrigatório <{field}> ausente no registro de sistema #{system_index}"
            ),
            Self::MissingEmulatorName {
                system_index,
                emulator_index,
            } => write!(
                f,
                "atributo name ausente no emulador #{emulator_index} do sistema #{system_index}"
            ),
        }
    }
}

impl Error for PlatformImportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Xml(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for PlatformImportError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<roxmltree::Error> for PlatformImportError {
    fn from(value: roxmltree::Error) -> Self {
        Self::Xml(value)
    }
}
