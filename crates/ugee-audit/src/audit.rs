use std::{collections::HashMap, path::Path};

use ugee_domain::{GameCatalog, GameEntry as DomainGameEntry};
use ugee_media::{MediaAvailability, MediaResolver};

use crate::{AuditFinding, AuditFindingKind, AuditOptions, AuditReport, AuditSeverity, AuditStats};

/// Verifica caminhos de jogos e referências de mídia sem abrir ou modificar
/// ROMs, imagens, vídeos ou arquivos de configuração.
pub fn audit_catalog(
    catalog: &GameCatalog,
    base_directory: impl AsRef<Path>,
    options: &AuditOptions,
) -> AuditReport {
    let base_directory = base_directory.as_ref();
    let resolver = MediaResolver::new(base_directory.to_path_buf());
    let mut stats = AuditStats::default();
    let mut findings = Vec::new();
    let mut seen_game_paths = HashMap::<String, usize>::new();

    for (entry_index, entry) in catalog.entries.iter().enumerate() {
        if entry.is_game() {
            if options.check_game_paths {
                stats.games_checked += 1;
                audit_game_path(entry, entry_index, &resolver, &mut stats, &mut findings);
            }

            if options.check_game_paths {
                let key = normalize_game_path_key(&entry.path);
                if !key.is_empty() {
                    if let Some(first_index) = seen_game_paths.get(&key).copied() {
                        stats.duplicate_game_paths += 1;
                        findings.push(AuditFinding {
                            severity: AuditSeverity::Warning,
                            kind: AuditFindingKind::DuplicateGamePath,
                            entry_index,
                            entry_kind: entry.kind.clone(),
                            game_path: entry.path.clone(),
                            game_name: entry.name.clone(),
                            reference_type: None,
                            original_path: entry.path.clone(),
                            resolved_path: None,
                            message: format!(
                                "caminho de jogo duplicado; a primeira ocorrência está na entrada {first_index}"
                            ),
                        });
                    } else {
                        seen_game_paths.insert(key, entry_index);
                    }
                }
            }
        }

        if options.check_media_references {
            for (media_type, original_path) in &entry.media.references {
                stats.media_references_checked += 1;
                audit_media_reference(
                    entry,
                    entry_index,
                    media_type,
                    original_path,
                    &resolver,
                    &mut stats,
                    &mut findings,
                );
            }
        }
    }

    stats.errors = findings
        .iter()
        .filter(|finding| finding.severity == AuditSeverity::Error)
        .count();
    stats.warnings = findings
        .iter()
        .filter(|finding| finding.severity == AuditSeverity::Warning)
        .count();
    stats.findings = findings.len();

    AuditReport {
        platform_id: catalog.platform_id.clone(),
        source_file: catalog.source_file.clone(),
        base_directory: base_directory.to_string_lossy().into_owned(),
        options: options.clone(),
        stats,
        findings,
    }
}

/// Normalização apenas lexical para detectar duplicatas.
/// Não acessa o disco, não resolve `..` e não altera o caminho armazenado.
pub fn normalize_game_path_key(path: &str) -> String {
    let mut normalized = path.trim().replace('\\', "/");
    while normalized.starts_with("./") {
        normalized.drain(..2);
    }
    normalized.to_lowercase()
}

