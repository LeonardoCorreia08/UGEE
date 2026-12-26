use std::{
    fs,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};
use ugee_packages::{
    AssetInput, AssetKind, BuildPackageRequest, HdPackageManifest, PackageDependency,
    PackageManager, build_package, scan_asset_directory, validate_archive,
};

static COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("ugee-hd-{label}-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&path);
    fs::create_dir_all(&path).unwrap();
    path
}

fn create_package(output: &Path, source: &Path, package_id: &str, version: &str) {
    fs::write(source, b"fake-hd-texture-rgba-payload").unwrap();
    let manifest = HdPackageManifest::new(
        package_id,
        "Pacote de teste",
        version,
        "sample-game",
        "saturn",
    );
    let request = BuildPackageRequest {
        manifest,
        assets: vec![AssetInput {
            logical_id: "textures/title-screen".into(),
            source_path: source.to_path_buf(),
            original_path: "romfs:/textures/title-screen.png".into(),
            kind: AssetKind::Texture,
            format: "png".into(),
            width: Some(256),
            height: Some(256),
        }],
    };
    build_package(output, request).unwrap();
}

#[test]
fn builds_validates_installs_and_resolves_hd_asset() {
    let base = temp_dir("lifecycle");
    let source = base.join("title-hd.png");
    let archive = base.join("sample-hd.ugeehd");
    create_package(&archive, &source, "sample-hd", "1.0.0");

    let report = validate_archive(&archive).unwrap();
    assert_eq!(report.assets_checked, 1);
    assert!(report.checks.iter().any(|check| check.contains("SHA-256")));

    let manager = PackageManager::new(base.join("manager"));
    let installed = manager.install_archive(&archive).unwrap();
    assert!(!installed.already_installed);
    assert_eq!(installed.assets, 1);
    let repeated = manager.install_archive(&archive).unwrap();
    assert!(repeated.already_installed);
    manager.validate_installed("sample-hd", "1.0.0").unwrap();

    let profile = manager
        .activate("sample-game", "saturn", "sample-hd", "1.0.0")
        .unwrap();
    assert_eq!(profile.active_packages.len(), 1);
    let resolved = manager
        .resolve_asset(
            "sample-game",
            "saturn",
            "textures/title-screen",
            "romfs:/textures/title-screen.png",
        )
        .unwrap();
    assert!(!resolved.used_original_fallback);
    assert!(Path::new(&resolved.resolved_path).is_file());
    fs::write(&resolved.resolved_path, b"tampered-resource").unwrap();
    let corrupted = manager
        .resolve_asset(
            "sample-game",
            "saturn",
            "textures/title-screen",
            "romfs:/textures/title-screen.png",
        )
        .unwrap();
    assert!(corrupted.used_original_fallback);

    manager
        .deactivate("sample-game", "saturn", "sample-hd")
        .unwrap();
    let fallback = manager
        .resolve_asset(
            "sample-game",
            "saturn",
            "textures/title-screen",
            "romfs:/textures/title-screen.png",
        )
        .unwrap();
    assert!(fallback.used_original_fallback);
    assert_eq!(fallback.resolved_path, "romfs:/textures/title-screen.png");
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn rollback_restores_previous_active_package_set() {
    let base = temp_dir("rollback");
    let source_a = base.join("a.png");
    let source_b = base.join("b.png");
    let archive_a = base.join("a.ugeehd");
    let archive_b = base.join("b.ugeehd");
    create_package(&archive_a, &source_a, "sample-hd", "1.0.0");
    fs::write(&source_b, b"new-hd-texture").unwrap();
    let mut manifest_b = HdPackageManifest::new(
        "sample-hd",
        "Pacote de teste",
        "2.0.0",
        "sample-game",
        "saturn",
    );
    manifest_b.description = Some("Atualização".into());
    build_package(
        &archive_b,
        BuildPackageRequest {
            manifest: manifest_b,
            assets: vec![AssetInput {
                logical_id: "textures/title-screen".into(),
                source_path: source_b,
                original_path: "romfs:/textures/title-screen.png".into(),
                kind: AssetKind::Texture,
                format: "png".into(),
                width: None,
                height: None,
            }],
        },
    )
    .unwrap();

    let manager = PackageManager::new(base.join("manager"));
    manager.install_archive(&archive_a).unwrap();
    manager.install_archive(&archive_b).unwrap();
    manager
        .activate("sample-game", "saturn", "sample-hd", "1.0.0")
        .unwrap();
    manager
        .activate("sample-game", "saturn", "sample-hd", "2.0.0")
        .unwrap();
    let rolled_back = manager.rollback("sample-game", "saturn").unwrap();
    assert_eq!(rolled_back.active_packages[0].package_version, "1.0.0");
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn dependency_minimum_version_is_enforced() {
    let base = temp_dir("dependencies");
    let source_base = base.join("base.png");
    let base_archive = base.join("base.ugeehd");
    create_package(&base_archive, &source_base, "base-assets", "1.0.0");

    let source_addon = base.join("addon.png");
    fs::write(&source_addon, b"addon").unwrap();
    let mut addon_manifest =
        HdPackageManifest::new("addon-assets", "Addon", "1.0.0", "sample-game", "saturn");
    addon_manifest.dependencies.push(PackageDependency {
        package_id: "base-assets".into(),
        minimum_version: Some("2.0.0".into()),
    });
    let addon_archive = base.join("addon.ugeehd");
    build_package(
        &addon_archive,
        BuildPackageRequest {
            manifest: addon_manifest,
            assets: vec![AssetInput {
                logical_id: "textures/addon".into(),
                source_path: source_addon,
                original_path: "romfs:/textures/addon.png".into(),
                kind: AssetKind::Texture,
                format: "png".into(),
                width: None,
                height: None,
            }],
        },
    )
    .unwrap();

    let manager = PackageManager::new(base.join("manager"));
    manager.install_archive(&base_archive).unwrap();
    let error = manager.install_archive(&addon_archive).unwrap_err();
    assert!(error.to_string().contains("base-assets >= 2.0.0"));
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn catalog_scans_assets_and_calculates_hashes_without_mutating_sources() {
    let base = temp_dir("catalog");
    fs::create_dir_all(base.join("textures")).unwrap();
    fs::write(base.join("textures/cover.png"), b"cover").unwrap();
    let catalog = scan_asset_directory(&base, "sample-game", "saturn").unwrap();
    assert_eq!(catalog.assets.len(), 1);
    assert_eq!(catalog.assets[0].logical_id, "textures/cover.png");
    assert_eq!(catalog.assets[0].sha256.len(), 64);
    assert_eq!(fs::read(base.join("textures/cover.png")).unwrap(), b"cover");
    fs::remove_dir_all(base).unwrap();
}

#[test]
fn uninstall_requires_inactive_package_and_cleared_rollback_history() {
    let base = temp_dir("uninstall");
    let source = base.join("asset.png");
    let archive = base.join("package.ugeehd");
    create_package(&archive, &source, "sample-hd", "1.0.0");
    let manager = PackageManager::new(base.join("manager"));
    manager.install_archive(&archive).unwrap();
    manager
        .activate("sample-game", "saturn", "sample-hd", "1.0.0")
        .unwrap();
    assert!(manager.uninstall("sample-hd", "1.0.0").is_err());
    manager
        .deactivate("sample-game", "saturn", "sample-hd")
        .unwrap();
    assert!(manager.uninstall("sample-hd", "1.0.0").is_err());
    manager.clear_history("sample-game", "saturn").unwrap();
    manager.uninstall("sample-hd", "1.0.0").unwrap();
    assert!(manager.list_installed().unwrap().is_empty());
    fs::remove_dir_all(base).unwrap();
}
