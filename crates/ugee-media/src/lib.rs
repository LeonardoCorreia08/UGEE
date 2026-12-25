mod catalog;
mod error;
mod resolver;

pub use catalog::{
    MediaCatalogStats, ResolvedGameMedia, ResolvedMediaCatalog, ResolvedMediaReference,
};
pub use error::MediaResolveError;
pub use resolver::{
    MediaAvailability, MediaPathKind, MediaResolver, ResolvedMediaAsset, classify_media_path,
};
