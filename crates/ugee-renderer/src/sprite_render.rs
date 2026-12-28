use std::borrow::Cow;

use wgpu::util::DeviceExt;

use crate::{
    FrameImage, GpuTexture, PixelViewport, RendererError, SpriteAtlasManifest, TextureFilter,
    Vertex, wgpu,
};

const MAX_SPRITES_PER_DRAW: usize = 4096;

/// Atlas RGBA8 residente na GPU, associada ao manifesto validado do Bloco 6.
/// A aplicação resolve `manifest.texture` como logical_id no PackageManager,
/// decodifica o arquivo resultante e entrega os pixels como FrameImage.
pub struct GpuSpriteAtlas {
    texture: GpuTexture,
    manifest: SpriteAtlasManifest,
}

impl GpuSpriteAtlas {
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &FrameImage,
        manifest: SpriteAtlasManifest,
        filter: TextureFilter,
    ) -> Result<Self, RendererError> {
        manifest
            .validate()
            .map_err(|error| RendererError::InvalidConfiguration {
                reason: error.to_string(),
            })?;
        manifest
            .validate_texture_dimensions(frame.width(), frame.height())
            .map_err(|error| RendererError::InvalidFrame {
                reason: error.to_string(),
            })?;
        let texture = GpuTexture::from_frame(device, queue, frame, filter)?;
        Ok(Self { texture, manifest })
    }

    pub fn manifest(&self) -> &SpriteAtlasManifest {
        &self.manifest
    }

    pub fn dimensions(&self) -> (u32, u32) {
        (self.texture.width(), self.texture.height())
    }

    pub fn texture_filter(&self) -> TextureFilter {
        self.texture.filter()
    }
}

/// Comando de desenho para uma sprite dentro da atlas.
/// O retângulo de destino é expresso em pixels, com origem no canto superior esquerdo.
pub struct SpriteDrawCommand<'a> {
    pub sprite_id: &'a str,
    pub destination: PixelViewport,
}

/// Desenha vários sprites em uma única render pass e submissão à GPU.
/// O chamador continua responsável por ordenação, temporização e composição da cena.
pub struct GpuSpriteRenderer {
    bind_group_layout: wgpu::BindGroupLayout,
    pipeline: wgpu::RenderPipeline,
    target_format: wgpu::TextureFormat,
}

