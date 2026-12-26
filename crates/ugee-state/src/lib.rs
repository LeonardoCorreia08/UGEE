mod error;
mod model;
mod store;

pub use error::StateStoreError;
pub use model::{
    AppState, CURRENT_SCHEMA_VERSION, DEFAULT_RECENT_LIMIT, GameIdentity, PlatformPreferences,
    RecentGame,
};
pub use store::StateStore;
