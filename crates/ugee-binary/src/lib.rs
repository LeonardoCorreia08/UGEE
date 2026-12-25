mod error;
mod identify;
mod inspect;
mod model;

pub use error::BinaryInspectError;
pub use identify::identify_bytes;
pub use inspect::BinaryInspector;
pub use model::{
    BinaryFamily, BinaryFormat, BinaryIdentification, BinaryInspectionReport,
    CpuArchitecture, DetectionConfidence, DetectionEvidence, DetectionMethod,
    Endianness,
};
