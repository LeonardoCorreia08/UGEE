use crate::{
    GameSettings, PlatformSettings, Setting, SettingKind, SettingValue, SettingsCatalog,
    SettingsImportError, secret::is_sensitive_setting,
};
use roxmltree::{Document, Node};
use std::{fs, path::Path};
use ugee_domain::PlatformCatalog;

pub fn parse_settings_from_file(
    path: impl AsRef<Path>,
    platforms: &PlatformCatalog,
) -> Result<SettingsCatalog, SettingsImportError> {
    let xml = fs::read_to_string(path)?;
    parse_settings_from_str(&xml, platforms)
}

pub fn parse_settings_from_str(
    xml: &str,
    platforms: &PlatformCatalog,
) -> Result<SettingsCatalog, SettingsImportError> {
    let document = Document::parse(xml)?;
    let root = document.root_element();

    if !root.has_tag_name("config") {
        return Err(SettingsImportError::UnexpectedRoot {
            actual: root.tag_name().name().to_owned(),
        });
    }

    let known_platforms = platforms
        .platforms
        .iter()
        .map(|platform| platform.id.as_str())
        .collect::<std::collections::HashSet<_>>();

    let mut catalog = SettingsCatalog::default();

    for (index, node) in root.children().filter(|node| node.is_element()).enumerate() {
        let entry_index = index + 1;
        let name = required_attribute(node, "name", entry_index)?;
        let raw_value = required_attribute(node, "value", entry_index)?;

        let (kind, value) = parse_value(node, name, raw_value, entry_index)?;

        if is_sensitive_setting(name) {
            catalog.redacted_secret_keys.push(name.to_owned());
        }

        let parsed = classify_setting(name, kind, value, &known_platforms);

        if let ParsedSetting::Game(platform_id, _, _) = &parsed {
            if !known_platforms
                .iter()
                .any(|known_id| *known_id == platform_id.as_str())
                && !catalog.unmatched_game_platform_ids.contains(platform_id)
            {
                catalog
                    .unmatched_game_platform_ids
                    .push(platform_id.clone());
            }
        }

        match parsed {
            ParsedSetting::Global(setting) => catalog.global.push(setting),
            ParsedSetting::Platform(platform_id, setting) => {
                push_platform_setting(&mut catalog.platforms, platform_id, setting);
            }
            ParsedSetting::Game(platform_id, rom_file, setting) => {
                push_game_setting(&mut catalog.games, platform_id, rom_file, setting);
            }
        }
    }

    Ok(catalog)
}

enum ParsedSetting {
    Global(Setting),
    Platform(String, Setting),
    Game(String, String, Setting),
}

fn classify_setting(
    full_name: &str,
    kind: SettingKind,
    value: SettingValue,
    known_platforms: &std::collections::HashSet<&str>,
) -> ParsedSetting {
    if let Some((platform_id, rom_file, property)) = parse_game_key(full_name) {
        // A game override remains a game override even if its platform is
        // missing from es_systems.cfg. The catalog reports that mismatch.
        let setting = Setting {
            key: property.to_owned(),
            kind,
            value,
        };
        return ParsedSetting::Game(platform_id.to_owned(), rom_file.to_owned(), setting);
    }

    if let Some((prefix, property)) = full_name.split_once('.') {
        if known_platforms.iter().any(|known_id| *known_id == prefix) && !property.is_empty() {
            let setting = Setting {
                key: property.to_owned(),
                kind,
                value,
            };
            return ParsedSetting::Platform(prefix.to_owned(), setting);
        }
    }

    ParsedSetting::Global(Setting {
        key: full_name.to_owned(),
        kind,
        value,
    })
}

/// Reconhece `system["arquivo.rom"].propriedade`.
/// Usa `rfind` para tolerar pontos e colchetes dentro do nome do arquivo.
fn parse_game_key(name: &str) -> Option<(&str, &str, &str)> {
    let open = name.find("[\"")?;
    let close = name.rfind("\"].")?;

    if close <= open + 2 {
        return None;
    }

    let platform_id = &name[..open];
    let rom_file = &name[open + 2..close];
    let property = &name[close + 3..];

    if platform_id.is_empty() || rom_file.is_empty() || property.is_empty() {
        return None;
    }

    Some((platform_id, rom_file, property))
}

