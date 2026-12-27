use std::{
    fs,
    io::{BufRead, BufReader, BufWriter, Write},
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        atomic::{AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender, SyncSender},
    },
    thread::{self, JoinHandle},
    time::Duration,
};

use serde_json::Value;

use crate::protocol::WorkerResponse;
use crate::{AiError, AiRequest, FrameOperation};
use ugee_renderer::FrameImage;

static NEXT_REQUEST_ID: AtomicU64 = AtomicU64::new(1);
static NEXT_FRAME_ID: AtomicU64 = AtomicU64::new(1);
const PROTOCOL_VERSION: u64 = 1;

#[derive(Clone, Debug)]
pub struct AiRuntimeConfig {
    /// Raiz do workspace UGEE. O pacote Python fica em `<raiz>/python`.
    pub workspace_root: PathBuf,
    /// Executável Python. Use, por exemplo, `python`, `py -3.12` não é aceito como um único executável.
    pub python_executable: PathBuf,
    pub startup_timeout: Duration,
}

impl AiRuntimeConfig {
    pub fn new(workspace_root: impl Into<PathBuf>) -> Self {
        let workspace_root = workspace_root.into();
        let local_venv = if cfg!(windows) {
            workspace_root
                .join(".venv-ai")
                .join("Scripts")
                .join("python.exe")
        } else {
            workspace_root.join(".venv-ai").join("bin").join("python")
        };
        let python_executable = if local_venv.is_file() {
            local_venv
        } else if cfg!(windows) {
            PathBuf::from("python")
        } else {
            PathBuf::from("python3")
        };
        Self {
            workspace_root,
            python_executable,
            startup_timeout: Duration::from_secs(20),
        }
    }

    pub fn with_python_executable(mut self, executable: impl Into<PathBuf>) -> Self {
        self.python_executable = executable.into();
        self
    }

    pub fn python_root(&self) -> PathBuf {
        self.workspace_root.join("python")
    }
}

impl Default for AiRuntimeConfig {
    fn default() -> Self {
        Self::new(std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")))
    }
}

enum WorkerCommand {
    Request {
        id: u64,
        request: AiRequest,
        response: Sender<Result<Value, AiError>>,
    },
    Cleanup(Vec<PathBuf>),
}

pub struct AiRuntime {
    sender: Sender<WorkerCommand>,
    _worker: JoinHandle<()>,
}

impl AiRuntime {
    /// Inicia um processo Python persistente. A inicialização não exige que PyTorch esteja instalado;
    /// nesse caso, o diagnóstico reporta a ausência e o serviço ainda oferece operações de imagem base.
    pub fn start(config: AiRuntimeConfig) -> Result<Self, AiError> {
        let (sender, receiver) = mpsc::channel();
        let (ready_sender, ready_receiver) = mpsc::sync_channel(1);
        let startup_timeout = config.startup_timeout;
        let worker = thread::Builder::new()
            .name("ugee-ai-worker".into())
            .spawn(move || worker_loop(config, receiver, ready_sender))
            .map_err(AiError::Io)?;

        match ready_receiver.recv_timeout(startup_timeout) {
            Ok(Ok(())) => Ok(Self {
                sender,
                _worker: worker,
            }),
            Ok(Err(reason)) => Err(AiError::WorkerUnavailable(reason)),
            Err(error) => Err(AiError::WorkerUnavailable(format!(
                "timeout/erro aguardando inicialização: {error}"
            ))),
        }
    }

    pub fn submit(&self, request: AiRequest) -> Result<AiJob, AiError> {
        let id = NEXT_REQUEST_ID.fetch_add(1, Ordering::Relaxed);
        let (response_sender, response_receiver) = mpsc::channel();
        self.sender
            .send(WorkerCommand::Request {
                id,
                request,
                response: response_sender,
            })
            .map_err(|_| AiError::WorkerDisconnected)?;
        Ok(AiJob {
            id,
            receiver: response_receiver,
        })
    }

    pub fn request(&self, request: AiRequest) -> Result<Value, AiError> {
        self.submit(request)?.wait()
    }

