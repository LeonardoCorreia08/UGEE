use std::{error::Error, fmt, io};

#[derive(Debug)]
pub enum SettingsImportError {
    Io(io::Error),
    Xml(roxmltree::Error),
    UnexpectedRoot {
        actual: String,
    },
    MissingAttribute {
        entry_index: usize,
        element: String,
        attribute: &'static str,
    },
    InvalidBoolean {
        entry_index: usize,
    },
    InvalidInteger {
        entry_index: usize,
    },
    UnsupportedElement {
        entry_index: usize,
        element: String,
    },
}

impl fmt::Display for SettingsImportError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "falha ao ler arquivo de configurações: {error}"),
            Self::Xml(error) => write!(f, "XML de configurações inválido: {error}"),
            Self::UnexpectedRoot { actual } => {
                write!(
                    f,
                    "raiz XML inesperada: esperado <config>, recebido <{actual}>"
                )
            }
            Self::MissingAttribute {
                entry_index,
                element,
                attribute,
            } => write!(
                f,
                "atributo obrigatório '{attribute}' ausente em <{element}> na entrada #{entry_index}"
            ),
            Self::InvalidBoolean { entry_index } => {
                write!(f, "valor booleano inválido na entrada #{entry_index}")
            }
            Self::InvalidInteger { entry_index } => {
                write!(f, "valor inteiro inválido na entrada #{entry_index}")
            }
            Self::UnsupportedElement {
                entry_index,
                element,
            } => write!(
                f,
                "tipo de configuração <{element}> não suportado na entrada #{entry_index}"
            ),
        }
    }
}

impl Error for SettingsImportError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Xml(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for SettingsImportError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<roxmltree::Error> for SettingsImportError {
    fn from(value: roxmltree::Error) -> Self {
        Self::Xml(value)
    }
}
