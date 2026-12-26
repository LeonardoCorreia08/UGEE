use std::{error::Error, fmt, io, path::PathBuf};

#[derive(Debug)]
pub enum RecompilerError {
    Io { path: PathBuf, source: io::Error },
    InvalidFormat(String),
    Unsupported(String),
    InvalidInstruction { address: u64, reason: String },
    InvalidConfiguration(String),
    Relocation(String),
    NativeExecution(String),
}

impl fmt::Display for RecompilerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, source } => {
                write!(f, "falha de E/S em '{}': {source}", path.display())
            }
            Self::InvalidFormat(message) => write!(f, "formato inválido: {message}"),
            Self::Unsupported(message) => write!(f, "operação não suportada: {message}"),
            Self::InvalidInstruction { address, reason } => {
                write!(f, "instrução inválida em 0x{address:X}: {reason}")
            }
            Self::InvalidConfiguration(message) => write!(f, "configuração inválida: {message}"),
            Self::Relocation(message) => write!(f, "falha de relocação: {message}"),
            Self::NativeExecution(message) => write!(f, "falha na execução nativa: {message}"),
        }
    }
}
impl Error for RecompilerError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io { source, .. } => Some(source),
            _ => None,
        }
    }
}
impl From<io::Error> for RecompilerError {
    fn from(source: io::Error) -> Self {
        Self::Io {
            path: PathBuf::new(),
            source,
        }
    }
}
pub(crate) fn io_at(path: &std::path::Path, source: io::Error) -> RecompilerError {
    RecompilerError::Io {
        path: path.to_path_buf(),
        source,
    }
}
