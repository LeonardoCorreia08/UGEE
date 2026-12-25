use serde::Serialize;
use sha2::{Digest, Sha256};
use thiserror::Error;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
pub enum Endianness { Little, Big, Unknown }

#[derive(Debug, Clone, Serialize)]
pub struct BinaryInfo {
    pub size_bytes: usize,
    pub sha256: String,
    pub format: String,
    pub endianness: Endianness,
}

#[derive(Debug, Error)]
pub enum InspectionError {
    #[error("arquivo vazio: não há dados para inspecionar")]
    EmptyInput,
}

pub fn inspect_bytes(data: &[u8]) -> Result<BinaryInfo, InspectionError> {
    if data.is_empty() { return Err(InspectionError::EmptyInput); }
    let digest = Sha256::digest(data);
    let sha256 = digest.iter().map(|b| format!("{b:02x}")).collect();
    Ok(BinaryInfo {
        size_bytes: data.len(),
        sha256,
        format: crate::formats::detect_format(data).to_string(),
        endianness: crate::architecture::detect_endianness(data),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_empty_input() {
        assert!(matches!(inspect_bytes(&[]), Err(InspectionError::EmptyInput)));
    }
    #[test]
    fn reports_size_and_hash() {
        let info = inspect_bytes(b"UGEE").unwrap();
        assert_eq!(info.size_bytes, 4);
        assert_eq!(info.sha256.len(), 64);
    }
}
