use crate::{
    BuildPackageRequest, HdAssetRecord, HdPackageManifest, PackageError, PackageValidationReport,
    catalog::sha256_file,
    manifest::{validate_archive_path, validate_manifest},
};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write, copy},
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

const MAGIC: &[u8; 8] = b"UGEEHD01";
const MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
const MAX_ASSETS: u32 = 100_000;
const MAX_ASSET_BYTES: u64 = 4 * 1024 * 1024 * 1024;
const MAX_PACKAGE_BYTES: u64 = 32 * 1024 * 1024 * 1024;
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

struct PreparedAsset {
    record: HdAssetRecord,
    compressed_path: PathBuf,
    compressed_size: u64,
}

/// Cria um arquivo .ugeehd autocontido. Cada asset é comprimido individualmente
/// com gzip para permitir validação e extração por entrada.
pub fn build_package(
    output: impl AsRef<Path>,
    mut request: BuildPackageRequest,
) -> Result<HdPackageManifest, PackageError> {
    let output = output.as_ref();
    if output.exists() {
        return Err(PackageError::InvalidArchive(format!(
            "arquivo de saída já existe: {}",
            output.display()
        )));
    }
    if request.assets.is_empty() {
        return Err(PackageError::InvalidManifest(
            "o pacote precisa conter ao menos um asset".into(),
        ));
    }
    let parent = output
        .parent()
        .filter(|path| !path.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)?;

    if request.assets.len() > MAX_ASSETS as usize {
        return Err(PackageError::InvalidManifest(format!(
            "o pacote excede o limite de {MAX_ASSETS} assets"
        )));
    }
    let mut prepared = Vec::with_capacity(request.assets.len());
    let mut cleanup = Vec::new();
    let result = (|| {
        request
            .assets
            .sort_by(|left, right| left.logical_id.cmp(&right.logical_id));
        let mut records = Vec::with_capacity(request.assets.len());
        let mut total_input_bytes = 0u64;
        for (index, asset) in request.assets.iter().enumerate() {
            let source = validate_source(&asset.source_path)?;
            let metadata = fs::metadata(&source)?;
            let size_bytes = metadata.len();
            if size_bytes > MAX_ASSET_BYTES {
                return Err(PackageError::InvalidManifest(format!(
                    "asset excede o limite de 4 GiB: {}",
                    source.display()
                )));
            }
            total_input_bytes = total_input_bytes.checked_add(size_bytes).ok_or_else(|| {
                PackageError::InvalidManifest("tamanho total do pacote excede o limite".into())
            })?;
            if total_input_bytes > MAX_PACKAGE_BYTES {
                return Err(PackageError::InvalidManifest(
                    "pacote excede o limite total de 32 GiB".into(),
                ));
            }
            let sha256 = sha256_file(&source)?;
            let extension = source
                .extension()
                .and_then(|value| value.to_str())
                .unwrap_or("bin");
            let asset_path = format!("assets/{index:06}.{}", safe_extension(extension));
            let compressed_path = unique_temp_path(parent, "asset.gz");
            cleanup.push(compressed_path.clone());
            let compressed_file = File::create(&compressed_path)?;
            let mut encoder = GzEncoder::new(compressed_file, Compression::default());
            let mut input = File::open(&source)?;
            copy(&mut input, &mut encoder)?;
            let compressed_file = encoder.finish()?;
            compressed_file.sync_all()?;
            let compressed_size = fs::metadata(&compressed_path)?.len();
            let final_metadata = fs::metadata(&source)?;
            let final_hash = sha256_file(&source)?;
            if final_metadata.len() != size_bytes || final_hash != sha256 {
                return Err(PackageError::InvalidManifest(format!(
                    "o asset foi alterado durante o empacotamento: {}",
                    source.display()
                )));
            }

            let record = HdAssetRecord {
                logical_id: asset.logical_id.trim().to_owned(),
                asset_path,
                original_path: asset.original_path.clone(),
                kind: asset.kind,
                format: asset.format.trim().to_ascii_lowercase(),
                width: asset.width,
                height: asset.height,
                size_bytes,
                sha256,
            };
            records.push(record.clone());
            prepared.push(PreparedAsset {
                record,
                compressed_path,
                compressed_size,
            });
        }
        request.manifest.assets = records;
        validate_manifest(&request.manifest)?;

        let temp_archive = unique_temp_path(parent, "package.tmp");
        cleanup.push(temp_archive.clone());
        let mut archive = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_archive)?;
        archive.write_all(MAGIC)?;
        let manifest_bytes = serde_json::to_vec_pretty(&request.manifest)?;
        if manifest_bytes.len() as u64 > MAX_MANIFEST_BYTES {
            return Err(PackageError::InvalidManifest(
                "manifesto excede o limite de 16 MiB".into(),
            ));
        }
        write_u64(&mut archive, manifest_bytes.len() as u64)?;
        archive.write_all(&manifest_bytes)?;
        write_u32(&mut archive, prepared.len() as u32)?;
        for item in &prepared {
            let path_bytes = item.record.asset_path.as_bytes();
            let path_len = u16::try_from(path_bytes.len()).map_err(|_| {
                PackageError::InvalidManifest("assetPath excede 65535 bytes".into())
            })?;
            write_u16(&mut archive, path_len)?;
            archive.write_all(path_bytes)?;
            write_u64(&mut archive, item.record.size_bytes)?;
            write_u64(&mut archive, item.compressed_size)?;
            archive.write_all(item.record.sha256.as_bytes())?;
            let mut compressed = File::open(&item.compressed_path)?;
            copy(&mut compressed, &mut archive)?;
        }
        archive.flush()?;
        archive.sync_all()?;
        drop(archive);
        fs::rename(&temp_archive, output)?;
        cleanup.retain(|path| path != &temp_archive);
        Ok(request.manifest)
    })();
    for path in cleanup {
        let _ = fs::remove_file(path);
    }
    result
}

