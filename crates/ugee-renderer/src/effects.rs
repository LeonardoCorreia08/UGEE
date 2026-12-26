/// Parâmetros dos filtros e efeitos aplicados pelo shader de composição.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PostProcessSettings {
    pub scanline_intensity: f32,
    pub vignette_intensity: f32,
    pub bloom_intensity: f32,
    pub gamma: f32,
    pub brightness: f32,
    pub saturation: f32,
    pub bloom_threshold: f32,
    pub dithering_intensity: f32,
}

impl Default for PostProcessSettings {
    fn default() -> Self {
        Self {
            scanline_intensity: 0.0,
            vignette_intensity: 0.0,
            bloom_intensity: 0.0,
            gamma: 1.0,
            brightness: 1.0,
            saturation: 1.0,
            bloom_threshold: 0.72,
            dithering_intensity: 0.0,
        }
    }
}

impl PostProcessSettings {
    /// Limita os parâmetros a intervalos seguros antes de enviá-los à GPU.
    pub fn sanitized(self) -> Self {
        fn finite(value: f32, fallback: f32) -> f32 {
            if value.is_finite() { value } else { fallback }
        }
        Self {
            scanline_intensity: finite(self.scanline_intensity, 0.0).clamp(0.0, 1.0),
            vignette_intensity: finite(self.vignette_intensity, 0.0).clamp(0.0, 1.0),
            bloom_intensity: finite(self.bloom_intensity, 0.0).clamp(0.0, 2.0),
            gamma: finite(self.gamma, 1.0).clamp(0.1, 4.0),
            brightness: finite(self.brightness, 1.0).clamp(0.0, 3.0),
            saturation: finite(self.saturation, 1.0).clamp(0.0, 2.0),
            bloom_threshold: finite(self.bloom_threshold, 0.72).clamp(0.0, 1.0),
            dithering_intensity: finite(self.dithering_intensity, 0.0).clamp(0.0, 0.1),
        }
    }
}
