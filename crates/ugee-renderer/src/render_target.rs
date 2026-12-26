use crate::{RendererError, wgpu};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RenderTargetConfig {
    pub width: u32,
    pub height: u32,
    pub format: wgpu::TextureFormat,
    pub sample_count: u32,
    pub depth_stencil_format: Option<wgpu::TextureFormat>,
}

impl Default for RenderTargetConfig {
    fn default() -> Self {
        Self {
            width: 1280,
            height: 720,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            sample_count: 1,
            depth_stencil_format: Some(wgpu::TextureFormat::Depth24PlusStencil8),
        }
    }
}

/// Render target offscreen; oferece MSAA com resolução automática para textura final.
pub struct GpuRenderTarget {
    output_texture: wgpu::Texture,
    output_view: wgpu::TextureView,
    // Os handles Texture são mantidos vivos junto das respectivas views.
    // O prefixo '_' documenta que sua finalidade é ownership/lifetime.
    _multisample_texture: Option<wgpu::Texture>,
    multisample_view: Option<wgpu::TextureView>,
    _depth_texture: Option<wgpu::Texture>,
    depth_view: Option<wgpu::TextureView>,
    config: RenderTargetConfig,
}

impl GpuRenderTarget {
    pub fn new(device: &wgpu::Device, config: RenderTargetConfig) -> Result<Self, RendererError> {
        if config.width == 0 || config.height == 0 {
            return Err(RendererError::InvalidRenderTarget {
                reason: "largura e altura devem ser maiores que zero".into(),
            });
        }
        if !matches!(config.sample_count, 1 | 4) {
            return Err(RendererError::InvalidRenderTarget {
                reason: "sample_count deve ser 1 ou 4".into(),
            });
        }
        if config.format.has_depth_aspect() || config.format.has_stencil_aspect() {
            return Err(RendererError::InvalidRenderTarget {
                reason: "format deve ser um formato de cor, não Depth/Stencil".into(),
            });
        }
        if config
            .depth_stencil_format
            .is_some_and(|format| !format.has_depth_aspect() && !format.has_stencil_aspect())
        {
            return Err(RendererError::InvalidRenderTarget {
                reason: "depth_stencil_format precisa oferecer aspecto Depth ou Stencil".into(),
            });
        }
        if config.width > device.limits().max_texture_dimension_2d
            || config.height > device.limits().max_texture_dimension_2d
        {
            return Err(RendererError::InvalidRenderTarget {
                reason: "dimensões excedem max_texture_dimension_2d".into(),
            });
        }

        let output_texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("UGEE Resolved Render Target"),
            size: wgpu::Extent3d {
                width: config.width,
                height: config.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: config.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                | wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let output_view = output_texture.create_view(&wgpu::TextureViewDescriptor::default());

        let (multisample_texture, multisample_view) = if config.sample_count > 1 {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("UGEE Multisample Color Attachment"),
                size: wgpu::Extent3d {
                    width: config.width,
                    height: config.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: config.sample_count,
                dimension: wgpu::TextureDimension::D2,
                format: config.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            (Some(texture), Some(view))
        } else {
            (None, None)
        };

        let (depth_texture, depth_view) = if let Some(format) = config.depth_stencil_format {
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("UGEE Depth Stencil Attachment"),
                size: wgpu::Extent3d {
                    width: config.width,
                    height: config.height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: config.sample_count,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
                texture_binding_view_dimension: None,
            });
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            (Some(texture), Some(view))
        } else {
            (None, None)
        };

        Ok(Self {
            output_texture,
            output_view,
            _multisample_texture: multisample_texture,
            multisample_view,
            _depth_texture: depth_texture,
            depth_view,
            config,
        })
    }

    pub fn config(&self) -> RenderTargetConfig {
        self.config
    }
    pub fn output_view(&self) -> &wgpu::TextureView {
        &self.output_view
    }
    pub fn output_texture(&self) -> &wgpu::Texture {
        &self.output_texture
    }
    pub fn sample_count(&self) -> u32 {
        self.config.sample_count
    }
    pub(crate) fn render_view(&self) -> &wgpu::TextureView {
        self.multisample_view.as_ref().unwrap_or(&self.output_view)
    }
    pub(crate) fn resolve_view(&self) -> Option<&wgpu::TextureView> {
        self.multisample_view.as_ref().map(|_| &self.output_view)
    }
    pub(crate) fn depth_view(&self) -> Option<&wgpu::TextureView> {
        self.depth_view.as_ref()
    }
}
