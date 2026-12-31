use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub enum AiRequest {
    Diagnostics,
    ListModels,
    AgeOpen {
        rom_sha256: String,
        core: String,
        authorized_assets: bool,
        scale: u8,
        neural: bool,
        budget_ms: f64,
        memory_bytes: u64,
        cache_path: Option<String>,
        disk_bytes: u64,
    },
    AgeStatus,
    AgeClose,
    AgeFrame {
        input_path: String,
        output_path: String,
        width: u32,
        height: u32,
        profile: String,
    },
    Upscale {
        input_path: String,
        output_path: String,
        width: u32,
        height: u32,
        scale: u8,
        model_id: String,
        preserve_pixel_art: bool,
        tile_size: u32,
        device: String,
    },
    ReconstructTexture {
        input_path: String,
        output_path: String,
        width: u32,
        height: u32,
        scale: u8,
        model_id: String,
        preserve_pixel_art: bool,
        tile_size: u32,
        strength: f32,
        device: String,
    },
    Enhance {
        input_path: String,
        output_path: String,
        width: u32,
        height: u32,
        contrast: f32,
        color: f32,
        sharpness: f32,
        denoise_radius: f32,
        device: String,
    },
    TrainSuperResolution {
        dataset_dir: String,
        output_model_id: String,
        initial_model_id: Option<String>,
        scale: u8,
        epochs: u32,
        patch_size: u32,
        batch_size: u32,
        learning_rate: f64,
        seed: u64,
        device: String,
    },
}

#[derive(Debug, Deserialize)]
pub(crate) struct WorkerResponse {
    pub id: u64,
    pub ok: bool,
    #[serde(default)]
    pub result: Option<Value>,
    #[serde(default)]
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub enum FrameOperation {
    Age {
        profile: ugee_renderer::VisualProfile,
    },
    Upscale {
        scale: u8,
        model_id: String,
        preserve_pixel_art: bool,
        tile_size: u32,
        device: String,
    },
    ReconstructTexture {
        scale: u8,
        model_id: String,
        preserve_pixel_art: bool,
        tile_size: u32,
        strength: f32,
        device: String,
    },
    Enhance {
        contrast: f32,
        color: f32,
        sharpness: f32,
        denoise_radius: f32,
        device: String,
    },
}

impl Default for FrameOperation {
    fn default() -> Self {
        Self::Upscale {
            scale: 2,
            model_id: "baseline:bicubic".into(),
            preserve_pixel_art: false,
            tile_size: 128,
            device: "auto".into(),
        }
    }
}

pub(crate) fn frame_request(
    operation: FrameOperation,
    input_path: String,
    output_path: String,
    width: u32,
    height: u32,
) -> AiRequest {
    match operation {
        FrameOperation::Age { profile } => AiRequest::AgeFrame {
            input_path,
            output_path,
            width,
            height,
            profile: profile.id().into(),
        },
        FrameOperation::Upscale {
            scale,
            model_id,
            preserve_pixel_art,
            tile_size,
            device,
        } => AiRequest::Upscale {
            input_path,
            output_path,
            width,
            height,
            scale,
            model_id,
            preserve_pixel_art,
            tile_size,
            device,
        },
        FrameOperation::ReconstructTexture {
            scale,
            model_id,
            preserve_pixel_art,
            tile_size,
            strength,
            device,
        } => AiRequest::ReconstructTexture {
            input_path,
            output_path,
            width,
            height,
            scale,
            model_id,
            preserve_pixel_art,
            tile_size,
            strength,
            device,
        },
        FrameOperation::Enhance {
            contrast,
            color,
            sharpness,
            denoise_radius,
            device,
        } => AiRequest::Enhance {
            input_path,
            output_path,
            width,
            height,
            contrast,
            color,
            sharpness,
            denoise_radius,
            device,
        },
    }
}
