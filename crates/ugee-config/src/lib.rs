mod error;
mod model;
mod parser;
mod secret;

pub use error::SettingsImportError;
pub use model::{
    GameSettings, PlatformSettings, Setting, SettingKind, SettingValue, SettingsCatalog,
    SettingsStats,
};
pub use parser::{parse_settings_from_file, parse_settings_from_str};
