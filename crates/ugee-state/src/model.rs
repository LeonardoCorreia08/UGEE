use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const CURRENT_SCHEMA_VERSION: u32 = 1;
pub const DEFAULT_RECENT_LIMIT: usize = 50;

/// Identidade estável de um jogo dentro de uma plataforma.
///
/// O caminho é preservado como informado pelo catálogo; não é canonicalizado
/// nem convertido em caminho absoluto.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameIdentity {
    pub platform_key: String,
    pub game_path: String,
}

impl GameIdentity {
    pub fn new(
        platform_key: impl Into<String>,
        game_path: impl Into<String>,
    ) -> Self {
        Self {
            platform_key: platform_key.into(),
            game_path: game_path.into(),
        }
    }

    pub fn is_valid(&self) -> bool {
        !self.platform_key.trim().is_empty() && !self.game_path.trim().is_empty()
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PlatformPreferences {
    pub sort_by: Option<String>,
    pub sort_ascending: Option<bool>,
    pub selected_view: Option<String>,
    pub filters: BTreeMap<String, String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentGame {
    pub game: GameIdentity,
    pub game_name: Option<String>,
    pub launch_count: u64,
    pub last_played_unix_ms: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct AppState {
    pub schema_version: u32,
    pub revision: u64,
    pub last_selected_platform_key: Option<String>,
    pub favorites: Vec<GameIdentity>,
    pub recent_games: Vec<RecentGame>,
    pub platform_preferences: BTreeMap<String, PlatformPreferences>,
}

impl Default for AppState {
    fn default() -> Self {
        Self {
            schema_version: CURRENT_SCHEMA_VERSION,
            revision: 0,
            last_selected_platform_key: None,
            favorites: Vec::new(),
            recent_games: Vec::new(),
            platform_preferences: BTreeMap::new(),
        }
    }
}

impl AppState {
    pub fn is_favorite(&self, game: &GameIdentity) -> bool {
        self.favorites.iter().any(|item| item == game)
    }

    pub fn recent_game(&self, game: &GameIdentity) -> Option<&RecentGame> {
        self.recent_games.iter().find(|item| &item.game == game)
    }

    pub fn platform_preferences(&self, platform_key: &str) -> Option<&PlatformPreferences> {
        self.platform_preferences.get(platform_key)
    }
}
