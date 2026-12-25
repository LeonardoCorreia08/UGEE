use crate::SessionError;
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    process::Child,
    time::{Duration, Instant},
};
use ugee_runtime::{ExecutionOptions, LaunchRuntime, PreparedLaunch};

/// Identificador local e monotônico atribuído pelo `SessionManager`.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[serde(transparent)]
pub struct SessionId(pub u64);

impl std::fmt::Display for SessionId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

/// Estado observado do processo associado à sessão.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum ProcessState {
    Running,
    Exited { code: Option<i32> },
    Terminated { code: Option<i32> },
}

impl ProcessState {
    pub fn is_running(&self) -> bool {
        matches!(self, Self::Running)
    }

    pub fn is_finished(&self) -> bool {
        !self.is_running()
    }
}

/// Visão serializável de uma sessão. Não contém o handle `Child`.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SessionSnapshot {
    pub id: SessionId,
    pub platform_id: String,
    pub game_path: String,
    pub emulator_id: String,
    pub core_id: Option<String>,
    pub process_id: u32,
    pub state: ProcessState,
    pub elapsed_ms: u64,
}

struct SessionEntry {
    child: Child,
    platform_id: String,
    game_path: String,
    emulator_id: String,
    core_id: Option<String>,
    process_id: u32,
    started_at: Instant,
    state: ProcessState,
}

/// Gerencia processos iniciados a partir de `PreparedLaunch`.
///
/// O manager mantém os handles dos processos, permite consultar o estado,
/// aguardar o encerramento, terminar um processo e remover sessões concluídas.
/// A queda do manager não encerra automaticamente os processos: o chamador
/// deve decidir explicitamente quando encerrar cada sessão.
pub struct SessionManager {
    sessions: BTreeMap<SessionId, SessionEntry>,
    next_id: u64,
}

impl Default for SessionManager {
    fn default() -> Self {
        Self::new()
    }
}

impl SessionManager {
    pub fn new() -> Self {
        Self {
            sessions: BTreeMap::new(),
            next_id: 1,
        }
    }

    /// Inicia explicitamente o processo e registra a sessão.
    pub fn start(
        &mut self,
        launch: &PreparedLaunch,
        options: &ExecutionOptions,
    ) -> Result<SessionSnapshot, SessionError> {
        let id = SessionId(self.next_id);
        let next_id = self
            .next_id
            .checked_add(1)
            .ok_or(SessionError::SessionIdExhausted)?;

        let child = LaunchRuntime::spawn(launch, options).map_err(|source| {
            SessionError::Process {
                operation: "iniciar",
                source,
            }
        })?;

        let process_id = child.id();
        let entry = SessionEntry {
            child,
            platform_id: launch.platform_id.clone(),
            game_path: launch.game_path.clone(),
            emulator_id: launch.emulator_id.clone(),
            core_id: launch.core_id.clone(),
            process_id,
            started_at: Instant::now(),
            state: ProcessState::Running,
        };

        self.sessions.insert(id, entry);
        self.next_id = next_id;

        self.snapshot(id)
    }

    /// Atualiza o estado com `try_wait`, sem bloquear.
    pub fn poll(&mut self, id: SessionId) -> Result<SessionSnapshot, SessionError> {
        let entry = self.entry_mut(id)?;
        refresh_entry(entry)?;
        Ok(snapshot_from_entry(id, entry))
    }

    /// Atualiza e retorna todas as sessões conhecidas em ordem de ID.
    pub fn poll_all(&mut self) -> Result<Vec<SessionSnapshot>, SessionError> {
        let ids = self.sessions.keys().copied().collect::<Vec<_>>();
        ids.into_iter().map(|id| self.poll(id)).collect()
    }

    /// Aguarda o encerramento do processo. Pode bloquear indefinidamente.
    pub fn wait(&mut self, id: SessionId) -> Result<SessionSnapshot, SessionError> {
        let entry = self.entry_mut(id)?;
        refresh_entry(entry)?;

        if entry.state.is_running() {
            let status = entry.child.wait().map_err(|source| SessionError::Process {
                operation: "aguardar",
                source,
            })?;
            entry.state = ProcessState::Exited {
                code: status.code(),
            };
        }

        Ok(snapshot_from_entry(id, entry))
    }

