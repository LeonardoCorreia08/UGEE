use ugee_renderer::{RendererConfig, ScaleMode, TextureFilter, calculate_viewport, wgpu};

#[test]
fn configuracao_padrao_prioriza_gpu_de_alto_desempenho() {
    let config = RendererConfig::default();
    assert_eq!(config.backends, wgpu::Backends::all());
    assert_eq!(
        config.power_preference,
        wgpu::PowerPreference::HighPerformance
    );
    assert!(!config.force_fallback_adapter);
    assert!(!config.conservative_limits);
}

#[test]
fn configuracao_permite_solicitar_fallback() {
    let config = RendererConfig {
        force_fallback_adapter: true,
        ..RendererConfig::default()
    };
    assert!(config.force_fallback_adapter);
}

#[test]
fn filtro_nearest_e_linear_estao_disponiveis() {
    assert_ne!(TextureFilter::Nearest, TextureFilter::Linear);
}

#[test]
fn fit_preserva_proporcao_e_centraliza() {
    let viewport = calculate_viewport(320, 240, 1920, 1080, ScaleMode::Fit);
    assert_eq!(
        viewport,
        ugee_renderer::PixelViewport {
            x: 240,
            y: 0,
            width: 1440,
            height: 1080
        }
    );
}

#[test]
fn integer_scaling_usa_multiplo_inteiro() {
    let viewport = calculate_viewport(320, 240, 1920, 1080, ScaleMode::Integer);
    assert_eq!(viewport.width, 1280);
    assert_eq!(viewport.height, 960);
    assert_eq!(viewport.x, 320);
    assert_eq!(viewport.y, 60);
}

#[test]
fn integer_scaling_recua_para_fit_quando_destino_e_menor() {
    let viewport = calculate_viewport(640, 480, 320, 240, ScaleMode::Integer);
    assert_eq!(
        viewport,
        ugee_renderer::PixelViewport {
            x: 0,
            y: 0,
            width: 320,
            height: 240
        }
    );
}

#[test]
fn stretch_ocupa_todo_o_destino() {
    let viewport = calculate_viewport(320, 240, 1000, 700, ScaleMode::Stretch);
    assert_eq!(
        viewport,
        ugee_renderer::PixelViewport {
            x: 0,
            y: 0,
            width: 1000,
            height: 700
        }
    );
}
