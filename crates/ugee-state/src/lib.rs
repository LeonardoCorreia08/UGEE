mod error;
mod model;
mod store;

pub use error::StateStoreError;
pub use model::{
    AppState, GameIdentity, PlatformPreferences, RecentGame, CURRENT_SCHEMA_VERSION,
    DEFAULT_RECENT_LIMIT,
};
pub use store::StateStore;