/// Valida um pacote completo extraindo-o em diretório temporário e verificando
/// tamanho e SHA-256 de cada recurso.
pub fn validate_package_archive(
    path: impl AsRef<Path>,
) -> Result<PackageValidationReport, PackageError> {
    let path = path.as_ref();
    let parent = std::env::temp_dir();
    let staging = unique_temp_path(&parent, "ugee-hd-validate");
    fs::create_dir(&staging)?;
    let result = extract_archive(path, &staging)
        .and_then(|manifest| validate_extracted_tree(&staging, &manifest));
    let _ = fs::remove_dir_all(&staging);
    result
}

pub(crate) fn read_archive_manifest(path: &Path) -> Result<HdPackageManifest, PackageError> {
    let mut file = File::open(path)?;
    let mut magic = [0u8; 8];
    file.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(PackageError::InvalidArchive(
            "assinatura UGEEHD inválida".into(),
        ));
    }
    let manifest_size = read_u64(&mut file)?;
    if manifest_size == 0 || manifest_size > MAX_MANIFEST_BYTES {
        return Err(PackageError::InvalidArchive(
            "tamanho do manifesto fora do limite".into(),
        ));
    }
    let mut bytes = vec![0u8; manifest_size as usize];
    file.read_exact(&mut bytes)?;
    let manifest: HdPackageManifest = serde_json::from_slice(&bytes)?;
    validate_manifest(&manifest)?;
    Ok(manifest)
}

