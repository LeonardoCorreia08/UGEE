use crate::error::io_error;
use crate::{
    AppState, GameIdentity, PlatformPreferences, RecentGame, StateStoreError,
    CURRENT_SCHEMA_VERSION, DEFAULT_RECENT_LIMIT,
};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Repositório local do estado da aplicação.
///
/// Cada alteração é persistida antes de ser publicada na memória. O arquivo
/// temporário é criado no mesmo diretório do destino e substituído por rename.
/// Um arquivo `.bak` permite recuperar o estado se a aplicação for interrompida
/// entre a rotação do arquivo anterior e a substituição.
#[derive(Debug)]
pub struct StateStore {
    path: PathBuf,
    state: AppState,
    recent_limit: usize,
}

impl StateStore {
    /// Abre um estado existente ou começa com valores padrão.
    ///
    /// A abertura não cria arquivos nem altera a configuração original do GPBOX.
    pub fn open(path: impl Into<PathBuf>) -> Result<Self, StateStoreError> {
        let path = path.into();
        let backup = sidecar_path(&path, ".bak");

        let state = if path.exists() {
            match read_state(&path) {
                Ok(state) => state,
                Err(error @ StateStoreError::UnsupportedSchema { .. }) => {
                    return Err(error);
                }
                Err(primary_error) if backup.exists() => {
                    match read_state(&backup) {
                        Ok(recovered) => recovered,
                        Err(_) => return Err(primary_error),
                    }
                }
                Err(error) => return Err(error),
            }
        } else if backup.exists() {
            let recovered = read_state(&backup)?;
            // A recuperação em memória continua válida mesmo se a restauração
            // física falhar; a próxima gravação tentará recriar o arquivo.
            let _ = fs::rename(&backup, &path);
            recovered
        } else {
            AppState::default()
        };

        Ok(Self {
            path,
            state,
            recent_limit: DEFAULT_RECENT_LIMIT,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn state(&self) -> &AppState {
        &self.state
    }

    pub fn recent_limit(&self) -> usize {
        self.recent_limit
    }

    /// Altera o limite em memória e persiste o corte se necessário.
    pub fn set_recent_limit(&mut self, limit: usize) -> Result<(), StateStoreError> {
        if self.state.recent_games.len() > limit {
            self.commit(|candidate| {
                candidate.recent_games.truncate(limit);
                Ok(true)
            })?;
        }
        self.recent_limit = limit;
        Ok(())
    }

    pub fn set_last_selected_platform(
        &mut self,
        platform_key: impl Into<String>,
    ) -> Result<(), StateStoreError> {
        let platform_key = platform_key.into();
        if platform_key.trim().is_empty() {
            return Err(StateStoreError::InvalidPlatformKey);
        }

        self.commit(|candidate| {
            if candidate.last_selected_platform_key.as_deref()
                == Some(platform_key.as_str())
            {
                return Ok(false);
            }
            candidate.last_selected_platform_key = Some(platform_key);
            Ok(true)
        })
    }

    pub fn add_favorite(&mut self, game: GameIdentity) -> Result<bool, StateStoreError> {
        validate_game(&game)?;

        let mut inserted = false;
        self.commit(|candidate| {
            if candidate.favorites.iter().any(|existing| existing == &game) {
                return Ok(false);
            }
            candidate.favorites.push(game);
            inserted = true;
            Ok(true)
        })?;
        Ok(inserted)
    }

    pub fn remove_favorite(
        &mut self,
        game: &GameIdentity,
    ) -> Result<bool, StateStoreError> {
        validate_game(game)?;

        let mut removed = false;
        self.commit(|candidate| {
            let old_len = candidate.favorites.len();
            candidate.favorites.retain(|item| item != game);
            removed = candidate.favorites.len() != old_len;
            Ok(removed)
        })?;
        Ok(removed)
    }

    pub fn record_launch(
        &mut self,
        game: GameIdentity,
        game_name: Option<String>,
        played_at_unix_ms: u64,
    ) -> Result<(), StateStoreError> {
        validate_game(&game)?;
        let recent_limit = self.recent_limit;

        self.commit(|candidate| {
            if let Some(existing) = candidate
                .recent_games
                .iter_mut()
                .find(|item| item.game == game)
            {
                existing.launch_count = existing.launch_count.saturating_add(1);
                existing.last_played_unix_ms = played_at_unix_ms;
                if game_name.is_some() {
                    existing.game_name = game_name;
                }
            } else {
                candidate.recent_games.push(RecentGame {
                    game,
                    game_name,
                    launch_count: 1,
                    last_played_unix_ms: played_at_unix_ms,
                });
            }

            candidate
                .recent_games
                .sort_by(|left, right| {
                    right
                        .last_played_unix_ms
                        .cmp(&left.last_played_unix_ms)
                });
            candidate.recent_games.truncate(recent_limit);
            Ok(true)
        })
    }

    pub fn clear_recent_games(&mut self) -> Result<(), StateStoreError> {
        self.commit(|candidate| {
            if candidate.recent_games.is_empty() {
                return Ok(false);
            }
            candidate.recent_games.clear();
            Ok(true)
        })
    }

    pub fn set_platform_preferences(
        &mut self,
        platform_key: impl Into<String>,
        preferences: PlatformPreferences,
    ) -> Result<(), StateStoreError> {
        let platform_key = platform_key.into();
        if platform_key.trim().is_empty() {
            return Err(StateStoreError::InvalidPlatformKey);
        }

        self.commit(|candidate| {
            if candidate
                .platform_preferences
                .get(&platform_key)
                == Some(&preferences)
            {
                return Ok(false);
            }
            candidate
                .platform_preferences
                .insert(platform_key, preferences);
            Ok(true)
        })
    }

    fn commit<F>(&mut self, update: F) -> Result<(), StateStoreError>
    where
        F: FnOnce(&mut AppState) -> Result<bool, StateStoreError>,
    {
        let mut candidate = self.state.clone();
        if !update(&mut candidate)? {
            return Ok(());
        }

        candidate.schema_version = CURRENT_SCHEMA_VERSION;
        candidate.revision = self.state.revision.saturating_add(1);
        persist_state(&self.path, &candidate)?;
        self.state = candidate;
        Ok(())
    }
}

fn validate_game(game: &GameIdentity) -> Result<(), StateStoreError> {
    if game.is_valid() {
        Ok(())
    } else {
        Err(StateStoreError::InvalidGameIdentity)
    }
}

fn read_state(path: &Path) -> Result<AppState, StateStoreError> {
    let file = File::open(path).map_err(|error| io_error("abrir", error))?;
    let state: AppState = serde_json::from_reader(file)?;
    if state.schema_version != CURRENT_SCHEMA_VERSION {
        return Err(StateStoreError::UnsupportedSchema {
            found: state.schema_version,
            supported: CURRENT_SCHEMA_VERSION,
        });
    }
    Ok(state)
}

fn persist_state(path: &Path, state: &AppState) -> Result<(), StateStoreError> {
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|error| io_error("criar o diretório", error))?;

    let sequence = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let suffix = format!(".tmp-{}-{sequence}", std::process::id());
    let temporary = sidecar_path(path, &suffix);
    let backup = sidecar_path(path, ".bak");

    let mut bytes = serde_json::to_vec_pretty(state)?;
    bytes.push(b'\n');

    let write_result = (|| {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|error| io_error("criar arquivo temporário", error))?;
        file.write_all(&bytes)
            .map_err(|error| io_error("gravar arquivo temporário", error))?;
        file.sync_all()
            .map_err(|error| io_error("sincronizar arquivo temporário", error))?;
        Ok::<(), StateStoreError>(())
    })();

    if let Err(error) = write_result {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }

    let had_original = path.exists();
    if had_original {
        if backup.exists() {
            if let Err(error) = fs::remove_file(&backup) {
                let _ = fs::remove_file(&temporary);
                return Err(io_error("remover backup antigo", error));
            }
        }
        if let Err(error) = fs::rename(path, &backup) {
            let _ = fs::remove_file(&temporary);
            return Err(io_error("preservar o estado anterior", error));
        }
    }

    if let Err(error) = fs::rename(&temporary, path) {
        if had_original {
            let _ = fs::rename(&backup, path);
        }
        let _ = fs::remove_file(&temporary);
        return Err(io_error("substituir o arquivo de estado", error));
    }

    if had_original {
        let _ = fs::remove_file(&backup);
    }

    Ok(())
}

fn sidecar_path(path: &Path, suffix: &str) -> PathBuf {
    let mut value = path.as_os_str().to_os_string();
    value.push(suffix);
    PathBuf::from(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        fs,
        sync::atomic::{AtomicU64, Ordering},
    };

    static TEST_COUNTER: AtomicU64 = AtomicU64::new(0);

    fn test_path(label: &str) -> PathBuf {
        let sequence = TEST_COUNTER.fetch_add(1, Ordering::Relaxed);
        std::env::temp_dir().join(format!(
            "ugee-state-test-{}-{sequence}-{label}.json",
            std::process::id()
        ))
    }

    fn cleanup(path: &Path) {
        let _ = fs::remove_file(path);
        let _ = fs::remove_file(sidecar_path(path, ".bak"));
        let _ = fs::remove_file(sidecar_path(path, ".corrupt"));
    }

    fn game(path: &str) -> GameIdentity {
        GameIdentity::new("saturn::fixture", path)
    }

    #[test]
    fn opens_missing_store_without_creating_a_file() {
        let path = test_path("missing");
        cleanup(&path);

        let store = StateStore::open(&path).unwrap();

        assert_eq!(store.state(), &AppState::default());
        assert!(!path.exists());
        cleanup(&path);
    }

    #[test]
    fn persists_favorites_recent_games_and_platform_preferences() {
        let path = test_path("roundtrip");
        cleanup(&path);

        {
            let mut store = StateStore::open(&path).unwrap();
            store.set_last_selected_platform("saturn::fixture").unwrap();
            assert!(store.add_favorite(game("./game.cue")).unwrap());
            store
                .record_launch(
                    game("./game.cue"),
                    Some("Jogo de teste".to_owned()),
                    1_700_000_000_000,
                )
                .unwrap();

            let mut preferences = PlatformPreferences::default();
            preferences.sort_by = Some("name".to_owned());
            preferences.sort_ascending = Some(true);
            preferences.selected_view = Some("carousel".to_owned());
            store
                .set_platform_preferences("saturn::fixture", preferences)
                .unwrap();
        }

        let reopened = StateStore::open(&path).unwrap();
        assert_eq!(
            reopened.state().last_selected_platform_key.as_deref(),
            Some("saturn::fixture")
        );
        assert!(reopened.state().is_favorite(&game("./game.cue")));
        assert_eq!(reopened.state().recent_games.len(), 1);
        assert_eq!(reopened.state().recent_games[0].launch_count, 1);
        assert_eq!(
            reopened
                .state()
                .platform_preferences("saturn::fixture")
                .unwrap()
                .selected_view
                .as_deref(),
            Some("carousel")
        );
        cleanup(&path);
    }

    #[test]
    fn records_launch_count_and_moves_game_to_recent_position() {
        let path = test_path("recent-order");
        cleanup(&path);
        let mut store = StateStore::open(&path).unwrap();

        store.record_launch(game("./a.cue"), Some("A".into()), 10).unwrap();
        store.record_launch(game("./b.cue"), Some("B".into()), 20).unwrap();
        store.record_launch(game("./a.cue"), Some("A".into()), 30).unwrap();

        assert_eq!(store.state().recent_games[0].game.game_path, "./a.cue");
        assert_eq!(store.state().recent_games[0].launch_count, 2);
        assert_eq!(store.state().recent_games[0].last_played_unix_ms, 30);
        assert_eq!(store.state().recent_games[1].game.game_path, "./b.cue");
        cleanup(&path);
    }

    #[test]
    fn removes_a_favorite_without_removing_recent_history() {
        let path = test_path("remove-favorite");
        cleanup(&path);
        let mut store = StateStore::open(&path).unwrap();
        let entry = game("./a.cue");

        store.add_favorite(entry.clone()).unwrap();
        store.record_launch(entry.clone(), None, 50).unwrap();

        assert!(store.remove_favorite(&entry).unwrap());
        assert!(!store.state().is_favorite(&entry));
        assert_eq!(store.state().recent_games.len(), 1);
        cleanup(&path);
    }

    #[test]
    fn enforces_the_configured_recent_limit() {
        let path = test_path("recent-limit");
        cleanup(&path);
        let mut store = StateStore::open(&path).unwrap();

        store.set_recent_limit(2).unwrap();
        store.record_launch(game("./a.cue"), None, 10).unwrap();
        store.record_launch(game("./b.cue"), None, 20).unwrap();
        store.record_launch(game("./c.cue"), None, 30).unwrap();

        assert_eq!(store.state().recent_games.len(), 2);
        assert_eq!(store.state().recent_games[0].game.game_path, "./c.cue");
        assert_eq!(store.state().recent_games[1].game.game_path, "./b.cue");
        cleanup(&path);
    }

    #[test]
    fn rejects_an_unsupported_schema_version() {
        let path = test_path("schema");
        cleanup(&path);
        fs::write(
            &path,
            r#"{"schemaVersion":999,"revision":0}"#,
        )
        .unwrap();

        let error = StateStore::open(&path).unwrap_err();
        assert!(matches!(
            error,
            StateStoreError::UnsupportedSchema {
                found: 999,
                supported: CURRENT_SCHEMA_VERSION
            }
        ));
        cleanup(&path);
    }


    #[test]
    fn does_not_replace_an_unsupported_primary_schema_with_an_older_backup() {
        let path = test_path("future-schema-with-backup");
        cleanup(&path);
        let backup = sidecar_path(&path, ".bak");

        let mut older = AppState::default();
        older.last_selected_platform_key = Some("saturn::older-backup".to_owned());
        fs::write(&backup, serde_json::to_vec_pretty(&older).unwrap()).unwrap();
        fs::write(&path, r#"{"schemaVersion":999,"revision":10}"#).unwrap();

        let result = StateStore::open(&path);
        assert!(matches!(
            result,
            Err(StateStoreError::UnsupportedSchema {
                found: 999,
                supported: CURRENT_SCHEMA_VERSION
            })
        ));
        cleanup(&path);
    }

    #[test]
    fn rejects_corrupted_json_without_a_backup() {
        let path = test_path("corrupt");
        cleanup(&path);
        fs::write(&path, "{ this is not json").unwrap();

        assert!(matches!(
            StateStore::open(&path),
            Err(StateStoreError::Serialization(_))
        ));
        cleanup(&path);
    }

    #[test]
    fn recovers_from_backup_when_primary_file_is_missing() {
        let path = test_path("backup");
        cleanup(&path);
        let backup = sidecar_path(&path, ".bak");

        let mut state = AppState::default();
        state.last_selected_platform_key = Some("saturn::fixture".to_owned());
        fs::write(&backup, serde_json::to_vec_pretty(&state).unwrap()).unwrap();

        let store = StateStore::open(&path).unwrap();

        assert_eq!(
            store.state().last_selected_platform_key.as_deref(),
            Some("saturn::fixture")
        );
        cleanup(&path);
    }

    #[test]
    fn failed_persistence_does_not_publish_mutated_state() {
        let blocking_file = test_path("blocked-parent");
        cleanup(&blocking_file);
        fs::write(&blocking_file, "not a directory").unwrap();
        let path = blocking_file.join("state.json");

        let mut store = StateStore::open(&path).unwrap();
        let result = store.add_favorite(game("./a.cue"));

        assert!(result.is_err());
        assert!(store.state().favorites.is_empty());
        assert_eq!(store.state().revision, 0);
        cleanup(&blocking_file);
    }

    #[test]
    fn rejects_empty_game_identity() {
        let path = test_path("invalid-game");
        cleanup(&path);
        let mut store = StateStore::open(&path).unwrap();

        assert!(matches!(
            store.add_favorite(GameIdentity::new("", "./game.cue")),
            Err(StateStoreError::InvalidGameIdentity)
        ));
        assert_eq!(store.state().revision, 0);
        cleanup(&path);
    }
}
