use std::{error::Error, fmt};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuntimeError {
    EmptyCommandTemplate,
    EmptyProgram,
    UnclosedQuote,
    UnresolvedPlaceholder { placeholder: String },
    ConflictingBinding { placeholder: String },
    RuntimeBindingOverride { placeholder: String },
}

impl fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyCommandTemplate => write!(f, "o template de comando está vazio"),
            Self::EmptyProgram => write!(f, "o template não definiu um executável"),
            Self::UnclosedQuote => write!(f, "o template contém aspas não fechadas"),
            Self::UnresolvedPlaceholder { placeholder } => write!(
                f,
                "o placeholder {placeholder} não possui valor; informe-o explicitamente"
            ),
            Self::ConflictingBinding { placeholder } => write!(
                f,
                "o plano contém valores conflitantes para {placeholder}"
            ),
            Self::RuntimeBindingOverride { placeholder } => write!(
                f,
                "o valor de {placeholder} já foi definido pelo plano e não pode ser sobrescrito"
            ),
        }
    }
}

impl Error for RuntimeError {}
