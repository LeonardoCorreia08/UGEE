//! Perfis gráficos por jogo e backend de remasterização Evolução IA.
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    fs::{self, OpenOptions},
    hash::{Hash, Hasher},
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    time::{SystemTime, UNIX_EPOCH},
};
use ugee_core::{PreparedLaunch, hd_packages::PackageManager};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RemasterStartResult {
    job_id: String,
    state: &'static str,
    status_file: String,
    log_file: String,
    process_id: u32,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub(super) struct RemasterActivationResult {
    job_id: String,
    package_id: String,
    package_version: String,
    installed_path: String,
    assets: usize,
    total_bytes: u64,
    already_installed: bool,
    active: bool,
}

fn installation_root(systems_path: &str) -> Result<PathBuf, String> {
    super::root_from_systems_path(systems_path)
        .ok_or_else(|| "Não foi possível identificar a raiz da instalação UGEE.".to_owned())
}

fn validate_job_id(job_id: &str) -> Result<(), String> {
    if !(8..=80).contains(&job_id.len())
        || !job_id.bytes().all(|byte| byte.is_ascii_alphanumeric() || byte == b'-' || byte == b'_')
    {
        return Err("Identificador do trabalho de remasterização inválido.".to_owned());
    }
    Ok(())
}

fn python_executable(root: &Path) -> PathBuf {
    let local = if cfg!(windows) {
        root.join(".venv-ai").join("Scripts").join("python.exe")
    } else {
        root.join(".venv-ai").join("bin").join("python")
    };
    if local.is_file() { local } else if cfg!(windows) { PathBuf::from("python") } else { PathBuf::from("python3") }
}

fn slug(value: &str) -> String {
    let mut output = String::new();
    let mut separator = false;
    for ch in value.chars() {
        if ch.is_ascii_alphanumeric() {
            if separator && !output.is_empty() { output.push('-'); }
            output.push(ch.to_ascii_lowercase());
            separator = false;
        } else {
            separator = true;
        }
    }
    if output.is_empty() { "game".to_owned() } else { output }
}

/// Aplica o perfil escolhido à execução Atari, gravando um override privado por jogo
/// dentro de config/graphics-profiles. Nunca modifica o perfil base do RetroArch.
pub(super) fn apply_graphics_profile(
    mut prepared: PreparedLaunch,
    installation_root: Option<&Path>,
    profile: &str,
) -> Result<PreparedLaunch, String> {
    let normalized_platform: String = prepared.platform_id.chars()
        .filter(|ch| ch.is_ascii_alphanumeric()).map(|ch| ch.to_ascii_lowercase()).collect();
    if normalized_platform != "atari2600" {
        return Ok(prepared);
    }
    let profile = profile.trim().to_ascii_lowercase();
    if !matches!(profile.as_str(), "original" | "aprimorado_hd" | "crt_classic" | "evolution") {
        return Err(format!("Perfil gráfico desconhecido: {profile}"));
    }
    let root = installation_root.ok_or_else(|| "Raiz UGEE não encontrada para aplicar perfil gráfico.".to_owned())?;
    let is_retroarch = Path::new(&prepared.program).file_stem().and_then(|v| v.to_str())
        .is_some_and(|v| v.eq_ignore_ascii_case("retroarch"));
    if !is_retroarch {
        return Err("Os perfis gráficos do Atari 2600 exigem RetroArch + Stella. O executável escolhido não é RetroArch.".to_owned());
    }
    let base_path = root.join("emuladores").join("atari2600").join("retroarch-atari2600.cfg");
    let base = fs::read_to_string(&base_path).map_err(|error| format!(
        "Perfil base do Atari não encontrado em {}: {error}", base_path.display()
    ))?;
    let (shader_enabled, shader_path, integer_scale, smooth, status_hint) = match profile.as_str() {
        "original" => ("false", String::new(), "true", "false", "Imagem original, sem shader."),
        "aprimorado_hd" => {
            let preset = root.join("emuladores").join("atari2600").join("shaders").join("ugee-atari2600-hd.slangp");
            if !preset.is_file() { return Err(format!("Preset Aprimorado HD ausente: {}", preset.display())); }
            ("true", preset.to_string_lossy().into_owned(), "false", "true", "Sharp Bilinear: definição melhorada sem criar novos sprites." )
        }
        "crt_classic" => {
            let preset = root.join("emuladores").join("atari2600").join("shaders").join("ugee-atari2600-crt.slangp");
            if !preset.is_file() { return Err(format!("Preset CRT ausente: {}", preset.display())); }
            ("true", preset.to_string_lossy().into_owned(), "false", "false", "CRT: imagem original com scanlines e máscara RGB sutis." )
        }
        "evolution" => ("false", String::new(), "false", "false", "Evolução IA: assets são instalados pelo backend; a composição dos sprites em tempo real depende do adaptador de frames do Stella."),
        _ => unreachable!(),
    };

    let game_stem = Path::new(&prepared.game_path).file_stem().and_then(|v| v.to_str()).unwrap_or("game");
    let mut identity_hasher = std::collections::hash_map::DefaultHasher::new();
    prepared.game_path.to_ascii_lowercase().hash(&mut identity_hasher);
    let identity_hash = identity_hasher.finish();
    let profile_dir = root.join("config").join("graphics-profiles").join("atari2600");
    fs::create_dir_all(&profile_dir).map_err(|error| format!("Não foi possível criar perfil gráfico: {error}"))?;
    let config_path = profile_dir.join(format!("{}-{identity_hash:016x}-{}.cfg", slug(game_stem), profile));
    let mut content = String::with_capacity(base.len() + 768);
    content.push_str(&base);
    content.push_str("\n# UGEE: override gráfico exclusivo deste jogo.\n");
    content.push_str(&format!("video_shader_enable = \"{shader_enabled}\"\n"));
    content.push_str(&format!("video_shader = \"{}\"\n", shader_path.replace('\\', "/").replace('"', "\\\"")));
    content.push_str(&format!("video_scale_integer = \"{integer_scale}\"\n"));
    content.push_str(&format!("video_smooth = \"{smooth}\"\nconfig_save_on_exit = \"false\"\n"));
    // Nome temporário único evita colisão entre inicializações concorrentes.
    let temporary = profile_dir.join(format!(".profile-{}-{identity_hash:016x}.tmp", std::process::id()));
    let mut file = OpenOptions::new().write(true).create(true).truncate(true).open(&temporary)
        .map_err(|error| format!("Não foi possível gravar perfil gráfico temporário: {error}"))?;
    file.write_all(content.as_bytes()).map_err(|error| error.to_string())?;
    file.sync_all().map_err(|error| error.to_string())?;
    drop(file);
    // Windows não substitui um destino existente em fs::rename; remova somente
    // o override privado do mesmo jogo/perfil e finalize o novo arquivo.
    if config_path.exists() {
        fs::remove_file(&config_path).map_err(|error| format!("Não foi possível substituir perfil gráfico existente: {error}"))?;
    }
    fs::rename(&temporary, &config_path).map_err(|error| format!("Não foi possível finalizar perfil gráfico: {error}"))?;

    let mut replaced = false;
    for argument in &mut prepared.args {
        if argument.starts_with("--appendconfig=") {
            *argument = format!("--appendconfig={}", config_path.to_string_lossy());
            replaced = true;
            break;
        }
    }
    if !replaced {
        let insert_at = prepared.args.iter().position(|arg| arg == "-L").unwrap_or(0);
        prepared.args.insert(insert_at, format!("--appendconfig={}", config_path.to_string_lossy()));
    }
    let _ = status_hint; // A interface apresenta a explicação correspondente ao perfil escolhido.
    Ok(prepared)
}

/// Dados transitórios do backend ficam no perfil local do usuário, nunca na raiz do repositório.
fn local_app_data_root() -> Result<PathBuf, String> {
    if let Some(path) = std::env::var_os("LOCALAPPDATA") {
        return Ok(PathBuf::from(path).join("UGEE"));
    }
    if let Some(path) = std::env::var_os("XDG_DATA_HOME") {
        return Ok(PathBuf::from(path).join("ugee"));
    }
    if let Some(home) = std::env::var_os("HOME") {
        return Ok(PathBuf::from(home).join(".local").join("share").join("ugee"));
    }
    Err("Não foi possível localizar a pasta local de dados do usuário (LOCALAPPDATA).".to_owned())
}

fn safe_asset_component(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 96
        && value.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-' || byte == b'_' || byte == b'.')
        && value != "."
        && value != ".."
}

#[tauri::command]
pub fn start_evolution_remaster(
    systems_path: String,
    game_title: String,
    platform: String,
    profile: String,
) -> Result<RemasterStartResult, String> {
    if game_title.trim().is_empty() || game_title.len() > 200 { return Err("O jogo selecionado não possui um nome válido.".to_owned()); }
    if platform.trim().is_empty() || platform.len() > 100 { return Err("A plataforma selecionada não é válida.".to_owned()); }
    if !matches!(profile.trim().to_ascii_lowercase().as_str(), "evolution" | "evolucao" | "evolucao_ia") {
        return Err("Somente o perfil Evolução IA pode gerar novos sprites e cenários.".to_owned());
    }
    let root = installation_root(&systems_path)?;
    let python_root = root.join("python");
    let module = python_root.join("ugee_ai").join("remaster.py");
    if !module.is_file() { return Err(format!("Backend de remasterização não encontrado: {}", module.display())); }
    let jobs_root = local_app_data_root()?.join("remaster-jobs");
    let nonce = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|error| error.to_string())?.as_nanos();
    let job_id = format!("ev-{}-{nonce}", std::process::id());
    let job_dir = jobs_root.join(&job_id);
    fs::create_dir_all(&job_dir).map_err(|error| format!("Não foi possível criar pasta temporária do trabalho: {error}"))?;
    let status_file = job_dir.join("status.json");
    let log_file = job_dir.join("worker.log");
    let initial = json!({"jobId":job_id,"state":"starting","progress":0,"message":"Iniciando remaster Evolução IA.","game":game_title,"platform":platform,"profile":"evolution"});
    fs::write(&status_file, serde_json::to_vec_pretty(&initial).map_err(|error| error.to_string())?)
        .map_err(|error| format!("Não foi possível criar estado do trabalho: {error}"))?;
    let log = OpenOptions::new().create(true).append(true).open(&log_file)
        .map_err(|error| format!("Não foi possível abrir log: {error}"))?;
    let executable = python_executable(&root);
    let mut command = Command::new(&executable);
    command.arg("-u").arg("-m").arg("ugee_ai.remaster")
        .arg("--game").arg(&game_title).arg("--platform").arg(&platform)
        .arg("--profile").arg("evolution").arg("--workspace-root").arg(&root)
        .arg("--job-id").arg(&job_id).arg("--status-file").arg(&status_file)
        .current_dir(&python_root).env("PYTHONPATH", &python_root).env("PYTHONUNBUFFERED", "1")
        .stdout(Stdio::null()).stderr(Stdio::from(log));
    let child = command.spawn().map_err(|error| {
        let _ = fs::remove_file(&status_file);
        format!("Não foi possível iniciar o worker Python '{}': {error}", executable.display())
    })?;
    let process_id = child.id();
    std::thread::Builder::new().name(format!("ugee-evolution-wait-{process_id}"))
        .spawn(move || { let mut child = child; let _ = child.wait(); })
        .map_err(|error| format!("Não foi possível monitorar worker: {error}"))?;
    Ok(RemasterStartResult { job_id, state: "running", status_file: status_file.to_string_lossy().into_owned(), log_file: log_file.to_string_lossy().into_owned(), process_id })
}

