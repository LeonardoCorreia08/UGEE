#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Relocation { pub offset: u64, pub symbol: String, pub addend: i64 }

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LinkError { UndefinedSymbol(String), OutOfBounds }
