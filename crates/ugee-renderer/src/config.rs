use crate::wgpu;

/// Preferências de inicialização do motor gráfico.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RendererConfig {
    pub backends: wgpu::Backends,
    pub power_preference: wgpu::PowerPreference,
    pub force_fallback_adapter: bool,
    /// Quando ativo, solicita limites downlevel para GPUs/ambientes antigos.
    /// Desativado por padrão para aproveitar os limites reais do adaptador.
    pub conservative_limits: bool,
}

impl Default for RendererConfig {
    fn default() -> Self {
        Self {
            backends: wgpu::Backends::all(),
            power_preference: wgpu::PowerPreference::HighPerformance,
            force_fallback_adapter: false,
            conservative_limits: false,
        }
    }
}
