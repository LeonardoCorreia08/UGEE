use std::cmp::Ordering;

use ugee_domain::{GameCatalog, GameEntry, GameEntryKind};
use ugee_state::{AppState, GameIdentity};
use ugee_index::GameLibraryIndex;

use crate::{
    GameQuery, GameQueryItem, GameQueryPage, SortDirection, SortField,
    DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE, QueryError,
};

/// Motor puro de pesquisa, filtro, ordenação e paginação.
///
/// Não altera a gamelist nem o estado persistido. Favoritos e histórico são
/// consultados por identidade estável de plataforma + caminho do jogo.
pub struct GameQueryEngine;

impl GameQueryEngine {
    pub fn query<'a>(
        catalog: &'a GameCatalog,
        platform_key: &str,
        query: &GameQuery,
        state: Option<&AppState>,
    ) -> GameQueryPage<'a> {
        let candidates = 0..catalog.entries.len();
        Self::query_candidates(catalog, platform_key, query, state, candidates)
    }

    /// Consulta usando o índice derivado. Para termos curtos, o índice retorna
    /// `None` e o motor executa uma varredura completa, preservando a semântica.
    pub fn query_indexed<'a>(
        catalog: &'a GameCatalog,
        index: &GameLibraryIndex,
        platform_key: &str,
        query: &GameQuery,
        state: Option<&AppState>,
    ) -> Result<GameQueryPage<'a>, QueryError> {
        if !index.is_compatible(catalog) {
            return Err(QueryError::IndexCatalogMismatch);
        }

        let candidates = query
            .text
            .as_deref()
            .and_then(|text| index.candidate_indices(text))
            .unwrap_or_else(|| (0..catalog.entries.len()).collect());

        Ok(Self::query_candidates(
            catalog,
            platform_key,
            query,
            state,
            candidates,
        ))
    }

    fn query_candidates<'a>(
        catalog: &'a GameCatalog,
        platform_key: &str,
        query: &GameQuery,
        state: Option<&AppState>,
        candidates: impl IntoIterator<Item = usize>,
    ) -> GameQueryPage<'a> {
        let mut items = candidates
            .into_iter()
            .filter_map(|original_index| {
                let entry = catalog.entries.get(original_index)?;
                let identity = GameIdentity::new(platform_key, entry.path.clone());
                let is_favorite = state
                    .map(|app_state| app_state.is_favorite(&identity))
                    .unwrap_or(false);
                let recent = state.and_then(|app_state| app_state.recent_game(&identity));
                let is_recent = recent.is_some();

                if !matches_filters(entry, query, is_favorite, is_recent) {
                    return None;
                }

                Some(GameQueryItem {
                    original_index,
                    entry,
                    is_favorite,
                    is_recent,
                    launch_count: recent.map(|item| item.launch_count),
                    last_played_unix_ms: recent.map(|item| item.last_played_unix_ms),
                })
            })
            .collect::<Vec<_>>();

        if query.sort_by != SortField::Source {
            items.sort_by(|left, right| compare_items(left, right, query));
        } else if query.sort_direction == SortDirection::Descending {
            items.reverse();
        }

        let total_entries = items.len();
        let page = query.page.max(1);
        let page_size = query.page_size.clamp(1, MAX_PAGE_SIZE.max(DEFAULT_PAGE_SIZE));
        let total_pages = if total_entries == 0 {
            0
        } else {
            total_entries.saturating_add(page_size - 1) / page_size
        };
        let offset = page.saturating_sub(1).saturating_mul(page_size);
        let items = if offset >= total_entries {
            Vec::new()
        } else {
            items.into_iter().skip(offset).take(page_size).collect()
        };

        GameQueryPage {
            page,
            page_size,
            total_entries,
            total_pages,
            items,
        }
    }

    /// Lista os gêneros de jogos presentes no catálogo, sem pastas, vazios
    /// ou duplicatas que diferem apenas por maiúsculas/minúsculas.
    pub fn available_genres(catalog: &GameCatalog) -> Vec<String> {
        let mut genres = Vec::<String>::new();
        for entry in catalog.games() {
            let Some(genre) = entry.genre.as_deref().map(str::trim) else {
                continue;
            };
            if genre.is_empty()
                || genres
                    .iter()
                    .any(|existing| existing.eq_ignore_ascii_case(genre))
            {
                continue;
            }
            genres.push(genre.to_owned());
        }
        genres.sort_by_key(|value| value.to_lowercase());
        genres
    }
}

