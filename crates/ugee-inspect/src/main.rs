use std::{env, error::Error, fs, io, path::PathBuf, process};
use ugee_apply::{ApplyOptions, apply_gamelist_draft};
use ugee_audit::{AuditOptions, audit_catalog};
use ugee_binary::BinaryInspector;
use ugee_config::parse_settings_from_file;
use ugee_domain::PlatformCatalog;
use ugee_emulator::EmulatorProfileCatalog;
use ugee_input::InputProfileCatalog;
use ugee_launch::{LaunchPlan, LaunchSelection, build_launch_plan};
use ugee_library::parse_gamelist_from_file;
use ugee_media::MediaResolver;
use ugee_platforms::parse_platforms_from_file;
use ugee_recompiler::{
    AnalysisOptions, ConsoleTarget, HostAbi, RecompileOptions, SnesMapping, analyze_file,
    inspect_container, recompile_file,
};
use ugee_reconcile::{PathComparison, ReconcileOptions, build_reconcile_plan};
use ugee_runtime::{LaunchRuntime, RuntimeBindings};
use ugee_scan::{ScanOptions, ScanResult, scan_platform};
use ugee_sync::{DraftOptions, GamelistDraft, build_gamelist_draft, serialize_gamelist_xml};

fn main() {
    if let Err(error) = run() {
        eprintln!("Erro: {error}");
        process::exit(1);
    }
}

fn run() -> Result<(), Box<dyn Error>> {
    let mut args = env::args_os().skip(1);

    let Some(command) = args.next() else {
        print_usage();
        return Err(invalid_input("informe um comando"));
    };

    match command.to_string_lossy().as_ref() {
        "platforms" => run_platforms(args.collect()),
        "settings" => run_settings(args.collect()),
        "games" => run_games(args.collect()),
        "media" => run_media(args.collect()),
        "audit" => run_audit(args.collect()),
        "scan" => run_scan(args.collect()),
        "reconcile" => run_reconcile(args.collect()),
        "draft" => run_draft(args.collect()),
        "apply" => run_apply(args.collect()),
        "plan" => run_plan(args.collect()),
        "prepare" => run_prepare(args.collect()),
        "emulators" => run_emulators(args.collect()),
        "input-check" => run_input_check(args.collect()),
        "binary" => run_binary(args.collect()),
        "container" => run_container(args.collect()),
        "analyze" => run_binary_analysis(args.collect()),
        "recompile" => run_recompile(args.collect()),
        other => {
            print_usage();
            Err(invalid_input(format!("comando desconhecido: {other}")))
        }
    }
}

fn run_platforms(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(input) = iter.next() else {
        return Err(invalid_input("informe o caminho do es_systems.cfg"));
    };

    let mut json_output: Option<PathBuf> = None;
    while let Some(argument) = iter.next() {
        if argument == "--json" {
            let Some(path) = iter.next() else {
                return Err(invalid_input("informe o caminho depois de --json"));
            };
            json_output = Some(PathBuf::from(path));
        } else {
            return Err(invalid_input(format!(
                "argumento não reconhecido: {}",
                argument.to_string_lossy()
            )));
        }
    }

    let catalog = parse_platforms_from_file(PathBuf::from(input))?;
    let stats = catalog.stats();

    println!("UGEE — inspeção de plataformas");
    println!("Plataformas: {}", stats.platform_count);
    println!("IDs distintos: {}", stats.unique_platform_ids);
    println!("Associações de emuladores: {}", stats.emulator_bindings);
    println!("Emuladores distintos: {}", stats.distinct_emulators);
    println!("Associações de núcleos: {}", stats.core_bindings);
    println!("Núcleos distintos: {}", stats.distinct_cores);
    println!(
        "Plataformas sem emuladores configurados: {}",
        stats.platforms_without_emulators
    );

    if stats.duplicate_ids.is_empty() {
        println!("IDs duplicados: nenhum");
    } else {
        println!("IDs duplicados:");
        for duplicate in &stats.duplicate_ids {
            println!("  {} ({} registros)", duplicate.id, duplicate.occurrences);
        }
    }

    if let Some(output_path) = json_output {
        write_json(&output_path, &catalog)?;
    }

    Ok(())
}

fn run_binary(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(input) = iter.next() else {
        return Err(invalid_input("informe o caminho do arquivo binário"));
    };

    let input = PathBuf::from(input);
    let mut json_output: Option<PathBuf> = None;

    while let Some(argument) = iter.next() {
        match argument.to_string_lossy().as_ref() {
            "--json" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --json"));
                };
                json_output = Some(PathBuf::from(path));
            }
            other => return Err(invalid_input(format!("argumento não reconhecido: {other}"))),
        }
    }

    let report = BinaryInspector::inspect_file(&input)?;
    let identification = &report.identification;

    println!("UGEE — inspeção binária somente de leitura");
    println!("Arquivo: {}", report.path);
    println!("Tamanho: {} bytes", report.file_size_bytes);
    println!("Formato: {}", identification.format.label());
    println!("Família: {:?}", identification.family);
    println!("Confiança: {:?}", identification.confidence);
    println!("Método: {:?}", identification.method);
    println!(
        "Arquitetura: {}",
        identification
            .architecture
            .map(|value| format!("{value:?}"))
            .unwrap_or_else(|| "não identificada".to_owned())
    );
    println!(
        "Endianness: {}",
        identification
            .endianness
            .map(|value| format!("{value:?}"))
            .unwrap_or_else(|| "não identificada".to_owned())
    );
    println!("SHA-256: {}", report.sha256);

    if !identification.evidence.is_empty() {
        println!("Evidências:");
        for evidence in &identification.evidence {
            println!("  - {}", evidence.description);
            if let Some(offset) = evidence.offset {
                println!("    Offset: 0x{offset:X}");
            }
            if let Some(signature) = &evidence.matched_bytes_hex {
                println!("    Bytes: {signature}");
            }
        }
    }

    for note in &identification.notes {
        println!("Nota: {note}");
    }
    for warning in &report.warnings {
        println!("Aviso: {warning}");
    }

    if let Some(output_path) = json_output {
        write_json(&output_path, &report)?;
    }

    println!("Arquivo de origem não foi modificado nem executado.");
    Ok(())
}

