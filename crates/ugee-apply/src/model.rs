use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Opções para instalar uma proposta aprovada.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyOptions {
    /// Caminho explícito do backup. Quando ausente, um nome exclusivo é gerado
    /// ao lado do arquivo original.
    pub backup_path: Option<PathBuf>,
}

/// Resultado da aplicação da proposta.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ApplyReport {
    pub target_path: String,
    pub backup_path: String,
    pub bytes_written: u64,
    pub games: usize,
    pub entries: usize,
    /// Se a limpeza do arquivo temporário de rollback falhar, o caminho fica
    /// informado para recuperação manual.
    pub recovery_path: Option<String>,
}
