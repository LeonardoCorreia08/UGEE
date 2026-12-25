use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use ugee_domain::{
    GameCatalog, GameEntry, GameEntryKind, GameMedia, Platform,
};

use crate::{
    ScanDiagnostic, ScanDiagnosticKind, ScanError, ScanOptions, ScanResult, ScanStats,
};

/// Varre a pasta de uma plataforma e gera um catálogo em memória.
///
/// A função:
/// - considera somente as extensões declaradas em `Platform`;
/// - compara extensões sem diferenciar maiúsculas/minúsculas;
/// - preserva caminhos relativos à raiz da biblioteca;
/// - não segue links simbólicos;
/// - não cria, move, renomeia ou apaga arquivos;
/// - não gera nem modifica `gamelist.xml`.
pub fn scan_platform(
    platform: &Platform,
    root: impl AsRef<Path>,
    options: &ScanOptions,
) -> Result<ScanResult, ScanError> {
    let root = root.as_ref();
    let metadata = fs::metadata(root).map_err(|source| ScanError::Io {
        operation: "inspecionar o diretório raiz",
        path: root.to_path_buf(),
        source,
    })?;

    if !metadata.is_dir() {
        return Err(ScanError::RootIsNotDirectory {
            path: root.to_path_buf(),
        });
    }

    let mut stats = ScanStats::default();
    let mut diagnostics = Vec::new();
    let mut pending = vec![(root.to_path_buf(), 0usize)];
    let mut accepted_files = Vec::<PathBuf>::new();

    while let Some((directory, depth)) = pending.pop() {
        stats.directories_scanned += 1;

        let entries = match fs::read_dir(&directory) {
            Ok(entries) => entries,
            Err(error) => {
                stats.read_errors += 1;
                diagnostics.push(ScanDiagnostic {
                    kind: ScanDiagnosticKind::DirectoryReadFailed,
                    path: directory.clone(),
                    message: error.to_string(),
                });
                continue;
            }
        };

        let mut children = Vec::new();

        for result in entries {
            let entry = match result {
                Ok(entry) => entry,
                Err(error) => {
                    stats.read_errors += 1;
                    diagnostics.push(ScanDiagnostic {
                        kind: ScanDiagnosticKind::EntryReadFailed,
                        path: directory.clone(),
                        message: error.to_string(),
                    });
                    continue;
                }
            };
            children.push(entry);
        }

        children.sort_by_key(|entry| entry.file_name().to_string_lossy().to_lowercase());

        for entry in children {
            let path = entry.path();
            let file_name = entry.file_name().to_string_lossy().into_owned();

            if !options.include_hidden && file_name.starts_with('.') {
                stats.hidden_entries_skipped += 1;
                continue;
            }

            let file_type = match entry.file_type() {
                Ok(file_type) => file_type,
                Err(error) => {
                    stats.read_errors += 1;
                    diagnostics.push(ScanDiagnostic {
                        kind: ScanDiagnosticKind::EntryReadFailed,
                        path: path.clone(),
                        message: error.to_string(),
                    });
                    continue;
                }
            };

            // Symlinks are always skipped to avoid cycles and leaving the
            // user-selected library root unexpectedly.
            if file_type.is_symlink() {
                stats.symbolic_links_skipped += 1;
                continue;
            }

            if file_type.is_dir() {
                let within_depth = options
                    .max_depth
                    .is_none_or(|maximum| depth < maximum);

                if options.recursive && within_depth {
                    pending.push((path, depth + 1));
                }
                continue;
            }

            if !file_type.is_file() {
                continue;
            }

            stats.files_examined += 1;
            if accepts_extension(platform, &path) {
                accepted_files.push(path);
            } else {
                stats.unsupported_files += 1;
            }
        }
    }

    accepted_files.sort_by_key(|path| {
        relative_display_path(root, path).to_lowercase()
    });

    let entries = accepted_files
        .iter()
        .map(|path| scanned_game_entry(root, path))
        .collect::<Vec<_>>();

    stats.games_found = entries.len();

    Ok(ScanResult {
        catalog: GameCatalog::new(platform.id.clone(), entries),
        stats,
        diagnostics,
    })
}

fn accepts_extension(platform: &Platform, path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|value| value.to_str()) else {
        return false;
    };

    platform.accepted_extensions.iter().any(|candidate| {
        candidate
            .trim()
            .trim_start_matches('.')
            .eq_ignore_ascii_case(extension)
    })
}

fn relative_display_path(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}