fn run_settings(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(settings_path) = iter.next() else {
        return Err(invalid_input("informe o caminho do es_settings.cfg"));
    };

    let mut systems_path: Option<PathBuf> = None;
    let mut json_output: Option<PathBuf> = None;

    while let Some(argument) = iter.next() {
        match argument.to_string_lossy().as_ref() {
            "--systems" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --systems"));
                };
                systems_path = Some(PathBuf::from(path));
            }
            "--json" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --json"));
                };
                json_output = Some(PathBuf::from(path));
            }
            other => {
                return Err(invalid_input(format!("argumento não reconhecido: {other}")));
            }
        }
    }

    let systems_path =
        systems_path.ok_or_else(|| invalid_input("o comando settings exige --systems"))?;

    let platforms = parse_platforms_from_file(systems_path)?;
    let settings = parse_settings_from_file(PathBuf::from(settings_path), &platforms)?;
    let stats = settings.stats();

    println!("UGEE — inspeção de configurações");
    println!("Configurações globais: {}", stats.global_settings);
    println!("Configurações por plataforma: {}", stats.platform_settings);
    println!("Configurações por jogo: {}", stats.game_settings);
    println!("Grupos de plataformas: {}", stats.platform_groups);
    println!("Grupos de jogos: {}", stats.game_groups);
    println!("Credenciais descartadas: {}", stats.redacted_secrets);
    if !stats.unmatched_game_platform_ids.is_empty() {
        println!(
            "IDs de plataforma ausentes no catálogo, mas preservados nos overrides de jogos: {}",
            stats.unmatched_game_platform_ids.join(", ")
        );
    }

    if let Some(output_path) = json_output {
        write_json(&output_path, &settings)?;
    }

    Ok(())
}

fn run_games(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(gamelist_path) = iter.next() else {
        return Err(invalid_input("informe o caminho do gamelist.xml"));
    };

    let mut platform_id: Option<String> = None;
    let mut systems_path: Option<PathBuf> = None;
    let mut json_output: Option<PathBuf> = None;

    while let Some(argument) = iter.next() {
        match argument.to_string_lossy().as_ref() {
            "--platform" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe o ID depois de --platform"));
                };
                platform_id = Some(value.to_string_lossy().into_owned());
            }
            "--systems" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --systems"));
                };
                systems_path = Some(PathBuf::from(path));
            }
            "--json" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --json"));
                };
                json_output = Some(PathBuf::from(path));
            }
            other => {
                return Err(invalid_input(format!("argumento não reconhecido: {other}")));
            }
        }
    }

    let platform_id =
        platform_id.ok_or_else(|| invalid_input("o comando games exige --platform <id>"))?;
    let systems_path = systems_path
        .ok_or_else(|| invalid_input("o comando games exige --systems <es_systems.cfg>"))?;

    let platforms = parse_platforms_from_file(systems_path)?;
    validate_platform(&platforms, &platform_id)?;

    let catalog = parse_gamelist_from_file(PathBuf::from(gamelist_path), platform_id)?;
    let stats = catalog.stats();

    println!("UGEE — inspeção de jogos");
    println!("Plataforma: {}", catalog.platform_id);
    println!("Entradas: {}", stats.total_entries);
    println!("Jogos: {}", stats.games);
    println!("Pastas: {}", stats.folders);
    println!("Jogos com imagem: {}", stats.games_with_image);
    println!("Jogos com vídeo: {}", stats.games_with_video);
    println!("Jogos com marquee: {}", stats.games_with_marquee);
    println!("Jogos com fanart: {}", stats.games_with_fanart);

    if !stats.duplicate_paths.is_empty() {
        println!("Caminhos duplicados:");
        for path in &stats.duplicate_paths {
            println!("  {path}");
        }
    }

    if let Some(output_path) = json_output {
        write_json(&output_path, &catalog)?;
    }

    Ok(())
}

fn run_media(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(gamelist_path) = iter.next() else {
        return Err(invalid_input("informe o caminho do gamelist.xml"));
    };

    let mut platform_id: Option<String> = None;
    let mut systems_path: Option<PathBuf> = None;
    let mut base_dir: Option<PathBuf> = None;
    let mut json_output: Option<PathBuf> = None;

    while let Some(argument) = iter.next() {
        match argument.to_string_lossy().as_ref() {
            "--platform" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe o ID depois de --platform"));
                };
                platform_id = Some(value.to_string_lossy().into_owned());
            }
            "--systems" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --systems"));
                };
                systems_path = Some(PathBuf::from(path));
            }
            "--base" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o diretório depois de --base"));
                };
                base_dir = Some(PathBuf::from(path));
            }
            "--json" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --json"));
                };
                json_output = Some(PathBuf::from(path));
            }
            other => {
                return Err(invalid_input(format!("argumento não reconhecido: {other}")));
            }
        }
    }

    let platform_id =
        platform_id.ok_or_else(|| invalid_input("o comando media exige --platform <id>"))?;
    let systems_path = systems_path
        .ok_or_else(|| invalid_input("o comando media exige --systems <es_systems.cfg>"))?;

    let platforms = parse_platforms_from_file(systems_path)?;
    validate_platform(&platforms, &platform_id)?;

    let games = parse_gamelist_from_file(PathBuf::from(&gamelist_path), platform_id)?;
    let default_base = games
        .source_file
        .as_deref()
        .and_then(|source| PathBuf::from(source).parent().map(PathBuf::from))
        .ok_or_else(|| invalid_input("não foi possível determinar a pasta-base da gamelist"))?;
    let resolver = MediaResolver::new(base_dir.unwrap_or(default_base));
    let media = resolver.resolve_catalog(&games)?;
    let stats = media.stats();

    println!("UGEE — inspeção de mídias");
    println!("Plataforma: {}", media.platform_id);
    println!("Entradas com mídia: {}", stats.entries_with_media);
    println!("Referências de mídia: {}", stats.total_assets);
    println!("Arquivos encontrados: {}", stats.files);
    println!("Diretórios: {}", stats.directories);
    println!("Não encontrados: {}", stats.missing);
    println!("Sem acesso: {}", stats.inaccessible);
    println!("Outros tipos: {}", stats.other);

    if !stats.by_type.is_empty() {
        println!("Por tipo:");
        for (media_type, count) in &stats.by_type {
            println!("  {media_type}: {count}");
        }
    }

    if let Some(output_path) = json_output {
        write_json(&output_path, &media)?;
    }

    Ok(())
}

