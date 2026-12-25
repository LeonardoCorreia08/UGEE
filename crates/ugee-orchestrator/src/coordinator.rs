use ugee_domain::{GameCatalog, PlatformCatalog};
use ugee_launch::{build_launch_plan, LaunchPlan, LaunchSelection};
use ugee_runtime::{ExecutionOptions, LaunchRuntime, PreparedLaunch, RuntimeBindings};
use ugee_session::{SessionId, SessionManager, SessionSnapshot};

use crate::CoordinatorError;

/// Coordena o fluxo de lançamento sem misturar as responsabilidades dos módulos.
///
/// O coordenador:
/// 1. localiza uma plataforma por sua chave estável;
/// 2. valida a gamelist e seleciona uma entrada pelo índice preservado no XML;
/// 3. delega a criação do plano a `ugee-launch`;
/// 4. delega a preparação de executável/argumentos a `ugee-runtime`;
/// 5. inicia e acompanha processos por `ugee-session`.
///
/// Nenhum processo é iniciado por `plan_launch` ou `prepare_launch`.
/// A execução só acontece quando `start_session` é chamado explicitamente.
pub struct LaunchCoordinator {
    sessions: SessionManager,
}

impl Default for LaunchCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl LaunchCoordinator {
    pub fn new() -> Self {
        Self {
            sessions: SessionManager::new(),
        }
    }

    /// Cria um plano usando a chave estável da plataforma e o índice da entrada.
    ///
    /// `entry_index` é o índice na lista completa `GameCatalog::entries`, incluindo
    /// pastas. A escolha por índice evita colapsar caminhos ROM duplicados.
    pub fn plan_launch(
        &self,
        platforms: &PlatformCatalog,
        games: &GameCatalog,
        platform_key: &str,
        entry_index: usize,
        selection: &LaunchSelection,
    ) -> Result<LaunchPlan, CoordinatorError> {
        let platform = platforms
            .find_by_stable_key(platform_key)
            .ok_or_else(|| CoordinatorError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            })?;

        if games.platform_id != platform.id {
            return Err(CoordinatorError::GameCatalogPlatformMismatch {
                catalog_platform_id: games.platform_id.clone(),
                selected_platform_id: platform.id.clone(),
            });
        }

        let game = games.entries.get(entry_index).ok_or(
            CoordinatorError::GameEntryIndexOutOfRange {
                index: entry_index,
                entries: games.entries.len(),
            },
        )?;

