use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, error::Error, fmt, fs, path::Path};

const MAX_MANIFEST_BYTES: usize = 4 * 1024 * 1024;
const MAX_SPRITES: usize = 4096;

/// Manifesto de uma atlas de sprites produzido pelas ferramentas do Bloco 6.
/// `texture` é o logical_id do asset (por exemplo `assets/atlas.png`) no
/// PackageManager do Bloco 7; resolva-o antes de abrir os bytes da textura.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpriteAtlasManifest {
    pub format: String,
    pub format_version: u32,
    pub texture: String,
    #[serde(default)]
    pub texture_sha256: Option<String>,
    pub width: u32,
    pub height: u32,
    pub sprites: Vec<SpriteFrame>,
}

/// Região de um sprite dentro da atlas. O pivô usa coordenadas normalizadas [0, 1].
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpriteFrame {
    pub id: String,
    #[serde(default)]
    pub source: Option<String>,
    #[serde(default)]
    pub animation: Option<String>,
    #[serde(default)]
    pub frame_index: Option<u32>,
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub pivot_x: f32,
    pub pivot_y: f32,
    #[serde(default)]
    pub source_sha256: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SpriteAtlasError {
    Io(String),
    InvalidJson(String),
    InvalidManifest(String),
    SpriteNotFound(String),
}

impl fmt::Display for SpriteAtlasError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(reason) => write!(f, "falha ao ler atlas de sprites: {reason}"),
            Self::InvalidJson(reason) => write!(f, "JSON da atlas inválido: {reason}"),
            Self::InvalidManifest(reason) => write!(f, "manifesto de sprites inválido: {reason}"),
            Self::SpriteNotFound(id) => write!(f, "sprite não encontrado: {id}"),
        }
    }
}

impl Error for SpriteAtlasError {}

impl SpriteAtlasManifest {
    pub const FORMAT: &'static str = "ugee-sprite-atlas";
    pub const FORMAT_VERSION: u32 = 1;

    pub fn from_json_str(source: &str) -> Result<Self, SpriteAtlasError> {
        if source.len() > MAX_MANIFEST_BYTES {
            return Err(SpriteAtlasError::InvalidManifest(format!(
                "manifesto excede o limite de {} bytes",
                MAX_MANIFEST_BYTES
            )));
        }
        let manifest: Self = serde_json::from_str(source)
            .map_err(|error| SpriteAtlasError::InvalidJson(error.to_string()))?;
        manifest.validate()?;
        Ok(manifest)
    }

    pub fn load(path: impl AsRef<Path>) -> Result<Self, SpriteAtlasError> {
        let path = path.as_ref();
        let metadata =
            fs::metadata(path).map_err(|error| SpriteAtlasError::Io(error.to_string()))?;
        if metadata.len() > MAX_MANIFEST_BYTES as u64 {
            return Err(SpriteAtlasError::InvalidManifest(format!(
                "manifesto excede o limite de {} bytes",
                MAX_MANIFEST_BYTES
            )));
        }
        let source =
            fs::read_to_string(path).map_err(|error| SpriteAtlasError::Io(error.to_string()))?;
        Self::from_json_str(&source)
    }

