use std::{error::Error, fmt, io};

#[derive(Debug)]
pub enum AiError {
    Io(io::Error),
    Json(serde_json::Error),
    WorkerUnavailable(String),
    WorkerDisconnected,
    WorkerReported(String),
    Protocol(String),
    InvalidFrame(String),
    InvalidConfiguration(String),
}

impl fmt::Display for AiError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(f, "erro de I/O do serviço de IA: {error}"),
            Self::Json(error) => write!(f, "mensagem JSON inválida no serviço de IA: {error}"),
            Self::WorkerUnavailable(reason) => write!(f, "runtime Python indisponível: {reason}"),
            Self::WorkerDisconnected => write!(
                f,
                "o processo Python encerrou a comunicação inesperadamente"
            ),
            Self::WorkerReported(reason) => {
                write!(f, "o serviço de IA informou uma falha: {reason}")
            }
            Self::Protocol(reason) => write!(f, "erro no protocolo Rust/Python: {reason}"),
            Self::InvalidFrame(reason) => {
                write!(f, "frame inválido para processamento de IA: {reason}")
            }
            Self::InvalidConfiguration(reason) => {
                write!(f, "configuração de IA inválida: {reason}")
            }
        }
    }
}

impl Error for AiError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Io(error) => Some(error),
            Self::Json(error) => Some(error),
            _ => None,
        }
    }
}

impl From<io::Error> for AiError {
    fn from(value: io::Error) -> Self {
        Self::Io(value)
    }
}

impl From<serde_json::Error> for AiError {
    fn from(value: serde_json::Error) -> Self {
        Self::Json(value)
    }
}