fn run_audit(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(gamelist_path) = iter.next() else {
        return Err(invalid_input("informe o caminho do gamelist.xml"));
    };

    let mut platform_id: Option<String> = None;
    let mut base_dir: Option<PathBuf> = None;
    let mut check_game_paths = true;
    let mut check_media_references = true;
    let mut json_output: Option<PathBuf> = None;

    while let Some(argument) = iter.next() {
        match argument.to_string_lossy().as_ref() {
            "--platform" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe o ID depois de --platform"));
                };
                platform_id = Some(value.to_string_lossy().into_owned());
            }
            "--base" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe o diretório depois de --base"));
                };
                base_dir = Some(PathBuf::from(value));
            }
            "--skip-game-paths" => check_game_paths = false,
            "--skip-media" => check_media_references = false,
            "--json" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --json"));
                };
                json_output = Some(PathBuf::from(value));
            }
            other => {
                return Err(invalid_input(format!("argumento não reconhecido: {other}")));
            }
        }
    }

    let platform_id =
        platform_id.ok_or_else(|| invalid_input("o comando audit exige --platform <id>"))?;
    if !check_game_paths && !check_media_references {
        return Err(invalid_input(
            "a auditoria precisa verificar caminhos de jogos, mídias ou ambos",
        ));
    }

    let gamelist_path = PathBuf::from(gamelist_path);
    let games = parse_gamelist_from_file(&gamelist_path, platform_id)?;
    let default_base = gamelist_path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| std::path::Path::new("."));
    let base_dir = base_dir.unwrap_or_else(|| default_base.to_path_buf());
    let options = AuditOptions {
        check_game_paths,
        check_media_references,
    };
    let report = audit_catalog(&games, &base_dir, &options);
    let stats = &report.stats;

    println!("UGEE — auditoria de integridade da biblioteca");
    println!("Plataforma: {}", report.platform_id);
    println!("Diretório-base: {}", report.base_directory);
    println!("Jogos verificados: {}", stats.games_checked);
    println!("Arquivos de jogos encontrados: {}", stats.game_files_found);
    println!("Arquivos de jogos ausentes: {}", stats.game_files_missing);
    println!(
        "Caminhos de jogos inacessíveis: {}",
        stats.game_files_inaccessible
    );
    println!(
        "Caminhos de jogos apontando para diretórios: {}",
        stats.game_paths_directories
    );
    println!(
        "Caminhos de jogos de tipo inesperado: {}",
        stats.game_paths_other
    );
    println!("Caminhos de jogos inválidos: {}", stats.game_paths_invalid);
    println!(
        "Caminhos de jogos duplicados: {}",
        stats.duplicate_game_paths
    );
    println!(
        "Referências de mídia verificadas: {}",
        stats.media_references_checked
    );
    println!("Arquivos de mídia encontrados: {}", stats.media_files_found);
    println!("Mídias ausentes: {}", stats.media_missing);
    println!(
        "Mídias apontando para diretórios: {}",
        stats.media_directories
    );
    println!("Mídias inacessíveis: {}", stats.media_inaccessible);
    println!("Mídias de tipo inesperado: {}", stats.media_other);
    println!(
        "Referências de mídia inválidas: {}",
        stats.media_paths_invalid
    );
    println!(
        "Ocorrências: {} ({} erros, {} avisos)",
        stats.findings, stats.errors, stats.warnings
    );

    for finding in &report.findings {
        let severity = match finding.severity {
            ugee_audit::AuditSeverity::Error => "ERRO",
            ugee_audit::AuditSeverity::Warning => "AVISO",
        };
        let media_label = finding
            .reference_type
            .as_deref()
            .map(|kind| format!(" [{kind}]"))
            .unwrap_or_default();
        println!(
            "[{severity}] entrada {}{} — {} — {}",
            finding.entry_index + 1,
            media_label,
            finding.original_path,
            finding.message
        );
    }

    if let Some(output_path) = json_output {
        write_json(&output_path, &report)?;
    }

    println!("Auditoria somente de leitura: nenhum arquivo foi modificado.");
    Ok(())
}

fn run_scan(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(systems_input) = iter.next() else {
        return Err(invalid_input("informe o caminho do es_systems.cfg"));
    };

    let mut platform_id: Option<String> = None;
    let mut platform_key: Option<String> = None;
    let mut root_dir: Option<PathBuf> = None;
    let mut recursive = false;
    let mut include_hidden = false;
    let mut max_depth: Option<usize> = None;
    let mut json_output: Option<PathBuf> = None;

    while let Some(argument) = iter.next() {
        match argument.to_string_lossy().as_ref() {
            "--platform" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe o ID depois de --platform"));
                };
                platform_id = Some(value.to_string_lossy().into_owned());
            }
            "--platform-key" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe a chave depois de --platform-key"));
                };
                platform_key = Some(value.to_string_lossy().into_owned());
            }
            "--root" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe o diretório depois de --root"));
                };
                root_dir = Some(PathBuf::from(value));
            }
            "--recursive" => recursive = true,
            "--include-hidden" => include_hidden = true,
            "--max-depth" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe um número depois de --max-depth"));
                };
                max_depth = Some(
                    value
                        .to_string_lossy()
                        .parse::<usize>()
                        .map_err(|_| invalid_input("--max-depth exige um inteiro não negativo"))?,
                );
            }
            "--json" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --json"));
                };
                json_output = Some(PathBuf::from(value));
            }
            other => {
                return Err(invalid_input(format!("argumento não reconhecido: {other}")));
            }
        }
    }

    let platform_id =
        platform_id.ok_or_else(|| invalid_input("o comando scan exige --platform <id>"))?;
    let root_dir =
        root_dir.ok_or_else(|| invalid_input("o comando scan exige --root <diretorio>"))?;

    let platforms = parse_platforms_from_file(PathBuf::from(systems_input))?;
    let matching = platforms
        .platforms
        .iter()
        .filter(|platform| platform.id == platform_id)
        .collect::<Vec<_>>();

    let platform = if let Some(key) = platform_key.as_deref() {
        matching
            .iter()
            .copied()
            .find(|platform| platform.stable_key() == key)
            .ok_or_else(|| {
                invalid_input(format!(
                    "nenhuma plataforma '{platform_id}' corresponde à chave '{key}'"
                ))
            })?
    } else {
        match matching.as_slice() {
            [] => {
                return Err(invalid_input(format!(
                    "a plataforma '{platform_id}' não existe no es_systems.cfg"
                )));
            }
            [platform] => *platform,
            _ => {
                return Err(invalid_input(format!(
                    "o ID '{platform_id}' é ambíguo; informe --platform-key"
                )));
            }
        }
    };

    let options = ScanOptions {
        recursive,
        include_hidden,
        max_depth,
    };
    let result = scan_platform(platform, &root_dir, &options)?;

    println!("UGEE — varredura de biblioteca");
    println!("Plataforma: {} ({})", platform.full_name, platform.id);
    println!("Diretório: {}", root_dir.display());
    println!(
        "Diretórios examinados: {}",
        result.stats.directories_scanned
    );
    println!("Arquivos examinados: {}", result.stats.files_examined);
    println!("Jogos encontrados: {}", result.stats.games_found);
    println!(
        "Arquivos com extensão não aceita: {}",
        result.stats.unsupported_files
    );
    println!(
        "Entradas ocultas ignoradas: {}",
        result.stats.hidden_entries_skipped
    );
    println!(
        "Links simbólicos ignorados: {}",
        result.stats.symbolic_links_skipped
    );
    println!("Erros de leitura: {}", result.stats.read_errors);

    for diagnostic in &result.diagnostics {
        eprintln!(
            "Aviso: {} — {}",
            diagnostic.path.display(),
            diagnostic.message
        );
    }

    if let Some(output_path) = json_output {
        write_json(&output_path, &result)?;
    }

    println!("Nenhum arquivo foi modificado; nenhum processo foi iniciado.");
    Ok(())
}

