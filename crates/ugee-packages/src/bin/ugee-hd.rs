use std::{env, fs, path::PathBuf, process::ExitCode};
use ugee_packages::{
    BuildPackageRequest, HdPackageManifest, PackageManager, build_package, scan_asset_directory,
    validate_archive,
};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("UGEE HD: {message}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> Result<(), String> {
    let mut args = env::args().skip(1);
    let command = args.next().ok_or_else(usage)?;
    match command.as_str() {
        "catalog" => {
            let source = PathBuf::from(args.next().ok_or_else(usage)?);
            let game_id = args.next().ok_or_else(usage)?;
            let platform_id = args.next().ok_or_else(usage)?;
            let output = PathBuf::from(args.next().ok_or_else(usage)?);
            if output.exists() {
                return Err(format!(
                    "arquivo de catálogo já existe: {}",
                    output.display()
                ));
            }
            let catalog = scan_asset_directory(&source, game_id, platform_id)
                .map_err(|error| error.to_string())?;
            let bytes = serde_json::to_vec_pretty(&catalog).map_err(|error| error.to_string())?;
            if let Some(parent) = output.parent().filter(|path| !path.as_os_str().is_empty()) {
                fs::create_dir_all(parent).map_err(|error| error.to_string())?;
            }
            fs::write(&output, bytes).map_err(|error| error.to_string())?;
            println!(
                "Catálogo exportado: {} | assets: {}",
                output.display(),
                catalog.assets.len()
            );
            Ok(())
        }
        "pack" => {
            let source = PathBuf::from(args.next().ok_or_else(usage)?);
            let output = PathBuf::from(args.next().ok_or_else(usage)?);
            let package_id = args.next().ok_or_else(usage)?;
            let version = args.next().ok_or_else(usage)?;
            let game_id = args.next().ok_or_else(usage)?;
            let platform_id = args.next().ok_or_else(usage)?;
            let catalog = scan_asset_directory(&source, game_id.clone(), platform_id.clone())
                .map_err(|error| error.to_string())?;
            let manifest = HdPackageManifest::new(
                package_id.clone(),
                package_id,
                version,
                game_id,
                platform_id,
            );
            let result = build_package(
                &output,
                BuildPackageRequest {
                    manifest,
                    assets: catalog.build_inputs(&source),
                },
            )
            .map_err(|error| error.to_string())?;
            println!(
                "Pacote criado: {}@{}",
                result.package_id, result.package_version
            );
            println!(
                "Arquivo: {} | assets: {}",
                output.display(),
                result.assets.len()
            );
            Ok(())
        }
        "validate" => {
            let archive = args.next().ok_or_else(usage)?;
            let report = validate_archive(archive).map_err(|error| error.to_string())?;
            println!(
                "Pacote válido: {}@{}",
                report.package_id, report.package_version
            );
            println!(
                "Assets: {} | bytes: {}",
                report.assets_checked, report.total_bytes
            );
            for check in report.checks {
                println!("- {check}");
            }
            Ok(())
        }
        "install" => {
            let archive = PathBuf::from(args.next().ok_or_else(usage)?);
            let root = PathBuf::from(args.next().ok_or_else(usage)?);
            let report = PackageManager::new(root)
                .install_archive(archive)
                .map_err(|error| error.to_string())?;
            println!(
                "{}@{} instalado em {}",
                report.package_id, report.package_version, report.destination
            );
            println!(
                "Assets: {} | bytes: {} | já instalado: {}",
                report.assets, report.total_bytes, report.already_installed
            );
            Ok(())
        }
        "list" => {
            let root = PathBuf::from(args.next().ok_or_else(usage)?);
            let packages = PackageManager::new(root)
                .list_installed()
                .map_err(|error| error.to_string())?;
            if packages.is_empty() {
                println!("Nenhum pacote HD instalado.");
            }
            for package in packages {
                println!(
                    "{}@{} — {}",
                    package.package_id, package.package_version, package.display_name
                );
            }
            Ok(())
        }
        "check-installed" => {
            let root = PathBuf::from(args.next().ok_or_else(usage)?);
            let package_id = args.next().ok_or_else(usage)?;
            let version = args.next().ok_or_else(usage)?;
            let report = PackageManager::new(root)
                .validate_installed(&package_id, &version)
                .map_err(|error| error.to_string())?;
            println!(
                "Instalação válida: {}@{} | {} assets",
                report.package_id, report.package_version, report.assets_checked
            );
            Ok(())
        }
        "activate" => {
            let root = PathBuf::from(args.next().ok_or_else(usage)?);
            let game = args.next().ok_or_else(usage)?;
            let platform = args.next().ok_or_else(usage)?;
            let package = args.next().ok_or_else(usage)?;
            let version = args.next().ok_or_else(usage)?;
            let profile = PackageManager::new(root)
                .activate(&game, &platform, &package, &version)
                .map_err(|error| error.to_string())?;
            println!(
                "Perfil {}/{}: {} pacote(s) ativo(s)",
                profile.game_id,
                profile.platform_id,
                profile.active_packages.len()
            );
            Ok(())
        }
        "deactivate" => {
            let root = PathBuf::from(args.next().ok_or_else(usage)?);
            let game = args.next().ok_or_else(usage)?;
            let platform = args.next().ok_or_else(usage)?;
            let package = args.next().ok_or_else(usage)?;
            let profile = PackageManager::new(root)
                .deactivate(&game, &platform, &package)
                .map_err(|error| error.to_string())?;
            println!(
                "Perfil atualizado: {} pacote(s) ativo(s)",
                profile.active_packages.len()
            );
            Ok(())
        }
        "rollback" => {
            let root = PathBuf::from(args.next().ok_or_else(usage)?);
            let game = args.next().ok_or_else(usage)?;
            let platform = args.next().ok_or_else(usage)?;
            let profile = PackageManager::new(root)
                .rollback(&game, &platform)
                .map_err(|error| error.to_string())?;
            println!(
                "Rollback aplicado: {} pacote(s) ativo(s)",
                profile.active_packages.len()
            );
            Ok(())
        }
        "clear-history" => {
            let root = PathBuf::from(args.next().ok_or_else(usage)?);
            let game = args.next().ok_or_else(usage)?;
            let platform = args.next().ok_or_else(usage)?;
            PackageManager::new(root)
                .clear_history(&game, &platform)
                .map_err(|error| error.to_string())?;
            println!("Histórico removido para {game}/{platform}.");
            Ok(())
        }
        "uninstall" => {
            let root = PathBuf::from(args.next().ok_or_else(usage)?);
            let package = args.next().ok_or_else(usage)?;
            let version = args.next().ok_or_else(usage)?;
            PackageManager::new(root)
                .uninstall(&package, &version)
                .map_err(|error| error.to_string())?;
            println!("Pacote removido: {package}@{version}");
            Ok(())
        }
        _ => Err(usage()),
    }
}