        Ok(build_launch_plan(platform, game, selection)?)
    }

    /// Resolve os placeholders e monta `program`/`args`, sem iniciar processo.
    pub fn prepare_launch(
        &self,
        plan: &LaunchPlan,
        runtime_bindings: &RuntimeBindings,
    ) -> Result<PreparedLaunch, CoordinatorError> {
        Ok(LaunchRuntime::prepare(plan, runtime_bindings)?)
    }

    /// Inicia explicitamente o processo preparado e registra uma sessão.
    pub fn start_session(
        &mut self,
        launch: &PreparedLaunch,
        options: &ExecutionOptions,
    ) -> Result<SessionSnapshot, CoordinatorError> {
        Ok(self.sessions.start(launch, options)?)
    }

    /// Consulta uma sessão sem bloquear.
    pub fn poll_session(
        &mut self,
        id: SessionId,
    ) -> Result<SessionSnapshot, CoordinatorError> {
        Ok(self.sessions.poll(id)?)
    }

    /// Atualiza e retorna todas as sessões conhecidas.
    pub fn poll_all_sessions(&mut self) -> Result<Vec<SessionSnapshot>, CoordinatorError> {
        Ok(self.sessions.poll_all()?)
    }

    /// Aguarda o encerramento de uma sessão. Esta chamada pode bloquear.
    pub fn wait_for_session(
        &mut self,
        id: SessionId,
    ) -> Result<SessionSnapshot, CoordinatorError> {
        Ok(self.sessions.wait(id)?)
    }

    /// Encerra à força o processo associado à sessão.
    pub fn terminate_session(
        &mut self,
        id: SessionId,
    ) -> Result<SessionSnapshot, CoordinatorError> {
        Ok(self.sessions.terminate(id)?)
    }

    /// Remove uma sessão somente depois que o processo terminou.
    pub fn forget_session(&mut self, id: SessionId) -> Result<(), CoordinatorError> {
        Ok(self.sessions.forget(id)?)
    }

    pub fn get_session(&self, id: SessionId) -> Result<SessionSnapshot, CoordinatorError> {
        Ok(self.sessions.get(id)?)
    }

    pub fn list_sessions(&self) -> Vec<SessionSnapshot> {
        self.sessions.list()
    }

    pub fn active_session_count(&self) -> usize {
        self.sessions.active_count()
    }

    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use ugee_domain::{
        CoreBinding, EmulatorBinding, GameEntry, GameEntryKind, GameMedia, Platform,
    };
    use ugee_launch::LaunchSelection;
    use ugee_runtime::RuntimeBindings;

    fn platform(rom_path_template: &str) -> Platform {
        Platform {
            id: "saturn".to_owned(),
            full_name: "Sega Saturn".to_owned(),
            manufacturer: Some("Sega".to_owned()),
            release: Some("1994".to_owned()),
            hardware: Some("console".to_owned()),
            rom_path_template: rom_path_template.to_owned(),
            accepted_extensions: vec![".cue".to_owned(), ".chd".to_owned()],
            launch_command_template: r#""%HOME%\emulatorLauncher.exe" %CONTROLLERSCONFIG% -system %SYSTEM% -emulator %EMULATOR% -core %CORE% -rom "%ROM%""#
                .to_owned(),
            emulators: vec![EmulatorBinding {
                id: "libretro".to_owned(),
                command_template: None,
                cores: vec![CoreBinding {
                    id: "mednafen_saturn".to_owned(),
                }],
            }],
            platform_aliases: vec!["saturn".to_owned()],
            theme_id: "saturn".to_owned(),
            group: None,
        }
    }

    fn game(path: &str, name: &str) -> GameEntry {
        GameEntry {
            kind: GameEntryKind::Game,
            path: path.to_owned(),
            name: Some(name.to_owned()),
            description: None,
            rating: None,
            release_date: None,
            developer: None,
            publisher: None,
            genre: None,
            players: None,
            favorite: None,
            play_count: None,
            last_played: None,
            hidden: None,
            kid_game: None,
            hash: None,
            media: GameMedia::default(),
            extra_metadata: BTreeMap::new(),
        }
    }

    fn catalogs() -> (PlatformCatalog, GameCatalog) {
        let first = platform(r"~\..\roms\saturn-a");
        let second = platform(r"~\..\roms\saturn-b");
        let games = GameCatalog::new(
            "saturn",
            vec![
                game("./Jogo Ficticio UGEE 01.cue", "Jogo Fictício UGEE 01"),
                game("./Jogo Ficticio UGEE 02.cue", "Jogo Fictício UGEE 02"),
            ],
        );
        (PlatformCatalog::new(vec![first, second]), games)
    }

    fn selection() -> LaunchSelection {
        LaunchSelection::new("libretro", Some("mednafen_saturn".to_owned()))
    }

    #[test]
    fn plans_against_the_exact_stable_platform_key() {
        let coordinator = LaunchCoordinator::new();
        let (platforms, games) = catalogs();
        let key = platforms.platforms[1].stable_key();

        let plan = coordinator
            .plan_launch(&platforms, &games, &key, 0, &selection())
            .unwrap();

        assert_eq!(plan.platform_id, "saturn");
        assert_eq!(plan.platform_key, key);
        assert_eq!(plan.game_path, "./Jogo Ficticio UGEE 01.cue");
        assert_eq!(plan.core_id.as_deref(), Some("mednafen_saturn"));
    }

    #[test]
    fn rejects_unknown_platform_key() {
        let coordinator = LaunchCoordinator::new();
        let (platforms, games) = catalogs();

        let error = coordinator
            .plan_launch(&platforms, &games, "saturn::missing", 0, &selection())
            .unwrap_err();

        assert!(matches!(
            error,
            CoordinatorError::PlatformNotFound { .. }
        ));
    }

    #[test]
    fn rejects_a_game_catalog_for_another_platform() {
        let coordinator = LaunchCoordinator::new();
        let (platforms, mut games) = catalogs();
        games.platform_id = "ps2".to_owned();
        let key = platforms.platforms[0].stable_key();

        let error = coordinator
            .plan_launch(&platforms, &games, &key, 0, &selection())
            .unwrap_err();

        assert!(matches!(
            error,
            CoordinatorError::GameCatalogPlatformMismatch { .. }
        ));
    }

    #[test]
    fn rejects_an_entry_index_outside_the_catalog() {
        let coordinator = LaunchCoordinator::new();
        let (platforms, games) = catalogs();
        let key = platforms.platforms[0].stable_key();

        let error = coordinator
            .plan_launch(&platforms, &games, &key, 99, &selection())
            .unwrap_err();

        assert!(matches!(
            error,
            CoordinatorError::GameEntryIndexOutOfRange {
                index: 99,
                entries: 2
            }
        ));
    }

    #[test]
    fn delegates_folder_validation_to_the_launch_module() {
        let coordinator = LaunchCoordinator::new();
        let (platforms, mut games) = catalogs();
        games.entries[0].kind = GameEntryKind::Folder;
        let key = platforms.platforms[0].stable_key();

        let error = coordinator
            .plan_launch(&platforms, &games, &key, 0, &selection())
            .unwrap_err();

        assert!(matches!(
            error,
            CoordinatorError::LaunchPlan(_)
        ));
    }

    #[test]
    fn prepares_runtime_bindings_without_starting_a_session() {
        let coordinator = LaunchCoordinator::new();
        let (platforms, games) = catalogs();
        let key = platforms.platforms[0].stable_key();
        let plan = coordinator
            .plan_launch(&platforms, &games, &key, 0, &selection())
            .unwrap();

        let mut bindings = RuntimeBindings::new();
        bindings.insert("HOME", r"D:\UGEE-TEST\GPBOX");
        bindings.insert(
            "CONTROLLERSCONFIG",
            r"D:\UGEE-TEST\controllers.cfg",
        );

        let prepared = coordinator.prepare_launch(&plan, &bindings).unwrap();

        assert_eq!(
            prepared.program,
            r"D:\UGEE-TEST\GPBOX\emulatorLauncher.exe"
        );
        assert_eq!(prepared.args[0], r"D:\UGEE-TEST\controllers.cfg");
        let rom_index = prepared
            .args
            .iter()
            .position(|argument| argument == "-rom")
            .unwrap();
        assert_eq!(
            prepared.args[rom_index + 1],
            "./Jogo Ficticio UGEE 01.cue"
        );
        assert!(coordinator.is_empty());
    }

    #[test]
    fn coordinator_starts_with_no_sessions() {
        let coordinator = LaunchCoordinator::new();

        assert!(coordinator.is_empty());
        assert_eq!(coordinator.active_session_count(), 0);
        assert!(coordinator.list_sessions().is_empty());
    }
}
