use std::path::Path;
use ugee_binary::{BinaryInspector, BinaryInspectionReport};

use ugee_config::{parse_settings_from_file, SettingsCatalog, SettingsStats};
use ugee_domain::{CatalogStats, GameCatalog, PlatformCatalog};
use ugee_launch::{build_launch_plan, LaunchPlan, LaunchSelection};
use ugee_emulator::EmulatorProfileCatalog;
use ugee_input::{InputProfile, InputProfileCatalog};
use ugee_library::parse_gamelist_from_file;
use ugee_media::{MediaResolver, ResolvedMediaCatalog};
use ugee_orchestrator::{
    LaunchCoordinator, ProcessState, SessionId, SessionSnapshot,
};
use ugee_platforms::parse_platforms_from_file;
use ugee_runtime::{ExecutionOptions, PreparedLaunch, RuntimeBindings};
use ugee_state::StateStore;
use ugee_scan::{scan_platform, ScanOptions, ScanResult};
use ugee_query::{GameLibraryIndex, GameQuery, GameQueryEngine, GameQueryPage};
use ugee_reconcile::{build_reconcile_plan, ReconcileOptions, ReconcilePlan};
use ugee_sync::{build_gamelist_draft, DraftOptions, GamelistDraft};
use ugee_apply::{apply_gamelist_draft, ApplyOptions, ApplyReport};
use ugee_audit::{audit_catalog, AuditOptions, AuditReport};

use crate::{CoreError, CorePaths};

/// Resumo não sensível do estado carregado pelo núcleo.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoreOverview {
    pub platform_stats: CatalogStats,
    pub settings_stats: SettingsStats,
}

/// Fachada da aplicação. Mantém os catálogos e delega operações especializadas
/// aos módulos de importação, mídia e coordenação.
///
/// Abrir o núcleo não inicia processos. A execução exige uma chamada explícita
/// a `start_session`.
pub struct UgeeCore {
    paths: CorePaths,
    platforms: PlatformCatalog,
    settings: SettingsCatalog,
    coordinator: LaunchCoordinator,
    state: Option<StateStore>,
}

impl UgeeCore {
    /// Abre a configuração principal do UGEE a partir dos dois arquivos
    /// fornecidos pela aplicação.
    pub fn open(paths: CorePaths) -> Result<Self, CoreError> {
        let platforms = parse_platforms_from_file(&paths.systems_file)?;
        let settings = parse_settings_from_file(&paths.settings_file, &platforms)?;

        Ok(Self {
            paths,
            platforms,
            settings,
            coordinator: LaunchCoordinator::new(),
            state: None,
        })
    }


    /// Abre a fachada e conecta o arquivo de estado próprio do UGEE.
    ///
    /// O arquivo é independente das configurações importadas do GPBOX.
    pub fn open_with_state(
        paths: CorePaths,
        state_file: impl Into<std::path::PathBuf>,
    ) -> Result<Self, CoreError> {
        let mut core = Self::open(paths)?;
        core.state = Some(StateStore::open(state_file)?);
        Ok(core)
    }

    pub fn state(&self) -> Option<&StateStore> {
        self.state.as_ref()
    }

    pub fn state_mut(&mut self) -> Option<&mut StateStore> {
        self.state.as_mut()
    }

    pub fn paths(&self) -> &CorePaths {
        &self.paths
    }

    pub fn platforms(&self) -> &PlatformCatalog {
        &self.platforms
    }

    pub fn settings(&self) -> &SettingsCatalog {
        &self.settings
    }

    pub fn overview(&self) -> CoreOverview {
        CoreOverview {
            platform_stats: self.platforms.stats(),
            settings_stats: self.settings.stats(),
        }
    }

