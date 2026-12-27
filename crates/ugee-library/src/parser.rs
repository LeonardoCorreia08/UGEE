use crate::GamelistImportError;
use roxmltree::{Document, Node};
use std::{fs, path::Path};
use ugee_domain::{GameCatalog, GameEntry, GameEntryKind, GameMedia};

const MEDIA_TAGS: &[&str] = &[
    "image",
    "thumbnail",
    "video",
    "marquee",
    "fanart",
    "manual",
    "map",
    "titleshot",
    "cartridge",
    "boxback",
    "wheel",
    "magazine",
    // Extensões encontradas em forks e temas de frontend.
    "mix",
    "bezel",
    "screenshot",
];

const KNOWN_METADATA_TAGS: &[&str] = &[
    "path",
    "name",
    "desc",
    "rating",
    "releasedate",
    "developer",
    "publisher",
    "genre",
    "players",
    "favorite",
    "playcount",
    "lastplayed",
    "hidden",
    "kidgame",
    "hash",
];

pub fn parse_gamelist_from_file(
    path: impl AsRef<Path>,
    platform_id: impl Into<String>,
) -> Result<GameCatalog, GamelistImportError> {
    let path = path.as_ref();
    let xml = fs::read_to_string(path)?;
    let mut catalog = parse_gamelist_from_str(&xml, platform_id)?;
    catalog.source_file = Some(path.to_string_lossy().into_owned());
    Ok(catalog)
}

pub fn parse_gamelist_from_str(
    xml: &str,
    platform_id: impl Into<String>,
) -> Result<GameCatalog, GamelistImportError> {
    let document = Document::parse(xml)?;
    let root = document.root_element();

    if !root.has_tag_name("gameList") {
        return Err(GamelistImportError::UnexpectedRoot {
            actual: root.tag_name().name().to_owned(),
        });
    }

    let mut entries = Vec::new();

    for (entry_index, node) in root
        .children()
        .filter(|node| {
            node.is_element() && (node.has_tag_name("game") || node.has_tag_name("folder"))
        })
        .enumerate()
    {
        entries.push(parse_entry(node, entry_index + 1)?);
    }

    Ok(GameCatalog::new(platform_id, entries))
}

fn parse_entry(node: Node<'_, '_>, entry_index: usize) -> Result<GameEntry, GamelistImportError> {
    let entry_kind = if node.has_tag_name("folder") {
        GameEntryKind::Folder
    } else {
        GameEntryKind::Game
    };
    let entry_kind_name = if entry_kind == GameEntryKind::Folder {
        "folder"
    } else {
        "game"
    };

    let path = child_text(node, "path").ok_or_else(|| GamelistImportError::MissingPath {
        entry_index,
        entry_kind: entry_kind_name.to_owned(),
    })?;

    let favorite = optional_bool(node, "favorite", entry_index)?;
    let hidden = optional_bool(node, "hidden", entry_index)?;
    let kid_game = optional_bool(node, "kidgame", entry_index)?;

    let mut media = GameMedia::default();
    let mut extra_metadata = std::collections::BTreeMap::<String, Vec<String>>::new();

    for child in node.children().filter(|child| child.is_element()) {
        let key = child.tag_name().name();
        let Some(value) = child
            .text()
            .map(str::trim)
            .filter(|value| !value.is_empty())
        else {
            continue;
        };

        if MEDIA_TAGS.contains(&key) {
            media.references.insert(key.to_owned(), value.to_owned());
        } else if !KNOWN_METADATA_TAGS.contains(&key) {
            extra_metadata
                .entry(key.to_owned())
                .or_default()
                .push(value.to_owned());
        }
    }

    Ok(GameEntry {
        kind: entry_kind,
        path,
        name: child_text(node, "name"),
        description: child_text(node, "desc"),
        rating: child_text(node, "rating"),
        release_date: child_text(node, "releasedate"),
        developer: child_text(node, "developer"),
        publisher: child_text(node, "publisher"),
        genre: child_text(node, "genre"),
        players: child_text(node, "players"),
        favorite,
        play_count: child_text(node, "playcount"),
        last_played: child_text(node, "lastplayed"),
        hidden,
        kid_game,
        hash: child_text(node, "hash"),
        media,
        extra_metadata,
    })
}

