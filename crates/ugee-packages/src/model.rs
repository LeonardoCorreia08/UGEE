use serde::{Deserialize, Serialize};
use std::path::PathBuf;

pub const PACKAGE_FORMAT: &str = "ugee-hd-package";
pub const PACKAGE_FORMAT_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AssetKind {
    Texture,
    Image,
    Shader,
    Model,
    Audio,
    Other,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HdAssetRecord {
    /// Identificador lógico estável que o jogo/backend usa para solicitar o recurso.
    pub logical_id: String,
    /// Caminho interno relativo no pacote. Nunca pode escapar da raiz do pacote.
    pub asset_path: String,
    /// Caminho do recurso original, usado como fallback.
    pub original_path: String,
    pub kind: AssetKind,
    pub format: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub size_bytes: u64,
    pub sha256: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PackageDependency {
    pub package_id: String,
    /// Versão mínima inclusiva no formato MAJOR.MINOR.PATCH.
    pub minimum_version: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HdPackageManifest {
    pub format: String,
    pub format_version: u32,
    pub package_id: String,
    pub display_name: String,
    pub package_version: String,
    pub game_id: String,
    pub platform_id: String,
    pub description: Option<String>,
    pub dependencies: Vec<PackageDependency>,
    pub assets: Vec<HdAssetRecord>,
}

impl HdPackageManifest {
    pub fn new(
        package_id: impl Into<String>,
        display_name: impl Into<String>,
        package_version: impl Into<String>,
        game_id: impl Into<String>,
        platform_id: impl Into<String>,
    ) -> Self {
        Self {
            format: PACKAGE_FORMAT.to_owned(),
            format_version: PACKAGE_FORMAT_VERSION,
            package_id: package_id.into(),
            display_name: display_name.into(),
            package_version: package_version.into(),
            game_id: game_id.into(),
            platform_id: platform_id.into(),
            description: None,
            dependencies: Vec::new(),
            assets: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct AssetInput {
    pub logical_id: String,
    pub source_path: PathBuf,
    pub original_path: String,
    pub kind: AssetKind,
    pub format: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

#[derive(Clone, Debug)]
pub struct BuildPackageRequest {
    pub manifest: HdPackageManifest,
    pub assets: Vec<AssetInput>,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ProfilePackage {
    pub package_id: String,
    pub package_version: String,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct HdPackageProfile {
    pub game_id: String,
    pub platform_id: String,
    /// A última entrada tem a maior prioridade de substituição.
    pub active_packages: Vec<ProfilePackage>,
    /// Snapshots anteriores para rollback explícito.
    pub history: Vec<Vec<ProfilePackage>>,
}

impl HdPackageProfile {
    pub fn new(game_id: impl Into<String>, platform_id: impl Into<String>) -> Self {
        Self {
            game_id: game_id.into(),
            platform_id: platform_id.into(),
            active_packages: Vec::new(),
            history: Vec::new(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResolvedHdAsset {
    pub logical_id: String,
    pub resolved_path: String,
    pub package_id: Option<String>,
    pub package_version: Option<String>,
    pub used_original_fallback: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PackageValidationReport {
    pub package_id: String,
    pub package_version: String,
    pub assets_checked: usize,
    pub total_bytes: u64,
    pub checks: Vec<String>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PackageOperationReport {
    pub package_id: String,
    pub package_version: String,
    pub destination: String,
    pub assets: usize,
    pub total_bytes: u64,
    pub already_installed: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AssetCatalog {
    pub game_id: String,
    pub platform_id: String,
    pub assets: Vec<HdAssetRecord>,
}
