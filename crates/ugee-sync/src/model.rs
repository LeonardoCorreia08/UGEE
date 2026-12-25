use serde::{Deserialize, Serialize};
use ugee_domain::GameCatalog;

/// Define o tratamento das entradas ausentes durante a geração da proposta.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DraftOptions {
    /// Mantém jogos da gamelist que não foram localizados pelo scanner.
    ///
    /// Ativado por padrão para evitar remoções causadas por uma varredura
    /// incompleta, diretórios inacessíveis ou configuração incorreta.
    pub keep_missing: bool,
}

impl Default for DraftOptions {
    fn default() -> Self {
        Self { keep_missing: true }
    }
}

/// Resumo do conteúdo da proposta gerada.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DraftStats {
    pub existing_games: usize,
    pub scanned_games: usize,
    pub matched_preserved: usize,
    pub added_included: usize,
    pub missing_retained: usize,
    pub missing_omitted: usize,
    pub folders_preserved: usize,
    pub output_games: usize,
    pub output_entries: usize,
}

/// Proposta em memória. Não grava nem altera arquivos.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GamelistDraft {
    pub catalog: GameCatalog,
    pub stats: DraftStats,
    /// Snapshot semântico da gamelist usada como origem da proposta.
    ///
    /// É incluído no JSON para que a etapa de aplicação possa detectar
    /// alterações feitas no arquivo original depois da geração da proposta.
    #[serde(default)]
    pub source_snapshot: Option<GameCatalog>,
}
