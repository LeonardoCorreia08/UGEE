use ugee_ai::{AiRuntime, AiRuntimeConfig, FrameOperation};
use ugee_renderer::FrameImage;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = std::env::current_dir()?;
    let runtime = AiRuntime::start(AiRuntimeConfig::new(workspace))?;
    let frame = FrameImage::new(32, 24, vec![128; 32 * 24 * 4])?;
    let result = runtime
        .submit_frame(&frame, FrameOperation::default())?
        .wait()?;
    println!(
        "UGEE AI frame smoke: {}x{} -> {}x{} RGBA8",
        frame.width(),
        frame.height(),
        result.width(),
        result.height()
    );
    Ok(())
}
