use std::collections::HashSet;

use ugee_domain::{GameCatalog, GameEntryKind};
use ugee_reconcile::{build_reconcile_plan, ReconcilePlan};

use crate::{DraftOptions, DraftStats, GamelistDraft, GamelistDraftError};

/// Gera uma proposta de gamelist, sem tocar no arquivo de origem.
///
/// Política padrão:
/// - jogos correspondentes mantêm integralmente os metadados existentes;
/// - novos jogos são acrescentados ao final, na ordem do scanner;
/// - jogos ausentes são mantidos;
/// - pastas são preservadas na posição original;
/// - conflitos ou planos desatualizados bloqueiam a geração.
pub fn build_gamelist_draft(
    existing: &GameCatalog,
    scanned: &GameCatalog,
    plan: &ReconcilePlan,
    options: &DraftOptions,
) -> Result<GamelistDraft, GamelistDraftError> {
    // Recalcula a reconciliação para impedir que índices de um plano antigo,
    // alterado ou pertencente a outros catálogos sejam usados.
    let verified_plan = build_reconcile_plan(existing, scanned, &plan.options)?;
    if verified_plan != *plan {
        return Err(GamelistDraftError::PlanDoesNotMatchCatalogs);
    }

    if !plan.conflicts.is_empty() {
        return Err(GamelistDraftError::Conflicts {
            count: plan.conflicts.len(),
        });
    }

    let matched_existing = plan
        .matched
        .iter()
        .map(|item| item.existing_index)
        .collect::<HashSet<_>>();
    let missing_existing = plan
        .missing
        .iter()
        .map(|item| item.source_index)
        .collect::<HashSet<_>>();

    let mut entries = Vec::with_capacity(
        existing.entries.len() + plan.added.len(),
    );

    let mut stats = DraftStats {
        existing_games: plan.stats.existing_games,
        scanned_games: plan.stats.scanned_games,
        matched_preserved: plan.stats.matched,
        added_included: plan.stats.added,
        ..DraftStats::default()
    };

    // A ordem original da gamelist é mantida para jogos e pastas.
    for (index, entry) in existing.entries.iter().enumerate() {
        if entry.kind == GameEntryKind::Folder {
            stats.folders_preserved += 1;
            entries.push(entry.clone());
        } else if matched_existing.contains(&index) {
            // Mantém o objeto antigo: nome, descrição, favoritos, contagem,
            // datas, referências de mídia e metadados extras não são perdidos.
            entries.push(entry.clone());
        } else if missing_existing.contains(&index) {
            if options.keep_missing {
                stats.missing_retained += 1;
                entries.push(entry.clone());
            } else {
                stats.missing_omitted += 1;
            }
        } else {
            // Um plano recalculado deve classificar toda entrada de jogo.
            // Esta proteção não deveria ser atingida; falha fechada.
            return Err(GamelistDraftError::PlanDoesNotMatchCatalogs);
        }
    }

    // Inclui novos jogos no fim, respeitando a ordem original do scanner.
    for item in &plan.added {
        let Some(entry) = scanned.entries.get(item.source_index) else {
            return Err(GamelistDraftError::PlanDoesNotMatchCatalogs);
        };
        if !entry.is_game() || entry.path != item.path {
            return Err(GamelistDraftError::PlanDoesNotMatchCatalogs);
        }
        entries.push(entry.clone());
    }

    let mut catalog = GameCatalog::new(existing.platform_id.clone(), entries);
    catalog.source_file = existing.source_file.clone();

    stats.output_games = catalog.games().count();
    stats.output_entries = catalog.entries.len();

    Ok(GamelistDraft {
        catalog,
        stats,
        source_snapshot: Some(existing.clone()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use ugee_domain::{GameEntry, GameMedia};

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
        let mut entry = game(path, "Extras");
        entry.kind = GameEntryKind::Folder;
        entry
    }

    fn plan(existing: &GameCatalog, scanned: &GameCatalog) -> ReconcilePlan {
        build_reconcile_plan(existing, scanned, &Default::default()).unwrap()
    }

    #[test]
    fn preserves_existing_metadata_and_folders_and_appends_new_games() {
        let mut old = game("./same.cue", "Nome editado pelo usuário");
        old.description = Some("Descrição manual".to_owned());
        old.favorite = Some(true);
        old.media.references.insert(
            "image".to_owned(),
            "./images/same.png".to_owned(),
        );
        old.extra_metadata.insert(
            "region".to_owned(),
            vec!["Europe".to_owned()],
        );

        let existing = GameCatalog::new(
            "saturn",
            vec![folder("./Extras"), old.clone(), game("./missing.cue", "Missing")],
        );
        let scanned = GameCatalog::new(
            "saturn",
            vec![game("./same.cue", "same"), game("./new.cue", "New")],
        );
        let reconcile = plan(&existing, &scanned);

        let draft = build_gamelist_draft(
            &existing,
            &scanned,
            &reconcile,
            &DraftOptions::default(),
        )
        .unwrap();

        assert_eq!(draft.catalog.entries.len(), 4);
        assert_eq!(draft.catalog.entries[0], existing.entries[0]);
        assert_eq!(draft.catalog.entries[1], old);
        assert_eq!(draft.catalog.entries[2], existing.entries[2]);
        assert_eq!(draft.catalog.entries[3].path, "./new.cue");
        assert_eq!(draft.catalog.entries[3].name.as_deref(), Some("New"));
        assert_eq!(draft.stats.matched_preserved, 1);
        assert_eq!(draft.stats.added_included, 1);
        assert_eq!(draft.stats.missing_retained, 1);
        assert_eq!(draft.stats.folders_preserved, 1);
        assert_eq!(draft.stats.output_games, 3);
    }

    #[test]
    fn can_omit_missing_games_only_when_explicitly_requested() {
        let existing = GameCatalog::new(
            "saturn",
            vec![game("./present.cue", "Present"), game("./gone.cue", "Gone")],
        );
        let scanned = GameCatalog::new(
            "saturn",
            vec![game("./present.cue", "Present")],
        );
        let reconcile = plan(&existing, &scanned);

        let draft = build_gamelist_draft(
            &existing,
            &scanned,
            &reconcile,
            &DraftOptions { keep_missing: false },
        )
        .unwrap();

        assert_eq!(draft.stats.missing_omitted, 1);
        assert_eq!(draft.stats.missing_retained, 0);
        assert_eq!(draft.catalog.entries.len(), 1);
        assert_eq!(draft.catalog.entries[0].path, "./present.cue");
    }

    #[test]
    fn rejects_a_plan_created_for_different_catalogs() {
        let existing = GameCatalog::new("saturn", vec![game("./one.cue", "One")]);
        let scanned = GameCatalog::new("saturn", vec![game("./one.cue", "One")]);
        let other = GameCatalog::new("saturn", vec![game("./other.cue", "Other")]);
        let stale_plan = plan(&existing, &scanned);

        let error = build_gamelist_draft(
            &existing,
            &other,
            &stale_plan,
            &DraftOptions::default(),
        )
        .unwrap_err();

        assert_eq!(error, GamelistDraftError::PlanDoesNotMatchCatalogs);
    }

    #[test]
    fn rejects_conflicts_instead_of_guessing_which_entry_to_keep() {
        let existing = GameCatalog::new(
            "saturn",
            vec![game("./same.cue", "First"), game("./same.cue", "Second")],
        );
        let scanned = GameCatalog::new("saturn", vec![game("./same.cue", "Scanned")]);
        let reconcile = plan(&existing, &scanned);

        let error = build_gamelist_draft(
            &existing,
            &scanned,
            &reconcile,
            &DraftOptions::default(),
        )
        .unwrap_err();

        assert_eq!(error, GamelistDraftError::Conflicts { count: 1 });
    }

    #[test]
    fn retains_original_catalog_source_path() {
        let mut existing = GameCatalog::new("saturn", vec![game("./one.cue", "One")]);
        existing.source_file = Some("D:/Games/Saturn/gamelist.xml".to_owned());
        let scanned = GameCatalog::new("saturn", vec![game("./one.cue", "One")]);
        let reconcile = plan(&existing, &scanned);

        let draft = build_gamelist_draft(
            &existing,
            &scanned,
            &reconcile,
            &DraftOptions::default(),
        )
        .unwrap();

        assert_eq!(draft.catalog.source_file, existing.source_file);
    }
}