fn run_reconcile(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(gamelist_input) = iter.next() else {
        return Err(invalid_input("informe o caminho do gamelist.xml"));
    };
    let Some(scan_input) = iter.next() else {
        return Err(invalid_input("informe o JSON gerado pelo comando scan"));
    };

    let mut comparison = PathComparison::CaseInsensitive;
    let mut json_output: Option<PathBuf> = None;

    while let Some(argument) = iter.next() {
        match argument.to_string_lossy().as_ref() {
            "--case-sensitive" => comparison = PathComparison::Exact,
            "--json" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --json"));
                };
                json_output = Some(PathBuf::from(path));
            }
            other => {
                return Err(invalid_input(format!("argumento não reconhecido: {other}")));
            }
        }
    }

    let scan_bytes = fs::read(PathBuf::from(scan_input))?;
    let scan_result: ScanResult = serde_json::from_slice(&scan_bytes)?;
    let existing = parse_gamelist_from_file(
        PathBuf::from(gamelist_input),
        scan_result.catalog.platform_id.clone(),
    )?;

    let options = ReconcileOptions {
        path_comparison: comparison,
    };
    let plan = build_reconcile_plan(&existing, &scan_result.catalog, &options)?;
    let stats = &plan.stats;

    println!("UGEE — plano de reconciliação");
    println!("Plataforma: {}", plan.platform_id);
    println!("Jogos na gamelist: {}", stats.existing_games);
    println!("Jogos encontrados pelo scanner: {}", stats.scanned_games);
    println!("Correspondentes: {}", stats.matched);
    println!("Novos jogos: {}", stats.added);
    println!("Não encontrados: {}", stats.missing);
    println!("Conflitos: {}", stats.conflicts);
    println!("Nenhum arquivo foi modificado.");

    if let Some(output_path) = json_output {
        write_json(&output_path, &plan)?;
    }

    Ok(())
}

fn run_draft(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(gamelist_input) = iter.next() else {
        return Err(invalid_input("informe o caminho do gamelist.xml"));
    };
    let Some(scan_input) = iter.next() else {
        return Err(invalid_input("informe o JSON gerado pelo comando scan"));
    };

    let mut comparison = PathComparison::CaseInsensitive;
    let mut keep_missing = true;
    let mut xml_output: Option<PathBuf> = None;
    let mut json_output: Option<PathBuf> = None;

    while let Some(argument) = iter.next() {
        match argument.to_string_lossy().as_ref() {
            "--case-sensitive" => comparison = PathComparison::Exact,
            "--drop-missing" => keep_missing = false,
            "--output" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --output"));
                };
                xml_output = Some(PathBuf::from(path));
            }
            "--json" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --json"));
                };
                json_output = Some(PathBuf::from(path));
            }
            other => {
                return Err(invalid_input(format!("argumento não reconhecido: {other}")));
            }
        }
    }

    let xml_output = xml_output
        .ok_or_else(|| invalid_input("o comando draft exige --output <gamelist.proposta.xml>"))?;
    let json_output = json_output.ok_or_else(|| {
        invalid_input("o comando draft exige --json <resumo.json> para permitir aplicação segura")
    })?;

    // Não substitui o XML original nem qualquer destino já existente.
    if xml_output.exists() {
        return Err(invalid_input(format!(
            "o arquivo de saída já existe; escolha outro nome: {}",
            xml_output.display()
        )));
    }
    if json_output.exists() {
        return Err(invalid_input(format!(
            "o arquivo JSON de saída já existe; escolha outro nome: {}",
            json_output.display()
        )));
    }

    let scan_bytes = fs::read(PathBuf::from(scan_input))?;
    let scan_result: ScanResult = serde_json::from_slice(&scan_bytes)?;
    if keep_missing && scan_result.stats.read_errors > 0 {
        eprintln!(
            "Aviso: o scanner registrou {} erro(s) de leitura; jogos ausentes serão mantidos na proposta.",
            scan_result.stats.read_errors
        );
    }
    if !keep_missing && scan_result.stats.read_errors > 0 {
        return Err(invalid_input(format!(
            "não é seguro usar --drop-missing: o scanner registrou {} erro(s) de leitura; corrija a varredura ou gere a proposta mantendo ausentes",
            scan_result.stats.read_errors
        )));
    }
    let existing = parse_gamelist_from_file(
        PathBuf::from(gamelist_input),
        scan_result.catalog.platform_id.clone(),
    )?;

    let reconcile_options = ReconcileOptions {
        path_comparison: comparison,
    };
    let reconcile_plan = build_reconcile_plan(&existing, &scan_result.catalog, &reconcile_options)?;

    let draft = build_gamelist_draft(
        &existing,
        &scan_result.catalog,
        &reconcile_plan,
        &DraftOptions { keep_missing },
    )?;
    let xml = serialize_gamelist_xml(&draft.catalog);

    // create_new é intencional: mesmo em caso de engano no caminho, o comando
    // jamais sobrescreve um arquivo existente.
    write_new_file(&xml_output, xml.as_bytes())?;

    println!("UGEE — proposta de atualização da gamelist");
    println!("Plataforma: {}", draft.catalog.platform_id);
    println!(
        "Correspondentes preservados: {}",
        draft.stats.matched_preserved
    );
    println!("Novos jogos incluídos: {}", draft.stats.added_included);
    println!("Jogos ausentes mantidos: {}", draft.stats.missing_retained);
    println!("Jogos ausentes omitidos: {}", draft.stats.missing_omitted);
    println!("Pastas preservadas: {}", draft.stats.folders_preserved);
    println!("Total de jogos na proposta: {}", draft.stats.output_games);
    println!(
        "Total de entradas na proposta: {}",
        draft.stats.output_entries
    );
    println!("XML proposto: {}", xml_output.display());
    println!("O gamelist.xml original não foi alterado.");

    write_new_json(&json_output, &draft)?;
    println!("Resumo JSON: {}", json_output.display());

    Ok(())
}