    /// Encerra à força o processo ainda em execução e aguarda sua coleta.
    ///
    /// `Child::kill` não envia um sinal de encerramento gracioso e não garante
    /// encerrar processos descendentes criados pelo emulador.
    pub fn terminate(&mut self, id: SessionId) -> Result<SessionSnapshot, SessionError> {
        let entry = self.entry_mut(id)?;
        refresh_entry(entry)?;

        if entry.state.is_running() {
            match entry.child.kill() {
                Ok(()) => {
                    let status =
                        entry.child.wait().map_err(|source| SessionError::Process {
                            operation: "coletar após encerramento",
                            source,
                        })?;
                    entry.state = ProcessState::Terminated {
                        code: status.code(),
                    };
                }
                Err(kill_error) => {
                    // Trata a corrida em que o processo termina entre try_wait
                    // e kill: nesse caso, registra a saída natural.
                    match entry.child.try_wait() {
                        Ok(Some(status)) => {
                            entry.state = ProcessState::Exited {
                                code: status.code(),
                            };
                        }
                        Ok(None) => {
                            return Err(SessionError::Process {
                                operation: "encerrar",
                                source: kill_error,
                            });
                        }
                        Err(source) => {
                            return Err(SessionError::Process {
                                operation: "consultar após falha ao encerrar",
                                source,
                            });
                        }
                    }
                }
            }
        }

        Ok(snapshot_from_entry(id, entry))
    }

    /// Remove uma sessão concluída do manager.
    pub fn forget(&mut self, id: SessionId) -> Result<(), SessionError> {
        let entry = self.entry_mut(id)?;
        refresh_entry(entry)?;

        if entry.state.is_running() {
            return Err(SessionError::SessionStillRunning { id: id.0 });
        }

        self.sessions.remove(&id);
        Ok(())
    }

    pub fn get(&self, id: SessionId) -> Result<SessionSnapshot, SessionError> {
        let entry = self.entry(id)?;
        Ok(snapshot_from_entry(id, entry))
    }

    pub fn list(&self) -> Vec<SessionSnapshot> {
        self.sessions
            .iter()
            .map(|(id, entry)| snapshot_from_entry(*id, entry))
            .collect()
    }

    /// Quantidade de sessões cujo último estado observado é `Running`.
    /// Chame `poll_all` antes quando precisar atualizar todos os processos.
    pub fn active_count(&self) -> usize {
        self.sessions
            .values()
            .filter(|entry| entry.state.is_running())
            .count()
    }

    pub fn is_empty(&self) -> bool {
        self.sessions.is_empty()
    }

    fn snapshot(&self, id: SessionId) -> Result<SessionSnapshot, SessionError> {
        let entry = self.entry(id)?;
        Ok(snapshot_from_entry(id, entry))
    }

    fn entry(&self, id: SessionId) -> Result<&SessionEntry, SessionError> {
        self.sessions
            .get(&id)
            .ok_or(SessionError::UnknownSession { id: id.0 })
    }

    fn entry_mut(&mut self, id: SessionId) -> Result<&mut SessionEntry, SessionError> {
        self.sessions
            .get_mut(&id)
            .ok_or(SessionError::UnknownSession { id: id.0 })
    }
}

fn refresh_entry(entry: &mut SessionEntry) -> Result<(), SessionError> {
    if entry.state.is_running() {
        let status = entry
            .child
            .try_wait()
            .map_err(|source| SessionError::Process {
                operation: "consultar o estado",
                source,
            })?;

        if let Some(status) = status {
            entry.state = ProcessState::Exited {
                code: status.code(),
            };
        }
    }

    Ok(())
}

fn snapshot_from_entry(id: SessionId, entry: &SessionEntry) -> SessionSnapshot {
    SessionSnapshot {
        id,
        platform_id: entry.platform_id.clone(),
        game_path: entry.game_path.clone(),
        emulator_id: entry.emulator_id.clone(),
        core_id: entry.core_id.clone(),
        process_id: entry.process_id,
        state: entry.state.clone(),
        elapsed_ms: elapsed_millis(entry.started_at.elapsed()),
    }
}

