use crate::{
    HdPackageManifest, HdPackageProfile, PackageError, PackageOperationReport,
    PackageValidationReport, ProfilePackage, ResolvedHdAsset,
    archive::{extract_archive, read_archive_manifest, validate_extracted_tree},
    catalog::sha256_file,
    manifest::{parse_version, validate_component, validate_manifest, version_at_least},
};
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static MANAGER_TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Gerencia instalação, perfis de ativação, resolução de recursos e rollback.
/// Os arquivos originais do jogo nunca são modificados pelo gerenciador.
#[derive(Clone, Debug)]
pub struct PackageManager {
    root: PathBuf,
}

impl PackageManager {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn install_archive(
        &self,
        archive: impl AsRef<Path>,
    ) -> Result<PackageOperationReport, PackageError> {
        let archive = archive.as_ref();
        let manifest = read_archive_manifest(archive)?;
        self.check_dependencies(&manifest)?;

        let package_parent = self.root.join("packages").join(&manifest.package_id);
        fs::create_dir_all(&package_parent)?;
        let destination = package_parent.join(&manifest.package_version);
        if destination.exists() {
            let installed =
                self.read_installed_manifest(&manifest.package_id, &manifest.package_version)?;
            if installed != manifest {
                return Err(PackageError::InvalidArchive(format!(
                    "a versão {} de {} já existe com conteúdo diferente; publique uma nova versão",
                    manifest.package_version, manifest.package_id
                )));
            }
            let report =
                self.validate_installed(&manifest.package_id, &manifest.package_version)?;
            return Ok(PackageOperationReport {
                package_id: manifest.package_id,
                package_version: manifest.package_version,
                destination: destination.to_string_lossy().into_owned(),
                assets: report.assets_checked,
                total_bytes: report.total_bytes,
                already_installed: true,
            });
        }

        let staging = package_parent.join(format!(
            ".{}.staging-{}-{}",
            manifest.package_version,
            std::process::id(),
            MANAGER_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed),
        ));
        fs::create_dir(&staging)?;
        let extracted = extract_archive(archive, &staging);
        let extracted_manifest = match extracted {
            Ok(value) => value,
            Err(error) => {
                let _ = fs::remove_dir_all(&staging);
                return Err(error);
            }
        };
        let validation = match validate_extracted_tree(&staging, &extracted_manifest) {
            Ok(value) => value,
            Err(error) => {
                let _ = fs::remove_dir_all(&staging);
                return Err(error);
            }
        };
        if let Err(error) = fs::rename(&staging, &destination) {
            let _ = fs::remove_dir_all(&staging);
            return Err(PackageError::Io(error));
        }

