use crate::{AssetCatalog, AssetInput, AssetKind, HdAssetRecord, PackageError};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
};

impl AssetCatalog {
    /// Converte os registros catalogados em entradas prontas para `build_package`.
    /// Os caminhos de origem permanecem fora do manifesto distribuído.
    pub fn build_inputs(&self, root: impl AsRef<Path>) -> Vec<AssetInput> {
        let root = root.as_ref();
        self.assets
            .iter()
            .map(|asset| AssetInput {
                logical_id: asset.logical_id.clone(),
                source_path: root.join(&asset.asset_path),
                original_path: asset.original_path.clone(),
                kind: asset.kind,
                format: asset.format.clone(),
                width: asset.width,
                height: asset.height,
            })
            .collect()
    }
}

/// Cria um catálogo de assets a partir de uma pasta, sem modificar os originais.
/// Links simbólicos e arquivos ocultos de controle são ignorados.
pub fn scan_asset_directory(
    root: impl AsRef<Path>,
    game_id: impl Into<String>,
    platform_id: impl Into<String>,
) -> Result<AssetCatalog, PackageError> {
    let root = root.as_ref();
    if !root.is_dir() {
        return Err(PackageError::InvalidManifest(format!(
            "diretório de recursos não encontrado: {}",
            root.display()
        )));
    }
    let mut files = Vec::new();
    collect_files(root, root, &mut files)?;
    files.sort();

    let mut assets = Vec::with_capacity(files.len());
    for path in files {
        let relative = path
            .strip_prefix(root)
            .map_err(|_| PackageError::InvalidArchive("arquivo escapou da pasta-base".into()))?;
        let relative_text = relative.to_string_lossy().replace('\\', "/");
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("bin")
            .to_ascii_lowercase();
        let logical_id = relative_text.to_ascii_lowercase();
        let (width, height) = (None, None);
        assets.push(HdAssetRecord {
            logical_id,
            asset_path: relative_text.clone(),
            original_path: relative_text,
            kind: classify_extension(&extension),
            format: extension,
            width,
            height,
            size_bytes: fs::metadata(&path)?.len(),
            sha256: sha256_file(&path)?,
        });
    }

    Ok(AssetCatalog {
        game_id: game_id.into(),
        platform_id: platform_id.into(),
        assets,
    })
}

fn collect_files(
    root: &Path,
    current: &Path,
    output: &mut Vec<PathBuf>,
) -> Result<(), PackageError> {
    for entry in fs::read_dir(current)? {
        let entry = entry?;
        let path = entry.path();
        let metadata = fs::symlink_metadata(&path)?;
        if metadata.file_type().is_symlink() {
            continue;
        }
        if metadata.is_dir() {
            collect_files(root, &path, output)?;
        } else if metadata.is_file() {
            let relative = path.strip_prefix(root).unwrap_or(&path);
            if relative
                .components()
                .any(|part| part.as_os_str().to_string_lossy().starts_with('.'))
            {
                continue;
            }
            output.push(path);
        }
    }
    Ok(())
}

fn classify_extension(extension: &str) -> AssetKind {
    match extension {
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tga" | "dds" | "ktx" | "ktx2" => {
            AssetKind::Texture
        }
        "gif" | "avif" | "heic" => AssetKind::Image,
        "wgsl" | "glsl" | "hlsl" | "spv" => AssetKind::Shader,
        "obj" | "gltf" | "glb" | "fbx" => AssetKind::Model,
        "wav" | "flac" | "ogg" | "mp3" => AssetKind::Audio,
        _ => AssetKind::Other,
    }
}

pub(crate) fn sha256_file(path: &Path) -> Result<String, PackageError> {
    let mut file = fs::File::open(path)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}
