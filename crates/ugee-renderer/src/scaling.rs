/// Política de ajuste da imagem de origem à área de destino.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ScaleMode {
    /// Preserva a proporção e ocupa a maior área possível sem cortar a imagem.
    #[default]
    Fit,
    /// Preenche todo o destino, podendo alterar a proporção.
    Stretch,
    /// Usa múltiplos inteiros da resolução original; abaixo de 1x recua para Fit.
    Integer,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PixelViewport {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

pub fn calculate_viewport(
    source_width: u32,
    source_height: u32,
    target_width: u32,
    target_height: u32,
    mode: ScaleMode,
) -> PixelViewport {
    let tw = target_width.max(1);
    let th = target_height.max(1);
    let sw = source_width.max(1);
    let sh = source_height.max(1);
    if mode == ScaleMode::Stretch {
        return PixelViewport {
            x: 0,
            y: 0,
            width: tw,
            height: th,
        };
    }
    let sx = tw as f64 / sw as f64;
    let sy = th as f64 / sh as f64;
    let scale = match mode {
        ScaleMode::Fit => sx.min(sy),
        ScaleMode::Integer => {
            let integer = sx.min(sy).floor();
            if integer >= 1.0 { integer } else { sx.min(sy) }
        }
        ScaleMode::Stretch => unreachable!(),
    };
    let width = ((sw as f64 * scale).floor() as u32).clamp(1, tw);
    let height = ((sh as f64 * scale).floor() as u32).clamp(1, th);
    PixelViewport {
        x: (tw - width) / 2,
        y: (th - height) / 2,
        width,
        height,
    }
}
