use crate::{
    LaunchPlanError,
    template::{extract_placeholders, rom_basename_without_extension, rom_extension},
    BindingKind, TemplateBinding,
};
use serde::{Deserialize, Serialize};
use ugee_domain::{EmulatorBinding, GameEntry, Platform};

/// Escolha explícita do emulador e, quando aplicável, do núcleo.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LaunchSelection {
    pub emulator_id: String,
    pub core_id: Option<String>,
}

impl LaunchSelection {
    pub fn new(emulator_id: impl Into<String>, core_id: Option<String>) -> Self {
        Self {
            emulator_id: emulator_id.into(),
            core_id,
        }
    }
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CommandTemplateSource {
    Platform,
    EmulatorOverride,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum LaunchPlanReadiness {
    BindingsResolved,
    RequiresRuntimeBindings,
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum LaunchWarning {
    RomExtensionNotDeclared { extension: String },
    RuntimePlaceholderRequired { placeholder: String },
}

/// Plano descritivo de execução.
///
/// O plano não inicia processos, não interpreta o template como shell e não
/// monta uma linha de comando executável. Ele registra as escolhas validadas
/// e os valores disponíveis para a próxima camada.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct LaunchPlan {
    pub platform_id: String,
    pub platform_key: String,
    pub game_path: String,
    pub game_name: Option<String>,
    pub emulator_id: String,
    pub core_id: Option<String>,
    pub command_template: String,
    pub command_template_source: CommandTemplateSource,
    pub bindings: Vec<TemplateBinding>,
    pub readiness: LaunchPlanReadiness,
    pub warnings: Vec<LaunchWarning>,
}

/// Cria um plano de execução sem iniciar o emulador.
///
/// A função valida a associação plataforma/emulador/núcleo, exige uma entrada
/// do tipo jogo e seleciona o template específico do emulador quando existe.
/// Placeholders conhecidos são associados a valores; variáveis de ambiente e
/// placeholders desconhecidos ficam pendentes para uma etapa posterior.
pub fn build_launch_plan(
    platform: &Platform,
    game: &GameEntry,
    selection: &LaunchSelection,
) -> Result<LaunchPlan, LaunchPlanError> {
    if !game.is_game() {
        return Err(LaunchPlanError::FolderCannotBeLaunched {
            path: game.path.clone(),
        });
    }

    let emulator = platform
        .emulators
        .iter()
        .find(|item| item.id == selection.emulator_id)
        .ok_or_else(|| LaunchPlanError::EmulatorNotFound {
            platform_id: platform.id.clone(),
            emulator_id: selection.emulator_id.clone(),
        })?;

    validate_core(emulator, selection.core_id.as_deref())?;

    let (command_template, command_template_source) =
        match emulator.command_template.as_deref() {
            Some(template) => (template, CommandTemplateSource::EmulatorOverride),
            None => (
                platform.launch_command_template.as_str(),
                CommandTemplateSource::Platform,
            ),
        };

    if command_template.trim().is_empty() {
        return Err(LaunchPlanError::EmptyCommandTemplate);
    }

    let mut bindings = Vec::new();
    let mut warnings = Vec::new();

    for token in extract_placeholders(command_template) {
        let (value, kind) = resolve_binding(
            &token,
            platform,
            emulator,
            game,
            selection,
        );

        if value.is_none() {
            warnings.push(LaunchWarning::RuntimePlaceholderRequired {
                placeholder: format!("%{token}%"),
            });
        }

        bindings.push(TemplateBinding {
            placeholder: format!("%{token}%"),
            value,
            kind,
        });
    }

    if let Some(extension) = rom_extension(&game.path) {
        if !platform.accepted_extensions.is_empty()
            && !platform.accepts_extension(&extension)
        {
            warnings.push(LaunchWarning::RomExtensionNotDeclared { extension });
        }
    }

    let requires_runtime_bindings = bindings.iter().any(|binding| binding.value.is_none());
    let readiness = if requires_runtime_bindings {
        LaunchPlanReadiness::RequiresRuntimeBindings
    } else {
        LaunchPlanReadiness::BindingsResolved
    };

    Ok(LaunchPlan {
        platform_id: platform.id.clone(),
        platform_key: platform.stable_key(),
        game_path: game.path.clone(),
        game_name: game.name.clone(),
        emulator_id: emulator.id.clone(),
        core_id: selection.core_id.clone(),
        command_template: command_template.to_owned(),
        command_template_source,
        bindings,
        readiness,
        warnings,
    })
}

fn validate_core(
    emulator: &EmulatorBinding,
    selected_core: Option<&str>,
) -> Result<(), LaunchPlanError> {
    if emulator.cores.is_empty() {
        if let Some(core_id) = selected_core {
            return Err(LaunchPlanError::CoreUnexpected {
                emulator_id: emulator.id.clone(),
                core_id: core_id.to_owned(),
            });
        }
        return Ok(());
    }

    let Some(core_id) = selected_core else {
        return Err(LaunchPlanError::CoreRequired {
            emulator_id: emulator.id.clone(),
        });
    };

    if !emulator.cores.iter().any(|core| core.id == core_id) {
        return Err(LaunchPlanError::CoreNotSupported {
            emulator_id: emulator.id.clone(),
            core_id: core_id.to_owned(),
        });
    }

    Ok(())
}

fn resolve_binding(
    token: &str,
    platform: &Platform,
    emulator: &EmulatorBinding,
    game: &GameEntry,
    selection: &LaunchSelection,
) -> (Option<String>, BindingKind) {
    match token {
        "SYSTEM" => (Some(platform.id.clone()), BindingKind::PlatformId),
        "EMULATOR" => (Some(emulator.id.clone()), BindingKind::EmulatorId),
        "CORE" => (selection.core_id.clone(), BindingKind::CoreId),
        "ROM" => (Some(game.path.clone()), BindingKind::RomPath),
        "BASENAME" => (
            Some(rom_basename_without_extension(&game.path)),
            BindingKind::RomBasename,
        ),
        _ => (None, BindingKind::Runtime),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ugee_domain::{
        CoreBinding, GameEntry, GameEntryKind, GameMedia, Platform,
    };
    use std::collections::BTreeMap;

    fn sample_platform() -> Platform {
        Platform {
            id: "saturn".to_owned(),
            full_name: "Sega Saturn".to_owned(),
            manufacturer: Some("Sega".to_owned()),
            release: None,
            hardware: Some("console".to_owned()),
            rom_path_template: "~/roms/saturn".to_owned(),
            accepted_extensions: vec![".cue".to_owned(), ".chd".to_owned()],
            launch_command_template:
                r#"%HOME%\emulatorLauncher.exe -system %SYSTEM% -emulator %EMULATOR% -core %CORE% -rom "%ROM%" -name "%BASENAME%""#
                    .to_owned(),
            emulators: vec![
                EmulatorBinding {
                    id: "libretro".to_owned(),
                    command_template: None,
                    cores: vec![
                        CoreBinding { id: "mednafen_saturn".to_owned() },
                        CoreBinding { id: "yabause".to_owned() },
                    ],
                },
                EmulatorBinding {
                    id: "standalone".to_owned(),
                    command_template: Some(r#"saturn.exe "%ROM%""#.to_owned()),
                    cores: vec![],
                },
            ],
            platform_aliases: vec!["sega_saturn".to_owned()],
            theme_id: "saturn".to_owned(),
            group: Some("console".to_owned()),
        }
    }

    fn sample_game() -> GameEntry {
        GameEntry {
            kind: GameEntryKind::Game,
            path: r"D:\ROMs\Panzer Dragoon Saga.cue".to_owned(),
            name: Some("Panzer Dragoon Saga".to_owned()),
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
            media: GameMedia::default(),
            extra_metadata: BTreeMap::new(),
        }
    }

    fn selection(emulator: &str, core: Option<&str>) -> LaunchSelection {
        LaunchSelection::new(emulator, core.map(str::to_owned))
    }

    #[test]
    fn builds_plan_and_resolves_known_placeholders_without_running_command() {
        let platform = sample_platform();
        let game = sample_game();

        let plan = build_launch_plan(
            &platform,
            &game,
            &selection("libretro", Some("mednafen_saturn")),
        )
        .unwrap();

        assert_eq!(plan.platform_id, "saturn");
        assert_eq!(plan.game_name.as_deref(), Some("Panzer Dragoon Saga"));
        assert_eq!(plan.command_template_source, CommandTemplateSource::Platform);
        assert_eq!(plan.readiness, LaunchPlanReadiness::RequiresRuntimeBindings);
        assert!(plan.bindings.iter().any(|item| {
            item.placeholder == "%SYSTEM%" && item.value.as_deref() == Some("saturn")
        }));
        assert!(plan.bindings.iter().any(|item| {
            item.placeholder == "%ROM%"
                && item.value.as_deref() == Some(r"D:\ROMs\Panzer Dragoon Saga.cue")
        }));
        assert!(plan.bindings.iter().any(|item| {
            item.placeholder == "%HOME%" && item.value.is_none()
        }));
        assert!(plan.bindings.iter().any(|item| {
            item.placeholder == "%BASENAME%"
                && item.value.as_deref() == Some("Panzer Dragoon Saga")
        }));
        assert!(!plan.command_template.contains("Panzer Dragoon Saga"));
    }

    #[test]
    fn uses_emulator_specific_command_when_present() {
        let platform = sample_platform();
        let game = sample_game();

        let plan = build_launch_plan(
            &platform,
            &game,
            &selection("standalone", None),
        )
        .unwrap();

        assert_eq!(
            plan.command_template_source,
            CommandTemplateSource::EmulatorOverride
        );
        assert_eq!(plan.command_template, r#"saturn.exe "%ROM%""#);
    }

    #[test]
    fn rejects_folder_entries() {
        let platform = sample_platform();
        let mut game = sample_game();
        game.kind = GameEntryKind::Folder;

        let error = build_launch_plan(
            &platform,
            &game,
            &selection("libretro", Some("mednafen_saturn")),
        )
        .unwrap_err();

        assert!(matches!(error, LaunchPlanError::FolderCannotBeLaunched { .. }));
    }

    #[test]
    fn requires_a_core_when_emulator_declares_cores() {
        let platform = sample_platform();
        let game = sample_game();

        let error = build_launch_plan(
            &platform,
            &game,
            &selection("libretro", None),
        )
        .unwrap_err();

        assert_eq!(
            error,
            LaunchPlanError::CoreRequired {
                emulator_id: "libretro".to_owned()
            }
        );
    }

    #[test]
    fn rejects_core_not_associated_with_selected_emulator() {
        let platform = sample_platform();
        let game = sample_game();

        let error = build_launch_plan(
            &platform,
            &game,
            &selection("libretro", Some("unknown")),
        )
        .unwrap_err();

        assert_eq!(
            error,
            LaunchPlanError::CoreNotSupported {
                emulator_id: "libretro".to_owned(),
                core_id: "unknown".to_owned()
            }
        );
    }

    #[test]
    fn rejects_core_when_emulator_does_not_declare_any() {
        let platform = sample_platform();
        let game = sample_game();

        let error = build_launch_plan(
            &platform,
            &game,
            &selection("standalone", Some("mednafen_saturn")),
        )
        .unwrap_err();

        assert_eq!(
            error,
            LaunchPlanError::CoreUnexpected {
                emulator_id: "standalone".to_owned(),
                core_id: "mednafen_saturn".to_owned()
            }
        );
    }

    #[test]
    fn warns_when_rom_extension_is_not_declared() {
        let platform = sample_platform();
        let mut game = sample_game();
        game.path = r"D:\ROMs\game.iso".to_owned();

        let plan = build_launch_plan(
            &platform,
            &game,
            &selection("standalone", None),
        )
        .unwrap();

        assert!(plan.warnings.iter().any(|warning| matches!(
            warning,
            LaunchWarning::RomExtensionNotDeclared { extension }
                if extension.eq_ignore_ascii_case(".iso")
        )));
    }

    #[test]
    fn fails_when_the_effective_command_template_is_empty() {
        let mut platform = sample_platform();
        platform.launch_command_template = "   ".to_owned();
        let game = sample_game();

        let error = build_launch_plan(
            &platform,
            &game,
            &selection("libretro", Some("mednafen_saturn")),
        )
        .unwrap_err();

        assert_eq!(error, LaunchPlanError::EmptyCommandTemplate);
    }
}
