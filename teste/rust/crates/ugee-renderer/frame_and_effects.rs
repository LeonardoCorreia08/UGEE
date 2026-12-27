use std::time::{Duration, Instant};
use ugee_renderer::{FrameImage, FrameScheduler, PostProcessSettings};

#[test]
fn frame_rgba8_valida_dimensoes_e_tamanho() {
    let frame = FrameImage::new(2, 2, vec![255; 16]).expect("frame válido");
    assert_eq!(frame.width(), 2);
    assert_eq!(frame.height(), 2);
    assert_eq!(frame.pixels().len(), 16);
}

#[test]
fn frame_rejeita_buffer_incompativel() {
    assert!(FrameImage::new(2, 2, vec![0; 8]).is_err());
}

#[test]
fn frame_rejeita_dimensao_zero() {
    assert!(FrameImage::new(0, 2, Vec::new()).is_err());
}

#[test]
fn efeitos_sao_limitados_a_intervalos_seguros() {
    let clean = PostProcessSettings {
        scanline_intensity: 9.0,
        vignette_intensity: -1.0,
        bloom_intensity: 8.0,
        gamma: 0.0,
        brightness: f32::NAN,
        saturation: 5.0,
        bloom_threshold: 2.0,
        dithering_intensity: 1.0,
        contrast: 9.0,
        sharpness: -1.0,
        rgb_mask_intensity: 2.0,
        phosphor_intensity: f32::NAN,
    }
    .sanitized();
    assert_eq!(clean.scanline_intensity, 1.0);
    assert_eq!(clean.vignette_intensity, 0.0);
    assert_eq!(clean.bloom_intensity, 2.0);
    assert_eq!(clean.gamma, 0.1);
    assert_eq!(clean.brightness, 1.0);
    assert_eq!(clean.saturation, 2.0);
    assert_eq!(clean.bloom_threshold, 1.0);
    assert_eq!(clean.dithering_intensity, 0.1);
    assert_eq!(clean.contrast, 2.0);
    assert_eq!(clean.sharpness, 0.0);
    assert_eq!(clean.rgb_mask_intensity, 1.0);
    assert_eq!(clean.phosphor_intensity, 0.0);
}

#[test]
fn scheduler_contabiliza_frames_e_tempo() {
    let start = Instant::now();
    let mut scheduler = FrameScheduler::new();
    let first = scheduler.mark_submitted_at(start);
    let second = scheduler.mark_submitted_at(start + Duration::from_millis(16));
    assert_eq!(first.frame_index, 1);
    assert_eq!(second.frame_index, 2);
    assert!((second.stats.last_frame_time_ms - 16.0).abs() < 0.01);
    assert_eq!(second.stats.submitted_frames, 2);
}
