mod engine;
mod error;
mod model;

pub use engine::GameQueryEngine;
pub use error::QueryError;
pub use model::{
    GameQuery, GameQueryItem, GameQueryPage, SortDirection, SortField,
    DEFAULT_PAGE_SIZE, MAX_PAGE_SIZE,
};

pub use ugee_index::GameLibraryIndex;
