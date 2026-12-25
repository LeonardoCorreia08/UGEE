use std::{error::Error, fmt};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReconcileError {
    PlatformMismatch {
        existing_platform: String,
        scanned_platform: String,
    },
}

impl fmt::Display for ReconcileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PlatformMismatch {
                existing_platform,
                scanned_platform,
            } => write!(
                f,
                "os catálogos pertencem a plataformas diferentes: gamelist='{existing_platform}', scanner='{scanned_platform}'"
            ),
        }
    }
}

impl Error for ReconcileError {}
