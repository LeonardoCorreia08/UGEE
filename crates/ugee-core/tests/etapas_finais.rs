use std::path::PathBuf;
use ugee_core::{
    CorePaths, EmulatorProfileCatalog, InputProfileCatalog, LaunchSelection, UgeeCore,
};

fn crates_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .expect("diretório crates")
        .to_path_buf()
}

fn open_core() -> UgeeCore {
    let crates = crates_root();
    UgeeCore::open(CorePaths::new(
        crates.join("ugee-platforms/tests/fixtures/es_systems.cfg"),
        crates.join("ugee-config/tests/fixtures/es_settings.sanitized.cfg"),
    ))
    .unwrap()
}

fn saturn_key(core: &UgeeCore) -> String {
    core.platforms()
        .platforms
        .iter()
        .find(|platform| platform.id == "saturn")
        .expect("Saturn no catálogo")
        .stable_key()
}

#[test]
fn final_core_resolves_emulator_profile_and_builds_plan_without_starting_process() {
    let core = open_core();
    let crates = crates_root();
    let key = saturn_key(&core);
    let games = core
        .load_game_catalog(
            &key,
            crates.join("ugee-library/tests/fixtures/gamelist.sample.xml"),
        )
        .unwrap();
    let profiles = EmulatorProfileCatalog::load_json(
        crates.join("ugee-emulator/tests/fixtures/emulators.sample.json"),
    )
    .unwrap();

    let plan = core
        .plan_launch_with_profile(
            &games,
            &key,
            0,
            &profiles,
            &LaunchSelection::new("libretro", Some("mednafen_saturn".to_owned())),
        )
        .unwrap();

    assert_eq!(plan.emulator_id, "libretro");
    assert_eq!(
        plan.command_template_source,
        ugee_launch::CommandTemplateSource::EmulatorOverride
    );
    assert!(plan.command_template.contains("retroarch.exe"));
    assert_eq!(core.active_session_count(), 0);
}

#[test]
fn final_core_selects_only_controller_profiles_applicable_to_platform() {
    let core = open_core();
    let crates = crates_root();
    let key = saturn_key(&core);
    let profiles = InputProfileCatalog::load_json(
        crates.join("ugee-input/tests/fixtures/controllers.sample.json"),
    )
    .unwrap();

    let selected = core.input_profiles_for_platform(&key, &profiles).unwrap();
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].id, "usb-gamepad-generic");
    assert_eq!(selected[0].bindings.len(), 10);
    assert_eq!(core.active_session_count(), 0);
}
