use base64::{Engine as _, engine::general_purpose::STANDARD as BASE64};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    env, fs,
    path::{Path, PathBuf},
    sync::{Mutex, atomic::{AtomicBool, AtomicU64, Ordering}},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use tauri::{Emitter, Manager, State};
use ugee_core::{
    AppState, CorePaths, ExecutionOptions, GameCatalog, GameIdentity, GameQuery, SortField, SortDirection,
    InputProfileCatalog, LaunchSelection, PreparedLaunch, SessionId,
    ProcessState, SessionSnapshot, StateStore, UgeeCore,
};

#[path = "../../../emuladores/atari2600/mod.rs"]
mod atari2600;
mod remaster;
mod graphics_runtime;
mod launch_preload;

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
    theme_id: String,
    rom_path_template: String,
    rom_directory: String,
    gamelist_path: Option<String>,
    gamelist_generated: bool,
    accepted_extensions: Vec<String>,
    rom_file_count: usize,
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
    roms_directory: Option<String>,
    roms_directory_exists: bool,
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
    preview_video_indices: Vec<usize>,
    page: usize,
    page_size: usize,
    total_entries: usize,
    total_pages: usize,
    entries: Vec<GameLibraryEntry>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GameCarouselAsset {
    original_index: usize,
    image_data_url: Option<String>,
    media_type: Option<String>,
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
    screenshot_data_url: Option<String>,
    fanart_data_url: Option<String>,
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
    session_config_stamp: Option<Vec<launch_preload::FileStamp>>,
    foreground_session: Option<SessionId>,
}

// Speculation is separate from the session mutex. A never waits for warmup.
#[derive(Clone, Debug, PartialEq, Eq)]
struct LaunchKey {
    systems_path: String, settings_path: String, platform_key: String,
    gamelist_path: String, entry_index: usize, emulator_id: String, core_id: Option<String>,
}
struct PrimedLaunch {
    key: LaunchKey, prepared: PreparedLaunch, game_name: Option<String>,
    stamps: Vec<launch_preload::FileStamp>,
}
#[derive(Default)]
struct LaunchPreload {
    cached: Mutex<Option<PrimedLaunch>>, busy: AtomicBool, epoch: AtomicU64,
}
struct PrimeGuard<'a>(&'a AtomicBool);
impl Drop for PrimeGuard<'_> {
    fn drop(&mut self) { self.0.store(false, Ordering::Release); }
}
impl LaunchPreload {
    fn take(&self, key: &LaunchKey) -> Option<PrimedLaunch> {
        self.epoch.fetch_add(1, Ordering::AcqRel);
        let candidate = self.cached.try_lock().ok()?.take()?;
        (candidate.key == *key && candidate.stamps.iter().all(launch_preload::FileStamp::unchanged)).then_some(candidate)
    }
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
    let old = app.path().app_data_dir().map_err(|error| error.to_string())?;
    let directory = env::var_os("UGEE_USERDATA_DIR").map(PathBuf::from).unwrap_or_else(|| old.clone());
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Não foi possível criar a pasta de dados do UGEE: {error}"))?;
    let target = directory.join("state.json");
    if !target.exists() && old.join("state.json").is_file() { fs::copy(old.join("state.json"), &target).map_err(|e| e.to_string())?; }
    Ok(target)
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
    if !path.is_dir() {
        return Ok(None);
    }
    let normalized = normalize_root_directory(&path);
    if has_configuration_files(&normalized) {
        return Ok(Some(normalized));
    }
    // Corrige instalações salvas apontando por engano para uma subpasta como
    // desktop\public\themes\gameparts: sobe até a raiz que contém config.
    Ok(find_root_from_ancestor(&normalized).or(Some(normalized)))
}

