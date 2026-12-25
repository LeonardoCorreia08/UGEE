#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetArch { X86_64, Aarch64 }

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CodeArtifact { pub target: TargetArch, pub bytes: Vec<u8> }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CodegenError { BackendNotImplemented }