    pub fn validate(&self) -> Result<(), SpriteAtlasError> {
        if self.format != Self::FORMAT {
            return Err(SpriteAtlasError::InvalidManifest(format!(
                "format deve ser '{}'",
                Self::FORMAT
            )));
        }
        if self.format_version != Self::FORMAT_VERSION {
            return Err(SpriteAtlasError::InvalidManifest(format!(
                "formatVersion não suportada: {}",
                self.format_version
            )));
        }
        if self.width == 0 || self.height == 0 {
            return Err(SpriteAtlasError::InvalidManifest(
                "dimensões da atlas precisam ser maiores que zero".into(),
            ));
        }
        if u64::from(self.width) * u64::from(self.height) > 64_000_000 {
            return Err(SpriteAtlasError::InvalidManifest(
                "atlas excede o limite de 64 milhões de pixels".into(),
            ));
        }
        validate_relative_path(&self.texture)?;
        if let Some(hash) = &self.texture_sha256 {
            validate_sha256("textureSha256", hash)?;
        }
        if self.sprites.is_empty() {
            return Err(SpriteAtlasError::InvalidManifest(
                "a atlas precisa conter ao menos um sprite".into(),
            ));
        }
        if self.sprites.len() > MAX_SPRITES {
            return Err(SpriteAtlasError::InvalidManifest(format!(
                "a atlas suporta no máximo {MAX_SPRITES} sprites por manifesto"
            )));
        }

        let mut ids = BTreeSet::new();
        for sprite in &self.sprites {
            if sprite.id.trim().is_empty() || !ids.insert(sprite.id.to_ascii_lowercase()) {
                return Err(SpriteAtlasError::InvalidManifest(format!(
                    "id vazio ou duplicado: '{}'",
                    sprite.id
                )));
            }
            if sprite.width == 0 || sprite.height == 0 {
                return Err(SpriteAtlasError::InvalidManifest(format!(
                    "dimensões inválidas no sprite '{}'",
                    sprite.id
                )));
            }
            let right = sprite.x.checked_add(sprite.width).ok_or_else(|| {
                SpriteAtlasError::InvalidManifest(format!(
                    "coordenada X excede o limite no sprite '{}'",
                    sprite.id
                ))
            })?;
            let bottom = sprite.y.checked_add(sprite.height).ok_or_else(|| {
                SpriteAtlasError::InvalidManifest(format!(
                    "coordenada Y excede o limite no sprite '{}'",
                    sprite.id
                ))
            })?;
            if right > self.width || bottom > self.height {
                return Err(SpriteAtlasError::InvalidManifest(format!(
                    "sprite '{}' ultrapassa os limites da atlas",
                    sprite.id
                )));
            }
            if !sprite.pivot_x.is_finite()
                || !sprite.pivot_y.is_finite()
                || !(0.0..=1.0).contains(&sprite.pivot_x)
                || !(0.0..=1.0).contains(&sprite.pivot_y)
            {
                return Err(SpriteAtlasError::InvalidManifest(format!(
                    "pivô fora do intervalo [0, 1] no sprite '{}'",
                    sprite.id
                )));
            }
            if let Some(source) = &sprite.source {
                if source.trim().is_empty() {
                    return Err(SpriteAtlasError::InvalidManifest(format!(
                        "source vazio no sprite '{}'",
                        sprite.id
                    )));
                }
            }
            match (&sprite.animation, sprite.frame_index) {
                (Some(animation), Some(_)) if !animation.trim().is_empty() => {}
                (None, None) => {}
                _ => {
                    return Err(SpriteAtlasError::InvalidManifest(format!(
                        "animation e frameIndex precisam ser válidos e informados juntos no sprite '{}'",
                        sprite.id
                    )));
                }
            }
            if let Some(hash) = &sprite.source_sha256 {
                validate_sha256("sourceSha256", hash)?;
            }
        }

        let mut animation_frames = BTreeSet::new();
        for sprite in &self.sprites {
            if let (Some(animation), Some(frame_index)) = (&sprite.animation, sprite.frame_index) {
                let key = (animation.to_ascii_lowercase(), frame_index);
                if !animation_frames.insert(key) {
                    return Err(SpriteAtlasError::InvalidManifest(format!(
                        "frameIndex duplicado na animação '{}'",
                        animation
                    )));
                }
            }
        }

        // Sprites da mesma atlas não podem ocupar a mesma área. Isso detecta
        // erros de empacotamento antes que apareçam como frames misturados.
        for (index, left) in self.sprites.iter().enumerate() {
            let left_right = left.x + left.width;
            let left_bottom = left.y + left.height;
            for right in self.sprites.iter().skip(index + 1) {
                let right_edge = right.x + right.width;
                let right_bottom = right.y + right.height;
                let overlaps = left.x < right_edge
                    && right.x < left_right
                    && left.y < right_bottom
                    && right.y < left_bottom;
                if overlaps {
                    return Err(SpriteAtlasError::InvalidManifest(format!(
                        "sprites '{}' e '{}' se sobrepõem",
                        left.id, right.id
                    )));
                }
            }
        }
        Ok(())
    }

