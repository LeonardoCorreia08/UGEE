//! Motor gráfico multiplataforma do UGEE.
//!
//! O crate reúne inicialização da GPU, ciclo de frames, shaders WGSL,
//! geometria, texturas, render targets, composição, pós-processamento,
//! escalonamento, atlas de sprites e apresentação em uma `wgpu::Surface`
//! fornecida pela camada de janela. O núcleo não depende de winit, Tauri ou
//! de um toolkit específico.

mod capabilities;
mod compositor;
mod config;
mod context;
mod effects;
mod error;
mod frame;
mod geometry;
mod pipeline;
mod presentation;
mod profiles;
mod render_target;
mod scaling;
mod shader;
mod sprite;
mod sprite_render;
mod texture;

pub use capabilities::{GpuAdapterInfo, GpuCapabilities};
pub use compositor::{CompositorConfig, GpuCompositor};
pub use config::RendererConfig;
pub use context::{GraphicsContext, enumerate_adapters};
pub use effects::PostProcessSettings;
pub use error::RendererError;
pub use frame::{FrameImage, FrameScheduler, FrameStats, FrameTiming};
pub use geometry::{QuadGeometry, Vertex};
pub use pipeline::PipelineInfo;
pub use presentation::{SurfacePresenter, SurfaceSettings};
pub use profiles::{VisualProfile, VisualProfilePreset};
pub use render_target::{GpuRenderTarget, RenderTargetConfig};
pub use scaling::{PixelViewport, ScaleMode, calculate_viewport};
pub use shader::{ShaderLibrary, ShaderSourceKind};
pub use sprite::{SpriteAtlasError, SpriteAtlasManifest, SpriteFrame};
pub use sprite_render::{GpuSpriteAtlas, GpuSpriteRenderer, SpriteDrawCommand};
pub use texture::{GpuTexture, TextureCache, TextureFilter};

/// API `wgpu` reexportada para manter uma única versão em aplicações clientes.
pub use wgpu;

/// Versão do crate do motor gráfico.
pub const UGEE_RENDERER_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Versão principal do bloco de motor gráfico.
pub const UGEE_GRAPHICS_BLOCK: &str = "5";