fn write_new_file(path: &PathBuf, bytes: &[u8]) -> Result<(), Box<dyn Error>> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    std::io::Write::write_all(&mut file, bytes)?;
    Ok(())
}

fn write_new_json<T: serde::Serialize>(path: &PathBuf, value: &T) -> Result<(), Box<dyn Error>> {
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(path)?;
    serde_json::to_writer_pretty(&mut file, value)?;
    std::io::Write::write_all(&mut file, b"\n")?;
    Ok(())
}

fn run_apply(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(target_input) = iter.next() else {
        return Err(invalid_input("informe o gamelist.xml original"));
    };
    let Some(proposal_input) = iter.next() else {
        return Err(invalid_input("informe o XML da proposta"));
    };
    let Some(draft_input) = iter.next() else {
        return Err(invalid_input("informe o JSON resumo da proposta"));
    };

    let mut backup_path: Option<PathBuf> = None;
    while let Some(argument) = iter.next() {
        match argument.to_string_lossy().as_ref() {
            "--backup" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --backup"));
                };
                backup_path = Some(PathBuf::from(path));
            }
            other => {
                return Err(invalid_input(format!("argumento não reconhecido: {other}")));
            }
        }
    }

    let draft_bytes = fs::read(PathBuf::from(draft_input))?;
    let draft: GamelistDraft = serde_json::from_slice(&draft_bytes)?;
    if draft.source_snapshot.is_none() {
        return Err(invalid_input(
            "este JSON não contém o snapshot da origem; gere novamente a proposta com a versão atual do UGEE",
        ));
    }

    let proposal_bytes = fs::read(PathBuf::from(proposal_input))?;
    let report = apply_gamelist_draft(
        PathBuf::from(target_input),
        &proposal_bytes,
        &draft,
        &ApplyOptions { backup_path },
    )?;

    println!("UGEE — aplicação segura da proposta");
    println!("Destino atualizado: {}", report.target_path);
    println!("Backup criado: {}", report.backup_path);
    println!("Jogos instalados: {}", report.games);
    println!("Entradas instaladas: {}", report.entries);
    println!("Bytes gravados: {}", report.bytes_written);

    if let Some(recovery_path) = report.recovery_path {
        eprintln!(
            "Aviso: um arquivo temporário de recuperação permaneceu no caminho: {recovery_path}"
        );
    }

    println!("A proposta foi aplicada após validar a origem e o XML.");
    Ok(())
}