pub(crate) fn extract_archive(
    archive_path: &Path,
    destination: &Path,
) -> Result<HdPackageManifest, PackageError> {
    if destination.exists() && fs::read_dir(destination)?.next().is_some() {
        return Err(PackageError::InvalidArchive(
            "a pasta de extração precisa estar vazia".into(),
        ));
    }
    fs::create_dir_all(destination)?;
    let mut archive = File::open(archive_path)?;
    let mut magic = [0u8; 8];
    archive.read_exact(&mut magic)?;
    if &magic != MAGIC {
        return Err(PackageError::InvalidArchive(
            "assinatura UGEEHD inválida".into(),
        ));
    }
    let manifest_size = read_u64(&mut archive)?;
    if manifest_size == 0 || manifest_size > MAX_MANIFEST_BYTES {
        return Err(PackageError::InvalidArchive(
            "tamanho do manifesto fora do limite".into(),
        ));
    }
    let mut manifest_bytes = vec![0u8; manifest_size as usize];
    archive.read_exact(&mut manifest_bytes)?;
    let manifest: HdPackageManifest = serde_json::from_slice(&manifest_bytes)?;
    validate_manifest(&manifest)?;
    let entry_count = read_u32(&mut archive)?;
    if entry_count > MAX_ASSETS || entry_count as usize != manifest.assets.len() {
        return Err(PackageError::InvalidArchive(
            "quantidade de assets diverge do manifesto".into(),
        ));
    }

    let mut seen = std::collections::BTreeSet::new();
    let mut total_declared_bytes = 0u64;
    for _ in 0..entry_count {
        let path_len = read_u16(&mut archive)? as usize;
        if path_len == 0 || path_len > 4096 {
            return Err(PackageError::InvalidArchive(
                "comprimento de caminho inválido".into(),
            ));
        }
        let mut path_bytes = vec![0u8; path_len];
        archive.read_exact(&mut path_bytes)?;
        let internal_path = String::from_utf8(path_bytes)
            .map_err(|_| PackageError::InvalidArchive("caminho interno não é UTF-8".into()))?;
        validate_archive_path(&internal_path)?;
        if !seen.insert(internal_path.clone()) {
            return Err(PackageError::InvalidArchive(format!(
                "entrada duplicada: {internal_path}"
            )));
        }
        let raw_size = read_u64(&mut archive)?;
        let compressed_size = read_u64(&mut archive)?;
        if raw_size > MAX_ASSET_BYTES {
            return Err(PackageError::InvalidArchive(format!(
                "asset excede limite de 4 GiB: {internal_path}"
            )));
        }
        total_declared_bytes = total_declared_bytes.checked_add(raw_size).ok_or_else(|| {
            PackageError::InvalidArchive("tamanho total do pacote excede o limite".into())
        })?;
        if total_declared_bytes > MAX_PACKAGE_BYTES {
            return Err(PackageError::InvalidArchive(
                "pacote excede limite total de 32 GiB".into(),
            ));
        }
        if compressed_size > MAX_PACKAGE_BYTES {
            return Err(PackageError::InvalidArchive(
                "entrada comprimida excede limite de 32 GiB".into(),
            ));
        }
        if compressed_size == 0 {
            return Err(PackageError::InvalidArchive("entrada gzip vazia".into()));
        }
        let mut header_hash = [0u8; 64];
        archive.read_exact(&mut header_hash)?;
        let header_hash = String::from_utf8(header_hash.to_vec())
            .map_err(|_| PackageError::InvalidArchive("hash de entrada inválido".into()))?;
        let asset = manifest
            .assets
            .iter()
            .find(|asset| asset.asset_path == internal_path)
            .ok_or_else(|| {
                PackageError::InvalidArchive(format!(
                    "asset não declarado no manifesto: {internal_path}"
                ))
            })?;
        if asset.size_bytes != raw_size || asset.sha256 != header_hash {
            return Err(PackageError::InvalidArchive(format!(
                "metadados do arquivo divergem do manifesto: {internal_path}"
            )));
        }
        let target = destination.join(&internal_path);
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let output = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&target)?;
        let mut limited = (&mut archive).take(compressed_size);
        let mut decoder = GzDecoder::new(&mut limited);
        let mut output = output;
        let copied = {
            let mut bounded_decoder = decoder.by_ref().take(raw_size.saturating_add(1));
            io::copy(&mut bounded_decoder, &mut output)?
        };
        drop(decoder);
        output.flush()?;
        output.sync_all()?;
        if limited.limit() != 0 {
            return Err(PackageError::InvalidArchive(format!(
                "fluxo gzip truncado: {internal_path}"
            )));
        }
        if copied != raw_size {
            return Err(PackageError::InvalidArchive(format!(
                "tamanho extraído divergente: {internal_path}"
            )));
        }
        let actual_hash = sha256_file(&target)?;
        if actual_hash != asset.sha256 {
            return Err(PackageError::IntegrityMismatch {
                path: internal_path,
                expected: asset.sha256.clone(),
                actual: actual_hash,
            });
        }
    }
    if seen.len() != manifest.assets.len() {
        return Err(PackageError::InvalidArchive(
            "nem todos os assets do manifesto estão no pacote".into(),
        ));
    }
    let mut trailing = [0u8; 1];
    if archive.read(&mut trailing)? != 0 {
        return Err(PackageError::InvalidArchive(
            "dados adicionais após o último asset".into(),
        ));
    }
    fs::write(
        destination.join("manifest.json"),
        serde_json::to_vec_pretty(&manifest)?,
    )?;
    Ok(manifest)
}

