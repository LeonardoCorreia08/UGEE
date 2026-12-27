use crate::{HdPackageManifest, PackageError};
use std::{collections::BTreeSet, path::Path};

pub(crate) fn validate_manifest(manifest: &HdPackageManifest) -> Result<(), PackageError> {
    if manifest.format != crate::PACKAGE_FORMAT {
        return Err(PackageError::InvalidManifest(format!(
            "formato esperado: {}",
            crate::PACKAGE_FORMAT
        )));
    }
    if manifest.format_version != crate::PACKAGE_FORMAT_VERSION {
        return Err(PackageError::InvalidManifest(format!(
            "versão de formato não suportada: {}",
            manifest.format_version
        )));
    }
    validate_component("packageId", &manifest.package_id)?;
    validate_component("gameId", &manifest.game_id)?;
    validate_component("platformId", &manifest.platform_id)?;
    if manifest.display_name.trim().is_empty() {
        return Err(PackageError::InvalidManifest(
            "displayName não pode ficar vazio".into(),
        ));
    }
    validate_version(&manifest.package_version)?;

    if manifest.assets.is_empty() {
        return Err(PackageError::InvalidManifest(
            "o pacote precisa conter ao menos um asset".into(),
        ));
    }

    let mut logical_ids = BTreeSet::new();
    let mut asset_paths = BTreeSet::new();
    for asset in &manifest.assets {
        if asset.logical_id.trim().is_empty() {
            return Err(PackageError::InvalidManifest(
                "asset logicalId não pode ficar vazio".into(),
            ));
        }
        if !logical_ids.insert(asset.logical_id.to_ascii_lowercase()) {
            return Err(PackageError::InvalidManifest(format!(
                "logicalId duplicado: {}",
                asset.logical_id
            )));
        }
        validate_archive_path(&asset.asset_path)?;
        if !asset.asset_path.starts_with("assets/") || asset.asset_path.len() <= "assets/".len() {
            return Err(PackageError::InvalidManifest(format!(
                "assetPath deve ficar dentro de assets/: {}",
                asset.asset_path
            )));
        }
        if !asset_paths.insert(asset.asset_path.clone()) {
            return Err(PackageError::InvalidManifest(format!(
                "assetPath duplicado: {}",
                asset.asset_path
            )));
        }
        if asset.original_path.trim().is_empty() {
            return Err(PackageError::InvalidManifest(format!(
                "originalPath vazio para {}",
                asset.logical_id
            )));
        }
        if asset.width == Some(0) || asset.height == Some(0) {
            return Err(PackageError::InvalidManifest(format!(
                "dimensões inválidas para {}",
                asset.logical_id
            )));
        }
        if asset.sha256.len() != 64 || !asset.sha256.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(PackageError::InvalidManifest(format!(
                "SHA-256 inválido para {}",
                asset.logical_id
            )));
        }
    }

    let mut dependencies = BTreeSet::new();
    for dependency in &manifest.dependencies {
        validate_component("dependency.packageId", &dependency.package_id)?;
        if dependency
            .package_id
            .eq_ignore_ascii_case(&manifest.package_id)
        {
            return Err(PackageError::InvalidManifest(
                "um pacote não pode depender de si mesmo".into(),
            ));
        }
        if !dependencies.insert(dependency.package_id.to_ascii_lowercase()) {
            return Err(PackageError::InvalidManifest(format!(
                "dependência duplicada: {}",
                dependency.package_id
            )));
        }
        if let Some(version) = &dependency.minimum_version {
            validate_version(version)?;
        }
    }
    Ok(())
}

pub(crate) fn validate_component(field: &str, value: &str) -> Result<(), PackageError> {
    let valid = !value.is_empty()
        && value.len() <= 96
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
        && value == value.to_ascii_lowercase()
        && value != "."
        && value != "..";
    if !valid {
        return Err(PackageError::InvalidManifest(format!(
            "{field} deve usar identificador em minúsculas com letras, números, ponto, hífen ou sublinhado"
        )));
    }
    Ok(())
}

pub(crate) fn validate_archive_path(value: &str) -> Result<(), PackageError> {
    if value.is_empty() || value.starts_with('/') || value.contains('\\') || value.contains(':') {
        return Err(PackageError::InvalidManifest(format!(
            "caminho interno inseguro: {value}"
        )));
    }
    if value
        .split('/')
        .any(|segment| segment.is_empty() || segment == "." || segment == "..")
    {
        return Err(PackageError::InvalidManifest(format!(
            "caminho interno inseguro: {value}"
        )));
    }
    let path = Path::new(value);
    if path
        .components()
        .any(|component| !matches!(component, std::path::Component::Normal(_)))
    {
        return Err(PackageError::InvalidManifest(format!(
            "caminho interno inseguro: {value}"
        )));
    }
    Ok(())
}

pub(crate) fn validate_version(value: &str) -> Result<(), PackageError> {
    if parse_version(value).is_none() {
        return Err(PackageError::InvalidManifest(format!(
            "versão inválida '{value}'; use MAJOR.MINOR.PATCH"
        )));
    }
    Ok(())
}

pub(crate) fn parse_version(value: &str) -> Option<(u64, u64, u64)> {
    let mut parts = value.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((major, minor, patch))
}

pub(crate) fn version_at_least(actual: &str, minimum: &str) -> bool {
    match (parse_version(actual), parse_version(minimum)) {
        (Some(actual), Some(minimum)) => actual >= minimum,
        _ => false,
    }
}
