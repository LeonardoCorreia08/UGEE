use crate::{BinaryInspectError, BinaryInspectionReport, identify_bytes};
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File},
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const HEADER_SAMPLE_BYTES: usize = 0x40_FFC0 + 0x40 + 512;
const HASH_BUFFER_BYTES: usize = 1024 * 1024;

/// Inspeção binária somente de leitura.
///
/// Apenas uma pequena amostra inicial é mantida em memória; o SHA-256 é
/// calculado em fluxo, permitindo analisar arquivos grandes sem carregá-los
/// integralmente na RAM.
pub struct BinaryInspector;

impl BinaryInspector {
    pub fn inspect_file(
        path: impl AsRef<Path>,
    ) -> Result<BinaryInspectionReport, BinaryInspectError> {
        let path = path.as_ref();
        let metadata = fs::metadata(path).map_err(|source| BinaryInspectError::Io {
            path: path.to_path_buf(),
            source,
        })?;

        if !metadata.is_file() {
            return Err(BinaryInspectError::NotRegularFile {
                path: path.to_path_buf(),
            });
        }

        let mut file = File::open(path).map_err(|source| BinaryInspectError::Io {
            path: path.to_path_buf(),
            source,
        })?;

        let mut header = Vec::with_capacity(HEADER_SAMPLE_BYTES);
        (&mut file)
            .take(HEADER_SAMPLE_BYTES as u64)
            .read_to_end(&mut header)
            .map_err(|source| BinaryInspectError::Io {
                path: path.to_path_buf(),
                source,
            })?;

        let file_name = path
            .file_name()
            .and_then(|value| value.to_str())
            .unwrap_or("<nome não Unicode>")
            .to_owned();
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .map(str::to_ascii_lowercase);
        let identification = identify_bytes(&file_name, &header);

        file.seek(SeekFrom::Start(0))
            .map_err(|source| BinaryInspectError::Io {
                path: path.to_path_buf(),
                source,
            })?;

        let mut hasher = Sha256::new();
        let mut buffer = [0_u8; HASH_BUFFER_BYTES];
        let mut bytes_hashed = 0_u64;

        loop {
            let read = file
                .read(&mut buffer)
                .map_err(|source| BinaryInspectError::Io {
                    path: path.to_path_buf(),
                    source,
                })?;
            if read == 0 {
                break;
            }
            hasher.update(&buffer[..read]);
            bytes_hashed += read as u64;
        }

        let digest = hasher.finalize();
        let sha256 = digest
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        let mut warnings = Vec::new();

        if bytes_hashed != metadata.len() {
            warnings.push(format!(
                "O tamanho do arquivo mudou durante a inspeção: metadados={} bytes, leitura={} bytes.",
                metadata.len(),
                bytes_hashed
            ));
        }

        Ok(BinaryInspectionReport {
            path: path.to_string_lossy().into_owned(),
            file_name,
            extension,
            file_size_bytes: metadata.len(),
            bytes_hashed,
            sha256,
            identification,
            warnings,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{BinaryInspectError, BinaryInspector};
    use crate::{BinaryFormat, DetectionConfidence, DetectionMethod};
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT_FILE: AtomicU64 = AtomicU64::new(0);

    fn temporary_file(name: &str) -> PathBuf {
        let sequence = NEXT_FILE.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "ugee-binary-test-{}-{sequence}-{name}",
            std::process::id()
        ))
    }

    #[test]
    fn streams_sha256_and_reports_file_metadata() {
        let path = temporary_file("empty.rom");
        fs::write(&path, b"").expect("arquivo temporário");

        let report = BinaryInspector::inspect_file(&path).expect("inspeção");
        assert_eq!(report.file_size_bytes, 0);
        assert_eq!(report.bytes_hashed, 0);
        assert_eq!(
            report.sha256,
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(report.identification.format, BinaryFormat::Unknown);
        assert_eq!(report.identification.confidence, DetectionConfidence::None);

        fs::remove_file(path).expect("remover arquivo temporário");
    }

    #[test]
    fn streams_sha256_across_multiple_hash_buffers() {
        use sha2::{Digest, Sha256};

        let path = temporary_file("multi-buffer.rom");
        let payload = (0usize..(2 * 1024 * 1024 + 17))
            .map(|index| (index.wrapping_mul(31) & 0xFF) as u8)
            .collect::<Vec<_>>();
        fs::write(&path, &payload).expect("arquivo temporário");

        let report = BinaryInspector::inspect_file(&path).expect("inspeção");
        let expected = Sha256::digest(&payload)
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect::<String>();
        assert_eq!(report.bytes_hashed, payload.len() as u64);
        assert_eq!(report.sha256, expected);

        fs::remove_file(path).expect("remover arquivo temporário");
    }

    #[test]
    fn extension_detection_does_not_claim_magic_validation() {
        let path = temporary_file("collection.nds");
        fs::write(&path, b"synthetic test data").expect("arquivo temporário");

        let report = BinaryInspector::inspect_file(&path).expect("inspeção");
        assert_eq!(report.identification.format, BinaryFormat::NintendoDsRom);
        assert_eq!(report.identification.method, DetectionMethod::ExtensionOnly);
        assert_eq!(report.identification.confidence, DetectionConfidence::Low);

        fs::remove_file(path).expect("remover arquivo temporário");
    }

    #[test]
    fn rejects_directories_without_reading_them_as_roms() {
        let path = std::env::temp_dir();
        assert!(matches!(
            BinaryInspector::inspect_file(&path),
            Err(BinaryInspectError::NotRegularFile { .. })
        ));
    }
}
