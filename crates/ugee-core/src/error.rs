use std::{error::Error, fmt};

use ugee_binary::BinaryInspectError;
use ugee_config::SettingsImportError;
use ugee_emulator::EmulatorProfileError;
use ugee_input::InputProfileError;
use ugee_launch::LaunchPlanError;
use ugee_library::GamelistImportError;
use ugee_media::MediaResolveError;
use ugee_orchestrator::CoordinatorError;
use ugee_platforms::PlatformImportError;

/// Erros expostos pela fachada principal do UGEE.
#[derive(Debug)]
pub enum CoreError {
    PlatformImport(PlatformImportError),
    SettingsImport(SettingsImportError),
    GamelistImport(GamelistImportError),
    MediaResolve(MediaResolveError),
    Coordinator(CoordinatorError),
    StateStore(ugee_state::StateStoreError),
    Query(ugee_query::QueryError),
    Scan(ugee_scan::ScanError),
    Reconcile(ugee_reconcile::ReconcileError),
    GamelistDraft(ugee_sync::GamelistDraftError),
    GamelistApply(ugee_apply::ApplyError),
    EmulatorProfile(EmulatorProfileError),
    InputProfile(InputProfileError),
    LaunchPlan(LaunchPlanError),
    BinaryInspect(BinaryInspectError),
    GameEntryNotFound { entry_index: usize },
    PlatformNotFound { platform_key: String },
}

impl fmt::Display for CoreError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PlatformImport(source) => {
                write!(
                    f,
                    "não foi possível carregar o catálogo de plataformas: {source}"
                )
            }
            Self::SettingsImport(source) => {
                write!(f, "não foi possível carregar as configurações: {source}")
            }
            Self::GamelistImport(source) => {
                write!(
                    f,
                    "não foi possível carregar a biblioteca de jogos: {source}"
                )
            }
            Self::MediaResolve(source) => {
                write!(
                    f,
                    "não foi possível resolver as referências de mídia: {source}"
                )
            }
            Self::Coordinator(source) => {
                write!(f, "falha na coordenação do UGEE: {source}")
            }
            Self::StateStore(source) => {
                write!(f, "falha ao acessar o estado persistente do UGEE: {source}")
            }
            Self::Query(source) => write!(f, "falha na consulta da biblioteca: {source}"),
            Self::Scan(source) => write!(f, "falha ao examinar a biblioteca: {source}"),
            Self::Reconcile(source) => write!(f, "falha ao reconciliar a biblioteca: {source}"),
            Self::GamelistDraft(source) => {
                write!(f, "falha ao gerar proposta da gamelist: {source}")
            }
            Self::GamelistApply(source) => {
                write!(f, "falha ao aplicar proposta da gamelist: {source}")
            }
            Self::EmulatorProfile(source) => write!(f, "falha no perfil de emulador: {source}"),
            Self::InputProfile(source) => write!(f, "falha no perfil de controle: {source}"),
            Self::LaunchPlan(source) => write!(f, "falha ao criar plano de execução: {source}"),
            Self::BinaryInspect(source) => write!(f, "falha na inspeção binária: {source}"),
            Self::GameEntryNotFound { entry_index } => {
                write!(f, "entrada de jogo não encontrada no índice {entry_index}")
            }
            Self::PlatformNotFound { platform_key } => {
                write!(
                    f,
                    "a chave de plataforma '{platform_key}' não existe no catálogo"
                )
            }
        }
    }
}

impl Error for CoreError {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::PlatformImport(source) => Some(source),
            Self::SettingsImport(source) => Some(source),
            Self::GamelistImport(source) => Some(source),
            Self::MediaResolve(source) => Some(source),
            Self::Coordinator(source) => Some(source),
            Self::StateStore(source) => Some(source),
            Self::Query(source) => Some(source),
            Self::Scan(source) => Some(source),
            Self::Reconcile(source) => Some(source),
            Self::GamelistDraft(source) => Some(source),
            Self::GamelistApply(source) => Some(source),
            Self::EmulatorProfile(source) => Some(source),
            Self::InputProfile(source) => Some(source),
            Self::LaunchPlan(source) => Some(source),
            Self::BinaryInspect(source) => Some(source),
            Self::PlatformNotFound { .. } | Self::GameEntryNotFound { .. } => None,
        }
    }
}

impl From<PlatformImportError> for CoreError {
    fn from(value: PlatformImportError) -> Self {
        Self::PlatformImport(value)
    }
}

impl From<SettingsImportError> for CoreError {
    fn from(value: SettingsImportError) -> Self {
        Self::SettingsImport(value)
    }
}

impl From<GamelistImportError> for CoreError {
    fn from(value: GamelistImportError) -> Self {
        Self::GamelistImport(value)
    }
}

impl From<MediaResolveError> for CoreError {
    fn from(value: MediaResolveError) -> Self {
        Self::MediaResolve(value)
    }
}

impl From<CoordinatorError> for CoreError {
    fn from(value: CoordinatorError) -> Self {
        Self::Coordinator(value)
    }
}

impl From<ugee_state::StateStoreError> for CoreError {
    fn from(value: ugee_state::StateStoreError) -> Self {
        Self::StateStore(value)
    }
}

impl From<ugee_query::QueryError> for CoreError {
    fn from(value: ugee_query::QueryError) -> Self {
        Self::Query(value)
    }
}

impl From<ugee_scan::ScanError> for CoreError {
    fn from(value: ugee_scan::ScanError) -> Self {
        Self::Scan(value)
    }
}

impl From<ugee_reconcile::ReconcileError> for CoreError {
    fn from(value: ugee_reconcile::ReconcileError) -> Self {
        Self::Reconcile(value)
    }
}

impl From<ugee_sync::GamelistDraftError> for CoreError {
    fn from(value: ugee_sync::GamelistDraftError) -> Self {
        Self::GamelistDraft(value)
    }
}

impl From<ugee_apply::ApplyError> for CoreError {
    fn from(value: ugee_apply::ApplyError) -> Self {
        Self::GamelistApply(value)
    }
}

impl From<EmulatorProfileError> for CoreError {
    fn from(value: EmulatorProfileError) -> Self {
        Self::EmulatorProfile(value)
    }
}

impl From<InputProfileError> for CoreError {
    fn from(value: InputProfileError) -> Self {
        Self::InputProfile(value)
    }
}

impl From<LaunchPlanError> for CoreError {
    fn from(value: LaunchPlanError) -> Self {
        Self::LaunchPlan(value)
    }
}

impl From<BinaryInspectError> for CoreError {
    fn from(value: BinaryInspectError) -> Self {
        Self::BinaryInspect(value)
    }
}
