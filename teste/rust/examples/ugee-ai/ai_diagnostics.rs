use ugee_ai::{AiRequest, AiRuntime, AiRuntimeConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let workspace = std::env::current_dir()?;
    let runtime = AiRuntime::start(AiRuntimeConfig::new(workspace))?;
    let diagnostics = runtime.request(AiRequest::Diagnostics)?;
    println!("UGEE — diagnóstico do runtime de IA");
    println!("{}", serde_json::to_string_pretty(&diagnostics)?);
    Ok(())
}
