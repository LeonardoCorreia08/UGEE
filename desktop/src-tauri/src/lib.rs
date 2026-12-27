use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    sync::Mutex,
    time::{SystemTime, UNIX_EPOCH},
};
use tauri::{Manager, State};
use ugee_core::{
    AppState, CorePaths, ExecutionOptions, GameCatalog, GameIdentity, GameQuery,
    InputProfileCatalog, LaunchSelection, PreparedLaunch, RuntimeBindings, SessionId,
    SessionSnapshot, StateStore, UgeeCore,
};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    name: &'static str,
    version: &'static str,
    engine: &'static str,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InstallationInfo {
    root_directory: Option<String>,
    config_directory: Option<String>,
    systems_path: Option<String>,
    settings_path: Option<String>,
    roms_directory: Option<String>,
    source: String,
    config_files_found: bool,
    roms_directory_exists: bool,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct StoredInstallationSettings {
    root_directory: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct PlatformSummary {
    stable_key: String,
    id: String,
    name: String,
    manufacturer: Option<String>,
    hardware: Option<String>,
    group: Option<String>,
    rom_path_template: String,
    gamelist_path: Option<String>,
    accepted_extensions: Vec<String>,
    emulator_count: usize,
    core_count: usize,
    emulators: Vec<EmulatorOption>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct EmulatorOption {
    id: String,
    cores: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct DuplicatePlatformId {
    id: String,
    occurrences: usize,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct CatalogSummary {
    last_selected_platform_key: Option<String>,
    platform_count: usize,
    unique_platform_ids: usize,
    emulator_bindings: usize,
    distinct_emulators: usize,
    core_bindings: usize,
    distinct_cores: usize,
    platforms_without_emulators: usize,
    duplicate_ids: Vec<DuplicatePlatformId>,
    platforms: Vec<PlatformSummary>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GameLibraryEntry {
    original_index: usize,
    kind: &'static str,
    name: Option<String>,
    path: String,
    description: Option<String>,
    genre: Option<String>,
    release_date: Option<String>,
    developer: Option<String>,
    publisher: Option<String>,
    players: Option<String>,
    rating: Option<String>,
    favorite: Option<bool>,
    play_count: Option<String>,
    last_played: Option<String>,
    is_favorite: bool,
    is_recent: bool,
    launch_count: Option<u64>,
    has_image: bool,
    has_video: bool,
    has_marquee: bool,
    has_fanart: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GameLibraryPage {
    platform_id: String,
    gamelist_path: String,
    catalog_game_count: usize,
    page: usize,
    page_size: usize,
    total_entries: usize,
    total_pages: usize,
    entries: Vec<GameLibraryEntry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct MediaAssetSummary {
    media_type: String,
    original_path: String,
    resolved_path: String,
    availability: String,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GameDetailsSummary {
    original_index: usize,
    kind: &'static str,
    name: Option<String>,
    path: String,
    description: Option<String>,
    genre: Option<String>,
    release_date: Option<String>,
    developer: Option<String>,
    publisher: Option<String>,
    players: Option<String>,
    rating: Option<String>,
    favorite: Option<bool>,
    play_count: Option<String>,
    last_played: Option<String>,
    is_favorite: bool,
    is_recent: bool,
    launch_count: Option<u64>,
    media_assets: Vec<MediaAssetSummary>,
    image_data_url: Option<String>,
    video_data_url: Option<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InputProfileOption {
    id: String,
    display_name: String,
    deadzone_percent: u8,
    binding_count: usize,
    bindings: Vec<ugee_core::ControlBinding>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct InputProfilesSummary {
    source_file: Option<String>,
    profiles: Vec<InputProfileOption>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SessionStartResult {
    session: SessionSnapshot,
    persistence_warning: Option<String>,
}

#[derive(Default)]
struct DesktopRuntime {
    session_core: Option<UgeeCore>,
    session_config: Option<(PathBuf, PathBuf)>,
}

fn is_named_config_directory(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.eq_ignore_ascii_case("config"))
}

fn normalize_root_directory(path: &Path) -> PathBuf {
    if is_named_config_directory(path) {
        return path.parent().unwrap_or(path).to_path_buf();
    }
    path.to_path_buf()
}

fn has_configuration_files(root: &Path) -> bool {
    let nested_config = root.join("config");
    (nested_config.join("es_systems.cfg").is_file()
        && nested_config.join("es_settings.cfg").is_file())
        || (root.join("es_systems.cfg").is_file() && root.join("es_settings.cfg").is_file())
}

fn find_root_from_ancestor(start: &Path) -> Option<PathBuf> {
    start.ancestors().find_map(|candidate| {
        if has_configuration_files(candidate) {
            Some(candidate.to_path_buf())
        } else {
            None
        }
    })
}

fn app_settings_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let directory = app.path().app_config_dir().map_err(|error| {
        format!("Não foi possível localizar a pasta de configuração do UGEE: {error}")
    })?;
    fs::create_dir_all(&directory).map_err(|error| {
        format!("Não foi possível criar a pasta de configuração do UGEE: {error}")
    })?;
    Ok(directory.join("installation.json"))
}

fn app_state_file(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let directory = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Não foi possível localizar os dados locais do UGEE: {error}"))?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Não foi possível criar a pasta de dados do UGEE: {error}"))?;
    Ok(directory.join("state.json"))
}

fn open_state_store(app: &tauri::AppHandle) -> Result<StateStore, String> {
    StateStore::open(app_state_file(app)?)
        .map_err(|error| format!("Não foi possível abrir o estado local do UGEE: {error}"))
}

fn open_core_with_state(
    app: &tauri::AppHandle,
    systems_path: String,
    settings_path: String,
) -> Result<UgeeCore, String> {
    UgeeCore::open_with_state(
        CorePaths::new(systems_path, settings_path),
        app_state_file(app)?,
    )
    .map_err(|error| error.to_string())
}

fn current_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .and_then(|duration| u64::try_from(duration.as_millis()).ok())
        .unwrap_or(0)
}

fn build_runtime_bindings(
    app: &tauri::AppHandle,
    root: Option<&Path>,
    supplied: BTreeMap<String, String>,
) -> RuntimeBindings {
    let mut bindings = RuntimeBindings::new();

    if let Some(home) = env::var_os("USERPROFILE").or_else(|| env::var_os("HOME")) {
        let value = home.to_string_lossy().into_owned();
        bindings.insert("HOME", value.clone());
        bindings.insert("USERPROFILE", value);
    }
    if let Some(app_data) = app.path().app_data_dir().ok() {
        bindings.insert("APPDATA", app_data.to_string_lossy().into_owned());
    }
    if let Some(root) = root {
        bindings.insert("UGEE_ROOT", root.to_string_lossy().into_owned());
        let config = root.join("config");
        if config.is_dir() {
            bindings.insert("CONFIG", config.to_string_lossy().into_owned());
        }
    }

    for (key, value) in supplied {
        if !key.trim().is_empty() {
            bindings.insert(key, value);
        }
    }

    bindings
}

/// Resolve o fallback externo do Atari 2600 sem alterar o fluxo dos demais sistemas.
///
/// A configuração GPBOX continua tendo prioridade. O fallback só é usado quando
/// o executável configurado não pode ser localizado e a seleção é Libretro + Stella.
fn resolve_atari_launch(
    mut prepared: PreparedLaunch,
    root: Option<&Path>,
) -> Result<PreparedLaunch, String> {
    if !is_atari_stella_launch(&prepared) || executable_is_available(&prepared.program) {
        return Ok(prepared);
    }

    let core_id = prepared
        .core_id
        .as_deref()
        .expect("a seleção Stella deve conter um núcleo");
    let retroarch = find_retroarch_executable(root).ok_or_else(|| {
        format!(
            "Atari 2600: o executável configurado ({}) não foi encontrado e o RetroArch não foi localizado. Instale o RetroArch ou defina UGEE_RETROARCH_EXE com o caminho completo de retroarch.exe.",
            prepared.program
        )
    })?;
    let core = find_stella_core(&retroarch, root, core_id).ok_or_else(|| {
        let expected = stella_core_filename(core_id).unwrap_or("stella_libretro.dll");
        format!(
            "Atari 2600: RetroArch localizado em {}, mas o núcleo {} não foi encontrado. Instale {} na pasta cores do RetroArch ou defina UGEE_STELLA_CORE com o caminho completo do arquivo.",
            retroarch.display(),
            core_id,
            expected
        )
    })?;

    // Mantém a ROM como um argumento único; não passa por shell.
    prepared.program = retroarch.to_string_lossy().into_owned();
    prepared.args = vec![
        "-L".to_owned(),
        core.to_string_lossy().into_owned(),
        prepared.game_path.clone(),
    ];
    Ok(prepared)
}

fn is_atari_stella_launch(prepared: &PreparedLaunch) -> bool {
    let platform = prepared
        .platform_id
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .map(|ch| ch.to_ascii_lowercase())
        .collect::<String>();
    let emulator = prepared.emulator_id.trim();
    let core = prepared.core_id.as_deref().unwrap_or_default().trim();

    platform == "atari2600"
        && emulator.eq_ignore_ascii_case("libretro")
        && (core.eq_ignore_ascii_case("stella") || core.eq_ignore_ascii_case("stella2014"))
}

fn stella_core_filename(core_id: &str) -> Option<&'static str> {
    if core_id.eq_ignore_ascii_case("stella") {
        Some("stella_libretro.dll")
    } else if core_id.eq_ignore_ascii_case("stella2014") {
        Some("stella2014_libretro.dll")
    } else {
        None
    }
}

fn executable_is_available(program: &str) -> bool {
    let path = Path::new(program);
    if path.is_file() {
        return true;
    }

    if path.is_absolute() || path.components().count() > 1 {
        return executable_candidates(path)
            .iter()
            .any(|candidate| candidate.is_file());
    }

    find_program_on_path(program).is_some()
}

fn executable_candidates(path: &Path) -> Vec<PathBuf> {
    let mut candidates = vec![path.to_path_buf()];
    if path.extension().is_none() {
        let extensions = env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".to_owned());
        for extension in extensions
            .split(';')
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            candidates.push(PathBuf::from(format!(
                "{}{}",
                path.to_string_lossy(),
                extension
            )));
        }
    }
    candidates
}

fn find_program_on_path(program: &str) -> Option<PathBuf> {
    let path_value = env::var_os("PATH")?;
    for directory in env::split_paths(&path_value) {
        for candidate in executable_candidates(&directory.join(program)) {
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }
    None
}

fn find_retroarch_executable(root: Option<&Path>) -> Option<PathBuf> {
    if let Some(configured) = env::var_os("UGEE_RETROARCH_EXE") {
        let path = PathBuf::from(configured);
        if path.is_file() {
            return Some(path);
        }
    }

    if let Some(path) =
        find_program_on_path("retroarch.exe").or_else(|| find_program_on_path("retroarch"))
    {
        return Some(path);
    }

    let mut candidates = Vec::new();
    if let Some(root) = root {
        candidates.extend([
            root.join("emulators/RetroArch/retroarch.exe"),
            root.join("emulators/RetroArch-Win64/retroarch.exe"),
            root.join("emulators/retroarch/retroarch.exe"),
            root.join("RetroArch/retroarch.exe"),
            root.join("RetroArch-Win64/retroarch.exe"),
        ]);
    }

    for variable in ["ProgramFiles", "ProgramFiles(x86)"] {
        if let Some(directory) = env::var_os(variable) {
            let base = PathBuf::from(directory);
            candidates.push(base.join("RetroArch/retroarch.exe"));
            candidates.push(base.join("RetroArch-Win64/retroarch.exe"));
        }
    }

    if let Some(local_app_data) = env::var_os("LOCALAPPDATA") {
        candidates.push(PathBuf::from(local_app_data).join("Programs/RetroArch/retroarch.exe"));
    }
    if let Some(app_data) = env::var_os("APPDATA") {
        candidates.push(PathBuf::from(app_data).join("RetroArch/retroarch.exe"));
    }

    candidates.into_iter().find(|candidate| candidate.is_file())
}

fn find_stella_core(retroarch: &Path, root: Option<&Path>, core_id: &str) -> Option<PathBuf> {
    let filename = stella_core_filename(core_id)?;

    if let Some(configured) = env::var_os("UGEE_STELLA_CORE") {
        let path = PathBuf::from(configured);
        if path.is_file() {
            return Some(path);
        }
    }

    let mut directories = Vec::new();
    if let Some(directory) = retroarch.parent() {
        directories.push(directory.join("cores"));
    }
    if let Some(directory) = env::var_os("UGEE_RETROARCH_CORES_DIR") {
        directories.push(PathBuf::from(directory));
    }
    if let Some(root) = root {
        directories.extend([
            root.join("emulators/RetroArch/cores"),
            root.join("emulators/RetroArch-Win64/cores"),
            root.join("emulators/retroarch/cores"),
            root.join("RetroArch/cores"),
            root.join("RetroArch-Win64/cores"),
            root.join("cores"),
        ]);
    }

    directories
        .into_iter()
        .map(|directory| directory.join(filename))
        .find(|candidate| candidate.is_file())
}

fn read_saved_root(app: &tauri::AppHandle) -> Result<Option<PathBuf>, String> {
    let file = app_settings_file(app)?;
    if !file.is_file() {
        return Ok(None);
    }

    let content = fs::read_to_string(&file)
        .map_err(|error| format!("Não foi possível ler {}: {error}", file.display()))?;
    let settings: StoredInstallationSettings = serde_json::from_str(&content)
        .map_err(|error| format!("A configuração salva do UGEE é inválida: {error}"))?;
    let path = PathBuf::from(settings.root_directory);
    if path.is_dir() {
        Ok(Some(normalize_root_directory(&path)))
    } else {
        Ok(None)
    }
}

fn detect_installation_root(app: &tauri::AppHandle) -> Result<(Option<PathBuf>, String), String> {
    if let Some(saved) = read_saved_root(app)? {
        return Ok((Some(saved), "PREFERÊNCIA SALVA".to_owned()));
    }

    if let Some(value) = env::var_os("UGEE_ROOT_DIR") {
        let path = PathBuf::from(value);
        if path.is_dir() {
            return Ok((
                Some(normalize_root_directory(&path)),
                "INICIALIZADOR UGEE".to_owned(),
            ));
        }
    }

    if let Ok(executable) = env::current_exe() {
        if let Some(root) = find_root_from_ancestor(&executable) {
            return Ok((Some(root), "DETECTADO AUTOMATICAMENTE".to_owned()));
        }
    }

    if let Ok(current) = env::current_dir() {
        if let Some(root) = find_root_from_ancestor(&current) {
            return Ok((Some(root), "DETECTADO AUTOMATICAMENTE".to_owned()));
        }
    }

    Ok((None, "PASTA NÃO CONFIGURADA".to_owned()))
}

fn installation_info(root: Option<PathBuf>, source: String) -> InstallationInfo {
    let Some(root) = root else {
        return InstallationInfo {
            root_directory: None,
            config_directory: None,
            systems_path: None,
            settings_path: None,
            roms_directory: None,
            source,
            config_files_found: false,
            roms_directory_exists: false,
        };
    };

    let nested_config = root.join("config");
    let config_directory = if nested_config.is_dir() || !root.join("es_systems.cfg").is_file() {
        nested_config
    } else {
        root.clone()
    };

    let systems = config_directory.join("es_systems.cfg");
    let settings = config_directory.join("es_settings.cfg");
    let roms = root.join("roms");
    let config_files_found = systems.is_file() && settings.is_file();

    InstallationInfo {
        root_directory: Some(root.to_string_lossy().into_owned()),
        config_directory: Some(config_directory.to_string_lossy().into_owned()),
        systems_path: systems
            .is_file()
            .then(|| systems.to_string_lossy().into_owned()),
        settings_path: settings
            .is_file()
            .then(|| settings.to_string_lossy().into_owned()),
        roms_directory_exists: roms.is_dir(),
        roms_directory: Some(roms.to_string_lossy().into_owned()),
        source,
        config_files_found,
    }
}

fn root_from_systems_path(systems_path: &str) -> Option<PathBuf> {
    let config_directory = Path::new(systems_path).parent()?;
    if is_named_config_directory(config_directory) {
        config_directory.parent().map(Path::to_path_buf)
    } else {
        Some(config_directory.to_path_buf())
    }
}

fn normalize_match_text(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

fn last_template_directory(template: &str) -> Option<String> {
    template
        .split(|character| character == '/' || character == '\\')
        .filter(|segment| !segment.trim().is_empty() && *segment != "." && *segment != "..")
        .filter(|segment| !segment.contains('%') && !segment.contains('$'))
        .last()
        .map(normalize_match_text)
        .filter(|segment| !segment.is_empty())
}

fn platform_directory_score(platform: &ugee_core::Platform, directory_name: &str) -> i32 {
    let directory = normalize_match_text(directory_name);
    let id = normalize_match_text(&platform.id);
    let name = normalize_match_text(&platform.full_name);
    let stable_key = normalize_match_text(&platform.stable_key());
    let template_directory = last_template_directory(&platform.rom_path_template);

    if template_directory.as_deref() == Some(directory.as_str()) {
        return 160;
    }
    if directory == id {
        return 150;
    }
    if directory == stable_key {
        return 145;
    }
    if directory == name {
        return 140;
    }

    let contains_id_token = directory_name
        .split(|character: char| !character.is_alphanumeric())
        .any(|token| !token.is_empty() && normalize_match_text(token) == id);
    if contains_id_token {
        return 130;
    }

    if let Some(template) = template_directory {
        let contains_template_token = directory_name
            .split(|character: char| !character.is_alphanumeric())
            .any(|token| !token.is_empty() && normalize_match_text(token) == template);
        if contains_template_token {
            return 120;
        }
    }

    0
}

fn find_platform_gamelist(platform: &ugee_core::Platform, roms_directory: &Path) -> Option<String> {
    let entries = fs::read_dir(roms_directory).ok()?;
    let mut candidates: Vec<(i32, PathBuf)> = Vec::new();

    for entry in entries.flatten() {
        let directory_path = entry.path();
        if !directory_path.is_dir() {
            continue;
        }
        let gamelist = directory_path.join("gamelist.xml");
        if !gamelist.is_file() {
            continue;
        }

        let directory_name = entry.file_name().to_string_lossy().into_owned();
        let score = platform_directory_score(platform, &directory_name);
        if score > 0 {
            candidates.push((score, gamelist));
        }
    }

    candidates.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));

    candidates
        .into_iter()
        .next()
        .map(|(_, path)| path.to_string_lossy().into_owned())
}

#[tauri::command]
fn get_installation_info(app: tauri::AppHandle) -> Result<InstallationInfo, String> {
    let (root, source) = detect_installation_root(&app)?;
    Ok(installation_info(root, source))
}

#[tauri::command]
fn save_installation_root(
    app: tauri::AppHandle,
    root_directory: String,
) -> Result<InstallationInfo, String> {
    let entered_value = root_directory.trim().trim_matches('"').trim_matches('\'');
    let entered_path = PathBuf::from(entered_value);
    if !entered_path.is_dir() {
        return Err(format!(
            "A pasta informada não existe ou não é um diretório: {}",
            entered_path.display()
        ));
    }

    let root = normalize_root_directory(&entered_path)
        .canonicalize()
        .map_err(|error| format!("Não foi possível validar a pasta informada: {error}"))?;

    let settings = StoredInstallationSettings {
        root_directory: root.to_string_lossy().into_owned(),
    };
    let file = app_settings_file(&app)?;
    let json = serde_json::to_string_pretty(&settings)
        .map_err(|error| format!("Não foi possível preparar a configuração: {error}"))?;
    fs::write(&file, json).map_err(|error| {
        format!(
            "Não foi possível salvar a configuração em {}: {error}",
            file.display()
        )
    })?;

    Ok(installation_info(
        Some(root),
        "PREFERÊNCIA SALVA".to_owned(),
    ))
}

fn open_core(systems_path: String, settings_path: String) -> Result<UgeeCore, String> {
    UgeeCore::open(CorePaths::new(systems_path, settings_path)).map_err(|error| error.to_string())
}

fn home_directory() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

fn entry_kind(entry: &ugee_core::GameEntry) -> &'static str {
    if entry.is_folder() { "folder" } else { "game" }
}

fn media_availability_label(value: impl std::fmt::Debug) -> String {
    format!("{value:?}").to_ascii_lowercase()
}

fn read_image_data_url(path: &Path) -> Option<String> {
    const MAX_PREVIEW_BYTES: u64 = 12 * 1024 * 1024;

    let mime = match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => return None,
    };

    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_PREVIEW_BYTES {
        return None;
    }

    let bytes = fs::read(path).ok()?;
    Some(format!("data:{mime};base64,{}", BASE64.encode(bytes)))
}

fn read_video_data_url(path: &Path) -> Option<String> {
    const MAX_PREVIEW_BYTES: u64 = 48 * 1024 * 1024;

    let mime = match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" => "video/mp4",
        "webm" => "video/webm",
        "ogv" | "ogg" => "video/ogg",
        _ => return None,
    };

    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > MAX_PREVIEW_BYTES {
        return None;
    }

    let bytes = fs::read(path).ok()?;
    Some(format!("data:{mime};base64,{}", BASE64.encode(bytes)))
}

#[tauri::command]
fn app_info() -> AppInfo {
    AppInfo {
        name: "UGEE",
        version: env!("CARGO_PKG_VERSION"),
        engine: "Rust",
    }
}

/// Abre as configurações reais pelo núcleo existente e devolve apenas os
/// campos necessários para a tela de seleção de plataformas.
#[tauri::command]
fn load_platform_catalog(
    app: tauri::AppHandle,
    systems_path: String,
    settings_path: String,
) -> Result<CatalogSummary, String> {
    let root_directory = root_from_systems_path(&systems_path);
    let roms_directory = root_directory.map(|root| root.join("roms"));
    let core = open_core_with_state(&app, systems_path, settings_path)?;
    let last_selected_platform_key = core
        .state()
        .and_then(|store| store.state().last_selected_platform_key.clone());
    let overview = core.overview();
    let platform_catalog = core.platforms();

    let platforms = platform_catalog
        .platforms
        .iter()
        .map(|platform| PlatformSummary {
            stable_key: platform.stable_key(),
            id: platform.id.clone(),
            name: platform.full_name.clone(),
            manufacturer: platform.manufacturer.clone(),
            hardware: platform.hardware.clone(),
            group: platform.group.clone(),
            rom_path_template: platform.rom_path_template.clone(),
            gamelist_path: roms_directory
                .as_deref()
                .and_then(|roms| find_platform_gamelist(platform, roms)),
            accepted_extensions: platform.accepted_extensions.clone(),
            emulator_count: platform.emulators.len(),
            core_count: platform
                .emulators
                .iter()
                .map(|emulator| emulator.cores.len())
                .sum(),
            emulators: platform
                .emulators
                .iter()
                .map(|emulator| EmulatorOption {
                    id: emulator.id.clone(),
                    cores: emulator.cores.iter().map(|core| core.id.clone()).collect(),
                })
                .collect(),
        })
        .collect();

    let stats = overview.platform_stats;

    Ok(CatalogSummary {
        last_selected_platform_key,
        platform_count: stats.platform_count,
        unique_platform_ids: stats.unique_platform_ids,
        emulator_bindings: stats.emulator_bindings,
        distinct_emulators: stats.distinct_emulators,
        core_bindings: stats.core_bindings,
        distinct_cores: stats.distinct_cores,
        platforms_without_emulators: stats.platforms_without_emulators,
        duplicate_ids: stats
            .duplicate_ids
            .into_iter()
            .map(|duplicate| DuplicatePlatformId {
                id: duplicate.id,
                occurrences: duplicate.occurrences,
            })
            .collect(),
        platforms,
    })
}

/// Importa e pesquisa uma gamelist real usando a plataforma selecionada.
/// Pesquisa, filtros e paginação são executados no núcleo Rust.
#[tauri::command]
fn load_platform_games(
    app: tauri::AppHandle,
    systems_path: String,
    settings_path: String,
    platform_key: String,
    gamelist_path: String,
    search_text: Option<String>,
    favorites_only: Option<bool>,
    recent_only: Option<bool>,
    page: usize,
) -> Result<GameLibraryPage, String> {
    let core = open_core_with_state(&app, systems_path, settings_path)?;
    let catalog = core
        .load_game_catalog(&platform_key, &gamelist_path)
        .map_err(|error| error.to_string())?;

    let query = GameQuery {
        text: search_text.filter(|value| !value.trim().is_empty()),
        page: page.max(1),
        page_size: 40,
        favorites_only: favorites_only.unwrap_or(false),
        recent_only: recent_only.unwrap_or(false),
        ..GameQuery::default()
    };

    let result = core
        .query_games(&catalog, &platform_key, &query)
        .map_err(|error| error.to_string())?;

    let catalog_game_count = catalog.stats().games;
    let entries = result
        .items
        .into_iter()
        .map(|item| {
            let entry = item.entry;
            GameLibraryEntry {
                original_index: item.original_index,
                kind: entry_kind(entry),
                name: entry.name.clone(),
                path: entry.path.clone(),
                description: entry.description.clone(),
                genre: entry.genre.clone(),
                release_date: entry.release_date.clone(),
                developer: entry.developer.clone(),
                publisher: entry.publisher.clone(),
                players: entry.players.clone(),
                rating: entry.rating.clone(),
                favorite: entry.favorite,
                play_count: entry.play_count.clone(),
                last_played: entry.last_played.clone(),
                is_favorite: item.is_favorite || entry.favorite == Some(true),
                is_recent: item.is_recent,
                launch_count: item.launch_count,
                has_image: entry.media.image().is_some(),
                has_video: entry.media.video().is_some(),
                has_marquee: entry.media.marquee().is_some(),
                has_fanart: entry.media.fanart().is_some(),
            }
        })
        .collect();

    Ok(GameLibraryPage {
        platform_id: catalog.platform_id.clone(),
        gamelist_path,
        catalog_game_count,
        page: result.page,
        page_size: result.page_size,
        total_entries: result.total_entries,
        total_pages: result.total_pages,
        entries,
    })
}

/// Devolve metadados e uma prévia da entrada selecionada.
/// O caminho de mídia é relido da gamelist e resolvido por ugee-media.
#[tauri::command]
fn load_game_details(
    app: tauri::AppHandle,
    systems_path: String,
    settings_path: String,
    platform_key: String,
    gamelist_path: String,
    entry_index: usize,
) -> Result<GameDetailsSummary, String> {
    let core = open_core_with_state(&app, systems_path, settings_path)?;
    let catalog = core
        .load_game_catalog(&platform_key, &gamelist_path)
        .map_err(|error| error.to_string())?;

    let entry = catalog
        .entries
        .get(entry_index)
        .ok_or_else(|| format!("A entrada {entry_index} não existe na gamelist selecionada."))?
        .clone();

    let mut selected_catalog = GameCatalog::new(catalog.platform_id.clone(), vec![entry.clone()]);
    selected_catalog.source_file = catalog.source_file.clone();

    let base_directory = Path::new(&gamelist_path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));

    let resolved_catalog = core
        .resolve_media_catalog(&selected_catalog, base_directory, home_directory())
        .map_err(|error| error.to_string())?;

    let media_assets = resolved_catalog
        .entries
        .first()
        .map(|resolved_entry| {
            resolved_entry
                .assets
                .iter()
                .map(|asset| MediaAssetSummary {
                    media_type: asset.media_type.clone(),
                    original_path: asset.resolved.original_path.clone(),
                    resolved_path: asset.resolved.resolved_path.clone(),
                    availability: media_availability_label(asset.resolved.availability),
                })
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();

    let preferred_types = [
        "image",
        "thumbnail",
        "fanart",
        "marquee",
        "screenshot",
        "titleshot",
        "mix",
        "cartridge",
        "boxback",
    ];

    let image_data_url = preferred_types.iter().find_map(|preferred_type| {
        media_assets
            .iter()
            .find(|asset| asset.media_type == *preferred_type && asset.availability == "file")
            .and_then(|asset| read_image_data_url(Path::new(&asset.resolved_path)))
    });

    let video_data_url = media_assets
        .iter()
        .find(|asset| asset.media_type == "video" && asset.availability == "file")
        .and_then(|asset| read_video_data_url(Path::new(&asset.resolved_path)));

    let identity = GameIdentity::new(platform_key, entry.path.clone());
    let favorite_state = core.state().map(|store| store.state());
    let is_favorite = favorite_state.is_some_and(|stored| stored.is_favorite(&identity));
    let recent = favorite_state.and_then(|stored| stored.recent_game(&identity));

    Ok(GameDetailsSummary {
        original_index: entry_index,
        kind: entry_kind(&entry),
        name: entry.name,
        path: entry.path,
        description: entry.description,
        genre: entry.genre,
        release_date: entry.release_date,
        developer: entry.developer,
        publisher: entry.publisher,
        players: entry.players,
        rating: entry.rating,
        favorite: entry.favorite,
        play_count: entry.play_count,
        last_played: entry.last_played,
        is_favorite,
        is_recent: recent.is_some(),
        launch_count: recent.map(|item| item.launch_count),
        media_assets,
        image_data_url,
        video_data_url,
    })
}

/// Prepara e valida o plano de execução para o jogo selecionado.
/// Esta etapa é somente descritiva: nenhum processo é iniciado e nenhum
/// template é interpretado como shell.
#[tauri::command]
fn build_launch_preview(
    systems_path: String,
    settings_path: String,
    platform_key: String,
    gamelist_path: String,
    entry_index: usize,
    emulator_id: String,
    core_id: Option<String>,
) -> Result<ugee_core::LaunchPlan, String> {
    let core = open_core(systems_path, settings_path)?;
    let catalog = core
        .load_game_catalog(&platform_key, &gamelist_path)
        .map_err(|error| error.to_string())?;

    let selection = LaunchSelection::new(emulator_id, core_id);
    core.plan_launch(&catalog, &platform_key, entry_index, &selection)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn load_input_profiles(
    systems_path: String,
    settings_path: String,
    platform_key: String,
) -> Result<InputProfilesSummary, String> {
    let root = root_from_systems_path(&systems_path)
        .ok_or_else(|| "Não foi possível identificar a raiz da instalação.".to_owned())?;
    let file = root.join("config").join("input_profiles.json");
    // Perfil interno baseado no mapeamento padrão da Gamepad API (layout padrão W3C).
    // Um arquivo local input_profiles.json substitui este padrão quando existe.
    const BUILTIN_GAMEPAD_PROFILE: &str = r#"
    {
      "schemaVersion": 1,
      "profiles": [{
        "id": "gamepad-standard",
        "displayName": "Controle padrão (Gamepad API)",
        "platformIds": [],
        "deviceMatch": null,
        "deadzonePercent": 16,
        "bindings": [
          {"control":"up","source":{"kind":"axis","index":1,"direction":"negative"}},
          {"control":"down","source":{"kind":"axis","index":1,"direction":"positive"}},
          {"control":"left","source":{"kind":"axis","index":0,"direction":"negative"}},
          {"control":"right","source":{"kind":"axis","index":0,"direction":"positive"}},
          {"control":"a","source":{"kind":"button","index":0}},
          {"control":"b","source":{"kind":"button","index":1}},
          {"control":"x","source":{"kind":"button","index":2}},
          {"control":"y","source":{"kind":"button","index":3}},
          {"control":"l1","source":{"kind":"button","index":4}},
          {"control":"r1","source":{"kind":"button","index":5}},
          {"control":"select","source":{"kind":"button","index":8}},
          {"control":"start","source":{"kind":"button","index":9}}
        ]
      }]
    }"#;

    let (catalog, source_file) = if file.is_file() {
        (
            InputProfileCatalog::load_json(&file)
                .map_err(|error| format!("O arquivo de perfis de controle é inválido: {error}"))?,
            Some(file.to_string_lossy().into_owned()),
        )
    } else {
        (
            serde_json::from_str::<InputProfileCatalog>(BUILTIN_GAMEPAD_PROFILE)
                .map_err(|error| format!("O perfil padrão de controle é inválido: {error}"))?,
            None,
        )
    };
    let core = open_core(systems_path, settings_path)?;
    let profiles = core
        .input_profiles_for_platform(&platform_key, &catalog)
        .map_err(|error| error.to_string())?
        .into_iter()
        .map(|profile| InputProfileOption {
            id: profile.id.clone(),
            display_name: profile.display_name.clone(),
            deadzone_percent: profile.deadzone_percent,
            binding_count: profile.bindings.len(),
            bindings: profile.bindings.clone(),
        })
        .collect();

    Ok(InputProfilesSummary {
        source_file,
        profiles,
    })
}

#[tauri::command]
fn load_user_state(app: tauri::AppHandle) -> Result<AppState, String> {
    let store = open_state_store(&app)?;
    Ok(store.state().clone())
}

#[tauri::command]
fn remember_platform_selection(app: tauri::AppHandle, platform_key: String) -> Result<(), String> {
    let mut store = open_state_store(&app)?;
    store
        .set_last_selected_platform(platform_key)
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn toggle_game_favorite(
    app: tauri::AppHandle,
    platform_key: String,
    game_path: String,
) -> Result<bool, String> {
    let mut store = open_state_store(&app)?;
    let identity = GameIdentity::new(platform_key, game_path);
    if store.state().is_favorite(&identity) {
        store
            .remove_favorite(&identity)
            .map_err(|error| error.to_string())?;
        Ok(false)
    } else {
        store
            .add_favorite(identity)
            .map_err(|error| error.to_string())?;
        Ok(true)
    }
}

#[tauri::command]
fn prepare_game_execution(
    app: tauri::AppHandle,
    systems_path: String,
    settings_path: String,
    platform_key: String,
    gamelist_path: String,
    entry_index: usize,
    emulator_id: String,
    core_id: Option<String>,
    runtime_bindings: BTreeMap<String, String>,
) -> Result<PreparedLaunch, String> {
    let root = root_from_systems_path(&systems_path);
    let core = open_core_with_state(&app, systems_path, settings_path)?;
    let catalog = core
        .load_game_catalog(&platform_key, &gamelist_path)
        .map_err(|error| error.to_string())?;
    let selection = LaunchSelection::new(emulator_id, core_id);
    let plan = core
        .plan_launch(&catalog, &platform_key, entry_index, &selection)
        .map_err(|error| error.to_string())?;
    let bindings = build_runtime_bindings(&app, root.as_deref(), runtime_bindings);
    let prepared = core
        .prepare_launch(&plan, &bindings)
        .map_err(|error| format!("Não foi possível preparar os argumentos: {error}"))?;
    resolve_atari_launch(prepared, root.as_deref())
}

#[tauri::command]
fn start_game_session(
    app: tauri::AppHandle,
    desktop_runtime: State<'_, Mutex<DesktopRuntime>>,
    systems_path: String,
    settings_path: String,
    platform_key: String,
    gamelist_path: String,
    entry_index: usize,
    emulator_id: String,
    core_id: Option<String>,
    runtime_bindings: BTreeMap<String, String>,
) -> Result<SessionStartResult, String> {
    let requested_paths = (PathBuf::from(&systems_path), PathBuf::from(&settings_path));
    let mut runtime = desktop_runtime
        .lock()
        .map_err(|_| "O gerenciador de sessões do UGEE está indisponível.".to_owned())?;

    let needs_new_core =
        runtime.session_core.is_none() || runtime.session_config.as_ref() != Some(&requested_paths);

    if needs_new_core {
        if runtime
            .session_core
            .as_ref()
            .is_some_and(UgeeCore::has_active_sessions)
        {
            return Err(
                "Há jogos em execução usando outra configuração. Encerre essas sessões antes de trocar o catálogo."
                    .to_owned(),
            );
        }

        runtime.session_core = Some(open_core_with_state(
            &app,
            systems_path.clone(),
            settings_path.clone(),
        )?);
        runtime.session_config = Some(requested_paths);
    }

    let root = root_from_systems_path(&systems_path);
    let core = runtime
        .session_core
        .as_mut()
        .ok_or_else(|| "O núcleo de sessões não foi inicializado.".to_owned())?;

    let catalog = core
        .load_game_catalog(&platform_key, &gamelist_path)
        .map_err(|error| error.to_string())?;
    let game_name = catalog
        .entries
        .get(entry_index)
        .and_then(|entry| entry.name.clone());
    let selection = LaunchSelection::new(emulator_id, core_id);
    let plan = core
        .plan_launch(&catalog, &platform_key, entry_index, &selection)
        .map_err(|error| error.to_string())?;
    let bindings = build_runtime_bindings(&app, root.as_deref(), runtime_bindings);
    let prepared = core
        .prepare_launch(&plan, &bindings)
        .map_err(|error| format!("Não foi possível preparar a execução: {error}"))?;
    let prepared = resolve_atari_launch(prepared, root.as_deref())?;

    if prepared.program.trim().is_empty() {
        return Err("O executável do emulador está vazio.".to_owned());
    }

    let mut options = ExecutionOptions::default();
    options.working_directory = root.clone();

    let session = core
        .start_session(&prepared, &options)
        .map_err(|error| format!("O Windows não conseguiu iniciar o emulador: {error}"))?;

    let persistence_warning = core
        .state_mut()
        .and_then(|store| {
            store
                .record_launch(
                    GameIdentity::new(platform_key, prepared.game_path.clone()),
                    game_name,
                    current_unix_ms(),
                )
                .err()
        })
        .map(|error| format!("O jogo iniciou, mas o histórico não foi salvo: {error}"));

    Ok(SessionStartResult {
        session,
        persistence_warning,
    })
}

#[tauri::command]
fn list_game_sessions(
    desktop_runtime: State<'_, Mutex<DesktopRuntime>>,
) -> Result<Vec<SessionSnapshot>, String> {
    let mut runtime = desktop_runtime
        .lock()
        .map_err(|_| "O gerenciador de sessões do UGEE está indisponível.".to_owned())?;
    match runtime.session_core.as_mut() {
        Some(core) => core.poll_all_sessions().map_err(|error| error.to_string()),
        None => Ok(Vec::new()),
    }
}

#[tauri::command]
fn terminate_game_session(
    desktop_runtime: State<'_, Mutex<DesktopRuntime>>,
    session_id: u64,
) -> Result<SessionSnapshot, String> {
    let mut runtime = desktop_runtime
        .lock()
        .map_err(|_| "O gerenciador de sessões do UGEE está indisponível.".to_owned())?;
    let core = runtime
        .session_core
        .as_mut()
        .ok_or_else(|| "Não há sessões de jogos registradas.".to_owned())?;
    core.terminate_session(SessionId(session_id))
        .map_err(|error| error.to_string())
}

#[tauri::command]
fn forget_game_session(
    desktop_runtime: State<'_, Mutex<DesktopRuntime>>,
    session_id: u64,
) -> Result<(), String> {
    let mut runtime = desktop_runtime
        .lock()
        .map_err(|_| "O gerenciador de sessões do UGEE está indisponível.".to_owned())?;
    let core = runtime
        .session_core
        .as_mut()
        .ok_or_else(|| "Não há sessões de jogos registradas.".to_owned())?;
    core.forget_session(SessionId(session_id))
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod installation_discovery_tests {
    use super::*;

    fn sample_platform() -> ugee_core::Platform {
        ugee_core::Platform {
            id: "psx".to_owned(),
            full_name: "Sony Playstation 1".to_owned(),
            manufacturer: Some("Sony".to_owned()),
            release: None,
            hardware: Some("console".to_owned()),
            rom_path_template: r"~\..\roms\psx".to_owned(),
            accepted_extensions: vec![".pbp".to_owned(), ".chd".to_owned()],
            launch_command_template: String::new(),
            emulators: Vec::new(),
            platform_aliases: Vec::new(),
            theme_id: "psx".to_owned(),
            group: Some("console".to_owned()),
        }
    }

    #[test]
    fn finds_configuration_files_inside_root_config_directory() {
        let root = env::temp_dir().join(format!(
            "ugee-config-discovery-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let config = root.join("config");
        fs::create_dir_all(&config).unwrap();
        fs::write(config.join("es_systems.cfg"), "<systemList/>").unwrap();
        fs::write(config.join("es_settings.cfg"), "<config/>").unwrap();
        fs::create_dir_all(root.join("roms")).unwrap();

        let info = installation_info(Some(root.clone()), "TESTE".to_owned());
        assert!(info.config_files_found);
        let expected_systems = config.join("es_systems.cfg").to_string_lossy().into_owned();
        assert_eq!(
            info.systems_path.as_deref(),
            Some(expected_systems.as_str())
        );
        assert!(info.roms_directory_exists);
        assert_eq!(normalize_root_directory(&config), root);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn recognizes_user_friendly_folder_containing_platform_id() {
        let platform = sample_platform();
        assert!(platform_directory_score(&platform, "playstation psx") > 0);
    }

    #[test]
    fn prefers_exact_rom_template_folder() {
        let platform = sample_platform();
        assert!(
            platform_directory_score(&platform, "psx")
                > platform_directory_score(&platform, "playstation psx")
        );
    }

    #[test]
    fn discovers_gamelist_inside_platform_folder() {
        let root = env::temp_dir().join(format!(
            "ugee-discovery-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let platform_dir = root.join("playstation psx");
        fs::create_dir_all(&platform_dir).unwrap();
        let gamelist = platform_dir.join("gamelist.xml");
        fs::write(&gamelist, "<gameList/>").unwrap();

        let found = find_platform_gamelist(&sample_platform(), &root);
        let expected = gamelist.to_string_lossy().into_owned();
        assert_eq!(found.as_deref(), Some(expected.as_str()));

        fs::remove_dir_all(root).unwrap();
    }
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .manage(Mutex::new(DesktopRuntime::default()))
        .on_window_event(|window, event| {
            if matches!(event, tauri::WindowEvent::Destroyed) {
                let runtime_state = window.app_handle().state::<Mutex<DesktopRuntime>>();
                if let Ok(mut runtime) = runtime_state.lock() {
                    if let Some(core) = runtime.session_core.as_mut() {
                        if let Ok(sessions) = core.poll_all_sessions() {
                            for session in sessions {
                                if session.state.is_running() {
                                    let _ = core.terminate_session(session.id);
                                }
                            }
                        }
                    }
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            app_info,
            get_installation_info,
            save_installation_root,
            load_platform_catalog,
            load_platform_games,
            load_game_details,
            build_launch_preview,
            load_input_profiles,
            load_user_state,
            remember_platform_selection,
            toggle_game_favorite,
            prepare_game_execution,
            start_game_session,
            list_game_sessions,
            terminate_game_session,
            forget_game_session
        ])
        .run(tauri::generate_context!())
        .expect("não foi possível iniciar o aplicativo UGEE");
}

#[cfg(test)]
mod atari_launch_fallback_tests {
    use super::*;

    fn temp_root(label: &str) -> PathBuf {
        let path = env::temp_dir().join(format!("ugee-atari-{label}-{}", current_unix_ms()));
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).expect("criar diretório temporário");
        path
    }

    fn prepared(platform_id: &str, program: String) -> PreparedLaunch {
        PreparedLaunch {
            platform_id: platform_id.to_owned(),
            game_path: r"D:\UGEE\roms\atari2600\Enduro.a26".to_owned(),
            emulator_id: "libretro".to_owned(),
            core_id: Some("stella".to_owned()),
            program,
            args: vec!["argumento-configurado".to_owned()],
        }
    }

    #[test]
    fn uses_retroarch_and_stella_when_configured_executable_is_missing() {
        let root = temp_root("fallback");
        let retroarch_dir = root.join("emulators/RetroArch-Win64");
        let cores_dir = retroarch_dir.join("cores");
        fs::create_dir_all(&cores_dir).expect("criar pasta cores");

        let retroarch = retroarch_dir.join("retroarch.exe");
        let stella = cores_dir.join("stella_libretro.dll");
        fs::write(&retroarch, b"test executable").expect("criar executável fictício");
        fs::write(&stella, b"test core").expect("criar núcleo fictício");

        let input = prepared(
            "atari2600",
            root.join("missing/emulatorLauncher.exe")
                .to_string_lossy()
                .into_owned(),
        );
        let resolved = resolve_atari_launch(input, Some(&root)).expect("fallback Atari");

        assert_eq!(PathBuf::from(&resolved.program), retroarch);
        assert_eq!(
            resolved.args,
            vec![
                "-L".to_owned(),
                stella.to_string_lossy().into_owned(),
                r"D:\UGEE\roms\atari2600\Enduro.a26".to_owned(),
            ]
        );

        fs::remove_dir_all(root).expect("remover diretório temporário");
    }

    #[test]
    fn does_not_replace_a_valid_configured_emulator() {
        let root = temp_root("configured");
        let configured = root.join("configured-emulator.exe");
        fs::write(&configured, b"test executable").expect("criar executável fictício");

        let mut input = prepared("atari2600", configured.to_string_lossy().into_owned());
        input.args = vec!["-L".to_owned(), "custom-core.dll".to_owned()];

        let resolved =
            resolve_atari_launch(input.clone(), Some(&root)).expect("manter configuração");
        assert_eq!(resolved, input);

        fs::remove_dir_all(root).expect("remover diretório temporário");
    }

    #[test]
    fn does_not_change_launches_for_other_platforms() {
        let root = temp_root("other-platform");
        let input = prepared(
            "psx",
            root.join("missing/retroarch.exe")
                .to_string_lossy()
                .into_owned(),
        );

        let resolved = resolve_atari_launch(input.clone(), Some(&root))
            .expect("não aplicar fallback a outra plataforma");
        assert_eq!(resolved, input);

        fs::remove_dir_all(root).expect("remover diretório temporário");
    }

    #[test]
    fn maps_each_supported_stella_core_to_its_libretro_dll() {
        assert_eq!(stella_core_filename("stella"), Some("stella_libretro.dll"));
        assert_eq!(
            stella_core_filename("stella2014"),
            Some("stella2014_libretro.dll")
        );
        assert_eq!(stella_core_filename("unknown"), None);
    }
}