fn run_plan(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(systems_input) = iter.next() else {
        return Err(invalid_input("informe o caminho do es_systems.cfg"));
    };
    let Some(gamelist_input) = iter.next() else {
        return Err(invalid_input("informe o caminho do gamelist.xml"));
    };

    let mut platform_id: Option<String> = None;
    let mut platform_key: Option<String> = None;
    let mut rom_path: Option<String> = None;
    let mut emulator_id: Option<String> = None;
    let mut core_id: Option<String> = None;
    let mut json_output: Option<PathBuf> = None;

    while let Some(argument) = iter.next() {
        match argument.to_string_lossy().as_ref() {
            "--platform" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe o ID depois de --platform"));
                };
                platform_id = Some(value.to_string_lossy().into_owned());
            }
            "--platform-key" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe a chave depois de --platform-key"));
                };
                platform_key = Some(value.to_string_lossy().into_owned());
            }
            "--rom" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --rom"));
                };
                rom_path = Some(value.to_string_lossy().into_owned());
            }
            "--emulator" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe o ID depois de --emulator"));
                };
                emulator_id = Some(value.to_string_lossy().into_owned());
            }
            "--core" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe o ID depois de --core"));
                };
                core_id = Some(value.to_string_lossy().into_owned());
            }
            "--json" => {
                let Some(value) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --json"));
                };
                json_output = Some(PathBuf::from(value));
            }
            other => {
                return Err(invalid_input(format!("argumento não reconhecido: {other}")));
            }
        }
    }

    let platform_id =
        platform_id.ok_or_else(|| invalid_input("o comando plan exige --platform <id>"))?;
    let rom_path = rom_path.ok_or_else(|| invalid_input("o comando plan exige --rom <caminho>"))?;
    let emulator_id =
        emulator_id.ok_or_else(|| invalid_input("o comando plan exige --emulator <id>"))?;

    let platforms = parse_platforms_from_file(PathBuf::from(systems_input))?;
    let matching_platforms = platforms
        .platforms
        .iter()
        .filter(|platform| platform.id == platform_id)
        .collect::<Vec<_>>();

    let platform = if let Some(key) = platform_key.as_deref() {
        matching_platforms
            .iter()
            .copied()
            .find(|platform| platform.stable_key() == key)
            .ok_or_else(|| {
                invalid_input(format!(
                    "nenhuma plataforma '{platform_id}' corresponde à chave '{key}'"
                ))
            })?
    } else {
        match matching_platforms.as_slice() {
            [] => {
                return Err(invalid_input(format!(
                    "a plataforma '{platform_id}' não existe no es_systems.cfg"
                )));
            }
            [platform] => *platform,
            matches => {
                let keys = matches
                    .iter()
                    .map(|platform| platform.stable_key())
                    .collect::<Vec<_>>()
                    .join(" | ");
                return Err(invalid_input(format!(
                    "o ID '{platform_id}' é ambíguo; informe --platform-key com uma destas chaves: {keys}"
                )));
            }
        }
    };

    let games = parse_gamelist_from_file(PathBuf::from(gamelist_input), platform_id.clone())?;
    let matching_games = games
        .entries
        .iter()
        .filter(|game| game.path == rom_path)
        .collect::<Vec<_>>();

    let game = match matching_games.as_slice() {
        [] => {
            return Err(invalid_input(format!(
                "o caminho '{rom_path}' não foi encontrado na gamelist da plataforma '{platform_id}'"
            )));
        }
        [game] => *game,
        _ => {
            return Err(invalid_input(format!(
                "o caminho '{rom_path}' aparece mais de uma vez na gamelist; a entrada precisa ser desambiguada"
            )));
        }
    };

    let selection = LaunchSelection::new(emulator_id, core_id);
    let plan = build_launch_plan(platform, game, &selection)?;

    println!("UGEE — plano de execução");
    println!("Plataforma: {}", plan.platform_id);
    println!("Chave: {}", plan.platform_key);
    println!(
        "Jogo: {}",
        plan.game_name.as_deref().unwrap_or(&plan.game_path)
    );
    println!("ROM: {}", plan.game_path);
    println!("Emulador: {}", plan.emulator_id);
    println!(
        "Núcleo: {}",
        plan.core_id.as_deref().unwrap_or("(não aplicável)")
    );
    println!("Origem do comando: {:?}", plan.command_template_source);
    println!("Estado dos vínculos: {:?}", plan.readiness);

    if !plan.warnings.is_empty() {
        println!("Avisos:");
        for warning in &plan.warnings {
            println!("  {warning:?}");
        }
    }

    if let Some(output_path) = json_output {
        write_json(&output_path, &plan)?;
    }

    println!("Nenhum processo foi iniciado.");
    Ok(())
}

fn run_prepare(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(plan_input) = iter.next() else {
        return Err(invalid_input("informe o caminho do JSON do plano"));
    };

    let mut runtime_bindings = RuntimeBindings::new();
    let mut json_output: Option<PathBuf> = None;

    while let Some(argument) = iter.next() {
        match argument.to_string_lossy().as_ref() {
            "--set" => {
                let Some(specification) = iter.next() else {
                    return Err(invalid_input("informe PLACEHOLDER=VALOR depois de --set"));
                };
                let specification = specification.to_string_lossy();
                let (name, value) = specification
                    .split_once('=')
                    .ok_or_else(|| invalid_input("--set exige o formato PLACEHOLDER=VALOR"))?;
                if name.trim().is_empty() {
                    return Err(invalid_input("o nome do placeholder não pode ser vazio"));
                }
                runtime_bindings.insert(name, value);
            }
            "--json" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --json"));
                };
                json_output = Some(PathBuf::from(path));
            }
            other => {
                return Err(invalid_input(format!("argumento não reconhecido: {other}")));
            }
        }
    }

    let plan_bytes = fs::read(PathBuf::from(plan_input))?;
    let plan: LaunchPlan = serde_json::from_slice(&plan_bytes)?;
    let prepared = LaunchRuntime::prepare(&plan, &runtime_bindings)?;

    println!("UGEE — comando preparado");
    println!("Plataforma: {}", prepared.platform_id);
    println!("Jogo: {}", prepared.game_path);
    println!("Emulador: {}", prepared.emulator_id);
    println!("Executável: {}", prepared.program);
    for (index, argument) in prepared.args.iter().enumerate() {
        println!("Argumento {}: {}", index + 1, argument);
    }
    println!("Nenhum processo foi iniciado.");

    if let Some(output_path) = json_output {
        write_json(&output_path, &prepared)?;
    }

    Ok(())
}

fn run_emulators(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(input) = iter.next() else {
        return Err(invalid_input(
            "informe o caminho do JSON de perfis de emuladores",
        ));
    };
    let mut json_output = None;
    while let Some(argument) = iter.next() {
        match argument.to_string_lossy().as_ref() {
            "--json" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --json"));
                };
                json_output = Some(PathBuf::from(path));
            }
            other => return Err(invalid_input(format!("argumento não reconhecido: {other}"))),
        }
    }

    let catalog = EmulatorProfileCatalog::load_json(PathBuf::from(input))?;
    let core_restrictions: usize = catalog
        .profiles()
        .iter()
        .map(|profile| profile.supported_cores.len())
        .sum();
    println!("UGEE — perfis de emuladores");
    println!("Perfis válidos: {}", catalog.profiles().len());
    for profile in catalog.profiles() {
        println!("  {} — {}", profile.id, profile.display_name);
    }
    println!("Restrições de núcleos: {core_restrictions}");

    if let Some(path) = json_output {
        write_json(&path, &catalog)?;
    }
    Ok(())
}

fn run_input_check(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(input) = iter.next() else {
        return Err(invalid_input(
            "informe o caminho do JSON de perfis de controle",
        ));
    };
    let mut json_output = None;
    while let Some(argument) = iter.next() {
        match argument.to_string_lossy().as_ref() {
            "--json" => {
                let Some(path) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --json"));
                };
                json_output = Some(PathBuf::from(path));
            }
            other => return Err(invalid_input(format!("argumento não reconhecido: {other}"))),
        }
    }

    let catalog = InputProfileCatalog::load_json(PathBuf::from(input))?;
    let total_bindings: usize = catalog
        .profiles()
        .iter()
        .map(|profile| profile.bindings.len())
        .sum();
    println!("UGEE — validação de perfis de controle");
    println!("Perfis válidos: {}", catalog.profiles().len());
    println!("Mapeamentos validados: {total_bindings}");
    println!("Dispositivos físicos acessados: 0");

    if let Some(path) = json_output {
        write_json(&path, &catalog)?;
    }
    Ok(())
}