fn elapsed_millis(duration: Duration) -> u64 {
    u64::try_from(duration.as_millis()).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        env,
        ffi::OsString,
        path::PathBuf,
        thread,
        time::{Duration, Instant},
    };

    const CHILD_MODE_ENV: &str = "UGEE_SESSION_TEST_CHILD_MODE";
    const CHILD_TEST_NAME: &str = "session::tests::child_process_helper";

    fn helper_launch() -> PreparedLaunch {
        let executable = env::current_exe().expect("caminho do executável de teste");
        PreparedLaunch {
            platform_id: "saturn".to_owned(),
            game_path: "./Jogo Ficticio UGEE 01.cue".to_owned(),
            emulator_id: "libretro".to_owned(),
            core_id: Some("mednafen_saturn".to_owned()),
            program: executable.to_string_lossy().into_owned(),
            args: vec![
                "--exact".to_owned(),
                CHILD_TEST_NAME.to_owned(),
                "--nocapture".to_owned(),
            ],
        }
    }

    fn helper_options(mode: &str) -> ExecutionOptions {
        let mut options = ExecutionOptions {
            working_directory: Some(PathBuf::from(env::current_dir().unwrap())),
            ..ExecutionOptions::default()
        };
        options.environment.insert(
            OsString::from(CHILD_MODE_ENV),
            OsString::from(mode),
        );
        options
    }

    fn wait_until_finished(
        manager: &mut SessionManager,
        id: SessionId,
    ) -> SessionSnapshot {
        let deadline = Instant::now() + Duration::from_secs(10);

        loop {
            let snapshot = manager.poll(id).expect("consultar sessão");
            if snapshot.state.is_finished() {
                return snapshot;
            }
            assert!(
                Instant::now() < deadline,
                "o processo de teste não terminou dentro do prazo"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }

    /// Processo auxiliar invocado pelo próprio executável de testes.
    #[test]
    fn child_process_helper() {
        let args = env::args().collect::<Vec<_>>();
        let is_child_invocation = args
            .windows(2)
            .any(|pair| pair[0] == "--exact" && pair[1] == CHILD_TEST_NAME);

        if is_child_invocation
            && env::var(CHILD_MODE_ENV).ok().as_deref() == Some("hold")
        {
            thread::sleep(Duration::from_secs(30));
        }
    }

    #[test]
    fn starts_a_process_and_tracks_its_exit() {
        let mut manager = SessionManager::new();
        let started = manager
            .start(&helper_launch(), &helper_options("exit"))
            .unwrap();

        assert!(started.state.is_running());
        assert_eq!(started.platform_id, "saturn");
        assert_eq!(started.emulator_id, "libretro");
        assert!(started.process_id > 0);

        let finished = wait_until_finished(&mut manager, started.id);
        assert_eq!(finished.state, ProcessState::Exited { code: Some(0) });
        assert_eq!(manager.active_count(), 0);
    }

    #[test]
    fn terminates_a_running_process_and_collects_it() {
        let mut manager = SessionManager::new();
        let started = manager
            .start(&helper_launch(), &helper_options("hold"))
            .unwrap();

        assert!(started.state.is_running());

        let finished = manager.terminate(started.id).unwrap();
        assert!(matches!(
            finished.state,
            ProcessState::Terminated { .. }
        ));
        assert_eq!(manager.active_count(), 0);
    }

    #[test]
    fn waits_for_a_process_to_exit() {
        let mut manager = SessionManager::new();
        let started = manager
            .start(&helper_launch(), &helper_options("exit"))
            .unwrap();

        let finished = manager.wait(started.id).unwrap();
        assert_eq!(finished.state, ProcessState::Exited { code: Some(0) });
    }

    #[test]
    fn does_not_forget_a_running_session() {
        let mut manager = SessionManager::new();
        let started = manager
            .start(&helper_launch(), &helper_options("hold"))
            .unwrap();

        assert!(matches!(
            manager.forget(started.id),
            Err(SessionError::SessionStillRunning { .. })
        ));

        manager.terminate(started.id).unwrap();
        manager.forget(started.id).unwrap();
        assert!(manager.is_empty());
    }

    #[test]
    fn allocates_distinct_session_ids() {
        let mut manager = SessionManager::new();
        let first = manager
            .start(&helper_launch(), &helper_options("exit"))
            .unwrap();
        let second = manager
            .start(&helper_launch(), &helper_options("exit"))
            .unwrap();

        assert_ne!(first.id, second.id);
        assert_eq!(manager.list().len(), 2);

        manager.wait(first.id).unwrap();
        manager.wait(second.id).unwrap();
    }

    #[test]
    fn does_not_register_a_session_when_spawn_fails() {
        let mut manager = SessionManager::new();
        let mut launch = helper_launch();
        let missing_executable = env::temp_dir().join(format!(
            "ugee-session-missing-{}.exe",
            std::process::id()
        ));
        launch.program = missing_executable.to_string_lossy().into_owned();

        assert!(matches!(
            manager.start(&launch, &ExecutionOptions::default()),
            Err(SessionError::Process {
                operation: "iniciar",
                ..
            })
        ));
        assert!(manager.is_empty());
        assert_eq!(manager.active_count(), 0);
    }

    #[test]
    fn reports_unknown_session_ids() {
        let mut manager = SessionManager::new();
        assert!(matches!(
            manager.poll(SessionId(999)),
            Err(SessionError::UnknownSession { id: 999 })
        ));
    }
}
