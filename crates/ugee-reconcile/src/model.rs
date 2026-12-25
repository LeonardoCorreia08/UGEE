use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum PathComparison {
    /// Compara os caminhos após normalizar separadores e prefixos `./`,
    /// preservando diferenças entre maiúsculas e minúsculas.
    Exact,
    /// Comportamento padrão para instalações Windows: ignora caixa.
    #[default]
    CaseInsensitive,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ReconcileOptions {
    pub path_comparison: PathComparison,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct IndexedPath {
    /// Índice original no catálogo de origem.
    pub source_index: usize,
    pub path: String,
    pub name: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EntryMatch {
    pub existing_index: usize,
    pub scanned_index: usize,
    pub existing_path: String,
    pub scanned_path: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PathConflict {
    pub normalized_path: String,
    pub existing_entries: Vec<IndexedPath>,
    pub scanned_entries: Vec<IndexedPath>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcileStats {
    pub existing_games: usize,
    pub scanned_games: usize,
    pub matched: usize,
    pub added: usize,
    pub missing: usize,
    pub conflicts: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReconcilePlan {
    pub platform_id: String,
    pub options: ReconcileOptions,
    pub stats: ReconcileStats,
    pub matched: Vec<EntryMatch>,
    /// Jogos encontrados pelo scanner que ainda não aparecem na gamelist.
    pub added: Vec<IndexedPath>,
    /// Jogos da gamelist que não foram encontrados pelo scanner.
    /// São apenas sinalizados; não são apagados.
    pub missing: Vec<IndexedPath>,
    /// Caminhos ambíguos em um ou nos dois catálogos.
    pub conflicts: Vec<PathConflict>,
}
