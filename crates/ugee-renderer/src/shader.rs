use std::borrow::Cow;

use crate::wgpu;

/// Fontes WGSL embutidas e versionadas junto com o motor gráfico.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderSourceKind {
    FrameCompositor,
}

pub struct ShaderLibrary;

impl ShaderLibrary {
    pub fn source(kind: ShaderSourceKind) -> &'static str {
        match kind {
            ShaderSourceKind::FrameCompositor => include_str!("shaders/compositor.wgsl"),
        }
    }

    pub fn create_module(device: &wgpu::Device, kind: ShaderSourceKind) -> wgpu::ShaderModule {
        device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some(match kind {
                ShaderSourceKind::FrameCompositor => "UGEE Frame Compositor WGSL",
            }),
            source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(Self::source(kind))),
        })
    }
}