fn matches_filters(
    entry: &GameEntry,
    query: &GameQuery,
    is_favorite: bool,
    is_recent: bool,
) -> bool {
    if entry.kind == GameEntryKind::Folder && !query.include_folders {
        return false;
    }

    if entry.hidden == Some(true) && !query.include_hidden {
        return false;
    }

    if entry.kid_game == Some(true) && !query.include_kid_games {
        return false;
    }

    if query.favorites_only && !is_favorite {
        return false;
    }

    if query.recent_only && !is_recent {
        return false;
    }

    if let Some(text) = query.text.as_deref() {
        let needle = text.trim().to_lowercase();
        if !needle.is_empty() {
            let matches = [
                entry.name.as_deref(),
                Some(entry.path.as_str()),
                entry.description.as_deref(),
                entry.developer.as_deref(),
                entry.publisher.as_deref(),
                entry.genre.as_deref(),
            ]
            .into_iter()
            .flatten()
            .any(|value| value.to_lowercase().contains(&needle));

            if !matches {
                return false;
            }
        }
    }

    if !matches_optional_text(query.genre.as_deref(), entry.genre.as_deref()) {
        return false;
    }
    if !matches_optional_text(query.developer.as_deref(), entry.developer.as_deref()) {
        return false;
    }
    if !matches_optional_text(query.publisher.as_deref(), entry.publisher.as_deref()) {
        return false;
    }

    if query
        .has_image
        .is_some_and(|expected| entry.media.image().is_some() != expected)
    {
        return false;
    }
    if query
        .has_video
        .is_some_and(|expected| entry.media.video().is_some() != expected)
    {
        return false;
    }
    if query
        .has_marquee
        .is_some_and(|expected| entry.media.marquee().is_some() != expected)
    {
        return false;
    }
    if query
        .has_fanart
        .is_some_and(|expected| entry.media.fanart().is_some() != expected)
    {
        return false;
    }

    true
}

fn matches_optional_text(filter: Option<&str>, value: Option<&str>) -> bool {
    filter
        .map(str::trim)
        .filter(|filter| !filter.is_empty())
        .is_none_or(|filter| {
            value.is_some_and(|value| value.eq_ignore_ascii_case(filter))
        })
}

fn compare_items(
    left: &GameQueryItem<'_>,
    right: &GameQueryItem<'_>,
    query: &GameQuery,
) -> Ordering {
    let primary = match query.sort_by {
        SortField::Source => left.original_index.cmp(&right.original_index),
        SortField::Name => compare_optional_text(
            left.entry.name.as_deref(),
            right.entry.name.as_deref(),
            query.sort_direction,
        ),
        SortField::Path => compare_text(
            &left.entry.path,
            &right.entry.path,
            query.sort_direction,
        ),
        SortField::Genre => compare_optional_text(
            left.entry.genre.as_deref(),
            right.entry.genre.as_deref(),
            query.sort_direction,
        ),
        SortField::Developer => compare_optional_text(
            left.entry.developer.as_deref(),
            right.entry.developer.as_deref(),
            query.sort_direction,
        ),
        SortField::Publisher => compare_optional_text(
            left.entry.publisher.as_deref(),
            right.entry.publisher.as_deref(),
            query.sort_direction,
        ),
        SortField::ReleaseDate => compare_optional_text(
            left.entry.release_date.as_deref(),
            right.entry.release_date.as_deref(),
            query.sort_direction,
        ),
        SortField::Rating => compare_optional_f64(
            parse_f64(left.entry.rating.as_deref()),
            parse_f64(right.entry.rating.as_deref()),
            query.sort_direction,
        ),
        SortField::PlayCount => compare_optional_u64(
            parse_u64(left.entry.play_count.as_deref()),
            parse_u64(right.entry.play_count.as_deref()),
            query.sort_direction,
        ),
        SortField::LastPlayed => compare_optional_text(
            left.entry.last_played.as_deref(),
            right.entry.last_played.as_deref(),
            query.sort_direction,
        ),
    };

    primary.then_with(|| left.original_index.cmp(&right.original_index))
}

fn compare_text(left: &str, right: &str, direction: SortDirection) -> Ordering {
    let result = left.to_lowercase().cmp(&right.to_lowercase());
    apply_direction(result, direction)
}

