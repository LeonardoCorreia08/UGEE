//! Gerenciamento de pacotes gráficos HD do UGEE.
//!
//! O formato `.ugeehd` guarda um manifesto JSON e assets gzip individuais com
//! SHA-256. Instalação e ativação nunca modificam os recursos originais do jogo.

mod archive;
mod catalog;
mod error;
mod manager;
mod manifest;
mod model;

pub use archive::{build_package, validate_package_archive};
pub use catalog::scan_asset_directory;
pub use error::PackageError;
pub use manager::PackageManager;
pub use model::{
    AssetCatalog, AssetInput, AssetKind, BuildPackageRequest, HdAssetRecord, HdPackageManifest,
    HdPackageProfile, PACKAGE_FORMAT, PACKAGE_FORMAT_VERSION, PackageDependency,
    PackageOperationReport, PackageValidationReport, ProfilePackage, ResolvedHdAsset,
};

pub const UGEE_HD_BLOCK: &str = "7";
pub const UGEE_HD_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Valida a estrutura e os hashes de todos os assets de um pacote `.ugeehd`.
pub fn validate_archive(
    path: impl AsRef<std::path::Path>,
) -> Result<PackageValidationReport, PackageError> {
    validate_package_archive(path)
}
