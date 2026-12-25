use ugee_domain::{GameCatalog, GameEntry, GameEntryKind};

/// Serializa o catálogo em XML no formato EmulationStation.
///
/// A serialização é determinística e escapa caracteres reservados. O catálogo
/// em memória não é alterado.
pub fn serialize_gamelist_xml(catalog: &GameCatalog) -> String {
    let mut output = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<gameList>\n");

    for entry in &catalog.entries {
        serialize_entry(&mut output, entry);
    }

    output.push_str("</gameList>\n");
    output
}

fn serialize_entry(output: &mut String, entry: &GameEntry) {
    let tag = match &entry.kind {
        GameEntryKind::Game => "game",
        GameEntryKind::Folder => "folder",
    };

    output.push_str("  <");
    output.push_str(tag);
    output.push_str(">\n");

    push_element(output, 4, "path", Some(entry.path.as_str()));
    push_element(output, 4, "name", entry.name.as_deref());
    push_element(output, 4, "desc", entry.description.as_deref());
    push_element(output, 4, "rating", entry.rating.as_deref());
    push_element(output, 4, "releasedate", entry.release_date.as_deref());
    push_element(output, 4, "developer", entry.developer.as_deref());
    push_element(output, 4, "publisher", entry.publisher.as_deref());
    push_element(output, 4, "genre", entry.genre.as_deref());
    push_element(output, 4, "players", entry.players.as_deref());

    let favorite = entry.favorite.map(bool_text);
    push_element(output, 4, "favorite", favorite.as_deref());
    push_element(output, 4, "playcount", entry.play_count.as_deref());
    push_element(output, 4, "lastplayed", entry.last_played.as_deref());

    let hidden = entry.hidden.map(bool_text);
    push_element(output, 4, "hidden", hidden.as_deref());
    let kid_game = entry.kid_game.map(bool_text);
    push_element(output, 4, "kidgame", kid_game.as_deref());
    push_element(output, 4, "hash", entry.hash.as_deref());

    // BTreeMap mantém a saída determinística. As chaves são verificadas antes
    // de serem usadas como nomes de elementos XML.
    for (media_tag, value) in &entry.media.references {
        if is_safe_xml_name(media_tag) && !is_reserved_tag(media_tag) {
            push_element(output, 4, media_tag, Some(value));
        }
    }

    for (extra_tag, values) in &entry.extra_metadata {
        if !is_safe_xml_name(extra_tag)
            || is_reserved_tag(extra_tag)
            || is_media_tag(extra_tag)
        {
            continue;
        }
        for value in values {
            push_element(output, 4, extra_tag, Some(value));
        }
    }

    output.push_str("  </");
    output.push_str(tag);
    output.push_str(">\n");
}

fn bool_text(value: bool) -> String {
    if value { "true" } else { "false" }.to_owned()
}

fn push_element(output: &mut String, indent: usize, tag: &str, value: Option<&str>) {
    let Some(value) = value else {
        return;
    };

    if value.is_empty() || !is_safe_xml_name(tag) {
        return;
    }

    output.push_str(&" ".repeat(indent));
    output.push('<');
    output.push_str(tag);
    output.push('>');
    output.push_str(&escape_xml_text(value));
    output.push_str("</");
    output.push_str(tag);
    output.push_str(">\n");
}

fn escape_xml_text(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());

    for character in value.chars() {
        match character {
            '&' => escaped.push_str("&amp;"),
            '<' => escaped.push_str("&lt;"),
            '>' => escaped.push_str("&gt;"),
            '"' => escaped.push_str("&quot;"),
            '\'' => escaped.push_str("&apos;"),
            '\r' => escaped.push_str("&#13;"),
            other => escaped.push(other),
        }
    }

    escaped
}

fn is_safe_xml_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };

    let valid_start = first == '_' || first == ':' || first.is_ascii_alphabetic();
    valid_start
        && chars.all(|character| {
            character == '_'
                || character == ':'
                || character == '-'
                || character == '.'
                || character.is_ascii_alphanumeric()
        })
}