    /// Envia um FrameImage à IA sem executar inferência no thread chamador.
    /// A operação é processada pelo worker Python em segundo plano; `wait()` recolhe o resultado.
    pub fn submit_frame(
        &self,
        frame: &FrameImage,
        operation: FrameOperation,
    ) -> Result<AiFrameJob, AiError> {
        if frame.width() == 0 || frame.height() == 0 {
            return Err(AiError::InvalidFrame(
                "dimensões zero não são permitidas".into(),
            ));
        }
        let frame_id = NEXT_FRAME_ID.fetch_add(1, Ordering::Relaxed);
        let prefix = format!("ugee-ai-{}-{frame_id}", std::process::id());
        let input_path = std::env::temp_dir().join(format!("{prefix}-input.rgba"));
        let output_path = std::env::temp_dir().join(format!("{prefix}-output.rgba"));
        fs::write(&input_path, frame.pixels())?;

        let request = crate::protocol::frame_request(
            operation,
            input_path.to_string_lossy().into_owned(),
            output_path.to_string_lossy().into_owned(),
            frame.width(),
            frame.height(),
        );

        match self.submit(request) {
            Ok(job) => Ok(AiFrameJob {
                job: Some(job),
                output_path: output_path.clone(),
                cleanup_paths: vec![input_path, output_path],
                cleanup_sender: self.sender.clone(),
            }),
            Err(error) => {
                let _ = fs::remove_file(input_path);
                let _ = fs::remove_file(output_path);
                Err(error)
            }
        }
    }
}

pub struct AiJob {
    id: u64,
    receiver: Receiver<Result<Value, AiError>>,
}

impl AiJob {
    pub fn id(&self) -> u64 {
        self.id
    }

    pub fn wait(self) -> Result<Value, AiError> {
        self.receiver
            .recv()
            .map_err(|_| AiError::WorkerDisconnected)?
    }

    pub fn try_wait(&self) -> Result<Option<Value>, AiError> {
        match self.receiver.try_recv() {
            Ok(result) => result.map(Some),
            Err(mpsc::TryRecvError::Empty) => Ok(None),
            Err(mpsc::TryRecvError::Disconnected) => Err(AiError::WorkerDisconnected),
        }
    }
}

pub struct AiFrameJob {
    job: Option<AiJob>,
    output_path: PathBuf,
    cleanup_sender: Sender<WorkerCommand>,
    cleanup_paths: Vec<PathBuf>,
}

impl AiFrameJob {
    /// Aguarda o resultado e devolve um FrameImage compatível com o renderer wgpu.
    pub fn wait(mut self) -> Result<FrameImage, AiError> {
        let result = self
            .job
            .take()
            .ok_or_else(|| AiError::Protocol("job de frame já consumido".into()))?
            .wait()?;
        let width = result
            .get("width")
            .and_then(Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| AiError::Protocol("resposta da IA sem largura válida".into()))?;
        let height = result
            .get("height")
            .and_then(Value::as_u64)
            .and_then(|value| u32::try_from(value).ok())
            .ok_or_else(|| AiError::Protocol("resposta da IA sem altura válida".into()))?;
        let pixels = fs::read(&self.output_path)?;
        FrameImage::new(width, height, pixels)
            .map_err(|error| AiError::InvalidFrame(error.to_string()))
    }
}

impl Drop for AiFrameJob {
    fn drop(&mut self) {
        // A limpeza é enfileirada depois da inferência. Assim, descartar um job pendente
        // não remove o arquivo enquanto o worker Python ainda o estiver lendo.
        let _ = self
            .cleanup_sender
            .send(WorkerCommand::Cleanup(self.cleanup_paths.clone()));
    }
}

fn worker_loop(
    config: AiRuntimeConfig,
    receiver: Receiver<WorkerCommand>,
    ready: SyncSender<Result<(), String>>,
) {
    let child_result = spawn_python_worker(&config);
    let (mut child, mut input, mut output) = match child_result {
        Ok(parts) => parts,
        Err(error) => {
            let _ = ready.send(Err(error.to_string()));
            return;
        }
    };

    let mut greeting = String::new();
    match output.read_line(&mut greeting) {
        Ok(0) => {
            let _ = ready.send(Err("worker encerrou antes do handshake".into()));
            let _ = child.kill();
            return;
        }
        Ok(_) => {
            let parsed: Result<Value, _> = serde_json::from_str(&greeting);
            match parsed {
                Ok(value)
                    if value.get("type").and_then(Value::as_str) == Some("ready")
                        && value.get("protocol").and_then(Value::as_u64)
                            == Some(PROTOCOL_VERSION) =>
                {
                    let _ = ready.send(Ok(()));
                }
                Ok(value) => {
                    let _ = ready.send(Err(format!("handshake incompatível: {value}")));
                    let _ = child.kill();
                    return;
                }
                Err(error) => {
                    let _ = ready.send(Err(format!(
                        "handshake JSON inválido: {error}; linha: {greeting}"
                    )));
                    let _ = child.kill();
                    return;
                }
            }
        }
        Err(error) => {
            let _ = ready.send(Err(format!("falha lendo handshake: {error}")));
            let _ = child.kill();
            return;
        }
    }

    while let Ok(command) = receiver.recv() {
        match command {
            WorkerCommand::Request {
                id,
                request,
                response,
            } => {
                let result = send_and_receive(id, &request, &mut input, &mut output);
                let failed = result.is_err();
                let _ = response.send(result);
                if failed {
                    break;
                }
            }
            WorkerCommand::Cleanup(paths) => {
                for path in paths {
                    let _ = fs::remove_file(path);
                }
            }
        }
    }

    // O fechamento de stdin encerra o loop JSONL do worker; aguarde sua saída limpa.
    drop(input);
    let _ = child.wait();
}

fn spawn_python_worker(
    config: &AiRuntimeConfig,
) -> Result<
    (
        Child,
        BufWriter<std::process::ChildStdin>,
        BufReader<std::process::ChildStdout>,
    ),
    AiError,
> {
    let python_root = config.python_root();
    if !python_root.join("ugee_ai").join("worker.py").is_file() {
        return Err(AiError::WorkerUnavailable(format!(
            "não encontrei {}. Verifique a raiz do workspace UGEE",
            python_root.join("ugee_ai").join("worker.py").display()
        )));
    }

    let mut command = Command::new(&config.python_executable);
    command
        .arg("-u")
        .arg("-m")
        .arg("ugee_ai.worker")
        .current_dir(&python_root)
        .env("PYTHONPATH", &python_root)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit());

