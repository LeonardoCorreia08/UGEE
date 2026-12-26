use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum SettingKind {
    Boolean,
    Integer,
    String,
    Secret,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", content = "value", rename_all = "camelCase")]
pub enum SettingValue {
    Boolean(bool),
    Integer(i64),
    String(String),
    /// O conteúdo original nunca é mantido nem serializado.
    RedactedSecret {
        configured: bool,
    },
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct Setting {
    /// Nome da propriedade dentro do escopo. Configurações globais preservam
    /// o nome completo de origem, por exemplo `global.ratio`.
    pub key: String,
    pub kind: SettingKind,
    pub value: SettingValue,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PlatformSettings {
    pub platform_id: String,
    pub settings: Vec<Setting>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct GameSettings {
    pub platform_id: String,
    pub rom_file: String,
    pub settings: Vec<Setting>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SettingsCatalog {
    pub global: Vec<Setting>,
    pub platforms: Vec<PlatformSettings>,
    pub games: Vec<GameSettings>,
    /// Somente os nomes das configurações sensíveis; nunca os seus valores.
    pub redacted_secret_keys: Vec<String>,
    /// IDs encontrados em overrides de jogos, mas ausentes no es_systems.cfg.
    pub unmatched_game_platform_ids: Vec<String>,
}

impl SettingsCatalog {
    pub fn stats(&self) -> SettingsStats {
        SettingsStats {
            global_settings: self.global.len(),
            platform_settings: self.platforms.iter().map(|item| item.settings.len()).sum(),
            game_settings: self.games.iter().map(|item| item.settings.len()).sum(),
            platform_groups: self.platforms.len(),
            game_groups: self.games.len(),
            redacted_secrets: self.redacted_secret_keys.len(),
            unmatched_game_platform_ids: self.unmatched_game_platform_ids.clone(),
        }
    }

    pub fn platform(&self, platform_id: &str) -> Option<&PlatformSettings> {
        self.platforms
            .iter()
            .find(|item| item.platform_id == platform_id)
    }

    pub fn game(&self, platform_id: &str, rom_file: &str) -> Option<&GameSettings> {
        self.games
            .iter()
            .find(|item| item.platform_id == platform_id && item.rom_file == rom_file)
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SettingsStats {
    pub global_settings: usize,
    pub platform_settings: usize,
    pub game_settings: usize,
    pub platform_groups: usize,
    pub game_groups: usize,
    pub redacted_secrets: usize,
    pub unmatched_game_platform_ids: Vec<String>,
}