fn parse_console_target(value: &str) -> Result<ConsoleTarget, Box<dyn Error>> {
    match value.to_ascii_lowercase().as_str() {
        "snes" => Ok(ConsoleTarget::Snes),
        "psx" | "playstation" => Ok(ConsoleTarget::Psx),
        "atari2600" | "atari-2600" | "a26" => Ok(ConsoleTarget::Atari2600),
        _ => Err(invalid_input(format!(
            "alvo inválido '{value}'; use snes, psx ou atari2600"
        ))),
    }
}

fn parse_snes_mapping(value: &str) -> Result<SnesMapping, Box<dyn Error>> {
    match value.to_ascii_lowercase().as_str() {
        "lorom" | "lo-rom" => Ok(SnesMapping::LoRom),
        "hirom" | "hi-rom" => Ok(SnesMapping::HiRom),
        "exhirom" | "ex-hirom" => Ok(SnesMapping::ExHiRom),
        _ => Err(invalid_input(format!("mapeamento SNES inválido '{value}'"))),
    }
}

fn run_container(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(input) = iter.next() else {
        return Err(invalid_input(
            "informe o caminho do container CUE, ISO, CHD ou PBP",
        ));
    };
    let mut json_output = None;
    while let Some(arg) = iter.next() {
        if arg == "--json" {
            let Some(path) = iter.next() else {
                return Err(invalid_input("informe o caminho depois de --json"));
            };
            json_output = Some(PathBuf::from(path));
        } else {
            return Err(invalid_input(format!(
                "argumento não reconhecido: {}",
                arg.to_string_lossy()
            )));
        }
    }
    let report = inspect_container(PathBuf::from(input))?;
    println!("UGEE — inventário de container");
    println!("Arquivo: {}", report.source);
    println!("Tipo: {:?}", report.kind);
    println!("Tamanho: {} bytes", report.file_size);
    if let Some(sector) = report.logical_sector_size {
        println!("Setor lógico: {sector} bytes");
    }
    println!("Faixas: {}", report.tracks.len());
    for track in &report.tracks {
        println!(
            "  Track {:02}: {} — {} ({})",
            track.number,
            track.mode,
            track.file,
            if track.file_exists {
                "presente"
            } else {
                "ausente"
            }
        );
    }
    println!("Arquivos ISO: {}", report.files.len());
    for file in report.files.iter().take(40) {
        println!(
            "  {}{} — LBA {}, {} bytes",
            if file.is_directory { "[DIR] " } else { "" },
            file.path,
            file.extent_lba,
            file.size_bytes
        );
    }
    for section in &report.sections {
        println!(
            "  Seção {} — offset 0x{:X}, {} bytes",
            section.0, section.1, section.2
        );
    }
    for warning in &report.warnings {
        println!("Aviso: {warning}");
    }
    if let Some(path) = json_output {
        write_json(&path, &report)?;
    }
    Ok(())
}

fn run_binary_analysis(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(input) = iter.next() else {
        return Err(invalid_input("informe o caminho da ROM ou executável"));
    };
    let mut target = None;
    let mut json_output = None;
    let mut options = AnalysisOptions::for_target(ConsoleTarget::Psx);
    while let Some(arg) = iter.next() {
        let name = arg.to_string_lossy();
        match name.as_ref() {
            "--target" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input(
                        "informe snes, psx ou atari2600 depois de --target",
                    ));
                };
                let t = parse_console_target(&v.to_string_lossy())?;
                target = Some(t);
                options = AnalysisOptions::for_target(t);
            }
            "--mapping" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe lorom, hirom ou exhirom"));
                };
                options.snes_mapping_override = Some(parse_snes_mapping(&v.to_string_lossy())?);
            }
            "--a-width" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe 8 ou 16"));
                };
                options.snes_accumulator_8bit = parse_width(&v.to_string_lossy())? == 8;
            }
            "--x-width" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe 8 ou 16"));
                };
                options.snes_index_8bit = parse_width(&v.to_string_lossy())? == 8;
            }
            "--native-mode" => options.snes_emulation_mode = false,
            "--max-code-bytes" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe um limite de bytes"));
                };
                options.max_code_bytes = v.to_string_lossy().parse()?;
            }
            "--max-instructions" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe um limite de instruções"));
                };
                options.max_instructions = v.to_string_lossy().parse()?;
            }
            "--json" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --json"));
                };
                json_output = Some(PathBuf::from(v));
            }
            _ => return Err(invalid_input(format!("argumento não reconhecido: {name}"))),
        }
    }
    let target = target.ok_or_else(|| {
        invalid_input("informe --target snes, --target psx ou --target atari2600")
    })?;
    let report = analyze_file(PathBuf::from(input), &options)?;
    println!("UGEE — análise binária/recompilação estática");
    println!("Alvo: {:?}", target);
    println!("Entrada: 0x{:X}", report.program_image.entry_point);
    println!("Arquitetura: {}", report.isa.name);
    println!("Instruções decodificadas: {}", report.instructions.len());
    println!("Blocos básicos: {}", report.basic_blocks.len());
    println!("Símbolos: {}", report.symbols.len());
    println!("Seções: {}", report.program_image.sections.len());
    if let Some(container) = &report.container {
        println!(
            "Container: {:?}; arquivos indexados: {}",
            container.kind,
            container.files.len()
        );
    }
    for warning in &report.warnings {
        println!("Aviso: {warning}");
    }
    if let Some(path) = json_output {
        write_json(&path, &report)?;
    }
    Ok(())
}

fn parse_width(value: &str) -> Result<u8, Box<dyn Error>> {
    match value {
        "8" => Ok(8),
        "16" => Ok(16),
        _ => Err(invalid_input("largura deve ser 8 ou 16")),
    }
}