pub(crate) fn validate_extracted_tree(
    root: &Path,
    manifest: &HdPackageManifest,
) -> Result<PackageValidationReport, PackageError> {
    validate_manifest(manifest)?;
    let mut report = PackageValidationReport {
        package_id: manifest.package_id.clone(),
        package_version: manifest.package_version.clone(),
        assets_checked: 0,
        total_bytes: 0,
        checks: vec!["manifesto válido".into(), "estrutura interna segura".into()],
    };
    for asset in &manifest.assets {
        let path = root.join(&asset.asset_path);
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.file_type().is_symlink() || !metadata.is_file() {
            return Err(PackageError::InvalidArchive(format!(
                "asset não é arquivo regular: {}",
                asset.asset_path
            )));
        }
        if metadata.len() != asset.size_bytes {
            return Err(PackageError::InvalidArchive(format!(
                "tamanho divergente: {}",
                asset.asset_path
            )));
        }
        let actual = sha256_file(&path)?;
        if actual != asset.sha256 {
            return Err(PackageError::IntegrityMismatch {
                path: asset.asset_path.clone(),
                expected: asset.sha256.clone(),
                actual,
            });
        }
        report.assets_checked += 1;
        report.total_bytes = report.total_bytes.saturating_add(asset.size_bytes);
    }
    report
        .checks
        .push("tamanho e SHA-256 de todos os assets conferidos".into());
    Ok(report)
}

fn validate_source(path: &Path) -> Result<PathBuf, PackageError> {
    let metadata = fs::symlink_metadata(path)?;
    if metadata.file_type().is_symlink() || !metadata.is_file() {
        return Err(PackageError::InvalidManifest(format!(
            "origem precisa ser arquivo regular e não link simbólico: {}",
            path.display()
        )));
    }
    Ok(path.to_path_buf())
}

fn safe_extension(value: &str) -> String {
    let safe: String = value
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .take(12)
        .collect();
    if safe.is_empty() {
        "bin".into()
    } else {
        safe.to_ascii_lowercase()
    }
}

fn unique_temp_path(parent: &Path, label: &str) -> PathBuf {
    let counter = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    parent.join(format!(
        ".ugee-{label}-{}-{counter}.tmp",
        std::process::id()
    ))
}

fn write_u16(writer: &mut impl Write, value: u16) -> io::Result<()> {
    writer.write_all(&value.to_le_bytes())
}
fn write_u32(writer: &mut impl Write, value: u32) -> io::Result<()> {
    writer.write_all(&value.to_le_bytes())
}
fn write_u64(writer: &mut impl Write, value: u64) -> io::Result<()> {
    writer.write_all(&value.to_le_bytes())
}
fn read_u16(reader: &mut impl Read) -> io::Result<u16> {
    let mut b = [0; 2];
    reader.read_exact(&mut b)?;
    Ok(u16::from_le_bytes(b))
}
fn read_u32(reader: &mut impl Read) -> io::Result<u32> {
    let mut b = [0; 4];
    reader.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}
fn read_u64(reader: &mut impl Read) -> io::Result<u64> {
    let mut b = [0; 8];
    reader.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}
