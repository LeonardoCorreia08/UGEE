mod catalog;
mod game;
mod platform;

pub use catalog::{CatalogStats, DuplicatePlatformId, PlatformCatalog};
pub use platform::{CoreBinding, EmulatorBinding, Platform};

pub const UGEE_DOMAIN_VERSION: &str = env!("CARGO_PKG_VERSION");

pub use game::{GameCatalog, GameCatalogStats, GameEntry, GameEntryKind, GameMedia};
