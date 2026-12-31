#[path = "../../desktop/src-tauri/src/launch_preload.rs"]
mod launch_preload;
#[test]
fn missing_file_never_has_valid_stamp() {
    let missing = std::env::temp_dir().join(format!("ugee-missing-{}",std::process::id()));
    assert!(launch_preload::stamps(&[missing.to_str().unwrap()]).is_none());
}
