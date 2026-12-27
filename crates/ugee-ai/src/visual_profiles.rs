use serde_json::Value;
use ugee_renderer::{FrameImage, VisualProfile};

use crate::{AiError, AiRequest, AiRuntime, FrameOperation};

/// Resultado explícito da aplicação de um perfil do Bloco 5/6.
/// `ai_applied` só fica true quando foi encontrado e executado um modelo treinado
/// e registrado especificamente para pixel art.
pub struct AiVisualProfileResult {
    pub frame: FrameImage,
    pub profile: VisualProfile,
    pub ai_applied: bool,
    pub model_id: Option<String>,
    pub fallback_reason: Option<String>,
    pub requires_game_assets: bool,
}

impl AiRuntime {
    /// Processa a etapa de IA apropriada ao perfil visual.
    /// Deve ser chamado fora do thread de renderização para não bloquear o frame loop.
    pub fn process_visual_profile(
        &self,
        frame: &FrameImage,
        profile: VisualProfile,
        scale: u8,
        device: impl Into<String>,
    ) -> Result<AiVisualProfileResult, AiError> {
        let device = device.into();
        match profile {
            VisualProfile::Original | VisualProfile::CrtClassic => Ok(AiVisualProfileResult {
                frame: frame.clone(),
                profile,
                ai_applied: false,
                model_id: None,
                fallback_reason: Some(
                    "este perfil é processado pelo renderer wgpu, não por IA".into(),
                ),
                requires_game_assets: false,
            }),
            VisualProfile::Evolution => Ok(AiVisualProfileResult {
                frame: frame.clone(),
                profile,
                ai_applied: false,
                model_id: None,
                fallback_reason: Some(
                    "a remasterização exige um pacote de sprites e cenários específico do jogo"
                        .into(),
                ),
                requires_game_assets: true,
            }),
            VisualProfile::EnhancedHd => {
                if !matches!(scale, 2 | 4) {
                    return Err(AiError::InvalidConfiguration(
                        "Aprimorado HD aceita super-resolução 2x ou 4x".into(),
                    ));
                }
                let models = self.request(AiRequest::ListModels)?;
                let selected = select_pixel_art_model(&models, scale);
                let (model_id, preserve_pixel_art, fallback_reason) = match selected {
                    Some(id) => (id, false, None),
                    None => (
                        "baseline:nearest".to_owned(),
                        true,
                        Some("nenhum modelo neural pixel_art compatível está registrado; usando upscale nearest sem inventar detalhes".into()),
                    ),
                };
                let upscaled = self
                    .submit_frame(
                        frame,
                        FrameOperation::Upscale {
                            scale,
                            model_id: model_id.clone(),
                            preserve_pixel_art,
                            tile_size: 128,
                            device: device.clone(),
                        },
                    )?
                    .wait()?;
                // Correção leve de imagem depois do upscale; não remove a grade de pixels.
                let enhanced = self
                    .submit_frame(
                        &upscaled,
                        FrameOperation::Enhance {
                            contrast: 1.04,
                            color: 1.05,
                            sharpness: 1.08,
                            denoise_radius: 0.0,
                            device,
                        },
                    )?
                    .wait()?;
                Ok(AiVisualProfileResult {
                    frame: enhanced,
                    profile,
                    ai_applied: !preserve_pixel_art,
                    model_id: if preserve_pixel_art {
                        None
                    } else {
                        Some(model_id)
                    },
                    fallback_reason,
                    requires_game_assets: false,
                })
            }
        }
    }
}

/// Escolhe apenas checkpoints explicitamente marcados como pixel_art e com escala exata.
pub(crate) fn select_pixel_art_model(models: &Value, scale: u8) -> Option<String> {
    models
        .get("models")?
        .as_array()?
        .iter()
        .find(|entry| {
            entry.get("available").and_then(Value::as_bool) == Some(true)
                && entry.get("content_type").and_then(Value::as_str) == Some("pixel_art")
                && entry.get("scale").and_then(Value::as_u64) == Some(u64::from(scale))
        })
        .and_then(|entry| entry.get("id"))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

#[cfg(test)]
mod tests {
    use super::select_pixel_art_model;
    use serde_json::json;

    #[test]
    fn seleciona_modelo_apenas_se_for_pixel_art_e_escala_compativel() {
        let models = json!({"models": [
            {"id":"general-x2", "available":true, "content_type":"photographic", "scale":2},
            {"id":"pixel-art-x4", "available":true, "content_type":"pixel_art", "scale":4},
            {"id":"pixel-art-x2-missing", "available":false, "content_type":"pixel_art", "scale":2},
            {"id":"pixel-art-x2", "available":true, "content_type":"pixel_art", "scale":2}
        ]});
        assert_eq!(
            select_pixel_art_model(&models, 2).as_deref(),
            Some("pixel-art-x2")
        );
        assert_eq!(
            select_pixel_art_model(&models, 4).as_deref(),
            Some("pixel-art-x4")
        );
    }

    #[test]
    fn nao_seleciona_modelo_generico_ou_inexistente() {
        let models = json!({"models": [
            {"id":"general-x2", "available":true, "content_type":"photographic", "scale":2}
        ]});
        assert_eq!(select_pixel_art_model(&models, 2), None);
        assert_eq!(select_pixel_art_model(&json!({"models": []}), 2), None);
    }
}