fn usage() -> String {
    "uso:\n  cargo run -p ugee-packages --bin ugee-hd -- catalog <pasta-assets> <game-id> <platform-id> <saida.json>\n  cargo run -p ugee-packages --bin ugee-hd -- pack <pasta-assets> <saida.ugeehd> <package-id> <versão> <game-id> <platform-id>\n  cargo run -p ugee-packages --bin ugee-hd -- validate <arquivo.ugeehd>\n  cargo run -p ugee-packages --bin ugee-hd -- install <arquivo.ugeehd> <raiz-de-dados>\n  cargo run -p ugee-packages --bin ugee-hd -- list <raiz-de-dados>\n  cargo run -p ugee-packages --bin ugee-hd -- check-installed <raiz-de-dados> <package-id> <versão>\n  cargo run -p ugee-packages --bin ugee-hd -- activate <raiz> <game-id> <platform-id> <package-id> <versão>\n  cargo run -p ugee-packages --bin ugee-hd -- deactivate <raiz> <game-id> <platform-id> <package-id>\n  cargo run -p ugee-packages --bin ugee-hd -- rollback <raiz> <game-id> <platform-id>\n  cargo run -p ugee-packages --bin ugee-hd -- clear-history <raiz> <game-id> <platform-id>\n  cargo run -p ugee-packages --bin ugee-hd -- uninstall <raiz> <package-id> <versão>".into()
}
