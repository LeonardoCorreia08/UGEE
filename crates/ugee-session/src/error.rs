use std::{error::Error, fmt, io};

#[derive(Debug)]
pub enum SessionError {
    UnknownSession {
        id: u64,
    },
    SessionIdExhausted,
    SessionStillRunning {
        id: u64,
    },
    Process {
        operation: &'static str,
        source: io::Error,
    },
}

impl fmt::Display for SessionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownSession { id } => {
                write!(f, "a sessão {id} não existe")
            }
            Self::SessionIdExhausted => {
                write!(f, "não há mais identificadores de sessão disponíveis")
            }
            Self::SessionStillRunning { id } => {
                write!(f, "a sessão {id} ainda está em execução")
            }
            Self::Process { operation, source } => {
                write!(f, "falha ao {operation} o processo da sessão: {source}")
            }
        }
    }
}

impl Error for SessionError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::Process { source, .. } => Some(source),
            _ => None,
        }
    }
}