#[tauri::command]
pub fn get_evolution_remaster_status(systems_path: String, job_id: String) -> Result<Value, String> {
    validate_job_id(&job_id)?;
    let _root = installation_root(&systems_path)?;
    let path = local_app_data_root()?.join("remaster-jobs").join(&job_id).join("status.json");
    let bytes = fs::read(&path).map_err(|error| format!("Não foi possível ler andamento do remaster: {error}"))?;
    serde_json::from_slice(&bytes).map_err(|error| format!("Estado de remaster inválido: {error}"))
}

#[tauri::command]
pub fn activate_evolution_remaster(systems_path: String, job_id: String) -> Result<RemasterActivationResult, String> {
    validate_job_id(&job_id)?;
    let root = installation_root(&systems_path)?;
    let status_file = local_app_data_root()?.join("remaster-jobs").join(&job_id).join("status.json");
    let bytes = fs::read(&status_file).map_err(|error| format!("Não foi possível ler estado do remaster: {error}"))?;
    let mut status: Value = serde_json::from_slice(&bytes).map_err(|error| format!("Estado do remaster inválido: {error}"))?;
    if status.get("state").and_then(Value::as_str) != Some("ready") { return Err("O remaster ainda não está pronto para ativação.".to_owned()); }
    let package = status.get("package").ok_or_else(|| "O trabalho não retornou pacote .ugeehd.".to_owned())?;
    let package_path = package.get("packagePath").and_then(Value::as_str).ok_or_else(|| "Caminho do pacote ausente.".to_owned())?;
    let package_id = package.get("packageId").and_then(Value::as_str).ok_or_else(|| "Identificador do pacote ausente.".to_owned())?;
    let package_version = package.get("packageVersion").and_then(Value::as_str).ok_or_else(|| "Versão do pacote ausente.".to_owned())?;
    let game_id = package.get("gameId").and_then(Value::as_str).ok_or_else(|| "Identificador do jogo ausente.".to_owned())?;
    let platform_id = package.get("platformId").and_then(Value::as_str).ok_or_else(|| "Identificador da plataforma ausente.".to_owned())?;
    if !safe_asset_component(platform_id) || !safe_asset_component(game_id) {
        return Err("Identificadores de jogo/plataforma inválidos no manifesto do remaster.".to_owned());
    }
    let remaster_root = root.join("emuladores").join(platform_id).join("evolution").join(game_id)
        .join("packages").canonicalize()
        .map_err(|error| format!("Pasta de pacotes do jogo não encontrada: {error}"))?;
    let package_path = PathBuf::from(package_path).canonicalize().map_err(|error| format!("Pacote não encontrado: {error}"))?;
    if !package_path.starts_with(&remaster_root) || package_path.extension().and_then(|v| v.to_str()) != Some("ugeehd") {
        return Err("O pacote aponta para fora da pasta de remasters do UGEE.".to_owned());
    }
    let game_evolution_root = remaster_root.parent().ok_or_else(|| "Pasta de evolução do jogo inválida.".to_owned())?;
    let manager = PackageManager::new(game_evolution_root.join("package-store"));
    let installed = manager.install_archive(&package_path).map_err(|error| format!("Falha ao instalar pacote: {error}"))?;
    manager.activate(game_id, platform_id, package_id, package_version).map_err(|error| format!("Falha ao ativar pacote: {error}"))?;
    let activation = RemasterActivationResult {
        job_id: job_id.clone(), package_id: package_id.to_owned(), package_version: package_version.to_owned(),
        installed_path: installed.destination, assets: installed.assets, total_bytes: installed.total_bytes,
        already_installed: installed.already_installed, active: true,
    };
    status["activation"] = serde_json::to_value(&activation).map_err(|error| error.to_string())?;
    status["message"] = Value::String("Pacote Evolução IA instalado e ativado. A composição visual em tempo real exige o adaptador de frames do Stella.".into());
    fs::write(&status_file, serde_json::to_vec_pretty(&status).map_err(|error| error.to_string())?)
        .map_err(|error| format!("Não foi possível salvar estado de ativação: {error}"))?;
    Ok(activation)
}
