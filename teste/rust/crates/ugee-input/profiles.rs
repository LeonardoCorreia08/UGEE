use ugee_input::{
    AxisDirection, ControlBinding, InputProfile, InputProfileCatalog, InputProfileError,
    InputSource, LogicalControl,
};

fn valid_profile() -> InputProfile {
    InputProfile {
        id: "usb-pad".into(),
        display_name: "Controle USB".into(),
        platform_ids: vec!["saturn".into()],
        device_match: None,
        deadzone_percent: 15,
        bindings: vec![
            ControlBinding {
                control: LogicalControl::A,
                source: InputSource::Button { index: 0 },
            },
            ControlBinding {
                control: LogicalControl::B,
                source: InputSource::Button { index: 1 },
            },
            ControlBinding {
                control: LogicalControl::Left,
                source: InputSource::Axis {
                    index: 0,
                    direction: AxisDirection::Negative,
                },
            },
        ],
    }
}

#[test]
fn accepts_a_well_formed_controller_profile() {
    assert!(
        InputProfileCatalog::new(vec![valid_profile()])
            .validate()
            .is_ok()
    );
}

#[test]
fn rejects_deadzone_above_fifty_percent() {
    let mut profile = valid_profile();
    profile.deadzone_percent = 51;
    assert!(matches!(
        InputProfileCatalog::new(vec![profile]).validate(),
        Err(InputProfileError::DeadzoneOutOfRange { .. })
    ));
}

#[test]
fn rejects_duplicate_logical_controls() {
    let mut profile = valid_profile();
    profile.bindings[1].control = LogicalControl::A;
    assert!(matches!(
        InputProfileCatalog::new(vec![profile]).validate(),
        Err(InputProfileError::DuplicateLogicalControl { .. })
    ));
}

#[test]
fn rejects_duplicate_physical_sources() {
    let mut profile = valid_profile();
    let duplicated_source = profile.bindings[0].source.clone();
    profile.bindings[1].source = duplicated_source;
    assert!(matches!(
        InputProfileCatalog::new(vec![profile]).validate(),
        Err(InputProfileError::DuplicatePhysicalSource { .. })
    ));
}

#[test]
fn filters_profiles_by_platform_and_keeps_global_profiles() {
    let mut global = valid_profile();
    global.id = "global".into();
    global.platform_ids.clear();

    let mut ps2 = valid_profile();
    ps2.id = "ps2-pad".into();
    ps2.platform_ids = vec!["ps2".into()];

    let catalog = InputProfileCatalog::new(vec![valid_profile(), global, ps2]);
    let ids: Vec<_> = catalog
        .profiles_for_platform("saturn")
        .map(|profile| profile.id.as_str())
        .collect();
    assert_eq!(ids, vec!["usb-pad", "global"]);
}

#[test]
fn loads_the_sample_controller_catalog() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../teste/fixtures/ugee-input/controllers.sample.json");
    let profiles = InputProfileCatalog::load_json(path).unwrap();
    assert_eq!(profiles.profiles().len(), 1);
    assert_eq!(profiles.profiles()[0].bindings.len(), 10);
}
