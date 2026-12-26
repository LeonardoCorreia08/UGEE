use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Indica se a entrada da gamelist representa um jogo ou uma pasta.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum GameEntryKind {
    Game,
    Folder,
}

/// Referências de mídia preservadas exatamente como aparecem no XML.
///
/// Os caminhos ainda não são resolvidos. Exemplos aceitos pelo formato
/// EmulationStation incluem caminhos absolutos, `./arquivo` e `~/arquivo`.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameMedia {
    pub references: BTreeMap<String, String>,
}

impl GameMedia {
    pub fn get(&self, kind: &str) -> Option<&str> {
        self.references.get(kind).map(String::as_str)
    }

    pub fn image(&self) -> Option<&str> {
        self.get("image")
    }

    pub fn thumbnail(&self) -> Option<&str> {
        self.get("thumbnail")
    }

    pub fn video(&self) -> Option<&str> {
        self.get("video")
    }

    pub fn marquee(&self) -> Option<&str> {
        self.get("marquee")
    }

    pub fn fanart(&self) -> Option<&str> {
        self.get("fanart")
    }
}

/// Metadados de uma entrada de jogo ou pasta.
///
/// Valores numéricos e datas permanecem como strings nesta fase para
/// preservar a representação original e evitar perder formatos de forks.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameEntry {
    pub kind: GameEntryKind,
    /// Caminho da ROM ou pasta exatamente como declarado no XML.
    pub path: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub rating: Option<String>,
    pub release_date: Option<String>,
    pub developer: Option<String>,
    pub publisher: Option<String>,
    pub genre: Option<String>,
    pub players: Option<String>,
    pub favorite: Option<bool>,
    pub play_count: Option<String>,
    pub last_played: Option<String>,
    pub hidden: Option<bool>,
    pub kid_game: Option<bool>,
    pub hash: Option<String>,
    pub media: GameMedia,
    /// Metadados adicionais de forks/temas que ainda não têm campo próprio.
    pub extra_metadata: BTreeMap<String, Vec<String>>,
}

impl GameEntry {
    pub fn is_game(&self) -> bool {
        self.kind == GameEntryKind::Game
    }

    pub fn is_folder(&self) -> bool {
        self.kind == GameEntryKind::Folder
    }

    /// Chave lógica local ao sistema. Não presume que o caminho seja único.
    pub fn logical_key(&self, platform_id: &str) -> String {
        format!("{platform_id}::{}", self.path)
    }
}

/// Gamelist importada para uma plataforma.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameCatalog {
    pub platform_id: String,
    /// Caminho do XML de origem, quando lido de arquivo.
    pub source_file: Option<String>,
    /// A ordem original das entradas é preservada.
    pub entries: Vec<GameEntry>,
}

impl GameCatalog {
    pub fn new(platform_id: impl Into<String>, entries: Vec<GameEntry>) -> Self {
        Self {
            platform_id: platform_id.into(),
            source_file: None,
            entries,
        }
    }

    pub fn games(&self) -> impl Iterator<Item = &GameEntry> {
        self.entries.iter().filter(|entry| entry.is_game())
    }

    pub fn folders(&self) -> impl Iterator<Item = &GameEntry> {
        self.entries.iter().filter(|entry| entry.is_folder())
    }

    pub fn stats(&self) -> GameCatalogStats {
        let mut paths = std::collections::HashSet::new();
        let mut duplicate_paths = Vec::new();
        let mut games_with_image = 0;
        let mut games_with_video = 0;
        let mut games_with_marquee = 0;
        let mut games_with_fanart = 0;

        for entry in &self.entries {
            if !paths.insert(entry.path.clone()) && !duplicate_paths.contains(&entry.path) {
                duplicate_paths.push(entry.path.clone());
            }

            if entry.is_game() {
                games_with_image += if entry.media.image().is_some() { 1 } else { 0 };
                games_with_video += if entry.media.video().is_some() { 1 } else { 0 };
                games_with_marquee += if entry.media.marquee().is_some() {
                    1
                } else {
                    0
                };
                games_with_fanart += if entry.media.fanart().is_some() { 1 } else { 0 };
            }
        }

        GameCatalogStats {
            total_entries: self.entries.len(),
            games: self.games().count(),
            folders: self.folders().count(),
            games_with_image,
            games_with_video,
            games_with_marquee,
            games_with_fanart,
            duplicate_paths,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameCatalogStats {
    pub total_entries: usize,
    pub games: usize,
    pub folders: usize,
    pub games_with_image: usize,
    pub games_with_video: usize,
    pub games_with_marquee: usize,
    pub games_with_fanart: usize,
    pub duplicate_paths: Vec<String>,
}
