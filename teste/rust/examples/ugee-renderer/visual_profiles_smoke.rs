use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    sync::mpsc,
};

use ugee_renderer::{
    CompositorConfig, FrameImage, GpuCompositor, GpuRenderTarget, GraphicsContext,
    RenderTargetConfig, RendererConfig, VisualProfile, wgpu,
};

fn readback_bmp(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    target: &GpuRenderTarget,
    path: &Path,
) -> Result<u64, Box<dyn std::error::Error>> {
    let width = target.config().width;
    let height = target.config().height;
    let unpadded_bytes_per_row = width * 4;
    let alignment = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
    let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(alignment) * alignment;
    let buffer_size = u64::from(padded_bytes_per_row) * u64::from(height);

    let output = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("UGEE Visual Profile Readback"),
        size: buffer_size,
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("UGEE Visual Profile Readback Encoder"),
    });
    encoder.copy_texture_to_buffer(
        wgpu::TexelCopyTextureInfo {
            texture: target.output_texture(),
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        wgpu::TexelCopyBufferInfo {
            buffer: &output,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(padded_bytes_per_row),
                rows_per_image: Some(height),
            },
        },
        wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        },
    );
    queue.submit(Some(encoder.finish()));

    let slice = output.slice(..);
    let (ready_tx, ready_rx) = mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = ready_tx.send(result);
    });
    device.poll(wgpu::PollType::wait_indefinitely())?;
    ready_rx.recv()??;

    let mapped = slice.get_mapped_range()?;
    let mut bmp_pixels = Vec::with_capacity((width * height * 3) as usize);
    let mut checksum = 0xcbf29ce484222325_u64;
    let mut row = vec![0_u8; ((width * 3 + 3) & !3) as usize];

    // BMP armazena linhas de baixo para cima e canais na ordem BGR.
    for y in (0..height).rev() {
        let source_start = (y * padded_bytes_per_row) as usize;
        let source_row = &mapped[source_start..source_start + unpadded_bytes_per_row as usize];
        row.fill(0);
        for x in 0..width as usize {
            let source = x * 4;
            let destination = x * 3;
            row[destination] = source_row[source + 2];
            row[destination + 1] = source_row[source + 1];
            row[destination + 2] = source_row[source];
        }
        for byte in &row {
            checksum ^= u64::from(*byte);
            checksum = checksum.wrapping_mul(0x100000001b3);
        }
        bmp_pixels.extend_from_slice(&row);
    }
    drop(mapped);
    output.unmap();

    let row_size = row.len() as u32;
    let image_size = row_size * height;
    let file_size = 54 + image_size;
    let mut file = fs::File::create(path)?;
    file.write_all(b"BM")?;
    file.write_all(&file_size.to_le_bytes())?;
    file.write_all(&0_u32.to_le_bytes())?;
    file.write_all(&54_u32.to_le_bytes())?;
    file.write_all(&40_u32.to_le_bytes())?;
    file.write_all(&(width as i32).to_le_bytes())?;
    file.write_all(&(height as i32).to_le_bytes())?;
    file.write_all(&1_u16.to_le_bytes())?;
    file.write_all(&24_u16.to_le_bytes())?;
    file.write_all(&0_u32.to_le_bytes())?;
    file.write_all(&image_size.to_le_bytes())?;
    file.write_all(&0_i32.to_le_bytes())?;
    file.write_all(&0_i32.to_le_bytes())?;
    file.write_all(&0_u32.to_le_bytes())?;
    file.write_all(&0_u32.to_le_bytes())?;
    file.write_all(&bmp_pixels)?;
    Ok(checksum)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let context = pollster::block_on(GraphicsContext::initialize(RendererConfig::default()))?;
    println!("GPU: {}", context.adapter_info().name);
    println!("Backend: {}", context.adapter_info().backend);

    let compositor = GpuCompositor::new(
        context.device(),
        CompositorConfig {
            target_format: wgpu::TextureFormat::Rgba8UnormSrgb,
            sample_count: 1,
            depth_stencil_format: None,
        },
    )?;
    let target = GpuRenderTarget::new(
        context.device(),
        RenderTargetConfig {
            width: 1280,
            height: 720,
            sample_count: 1,
            depth_stencil_format: None,
            ..RenderTargetConfig::default()
        },
    )?;

    // Frame sintético 160x228 com blocos e bordas contrastantes, semelhante a pixel art.
    let mut pixels = Vec::with_capacity(160 * 228 * 4);
    for y in 0..228 {
        for x in 0..160 {
            let color = if ((x / 8) + (y / 8)) % 2 == 0 {
                [24, 160, 232, 255]
            } else {
                [232, 184, 48, 255]
            };
            pixels.extend_from_slice(&color);
        }
    }
    let frame = FrameImage::new(160, 228, pixels)?;
    let output_dir = PathBuf::from("teste")
        .join("atari2600")
        .join("resultados")
        .join("gpu-smoke");
    fs::create_dir_all(&output_dir)?;

    let mut checksums = Vec::new();
    for profile in VisualProfile::ALL {
        if profile.preset().requires_game_assets {
            println!(
                "[PENDENTE] {} — pacote de arte específico do jogo ainda necessário; sem imagem artificial.",
                profile.label()
            );
            continue;
        }
        let viewport = compositor.render_frame_to_target_with_profile(
            context.device(),
            context.queue(),
            &target,
            &frame,
            profile,
        )?;
        let path = output_dir.join(format!("{}.bmp", profile.id()));
        let checksum = readback_bmp(context.device(), context.queue(), &target, &path)?;
        println!(
            "[GPU OK] {} — viewport {}x{} — checksum {:016X} — {}",
            profile.label(),
            viewport.width,
            viewport.height,
            checksum,
            path.display(),
        );
        checksums.push((profile, checksum));
    }

    let original = checksums
        .iter()
        .find(|(profile, _)| *profile == VisualProfile::Original)
        .map(|(_, checksum)| *checksum);
    let enhanced = checksums
        .iter()
        .find(|(profile, _)| *profile == VisualProfile::EnhancedHd)
        .map(|(_, checksum)| *checksum);
    let crt = checksums
        .iter()
        .find(|(profile, _)| *profile == VisualProfile::CrtClassic)
        .map(|(_, checksum)| *checksum);
    if original == enhanced || original == crt || enhanced == crt {
        return Err("os perfis renderizados não produziram três imagens distintas".into());
    }

    println!("\n[OK] Original, Aprimorado HD e CRT produziram bitmaps distintos.");
    println!("[INFO] Evolução aguarda o pacote de arte específico por jogo.");
    Ok(())
}