fn detect_installation_root(app: &tauri::AppHandle) -> Result<(Option<PathBuf>, String), String> {
    if let Some(saved) = read_saved_root(app)? {
        return Ok((Some(saved), "PREFERÊNCIA SALVA".to_owned()));
    }

    if let Some(value) = env::var_os("UGEE_ROOT_DIR") {
        let path = PathBuf::from(value);
        if path.is_dir() {
            let normalized = normalize_root_directory(&path);
            let root = if has_configuration_files(&normalized) {
                Some(normalized)
            } else {
                find_root_from_ancestor(&normalized)
            };
            if let Some(root) = root {
                return Ok((Some(root), "INICIALIZADOR UGEE".to_owned()));
            }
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
    let search_start = if is_named_config_directory(config_directory) {
        config_directory.parent().unwrap_or(config_directory)
    } else {
        config_directory
    };

    // Prioriza a pasta que contém simultaneamente os CFGs da instalação e a
    // pasta real de ROMs. Isso evita tratar themes\gameparts como raiz.
    for ancestor in search_start.ancestors() {
        if has_configuration_files(ancestor)
            && child_directory_case_insensitive(ancestor, "roms").is_some()
        {
            return Some(ancestor.to_path_buf());
        }
    }
    find_root_from_ancestor(search_start).or_else(|| Some(search_start.to_path_buf()))
}

/// Localiza `roms` a partir da instalação, sem confundir diretórios de tema.
/// A preferência salva é usada quando ela realmente contém uma pasta `roms`;
/// depois tentamos a raiz dos arquivos CFG e seus ancestrais.
fn child_directory_case_insensitive(parent: &Path, expected_name: &str) -> Option<PathBuf> {
    fs::read_dir(parent).ok()?.flatten().find_map(|entry| {
        let path = entry.path();
        (path.is_dir()
            && entry
                .file_name()
                .to_string_lossy()
                .eq_ignore_ascii_case(expected_name))
        .then_some(path)
    })
}

fn find_existing_roms_directory_from_systems_path(systems_path: &str) -> Option<PathBuf> {
    if let Some(root) = root_from_systems_path(systems_path) {
        if let Some(path) = child_directory_case_insensitive(&root, "roms") {
            return Some(path);
        }
    }

    let config_directory = Path::new(systems_path).parent()?;
    let search_start = if is_named_config_directory(config_directory) {
        config_directory.parent().unwrap_or(config_directory)
    } else {
        config_directory
    };
    search_start
        .ancestors()
        .find_map(|ancestor| child_directory_case_insensitive(ancestor, "roms"))
}

fn resolve_roms_directory(app: &tauri::AppHandle, systems_path: &str) -> Option<PathBuf> {
    if let Ok(Some(saved_root)) = read_saved_root(app) {
        if let Some(path) = child_directory_case_insensitive(&saved_root, "roms") {
            return Some(path);
        }
    }

    if let Some(path) = find_existing_roms_directory_from_systems_path(systems_path) {
        return Some(path);
    }

    // Retorna o caminho esperado mesmo quando ainda não existe para que a UI
    // informe exatamente qual diretório foi verificado.
    root_from_systems_path(systems_path).map(|root| root.join("roms"))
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

fn known_rom_folder_aliases(platform_id: &str) -> &'static [&'static str] {
    match normalize_match_text(platform_id).as_str() {
        "psx" => &["ps1", "playstation", "playstation1", "sonyplaystation1"],
        "ps2" => &["playstation2", "sonyplaystation2"],
        "ps3" => &["playstation3", "sonyplaystation3"],
        "snes" => &[
            "sfc",
            "supernes",
            "supernintendo",
            "supernintendoentertainmentsystem",
        ],
        "nes" => &["famicom", "nintendoentertainmentsystem"],
        "megadrive" => &["genesis", "segagenesis", "md"],
        "mastersystem" => &["sms", "segamastersystem"],
        "n64" => &["nintendo64"],
        "gba" => &["gameboyadvance"],
        "gbc" => &["gameboycolor"],
        "gb" => &["gameboy"],
        "nds" => &["nintendods", "ds"],
        "dreamcast" => &["dc", "segadreamcast"],
        _ => &[],
    }
}

fn platform_directory_score(platform: &ugee_core::Platform, directory_name: &str) -> i32 {
    let directory = normalize_match_text(directory_name);
    let id = normalize_match_text(&platform.id);
    let name = normalize_match_text(&platform.full_name);
    let theme = normalize_match_text(&platform.theme_id);
    let stable_key = normalize_match_text(&platform.stable_key());
    let template_directory = last_template_directory(&platform.rom_path_template);

    // A pasta declarada em <path> é a fonte de verdade. ID, theme e aliases
    // permitem reconhecer variantes comuns como PS1 para o sistema psx.
    let mut score = 0;
    if template_directory.as_deref() == Some(directory.as_str()) {
        score += 200;
    }
    if directory_name.eq_ignore_ascii_case(&platform.id) {
        score += 180;
    } else if directory == id {
        score += 160;
    }
    if !theme.is_empty() && directory == theme {
        score += 150;
    }
    if directory == stable_key {
        score += 130;
    }
    if directory == name {
        score += 120;
    }

    if platform
        .platform_aliases
        .iter()
        .any(|alias| normalize_match_text(alias) == directory)
    {
        score += 145;
    }
    if known_rom_folder_aliases(&platform.id)
        .iter()
        .any(|alias| *alias == directory)
    {
        score += 140;
    } else if known_rom_folder_aliases(&platform.id)
        .iter()
        .any(|alias| directory.contains(alias))
    {
        score += 85;
    }

    // Permite nomes legíveis como "Sony Playstation 1 - PSX" sem aceitar
    // correspondências vagas entre IDs de sistemas diferentes.
    let tokens = directory_name
        .split(|character: char| !character.is_alphanumeric())
        .filter(|token| !token.is_empty())
        .map(normalize_match_text)
        .collect::<Vec<_>>();
    if tokens.iter().any(|token| token == &id) {
        score += 70;
    }
    if let Some(template) = template_directory {
        if tokens.iter().any(|token| token == &template) {
            score += 65;
        }
    }
    score
}

fn find_platform_directory(
    platform: &ugee_core::Platform,
    roms_directory: &Path,
) -> Option<PathBuf> {
    let entries = fs::read_dir(roms_directory).ok()?;
    let mut candidates: Vec<(i32, PathBuf)> = Vec::new();

    for entry in entries.flatten() {
        let directory_path = entry.path();
        if !directory_path.is_dir() {
            continue;
        }

        let directory_name = entry.file_name().to_string_lossy().into_owned();
        let score = platform_directory_score(platform, &directory_name);
        if score > 0 {
            candidates.push((score, directory_path));
        }
    }

    candidates.sort_by(|left, right| right.0.cmp(&left.0).then_with(|| left.1.cmp(&right.1)));

    candidates.into_iter().next().map(|(_, path)| path)
}

fn find_platform_gamelist(platform: &ugee_core::Platform, roms_directory: &Path) -> Option<String> {
    let gamelist = find_platform_directory(platform, roms_directory)?.join("gamelist.xml");
    gamelist
        .is_file()
        .then(|| gamelist.to_string_lossy().into_owned())
}

fn xml_escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\"', "&quot;")
        .replace('\'', "&apos;")
}

fn safe_file_component(value: &str) -> String {
    let normalized = normalize_match_text(value);
    if normalized.is_empty() {
        "system".to_owned()
    } else {
        normalized
    }
}

fn is_companion_rom_file(path: &Path) -> bool {
    let Some(extension) = path.extension().and_then(|value| value.to_str()) else {
        return false;
    };
    let extension = extension.to_ascii_lowercase();
    let sibling_exists = |candidate: &str| path.with_extension(candidate).is_file();
    match extension.as_str() {
        // Arquivos de dados normalmente são referenciados por um CUE/M3U e
        // não devem aparecer como jogos separados no carrossel.
        "bin" | "wav" => sibling_exists("cue") || sibling_exists("m3u"),
        "img" => sibling_exists("cue") || sibling_exists("ccd"),
        "sub" => sibling_exists("ccd"),
        "mdf" => sibling_exists("mds"),
        _ => false,
    }
}

fn collect_rom_files(
    directory: &Path,
    accepted_extensions: &[String],
    depth: usize,
    output: &mut Vec<PathBuf>,
) {
    // ROMs podem ficar organizadas em subpastas (por região/disco/coleção).
    // A varredura é limitada para evitar recursão acidental em árvores enormes.
    if depth > 10 {
        return;
    }
    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };
    for entry in entries.flatten() {
        // Não seguir links simbólicos: eles podem apontar para fora da pasta ROMs
        // ou criar ciclos durante a varredura recursiva.
        if entry
            .file_type()
            .map(|kind| kind.is_symlink())
            .unwrap_or(true)
        {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if !name.starts_with('.')
                && !matches!(
                    name.as_str(),
                    "media"
                        | "images"
                        | "videos"
                        | "manuals"
                        | "screenshots"
                        | "covers"
                        | "marquees"
                        | "fanart"
                )
            {
                collect_rom_files(&path, accepted_extensions, depth + 1, output);
            }
            continue;
        }
        if !path.is_file() || is_companion_rom_file(&path) {
            continue;
        }
        let Some(extension) = path.extension().and_then(|value| value.to_str()) else {
            continue;
        };
        let extension = format!(".{}", extension.to_ascii_lowercase());
        let accepts_extension = accepted_extensions.iter().any(|candidate| {
            let normalized = candidate
                .trim()
                .trim_start_matches('.')
                .to_ascii_lowercase();
            format!(".{normalized}") == extension
        });
        if accepts_extension {
            output.push(path);
        }
    }
}

fn normalized_path_key(path: &Path) -> String {
    let resolved = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
    resolved
        .to_string_lossy()
        .replace('\\', "/")
        .trim_end_matches('/')
        .to_ascii_lowercase()
}

fn effective_rom_extensions(platform: &ugee_core::Platform) -> Vec<String> {
    let mut extensions = platform.accepted_extensions.clone();

    // Algumas distribuições GPBOX deixam .bin fora da lista do PSX mesmo
    // quando o usuário possui imagens BIN independentes. BIN acompanhado
    // por CUE/M3U continua sendo tratado como arquivo auxiliar abaixo.
    match normalize_match_text(&platform.id).as_str() {
        "psx" | "ps1" | "playstation1" | "ps2" | "playstation2" => {
            extensions.push(".bin".to_owned());
            extensions.push(".cue".to_owned());
            extensions.push(".m3u".to_owned());
        }
        _ => {}
    }

    let mut seen = std::collections::HashSet::new();
    extensions.retain(|extension| seen.insert(extension.trim().to_ascii_lowercase()));
    extensions
}

fn observed_file_extensions(
    directory: &Path,
    depth: usize,
    output: &mut std::collections::BTreeSet<String>,
) {
    if depth > 10 {
        return;
    }

    let Ok(entries) = fs::read_dir(directory) else {
        return;
    };

    for entry in entries.flatten() {
        if entry
            .file_type()
            .map(|kind| kind.is_symlink())
            .unwrap_or(true)
        {
            continue;
        }

        let path = entry.path();
        if path.is_dir() {
            let name = entry.file_name().to_string_lossy().to_ascii_lowercase();
            if !name.starts_with('.')
                && !matches!(
                    name.as_str(),
                    "media"
                        | "images"
                        | "videos"
                        | "manuals"
                        | "screenshots"
                        | "covers"
                        | "marquees"
                        | "fanart"
                )
            {
                observed_file_extensions(&path, depth + 1, output);
            }
        } else if path.is_file() {
            if let Some(extension) = path.extension().and_then(|value| value.to_str()) {
                output.insert(format!(".{}", extension.to_ascii_lowercase()));
            }
        }
    }
}

fn supported_rom_extension(path: &Path, accepted_extensions: &[String]) -> bool {
    let Some(extension) = path.extension().and_then(|value| value.to_str()) else {
        return false;
    };
    accepted_extensions.iter().any(|candidate| {
        candidate
            .trim()
            .trim_start_matches('.')
            .eq_ignore_ascii_case(extension)
    })
}

fn entry_path_candidates(
    raw_path: &str,
    rom_directory: &Path,
    gamelist_directory: &Path,
) -> Vec<PathBuf> {
    let raw = raw_path.trim().trim_matches('"').trim_matches('\'');
    if raw.is_empty() {
        return Vec::new();
    }

    let path = PathBuf::from(raw);
    if path.is_absolute() {
        return vec![path];
    }

    let relative = raw
        .strip_prefix("./")
        .or_else(|| raw.strip_prefix(".\\"))
        .unwrap_or(raw);
    let mut candidates = vec![
        rom_directory.join(relative),
        gamelist_directory.join(relative),
    ];
    if let Some(roms_root) = rom_directory.parent() {
        candidates.push(roms_root.join(relative));
    }
    if let Some(home) = home_directory() {
        if let Some(rest) = raw.strip_prefix("~/").or_else(|| raw.strip_prefix("~\\")) {
            candidates.push(home.join(rest));
        }
    }
    candidates
}