fn audit_game_path(
    entry: &DomainGameEntry,
    entry_index: usize,
    resolver: &MediaResolver,
    stats: &mut AuditStats,
    findings: &mut Vec<AuditFinding>,
) {
    if entry.path.trim().is_empty() {
        stats.game_paths_invalid += 1;
        findings.push(make_finding(
            AuditSeverity::Error,
            AuditFindingKind::InvalidGamePath,
            entry,
            entry_index,
            None,
            &entry.path,
            None,
            "o caminho do jogo está vazio",
        ));
        return;
    }

    match resolver.resolve(&entry.path) {
        Err(error) => {
            stats.game_paths_invalid += 1;
            findings.push(make_finding(
                AuditSeverity::Error,
                AuditFindingKind::InvalidGamePath,
                entry,
                entry_index,
                None,
                &entry.path,
                None,
                &error.to_string(),
            ));
        }
        Ok(resolved) => match resolved.availability {
            MediaAvailability::File => stats.game_files_found += 1,
            MediaAvailability::Missing => {
                stats.game_files_missing += 1;
                findings.push(make_finding(
                    AuditSeverity::Error,
                    AuditFindingKind::GamePathMissing,
                    entry,
                    entry_index,
                    None,
                    &entry.path,
                    Some(&resolved.resolved_path),
                    "arquivo do jogo não encontrado",
                ));
            }
            MediaAvailability::Inaccessible => {
                stats.game_files_inaccessible += 1;
                findings.push(make_finding(
                    AuditSeverity::Error,
                    AuditFindingKind::GamePathInaccessible,
                    entry,
                    entry_index,
                    None,
                    &entry.path,
                    Some(&resolved.resolved_path),
                    "não foi possível acessar o caminho do jogo",
                ));
            }
            MediaAvailability::Directory => {
                stats.game_paths_directories += 1;
                findings.push(make_finding(
                    AuditSeverity::Warning,
                    AuditFindingKind::GamePathIsDirectory,
                    entry,
                    entry_index,
                    None,
                    &entry.path,
                    Some(&resolved.resolved_path),
                    "o caminho do jogo aponta para um diretório, não para um arquivo",
                ));
            }
            MediaAvailability::Other => {
                stats.game_paths_other += 1;
                findings.push(make_finding(
                    AuditSeverity::Warning,
                    AuditFindingKind::GamePathOther,
                    entry,
                    entry_index,
                    None,
                    &entry.path,
                    Some(&resolved.resolved_path),
                    "o caminho do jogo aponta para um tipo de objeto não convencional",
                ));
            }
        },
    }
}

fn audit_media_reference(
    entry: &DomainGameEntry,
    entry_index: usize,
    media_type: &str,
    original_path: &str,
    resolver: &MediaResolver,
    stats: &mut AuditStats,
    findings: &mut Vec<AuditFinding>,
) {
    match resolver.resolve(original_path) {
        Err(error) => {
            stats.media_paths_invalid += 1;
            findings.push(make_finding(
                AuditSeverity::Warning,
                AuditFindingKind::InvalidMediaPath,
                entry,
                entry_index,
                Some(media_type),
                original_path,
                None,
                &error.to_string(),
            ));
        }
        Ok(resolved) => match resolved.availability {
            MediaAvailability::File => stats.media_files_found += 1,
            MediaAvailability::Missing => {
                stats.media_missing += 1;
                findings.push(make_finding(
                    AuditSeverity::Warning,
                    AuditFindingKind::MediaMissing,
                    entry,
                    entry_index,
                    Some(media_type),
                    original_path,
                    Some(&resolved.resolved_path),
                    "arquivo de mídia não encontrado",
                ));
            }
            MediaAvailability::Inaccessible => {
                stats.media_inaccessible += 1;
                findings.push(make_finding(
                    AuditSeverity::Warning,
                    AuditFindingKind::MediaInaccessible,
                    entry,
                    entry_index,
                    Some(media_type),
                    original_path,
                    Some(&resolved.resolved_path),
                    "não foi possível acessar o arquivo de mídia",
                ));
            }
            MediaAvailability::Directory => {
                stats.media_directories += 1;
                findings.push(make_finding(
                    AuditSeverity::Warning,
                    AuditFindingKind::MediaIsDirectory,
                    entry,
                    entry_index,
                    Some(media_type),
                    original_path,
                    Some(&resolved.resolved_path),
                    "a referência de mídia aponta para um diretório",
                ));
            }
            MediaAvailability::Other => {
                stats.media_other += 1;
                findings.push(make_finding(
                    AuditSeverity::Warning,
                    AuditFindingKind::MediaOther,
                    entry,
                    entry_index,
                    Some(media_type),
                    original_path,
                    Some(&resolved.resolved_path),
                    "a referência de mídia aponta para um tipo de objeto não convencional",
                ));
            }
        },
    }
}

