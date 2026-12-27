use std::collections::{HashMap, VecDeque};

use crate::{FrameImage, RendererError, wgpu};

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum TextureFilter {
    Nearest,
    #[default]
    Linear,
}

/// Textura RGBA8 residente na GPU, com sampler configurado para o filtro escolhido.
pub struct GpuTexture {
    pub(crate) _texture: wgpu::Texture,
    pub(crate) view: wgpu::TextureView,
    pub(crate) sampler: wgpu::Sampler,
    width: u32,
    height: u32,
    filter: TextureFilter,
}

impl GpuTexture {
    pub fn from_frame(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        frame: &FrameImage,
        filter: TextureFilter,
    ) -> Result<Self, RendererError> {
        if frame.width() > device.limits().max_texture_dimension_2d
            || frame.height() > device.limits().max_texture_dimension_2d
        {
            return Err(RendererError::InvalidFrame {
                reason: format!(
                    "{}x{} excede o limite de textura 2D do Device",
                    frame.width(),
                    frame.height()
                ),
            });
        }
        let size = wgpu::Extent3d {
            width: frame.width(),
            height: frame.height(),
            depth_or_array_layers: 1,
        };
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("UGEE Emulator Frame Texture"),
            size,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            frame.pixels(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(frame.width() * 4),
                rows_per_image: Some(frame.height()),
            },
            size,
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let filter_mode = match filter {
            TextureFilter::Nearest => wgpu::FilterMode::Nearest,
            TextureFilter::Linear => wgpu::FilterMode::Linear,
        };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("UGEE Frame Sampler"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: filter_mode,
            min_filter: filter_mode,
            mipmap_filter: wgpu::MipmapFilterMode::Nearest,
            ..Default::default()
        });
        Ok(Self {
            _texture: texture,
            view,
            sampler,
            width: frame.width(),
            height: frame.height(),
            filter,
        })
    }

    /// Atualiza os pixels sem recriar textura, view ou sampler. Requer dimensões iguais.
    /// Esse é o caminho recomendado para frames sucessivos de um emulador.
    pub fn update_from_frame(
        &mut self,
        queue: &wgpu::Queue,
        frame: &FrameImage,
    ) -> Result<(), RendererError> {
        if frame.width() != self.width || frame.height() != self.height {
            return Err(RendererError::InvalidFrame {
                reason: format!(
                    "a textura existente é {}x{}, mas o novo frame é {}x{}; recrie a textura para redimensionar",
                    self.width,
                    self.height,
                    frame.width(),
                    frame.height()
                ),
            });
        }
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &self._texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            frame.pixels(),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(frame.width() * 4),
                rows_per_image: Some(frame.height()),
            },
            wgpu::Extent3d {
                width: frame.width(),
                height: frame.height(),
                depth_or_array_layers: 1,
            },
        );
        Ok(())
    }

    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }
    pub fn filter(&self) -> TextureFilter {
        self.filter
    }
}

/// Cache explícito de texturas para evitar upload repetido de imagens estáticas.
pub struct TextureCache {
    entries: HashMap<(String, TextureFilter), GpuTexture>,
    insertion_order: VecDeque<(String, TextureFilter)>,
    capacity: usize,
    upload_count: u64,
}

impl TextureCache {
    pub fn new(capacity: usize) -> Self {
        Self {
            entries: HashMap::new(),
            insertion_order: VecDeque::new(),
            capacity: capacity.max(1),
            upload_count: 0,
        }
    }

    pub fn get(&self, key: &str, filter: TextureFilter) -> Option<&GpuTexture> {
        self.entries.get(&(key.to_owned(), filter))
    }
    pub fn len(&self) -> usize {
        self.entries.len()
    }
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
    pub fn upload_count(&self) -> u64 {
        self.upload_count
    }

    pub fn get_or_upload<'a>(
        &'a mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        key: impl Into<String>,
        frame: &FrameImage,
        filter: TextureFilter,
    ) -> Result<&'a GpuTexture, RendererError> {
        let key = key.into();
        let cache_key = (key.clone(), filter);
        if !self.entries.contains_key(&cache_key) {
            if self.entries.len() >= self.capacity {
                if let Some(oldest) = self.insertion_order.pop_front() {
                    self.entries.remove(&oldest);
                }
            }
            let texture = GpuTexture::from_frame(device, queue, frame, filter)?;
            self.entries.insert(cache_key.clone(), texture);
            self.insertion_order.push_back(cache_key.clone());
            self.upload_count = self.upload_count.saturating_add(1);
        }
        self.entries
            .get(&cache_key)
            .ok_or_else(|| RendererError::InvalidConfiguration {
                reason: "falha ao recuperar textura do cache".into(),
            })
    }

    pub fn remove(&mut self, key: &str, filter: TextureFilter) -> bool {
        let cache_key = (key.to_owned(), filter);
        self.insertion_order.retain(|entry| entry != &cache_key);
        self.entries.remove(&cache_key).is_some()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.insertion_order.clear();
    }
}

impl Default for TextureCache {
    fn default() -> Self {
        Self::new(64)
    }
}
