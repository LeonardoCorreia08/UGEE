use serde::{Deserialize, Serialize};
use ugee_domain::GameEntry;

pub const DEFAULT_PAGE_SIZE: usize = 50;
pub const MAX_PAGE_SIZE: usize = 500;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SortField {
    #[default]
    Source,
    Name,
    Path,
    Genre,
    Developer,
    Publisher,
    ReleaseDate,
    Rating,
    PlayCount,
    LastPlayed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum SortDirection {
    #[default]
    Ascending,
    Descending,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GameQuery {
    pub text: Option<String>,
    pub genre: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub favorites_only: bool,
    pub recent_only: bool,
    pub include_hidden: bool,
    pub include_kid_games: bool,
    pub include_folders: bool,
    pub has_image: Option<bool>,
    pub has_video: Option<bool>,
    pub has_marquee: Option<bool>,
    pub has_fanart: Option<bool>,
    pub sort_by: SortField,
    pub sort_direction: SortDirection,
    /// Número da página, começando em 1.
    pub page: usize,
    /// Quantidade solicitada por página; o motor limita o máximo a 500.
    pub page_size: usize,
}

impl Default for GameQuery {
    fn default() -> Self {
        Self {
            text: None,
            genre: None,
            developer: None,
            publisher: None,
            favorites_only: false,
            recent_only: false,
            include_hidden: false,
            include_kid_games: true,
            include_folders: false,
            has_image: None,
            has_video: None,
            has_marquee: None,
            has_fanart: None,
            sort_by: SortField::Source,
            sort_direction: SortDirection::Ascending,
            page: 1,
            page_size: DEFAULT_PAGE_SIZE,
        }
    }
}

#[derive(Clone, Debug)]
pub struct GameQueryItem<'a> {
    /// Índice original na gamelist. Não deduplicar caminhos: a origem pode
    /// conter mais de uma entrada com o mesmo caminho.
    pub original_index: usize,
    pub entry: &'a GameEntry,
    pub is_favorite: bool,
    pub is_recent: bool,
    pub launch_count: Option<u64>,
    pub last_played_unix_ms: Option<u64>,
}

#[derive(Clone, Debug)]
pub struct GameQueryPage<'a> {
    pub page: usize,
    pub page_size: usize,
    pub total_entries: usize,
    pub total_pages: usize,
    pub items: Vec<GameQueryItem<'a>>,
}

impl GameQueryPage<'_> {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn has_next_page(&self) -> bool {
        self.page < self.total_pages
    }

    pub fn has_previous_page(&self) -> bool {
        self.page > 1 && self.total_pages > 0
    }
}