fn scanned_game_entry(root: &Path, path: &Path) -> GameEntry {
    let relative_path = format!("./{}", relative_display_path(root, path));
    let name = path
        .file_stem()
        .or_else(|| path.file_name())
        .map(|value| value.to_string_lossy().into_owned());

    GameEntry {
        kind: GameEntryKind::Game,
        path: relative_path,
        name,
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
        media: GameMedia::default(),
        extra_metadata: BTreeMap::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };

    static NEXT_ID: AtomicU64 = AtomicU64::new(0);

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "ugee-scan-{label}-{}-{id}",
                std::process::id()
            ));
            fs::create_dir_all(&path).unwrap();
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn platform() -> Platform {
        Platform {
            id: "saturn".to_owned(),
            full_name: "Sega Saturn".to_owned(),
            manufacturer: Some("Sega".to_owned()),
            release: Some("1994".to_owned()),
            hardware: Some("console".to_owned()),
            rom_path_template: "~\\..\\roms\\saturn".to_owned(),
            accepted_extensions: vec![
                ".cue".to_owned(),
                ".CHD".to_owned(),
                ".m3u".to_owned(),
            ],
            launch_command_template: String::new(),
            emulators: Vec::new(),
            platform_aliases: vec!["saturn".to_owned()],
            theme_id: "saturn".to_owned(),
            group: None,
        }
    }

    fn touch(path: &Path) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, b"fixture").unwrap();
    }

    #[test]
    fn scans_only_declared_extensions_case_insensitively() {
        let root = TempDir::new("extensions");
        touch(&root.path().join("Panzer Dragoon Saga.cue"));
        touch(&root.path().join("Sonic R.CHD"));
        touch(&root.path().join("Playlist.M3U"));
        touch(&root.path().join("cover.png"));
        touch(&root.path().join("readme.txt"));

        let result = scan_platform(&platform(), root.path(), &ScanOptions::default()).unwrap();

        assert_eq!(result.stats.files_examined, 5);
        assert_eq!(result.stats.games_found, 3);
        assert_eq!(result.stats.unsupported_files, 2);
        assert_eq!(result.catalog.platform_id, "saturn");
    }

    #[test]
    fn preserves_relative_paths_and_uses_file_stem_as_name() {
        let root = TempDir::new("relative");
        touch(&root.path().join("Panzer Dragoon Saga.cue"));

        let result = scan_platform(&platform(), root.path(), &ScanOptions::default()).unwrap();
        let game = &result.catalog.entries[0];

        assert_eq!(game.path, "./Panzer Dragoon Saga.cue");
        assert_eq!(game.name.as_deref(), Some("Panzer Dragoon Saga"));
        assert_eq!(game.kind, GameEntryKind::Game);
    }

    #[test]
    fn recursion_is_disabled_by_default_and_can_be_enabled() {
        let root = TempDir::new("recursive");
        touch(&root.path().join("root.cue"));
        touch(&root.path().join("Disc 2").join("disc2.cue"));

        let shallow = scan_platform(&platform(), root.path(), &ScanOptions::default()).unwrap();
        assert_eq!(shallow.stats.games_found, 1);

        let recursive = scan_platform(
            &platform(),
            root.path(),
            &ScanOptions {
                recursive: true,
                ..ScanOptions::default()
            },
        )
        .unwrap();

        assert_eq!(recursive.stats.games_found, 2);
        assert!(recursive
            .catalog
            .entries
            .iter()
            .any(|entry| entry.path == "./Disc 2/disc2.cue"));
    }

    #[test]
    fn respects_maximum_recursion_depth() {
        let root = TempDir::new("depth");
        touch(&root.path().join("root.cue"));
        touch(&root.path().join("level1").join("one.cue"));
        touch(&root.path().join("level1").join("level2").join("two.cue"));

        let result = scan_platform(
            &platform(),
            root.path(),
            &ScanOptions {
                recursive: true,
                max_depth: Some(1),
                ..ScanOptions::default()
            },
        )
        .unwrap();

        assert_eq!(result.stats.games_found, 2);
    }

    #[test]
    fn skips_hidden_entries_unless_requested() {
        let root = TempDir::new("hidden");
        touch(&root.path().join(".hidden.cue"));
        touch(&root.path().join(".hidden-folder").join("nested.cue"));
        touch(&root.path().join("visible.cue"));

        let default_result = scan_platform(
            &platform(),
            root.path(),
            &ScanOptions {
                recursive: true,
                ..ScanOptions::default()
            },
        )
        .unwrap();

        assert_eq!(default_result.stats.games_found, 1);
        assert_eq!(default_result.stats.hidden_entries_skipped, 2);

        let include_hidden = scan_platform(
            &platform(),
            root.path(),
            &ScanOptions {
                recursive: true,
                include_hidden: true,
                ..ScanOptions::default()
            },
        )
        .unwrap();

        assert_eq!(include_hidden.stats.games_found, 3);
    }

    #[test]
    fn scan_order_is_deterministic_and_case_insensitive() {
        let root = TempDir::new("order");
        touch(&root.path().join("zeta.cue"));
        touch(&root.path().join("Alpha.cue"));
        touch(&root.path().join("beta.cue"));

        let result = scan_platform(&platform(), root.path(), &ScanOptions::default()).unwrap();
        let paths = result
            .catalog
            .entries
            .iter()
            .map(|entry| entry.path.as_str())
            .collect::<Vec<_>>();

        assert_eq!(paths, vec!["./Alpha.cue", "./beta.cue", "./zeta.cue"]);
    }

    #[test]
    fn reports_missing_root_as_an_error() {
        let root = TempDir::new("missing");
        let missing = root.path().join("does-not-exist");

        let result = scan_platform(&platform(), missing, &ScanOptions::default());
        assert!(matches!(result, Err(ScanError::Io { .. })));
    }

    #[test]
    fn rejects_a_file_as_the_library_root() {
        let root = TempDir::new("not-directory");
        let file = root.path().join("not-a-folder");
        fs::write(&file, b"x").unwrap();

        let result = scan_platform(&platform(), &file, &ScanOptions::default());
        assert!(matches!(result, Err(ScanError::RootIsNotDirectory { .. })));
    }
}
