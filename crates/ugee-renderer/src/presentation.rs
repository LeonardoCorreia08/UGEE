use crate::{
    CompositorConfig, FrameImage, GpuCompositor, GpuTexture, PostProcessSettings, RendererError,
    ScaleMode, TextureFilter, VisualProfile, wgpu,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SurfaceSettings {
    pub width: u32,
    pub height: u32,
    pub vsync: bool,
}

impl Default for SurfaceSettings {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            vsync: true,
        }
    }
}

/// Gerencia a configuração e aquisição de frames da superfície da janela.
/// A janela é criada pela camada desktop e entregue ao UGEE via `GraphicsContext::create_surface`.
pub struct SurfacePresenter<'window> {
    surface: wgpu::Surface<'window>,
    config: wgpu::SurfaceConfiguration,
}

impl<'window> SurfacePresenter<'window> {
    pub fn new(
        surface: wgpu::Surface<'window>,
        adapter: &wgpu::Adapter,
        device: &wgpu::Device,
        settings: SurfaceSettings,
    ) -> Result<Self, RendererError> {
        let caps = surface.get_capabilities(adapter);
        // Prioriza os formatos sRGB comuns para uma apresentação correta de cor.
        let format = caps
            .formats
            .iter()
            .copied()
            .find(|format| {
                matches!(
                    format,
                    wgpu::TextureFormat::Bgra8UnormSrgb | wgpu::TextureFormat::Rgba8UnormSrgb
                )
            })
            .or_else(|| caps.formats.first().copied())
            .ok_or_else(|| RendererError::SurfaceUnsupported {
                reason: "backend não anunciou formatos de cor".into(),
            })?;
        let present_mode = if settings.vsync {
            caps.present_modes
                .iter()
                .copied()
                .find(|mode| *mode == wgpu::PresentMode::Fifo)
        } else {
            caps.present_modes
                .iter()
                .copied()
                .find(|mode| *mode == wgpu::PresentMode::Mailbox)
                .or_else(|| {
                    caps.present_modes
                        .iter()
                        .copied()
                        .find(|mode| *mode == wgpu::PresentMode::Immediate)
                })
                .or_else(|| {
                    caps.present_modes
                        .iter()
                        .copied()
                        .find(|mode| *mode == wgpu::PresentMode::Fifo)
                })
        }
        .ok_or_else(|| RendererError::SurfaceUnsupported {
            reason: "backend não anunciou um modo de apresentação compatível".into(),
        })?;
        let alpha_mode =
            caps.alpha_modes
                .first()
                .copied()
                .ok_or_else(|| RendererError::SurfaceUnsupported {
                    reason: "backend não anunciou modos alpha".into(),
                })?;
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            color_space: wgpu::SurfaceColorSpace::Auto,
            width: settings.width.max(1),
            height: settings.height.max(1),
            present_mode,
            desired_maximum_frame_latency: 2,
            alpha_mode,
            view_formats: vec![],
        };
        surface.configure(device, &config);
        Ok(Self { surface, config })
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        if width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(device, &self.config);
    }

    pub fn width(&self) -> u32 {
        self.config.width
    }
    pub fn height(&self) -> u32 {
        self.config.height
    }
    pub fn format(&self) -> wgpu::TextureFormat {
        self.config.format
    }
    pub fn surface(&self) -> &wgpu::Surface<'window> {
        &self.surface
    }

    /// Configuração correta para criar um compositor compatível com esta janela.
    pub fn compositor_config(&self) -> CompositorConfig {
        CompositorConfig {
            target_format: self.config.format,
            sample_count: 1,
            depth_stencil_format: None,
        }
    }

    /// Compõe uma textura já residente na GPU e apresenta o resultado.
    pub fn render_texture(
        &self,
        compositor: &GpuCompositor,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        texture: &GpuTexture,
        effects: PostProcessSettings,
        scale_mode: ScaleMode,
    ) -> Result<(), RendererError> {
        if compositor.config() != self.compositor_config() {
            return Err(RendererError::InvalidConfiguration {
                reason: "compositor deve usar SurfacePresenter::compositor_config()".into(),
            });
        }
        let mut retried_after_reconfigure = false;
        let (output, suboptimal) = loop {
            match self.surface.get_current_texture() {
                wgpu::CurrentSurfaceTexture::Success(frame) => break (frame, false),
                wgpu::CurrentSurfaceTexture::Suboptimal(frame) => break (frame, true),
                wgpu::CurrentSurfaceTexture::Lost | wgpu::CurrentSurfaceTexture::Outdated
                    if !retried_after_reconfigure =>
                {
                    self.surface.configure(device, &self.config);
                    retried_after_reconfigure = true;
                }
                status => {
                    return Err(RendererError::SurfaceAcquireFailed {
                        reason: format!("status da superfície: {status:?}"),
                    });
                }
            }
        };
        let view = output
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        compositor.render_to_view(
            device,
            queue,
            &view,
            self.config.width,
            self.config.height,
            texture,
            effects,
            scale_mode,
        )?;
        queue.present(output);
        if suboptimal {
            self.surface.configure(device, &self.config);
        }
        Ok(())
    }

    /// Renderiza o frame recebido e apresenta a imagem na janela.
    pub fn render_frame(
        &self,
        compositor: &GpuCompositor,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &FrameImage,
        filter: TextureFilter,
        effects: PostProcessSettings,
        scale_mode: ScaleMode,
    ) -> Result<(), RendererError> {
        if compositor.config() != self.compositor_config() {
            return Err(RendererError::InvalidConfiguration {
                reason: "compositor deve usar SurfacePresenter::compositor_config()".into(),
            });
        }
        let texture = compositor.upload_frame(device, queue, frame, filter)?;
        self.render_texture(compositor, device, queue, &texture, effects, scale_mode)
    }

    /// Renderiza um frame com um dos quatro perfis oficiais do UGEE.
    pub fn render_frame_with_profile(
        &self,
        compositor: &GpuCompositor,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &FrameImage,
        profile: VisualProfile,
    ) -> Result<(), RendererError> {
        let preset = profile.preset();
        self.render_frame(
            compositor,
            device,
            queue,
            frame,
            preset.texture_filter,
            preset.post_process,
            preset.scale_mode,
        )
    }
}
