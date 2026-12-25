use serde::{Deserialize, Serialize};

use ugee_domain::GameEntryKind;

/// Controles da auditoria. Por padrão, verifica ROMs e referências de mídia.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuditOptions {
    pub check_game_paths: bool,
    pub check_media_references: bool,
}

impl Default for AuditOptions {
    fn default() -> Self {
        Self {
            check_game_paths: true,
            check_media_references: true,
        }
    }
}

/// Severidade informativa de uma inconsistência encontrada.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AuditSeverity {
    Error,
    Warning,
}

/// Tipo estável e serializável da ocorrência.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum AuditFindingKind {
    GamePathMissing,
    GamePathIsDirectory,
    GamePathInaccessible,
    GamePathOther,
    InvalidGamePath,
    DuplicateGamePath,
    MediaMissing,
    MediaIsDirectory,
    MediaInaccessible,
    MediaOther,
    InvalidMediaPath,
}

/// Uma ocorrência encontrada sem alterar a biblioteca.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuditFinding {
    pub severity: AuditSeverity,
    pub kind: AuditFindingKind,
    pub entry_index: usize,
    pub entry_kind: GameEntryKind,
    pub game_path: String,
    pub game_name: Option<String>,
    pub reference_type: Option<String>,
    pub original_path: String,
    pub resolved_path: Option<String>,
    pub message: String,
}

/// Contadores consolidados da verificação.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuditStats {
    pub games_checked: usize,
    pub game_files_found: usize,
    pub game_files_missing: usize,
    pub game_files_inaccessible: usize,
    pub game_paths_directories: usize,
    pub game_paths_other: usize,
    pub game_paths_invalid: usize,
    pub duplicate_game_paths: usize,
    pub media_references_checked: usize,
    pub media_files_found: usize,
    pub media_missing: usize,
    pub media_directories: usize,
    pub media_inaccessible: usize,
    pub media_other: usize,
    pub media_paths_invalid: usize,
    pub errors: usize,
    pub warnings: usize,
    pub findings: usize,
}

/// Relatório completo da auditoria. A operação é somente de leitura.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AuditReport {
    pub platform_id: String,
    pub source_file: Option<String>,
    pub base_directory: String,
    pub options: AuditOptions,
    pub stats: AuditStats,
    pub findings: Vec<AuditFinding>,
}
