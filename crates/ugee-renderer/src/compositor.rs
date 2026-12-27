use crate::{
    FrameImage, GpuRenderTarget, GpuTexture, PixelViewport, PostProcessSettings, QuadGeometry,
    RendererError, ScaleMode, TextureFilter, VisualProfile, calculate_viewport,
    pipeline::{EffectsUniform, PipelineResources},
    wgpu,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CompositorConfig {
    pub target_format: wgpu::TextureFormat,
    pub sample_count: u32,
    pub depth_stencil_format: Option<wgpu::TextureFormat>,
}

impl Default for CompositorConfig {
    fn default() -> Self {
        Self {
            target_format: wgpu::TextureFormat::Rgba8UnormSrgb,
            sample_count: 1,
            depth_stencil_format: Some(wgpu::TextureFormat::Depth24PlusStencil8),
        }
    }
}

/// Compositor GPU reutilizável. Mantém pipeline, geometria e uniform buffer vivos.
pub struct GpuCompositor {
    resources: PipelineResources,
    geometry: QuadGeometry,
    config: CompositorConfig,
}

impl GpuCompositor {
    pub fn new(device: &wgpu::Device, config: CompositorConfig) -> Result<Self, RendererError> {
        if !matches!(config.sample_count, 1 | 4) {
            return Err(RendererError::InvalidConfiguration {
                reason: "sample_count inválido para o compositor".into(),
            });
        }
        if config.target_format.has_depth_aspect() || config.target_format.has_stencil_aspect() {
            return Err(RendererError::InvalidConfiguration {
                reason: "target_format precisa ser um formato de cor".into(),
            });
        }
        if config
            .depth_stencil_format
            .is_some_and(|format| !format.has_depth_aspect() && !format.has_stencil_aspect())
        {
            return Err(RendererError::InvalidConfiguration {
                reason: "depth_stencil_format precisa oferecer aspecto Depth ou Stencil".into(),
            });
        }
        Ok(Self {
            resources: PipelineResources::new(device, config),
            geometry: QuadGeometry::new(device),
            config,
        })
    }

    pub fn config(&self) -> CompositorConfig {
        self.config
    }
    pub fn pipeline_info(&self) -> crate::PipelineInfo {
        self.resources.info
    }

    /// Faz upload do frame para uma textura GPU. Use `TextureCache` para reutilizar imagens.
    pub fn upload_frame(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &FrameImage,
        filter: TextureFilter,
    ) -> Result<GpuTexture, RendererError> {
        GpuTexture::from_frame(device, queue, frame, filter)
    }

    /// Renderiza um frame aplicando os valores oficiais de um perfil do UGEE.
    /// A super-resolução neural, quando indicada pelo perfil, deve ser aplicada
    /// previamente pelo Bloco 6, fora do thread de renderização.
    pub fn render_frame_to_target_with_profile(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &GpuRenderTarget,
        frame: &FrameImage,
        profile: VisualProfile,
    ) -> Result<PixelViewport, RendererError> {
        let preset = profile.preset();
        self.render_frame_to_target(
            device,
            queue,
            target,
            frame,
            preset.texture_filter,
            preset.post_process,
            preset.scale_mode,
        )
    }

    /// Compõe uma textura em uma view externa (por exemplo, uma SurfaceTexture).
    pub fn render_to_view(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_view: &wgpu::TextureView,
        target_width: u32,
        target_height: u32,
        source: &GpuTexture,
        effects: PostProcessSettings,
        scale_mode: ScaleMode,
    ) -> Result<PixelViewport, RendererError> {
        if self.config.sample_count != 1 || self.config.depth_stencil_format.is_some() {
            return Err(RendererError::InvalidConfiguration {
                reason: "render_to_view exige pipeline sem Depth/Stencil e sample_count 1".into(),
            });
        }
        self.render_internal(
            device,
            queue,
            target_view,
            None,
            None,
            target_width,
            target_height,
            source,
            effects,
            scale_mode,
        )
    }

    /// Compõe em um target offscreen com suporte a MSAA e Depth/Stencil.
    pub fn render_to_target(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &GpuRenderTarget,
        source: &GpuTexture,
        effects: PostProcessSettings,
        scale_mode: ScaleMode,
    ) -> Result<PixelViewport, RendererError> {
        if target.config().format != self.config.target_format
            || target.sample_count() != self.config.sample_count
            || target.config().depth_stencil_format != self.config.depth_stencil_format
        {
            return Err(RendererError::InvalidRenderTarget {
                reason: "formato e sample_count do target precisam corresponder ao pipeline do compositor".into(),
            });
        }
        self.render_internal(
            device,
            queue,
            target.render_view(),
            target.resolve_view(),
            target.depth_view(),
            target.config().width,
            target.config().height,
            source,
            effects,
            scale_mode,
        )
    }

    /// Caminho de conveniência: faz upload do frame e renderiza em target offscreen.
    pub fn render_frame_to_target(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target: &GpuRenderTarget,
        frame: &FrameImage,
        filter: TextureFilter,
        effects: PostProcessSettings,
        scale_mode: ScaleMode,
    ) -> Result<PixelViewport, RendererError> {
        let texture = self.upload_frame(device, queue, frame, filter)?;
        self.render_to_target(device, queue, target, &texture, effects, scale_mode)
    }

    fn render_internal(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        color_view: &wgpu::TextureView,
        resolve_target: Option<&wgpu::TextureView>,
        depth_view: Option<&wgpu::TextureView>,
        target_width: u32,
        target_height: u32,
        source: &GpuTexture,
        effects: PostProcessSettings,
        scale_mode: ScaleMode,
    ) -> Result<PixelViewport, RendererError> {
        if target_width == 0 || target_height == 0 {
            return Err(RendererError::InvalidRenderTarget {
                reason: "viewport de destino vazio".into(),
            });
        }
        queue.write_buffer(
            &self.resources.uniform_buffer,
            0,
            bytemuck::bytes_of(&effects_uniform(effects, target_width, target_height)),
        );
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("UGEE Frame Bind Group"),
            layout: &self.resources.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&source.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&source.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: self.resources.uniform_buffer.as_entire_binding(),
                },
            ],
        });
        let viewport = calculate_viewport(
            source.width(),
            source.height(),
            target_width,
            target_height,
            scale_mode,
        );
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("UGEE Frame Command Encoder"),
        });
        {
            let color_attachment = Some(wgpu::RenderPassColorAttachment {
                view: color_view,
                depth_slice: None,
                resolve_target,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            });
            let depth_format = self.config.depth_stencil_format;
            let depth_stencil_attachment =
                depth_view.map(|view| wgpu::RenderPassDepthStencilAttachment {
                    view,
                    depth_ops: depth_format
                        .filter(|format| format.has_depth_aspect())
                        .map(|_| wgpu::Operations {
                            load: wgpu::LoadOp::Clear(1.0),
                            store: wgpu::StoreOp::Discard,
                        }),
                    stencil_ops: depth_format
                        .filter(|format| format.has_stencil_aspect())
                        .map(|_| wgpu::Operations {
                            load: wgpu::LoadOp::Clear(0),
                            store: wgpu::StoreOp::Discard,
                        }),
                });
            let color_attachments = [color_attachment];
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("UGEE Frame Composition Pass"),
                color_attachments: &color_attachments,
                depth_stencil_attachment,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.resources.pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.set_vertex_buffer(0, self.geometry.vertex_buffer.slice(..));
            pass.set_index_buffer(
                self.geometry.index_buffer.slice(..),
                wgpu::IndexFormat::Uint16,
            );
            pass.set_viewport(
                viewport.x as f32,
                viewport.y as f32,
                viewport.width as f32,
                viewport.height as f32,
                0.0,
                1.0,
            );
            pass.set_scissor_rect(viewport.x, viewport.y, viewport.width, viewport.height);
            pass.draw_indexed(0..self.geometry.index_count, 0, 0..1);
        }
        queue.submit(Some(encoder.finish()));
        Ok(viewport)
    }
}

fn effects_uniform(settings: PostProcessSettings, width: u32, height: u32) -> EffectsUniform {
    let e = settings.sanitized();
    EffectsUniform {
        primary: [
            e.scanline_intensity,
            e.vignette_intensity,
            e.bloom_intensity,
            e.gamma,
        ],
        secondary: [
            e.brightness,
            e.saturation,
            e.bloom_threshold,
            e.dithering_intensity,
        ],
        output_size: [width as f32, height as f32, 0.0, 0.0],
        extra: [
            e.contrast,
            e.sharpness,
            e.rgb_mask_intensity,
            e.phosphor_intensity,
        ],
    }
}
