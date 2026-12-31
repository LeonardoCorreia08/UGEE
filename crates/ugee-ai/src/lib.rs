//! Integração assíncrona de IA gráfica para o UGEE.
//!
//! O serviço Python/PyTorch é executado em processo separado do loop de renderização.
//! Os frames entram e saem como RGBA8 e podem ser enviados diretamente ao `ugee-renderer`.

mod age;
mod error;
mod protocol;
mod runtime;
mod visual_profiles;

pub use age::{AgeResult, AgeSession, SoftwarePixelFormat, decode_software_frame};
pub use error::AiError;
pub use protocol::{AiRequest, FrameOperation};
pub use runtime::{AiFrameJob, AiJob, AiRuntime, AiRuntimeConfig};
pub use visual_profiles::AiVisualProfileResult;

pub const UGEE_AI_BLOCK: &str = "6";
pub const UGEE_AI_VERSION: &str = env!("CARGO_PKG_VERSION");