fn run_recompile(args: Vec<std::ffi::OsString>) -> Result<(), Box<dyn Error>> {
    let mut iter = args.into_iter();
    let Some(input) = iter.next() else {
        return Err(invalid_input("informe o caminho da ROM ou executável"));
    };
    let mut target = None;
    let mut output = None;
    let mut json_output = None;
    let mut abi = HostAbi::WindowsX64;
    let mut options = AnalysisOptions::for_target(ConsoleTarget::Psx);
    while let Some(arg) = iter.next() {
        let name = arg.to_string_lossy();
        match name.as_ref() {
            "--target" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe snes, psx ou atari2600"));
                };
                let t = parse_console_target(&v.to_string_lossy())?;
                target = Some(t);
                options = AnalysisOptions::for_target(t);
            }
            "--output" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe o diretório depois de --output"));
                };
                output = Some(PathBuf::from(v));
            }
            "--abi" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe windows_x64 ou system_v"));
                };
                abi = match v.to_string_lossy().to_ascii_lowercase().as_str() {
                    "windows" | "windows_x64" => HostAbi::WindowsX64,
                    "sysv" | "system_v" => HostAbi::SystemV,
                    _ => return Err(invalid_input("ABI deve ser windows_x64 ou system_v")),
                };
            }
            "--mapping" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe lorom, hirom ou exhirom"));
                };
                options.snes_mapping_override = Some(parse_snes_mapping(&v.to_string_lossy())?);
            }
            "--a-width" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe 8 ou 16"));
                };
                options.snes_accumulator_8bit = parse_width(&v.to_string_lossy())? == 8;
            }
            "--x-width" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe 8 ou 16"));
                };
                options.snes_index_8bit = parse_width(&v.to_string_lossy())? == 8;
            }
            "--native-mode" => options.snes_emulation_mode = false,
            "--max-code-bytes" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe um limite de bytes"));
                };
                options.max_code_bytes = v.to_string_lossy().parse()?;
            }
            "--max-instructions" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe um limite de instruções"));
                };
                options.max_instructions = v.to_string_lossy().parse()?;
            }
            "--json" => {
                let Some(v) = iter.next() else {
                    return Err(invalid_input("informe o caminho depois de --json"));
                };
                json_output = Some(PathBuf::from(v));
            }
            _ => return Err(invalid_input(format!("argumento não reconhecido: {name}"))),
        }
    }
    let target = target.ok_or_else(|| {
        invalid_input("informe --target snes, --target psx ou --target atari2600")
    })?;
    let output = output.ok_or_else(|| invalid_input("informe --output <diretório>"))?;
    let result = recompile_file(
        PathBuf::from(input),
        &RecompileOptions {
            analysis: options,
            host_abi: abi,
            output,
        },
    )?;
    println!("UGEE — recompilação de blocos nativos");
    println!("Alvo: {:?}", target);
    println!("Blocos nativos: {}", result.native_blocks);
    println!(
        "Blocos no interpretador de referência: {}",
        result.fallback_blocks
    );
    println!("Código gerado: {} bytes", result.native_code_bytes);
    println!("Diretório: {}", result.output_directory);
    println!("SHA-256 da origem: {}", result.source_sha256);
    if let Some(path) = json_output {
        write_json(&path, &result)?;
    }
    Ok(())
}

fn validate_platform(platforms: &PlatformCatalog, platform_id: &str) -> Result<(), Box<dyn Error>> {
    let matches = platforms.find_all_by_id(platform_id).count();

    match matches {
        0 => Err(invalid_input(format!(
            "a plataforma '{platform_id}' não existe no es_systems.cfg"
        ))),
        1 => Ok(()),
        count => {
            eprintln!(
                "Aviso: o ID '{platform_id}' aparece {count} vezes no catálogo; a gamelist será associada pelo ID lógico."
            );
            Ok(())
        }
    }
}

fn write_json<T: serde::Serialize>(output_path: &PathBuf, value: &T) -> Result<(), Box<dyn Error>> {
    let json = serde_json::to_vec_pretty(value)?;
    fs::write(output_path, json)?;
    println!("JSON exportado: {}", output_path.display());
    Ok(())
}

fn invalid_input(message: impl Into<String>) -> Box<dyn Error> {
    Box::new(io::Error::new(io::ErrorKind::InvalidInput, message.into()))
}

fn print_usage() {
    eprintln!(
        "Uso:\n  ugee-inspect platforms <es_systems.cfg> [--json <saida.json>]\n  ugee-inspect settings <es_settings.cfg> --systems <es_systems.cfg> [--json <saida.json>]\n  ugee-inspect games <gamelist.xml> --platform <id> --systems <es_systems.cfg> [--json <saida.json>]\n  ugee-inspect media <gamelist.xml> --platform <id> --systems <es_systems.cfg> [--base <diretorio>] [--json <saida.json>]
  ugee-inspect audit <gamelist.xml> --platform <id> [--base <diretorio>] [--skip-game-paths] [--skip-media] [--json <relatorio.json>]\n  ugee-inspect scan <es_systems.cfg> --platform <id> [--platform-key <chave>] --root <diretorio> [--recursive] [--max-depth <n>] [--include-hidden] [--json <saida.json>]\n  ugee-inspect reconcile <gamelist.xml> <scan.json> [--case-sensitive] [--json <saida.json>]\n  ugee-inspect draft <gamelist.xml> <scan.json> --output <gamelist.proposta.xml> [--case-sensitive] [--drop-missing] --json <resumo.json>\n  ugee-inspect apply <gamelist.xml> <proposta.xml> <resumo.json> [--backup <backup.xml>]\n  ugee-inspect plan <es_systems.cfg> <gamelist.xml> --platform <id> [--platform-key <chave>] --rom <caminho> --emulator <id> [--core <id>] [--json <saida.json>]\n  ugee-inspect prepare <plano.json> [--set PLACEHOLDER=VALOR]... [--json <saida.json>]\n  ugee-inspect emulators <perfis-emuladores.json> [--json <saida.json>]\n  ugee-inspect input-check <perfis-controle.json> [--json <saida.json>]\n  ugee-inspect binary <arquivo> [--json <relatorio.json>]
  ugee-inspect container <arquivo.cue|arquivo.iso|arquivo.chd|arquivo.pbp> [--json <relatorio.json>]
  ugee-inspect analyze <arquivo> --target <snes|psx|atari2600> [--mapping <lorom|hirom|exhirom>] [--json <relatorio.json>]
  ugee-inspect recompile <arquivo> --target <snes|psx> --output <diretorio> [--abi <windows_x64|system_v>] [--json <resumo.json>]"
    );
}
