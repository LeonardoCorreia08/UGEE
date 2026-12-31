use std::{
    env, thread,
    time::{Duration, Instant},
};
use ugee_ai::{AgeSession, AiRequest, AiRuntimeConfig, SoftwarePixelFormat, decode_software_frame};
use ugee_renderer::VisualProfile;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut cfg = AiRuntimeConfig::new(env::current_dir()?);
    if let Some(py) = env::var_os("UGEE_AGE_PYTHON") {
        cfg = cfg.with_python_executable(py);
    }
    let mut session = AgeSession::start(
        cfg,
        AiRequest::AgeOpen {
            rom_sha256: "a".repeat(64),
            core: "synthetic-v2".into(),
            authorized_assets: true,
            scale: 2,
            neural: false,
            budget_ms: 20.,
            memory_bytes: 1024 * 1024,
            cache_path: None,
            disk_bytes: 0,
        },
    )?;
    let bytes = [24, 66, 123, 255].repeat(16);
    let frame = decode_software_frame(Some(&bytes), 4, 4, 16, SoftwarePixelFormat::Rgba8)?.unwrap();
    assert!(!session.try_submit(1, VisualProfile::Original, frame.clone())?);
    assert!(session.try_submit(2, VisualProfile::Evolution, frame.clone())?);
    assert!(!session.try_submit(3, VisualProfile::Evolution, frame)?);
    let start = Instant::now();
    loop {
        if let Some(result) = session.poll()? {
            assert_eq!(result.sequence, 2);
            assert_eq!(result.profile, VisualProfile::Evolution);
            assert_eq!((result.frame.width(), result.frame.height()), (8, 8));
            assert_eq!(&result.frame.pixels()[..4], &[24, 66, 123, 255]);
            println!("AGE Rust/Python OK: sequence=2 output=8x8");
            break;
        }
        if start.elapsed() > Duration::from_secs(15) {
            return Err("AGE timeout".into());
        }
        thread::sleep(Duration::from_millis(5));
    }
    session.close();
    Ok(())
}
