use crate::PlatformImportError;
use roxmltree::{Document, Node};
use std::{fs, path::Path};
use ugee_domain::{CoreBinding, EmulatorBinding, Platform, PlatformCatalog};

pub fn parse_platforms_from_file(
    path: impl AsRef<Path>,
) -> Result<PlatformCatalog, PlatformImportError> {
    let xml = fs::read_to_string(path)?;
    parse_platforms_from_str(&xml)
}

pub fn parse_platforms_from_str(xml: &str) -> Result<PlatformCatalog, PlatformImportError> {
    let document = Document::parse(xml)?;
    let root = document.root_element();

    if !root.has_tag_name("systemList") {
        return Err(PlatformImportError::UnexpectedRoot {
            actual: root.tag_name().name().to_owned(),
        });
    }

    let mut platforms = Vec::new();

    for (system_index, system_node) in root
        .children()
        .filter(|node| node.is_element() && node.has_tag_name("system"))
        .enumerate()
    {
        platforms.push(parse_platform(system_node, system_index + 1)?);
    }

    Ok(PlatformCatalog::new(platforms))
}

fn parse_platform(
    node: Node<'_, '_>,
    system_index: usize,
) -> Result<Platform, PlatformImportError> {
    let id = required_text(node, "name", system_index)?;
    let rom_path_template = required_text(node, "path", system_index)?;
    let extension_text = required_text(node, "extension", system_index)?;
    let launch_command_template = required_text(node, "command", system_index)?;
    let theme_id = required_text(node, "theme", system_index)?;

    let full_name = child_text(node, "fullname").unwrap_or_else(|| id.clone());
    let manufacturer = optional_text(node, "manufacturer");
    let release =
        optional_text(node, "release").filter(|value| !value.eq_ignore_ascii_case("none"));
    let hardware = optional_text(node, "hardware");
    let group = optional_text(node, "group");

    let accepted_extensions = extension_text
        .split_whitespace()
        .map(str::to_owned)
        .collect::<Vec<_>>();

    let platform_aliases = child_text(node, "platform")
        .map(|value| {
            value
                .split(',')
                .map(str::trim)
                .filter(|part| !part.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();

    let emulators = parse_emulators(node, system_index)?;

    Ok(Platform {
        id,
        full_name,
        manufacturer,
        release,
        hardware,
        rom_path_template,
        accepted_extensions,
        launch_command_template,
        emulators,
        platform_aliases,
        theme_id,
        group,
    })
}

fn parse_emulators(
    system_node: Node<'_, '_>,
    system_index: usize,
) -> Result<Vec<EmulatorBinding>, PlatformImportError> {
    let Some(container) = child_element(system_node, "emulators") else {
        return Ok(Vec::new());
    };

    let mut emulators = Vec::new();

    for (emulator_index, emulator_node) in container
        .children()
        .filter(|node| node.is_element() && node.has_tag_name("emulator"))
        .enumerate()
    {
        let Some(id) = emulator_node
            .attribute("name")
            .map(str::trim)
            .filter(|v| !v.is_empty())
        else {
            return Err(PlatformImportError::MissingEmulatorName {
                system_index,
                emulator_index: emulator_index + 1,
            });
        };

        let command_template = emulator_node
            .attribute("command")
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .map(str::to_owned);

        let cores = child_element(emulator_node, "cores")
            .map(|core_container| {
                core_container
                    .children()
                    .filter(|node| node.is_element() && node.has_tag_name("core"))
                    .filter_map(|core_node| core_node.text())
                    .map(str::trim)
                    .filter(|value| !value.is_empty())
                    .map(|value| CoreBinding {
                        id: value.to_owned(),
                    })
                    .collect()
            })
            .unwrap_or_default();

        emulators.push(EmulatorBinding {
            id: id.to_owned(),
            command_template,
            cores,
        });
    }

    Ok(emulators)
}

fn required_text(
    node: Node<'_, '_>,
    field: &'static str,
    system_index: usize,
) -> Result<String, PlatformImportError> {
    child_text(node, field).ok_or(PlatformImportError::MissingRequiredField {
        system_index,
        field,
    })
}

fn optional_text(node: Node<'_, '_>, field: &str) -> Option<String> {
    child_text(node, field)
}

fn child_text(node: Node<'_, '_>, field: &str) -> Option<String> {
    child_element(node, field)
        .and_then(|child| child.text())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn child_element<'a, 'input>(node: Node<'a, 'input>, field: &str) -> Option<Node<'a, 'input>> {
    node.children()
        .find(|child| child.is_element() && child.has_tag_name(field))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GPBOX_SYSTEMS: &str =
        include_str!("../../../teste/fixtures/ugee-platforms/es_systems.cfg");

    #[test]
    fn imports_the_real_gpbox_platform_configuration() {
        let catalog = parse_platforms_from_str(GPBOX_SYSTEMS).expect("configuração GPBOX válida");
        let stats = catalog.stats();

        assert_eq!(stats.platform_count, 124);
        assert_eq!(stats.unique_platform_ids, 122);
        assert_eq!(stats.emulator_bindings, 166);
        assert_eq!(stats.distinct_emulators, 42);
        assert_eq!(stats.core_bindings, 288);
        assert_eq!(stats.distinct_cores, 143);
        assert_eq!(stats.platforms_without_emulators, 2);
        assert_eq!(stats.duplicate_ids.len(), 1);
        assert_eq!(stats.duplicate_ids[0].id, "msx2+");
        assert_eq!(stats.duplicate_ids[0].occurrences, 3);
    }

    #[test]
    fn imports_sega_saturn_without_expanding_templates() {
        let catalog = parse_platforms_from_str(GPBOX_SYSTEMS).unwrap();
        let saturn = catalog.find_all_by_id("saturn").next().unwrap();

        assert_eq!(saturn.full_name, "Sega Saturn");
        assert_eq!(saturn.rom_path_template, r"~\..\roms\saturn");
        assert!(saturn.launch_command_template.contains("%HOME%"));
        assert!(saturn.accepts_extension(".CUE"));
        assert!(saturn.accepts_extension(".chd"));
        assert_eq!(saturn.emulators.len(), 1);
        assert_eq!(saturn.emulators[0].id, "libretro");
        assert_eq!(saturn.emulators[0].cores.len(), 4);
    }

    #[test]
    fn imports_atari2600_rom_folder_extensions_and_stella_cores() {
        let catalog = parse_platforms_from_str(GPBOX_SYSTEMS).unwrap();
        let atari = catalog.find_all_by_id("atari2600").next().unwrap();

        assert_eq!(atari.full_name, "Atari 2600");
        assert_eq!(atari.rom_path_template, r"~\..\roms\atari2600");
        assert!(atari.accepts_extension(".a26"));
        assert!(atari.accepts_extension(".A26"));
        assert_eq!(atari.emulators.len(), 1);
        assert_eq!(atari.emulators[0].id, "libretro");
        let cores = atari.emulators[0]
            .cores
            .iter()
            .map(|core| core.id.as_str())
            .collect::<Vec<_>>();
        assert!(cores.contains(&"stella"));
        assert!(cores.contains(&"stella2014"));
    }

    #[test]
    fn preserves_multiple_ps2_emulator_choices() {
        let catalog = parse_platforms_from_str(GPBOX_SYSTEMS).unwrap();
        let ps2 = catalog.find_all_by_id("ps2").next().unwrap();

        assert_eq!(ps2.emulators.len(), 2);
        assert_eq!(ps2.emulators[0].id, "libretro");
        assert_eq!(ps2.emulators[1].id, "pcsx2");
    }

    #[test]
    fn does_not_collapse_duplicate_msx2_plus_entries() {
        let catalog = parse_platforms_from_str(GPBOX_SYSTEMS).unwrap();
        let matches = catalog.find_all_by_id("msx2+").collect::<Vec<_>>();

        assert_eq!(matches.len(), 3);
        assert_eq!(matches[0].rom_path_template, r"~\..\roms\msx2");
        assert_eq!(matches[1].rom_path_template, r"~\..\roms\msx");
        assert_eq!(matches[2].rom_path_template, r"~\..\roms\msx2+");
    }

    #[test]
    fn rejects_an_unexpected_root() {
        let error = parse_platforms_from_str("<systems/>").unwrap_err();
        assert!(error.to_string().contains("systemList"));
    }
}
