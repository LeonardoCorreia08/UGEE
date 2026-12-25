use std::collections::BTreeMap;

use ugee_domain::{GameCatalog, GameEntry};

use crate::{
    EntryMatch, IndexedPath, PathComparison, PathConflict, ReconcileError,
    ReconcileOptions, ReconcilePlan, ReconcileStats,
};

/// Compara a gamelist existente com o catálogo descoberto pelo scanner.
///
/// Somente entradas do tipo jogo são comparadas. Pastas, metadados e arquivos
/// de origem permanecem fora deste plano. Nenhum arquivo é modificado.
pub fn build_reconcile_plan(
    existing: &GameCatalog,
    scanned: &GameCatalog,
    options: &ReconcileOptions,
) -> Result<ReconcilePlan, ReconcileError> {
    if existing.platform_id != scanned.platform_id {
        return Err(ReconcileError::PlatformMismatch {
            existing_platform: existing.platform_id.clone(),
            scanned_platform: scanned.platform_id.clone(),
        });
    }

    let mut existing_by_path = BTreeMap::<String, Vec<usize>>::new();
    let mut scanned_by_path = BTreeMap::<String, Vec<usize>>::new();

    for (index, entry) in existing.entries.iter().enumerate() {
        if entry.is_game() {
            existing_by_path
                .entry(normalize_path(&entry.path, options.path_comparison))
                .or_default()
                .push(index);
        }
    }

    for (index, entry) in scanned.entries.iter().enumerate() {
        if entry.is_game() {
            scanned_by_path
                .entry(normalize_path(&entry.path, options.path_comparison))
                .or_default()
                .push(index);
        }
    }

    let mut all_paths = existing_by_path.keys().cloned().collect::<Vec<_>>();
    for path in scanned_by_path.keys() {
        if !existing_by_path.contains_key(path) {
            all_paths.push(path.clone());
        }
    }
    all_paths.sort();

    let mut matched = Vec::new();
    let mut added = Vec::new();
    let mut missing = Vec::new();
    let mut conflicts = Vec::new();

    for normalized_path in all_paths {
        let old_indices = existing_by_path
            .get(&normalized_path)
            .map(Vec::as_slice)
            .unwrap_or_default();
        let new_indices = scanned_by_path
            .get(&normalized_path)
            .map(Vec::as_slice)
            .unwrap_or_default();

        match (old_indices, new_indices) {
            ([existing_index], [scanned_index]) => {
                let old_entry = &existing.entries[*existing_index];
                let new_entry = &scanned.entries[*scanned_index];
                matched.push(EntryMatch {
                    existing_index: *existing_index,
                    scanned_index: *scanned_index,
                    existing_path: old_entry.path.clone(),
                    scanned_path: new_entry.path.clone(),
                });
            }
            ([], [scanned_index]) => {
                added.push(indexed_path(*scanned_index, &scanned.entries[*scanned_index]));
            }
            ([existing_index], []) => {
                missing.push(indexed_path(
                    *existing_index,
                    &existing.entries[*existing_index],
                ));
            }
            ([], []) => unreachable!("caminho veio da união dos mapas"),
            _ => {
                conflicts.push(PathConflict {
                    normalized_path,
                    existing_entries: old_indices
                        .iter()
                        .map(|index| indexed_path(*index, &existing.entries[*index]))
                        .collect(),
                    scanned_entries: new_indices
                        .iter()
                        .map(|index| indexed_path(*index, &scanned.entries[*index]))
                        .collect(),
                });
            }
        }
    }

    // Resultados em ordem da gamelist/scanner original para consumo direto
    // pela interface, mantendo o índice de origem estável.
    matched.sort_by_key(|item| item.existing_index);
    added.sort_by_key(|item| item.source_index);
    missing.sort_by_key(|item| item.source_index);

    let stats = ReconcileStats {
        existing_games: existing.games().count(),
        scanned_games: scanned.games().count(),
        matched: matched.len(),
        added: added.len(),
        missing: missing.len(),
        conflicts: conflicts.len(),
    };

    Ok(ReconcilePlan {
        platform_id: existing.platform_id.clone(),
        options: *options,
        stats,
        matched,
        added,
        missing,
        conflicts,
    })
}

fn indexed_path(source_index: usize, entry: &GameEntry) -> IndexedPath {
    IndexedPath {
        source_index,
        path: entry.path.clone(),
        name: entry.name.clone(),
    }
}