    /// Importa uma gamelist usando a identidade da plataforma selecionada.
    ///
    /// `platform_key` deve ser a chave estável do registro, não apenas o ID.
    /// Isso preserva distinção entre registros que compartilham o mesmo ID.
    pub fn load_game_catalog(
        &self,
        platform_key: &str,
        gamelist_file: impl AsRef<Path>,
    ) -> Result<GameCatalog, CoreError> {
        let platform = self
            .platforms
            .find_by_stable_key(platform_key)
            .ok_or_else(|| CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            })?;

        Ok(parse_gamelist_from_file(
            gamelist_file,
            platform.id.clone(),
        )?)
    }

    /// Resolve referências de mídia. A pasta-base e o HOME são explícitos:
    /// o núcleo não presume a localização da instalação GPBOX.
    pub fn resolve_media_catalog(
        &self,
        games: &GameCatalog,
        base_directory: impl Into<std::path::PathBuf>,
        home_directory: Option<std::path::PathBuf>,
    ) -> Result<ResolvedMediaCatalog, CoreError> {
        let resolver =
            MediaResolver::new(base_directory).with_home_dir(home_directory);
        Ok(resolver.resolve_catalog(games)?)
    }


    /// Pesquisa e pagina a biblioteca. Os filtros de favoritos e recentes
    /// usam o estado persistente quando `open_with_state` foi utilizado.
    pub fn query_games<'a>(
        &self,
        games: &'a GameCatalog,
        platform_key: &str,
        query: &GameQuery,
    ) -> Result<GameQueryPage<'a>, CoreError> {
        let platform = self
            .platforms
            .find_by_stable_key(platform_key)
            .ok_or_else(|| CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            })?;

        if games.platform_id != platform.id {
            return Err(CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            });
        }

        let state = self.state.as_ref().map(StateStore::state);
        Ok(GameQueryEngine::query(
            games,
            platform_key,
            query,
            state,
        ))
    }


    /// Consulta usando um índice pré-construído. O índice deve pertencer à
    /// mesma versão do catálogo; índices obsoletos são rejeitados.
    pub fn query_games_indexed<'a>(
        &self,
        games: &'a GameCatalog,
        index: &GameLibraryIndex,
        platform_key: &str,
        query: &GameQuery,
    ) -> Result<GameQueryPage<'a>, CoreError> {
        let platform = self
            .platforms
            .find_by_stable_key(platform_key)
            .ok_or_else(|| CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            })?;

        if games.platform_id != platform.id {
            return Err(CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            });
        }

        let state = self.state.as_ref().map(StateStore::state);
        Ok(GameQueryEngine::query_indexed(
            games,
            index,
            platform_key,
            query,
            state,
        )?)
    }


    /// Descobre ROMs em uma pasta selecionada, usando as extensões da
    /// plataforma. O resultado é em memória e não grava gamelist.xml.
    pub fn scan_platform_library(
        &self,
        platform_key: &str,
        root: impl AsRef<Path>,
        options: &ScanOptions,
    ) -> Result<ScanResult, CoreError> {
        let platform = self
            .platforms
            .find_by_stable_key(platform_key)
            .ok_or_else(|| CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            })?;

        Ok(scan_platform(platform, root, options)?)
    }


    /// Compara a gamelist atual com o resultado do scanner sem modificar
    /// qualquer arquivo ou catálogo de origem.
    pub fn reconcile_library(
        &self,
        platform_key: &str,
        existing: &GameCatalog,
        scanned: &GameCatalog,
        options: &ReconcileOptions,
    ) -> Result<ReconcilePlan, CoreError> {
        let platform = self
            .platforms
            .find_by_stable_key(platform_key)
            .ok_or_else(|| CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            })?;

        if existing.platform_id != platform.id || scanned.platform_id != platform.id {
            return Err(CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            });
        }

        Ok(build_reconcile_plan(existing, scanned, options)?)
    }


    /// Cria uma proposta de gamelist a partir de uma reconciliação validada.
    /// A operação é somente em memória e nunca grava o XML de origem.
    pub fn draft_gamelist(
        &self,
        platform_key: &str,
        existing: &GameCatalog,
        scanned: &GameCatalog,
        plan: &ReconcilePlan,
        options: &DraftOptions,
    ) -> Result<GamelistDraft, CoreError> {
        let platform = self
            .platforms
            .find_by_stable_key(platform_key)
            .ok_or_else(|| CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            })?;

        if existing.platform_id != platform.id || scanned.platform_id != platform.id {
            return Err(CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            });
        }

        Ok(build_gamelist_draft(existing, scanned, plan, options)?)
    }

    /// Instala uma proposta de gamelist após validar o snapshot da origem.
    /// Cria backup exclusivo e recusa alterações concorrentes no XML original.
    pub fn install_gamelist_draft(
        &self,
        target: impl AsRef<Path>,
        proposal_xml: &[u8],
        draft: &GamelistDraft,
        options: &ApplyOptions,
    ) -> Result<ApplyReport, CoreError> {
        Ok(apply_gamelist_draft(target, proposal_xml, draft, options)?)
    }



    /// Audita referências de jogos e mídias sem modificar a biblioteca.
    pub fn audit_library(
        &self,
        platform_key: &str,
        games: &GameCatalog,
        base_directory: impl AsRef<Path>,
        options: &AuditOptions,
    ) -> Result<AuditReport, CoreError> {
        let platform = self
            .platforms
            .find_by_stable_key(platform_key)
            .ok_or_else(|| CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            })?;

        if games.platform_id != platform.id {
            return Err(CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            });
        }

        Ok(audit_catalog(games, base_directory, options))
    }

    /// Inspeciona um arquivo binário sem executá-lo ou modificá-lo.
    /// A leitura do cabeçalho é limitada e o SHA-256 é calculado em fluxo.
    pub fn inspect_binary_file(
        &self,
        path: impl AsRef<Path>,
    ) -> Result<BinaryInspectionReport, CoreError> {
        Ok(BinaryInspector::inspect_file(path)?)
    }

    pub fn plan_launch(
        &self,
        games: &GameCatalog,
        platform_key: &str,
        entry_index: usize,
        selection: &LaunchSelection,
    ) -> Result<LaunchPlan, CoreError> {
        Ok(self.coordinator.plan_launch(
            &self.platforms,
            games,
            platform_key,
            entry_index,
            selection,
        )?)
    }


    /// Cria plano usando perfil externo, se houver template próprio.
    /// A associação da plataforma e o núcleo são validados antes do plano.
    pub fn plan_launch_with_profile(
        &self,
        games: &GameCatalog,
        platform_key: &str,
        entry_index: usize,
        profiles: &EmulatorProfileCatalog,
        selection: &LaunchSelection,
    ) -> Result<LaunchPlan, CoreError> {
        let platform = self
            .platforms
            .find_by_stable_key(platform_key)
            .ok_or_else(|| CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            })?;

        if games.platform_id != platform.id {
            return Err(CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            });
        }

        let game = games
            .entries
            .get(entry_index)
            .ok_or(CoreError::GameEntryNotFound { entry_index })?;

        let profile = profiles.resolve_for_platform(
            platform,
            &selection.emulator_id,
            selection.core_id.as_deref(),
        )?;

        let mut configured_platform = (*platform).clone();
        if let Some(template) = &profile.command_template {
            let binding = configured_platform
                .emulators
                .iter_mut()
                .find(|item| item.id.eq_ignore_ascii_case(&selection.emulator_id))
                .ok_or_else(|| CoreError::PlatformNotFound {
                    platform_key: platform_key.to_owned(),
                })?;
            binding.command_template = Some(template.clone());
        }

        Ok(build_launch_plan(&configured_platform, game, selection)?)
    }

    /// Retorna perfis de controle aplicáveis à plataforma selecionada.
    /// Nenhum dispositivo físico é enumerado ou acessado nesta operação.
    pub fn input_profiles_for_platform<'a>(
        &self,
        platform_key: &str,
        profiles: &'a InputProfileCatalog,
    ) -> Result<Vec<&'a InputProfile>, CoreError> {
        let platform = self
            .platforms
            .find_by_stable_key(platform_key)
            .ok_or_else(|| CoreError::PlatformNotFound {
                platform_key: platform_key.to_owned(),
            })?;

        profiles.validate()?;

        for profile in profiles.profiles() {
            for referenced_platform in &profile.platform_ids {
                if !self.platforms.platforms.iter().any(|item| {
                    item.id.eq_ignore_ascii_case(referenced_platform)
                }) {
                    return Err(CoreError::PlatformNotFound {
                        platform_key: referenced_platform.clone(),
                    });
                }
            }
        }

        Ok(profiles.profiles_for_platform(&platform.id).collect())
    }

    pub fn prepare_launch(
        &self,
        plan: &LaunchPlan,
        bindings: &RuntimeBindings,
    ) -> Result<PreparedLaunch, CoreError> {
        Ok(self.coordinator.prepare_launch(plan, bindings)?)
    }

    /// Inicia um processo somente quando solicitado explicitamente.
    pub fn start_session(
        &mut self,
        launch: &PreparedLaunch,
        options: &ExecutionOptions,
    ) -> Result<SessionSnapshot, CoreError> {
        Ok(self.coordinator.start_session(launch, options)?)
    }

    pub fn poll_session(
        &mut self,
        id: SessionId,
    ) -> Result<SessionSnapshot, CoreError> {
        Ok(self.coordinator.poll_session(id)?)
    }

    pub fn poll_all_sessions(&mut self) -> Result<Vec<SessionSnapshot>, CoreError> {
        Ok(self.coordinator.poll_all_sessions()?)
    }

    pub fn wait_for_session(
        &mut self,
        id: SessionId,
    ) -> Result<SessionSnapshot, CoreError> {
        Ok(self.coordinator.wait_for_session(id)?)
    }

    pub fn terminate_session(
        &mut self,
        id: SessionId,
    ) -> Result<SessionSnapshot, CoreError> {
        Ok(self.coordinator.terminate_session(id)?)
    }

    pub fn forget_session(&mut self, id: SessionId) -> Result<(), CoreError> {
        Ok(self.coordinator.forget_session(id)?)
    }

    pub fn get_session(&self, id: SessionId) -> Result<SessionSnapshot, CoreError> {
        Ok(self.coordinator.get_session(id)?)
    }

    pub fn list_sessions(&self) -> Vec<SessionSnapshot> {
        self.coordinator.list_sessions()
    }

    pub fn active_session_count(&self) -> usize {
        self.coordinator.active_session_count()
    }

    pub fn has_active_sessions(&self) -> bool {
        self.list_sessions()
            .iter()
            .any(|session| session.state == ProcessState::Running)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{env, path::PathBuf};
    use ugee_runtime::RuntimeBindings;

    fn fixture_root() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("diretório crates")
            .to_path_buf()
    }

    fn open_fixture_core() -> UgeeCore {
        let crates = fixture_root();
        let platforms_file = crates
            .join("ugee-platforms")
            .join("tests")
            .join("fixtures")
            .join("es_systems.cfg");
        let settings_file = crates
            .join("ugee-config")
            .join("tests")
            .join("fixtures")
            .join("es_settings.sanitized.cfg");

        UgeeCore::open(CorePaths::new(platforms_file, settings_file)).unwrap()
    }

    fn saturn_key(core: &UgeeCore) -> String {
        core.platforms()
            .platforms
            .iter()
            .find(|platform| platform.id == "saturn")
            .expect("plataforma Saturn no fixture")
            .stable_key()
    }

    #[test]
    fn opens_platforms_and_sanitized_settings_together() {
        let core = open_fixture_core();
        let overview = core.overview();

        assert!(overview.platform_stats.platform_count > 100);
        assert_eq!(overview.settings_stats.global_settings, 73);
        assert_eq!(overview.settings_stats.platform_settings, 111);
        assert_eq!(overview.settings_stats.game_settings, 119);
        assert_eq!(overview.settings_stats.redacted_secrets, 2);
        assert!(core.settings().platform("saturn").is_some());
    }

    #[test]
    fn loads_a_gamelist_for_the_selected_stable_platform_key() {
        let core = open_fixture_core();
        let gamelist_file = fixture_root()
            .join("ugee-library")
            .join("tests")
            .join("fixtures")
            .join("gamelist.sample.xml");

        let games = core
            .load_game_catalog(&saturn_key(&core), &gamelist_file)
            .unwrap();

        let stats = games.stats();
        assert_eq!(stats.total_entries, 3);
        assert_eq!(stats.games, 2);
        assert_eq!(stats.folders, 1);
        assert_eq!(games.platform_id, "saturn");
    }


    #[test]
    fn core_facade_scans_platform_rom_directory_without_writing_gamelist() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);

        let root = env::temp_dir().join(format!(
            "ugee-core-scan-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("test.cue"), b"fixture").unwrap();
        std::fs::write(root.join("cover.png"), b"not a rom").unwrap();

        let core = open_fixture_core();
        let result = core
            .scan_platform_library(
                &saturn_key(&core),
                &root,
                &crate::ScanOptions::default(),
            )
            .unwrap();

        assert_eq!(result.stats.games_found, 1);
        assert_eq!(result.catalog.entries[0].path, "./test.cue");
        assert!(!root.join("gamelist.xml").exists());

        let _ = std::fs::remove_dir_all(&root);
    }


    #[test]
    fn core_facade_reconciles_existing_gamelist_with_scan_catalog() {
        let core = open_fixture_core();
        let crates = fixture_root();
        let key = saturn_key(&core);

        let existing = core
            .load_game_catalog(
                &key,
                crates
                    .join("ugee-library")
                    .join("tests")
                    .join("fixtures")
                    .join("gamelist.sample.xml"),
            )
            .unwrap();

        let scanned = ugee_domain::GameCatalog::new(
            "saturn",
            vec![
                ugee_domain::GameEntry {
                    kind: ugee_domain::GameEntryKind::Game,
                    path: "./Panzer Dragoon Saga (Disc 1).cue".to_owned(),
                    name: Some("Panzer Dragoon Saga (Disc 1)".to_owned()),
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
                    media: Default::default(),
                    extra_metadata: Default::default(),
                },
                ugee_domain::GameEntry {
                    kind: ugee_domain::GameEntryKind::Game,
                    path: "./New Game.cue".to_owned(),
                    name: Some("New Game".to_owned()),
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
                    media: Default::default(),
                    extra_metadata: Default::default(),
                },
            ],
        );

        let plan = core
            .reconcile_library(
                &key,
                &existing,
                &scanned,
                &crate::ReconcileOptions::default(),
            )
            .unwrap();

        assert_eq!(plan.stats.matched, 1);
        assert_eq!(plan.stats.added, 1);
        assert_eq!(plan.stats.missing, 1);
        assert_eq!(plan.stats.conflicts, 0);
    }


    #[test]
    fn core_facade_builds_a_gamelist_draft_without_changing_the_source_catalog() {
        let core = open_fixture_core();
        let key = saturn_key(&core);
        let crates = fixture_root();
        let existing = core
            .load_game_catalog(
                &key,
                crates
                    .join("ugee-library")
                    .join("tests")
                    .join("fixtures")
                    .join("gamelist.sample.xml"),
            )
            .unwrap();
        let scanned = GameCatalog::new(
            "saturn",
            existing.games().cloned().collect(),
        );
        let plan = build_reconcile_plan(
            &existing,
            &scanned,
            &ReconcileOptions::default(),
        )
        .unwrap();

        let before = existing.clone();
        let draft = core
            .draft_gamelist(
                &key,
                &existing,
                &scanned,
                &plan,
                &DraftOptions::default(),
            )
            .unwrap();

        assert_eq!(existing, before);
        assert_eq!(draft.catalog.entries, existing.entries);
        assert_eq!(draft.stats.matched_preserved, 2);
        assert_eq!(draft.stats.folders_preserved, 1);
    }



    #[test]
    fn core_facade_audits_game_and_media_paths_without_mutation() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);

        let root = env::temp_dir().join(format!(
            "ugee-core-audit-{}-{}",
            std::process::id(),
            COUNTER.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(root.join("images")).unwrap();
        std::fs::write(root.join("existing.cue"), b"fixture").unwrap();
        std::fs::write(root.join("images/cover.png"), b"fixture").unwrap();

        let core = open_fixture_core();
        let games = GameCatalog::new(
            "saturn",
            vec![ugee_domain::GameEntry {
                kind: crate::GameEntryKind::Game,
                path: "./existing.cue".to_owned(),
                name: Some("Existente".to_owned()),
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
                media: ugee_domain::GameMedia {
                    references: [(
                        "image".to_owned(),
                        "./images/cover.png".to_owned(),
                    )]
                    .into_iter()
                    .collect(),
                },
                extra_metadata: Default::default(),
            }],
        );

        let report = core
            .audit_library(
                &saturn_key(&core),
                &games,
                &root,
                &crate::AuditOptions::default(),
            )
            .unwrap();

        assert_eq!(report.stats.games_checked, 1);
        assert_eq!(report.stats.game_files_found, 1);
        assert_eq!(report.stats.media_references_checked, 1);
        assert_eq!(report.stats.media_files_found, 1);
        assert_eq!(report.stats.findings, 0);
        assert!(!root.join("gamelist.xml").exists());

        let _ = std::fs::remove_dir_all(root);
    }


    #[test]
    fn facade_plans_and_prepares_without_starting_a_process() {
        let core = open_fixture_core();
        let gamelist_file = fixture_root()
            .join("ugee-library")
            .join("tests")
            .join("fixtures")
            .join("gamelist.sample.xml");
        let key = saturn_key(&core);
        let games = core.load_game_catalog(&key, gamelist_file).unwrap();

        let plan = core
            .plan_launch(
                &games,
                &key,
                0,
                &LaunchSelection::new(
                    "libretro",
                    Some("mednafen_saturn".to_owned()),
                ),
            )
            .unwrap();

        let mut bindings = RuntimeBindings::new();
        bindings.insert("HOME", r"D:\UGEE-TEST\GPBOX");
        bindings.insert("CONTROLLERSCONFIG", r"D:\UGEE-TEST\controllers.cfg");

        let prepared = core.prepare_launch(&plan, &bindings).unwrap();

        assert!(prepared.program.ends_with(r"\emulatorLauncher.exe"));
        assert_eq!(prepared.platform_id, "saturn");
        assert_eq!(prepared.emulator_id, "libretro");
        assert_eq!(prepared.core_id.as_deref(), Some("mednafen_saturn"));
        assert!(core.list_sessions().is_empty());
    }


    #[test]
    fn opens_and_persists_application_state_separately_from_gpbox_config() {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(0);

        let sequence = COUNTER.fetch_add(1, Ordering::Relaxed);
        let state_file = env::temp_dir().join(format!(
            "ugee-core-state-{}-{sequence}.json",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&state_file);

        let paths = {
            let crates = fixture_root();
            CorePaths::new(
                crates.join("ugee-platforms").join("tests").join("fixtures").join("es_systems.cfg"),
                crates.join("ugee-config").join("tests").join("fixtures").join("es_settings.sanitized.cfg"),
            )
        };

        {
            let mut core = UgeeCore::open_with_state(paths.clone(), &state_file).unwrap();
            let identity = crate::GameIdentity::new(
                saturn_key(&core),
                "./Jogo Ficticio UGEE 01.cue",
            );
            core.state_mut()
                .unwrap()
                .add_favorite(identity.clone())
                .unwrap();
            assert!(core.state().unwrap().state().is_favorite(&identity));
        }

        let reopened = UgeeCore::open_with_state(paths, &state_file).unwrap();
        let identity = crate::GameIdentity::new(
            saturn_key(&reopened),
            "./Jogo Ficticio UGEE 01.cue",
        );
        assert!(reopened.state().unwrap().state().is_favorite(&identity));

        let _ = std::fs::remove_file(&state_file);
        let mut backup = state_file.as_os_str().to_os_string();
        backup.push(".bak");
        let _ = std::fs::remove_file(std::path::PathBuf::from(backup));
    }


    #[test]
    fn core_facade_queries_catalog_with_favorite_state() {
        let crates = fixture_root();
        let systems_file = crates
            .join("ugee-platforms")
            .join("tests")
            .join("fixtures")
            .join("es_systems.cfg");
        let settings_file = crates
            .join("ugee-config")
            .join("tests")
            .join("fixtures")
            .join("es_settings.sanitized.cfg");
        let state_file = env::temp_dir().join(format!(
            "ugee-core-query-{}.json",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&state_file);

        let mut core = UgeeCore::open_with_state(
            CorePaths::new(systems_file, settings_file),
            &state_file,
        )
        .unwrap();

        let key = saturn_key(&core);
        let games = core
            .load_game_catalog(
                &key,
                crates
                    .join("ugee-library")
                    .join("tests")
                    .join("fixtures")
                    .join("gamelist.sample.xml"),
            )
            .unwrap();

        let identity = crate::GameIdentity::new(
            key.clone(),
            "./Panzer Dragoon Saga (Disc 1).cue",
        );
        core.state_mut().unwrap().add_favorite(identity).unwrap();

        let query = crate::GameQuery {
            text: Some("panzer".to_owned()),
            favorites_only: true,
            ..crate::GameQuery::default()
        };
        let result = core.query_games(&games, &key, &query).unwrap();

        assert_eq!(result.total_entries, 1);
        assert_eq!(result.items[0].entry.name.as_deref(), Some("Panzer Dragoon Saga"));
        assert!(result.items[0].is_favorite);

        let _ = std::fs::remove_file(&state_file);
        let mut backup = state_file.as_os_str().to_os_string();
        backup.push(".bak");
        let _ = std::fs::remove_file(std::path::PathBuf::from(backup));
    }


    #[test]
    fn core_facade_uses_a_reusable_library_index() {
        let core = open_fixture_core();
        let crates = fixture_root();
        let key = saturn_key(&core);
        let games = core
            .load_game_catalog(
                &key,
                crates
                    .join("ugee-library")
                    .join("tests")
                    .join("fixtures")
                    .join("gamelist.sample.xml"),
            )
            .unwrap();
        let index = crate::GameLibraryIndex::build(&games);
        let query = crate::GameQuery {
            text: Some("panzer".to_owned()),
            ..crate::GameQuery::default()
        };

        let result = core
            .query_games_indexed(&games, &index, &key, &query)
            .unwrap();

        assert_eq!(result.total_entries, 1);
        assert_eq!(result.items[0].entry.name.as_deref(), Some("Panzer Dragoon Saga"));
    }

    #[test]
    fn rejects_a_platform_key_that_is_not_in_the_catalog() {
        let core = open_fixture_core();
        let error = core
            .load_game_catalog(
                "saturn::not-a-real-rom-directory",
                fixture_root()
                    .join("ugee-library")
                    .join("tests")
                    .join("fixtures")
                    .join("gamelist.sample.xml"),
            )
            .unwrap_err();

        assert!(matches!(error, CoreError::PlatformNotFound { .. }));
    }
}
