use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use ugee_domain::GameCatalog;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScanOptions {
    /// Percorre subdiretórios quando habilitado.
    pub recursive: bool,
    /// Inclui arquivos e diretórios cujo nome começa com ponto.
    pub include_hidden: bool,
    /// Profundidade máxima abaixo da raiz. `None` significa sem limite.
    /// A raiz está na profundidade zero.
    pub max_depth: Option<usize>,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self {
            recursive: false,
            include_hidden: false,
            max_depth: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ScanDiagnosticKind {
    DirectoryReadFailed,
    EntryReadFailed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanDiagnostic {
    pub kind: ScanDiagnosticKind,
    pub path: PathBuf,
    pub message: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanStats {
    pub directories_scanned: usize,
    pub files_examined: usize,
    pub games_found: usize,
    pub unsupported_files: usize,
    pub hidden_entries_skipped: usize,
    pub symbolic_links_skipped: usize,
    pub read_errors: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ScanResult {
    pub catalog: GameCatalog,
    pub stats: ScanStats,
    pub diagnostics: Vec<ScanDiagnostic>,
}
