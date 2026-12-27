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
    pub contrast: f32,
    pub sharpness: f32,
    pub rgb_mask_intensity: f32,
    pub phosphor_intensity: f32,
}

impl Default for PostProcessSettings {
    fn default() -> Self {
        Self::original()
    }
}

impl PostProcessSettings {
    pub const fn original() -> Self {
        Self {
            scanline_intensity: 0.0,
            vignette_intensity: 0.0,
            bloom_intensity: 0.0,
            gamma: 1.0,
            brightness: 1.0,
            saturation: 1.0,
            bloom_threshold: 0.72,
            dithering_intensity: 0.0,
            contrast: 1.0,
            sharpness: 0.0,
            rgb_mask_intensity: 0.0,
            phosphor_intensity: 0.0,
        }
    }

    /// Perfil HD: ajustes moderados; a reconstrução neural 2x/4x é aplicada pelo Bloco 6.
    pub const fn enhanced_hd() -> Self {
        Self {
            scanline_intensity: 0.0,
            vignette_intensity: 0.0,
            bloom_intensity: 0.04,
            gamma: 0.98,
            brightness: 1.035,
            saturation: 1.08,
            bloom_threshold: 0.82,
            dithering_intensity: 0.0,
            contrast: 1.08,
            sharpness: 0.28,
            rgb_mask_intensity: 0.0,
            phosphor_intensity: 0.0,
        }
    }

    /// CRT com scanlines, máscara RGB, leve vinheta, bloom e resposta de fósforo.
    pub const fn crt_classic() -> Self {
        Self {
            scanline_intensity: 0.68,
            vignette_intensity: 0.18,
            bloom_intensity: 0.34,
            gamma: 1.08,
            brightness: 1.01,
            saturation: 0.96,
            bloom_threshold: 0.64,
            dithering_intensity: 0.006,
            contrast: 1.06,
            sharpness: 0.0,
            rgb_mask_intensity: 0.34,
            phosphor_intensity: 0.22,
        }
    }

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
            contrast: finite(self.contrast, 1.0).clamp(0.0, 2.0),
            sharpness: finite(self.sharpness, 0.0).clamp(0.0, 2.0),
            rgb_mask_intensity: finite(self.rgb_mask_intensity, 0.0).clamp(0.0, 1.0),
            phosphor_intensity: finite(self.phosphor_intensity, 0.0).clamp(0.0, 1.0),
        }
    }
}
