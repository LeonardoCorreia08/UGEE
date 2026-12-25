mod error;
mod parser;

pub use error::PlatformImportError;
pub use parser::{parse_platforms_from_file, parse_platforms_from_str};
