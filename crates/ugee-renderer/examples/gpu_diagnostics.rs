use ugee_renderer::{GraphicsContext, RendererConfig, enumerate_adapters, wgpu};

fn main() {
    let backends = wgpu::Backends::all();
    let adapters = pollster::block_on(enumerate_adapters(backends));
    println!("UGEE — diagnóstico gráfico (wgpu)");
    println!("Backends consultados: {backends:?}");
    println!("Adaptadores encontrados: {}", adapters.len());
    for (index, adapter) in adapters.iter().enumerate() {
        println!("\nGPU #{index}: {}", adapter.name);
        println!(
            "  Tipo/backend: {} / {}",
            adapter.device_type, adapter.backend
        );
        println!(
            "  Vendor/Device: {:#06X} / {:#06X}",
            adapter.vendor_id, adapter.device_id
        );
        println!("  Driver: {} — {}", adapter.driver, adapter.driver_info);
    }
    match pollster::block_on(GraphicsContext::initialize(RendererConfig::default())) {
        Ok(context) => {
            println!("\nInicialização UGEE: OK");
            println!(
                "GPU selecionada: {} ({})",
                context.adapter_info().name,
                context.adapter_info().backend
            );
            println!(
                "Limite de textura 2D: {}",
                context.capabilities().max_texture_dimension_2d
            );
            println!("Device e Queue: criados");
        }
        Err(error) => {
            eprintln!("\nInicialização UGEE: FALHOU — {error}");
            std::process::exit(1);
        }
    }
}