        Ok(PackageOperationReport {
            package_id: manifest.package_id,
            package_version: manifest.package_version,
            destination: destination.to_string_lossy().into_owned(),
            assets: validation.assets_checked,
            total_bytes: validation.total_bytes,
            already_installed: false,
        })
    }

    /// Lista manifestos instalados, ordenados por identificador e versão.
    pub fn list_installed(&self) -> Result<Vec<HdPackageManifest>, PackageError> {
        let packages_root = self.root.join("packages");
        if !packages_root.exists() {
            return Ok(Vec::new());
        }
        let mut packages = Vec::new();
        for package_entry in fs::read_dir(packages_root)? {
            let package_entry = package_entry?;
            if !package_entry.file_type()?.is_dir() {
                continue;
            }
            for version_entry in fs::read_dir(package_entry.path())? {
                let version_entry = version_entry?;
                if !version_entry.file_type()?.is_dir() {
                    continue;
                }
                let manifest_path = version_entry.path().join("manifest.json");
                let bytes = match fs::read(manifest_path) {
                    Ok(bytes) => bytes,
                    Err(_) => continue,
                };
                let manifest: HdPackageManifest = match serde_json::from_slice(&bytes) {
                    Ok(value) => value,
                    Err(_) => continue,
                };
                let directory_package_id = package_entry.file_name().to_string_lossy().into_owned();
                let directory_version = version_entry.file_name().to_string_lossy().into_owned();
                if validate_manifest(&manifest).is_err()
                    || manifest.package_id != directory_package_id
                    || manifest.package_version != directory_version
                {
                    continue;
                }
                packages.push(manifest);
            }
        }
        packages.sort_by(|left, right| {
            left.package_id
                .cmp(&right.package_id)
                .then_with(|| left.package_version.cmp(&right.package_version))
        });
        Ok(packages)
    }

    pub fn validate_installed(
        &self,
        package_id: &str,
        package_version: &str,
    ) -> Result<PackageValidationReport, PackageError> {
        validate_component("packageId", package_id)?;
        if parse_version(package_version).is_none() {
            return Err(PackageError::InvalidManifest(format!(
                "versão inválida: {package_version}"
            )));
        }
        let directory = self.package_directory(package_id, package_version);
        let directory_metadata = fs::symlink_metadata(&directory);
        if !directory_metadata
            .as_ref()
            .is_ok_and(|metadata| metadata.is_dir() && !metadata.file_type().is_symlink())
        {
            return Err(PackageError::PackageNotInstalled {
                package_id: package_id.into(),
                version: package_version.into(),
            });
        }
        let manifest_bytes = fs::read(directory.join("manifest.json"))?;
        let manifest: HdPackageManifest = serde_json::from_slice(&manifest_bytes)?;
        validate_manifest(&manifest)?;
        if manifest.package_id != package_id || manifest.package_version != package_version {
            return Err(PackageError::InvalidManifest(
                "manifesto instalado diverge do diretório do pacote".into(),
            ));
        }
        validate_extracted_tree(&directory, &manifest)
    }

    pub fn activate(
        &self,
        game_id: &str,
        platform_id: &str,
        package_id: &str,
        package_version: &str,
    ) -> Result<HdPackageProfile, PackageError> {
        self.validate_installed(package_id, package_version)?;
        let manifest = self.read_installed_manifest(package_id, package_version)?;
        if manifest.game_id != game_id || manifest.platform_id != platform_id {
            return Err(PackageError::InvalidManifest(format!(
                "pacote {} pertence a {}/{} e não a {}/{}",
                package_id, manifest.game_id, manifest.platform_id, game_id, platform_id
            )));
        }
        let mut profile = self.load_profile(game_id, platform_id)?;
        let desired = ProfilePackage {
            package_id: package_id.to_owned(),
            package_version: package_version.to_owned(),
        };
        if profile.active_packages.iter().any(|item| item == &desired) {
            return Ok(profile);
        }
        push_history(&mut profile);
        profile
            .active_packages
            .retain(|item| item.package_id != package_id);
        profile.active_packages.push(desired);
        self.save_profile(&profile)?;
        Ok(profile)
    }

    pub fn deactivate(
        &self,
        game_id: &str,
        platform_id: &str,
        package_id: &str,
    ) -> Result<HdPackageProfile, PackageError> {
        let mut profile = self.load_profile(game_id, platform_id)?;
        if !profile
            .active_packages
            .iter()
            .any(|item| item.package_id == package_id)
        {
            return Ok(profile);
        }
        push_history(&mut profile);
        profile
            .active_packages
            .retain(|item| item.package_id != package_id);
        self.save_profile(&profile)?;
        Ok(profile)
    }

    /// Restaura o snapshot anterior do perfil sem apagar versões instaladas.
    pub fn rollback(
        &self,
        game_id: &str,
        platform_id: &str,
    ) -> Result<HdPackageProfile, PackageError> {
        let mut profile = self.load_profile(game_id, platform_id)?;
        let previous = profile.history.pop().ok_or_else(|| {
            PackageError::ProfileNotFound(format!("{game_id}/{platform_id}: sem histórico"))
        })?;
        profile.active_packages = previous;
        self.save_profile(&profile)?;
        Ok(profile)
    }

    pub fn load_profile(
        &self,
        game_id: &str,
        platform_id: &str,
    ) -> Result<HdPackageProfile, PackageError> {
        validate_component("gameId", game_id)?;
        validate_component("platformId", platform_id)?;
        let path = self.profile_path(game_id, platform_id);
        if !path.exists() {
            return Ok(HdPackageProfile::new(game_id, platform_id));
        }
        let bytes = fs::read(path)?;
        let profile: HdPackageProfile = serde_json::from_slice(&bytes)?;
        if profile.game_id != game_id || profile.platform_id != platform_id {
            return Err(PackageError::InvalidManifest(
                "identidade do perfil diverge do caminho".into(),
            ));
        }
        let mut snapshots = Vec::with_capacity(profile.history.len() + 1);
        snapshots.push(&profile.active_packages);
        snapshots.extend(profile.history.iter());
        for snapshot in snapshots {
            let mut package_ids = std::collections::BTreeSet::new();
            for package in snapshot {
                validate_component("profile.packageId", &package.package_id)?;
                if parse_version(&package.package_version).is_none() {
                    return Err(PackageError::InvalidManifest(format!(
                        "versão inválida no perfil: {}",
                        package.package_version
                    )));
                }
                if !package_ids.insert(package.package_id.to_ascii_lowercase()) {
                    return Err(PackageError::InvalidManifest(format!(
                        "packageId duplicado no perfil: {}",
                        package.package_id
                    )));
                }
            }
        }
        Ok(profile)
    }

    /// Descarta snapshots antigos para liberar versões que já não precisam
    /// permanecer disponíveis para rollback.
    pub fn clear_history(
        &self,
        game_id: &str,
        platform_id: &str,
    ) -> Result<HdPackageProfile, PackageError> {
        let mut profile = self.load_profile(game_id, platform_id)?;
        profile.history.clear();
        self.save_profile(&profile)?;
        Ok(profile)
    }

    /// Resolve o pacote ativo de maior prioridade. Se o asset não estiver
    /// disponível, retorna o caminho original fornecido pelo jogo.
    pub fn resolve_asset(
        &self,
        game_id: &str,
        platform_id: &str,
        logical_id: &str,
        original_path: impl Into<String>,
    ) -> Result<ResolvedHdAsset, PackageError> {
        let profile = self.load_profile(game_id, platform_id)?;
        for active in profile.active_packages.iter().rev() {
            let directory = self.package_directory(&active.package_id, &active.package_version);
            let manifest_path = directory.join("manifest.json");
            let Ok(bytes) = fs::read(manifest_path) else {
                continue;
            };
            let Ok(manifest) = serde_json::from_slice::<HdPackageManifest>(&bytes) else {
                continue;
            };
            if validate_manifest(&manifest).is_err()
                || manifest.package_id != active.package_id
                || manifest.package_version != active.package_version
                || manifest.game_id != game_id
                || manifest.platform_id != platform_id
            {
                continue;
            }
            let Some(asset) = manifest
                .assets
                .iter()
                .find(|asset| asset.logical_id.eq_ignore_ascii_case(logical_id))
            else {
                continue;
            };
            let path = directory.join(&asset.asset_path);
            let regular_file = fs::symlink_metadata(&path)
                .is_ok_and(|metadata| metadata.is_file() && !metadata.file_type().is_symlink());
            if regular_file && sha256_file(&path).is_ok_and(|hash| hash == asset.sha256) {
                return Ok(ResolvedHdAsset {
                    logical_id: logical_id.to_owned(),
                    resolved_path: path.to_string_lossy().into_owned(),
                    package_id: Some(active.package_id.clone()),
                    package_version: Some(active.package_version.clone()),
                    used_original_fallback: false,
                });
            }
        }
        Ok(ResolvedHdAsset {
            logical_id: logical_id.to_owned(),
            resolved_path: original_path.into(),
            package_id: None,
            package_version: None,
            used_original_fallback: true,
        })
    }

    pub fn uninstall(&self, package_id: &str, package_version: &str) -> Result<(), PackageError> {
        validate_component("packageId", package_id)?;
        if parse_version(package_version).is_none() {
            return Err(PackageError::InvalidManifest(format!(
                "versão inválida: {package_version}"
            )));
        }
        let packages_root = self.root.join("packages");
        let directory = self.package_directory(package_id, package_version);
        if !directory.is_dir() {
            return Err(PackageError::PackageNotInstalled {
                package_id: package_id.into(),
                version: package_version.into(),
            });
        }
        let profiles_root = self.root.join("profiles");
        if profiles_root.exists() {
            let mut profile_files = Vec::new();
            collect_profile_files(&profiles_root, &mut profile_files)?;
            for profile_path in profile_files {
                let bytes = fs::read(profile_path)?;
                if let Ok(profile) = serde_json::from_slice::<HdPackageProfile>(&bytes) {
                    let referenced = profile.active_packages.iter().any(|active| {
                        active.package_id == package_id && active.package_version == package_version
                    }) || profile.history.iter().flatten().any(|active| {
                        active.package_id == package_id && active.package_version == package_version
                    });
                    if referenced {
                        return Err(PackageError::ActivePackage {
                            package_id: package_id.into(),
                            version: package_version.into(),
                        });
                    }
                }
            }
        }
        // Não remova uma versão que ainda seja requisito mínimo de outro pacote.
        if packages_root.exists() {
            for package_entry in fs::read_dir(&packages_root)? {
                let package_entry = package_entry?;
                if !package_entry.file_type()?.is_dir()
                    || package_entry.file_name().to_string_lossy() == package_id
                {
                    continue;
                }
                for version_entry in fs::read_dir(package_entry.path())? {
                    let version_entry = version_entry?;
                    let manifest_path = version_entry.path().join("manifest.json");
                    let Ok(bytes) = fs::read(manifest_path) else {
                        continue;
                    };
                    let Ok(other) = serde_json::from_slice::<HdPackageManifest>(&bytes) else {
                        continue;
                    };
                    for dependency in other
                        .dependencies
                        .iter()
                        .filter(|dependency| dependency.package_id == package_id)
                    {
                        let removed_version_satisfies = dependency
                            .minimum_version
                            .as_ref()
                            .is_none_or(|minimum| version_at_least(package_version, minimum));
                        if !removed_version_satisfies {
                            continue;
                        }
                        let has_alternative = fs::read_dir(&packages_root.join(package_id))?
                            .filter_map(Result::ok)
                            .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_dir()))
                            .map(|entry| entry.file_name().to_string_lossy().into_owned())
                            .any(|version| {
                                version != package_version
                                    && parse_version(&version).is_some_and(|_| {
                                        dependency.minimum_version.as_ref().is_none_or(|minimum| {
                                            version_at_least(&version, minimum)
                                        })
                                    })
                            });
                        if !has_alternative {
                            return Err(PackageError::MissingDependency {
                                package_id: format!(
                                    "{package_id} (requisitado por {})",
                                    other.package_id
                                ),
                                minimum_version: dependency.minimum_version.clone(),
                            });
                        }
                    }
                }
            }
        }

        fs::remove_dir_all(&directory)?;
        let parent = packages_root.join(package_id);
        if parent.exists() && fs::read_dir(&parent)?.next().is_none() {
            fs::remove_dir(parent)?;
        }
        Ok(())
    }

    fn check_dependencies(&self, manifest: &HdPackageManifest) -> Result<(), PackageError> {
        for dependency in &manifest.dependencies {
            let versions_dir = self.root.join("packages").join(&dependency.package_id);
            let mut compatible = false;
            if versions_dir.is_dir() {
                for entry in fs::read_dir(&versions_dir)? {
                    let entry = entry?;
                    if !entry.file_type()?.is_dir() {
                        continue;
                    }
                    let installed = entry.file_name().to_string_lossy().into_owned();
                    if parse_version(&installed).is_none() {
                        continue;
                    }
                    if !dependency
                        .minimum_version
                        .as_ref()
                        .is_none_or(|minimum| version_at_least(&installed, minimum))
                    {
                        continue;
                    }
                    let manifest_path = entry.path().join("manifest.json");
                    let Ok(bytes) = fs::read(manifest_path) else {
                        continue;
                    };
                    let Ok(installed_manifest) =
                        serde_json::from_slice::<HdPackageManifest>(&bytes)
                    else {
                        continue;
                    };
                    if validate_manifest(&installed_manifest).is_ok()
                        && installed_manifest.package_id == dependency.package_id
                        && installed_manifest.package_version == installed
                    {
                        compatible = true;
                        break;
                    }
                }
            }
            if !compatible {
                return Err(PackageError::MissingDependency {
                    package_id: dependency.package_id.clone(),
                    minimum_version: dependency.minimum_version.clone(),
                });
            }
        }
        Ok(())
    }

    fn read_installed_manifest(
        &self,
        package_id: &str,
        version: &str,
    ) -> Result<HdPackageManifest, PackageError> {
        let path = self
            .package_directory(package_id, version)
            .join("manifest.json");
        if !path.exists() {
            return Err(PackageError::PackageNotInstalled {
                package_id: package_id.into(),
                version: version.into(),
            });
        }
        let manifest: HdPackageManifest = serde_json::from_slice(&fs::read(path)?)?;
        validate_manifest(&manifest)?;
        if manifest.package_id != package_id || manifest.package_version != version {
            return Err(PackageError::InvalidManifest(
                "manifesto instalado diverge do identificador/caminho".into(),
            ));
        }
        Ok(manifest)
    }

    fn package_directory(&self, package_id: &str, version: &str) -> PathBuf {
        self.root.join("packages").join(package_id).join(version)
    }

    fn profile_path(&self, game_id: &str, platform_id: &str) -> PathBuf {
        self.root
            .join("profiles")
            .join(game_id)
            .join(format!("{platform_id}.json"))
    }

    fn save_profile(&self, profile: &HdPackageProfile) -> Result<(), PackageError> {
        let path = self.profile_path(&profile.game_id, &profile.platform_id);
        let parent = path.parent().expect("profile path always has a parent");
        fs::create_dir_all(parent)?;
        let token = MANAGER_TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let temp = parent.join(format!(".profile-{}-{token}.tmp", std::process::id()));
        let backup = parent.join(format!(".profile-{}-{token}.bak", std::process::id()));
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        file.write_all(&serde_json::to_vec_pretty(profile)?)?;
        file.sync_all()?;
        drop(file);
        if path.exists() {
            fs::rename(&path, &backup)?;
            if let Err(error) = fs::rename(&temp, &path) {
                let _ = fs::rename(&backup, &path);
                let _ = fs::remove_file(&temp);
                return Err(PackageError::Io(error));
            }
            let _ = fs::remove_file(backup);
        } else {
            fs::rename(&temp, &path)?;
        }
        Ok(())
    }
}

fn push_history(profile: &mut HdPackageProfile) {
    profile.history.push(profile.active_packages.clone());
    if profile.history.len() > 32 {
        profile.history.remove(0);
    }
}

fn collect_profile_files(root: &Path, output: &mut Vec<PathBuf>) -> Result<(), PackageError> {
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let file_type = entry.file_type()?;
        if file_type.is_symlink() {
            continue;
        }
        if file_type.is_dir() {
            collect_profile_files(&entry.path(), output)?;
        } else if file_type.is_file()
            && entry
                .path()
                .extension()
                .is_some_and(|extension| extension.to_string_lossy() == "json")
        {
            output.push(entry.path());
        }
    }
    Ok(())
}