fn make_finding(
    severity: AuditSeverity,
    kind: AuditFindingKind,
    entry: &DomainGameEntry,
    entry_index: usize,
    reference_type: Option<&str>,
    original_path: &str,
    resolved_path: Option<&str>,
    message: &str,
) -> AuditFinding {
    AuditFinding {
        severity,
        kind,
        entry_index,
        entry_kind: entry.kind.clone(),
        game_path: entry.path.clone(),
        game_name: entry.name.clone(),
        reference_type: reference_type.map(str::to_owned),
        original_path: original_path.to_owned(),
        resolved_path: resolved_path.map(str::to_owned),
        message: message.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };
    use ugee_domain::{GameEntry, GameEntryKind, GameMedia};

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    fn temp_dir(label: &str) -> PathBuf {
        let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("ugee-audit-{label}-{}-{id}", std::process::id()));
        fs::create_dir_all(&path).unwrap();
        path
    }

    fn game(path: &str, media: &[(&str, &str)]) -> GameEntry {
        GameEntry {
            kind: GameEntryKind::Game,
            path: path.to_owned(),
            name: Some(path.to_owned()),
            description: None,
            rating: None,
            release_date: None,
            developer: None,
            publisher: None,
            genre: None,
            players: None,
            favorite: None,
            play_count: None,
            last_played: None,
            hidden: None,
            kid_game: None,
            hash: None,
            media: GameMedia {
                references: media
                    .iter()
                    .map(|(kind, path)| ((*kind).to_owned(), (*path).to_owned()))
                    .collect(),
            },
            extra_metadata: Default::default(),
        }
    }

    #[test]
    fn reports_existing_and_missing_game_and_media_paths() {
        let base = temp_dir("mixed");
        fs::write(base.join("game.cue"), b"fixture").unwrap();
        fs::create_dir_all(base.join("images")).unwrap();
        fs::write(base.join("images/cover.png"), b"fixture").unwrap();

        let catalog = GameCatalog::new(
            "saturn",
            vec![
                game(
                    "./game.cue",
                    &[
                        ("image", "./images/cover.png"),
                        ("video", "./videos/missing.mp4"),
                    ],
                ),
                game("./missing.cue", &[]),
            ],
        );
        let report = audit_catalog(&catalog, &base, &AuditOptions::default());

        assert_eq!(report.stats.games_checked, 2);
        assert_eq!(report.stats.game_files_found, 1);
        assert_eq!(report.stats.game_files_missing, 1);
        assert_eq!(report.stats.media_references_checked, 2);
        assert_eq!(report.stats.media_files_found, 1);
        assert_eq!(report.stats.media_missing, 1);
        assert_eq!(report.stats.errors, 1);
        assert_eq!(report.stats.warnings, 1);
        assert_eq!(report.findings.len(), 2);

        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn detects_duplicate_game_paths_lexically_without_changing_original_values() {
        let base = temp_dir("duplicates");
        fs::write(base.join("game.cue"), b"fixture").unwrap();
        let catalog = GameCatalog::new(
            "saturn",
            vec![game("./game.cue", &[]), game(r".\GAME.cue", &[])],
        );

        let report = audit_catalog(&catalog, &base, &AuditOptions::default());

        assert_eq!(report.stats.duplicate_game_paths, 1);
        assert!(
            report
                .findings
                .iter()
                .any(|finding| finding.kind == AuditFindingKind::DuplicateGamePath)
        );
        assert_eq!(catalog.entries[0].path, "./game.cue");
        assert_eq!(catalog.entries[1].path, r".\GAME.cue");

        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn reports_directories_used_as_game_paths_and_media_paths() {
        let base = temp_dir("directories");
        fs::create_dir_all(base.join("DiscFolder")).unwrap();
        fs::create_dir_all(base.join("images")).unwrap();

        let catalog = GameCatalog::new(
            "saturn",
            vec![game("./DiscFolder", &[("image", "./images")])],
        );
        let report = audit_catalog(&catalog, &base, &AuditOptions::default());

        assert_eq!(report.stats.games_checked, 1);
        assert_eq!(report.stats.media_directories, 1);
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.kind == AuditFindingKind::GamePathIsDirectory)
        );
        assert!(
            report
                .findings
                .iter()
                .any(|f| f.kind == AuditFindingKind::MediaIsDirectory)
        );

        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn can_skip_game_or_media_checks_independently() {
        let base = temp_dir("options");
        let catalog = GameCatalog::new(
            "saturn",
            vec![game("./missing.cue", &[("image", "./missing.png")])],
        );
        let options = AuditOptions {
            check_game_paths: false,
            check_media_references: true,
        };

        let report = audit_catalog(&catalog, &base, &options);

        assert_eq!(report.stats.games_checked, 0);
        assert_eq!(report.stats.media_references_checked, 1);
        assert_eq!(report.stats.game_files_missing, 0);
        assert_eq!(report.stats.media_missing, 1);

        fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn detects_blank_game_paths_without_attempting_filesystem_access() {
        let base = temp_dir("blank");
        let catalog = GameCatalog::new("saturn", vec![game("   ", &[])]);
        let report = audit_catalog(&catalog, &base, &AuditOptions::default());

        assert_eq!(report.stats.game_paths_invalid, 1);
        assert_eq!(report.findings[0].kind, AuditFindingKind::InvalidGamePath);

        fs::remove_dir_all(base).unwrap();
    }
}
