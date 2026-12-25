#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackageManifest { pub format_version: u32, pub target: String, pub entry_point: u64 }