fn compare_optional_text(
    left: Option<&str>,
    right: Option<&str>,
    direction: SortDirection,
) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => compare_text(left, right, direction),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn compare_optional_f64(
    left: Option<f64>,
    right: Option<f64>,
    direction: SortDirection,
) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => apply_direction(left.total_cmp(&right), direction),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn compare_optional_u64(
    left: Option<u64>,
    right: Option<u64>,
    direction: SortDirection,
) -> Ordering {
    match (left, right) {
        (Some(left), Some(right)) => apply_direction(left.cmp(&right), direction),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

fn apply_direction(ordering: Ordering, direction: SortDirection) -> Ordering {
    match direction {
        SortDirection::Ascending => ordering,
        SortDirection::Descending => ordering.reverse(),
    }
}

fn parse_f64(value: Option<&str>) -> Option<f64> {
    value?.trim().parse::<f64>().ok().filter(|value| value.is_finite())
}

fn parse_u64(value: Option<&str>) -> Option<u64> {
    value?.trim().parse::<u64>().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use ugee_domain::{GameCatalog, GameEntry, GameEntryKind, GameMedia};
    use ugee_state::{AppState, GameIdentity};
use ugee_index::GameLibraryIndex;

    fn game(
        path: &str,
        name: &str,
        genre: Option<&str>,
        rating: Option<&str>,
    ) -> GameEntry {
        GameEntry {
            kind: GameEntryKind::Game,
            path: path.to_owned(),
            name: Some(name.to_owned()),
            description: None,
            rating: rating.map(str::to_owned),
            release_date: None,
            developer: None,
            publisher: None,
            genre: genre.map(str::to_owned),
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

    fn sample_catalog() -> GameCatalog {
        let mut panzer = game(
            "./Panzer Dragoon Saga.cue",
            "Panzer Dragoon Saga",
            Some("RPG"),
            Some("0.95"),
        );
        panzer.developer = Some("Team Andromeda".to_owned());
        panzer.publisher = Some("Sega".to_owned());
        panzer.description = Some("Jornada em um mundo fantástico".to_owned());
        panzer.media.references.insert(
            "image".to_owned(),
            "./images/panzer.png".to_owned(),
        );
        panzer.media.references.insert(
            "video".to_owned(),
            "./videos/panzer.mp4".to_owned(),
        );
        panzer.play_count = Some("12".to_owned());

        let mut sonic = game(
            "./Sonic R.cue",
            "Sonic R",
            Some("Racing"),
            Some("0.72"),
        );
        sonic.publisher = Some("Sega".to_owned());

        let mut hidden = game(
            "./Hidden.cue",
            "Hidden Game",
            Some("RPG"),
            Some("0.50"),
        );
        hidden.hidden = Some(true);

        let mut kid = game(
            "./Kids.cue",
            "Kids Game",
            Some("Adventure"),
            Some("0.60"),
        );
        kid.kid_game = Some(true);

        let mut folder = game("./Homebrew", "Homebrew", None, None);
        folder.kind = GameEntryKind::Folder;

        GameCatalog::new(
            "saturn",
            vec![panzer, sonic, hidden, kid, folder],
        )
    }

    #[test]
    fn searches_name_path_and_description_case_insensitively() {
        let catalog = sample_catalog();
        let query = GameQuery {
            text: Some("DRAGOON".to_owned()),
            ..GameQuery::default()
        };

        let result = GameQueryEngine::query(
            &catalog,
            "saturn::fixture",
            &query,
            None,
        );

        assert_eq!(result.total_entries, 1);
        assert_eq!(
            result.items[0].entry.name.as_deref(),
            Some("Panzer Dragoon Saga")
        );
    }

    #[test]
    fn filters_by_genre_developer_and_publisher() {
        let catalog = sample_catalog();
        let query = GameQuery {
            genre: Some("rpg".to_owned()),
            developer: Some("Team Andromeda".to_owned()),
            publisher: Some("Sega".to_owned()),
            ..GameQuery::default()
        };

        let result = GameQueryEngine::query(
            &catalog,
            "saturn::fixture",
            &query,
            None,
        );

        assert_eq!(result.total_entries, 1);
        assert_eq!(result.items[0].entry.name.as_deref(), Some("Panzer Dragoon Saga"));
    }

    #[test]
    fn excludes_hidden_games_and_folders_by_default() {
        let catalog = sample_catalog();
        let result = GameQueryEngine::query(
            &catalog,
            "saturn::fixture",
            &GameQuery::default(),
            None,
        );

        assert_eq!(result.total_entries, 3);
        assert!(result.items.iter().all(|item| item.entry.is_game()));
        assert!(result.items.iter().all(|item| item.entry.hidden != Some(true)));
    }

    #[test]
    fn includes_folders_only_when_requested() {
        let catalog = sample_catalog();
        let query = GameQuery {
            include_folders: true,
            ..GameQuery::default()
        };

        let result = GameQueryEngine::query(
            &catalog,
            "saturn::fixture",
            &query,
            None,
        );

        assert_eq!(result.total_entries, 4);
        assert!(result.items.iter().any(|item| item.entry.is_folder()));
    }

    #[test]
    fn filters_favorites_and_recent_games_from_persistent_state() {
        let catalog = sample_catalog();
        let mut state = AppState::default();
        let identity = GameIdentity::new(
            "saturn::fixture",
            "./Panzer Dragoon Saga.cue",
        );
        state.favorites.push(identity.clone());
        state.recent_games.push(ugee_state::RecentGame {
            game: identity,
            game_name: Some("Panzer Dragoon Saga".to_owned()),
            launch_count: 3,
            last_played_unix_ms: 99,
        });

        let favorites = GameQuery {
            favorites_only: true,
            ..GameQuery::default()
        };
        let favorite_result = GameQueryEngine::query(
            &catalog,
            "saturn::fixture",
            &favorites,
            Some(&state),
        );

        assert_eq!(favorite_result.total_entries, 1);
        assert!(favorite_result.items[0].is_favorite);

        let recent = GameQuery {
            recent_only: true,
            ..GameQuery::default()
        };
        let recent_result = GameQueryEngine::query(
            &catalog,
            "saturn::fixture",
            &recent,
            Some(&state),
        );

        assert_eq!(recent_result.total_entries, 1);
        assert!(recent_result.items[0].is_recent);
        assert_eq!(recent_result.items[0].launch_count, Some(3));
    }

    #[test]
    fn filters_entries_by_presence_or_absence_of_media() {
        let catalog = sample_catalog();
        let query = GameQuery {
            has_video: Some(true),
            has_image: Some(true),
            ..GameQuery::default()
        };

        let result = GameQueryEngine::query(
            &catalog,
            "saturn::fixture",
            &query,
            None,
        );

        assert_eq!(result.total_entries, 1);
        assert_eq!(result.items[0].entry.name.as_deref(), Some("Panzer Dragoon Saga"));

        let without_video = GameQuery {
            has_video: Some(false),
            ..GameQuery::default()
        };
        let result = GameQueryEngine::query(
            &catalog,
            "saturn::fixture",
            &without_video,
            None,
        );
        assert_eq!(result.total_entries, 2);
    }

    #[test]
    fn sorts_and_paginates_without_losing_source_indices() {
        let catalog = sample_catalog();
        let query = GameQuery {
            sort_by: SortField::Name,
            sort_direction: SortDirection::Descending,
            page: 2,
            page_size: 2,
            ..GameQuery::default()
        };

        let result = GameQueryEngine::query(
            &catalog,
            "saturn::fixture",
            &query,
            None,
        );

        assert_eq!(result.total_entries, 3);
        assert_eq!(result.total_pages, 2);
        assert_eq!(result.items.len(), 1);
        assert_eq!(result.items[0].entry.name.as_deref(), Some("Kids Game"));
    }

    #[test]
    fn clamps_page_size_and_handles_page_beyond_the_end() {
        let catalog = sample_catalog();
        let query = GameQuery {
            page: usize::MAX,
            page_size: usize::MAX,
            ..GameQuery::default()
        };

        let result = GameQueryEngine::query(
            &catalog,
            "saturn::fixture",
            &query,
            None,
        );

        assert_eq!(result.page_size, MAX_PAGE_SIZE);
        assert!(result.items.is_empty());
        assert_eq!(result.total_entries, 3);
    }

    #[test]
    fn keeps_duplicate_paths_as_separate_catalog_entries() {
        let duplicate = game("./same.cue", "First", None, None);
        let duplicate_2 = game("./same.cue", "Second", None, None);
        let catalog = GameCatalog::new("saturn", vec![duplicate, duplicate_2]);

        let result = GameQueryEngine::query(
            &catalog,
            "saturn::fixture",
            &GameQuery::default(),
            None,
        );

        assert_eq!(result.total_entries, 2);
        assert_eq!(result.items[0].original_index, 0);
        assert_eq!(result.items[1].original_index, 1);
    }

    #[test]
    fn sorts_missing_ratings_after_known_ratings_in_both_directions() {
        let mut first = game("./a.cue", "A", None, Some("0.8"));
        let second = game("./b.cue", "B", None, None);
        first.name = Some("A".to_owned());
        let catalog = GameCatalog::new("saturn", vec![second, first]);

        for direction in [SortDirection::Ascending, SortDirection::Descending] {
            let query = GameQuery {
                sort_by: SortField::Rating,
                sort_direction: direction,
                ..GameQuery::default()
            };
            let result = GameQueryEngine::query(
                &catalog,
                "saturn::fixture",
                &query,
                None,
            );
            assert_eq!(result.items[0].entry.name.as_deref(), Some("A"));
            assert_eq!(result.items[1].entry.name.as_deref(), Some("B"));
        }
    }


    #[test]
    fn indexed_query_matches_linear_query_results() {
        let catalog = sample_catalog();
        let index = GameLibraryIndex::build(&catalog);
        let query = GameQuery {
            text: Some("DRAGOON".to_owned()),
            sort_by: SortField::Name,
            ..GameQuery::default()
        };

        let linear = GameQueryEngine::query(
            &catalog,
            "saturn::fixture",
            &query,
            None,
        );
        let indexed = GameQueryEngine::query_indexed(
            &catalog,
            &index,
            "saturn::fixture",
            &query,
            None,
        )
        .unwrap();

        assert_eq!(linear.total_entries, indexed.total_entries);
        assert_eq!(
            linear.items.iter().map(|item| item.original_index).collect::<Vec<_>>(),
            indexed.items.iter().map(|item| item.original_index).collect::<Vec<_>>()
        );
    }

    #[test]
    fn indexed_query_falls_back_for_short_terms() {
        let catalog = sample_catalog();
        let index = GameLibraryIndex::build(&catalog);
        let query = GameQuery {
            text: Some("R".to_owned()),
            ..GameQuery::default()
        };

        let linear = GameQueryEngine::query(&catalog, "saturn::fixture", &query, None);
        let indexed = GameQueryEngine::query_indexed(
            &catalog,
            &index,
            "saturn::fixture",
            &query,
            None,
        )
        .unwrap();

        assert_eq!(linear.total_entries, indexed.total_entries);
    }


    #[test]
    fn indexed_candidates_are_verified_by_exact_text_filter() {
        let mut split_fields = game(
            "./bcd.cue",
            "abc title",
            None,
            None,
        );
        split_fields.description = Some("cde detail".to_owned());
        split_fields.developer = Some("def studio".to_owned());

        let catalog = GameCatalog::new("saturn", vec![split_fields]);
        let index = GameLibraryIndex::build(&catalog);

        // O índice encontra os trigrams em campos diferentes; a etapa de
        // filtro exato deve descartar o candidato porque "abcdef" não existe
        // integralmente em nenhum campo.
        assert_eq!(
            index.candidate_indices("abcdef"),
            Some(vec![0])
        );

        let query = GameQuery {
            text: Some("abcdef".to_owned()),
            ..GameQuery::default()
        };
        let result = GameQueryEngine::query_indexed(
            &catalog,
            &index,
            "saturn::fixture",
            &query,
            None,
        )
        .unwrap();

        assert_eq!(result.total_entries, 0);
        assert!(result.items.is_empty());
    }

    #[test]
    fn indexed_query_rejects_stale_catalog() {
        let catalog = sample_catalog();
        let index = GameLibraryIndex::build(&catalog);
        let mut changed = catalog.clone();
        changed.entries[0].name = Some("Changed name".to_owned());

        let error = GameQueryEngine::query_indexed(
            &changed,
            &index,
            "saturn::fixture",
            &GameQuery::default(),
            None,
        )
        .unwrap_err();

        assert_eq!(error, QueryError::IndexCatalogMismatch);
    }

    #[test]
    fn lists_unique_genres_without_folders() {
        let mut catalog = sample_catalog();
        catalog.entries[2].genre = Some("rpg".to_owned());

        let genres = GameQueryEngine::available_genres(&catalog);
        assert_eq!(genres, vec!["Adventure", "Racing", "RPG"]);
    }
}
