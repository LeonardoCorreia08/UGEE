mod error;
mod model;
mod scanner;

pub use error::ScanError;
pub use model::{ScanDiagnostic, ScanDiagnosticKind, ScanOptions, ScanResult, ScanStats};
pub use scanner::scan_platform;