    let mut child = command.spawn().map_err(|error| {
        AiError::WorkerUnavailable(format!(
            "não foi possível iniciar '{}': {error}",
            config.python_executable.display()
        ))
    })?;
    let stdin = child
        .stdin
        .take()
        .ok_or_else(|| AiError::WorkerUnavailable("stdin Python indisponível".into()))?;
    let stdout = child
        .stdout
        .take()
        .ok_or_else(|| AiError::WorkerUnavailable("stdout Python indisponível".into()))?;
    Ok((child, BufWriter::new(stdin), BufReader::new(stdout)))
}

fn send_and_receive(
    id: u64,
    request: &AiRequest,
    input: &mut BufWriter<std::process::ChildStdin>,
    output: &mut BufReader<std::process::ChildStdout>,
) -> Result<Value, AiError> {
    let mut payload = serde_json::to_value(request)?;
    let object = payload
        .as_object_mut()
        .ok_or_else(|| AiError::Protocol("requisição não serializou como objeto".into()))?;
    object.insert("id".into(), Value::from(id));
    serde_json::to_writer(&mut *input, &payload)?;
    input.write_all(b"\n")?;
    input.flush()?;

    let mut line = String::new();
    if output.read_line(&mut line)? == 0 {
        return Err(AiError::WorkerDisconnected);
    }
    let response: WorkerResponse = serde_json::from_str(&line)?;
    if response.id != id {
        return Err(AiError::Protocol(format!(
            "id esperado {id}, recebido {}",
            response.id
        )));
    }
    if !response.ok {
        return Err(AiError::WorkerReported(
            response
                .error
                .unwrap_or_else(|| "erro não especificado".into()),
        ));
    }
    response
        .result
        .ok_or_else(|| AiError::Protocol("resposta sem campo result".into()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    #[test]
    fn python_root_aponta_para_pacote_do_workspace() {
        let config = AiRuntimeConfig::new("D:/UGEE");
        assert_eq!(config.python_root(), Path::new("D:/UGEE/python"));
    }
}