impl GpuSpriteRenderer {
    pub fn new(
        device: &wgpu::Device,
        target_format: wgpu::TextureFormat,
    ) -> Result<Self, RendererError> {
        if target_format.has_depth_aspect() || target_format.has_stencil_aspect() {
            return Err(RendererError::InvalidConfiguration {
                reason: "GpuSpriteRenderer exige um formato de cor".into(),
            });
        }
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("UGEE Sprite Atlas WGSL"),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(include_str!("shaders/sprite.wgsl"))),
        });
        let bind_group_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("UGEE Sprite Atlas Bind Group Layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("UGEE Sprite Atlas Pipeline Layout"),
            bind_group_layouts: &[Some(&bind_group_layout)],
            immediate_size: 0,
        });
        let targets = [Some(wgpu::ColorTargetState {
            format: target_format,
            blend: Some(wgpu::BlendState::ALPHA_BLENDING),
            write_mask: wgpu::ColorWrites::ALL,
        })];
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("UGEE Sprite Atlas Pipeline"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_main"),
                compilation_options: Default::default(),
                buffers: &[Some(Vertex::layout())],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                strip_index_format: None,
                front_face: wgpu::FrontFace::Ccw,
                cull_mode: None,
                unclipped_depth: false,
                polygon_mode: wgpu::PolygonMode::Fill,
                conservative: false,
            },
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_main"),
                compilation_options: Default::default(),
                targets: &targets,
            }),
            multiview_mask: None,
            cache: None,
        });
        Ok(Self {
            bind_group_layout,
            pipeline,
            target_format,
        })
    }

    pub fn target_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    /// Desenha um sprite. Para vários elementos no mesmo frame, prefira `render_sprites`.
    pub fn render_sprite(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_view: &wgpu::TextureView,
        target_width: u32,
        target_height: u32,
        atlas: &GpuSpriteAtlas,
        sprite_id: &str,
        destination: PixelViewport,
    ) -> Result<(), RendererError> {
        self.render_sprites(
            device,
            queue,
            target_view,
            target_width,
            target_height,
            atlas,
            &[SpriteDrawCommand {
                sprite_id,
                destination,
            }],
        )
    }

    /// Renderiza vários sprites em uma única render pass.
    /// A ordem da lista é preservada, permitindo que o chamador controle as camadas.
    pub fn render_sprites(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_view: &wgpu::TextureView,
        target_width: u32,
        target_height: u32,
        atlas: &GpuSpriteAtlas,
        commands: &[SpriteDrawCommand<'_>],
    ) -> Result<(), RendererError> {
        if commands.is_empty() {
            return Ok(());
        }
        if target_width == 0 || target_height == 0 {
            return Err(RendererError::InvalidRenderTarget {
                reason: "destino de sprites possui dimensão zero".into(),
            });
        }
        if commands.len() > MAX_SPRITES_PER_DRAW {
            return Err(RendererError::InvalidConfiguration {
                reason: format!("lote excede o limite de {MAX_SPRITES_PER_DRAW} sprites"),
            });
        }

        let vertex_count = commands
            .len()
            .checked_mul(6)
            .and_then(|count| u32::try_from(count).ok())
            .ok_or_else(|| RendererError::InvalidConfiguration {
                reason: "quantidade de vértices do lote excede u32".into(),
            })?;
        let mut vertices = Vec::with_capacity(vertex_count as usize);
        let mut ranges = Vec::with_capacity(commands.len());

        for command in commands {
            self.validate_destination(target_width, target_height, command.destination)?;
            let sprite = atlas
                .manifest
                .require_sprite(command.sprite_id)
                .map_err(|error| RendererError::InvalidConfiguration {
                    reason: error.to_string(),
                })?;
            let [u_min, v_min, u_max, v_max] = sprite
                .uv_rect(atlas.manifest.width, atlas.manifest.height)
                .map_err(|error| RendererError::InvalidConfiguration {
                    reason: error.to_string(),
                })?;
            let destination = command.destination;
            let left = destination.x as f32 / target_width as f32 * 2.0 - 1.0;
            let right =
                (destination.x + destination.width) as f32 / target_width as f32 * 2.0 - 1.0;
            let top = 1.0 - destination.y as f32 / target_height as f32 * 2.0;
            let bottom =
                1.0 - (destination.y + destination.height) as f32 / target_height as f32 * 2.0;
            let start =
                u32::try_from(vertices.len()).map_err(|_| RendererError::InvalidConfiguration {
                    reason: "offset de vértices excede u32".into(),
                })?;
            vertices.extend_from_slice(&[
                Vertex {
                    position: [left, bottom],
                    uv: [u_min, v_max],
                },
                Vertex {
                    position: [right, bottom],
                    uv: [u_max, v_max],
                },
                Vertex {
                    position: [right, top],
                    uv: [u_max, v_min],
                },
                Vertex {
                    position: [left, bottom],
                    uv: [u_min, v_max],
                },
                Vertex {
                    position: [right, top],
                    uv: [u_max, v_min],
                },
                Vertex {
                    position: [left, top],
                    uv: [u_min, v_min],
                },
            ]);
            ranges.push((start, start + 6, destination));
        }

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("UGEE Sprite Batch Vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("UGEE Sprite Atlas Bind Group"),
            layout: &self.bind_group_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&atlas.texture.view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&atlas.texture.sampler),
                },
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("UGEE Sprite Batch Encoder"),
        });
        {
            let color_attachments = [Some(wgpu::RenderPassColorAttachment {
                view: target_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })];
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("UGEE Sprite Batch Pass"),
                color_attachments: &color_attachments,
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.set_viewport(
                0.0,
                0.0,
                target_width as f32,
                target_height as f32,
                0.0,
                1.0,
            );
            for (start, end, destination) in ranges {
                pass.set_scissor_rect(
                    destination.x,
                    destination.y,
                    destination.width,
                    destination.height,
                );
                pass.draw(start..end, 0..1);
            }
        }
        queue.submit(Some(encoder.finish()));
        Ok(())
    }

    /// Seleciona um frame zero-based de uma animação e o desenha.
    pub fn render_animation_frame(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_view: &wgpu::TextureView,
        target_width: u32,
        target_height: u32,
        atlas: &GpuSpriteAtlas,
        animation: &str,
        frame_index: u32,
        destination: PixelViewport,
    ) -> Result<(), RendererError> {
        let sprite_id = atlas
            .manifest
            .animation_frame(animation, frame_index)
            .map(|sprite| sprite.id.clone())
            .ok_or_else(|| RendererError::InvalidConfiguration {
                reason: format!("frame {frame_index} não encontrado na animação '{animation}'"),
            })?;
        self.render_sprite(
            device,
            queue,
            target_view,
            target_width,
            target_height,
            atlas,
            &sprite_id,
            destination,
        )
    }

    fn validate_destination(
        &self,
        target_width: u32,
        target_height: u32,
        destination: PixelViewport,
    ) -> Result<(), RendererError> {
        if destination.width == 0
            || destination.height == 0
            || destination
                .x
                .checked_add(destination.width)
                .is_none_or(|right| right > target_width)
            || destination
                .y
                .checked_add(destination.height)
                .is_none_or(|bottom| bottom > target_height)
        {
            return Err(RendererError::InvalidRenderTarget {
                reason: "retângulo do sprite excede o destino ou possui dimensão zero".into(),
            });
        }
        Ok(())
    }
}