fn directory_contains_rom_file(directory: &Path, accepted_extensions: &[String]) -> bool {
    if !directory.is_dir() {
        return false;
    }
    let mut files = Vec::new();
    collect_rom_files(directory, accepted_extensions, 0, &mut files);
    !files.is_empty()
}

fn entry_exists_in_rom_directory(
    entry: &ugee_core::GameEntry,
    rom_directory: &Path,
    gamelist_directory: &Path,
    accepted_extensions: &[String],
    actual_rom_files: &[PathBuf],
    actual_rom_keys: &std::collections::HashSet<String>,
    actual_rom_names: &std::collections::HashSet<String>,
) -> bool {
    let candidates = entry_path_candidates(&entry.path, rom_directory, gamelist_directory);

    // Pastas de agrupamento só aparecem quando existem ROMs reais dentro delas.
    if entry.is_folder() {
        return candidates.iter().any(|candidate| {
            candidate.is_dir() && directory_contains_rom_file(candidate, accepted_extensions)
        });
    }

    // Algumas gamelists representam jogos multidisco por uma pasta. Também
    // confirmamos o conteúdo dessa pasta antes de exibir o título.
    if candidates.iter().any(|candidate| {
        candidate.is_dir() && directory_contains_rom_file(candidate, accepted_extensions)
    }) {
        return true;
    }

    if !supported_rom_extension(Path::new(&entry.path), accepted_extensions) {
        return false;
    }

    if candidates.iter().any(|candidate| {
        candidate.is_file() && actual_rom_keys.contains(&normalized_path_key(candidate))
    }) {
        return true;
    }

    // Gamelists antigas podem diferir apenas em maiúsculas/minúsculas ou
    // declarar o caminho relativo à raiz. A correspondência por nome só é
    // aceita depois de confirmar que o arquivo está fisicamente na pasta ROMs
    // desta plataforma (actual_rom_files é obtido por uma varredura real).
    let Some(file_name) = Path::new(&entry.path)
        .file_name()
        .and_then(|value| value.to_str())
    else {
        return false;
    };
    let key = file_name.to_ascii_lowercase();
    actual_rom_names.contains(&key)
        || actual_rom_files.iter().any(|candidate| {
            candidate
                .file_name()
                .and_then(|value| value.to_str())
                .is_some_and(|name| name.eq_ignore_ascii_case(file_name))
        })
}

/// Cria uma gamelist local de cache quando o usuário ainda não possui
/// gamelist.xml. As ROMs continuam na pasta original `UGEE\roms\<sistema>`;
/// somente o índice XML gerado fica no AppData do UGEE.
fn generate_gamelist_from_roms(
    app: &tauri::AppHandle,
    platform: &ugee_core::Platform,
    rom_directory: &Path,
) -> Option<String> {
    let mut files = Vec::new();
    let accepted_extensions = effective_rom_extensions(platform);
    collect_rom_files(rom_directory, &accepted_extensions, 0, &mut files);
    files.sort_by(|left, right| left.file_name().cmp(&right.file_name()));
    files.dedup();
    if files.is_empty() {
        return None;
    }

    let cache_directory = env::var_os("UGEE_USERDATA_DIR").map(PathBuf::from).or_else(|| app.path().app_data_dir().ok())?.join("generated-gamelists");
    fs::create_dir_all(&cache_directory).ok()?;
    let folder_name = rom_directory
        .file_name()
        .and_then(|value| value.to_str())
        .unwrap_or("roms");
    let file_name = format!(
        "{}-{}.xml",
        safe_file_component(&platform.id),
        safe_file_component(folder_name)
    );
    let output_path = cache_directory.join(file_name);

    let mut xml = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gameList>\n");
    for file in files {
        let path = file.to_string_lossy();
        let name = file
            .file_stem()
            .and_then(|value| value.to_str())
            .unwrap_or("Jogo");
        xml.push_str("  <game>\n    <path>");
        xml.push_str(&xml_escape(&path));
        xml.push_str("</path>\n    <name>");
        xml.push_str(&xml_escape(name));
        xml.push_str("</name>\n  </game>\n");
    }
    xml.push_str("</gameList>\n");
    fs::write(&output_path, xml).ok()?;
    Some(output_path.to_string_lossy().into_owned())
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

    let requested_root = normalize_root_directory(&entered_path);
    let resolved_root = if has_configuration_files(&requested_root) {
        Some(requested_root)
    } else {
        find_root_from_ancestor(&requested_root)
    };
    let root = resolved_root
        .ok_or_else(|| "A pasta selecionada não contém config\\es_systems.cfg e config\\es_settings.cfg, nem está dentro de uma instalação UGEE reconhecida.".to_owned())?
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
    read_image_data_url_limited(path, 12 * 1024 * 1024)
}