fn is_media_tag(tag: &str) -> bool {
    matches!(
        tag,
        "image"
            | "thumbnail"
            | "video"
            | "marquee"
            | "fanart"
            | "manual"
            | "map"
            | "titleshot"
            | "cartridge"
            | "boxback"
            | "wheel"
            | "magazine"
            | "mix"
            | "bezel"
            | "screenshot"
    )
}

fn is_reserved_tag(tag: &str) -> bool {
    matches!(
        tag,
        "path"
            | "name"
            | "desc"
            | "rating"
            | "releasedate"
            | "developer"
            | "publisher"
            | "genre"
            | "players"
            | "favorite"
            | "playcount"
            | "lastplayed"
            | "hidden"
            | "kidgame"
            | "hash"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;
    use ugee_domain::GameMedia;
    use ugee_library::parse_gamelist_from_str;

    fn game(path: &str) -> GameEntry {
        GameEntry {
            kind: GameEntryKind::Game,
            path: path.to_owned(),
            name: Some("A & B <Game>".to_owned()),
            description: Some("Texto com \"aspas\" e 'apóstrofo'".to_owned()),
            rating: Some("0.8".to_owned()),
            release_date: None,
            developer: None,
            publisher: None,
            genre: Some("Action".to_owned()),
            players: Some("1".to_owned()),
            favorite: Some(true),
            play_count: Some("3".to_owned()),
            last_played: None,
            hidden: Some(false),
            kid_game: None,
            hash: None,
            media: GameMedia {
                references: BTreeMap::from([(
                    "image".to_owned(),
                    "./images/a&b.png".to_owned(),
                )]),
            },
            extra_metadata: BTreeMap::from([(
                "region".to_owned(),
                vec!["Europe & Japan".to_owned()],
            )]),
        }
    }

    #[test]
    fn serializes_valid_xml_and_round_trips_supported_metadata() {
        let catalog = GameCatalog::new("saturn", vec![game("./A & B.cue")]);
        let xml = serialize_gamelist_xml(&catalog);

        assert!(xml.contains("A &amp; B &lt;Game&gt;"));
        assert!(xml.contains("Texto com &quot;aspas&quot; e &apos;apóstrofo&apos;"));
        assert!(xml.contains("<image>./images/a&amp;b.png</image>"));
        assert!(xml.contains("<region>Europe &amp; Japan</region>"));

        let imported = parse_gamelist_from_str(&xml, "saturn").unwrap();
        assert_eq!(imported.entries[0].name, catalog.entries[0].name);
        assert_eq!(imported.entries[0].description, catalog.entries[0].description);
        assert_eq!(imported.entries[0].favorite, Some(true));
        assert_eq!(imported.entries[0].hidden, Some(false));
        assert_eq!(imported.entries[0].media.image(), Some("./images/a&b.png"));
        assert_eq!(
            imported.entries[0].extra_metadata.get("region").unwrap(),
            &vec!["Europe & Japan".to_owned()]
        );
    }

    #[test]
    fn serializes_folders_with_the_folder_element_name() {
        let mut folder = game("./Extras");
        folder.kind = GameEntryKind::Folder;
        let xml = serialize_gamelist_xml(&GameCatalog::new("saturn", vec![folder]));

        assert!(xml.contains("<folder>"));
        assert!(xml.contains("</folder>"));
        assert!(!xml.contains("<game>"));
    }

    #[test]
    fn ignores_invalid_or_reserved_extra_xml_names() {
        let mut entry = game("./game.cue");
        entry.extra_metadata.insert(
            "bad>tag".to_owned(),
            vec!["injection".to_owned()],
        );
        entry.extra_metadata.insert(
            "path".to_owned(),
            vec!["override.cue".to_owned()],
        );
        let xml = serialize_gamelist_xml(&GameCatalog::new("saturn", vec![entry]));

        assert!(!xml.contains("bad>tag"));
        assert_eq!(xml.matches("<path>").count(), 1);
    }
}