fn parse_value(
    node: Node<'_, '_>,
    name: &str,
    raw_value: &str,
    entry_index: usize,
) -> Result<(SettingKind, SettingValue), SettingsImportError> {
    if is_sensitive_setting(name) {
        return Ok((
            SettingKind::Secret,
            SettingValue::RedactedSecret {
                configured: !raw_value.is_empty(),
            },
        ));
    }

    match node.tag_name().name() {
        "bool" => {
            let value = match raw_value.trim().to_ascii_lowercase().as_str() {
                "true" | "1" => true,
                "false" | "0" => false,
                _ => return Err(SettingsImportError::InvalidBoolean { entry_index }),
            };
            Ok((SettingKind::Boolean, SettingValue::Boolean(value)))
        }
        "int" => {
            let value = raw_value
                .trim()
                .parse::<i64>()
                .map_err(|_| SettingsImportError::InvalidInteger { entry_index })?;
            Ok((SettingKind::Integer, SettingValue::Integer(value)))
        }
        "string" => Ok((
            SettingKind::String,
            SettingValue::String(raw_value.to_owned()),
        )),
        other => Err(SettingsImportError::UnsupportedElement {
            entry_index,
            element: other.to_owned(),
        }),
    }
}

fn required_attribute<'a, 'input>(
    node: Node<'a, 'input>,
    attribute: &'static str,
    entry_index: usize,
) -> Result<&'a str, SettingsImportError> {
    node.attribute(attribute)
        .ok_or_else(|| SettingsImportError::MissingAttribute {
            entry_index,
            element: node.tag_name().name().to_owned(),
            attribute,
        })
}

fn push_platform_setting(
    groups: &mut Vec<PlatformSettings>,
    platform_id: String,
    setting: Setting,
) {
    if let Some(group) = groups
        .iter_mut()
        .find(|group| group.platform_id == platform_id)
    {
        group.settings.push(setting);
    } else {
        groups.push(PlatformSettings {
            platform_id,
            settings: vec![setting],
        });
    }
}

fn push_game_setting(
    groups: &mut Vec<GameSettings>,
    platform_id: String,
    rom_file: String,
    setting: Setting,
) {
    if let Some(group) = groups
        .iter_mut()
        .find(|group| group.platform_id == platform_id && group.rom_file == rom_file)
    {
        group.settings.push(setting);
    } else {
        groups.push(GameSettings {
            platform_id,
            rom_file,
            settings: vec![setting],
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ugee_platforms::parse_platforms_from_file;

    const SETTINGS: &str =
        include_str!("../../../teste/fixtures/ugee-config/es_settings.sanitized.cfg");

    fn platform_catalog() -> PlatformCatalog {
        parse_platforms_from_file(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../teste/fixtures/ugee-platforms/es_systems.cfg"
        ))
        .expect("fixture de sistemas válido")
    }

    #[test]
    fn imports_the_sanitized_real_gpbox_settings() {
        let platforms = platform_catalog();
        let settings = parse_settings_from_str(SETTINGS, &platforms).unwrap();
        let stats = settings.stats();

        assert_eq!(stats.global_settings, 73);
        assert_eq!(stats.platform_settings, 111);
        assert_eq!(stats.game_settings, 119);
        assert_eq!(stats.redacted_secrets, 2);
        assert_eq!(stats.unmatched_game_platform_ids, vec!["killer".to_owned()]);
        assert!(settings.platform("ps2").is_some());
        assert!(settings.game("ps2", "God of War (USA).iso").is_some());
        assert!(settings.game("killer", "kinst.zip").is_some());
    }

    #[test]
    fn redacts_scraper_credentials_from_serialized_json() {
        let platforms = platform_catalog();
        let settings = parse_settings_from_str(SETTINGS, &platforms).unwrap();
        let json = serde_json::to_string(&settings).unwrap();

        assert!(json.contains("ScreenScraperPass"));
        assert!(json.contains("ScreenScraperUser"));
        assert!(json.contains("redactedSecret"));
        assert!(!json.contains("REDACTED"));
    }

    #[test]
    fn keeps_global_platform_and_game_layers_separate() {
        let platforms = platform_catalog();
        let settings = parse_settings_from_str(SETTINGS, &platforms).unwrap();

        assert!(settings.global.iter().any(|item| item.key == "ThemeSet"));
        assert!(
            settings
                .platform("saturn")
                .unwrap()
                .settings
                .iter()
                .any(|item| item.key == "core")
        );
        assert!(
            settings
                .game("saturn", "Mr. Bones (USA) (Disc 1).chd")
                .unwrap()
                .settings
                .iter()
                .any(|item| item.key == "ratio")
        );
    }

    #[test]
    fn rejects_an_unexpected_root() {
        let error = parse_settings_from_str("<settings/>", &platform_catalog()).unwrap_err();
        assert!(error.to_string().contains("<config>"));
    }
}
