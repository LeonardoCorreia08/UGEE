mod engine;
mod error;
mod model;

pub use engine::GameQueryEngine;
pub use error::QueryError;
pub use model::{
    DEFAULT_PAGE_SIZE, GameQuery, GameQueryItem, GameQueryPage, MAX_PAGE_SIZE, SortDirection,
    SortField,
};

pub use ugee_index::GameLibraryIndex;