fn read_image_data_url_limited(path: &Path, maximum_bytes: u64) -> Option<String> {
    let mime = match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "webp" => "image/webp",
        "gif" => "image/gif",
        "bmp" => "image/bmp",
        _ => return None,
    };

    let metadata = fs::metadata(path).ok()?;
    if !metadata.is_file() || metadata.len() > maximum_bytes {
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
    let roms_directory = resolve_roms_directory(&app, &systems_path);
    let roms_directory_exists = roms_directory.as_deref().is_some_and(Path::is_dir);
    let core = open_core_with_state(&app, systems_path, settings_path)?;
    let last_selected_platform_key = core
        .state()
        .and_then(|store| store.state().last_selected_platform_key.clone());
    let overview = core.overview();
    let platform_catalog = core.platforms();

    // A plataforma só é ativada quando sua pasta correspondente existe em roms.
    // A gamelist é opcional para a detecção: pode ser adicionada posteriormente.
    let mut matches = platform_catalog
        .platforms
        .iter()
        .filter_map(|platform| {
            let rom_directory = roms_directory
                .as_deref()
                .and_then(|roms| find_platform_directory(platform, roms))?;
            let folder_name = rom_directory.file_name()?.to_string_lossy();
            let score = platform_directory_score(platform, &folder_name);
            Some((score, platform, rom_directory))
        })
        .collect::<Vec<_>>();

    // Uma pasta física representa um único sistema na biblioteca. Isso evita que
    // entradas repetidas no CFG apareçam duas vezes quando apontam para a mesma ROM.
    matches.sort_by(|left, right| {
        right
            .0
            .cmp(&left.0)
            .then_with(|| left.2.cmp(&right.2))
            .then_with(|| {
                left.1
                    .full_name
                    .to_lowercase()
                    .cmp(&right.1.full_name.to_lowercase())
            })
    });
    let mut used_rom_directories = std::collections::HashSet::new();
    let mut platforms = matches
        .into_iter()
        .filter_map(|(_, platform, rom_directory)| {
            let directory_key = rom_directory.to_string_lossy().to_lowercase();
            if !used_rom_directories.insert(directory_key) {
                return None;
            }

            let mut rom_files = Vec::new();
            let accepted_extensions = effective_rom_extensions(platform);
            collect_rom_files(&rom_directory, &accepted_extensions, 0, &mut rom_files);
            let rom_file_count = rom_files.len();
            let existing_gamelist = find_platform_gamelist(platform, roms_directory.as_deref()?);
            let (gamelist_path, gamelist_generated) = match existing_gamelist {
                Some(path) => (Some(path), false),
                None => (
                    generate_gamelist_from_roms(&app, platform, &rom_directory),
                    true,
                ),
            };
            let gamelist_generated = gamelist_generated && gamelist_path.is_some();
            Some(PlatformSummary {
                stable_key: platform.stable_key(),
                id: platform.id.clone(),
                name: platform.full_name.clone(),
                manufacturer: platform.manufacturer.clone(),
                hardware: platform.hardware.clone(),
                group: platform.group.clone(),
                theme_id: platform.theme_id.clone(),
                rom_path_template: platform.rom_path_template.clone(),
                rom_directory: rom_directory.to_string_lossy().into_owned(),
                gamelist_path,
                gamelist_generated,
                accepted_extensions: accepted_extensions.clone(),
                rom_file_count,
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
        })
        .collect::<Vec<_>>();

    // Ordem alfabética estável para a lista de sistemas ativados.
    platforms.sort_by(|left, right| {
        left.name
            .to_lowercase()
            .cmp(&right.name.to_lowercase())
            .then_with(|| left.id.to_lowercase().cmp(&right.id.to_lowercase()))
            .then_with(|| left.rom_directory.cmp(&right.rom_directory))
    });

    let active_platform_count = platforms.len();
    let unique_platform_ids = platforms
        .iter()
        .map(|platform| platform.id.to_ascii_lowercase())
        .collect::<std::collections::HashSet<_>>()
        .len();
    let distinct_emulators = platforms
        .iter()
        .flat_map(|platform| {
            platform
                .emulators
                .iter()
                .map(|emulator| emulator.id.to_ascii_lowercase())
        })
        .collect::<std::collections::HashSet<_>>()
        .len();
    let stats = overview.platform_stats;

    Ok(CatalogSummary {
        last_selected_platform_key,
        roms_directory: roms_directory.map(|path| path.to_string_lossy().into_owned()),
        roms_directory_exists,
        platform_count: active_platform_count,
        unique_platform_ids,
        emulator_bindings: platforms
            .iter()
            .map(|platform| platform.emulator_count)
            .sum(),
        distinct_emulators,
        core_bindings: platforms.iter().map(|platform| platform.core_count).sum(),
        distinct_cores: platforms
            .iter()
            .flat_map(|platform| {
                platform
                    .emulators
                    .iter()
                    .flat_map(|emulator| emulator.cores.iter())
            })
            .map(|core| core.to_ascii_lowercase())
            .collect::<std::collections::HashSet<_>>()
            .len(),
        platforms_without_emulators: platforms
            .iter()
            .filter(|platform| platform.emulators.is_empty())
            .count(),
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
async fn load_platform_games(
    app: tauri::AppHandle,
    systems_path: String,
    settings_path: String,
    platform_key: String,
    gamelist_path: String,
    rom_directory: String,
    search_text: Option<String>,
    favorites_only: Option<bool>,
    recent_only: Option<bool>,
    sort_mode: Option<String>,
    initial_letter: Option<String>,
    page: usize,
) -> Result<GameLibraryPage, String> {
    // Recalcula a pasta da plataforma a partir da raiz configurada em cada
    // abertura. O caminho do tema nunca é usado como origem de ROMs e um path
    // antigo salvo na interface não pode desviar a leitura para outro local.
    let detected_roms_root = resolve_roms_directory(&app, &systems_path);
    let core = open_core_with_state(&app, systems_path, settings_path)?;
    let platform = core
        .platforms()
        .platforms
        .iter()
        .find(|platform| platform.stable_key() == platform_key)
        .ok_or_else(|| format!("Plataforma não encontrada no catálogo: {platform_key}"))?;
    let supplied_rom_directory = PathBuf::from(&rom_directory);
    let rom_directory = detected_roms_root
        .as_deref()
        .and_then(|root| find_platform_directory(platform, root))
        .filter(|path| path.is_dir())
        .unwrap_or(supplied_rom_directory);
    if !rom_directory.is_dir() {
        return Err(format!(
            "Pasta de ROMs da plataforma não existe. Raiz ROMs procurada: {}. Pasta informada pela interface: {}",
            detected_roms_root
                .as_deref()
                .unwrap_or(Path::new("<não localizada>"))
                .display(),
            rom_directory.display()
        ));
    }

    // A pasta ROMs é a fonte de verdade. Primeiro varremos os arquivos físicos;
    // só depois escolhemos uma gamelist existente ou geramos um índice temporário.
    let accepted_extensions = effective_rom_extensions(platform);
    let mut actual_rom_files = Vec::new();
    collect_rom_files(
        &rom_directory,
        &accepted_extensions,
        0,
        &mut actual_rom_files,
    );
    actual_rom_files.sort_by(|left, right| {
        left.to_string_lossy()
            .to_lowercase()
            .cmp(&right.to_string_lossy().to_lowercase())
    });
    actual_rom_files.dedup();
    if actual_rom_files.is_empty() {
        let extensions = if accepted_extensions.is_empty() {
            "nenhuma extensão foi cadastrada em es_systems.cfg".to_owned()
        } else {
            accepted_extensions.join(" ")
        };
        let mut observed = std::collections::BTreeSet::new();
        observed_file_extensions(&rom_directory, 0, &mut observed);
        let observed = if observed.is_empty() {
            "nenhum arquivo com extensão foi encontrado".to_owned()
        } else {
            observed.into_iter().collect::<Vec<_>>().join(" ")
        };
        return Err(format!(
            "Nenhuma ROM compatível foi reconhecida em {} para {}. Extensões aceitas: {}. Extensões encontradas na pasta: {}. Verifique se os arquivos estão diretamente nessa pasta ou em subpastas e se a extensão está cadastrada em es_systems.cfg.",
            rom_directory.display(),
            platform.full_name,
            extensions,
            observed
        ));
    }

    let requested_gamelist = PathBuf::from(gamelist_path.trim());
    let local_gamelist = rom_directory.join("gamelist.xml");
    let mut effective_gamelist_path = if requested_gamelist.is_file() {
        requested_gamelist.to_string_lossy().into_owned()
    } else if local_gamelist.is_file() {
        local_gamelist.to_string_lossy().into_owned()
    } else {
        generate_gamelist_from_roms(&app, platform, &rom_directory).ok_or_else(|| {
            let extensions = if platform.accepted_extensions.is_empty() {
                "nenhuma extensão foi cadastrada em es_systems.cfg".to_owned()
            } else {
                platform.accepted_extensions.join(" ")
            };
            format!(
                "Nenhuma ROM compatível encontrada em {}. Extensões aceitas para {}: {}. Confira se os arquivos estão dentro da pasta desta plataforma.",
                rom_directory.display(), platform.full_name, extensions
            )
        })?
    };

    let mut catalog = match core.load_game_catalog(&platform_key, &effective_gamelist_path) {
        Ok(catalog) => catalog,
        Err(source_error) => {
            let generated_path = generate_gamelist_from_roms(&app, platform, &rom_directory)
                .ok_or_else(|| {
                format!(
                    "Não foi possível ler a gamelist {} ({source_error}) e não foi possível gerar um índice a partir das ROMs físicas em {}.",
                    effective_gamelist_path,
                    rom_directory.display()
                )
            })?;
            effective_gamelist_path = generated_path;
            core.load_game_catalog(&platform_key, &effective_gamelist_path)
                .map_err(|error| {
                    format!(
                        "Não foi possível abrir a gamelist de cache {}: {error}",
                        effective_gamelist_path
                    )
                })?
        }
    };
    let gamelist_directory = Path::new(&effective_gamelist_path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| rom_directory.clone());

    let actual_rom_keys = actual_rom_files
        .iter()
        .map(|path| normalized_path_key(path))
        .collect::<std::collections::HashSet<_>>();
    let actual_rom_names = actual_rom_files
        .iter()
        .filter_map(|path| {
            path.file_name()
                .and_then(|value| value.to_str())
                .map(str::to_ascii_lowercase)
        })
        .collect::<std::collections::HashSet<_>>();

    // Nunca exibimos títulos antigos apenas porque permanecem no XML: cada
    // entrada precisa corresponder a uma ROM ou pasta existente nesta plataforma.
    let mut original_indices = Vec::new();
    let mut verified_entries = Vec::new();
    for (original_index, entry) in catalog.entries.iter().cloned().enumerate() {
        if entry_exists_in_rom_directory(
            &entry,
            &rom_directory,
            &gamelist_directory,
            &accepted_extensions,
            &actual_rom_files,
            &actual_rom_keys,
            &actual_rom_names,
        ) {
            original_indices.push(original_index);
            verified_entries.push(entry);
        }
    }
    catalog.entries = verified_entries;

    // Se o XML está desatualizado (ou vazio), reconstrói o índice usando somente
    // os arquivos físicos encontrados. A ROM original nunca é movida ou copiada.
    if catalog.entries.is_empty() && !actual_rom_files.is_empty() {
        if let Some(generated_path) = generate_gamelist_from_roms(&app, platform, &rom_directory) {
            effective_gamelist_path = generated_path;
            catalog = core
                .load_game_catalog(&platform_key, &effective_gamelist_path)
                .map_err(|error| error.to_string())?;
            original_indices = (0..catalog.entries.len()).collect();
        }
    }

    // Preserve the physical-catalog count and original indices before filtering.
    let mut catalog_game_count = catalog.stats().games;
    let initial = initial_letter.as_deref().filter(|v| matches!(*v, "#" | "A" | "B" | "C" | "D" | "E" | "F" | "G" | "H" | "I" | "J" | "K" | "L" | "M" | "N" | "O" | "P" | "Q" | "R" | "S" | "T" | "U" | "V" | "W" | "X" | "Y" | "Z"));
    if let Some(letter) = initial {
        let mut entries = Vec::new();
        let mut indices = Vec::new();
        for (index, entry) in original_indices.iter().copied().zip(catalog.entries.iter()) {
            let name = entry.name.as_deref().filter(|name| !name.trim().is_empty())
                .unwrap_or_else(|| entry.path.rsplit(['/', '\\']).next().unwrap_or(&entry.path));
            let first = name.trim_start().chars().next().map(|ch| ch.to_ascii_uppercase());
            let matching = if letter == "#" {
                first.is_some_and(|ch| !ch.is_ascii_alphabetic())
            } else {
                first == letter.chars().next()
            };
            if matching { entries.push(entry.clone()); indices.push(index); }
        }
        catalog.entries = entries;
        original_indices = indices;
    }
    let (sort_by, sort_direction) = match sort_mode.as_deref() {
        Some("nameAsc") => (SortField::Name, SortDirection::Ascending),
        Some("nameDesc") => (SortField::Name, SortDirection::Descending),
        Some("pathAsc") => (SortField::Path, SortDirection::Ascending),
        Some("pathDesc") => (SortField::Path, SortDirection::Descending),
        _ => (SortField::Source, SortDirection::Ascending),
    };
    let query = GameQuery {
        text: search_text.filter(|value| !value.trim().is_empty()),
        page: page.max(1),
        page_size: 40,
        favorites_only: favorites_only.unwrap_or(false),
        recent_only: recent_only.unwrap_or(false),
        sort_by,
        sort_direction,
        ..GameQuery::default()
    };

    let mut result = core
        .query_games(&catalog, &platform_key, &query)
        .map_err(|error| error.to_string())?;

    // Se a gamelist existe, mas não produz nenhum item visível (por exemplo,
    // caminhos antigos, títulos marcados como ocultos ou índice incompleto),
    // reconstrói uma vez a lista a partir dos arquivos físicos. A consulta
    // continua respeitando pesquisa/filtros quando eles estiverem ativos.
    if result.total_entries == 0
        && !actual_rom_files.is_empty()
        && query.text.is_none()
        && initial.is_none()
        && !query.favorites_only
        && !query.recent_only
    {
        if let Some(generated_path) = generate_gamelist_from_roms(&app, platform, &rom_directory) {
            drop(result);
            effective_gamelist_path = generated_path;
            catalog = core
                .load_game_catalog(&platform_key, &effective_gamelist_path)
                .map_err(|error| {
                    format!("Não foi possível reconstruir o catálogo das ROMs: {error}")
                })?;
            original_indices = (0..catalog.entries.len()).collect();
            catalog_game_count = catalog.stats().games;
            result = core
                .query_games(&catalog, &platform_key, &query)
                .map_err(|error| error.to_string())?;
        }
    }

    let preview_video_indices = catalog.entries.iter().enumerate().filter(|(_, entry)| entry_kind(entry) == "game" && entry.media.video().is_some()).filter_map(|(i, _)| original_indices.get(i).copied()).collect();
    let entries = result
        .items
        .into_iter()
        .map(|item| {
            let filtered_index = item.original_index;
            let original_index = original_indices
                .get(filtered_index)
                .copied()
                .unwrap_or(filtered_index);
            let entry = item.entry;
            GameLibraryEntry {
                original_index,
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
        gamelist_path: effective_gamelist_path,
        catalog_game_count,
        preview_video_indices,
        page: result.page,
        page_size: result.page_size,
        total_entries: result.total_entries,
        total_pages: result.total_pages,
        entries,
    })
}

/// Carrega somente os letreiros necessários ao trecho visível do carrossel.
/// A leitura é limitada aos índices solicitados pela interface, evitando
/// carregar todas as imagens da gamelist de uma só vez.
#[tauri::command]
async fn load_game_carousel_assets(
    app: tauri::AppHandle,
    systems_path: String,
    settings_path: String,
    platform_key: String,
    gamelist_path: String,
    entry_indices: Vec<usize>,
    image_source: Option<String>,
) -> Result<Vec<GameCarouselAsset>, String> {
    let core = open_core_with_state(&app, systems_path, settings_path)?;
    let catalog = core
        .load_game_catalog(&platform_key, &gamelist_path)
        .map_err(|error| error.to_string())?;
    let base_directory = Path::new(&gamelist_path)
        .parent()
        .map(Path::to_path_buf)
        .unwrap_or_else(|| PathBuf::from("."));

    let mut assets = Vec::new();
    let mut unique_indices = std::collections::HashSet::new();
    for entry_index in entry_indices.into_iter().take(30) {
        if !unique_indices.insert(entry_index) {
            continue;
        }
        let Some(entry) = catalog.entries.get(entry_index).cloned() else {
            continue;
        };
        let mut selected_catalog = GameCatalog::new(catalog.platform_id.clone(), vec![entry]);
        selected_catalog.source_file = catalog.source_file.clone();
        let resolved = core
            .resolve_media_catalog(&selected_catalog, base_directory.clone(), home_directory())
            .map_err(|error| error.to_string())?;
        let selected = resolved.entries.first();
        let preferred: Vec<&str> = match image_source.as_deref().unwrap_or("marquee") {
            "image" | "cover" => vec!["image", "screenshot", "thumbnail", "titleshot", "marquee"],
            "thumbnail" => vec!["thumbnail", "titleshot", "image", "screenshot", "marquee"],
            "text" => Vec::new(),
            _ => vec!["marquee", "image", "thumbnail", "titleshot", "screenshot"],
        };
        let selected_asset = preferred.iter().find_map(|kind| {
            selected.and_then(|resolved_entry| {
                resolved_entry.assets.iter().find(|asset| {
                    asset.media_type == *kind
                        && format!("{:?}", asset.resolved.availability).eq_ignore_ascii_case("file")
                })
            })
        });
        let image_data_url = selected_asset.and_then(|asset| {
            read_image_data_url_limited(Path::new(&asset.resolved.resolved_path), 2 * 1024 * 1024)
        });
        assets.push(GameCarouselAsset {
            original_index: entry_index,
            image_data_url,
            media_type: selected_asset.map(|asset| asset.media_type.clone()),
        });
    }
    Ok(assets)
}

/// Devolve metadados e uma prévia da entrada selecionada.
/// O caminho de mídia é relido da gamelist e resolvido por ugee-media.
#[tauri::command]
async fn load_game_details(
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

    let screenshot_data_url = ["screenshot", "titleshot", "mix"]
        .iter()
        .find_map(|media_type| {
            media_assets
                .iter()
                .find(|asset| asset.media_type == *media_type && asset.availability == "file")
                .and_then(|asset| read_image_data_url(Path::new(&asset.resolved_path)))
        });

    let fanart_data_url = media_assets
        .iter()
        .find(|asset| asset.media_type == "fanart" && asset.availability == "file")
        .and_then(|asset| read_image_data_url(Path::new(&asset.resolved_path)));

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
        screenshot_data_url,
        fanart_data_url,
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
    let mut matching_profiles = core
        .input_profiles_for_platform(&platform_key, &catalog)
        .map_err(|error| error.to_string())?;
    // Perfis limitados explicitamente à plataforma têm prioridade sobre o perfil global.
    matching_profiles.sort_by_key(|profile| profile.platform_ids.is_empty());

    let profiles = matching_profiles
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

// Resolve files directly; never invoke the legacy EmulationStation launcher.
fn prepare_retroarch(core: &UgeeCore, platform_id: &str, platform_key: &str, game_path: &str, emulator_id: &str, core_id: Option<&str>, root: Option<&Path>, gamelist: &str) -> Result<PreparedLaunch, String> {
    let root = root.ok_or_else(|| "Raiz UGEE não encontrada.".to_owned())?;
    let platform = core.platforms().platforms.iter().find(|p| p.stable_key() == platform_key).ok_or_else(|| "Plataforma não encontrada.".to_owned())?;
    let rom_dir = find_platform_directory(platform, &root.join("roms")).ok_or_else(|| "Pasta de ROMs não encontrada.".to_owned())?;
    let list_dir = Path::new(gamelist).parent().unwrap_or(&rom_dir);
    let rom = entry_path_candidates(game_path, &rom_dir, list_dir).into_iter().find(|p| p.is_file()).ok_or_else(|| format!("ROM não encontrada: {game_path}"))?;
    let program = [root.join("RetroArch"), root.join("emuladores/RetroArch"), root.join("emuladores/retroarch")].into_iter().map(|p| p.join("retroarch.exe")).find(|p| p.is_file()).ok_or_else(|| "RetroArch não encontrado. Instale em RetroArch/ ou emuladores/RetroArch/.".to_owned())?;
    let core_name = core_id.ok_or_else(|| "Selecione um core Libretro.".to_owned())?;
    if !core_name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') || core_name.is_empty() { return Err("Nome de core inválido.".to_owned()); }
    let stem = core_name.strip_suffix("_libretro").unwrap_or(core_name);
    let stem = stem.to_ascii_lowercase();
    let filename = format!("{stem}_libretro.dll");
    let candidates = [
        program.parent().unwrap_or(root).join("cores").join(&filename),
        root.join("emuladores").join(platform_id).join(&filename),
    ];
    let dll = candidates.into_iter().find(|candidate| candidate.is_file())
        .ok_or_else(|| format!("Core RetroArch não instalado: {filename}"))?;
    Ok(PreparedLaunch { platform_id: platform_id.to_owned(), game_path: game_path.to_owned(), emulator_id: emulator_id.to_owned(), core_id: Some(core_name.to_owned()), program: program.to_string_lossy().into_owned(), args: vec!["-L".into(), dll.to_string_lossy().into_owned(), rom.to_string_lossy().into_owned()] })
}

fn prepare_base_launch(core: &UgeeCore, key: &LaunchKey, root: Option<&Path>) -> Result<(PreparedLaunch, Option<String>), String> {
    let catalog = core.load_game_catalog(&key.platform_key, &key.gamelist_path).map_err(|error| error.to_string())?;
    let game_name = catalog.entries.get(key.entry_index).and_then(|entry| entry.name.clone());
    let selection = LaunchSelection::new(key.emulator_id.clone(), key.core_id.clone());
    let plan = core.plan_launch(&catalog, &key.platform_key, key.entry_index, &selection).map_err(|error| error.to_string())?;
    let prepared = prepare_retroarch(core, &plan.platform_id, &key.platform_key, &plan.game_path, &plan.emulator_id, plan.core_id.as_deref(), root, &key.gamelist_path)?;
    Ok((prepared, game_name))
}

#[tauri::command]
async fn prime_game_launch(
    app: tauri::AppHandle, systems_path: String, settings_path: String,
    platform_key: String, gamelist_path: String, entry_index: usize,
    emulator_id: String, core_id: Option<String>,
) -> Result<bool, String> {
    let key = LaunchKey { systems_path, settings_path, platform_key, gamelist_path, entry_index, emulator_id, core_id };
    tauri::async_runtime::spawn_blocking(move || {
        let preload = app.state::<LaunchPreload>();
        if preload.busy.swap(true, Ordering::AcqRel) { return Ok(false); }
        let _guard = PrimeGuard(&preload.busy);
        let epoch = preload.epoch.load(Ordering::Acquire);
        let cancelled = || preload.epoch.load(Ordering::Acquire) != epoch;
        let Some(mut stamps) = launch_preload::stamps(&[&key.systems_path, &key.settings_path, &key.gamelist_path]) else { return Ok(false); };
        let root = root_from_systems_path(&key.systems_path);
        let core = UgeeCore::open(CorePaths::new(key.systems_path.clone(), key.settings_path.clone())).map_err(|e| e.to_string())?;
        let (prepared, game_name) = prepare_base_launch(&core, &key, root.as_deref())?;
        let Some(core_path) = prepared.args.get(1) else { return Ok(false); };
        let Some(rom_path) = prepared.args.get(2) else { return Ok(false); };
        let (program, core_path, rom_path) = (prepared.program.clone(), core_path.clone(), rom_path.clone());
        let Some(binary_stamps) = launch_preload::stamps(&[&program, &core_path, &rom_path]) else { return Ok(false); };
        stamps.extend(binary_stamps);
        if cancelled() || !stamps.iter().all(launch_preload::FileStamp::unchanged) { return Ok(false); }
        {
            let mut cached = preload.cached.lock().map_err(|_| "Cache de inicialização indisponível.".to_owned())?;
            if cancelled() { return Ok(false); }
            *cached = Some(PrimedLaunch { key, prepared, game_name, stamps });
        }
        const MIB: u64 = 1024 * 1024;
        launch_preload::warm_files(&[(&program, 16*MIB), (&core_path, 24*MIB), (&rom_path, 24*MIB)], cancelled);
        Ok(true)
    }).await.map_err(|e| e.to_string())?
}

#[tauri::command]
async fn prepare_game_execution(
    app: tauri::AppHandle,
    systems_path: String,
    settings_path: String,
    platform_key: String,
    gamelist_path: String,
    entry_index: usize,
    emulator_id: String,
    core_id: Option<String>,
    runtime_bindings: BTreeMap<String, String>,
    visual_profile: String,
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
    let _ = runtime_bindings;
    let prepared = prepare_retroarch(&core, &plan.platform_id, &platform_key, &plan.game_path, &plan.emulator_id, plan.core_id.as_deref(), root.as_deref(), &gamelist_path)?;
    let prepared = atari2600::resolve_launch(prepared, root.as_deref())?;
    remaster::apply_graphics_profile(prepared, root.as_deref(), &visual_profile)
}

/// Restore the already-existing library, never create a second window.
fn restore_library_window(app: &tauri::AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        if let Err(error) = window.show() {
            eprintln!("UGEE: não foi possível restaurar a janela: {error}");
        }
        let _ = window.set_focus();
    }
}

/// The native monitor survives WebView visibility changes and polls the real
/// child session. Only the current foreground session may restore the window.
fn watch_game_session(app: tauri::AppHandle, session_id: SessionId, age_log: Option<PathBuf>) {
    drop(tauri::async_runtime::spawn_blocking(move || {
        loop {
            std::thread::sleep(Duration::from_millis(250));
            let running = {
                let state = app.state::<Mutex<DesktopRuntime>>();
                match state.lock() {
                    Ok(mut runtime) => {
                        if runtime.foreground_session != Some(session_id) {
                            return;
                        }
                        if let Some(core) = runtime.session_core.as_mut() {
                            match core.poll_session(session_id) {
                                Ok(snapshot) => snapshot.state.is_running(),
                                Err(error) => {
                                    eprintln!("UGEE: consulta da sessão falhou: {error}");
                                    core.get_session(session_id)
                                        .is_ok_and(|snapshot| snapshot.state.is_running())
                                }
                            }
                        } else {
                            false
                        }
                    }
                    Err(_) => false,
                }
            };
            if !running {
                break;
            }
        }
        let age_confirmed = age_log.as_ref().map(|log| graphics_runtime::age_shader_loaded(log));
        let ui_app = app.clone();
        let result = app.run_on_main_thread(move || {
            // Keep the guard until the native window has been restored.
            let state = ui_app.state::<Mutex<DesktopRuntime>>();
            if let Ok(mut runtime) = state.lock() {
                if runtime.foreground_session != Some(session_id) {
                    return;
                }
                restore_library_window(&ui_app);
                runtime.foreground_session = None;
            } else {
                restore_library_window(&ui_app);
            }
            let _ = ui_app.emit("ugee-game-finished", session_id.0);
            if let Some(confirmed) = age_confirmed {
                let _ = ui_app.emit("ugee-age-status", confirmed);
            }
        });
        if let Err(error) = result {
            eprintln!("UGEE: erro ao retornar à biblioteca: {error}");
        }
    }));
}

#[tauri::command]
async fn start_game_session(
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
    visual_profile: String,
) -> Result<SessionStartResult, String> {
    let launch_started = std::time::Instant::now();
    let key = LaunchKey { systems_path: systems_path.clone(), settings_path: settings_path.clone(), platform_key: platform_key.clone(), gamelist_path, entry_index, emulator_id, core_id };
    let primed = app.state::<LaunchPreload>().take(&key);
    let requested_paths = (PathBuf::from(&systems_path), PathBuf::from(&settings_path));
    let config_stamp = launch_preload::stamps(&[&systems_path, &settings_path]);
    let mut runtime = desktop_runtime
        .lock()
        .map_err(|_| "O gerenciador de sessões do UGEE está indisponível.".to_owned())?;

    // Enforce single execution even if two IPC requests arrive simultaneously.
    if runtime.foreground_session.is_some() {
        return Err("Já existe um jogo em execução.".to_owned());
    }
    if let Some(core) = runtime.session_core.as_mut() {
        core.poll_all_sessions().map_err(|error| error.to_string())?;
        if core.has_active_sessions() {
            return Err("Já existe um jogo em execução.".to_owned());
        }
    }
    let needs_new_core =
        runtime.session_core.is_none() || runtime.session_config.as_ref() != Some(&requested_paths) || runtime.session_config_stamp != config_stamp;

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
        runtime.session_config_stamp = config_stamp;
    }

    let root = root_from_systems_path(&systems_path);
    let core = runtime
        .session_core
        .as_mut()
        .ok_or_else(|| "O núcleo de sessões não foi inicializado.".to_owned())?;

    let preloaded = primed.is_some();
    let (prepared, game_name) = if let Some(primed) = primed {
        (primed.prepared, primed.game_name)
    } else {
        prepare_base_launch(core, &key, root.as_deref())?
    };
    let _ = runtime_bindings;
    let base_prepared = atari2600::resolve_launch(prepared, root.as_deref())?;
    if base_prepared.program.trim().is_empty() {
        return Err("O executável do emulador está vazio.".to_owned());
    }
    let mut options = ExecutionOptions::default();
    options.working_directory = Path::new(&base_prepared.program).parent().map(Path::to_path_buf);

    let wants_age = visual_profile.trim().eq_ignore_ascii_case("evolution");
    let wants_presentation = matches!(visual_profile.trim().to_ascii_lowercase().as_str(), "aprimorado_hd" | "crt_classic");
    let wants_enhancement = wants_age || wants_presentation;
    let can_cpu = wants_age && graphics_runtime::cpu_supported(&base_prepared.args);
    let force_cpu = env::var("UGEE_AGE_BACKEND").is_ok_and(|v| v.eq_ignore_ascii_case("cpu"));
    let profiles: Vec<&str> = if wants_age {
        let mut modes = Vec::new();
        if !force_cpu || !can_cpu { modes.push("evolution"); }
        if can_cpu { modes.push("evolution_cpu"); }
        modes.push("original");
        modes
    } else if wants_presentation {
        let mut modes = vec![visual_profile.as_str()];
        if graphics_runtime::cpu_supported(&base_prepared.args) {
            modes.push(if visual_profile.trim().eq_ignore_ascii_case("aprimorado_hd") {
                "aprimorado_hd_gl"
            } else { "crt_classic_gl" });
        }
        modes.push("original");
        modes
    } else { vec![visual_profile.as_str()] };

    let window = app.get_webview_window("main")
        .ok_or_else(|| "Janela principal do UGEE indisponível.".to_owned())?;
    let mut hidden = false;
    let mut reasons = Vec::new();
    let mut chosen = None;
    // One controlled attempt per backend: GPU, then software-frame filter,
    // then the original game. Never run two RetroArch processes concurrently.
    let mut attempted_gl = false;
    for mode in profiles {
        let gl_retry = matches!(mode, "aprimorado_hd_gl" | "crt_classic_gl");
        if gl_retry && attempted_gl { continue; }
        let prepared = match remaster::apply_graphics_profile(base_prepared.clone(), root.as_deref(), mode) {
            Ok(value) => value,
            Err(error) if wants_enhancement && mode != "original" => {
                reasons.push(error);
                continue;
            }
            Err(error) => {
                if hidden { restore_library_window(&app); }
                return Err(error);
            }
        };
        if wants_presentation && prepared.args.iter().any(|arg| arg.starts_with("--set-shader=") && arg.ends_with(".glslp")) {
            attempted_gl = true;
        }
        let enhanced = wants_enhancement && mode != "original";
        let age_log = if enhanced {
            prepared.args.iter().find_map(|arg| arg.strip_prefix("--log-file="))
                .map(PathBuf::from).filter(|path| {
                    match std::fs::remove_file(path) {
                        Ok(()) => true,
                        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
                    }
                })
        } else { None };
        if !hidden {
            window.hide().map_err(|error| format!("Não foi possível ocultar a biblioteca: {error}"))?;
            hidden = true;
        }
        let prepared_ms = launch_started.elapsed().as_millis();
        let mut session = match core.start_session(&prepared, &options) {
            Ok(value) => value,
            Err(error) if enhanced => {
                reasons.push(format!("Falha ao iniciar {mode}: {error}"));
                continue;
            }
            Err(error) => {
                restore_library_window(&app);
                return Err(format!("O Windows não conseguiu iniciar o emulador: {error}"));
            }
        };
        eprintln!("UGEE launch: preload={preloaded} backend={mode} prepare_ms={prepared_ms} spawn_ms={}", launch_started.elapsed().as_millis());
        // Check only the initial startup. A legitimate dark game screen or a
        // normal exit is not grounds to terminate a running emulation session.
        if enhanced {
            if let Some(path) = age_log.as_ref() {
                let started = std::time::Instant::now();
                let mut retry_backend = false;
                loop {
                    let log = graphics_runtime::inspect_log(path);
                    let polled = match core.poll_session(session.id) {
                        Ok(value) => value,
                        Err(error) => { reasons.push(format!("Não foi possível consultar a inicialização gráfica: {error}")); break; }
                    };
                    session = polled;
                    let clean_exit = matches!(session.state, ProcessState::Exited { code: Some(0) } | ProcessState::Terminated { .. });
                    let elapsed = started.elapsed().as_millis() as u64;
                    let decision = if wants_presentation {
                        graphics_runtime::presentation_startup_decision(log, session.state.is_running(), clean_exit, elapsed)
                    } else {
                        graphics_runtime::startup_decision(log, session.state.is_running(), clean_exit,
                            mode == "evolution_cpu", elapsed, !can_cpu)
                    };
                    match decision {
                        graphics_runtime::StartupDecision::Wait => std::thread::sleep(Duration::from_millis(100)),
                        graphics_runtime::StartupDecision::Continue => break,
                        graphics_runtime::StartupDecision::Retry => {
                            if session.state.is_running() {
                                match core.terminate_session(session.id) {
                                    Ok(stopped) if !stopped.state.is_running() => session = stopped,
                                    _ => {
                                        reasons.push("UGEE: não foi possível finalizar o emulador para tentar outro backend. Feche o RetroArch normalmente.".into());
                                        break;
                                    }
                                }
                            }
                            reasons.push(format!("UGEE: inicialização {mode} incompatível ou sem confirmação gráfica."));
                            let _ = core.forget_session(session.id);
                            retry_backend = true;
                            break;
                        }
                    }
                }
                // An explicit retry must not reuse a completed session. If the
                // user quit normally, return that session without auto-relaunch.
                if retry_backend { continue; }
            }
        }
        let backend_warning = if wants_enhancement && mode == "original" {
            Some(format!("Perfil {visual_profile} indisponível nesta configuração; o jogo foi iniciado em Original. {}", reasons.join(" ")))
        } else if gl_retry {
            Some(format!("Perfil {visual_profile} iniciado com OpenGL de compatibilidade. {}", reasons.join(" ")))
        } else if mode == "evolution_cpu" {
            Some("AGE em execução pela CPU (GPU não utilizada).".to_owned())
        } else if !reasons.is_empty() {
            Some(reasons.join(" "))
        } else { None };
        if let Some(warning) = &backend_warning {
            eprintln!("UGEE gráficos: {warning}");
        }
        chosen = Some((prepared, session, if wants_age { age_log } else { None }, backend_warning));
        break;
    }
    let Some((prepared, session, age_log, backend_warning)) = chosen else {
        if hidden { restore_library_window(&app); }
        return Err(format!("Não foi possível iniciar o jogo: {}", reasons.join(" ")));
    };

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

    let persistence_warning = match (backend_warning, persistence_warning) {
        (Some(first), Some(second)) => Some(format!("{first} {second}")),
        (first, second) => first.or(second),
    };
    let session_id = session.id;
    runtime.foreground_session = Some(session_id);
    drop(runtime);
    watch_game_session(app, session_id, age_log);
    Ok(SessionStartResult {
        session,
        persistence_warning,
    })
}

#[tauri::command]
async fn list_game_sessions(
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
async fn terminate_game_session(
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
async fn forget_game_session(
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

    fn sample_game_entry(path: &str) -> ugee_core::GameEntry {
        ugee_core::GameEntry {
            kind: ugee_core::GameEntryKind::Game,
            path: path.to_owned(),
            name: Some("Teste".to_owned()),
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
        }
    }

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
    fn resolves_roms_from_root_when_systems_cfg_is_in_config_subfolder() {
        let root = env::temp_dir().join(format!(
            "ugee-rom-root-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let config = root.join("config");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(root.join("roms").join("psx")).unwrap();
        fs::write(config.join("es_systems.cfg"), "<systemList/>").unwrap();
        fs::write(config.join("es_settings.cfg"), "<config/>").unwrap();

        let systems_path = config.join("es_systems.cfg").to_string_lossy().into_owned();
        assert_eq!(
            root_from_systems_path(&systems_path).as_deref(),
            Some(root.as_path())
        );

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn resolves_installation_root_when_cfg_was_selected_from_theme_subfolder() {
        let root = env::temp_dir().join(format!(
            "ugee-theme-root-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let config = root.join("config");
        let theme_config = root
            .join("desktop")
            .join("public")
            .join("themes")
            .join("gameparts")
            .join("config");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(&theme_config).unwrap();
        fs::create_dir_all(root.join("roms").join("psx")).unwrap();
        fs::write(config.join("es_systems.cfg"), "<systemList/>").unwrap();
        fs::write(config.join("es_settings.cfg"), "<config/>").unwrap();
        fs::write(theme_config.join("es_systems.cfg"), "<systemList/>").unwrap();

        let systems_path = theme_config
            .join("es_systems.cfg")
            .to_string_lossy()
            .into_owned();
        assert_eq!(
            root_from_systems_path(&systems_path).as_deref(),
            Some(root.as_path())
        );

        fs::remove_dir_all(root).unwrap();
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
    fn finds_root_roms_directory_when_cfg_is_selected_from_theme_subfolder() {
        let root = env::temp_dir().join(format!(
            "ugee-theme-roms-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let config = root.join("config");
        let theme_config = root
            .join("desktop")
            .join("public")
            .join("themes")
            .join("gameparts")
            .join("config");
        fs::create_dir_all(&config).unwrap();
        fs::create_dir_all(&theme_config).unwrap();
        let expected_roms = root.join("roms");
        fs::create_dir_all(expected_roms.join("psx")).unwrap();
        fs::write(config.join("es_systems.cfg"), "<systemList/>").unwrap();
        fs::write(config.join("es_settings.cfg"), "<config/>").unwrap();
        fs::write(theme_config.join("theme.xml"), "<theme/>").unwrap();

        let systems_path = theme_config
            .join("theme.xml")
            .to_string_lossy()
            .into_owned();
        assert_eq!(
            find_existing_roms_directory_from_systems_path(&systems_path).as_deref(),
            Some(expected_roms.as_path())
        );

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
    fn activates_platform_folder_even_without_gamelist() {
        let root = env::temp_dir().join(format!(
            "ugee-platform-folder-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let platform_dir = root.join("psx");
        fs::create_dir_all(&platform_dir).unwrap();

        let found = find_platform_directory(&sample_platform(), &root);
        assert_eq!(found.as_deref(), Some(platform_dir.as_path()));
        assert!(find_platform_gamelist(&sample_platform(), &root).is_none());

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn recognizes_ps1_folder_as_psx_rom_directory() {
        let platform = sample_platform();
        assert!(platform_directory_score(&platform, "ps1") > 0);
        assert!(platform_directory_score(&platform, "PlayStation 1 Games") > 0);
    }

    #[test]
    fn gamelist_title_is_hidden_when_rom_file_does_not_exist() {
        let root = env::temp_dir().join(format!(
            "ugee-rom-verification-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Present.chd"), b"rom").unwrap();

        let platform = sample_platform();
        let mut files = Vec::new();
        collect_rom_files(&root, &platform.accepted_extensions, 0, &mut files);
        let keys = files.iter().map(|path| normalized_path_key(path)).collect();
        let names = files
            .iter()
            .filter_map(|path| {
                path.file_name()
                    .and_then(|value| value.to_str())
                    .map(str::to_ascii_lowercase)
            })
            .collect();

        let missing = sample_game_entry("./Missing.chd");
        let present = sample_game_entry("./Present.chd");
        assert!(!entry_exists_in_rom_directory(
            &missing,
            &root,
            &root,
            &platform.accepted_extensions,
            &files,
            &keys,
            &names
        ));
        assert!(entry_exists_in_rom_directory(
            &present,
            &root,
            &root,
            &platform.accepted_extensions,
            &files,
            &keys,
            &names
        ));

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn detects_standalone_psx_bin_rom_without_cue() {
        let root = env::temp_dir().join(format!(
            "ugee-psx-bin-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Game Without Cue.BIN"), b"rom").unwrap();
        let platform = sample_platform();
        let accepted = effective_rom_extensions(&platform);
        let mut files = Vec::new();
        collect_rom_files(&root, &accepted, 0, &mut files);
        assert_eq!(files.len(), 1);
        assert_eq!(
            files[0].file_name().unwrap().to_string_lossy(),
            "Game Without Cue.BIN"
        );
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn psx_bin_is_only_hidden_when_cue_companion_exists() {
        let root = env::temp_dir().join(format!(
            "ugee-psx-bin-companion-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(&root).unwrap();
        fs::write(root.join("Disc.bin"), b"data").unwrap();
        fs::write(root.join("Disc.cue"), b"cue").unwrap();
        let platform = sample_platform();
        let accepted = effective_rom_extensions(&platform);
        let mut files = Vec::new();
        collect_rom_files(&root, &accepted, 0, &mut files);
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].extension().unwrap().to_string_lossy(), "cue");
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn scans_rom_files_without_requiring_gamelist_xml() {
        let root = env::temp_dir().join(format!(
            "ugee-rom-scan-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        fs::create_dir_all(root.join("nested")).unwrap();
        fs::write(root.join("Game One.CHD"), b"rom").unwrap();
        fs::write(root.join("nested").join("Game Two.PBP"), b"rom").unwrap();
        fs::write(root.join("cover.png"), b"not a rom").unwrap();

        let platform = sample_platform();
        let mut files = Vec::new();
        collect_rom_files(&root, &platform.accepted_extensions, 0, &mut files);
        assert_eq!(files.len(), 2);

        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn xml_escapes_rom_paths_and_names() {
        assert_eq!(xml_escape("A&B <game>"), "A&amp;B &lt;game&gt;");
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
        .manage(LaunchPreload::default())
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
            load_game_carousel_assets,
            load_game_details,
            build_launch_preview,
            load_input_profiles,
            remaster::start_evolution_remaster,
            remaster::get_evolution_remaster_status,
            remaster::activate_evolution_remaster,
            load_user_state,
            remember_platform_selection,
            toggle_game_favorite,
            prepare_game_execution,
            prime_game_launch,
            start_game_session,
            list_game_sessions,
            terminate_game_session,
            forget_game_session
        ])
        .run(tauri::generate_context!())
        .expect("não foi possível iniciar o aplicativo UGEE");
}