/// Normaliza apenas a representação do caminho para comparação.
///
/// Não resolve `..`, não acessa o disco e não converte caminhos para absolutos.
fn normalize_path(path: &str, comparison: PathComparison) -> String {
    let mut normalized = path.trim().replace('\\', "/");
    while let Some(without_prefix) = normalized.strip_prefix("./") {
        normalized = without_prefix.to_owned();
    }

    match comparison {
        PathComparison::Exact => normalized,
        PathComparison::CaseInsensitive => normalized.to_lowercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use ugee_domain::{GameEntry, GameEntryKind, GameMedia};

    fn game(path: &str, name: &str) -> GameEntry {
        GameEntry {
            kind: GameEntryKind::Game,
            path: path.to_owned(),
            name: Some(name.to_owned()),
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

    fn folder(path: &str) -> GameEntry {
        let mut entry = game(path, "Folder");
        entry.kind = GameEntryKind::Folder;
        entry
    }

    fn catalog(entries: Vec<GameEntry>) -> GameCatalog {
        GameCatalog::new("saturn", entries)
    }

    #[test]
    fn matches_paths_and_detects_added_and_missing_games() {
        let existing = catalog(vec![
            game("./same.cue", "Existing name"),
            game("./removed.cue", "Removed"),
        ]);
        let scanned = catalog(vec![
            game("same.cue", "same"),
            game("./new.cue", "new"),
        ]);

        let plan = build_reconcile_plan(
            &existing,
            &scanned,
            &ReconcileOptions::default(),
        )
        .unwrap();

        assert_eq!(plan.stats.existing_games, 2);
        assert_eq!(plan.stats.scanned_games, 2);
        assert_eq!(plan.stats.matched, 1);
        assert_eq!(plan.stats.added, 1);
        assert_eq!(plan.stats.missing, 1);
        assert_eq!(plan.stats.conflicts, 0);
        assert_eq!(plan.matched[0].existing_index, 0);
        assert_eq!(plan.added[0].path, "./new.cue");
        assert_eq!(plan.missing[0].path, "./removed.cue");
    }

    #[test]
    fn compares_case_insensitively_by_default() {
        let existing = catalog(vec![game("./Panzer.cue", "Panzer")]);
        let scanned = catalog(vec![game("panzer.CUE", "panzer")]);

        let plan = build_reconcile_plan(
            &existing,
            &scanned,
            &ReconcileOptions::default(),
        )
        .unwrap();

        assert_eq!(plan.stats.matched, 1);
        assert_eq!(plan.stats.added, 0);
        assert_eq!(plan.stats.missing, 0);
    }

    #[test]
    fn exact_comparison_preserves_case_differences() {
        let existing = catalog(vec![game("./Panzer.cue", "Panzer")]);
        let scanned = catalog(vec![game("panzer.CUE", "panzer")]);
        let options = ReconcileOptions {
            path_comparison: PathComparison::Exact,
        };

        let plan = build_reconcile_plan(&existing, &scanned, &options).unwrap();

        assert_eq!(plan.stats.matched, 0);
        assert_eq!(plan.stats.added, 1);
        assert_eq!(plan.stats.missing, 1);
    }

    #[test]
    fn reports_duplicate_paths_in_existing_catalog_as_conflicts() {
        let existing = catalog(vec![
            game("./same.cue", "First"),
            game("./same.cue", "Second"),
        ]);
        let scanned = catalog(vec![game("./same.cue", "Scanned")]);

        let plan = build_reconcile_plan(
            &existing,
            &scanned,
            &ReconcileOptions::default(),
        )
        .unwrap();

        assert_eq!(plan.stats.conflicts, 1);
        assert_eq!(plan.conflicts[0].existing_entries.len(), 2);
        assert_eq!(plan.conflicts[0].scanned_entries.len(), 1);
        assert_eq!(plan.stats.matched, 0);
    }

    #[test]
    fn reports_duplicate_paths_in_scan_as_conflicts() {
        let existing = catalog(vec![game("./same.cue", "Existing")]);
        let scanned = catalog(vec![
            game("./same.cue", "First"),
            game("./same.cue", "Second"),
        ]);

        let plan = build_reconcile_plan(
            &existing,
            &scanned,
            &ReconcileOptions::default(),
        )
        .unwrap();

        assert_eq!(plan.stats.conflicts, 1);
        assert_eq!(plan.conflicts[0].scanned_entries.len(), 2);
    }

    #[test]
    fn ignores_folders_in_both_catalogs() {
        let existing = catalog(vec![
            folder("./Extras"),
            game("./one.cue", "One"),
        ]);
        let scanned = catalog(vec![
            folder("./Extras"),
            game("./one.cue", "One"),
        ]);

        let plan = build_reconcile_plan(
            &existing,
            &scanned,
            &ReconcileOptions::default(),
        )
        .unwrap();

        assert_eq!(plan.stats.existing_games, 1);
        assert_eq!(plan.stats.scanned_games, 1);
        assert_eq!(plan.stats.matched, 1);
        assert_eq!(plan.stats.added, 0);
        assert_eq!(plan.stats.missing, 0);
    }

    #[test]
    fn rejects_different_platform_catalogs() {
        let existing = catalog(vec![game("./one.cue", "One")]);
        let scanned = GameCatalog::new("ps2", vec![game("./one.cue", "One")]);

        let error = build_reconcile_plan(
            &existing,
            &scanned,
            &ReconcileOptions::default(),
        )
        .unwrap_err();

        assert_eq!(
            error,
            ReconcileError::PlatformMismatch {
                existing_platform: "saturn".to_owned(),
                scanned_platform: "ps2".to_owned(),
            }
        );
    }

    #[test]
    fn keeps_source_indices_and_metadata_references_for_matches() {
        let existing = catalog(vec![
            folder("./Extras"),
            game("./one.cue", "Original metadata"),
        ]);
        let scanned = catalog(vec![game("./one.cue", "Scanned filename")]);

        let plan = build_reconcile_plan(
            &existing,
            &scanned,
            &ReconcileOptions::default(),
        )
        .unwrap();

        assert_eq!(plan.matched[0].existing_index, 1);
        assert_eq!(plan.matched[0].scanned_index, 0);
        assert_eq!(plan.matched[0].existing_path, "./one.cue");
    }
}
