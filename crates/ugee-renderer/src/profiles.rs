use crate::{PostProcessSettings, ScaleMode, TextureFilter};

/// Perfis gráficos oficiais do UGEE. O perfil Evolução depende de assets
/// específicos por jogo; ele nunca deve ser tratado como um filtro genérico.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "snake_case")]
pub enum VisualProfile {
    #[default]
    Original,
    #[serde(rename = "aprimorado_hd", alias = "enhanced_hd")]
    EnhancedHd,
    #[serde(alias = "crt")]
    CrtClassic,
    #[serde(alias = "evolucao")]
    Evolution,
}

impl VisualProfile {
    pub const ALL: [Self; 4] = [
        Self::Original,
        Self::EnhancedHd,
        Self::CrtClassic,
        Self::Evolution,
    ];

    pub const fn id(self) -> &'static str {
        match self {
            Self::Original => "original",
            Self::EnhancedHd => "aprimorado_hd",
            Self::CrtClassic => "crt_classic",
            Self::Evolution => "evolution",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Original => "Original",
            Self::EnhancedHd => "Aprimorado HD",
            Self::CrtClassic => "CRT Clássico",
            Self::Evolution => "Evolução",
        }
    }

    pub const fn preset(self) -> VisualProfilePreset {
        match self {
            Self::Original => VisualProfilePreset {
                texture_filter: TextureFilter::Nearest,
                scale_mode: ScaleMode::Integer,
                post_process: PostProcessSettings::original(),
                recommended_ai_scale: None,
                preserve_pixel_art: true,
                requires_game_assets: false,
            },
            Self::EnhancedHd => VisualProfilePreset {
                texture_filter: TextureFilter::Nearest,
                scale_mode: ScaleMode::Fit,
                post_process: PostProcessSettings::enhanced_hd(),
                recommended_ai_scale: Some(2),
                preserve_pixel_art: true,
                requires_game_assets: false,
            },
            Self::CrtClassic => VisualProfilePreset {
                texture_filter: TextureFilter::Nearest,
                scale_mode: ScaleMode::Integer,
                post_process: PostProcessSettings::crt_classic(),
                recommended_ai_scale: None,
                preserve_pixel_art: true,
                requires_game_assets: false,
            },
            Self::Evolution => VisualProfilePreset {
                texture_filter: TextureFilter::Linear,
                scale_mode: ScaleMode::Fit,
                post_process: PostProcessSettings::original(),
                recommended_ai_scale: None,
                preserve_pixel_art: false,
                requires_game_assets: true,
            },
        }
    }

    pub fn from_id(id: &str) -> Option<Self> {
        match id {
            "original" => Some(Self::Original),
            "aprimorado_hd" | "enhanced_hd" => Some(Self::EnhancedHd),
            "crt_classic" | "crt" => Some(Self::CrtClassic),
            "evolution" | "evolucao" => Some(Self::Evolution),
            _ => None,
        }
    }
}

/// Configuração de apresentação e política de IA associada a um perfil.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VisualProfilePreset {
    pub texture_filter: TextureFilter,
    pub scale_mode: ScaleMode,
    pub post_process: PostProcessSettings,
    /// Escala recomendada para o Bloco 6. A execução neural depende de modelo registrado.
    pub recommended_ai_scale: Option<u8>,
    pub preserve_pixel_art: bool,
    /// Se true, o jogo precisa fornecer um pacote de sprites/cenários remasterizados.
    pub requires_game_assets: bool,
}
