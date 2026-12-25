#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Symbol { pub name: String, pub address: u64, pub size: Option<u64>, pub kind: SymbolKind }

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SymbolKind { Function, Data, Label, Unknown }
