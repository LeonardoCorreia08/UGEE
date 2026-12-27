use std::{error::Error, fmt};

/// Erros reportados pelo motor gráfico do UGEE.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RendererError {
    AdapterUnavailable { reason: String },
    DeviceCreationFailed { reason: String },
    SurfaceCreationFailed { reason: String },
    SurfaceUnsupported { reason: String },
    SurfaceAcquireFailed { reason: String },
    InvalidFrame { reason: String },
    InvalidRenderTarget { reason: String },
    InvalidConfiguration { reason: String },
}

impl fmt::Display for RendererError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::AdapterUnavailable { reason } => {
                write!(f, "adaptador gráfico indisponível: {reason}")
            }
            Self::DeviceCreationFailed { reason } => {
                write!(f, "falha ao criar Device/Queue: {reason}")
            }
            Self::SurfaceCreationFailed { reason } => {
                write!(f, "falha ao criar superfície de apresentação: {reason}")
            }
            Self::SurfaceUnsupported { reason } => write!(f, "superfície não suportada: {reason}"),
            Self::SurfaceAcquireFailed { reason } => {
                write!(f, "falha ao adquirir frame da superfície: {reason}")
            }
            Self::InvalidFrame { reason } => write!(f, "frame inválido: {reason}"),
            Self::InvalidRenderTarget { reason } => write!(f, "render target inválido: {reason}"),
            Self::InvalidConfiguration { reason } => {
                write!(f, "configuração gráfica inválida: {reason}")
            }
        }
    }
}

impl Error for RendererError {}
