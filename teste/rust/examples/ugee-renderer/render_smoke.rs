use ugee_renderer::{
    CompositorConfig, FrameImage, GpuCompositor, GpuRenderTarget, GraphicsContext,
    PostProcessSettings, RenderTargetConfig, RendererConfig, ScaleMode, TextureFilter, wgpu,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let context = pollster::block_on(GraphicsContext::initialize(RendererConfig::default()))?;
    let config = CompositorConfig {
        target_format: wgpu::TextureFormat::Rgba8UnormSrgb,
        sample_count: 4,
        depth_stencil_format: Some(wgpu::TextureFormat::Depth24PlusStencil8),
    };
    let compositor = GpuCompositor::new(context.device(), config)?;
    let target = GpuRenderTarget::new(
        context.device(),
        RenderTargetConfig {
            width: 640,
            height: 480,
            sample_count: 4,
            ..RenderTargetConfig::default()
        },
    )?;
    let pixels = vec![0x30_u8; 320 * 240 * 4];
    let frame = FrameImage::new(320, 240, pixels)?;
    let viewport = compositor.render_frame_to_target(
        context.device(),
        context.queue(),
        &target,
        &frame,
        TextureFilter::Nearest,
        PostProcessSettings::default(),
        ScaleMode::Integer,
    )?;
    println!("Renderização offscreen enviada à GPU.");
    println!("GPU: {}", context.adapter_info().name);
    println!(
        "Viewport: {}x{} em ({}, {})",
        viewport.width, viewport.height, viewport.x, viewport.y
    );
    Ok(())
}
