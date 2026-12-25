mod error;
mod parser;

pub use error::GamelistImportError;
pub use parser::{parse_gamelist_from_file, parse_gamelist_from_str};
