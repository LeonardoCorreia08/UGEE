// Integration harness: exercise the same production graphics_runtime module.
#[path = "../../desktop/src-tauri/src/graphics_runtime.rs"]
mod graphics_runtime;
use std::{path::Path, process::Command};
fn main() {
    let argv: Vec<String> = std::env::args().collect();
    assert_eq!(
        argv.len(),
        8,
        "ROOT RETROARCH CORE CONTENT PROFILE PLAT SCREENSHOT"
    );
    let root = Path::new(&argv[1]);
    let program = &argv[2];
    let config = Path::new(program).parent().unwrap().join("retroarch.cfg");
    let mut args = vec![
        "-c".to_owned(),
        config.to_string_lossy().into_owned(),
        "-L".to_owned(),
        argv[3].clone(),
        argv[4].clone(),
    ];
    graphics_runtime::configure(program, &mut args, Some(root), &argv[6], &argv[4], &argv[5])
        .unwrap();
    args.extend([
        "--max-frames=18".to_owned(),
        "--max-frames-ss".to_owned(),
        format!("--max-frames-ss-path={}", argv[7]),
    ]);
    println!("RetroArch arguments: {args:?}");
    let status = Command::new(program)
        .args(&args)
        .current_dir(root)
        .status()
        .unwrap();
    assert!(status.success(), "RetroArch quit with {status}");
    if argv[5] == "evolution" || argv[5] == "evolution_cpu" {
        let log = args
            .iter()
            .find_map(|a| a.strip_prefix("--log-file="))
            .unwrap();
        assert!(
            graphics_runtime::age_shader_loaded(Path::new(log)),
            "AGE load not confirmed by log"
        );
    }
}
