use base64::{engine::general_purpose::STANDARD as BASE64, Engine as _};
use serde::Serialize;
use std::{
    fs,
    path::{Path, PathBuf},
};
use ugee_core::{CorePaths, GameCatalog, GameQuery, UgeeCore};

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct AppInfo {
    name: &'static str,
    version: &'static str,
    engine: &'static str,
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
    accepted_extensions: Vec<String>,
    emulator_count: usize,
    core_count: usize,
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
    media_assets: Vec<MediaAssetSummary>,
    image_data_url: Option<String>,
}

fn open_core(systems_path: String, settings_path: String) -> Result<UgeeCore, String> {
    UgeeCore::open(CorePaths::new(systems_path, settings_path))
        .map_err(|error| error.to_string())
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
    systems_path: String,
    settings_path: String,
) -> Result<CatalogSummary, String> {
    let core = open_core(systems_path, settings_path)?;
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
            accepted_extensions: platform.accepted_extensions.clone(),
            emulator_count: platform.emulators.len(),
            core_count: platform.emulators.iter().map(|emulator| emulator.cores.len()).sum(),
        })
        .collect();

    let stats = overview.platform_stats;

    Ok(CatalogSummary {
        platform_count: stats.platform_count,
        unique_platform_ids: stats.unique_platform_ids,
        emulator_bindings: stats.emulator_bindings,
        distinct_emulators: stats.distinct_emulators,
        core_bindings: stats.core_bindings,
        distinct_cores: stats.distinct_cores,
        platforms_without_emulators: stats.platforms_without_emulators,
        duplicate_ids: stats.duplicate_ids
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
    systems_path: String,
    settings_path: String,
    platform_key: String,
    gamelist_path: String,
    search_text: Option<String>,
    page: usize,
) -> Result<GameLibraryPage, String> {
    let core = open_core(systems_path, settings_path)?;
    let catalog = core
        .load_game_catalog(&platform_key, &gamelist_path)
        .map_err(|error| error.to_string())?;

    let query = GameQuery {
        text: search_text.filter(|value| !value.trim().is_empty()),
        page: page.max(1),
        page_size: 40,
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
    systems_path: String,
    settings_path: String,
    platform_key: String,
    gamelist_path: String,
    entry_index: usize,
) -> Result<GameDetailsSummary, String> {
    let core = open_core(systems_path, settings_path)?;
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
        "image", "thumbnail", "fanart", "marquee", "screenshot",
        "titleshot", "mix", "cartridge", "boxback",
    ];

    let image_data_url = preferred_types.iter().find_map(|preferred_type| {
        media_assets
            .iter()
            .find(|asset| asset.media_type == *preferred_type && asset.availability == "file")
            .and_then(|asset| read_image_data_url(Path::new(&asset.resolved_path)))
    });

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
        media_assets,
        image_data_url,
    })
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .invoke_handler(tauri::generate_handler![
            app_info,
            load_platform_catalog,
            load_platform_games,
            load_game_details
        ])
        .run(tauri::generate_context!())
        .expect("não foi possível iniciar o aplicativo UGEE");
}