    pub fn validate_texture_dimensions(
        &self,
        texture_width: u32,
        texture_height: u32,
    ) -> Result<(), SpriteAtlasError> {
        if self.width != texture_width || self.height != texture_height {
            return Err(SpriteAtlasError::InvalidManifest(format!(
                "dimensão declarada {}x{} diverge da textura {}x{}",
                self.width, self.height, texture_width, texture_height
            )));
        }
        Ok(())
    }

    pub fn sprite(&self, id: &str) -> Option<&SpriteFrame> {
        self.sprites
            .iter()
            .find(|sprite| sprite.id.eq_ignore_ascii_case(id))
    }

    pub fn animation_frames(&self, animation: &str) -> Vec<&SpriteFrame> {
        let mut frames = self
            .sprites
            .iter()
            .filter(|sprite| {
                sprite
                    .animation
                    .as_deref()
                    .is_some_and(|name| name.eq_ignore_ascii_case(animation))
            })
            .collect::<Vec<_>>();
        frames.sort_by_key(|sprite| sprite.frame_index.unwrap_or(u32::MAX));
        frames
    }

    /// Localiza um frame pelo nome da animação e índice zero-based.
    pub fn animation_frame(&self, animation: &str, frame_index: u32) -> Option<&SpriteFrame> {
        self.sprites.iter().find(|sprite| {
            sprite
                .animation
                .as_deref()
                .is_some_and(|name| name.eq_ignore_ascii_case(animation))
                && sprite.frame_index == Some(frame_index)
        })
    }

    pub fn require_sprite(&self, id: &str) -> Result<&SpriteFrame, SpriteAtlasError> {
        self.sprite(id)
            .ok_or_else(|| SpriteAtlasError::SpriteNotFound(id.to_owned()))
    }
}

impl SpriteFrame {
    /// UVs normalizadas em ordem [u_min, v_min, u_max, v_max], origem no topo.
    pub fn uv_rect(
        &self,
        atlas_width: u32,
        atlas_height: u32,
    ) -> Result<[f32; 4], SpriteAtlasError> {
        if atlas_width == 0 || atlas_height == 0 || self.width == 0 || self.height == 0 {
            return Err(SpriteAtlasError::InvalidManifest(
                "dimensões da atlas e do sprite precisam ser maiores que zero para calcular UV"
                    .into(),
            ));
        }
        let right = self.x.checked_add(self.width).ok_or_else(|| {
            SpriteAtlasError::InvalidManifest("coordenada X excede o limite ao calcular UV".into())
        })?;
        let bottom = self.y.checked_add(self.height).ok_or_else(|| {
            SpriteAtlasError::InvalidManifest("coordenada Y excede o limite ao calcular UV".into())
        })?;
        if right > atlas_width || bottom > atlas_height {
            return Err(SpriteAtlasError::InvalidManifest(
                "sprite ultrapassa os limites da atlas ao calcular UV".into(),
            ));
        }
        // Usa o centro dos texels extremos. Isso impede que o filtro Linear
        // misture pixels transparentes ou vizinhos entre sprites do atlas.
        let half_texel_x = 0.5 / atlas_width as f32;
        let half_texel_y = 0.5 / atlas_height as f32;
        Ok([
            self.x as f32 / atlas_width as f32 + half_texel_x,
            self.y as f32 / atlas_height as f32 + half_texel_y,
            right as f32 / atlas_width as f32 - half_texel_x,
            bottom as f32 / atlas_height as f32 - half_texel_y,
        ])
    }
}

fn validate_relative_path(value: &str) -> Result<(), SpriteAtlasError> {
    let path = Path::new(value);
    if value.trim().is_empty()
        || value.contains('\\')
        || value.contains(':')
        || path.is_absolute()
        || path
            .components()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Err(SpriteAtlasError::InvalidManifest(format!(
            "caminho de textura precisa ser relativo e seguro: '{value}'"
        )));
    }
    Ok(())
}

fn validate_sha256(field: &str, value: &str) -> Result<(), SpriteAtlasError> {
    if value.len() != 64 || !value.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return Err(SpriteAtlasError::InvalidManifest(format!(
            "{field} precisa conter 64 caracteres hexadecimais"
        )));
    }
    Ok(())
}
