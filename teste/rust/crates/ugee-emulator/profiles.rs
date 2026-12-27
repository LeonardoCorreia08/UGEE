use ugee_domain::{CoreBinding, EmulatorBinding, Platform};
use ugee_emulator::{EmulatorProfile, EmulatorProfileCatalog, EmulatorProfileError};

fn platform() -> Platform {
    Platform {
        id: "saturn".into(),
        full_name: "Sega Saturn".into(),
        manufacturer: Some("Sega".into()),
        release: None,
        hardware: Some("console".into()),
        rom_path_template: "~/roms/saturn".into(),
        accepted_extensions: vec![".cue".into()],
        launch_command_template: r#"emulator "%ROM%""#.into(),
        emulators: vec![
            EmulatorBinding {
                id: "libretro".into(),
                command_template: None,
                cores: vec![CoreBinding {
                    id: "mednafen_saturn".into(),
                }],
            },
            EmulatorBinding {
                id: "standalone".into(),
                command_template: Some(r#"saturn.exe "%ROM%""#.into()),
                cores: vec![],
            },
        ],
        platform_aliases: vec![],
        theme_id: "saturn".into(),
        group: None,
    }
}

fn catalog() -> EmulatorProfileCatalog {
    EmulatorProfileCatalog::new(vec![
        EmulatorProfile {
            id: "libretro".into(),
            display_name: "RetroArch".into(),
            command_template: Some(r#""%EMULATOR_HOME%\retroarch.exe" -L "%CORE%" "%ROM%""#.into()),
            supported_platforms: vec!["saturn".into()],
            supported_cores: vec!["mednafen_saturn".into()],
        },
        EmulatorProfile {
            id: "standalone".into(),
            display_name: "Emulador independente".into(),
            command_template: None,
            supported_platforms: vec![],
            supported_cores: vec![],
        },
    ])
}

#[test]
fn resolves_profile_and_rejects_unsupported_core() {
    let profiles = catalog();
    let resolved = profiles
        .resolve_for_platform(&platform(), "libretro", Some("mednafen_saturn"))
        .unwrap();
    assert_eq!(resolved.display_name, "RetroArch");

    let error = profiles
        .resolve_for_platform(&platform(), "libretro", Some("unknown"))
        .unwrap_err();
    assert!(matches!(
        error,
        EmulatorProfileError::CoreNotBoundToEmulator { .. }
    ));
}

#[test]
fn rejects_emulator_not_associated_with_platform() {
    let error = catalog()
        .resolve_for_platform(&platform(), "unknown", None)
        .unwrap_err();
    assert!(matches!(
        error,
        EmulatorProfileError::EmulatorNotBoundToPlatform { .. }
    ));
}

#[test]
fn rejects_profile_platform_restriction() {
    let mut profiles = catalog();
    profiles.profiles[0].supported_platforms = vec!["ps2".into()];
    let error = profiles
        .resolve_for_platform(&platform(), "libretro", Some("mednafen_saturn"))
        .unwrap_err();
    assert!(matches!(
        error,
        EmulatorProfileError::PlatformNotSupported { .. }
    ));
}

#[test]
fn rejects_duplicate_profile_ids_case_insensitively() {
    let mut profiles = catalog();
    let duplicate = profiles.profiles[0].clone();
    profiles.profiles.push(duplicate);
    assert!(matches!(
        profiles.validate(),
        Err(EmulatorProfileError::DuplicateProfileId { .. })
    ));
}

#[test]
fn requires_a_core_only_when_the_platform_binding_declares_cores() {
    let error = catalog()
        .resolve_for_platform(&platform(), "libretro", None)
        .unwrap_err();
    assert!(matches!(error, EmulatorProfileError::CoreRequired { .. }));
    assert!(
        catalog()
            .resolve_for_platform(&platform(), "standalone", None)
            .is_ok()
    );
}

#[test]
fn loads_the_sample_profile_catalog() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../teste/fixtures/ugee-emulator/emulators.sample.json");
    let profiles = EmulatorProfileCatalog::load_json(path).unwrap();
    assert_eq!(profiles.profiles().len(), 2);
}