fn optional_bool(
    node: Node<'_, '_>,
    field: &str,
    entry_index: usize,
) -> Result<Option<bool>, GamelistImportError> {
    let Some(value) = child_text(node, field) else {
        return Ok(None);
    };

    let parsed = match value.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" => true,
        "false" | "0" | "no" => false,
        _ => {
            return Err(GamelistImportError::InvalidBoolean {
                entry_index,
                field: field.to_owned(),
                value,
            });
        }
    };

    Ok(Some(parsed))
}

fn child_text(node: Node<'_, '_>, field: &str) -> Option<String> {
    node.children()
        .find(|child| child.is_element() && child.has_tag_name(field))
        .and_then(|child| child.text())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::*;

    const FIXTURE: &str = include_str!("../../../teste/fixtures/ugee-library/gamelist.sample.xml");

    #[test]
    fn imports_games_folders_metadata_and_media() {
        let catalog = parse_gamelist_from_str(FIXTURE, "saturn").unwrap();
        let stats = catalog.stats();

        assert_eq!(stats.total_entries, 3);
        assert_eq!(stats.games, 2);
        assert_eq!(stats.folders, 1);
        assert_eq!(stats.games_with_image, 2);
        assert_eq!(stats.games_with_video, 2);
        assert_eq!(stats.games_with_marquee, 1);
        assert_eq!(stats.games_with_fanart, 1);

        let game = catalog.games().next().unwrap();
        assert_eq!(game.name.as_deref(), Some("Panzer Dragoon Saga"));
        assert_eq!(
            game.description.as_deref(),
            Some("Descrição com & e <texto> preservados.")
        );
        assert_eq!(game.media.video(), Some("./videos/panzer-dragoon-saga.mp4"));
        assert_eq!(
            game.media.marquee(),
            Some("./marquee/panzer-dragoon-saga.png")
        );
        assert_eq!(game.favorite, Some(true));
        assert_eq!(game.players.as_deref(), Some("1"));
    }

    #[test]
    fn preserves_relative_home_and_absolute_media_paths() {
        let catalog = parse_gamelist_from_str(FIXTURE, "saturn").unwrap();
        let entries = catalog.entries.iter().collect::<Vec<_>>();

        assert_eq!(
            entries[0].media.image(),
            Some("./images/panzer-dragoon-saga.png")
        );
        assert_eq!(
            entries[1].media.image(),
            Some("~/Emulation/media/saturn/sonic-r.png")
        );
        assert_eq!(
            entries[1].media.video(),
            Some("D:/GPBOX/videos/sonic-r.mp4")
        );
    }

    #[test]
    fn preserves_unknown_metadata_for_forward_compatibility() {
        let catalog = parse_gamelist_from_str(FIXTURE, "saturn").unwrap();
        let game = catalog.games().next().unwrap();

        assert_eq!(
            game.extra_metadata.get("genreid").unwrap(),
            &vec!["42".to_owned()]
        );
        assert_eq!(
            game.extra_metadata.get("region").unwrap(),
            &vec!["Europe".to_owned()]
        );
    }

    #[test]
    fn preserves_duplicate_rom_paths_instead_of_overwriting() {
        let xml = r#"
            <gameList>
                <game><path>./same.cue</path><name>First</name></game>
                <game><path>./same.cue</path><name>Second</name></game>
            </gameList>
        "#;
        let catalog = parse_gamelist_from_str(xml, "saturn").unwrap();

        assert_eq!(catalog.entries.len(), 2);
        assert_eq!(
            catalog.stats().duplicate_paths,
            vec!["./same.cue".to_owned()]
        );
    }

    #[test]
    fn rejects_entry_without_path() {
        let error = parse_gamelist_from_str(
            "<gameList><game><name>Sem caminho</name></game></gameList>",
            "saturn",
        )
        .unwrap_err();

        assert!(error.to_string().contains("<path>"));
    }

    #[test]
    fn rejects_invalid_boolean_without_silently_coercing_it() {
        let error = parse_gamelist_from_str(
            r#"<gameList><game><path>./x.rom</path><favorite>maybe</favorite></game></gameList>"#,
            "saturn",
        )
        .unwrap_err();

        assert!(error.to_string().contains("favorite"));
    }

    #[test]
    fn rejects_unexpected_root() {
        let error = parse_gamelist_from_str("<games/>", "saturn").unwrap_err();
        assert!(error.to_string().contains("<gameList>"));
    }
}
