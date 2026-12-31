//! Opt-in AGE bridge: one in-flight frame; no inference or file I/O on producer.
use crate::{AiError, AiRequest, AiRuntime, AiRuntimeConfig, FrameOperation};
use std::{
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread::{self, JoinHandle},
};
use ugee_renderer::{FrameImage, VisualProfile};

pub struct AgeResult {
    pub sequence: u64,
    pub profile: VisualProfile,
    pub frame: FrameImage,
}

struct Work {
    sequence: u64,
    profile: VisualProfile,
    frame: FrameImage,
}

/// The host renders the original when an exact-sequence result is unavailable.
/// This is a software-frame bridge, not an implicit RetroArch plugin.
pub struct AgeSession {
    sender: Option<SyncSender<Work>>,
    results: Receiver<Result<AgeResult, AiError>>,
    worker: Option<JoinHandle<()>>,
    pending: bool,
}

impl AgeSession {
    /// Initialize outside the render loop.
    pub fn start(config: AiRuntimeConfig, open: AiRequest) -> Result<Self, AiError> {
        if !matches!(
            &open,
            AiRequest::AgeOpen {
                authorized_assets: true,
                ..
            }
        ) {
            return Err(AiError::InvalidConfiguration(
                "AGE requires an authorized AgeOpen".into(),
            ));
        }
        let runtime = AiRuntime::start(config)?;
        runtime.request(open)?;
        let (sender, work) = mpsc::sync_channel::<Work>(1);
        let (output, results) = mpsc::sync_channel(1);
        let worker = thread::Builder::new()
            .name("ugee-age-bridge".into())
            .spawn(move || {
                while let Ok(job) = work.recv() {
                    let result = runtime
                        .submit_frame(
                            &job.frame,
                            FrameOperation::Age {
                                profile: job.profile,
                            },
                        )
                        .and_then(|job| job.wait())
                        .map(|frame| AgeResult {
                            sequence: job.sequence,
                            profile: job.profile,
                            frame,
                        });
                    if output.send(result).is_err() {
                        break;
                    }
                }
                let _ = runtime.request(AiRequest::AgeClose);
            })
            .map_err(AiError::Io)?;
        Ok(Self {
            sender: Some(sender),
            results,
            worker: Some(worker),
            pending: false,
        })
    }

    /// Returns false under backpressure or for profiles that bypass AGE.
    pub fn try_submit(
        &mut self,
        sequence: u64,
        profile: VisualProfile,
        frame: FrameImage,
    ) -> Result<bool, AiError> {
        if self.pending || matches!(profile, VisualProfile::Original | VisualProfile::CrtClassic) {
            return Ok(false);
        }
        let sender = self.sender.as_ref().ok_or(AiError::WorkerDisconnected)?;
        match sender.try_send(Work {
            sequence,
            profile,
            frame,
        }) {
            Ok(()) => {
                self.pending = true;
                Ok(true)
            }
            Err(mpsc::TrySendError::Full(_)) => Ok(false),
            Err(mpsc::TrySendError::Disconnected(_)) => Err(AiError::WorkerDisconnected),
        }
    }

    pub fn poll(&mut self) -> Result<Option<AgeResult>, AiError> {
        match self.results.try_recv() {
            Ok(result) => {
                self.pending = false;
                result.map(Some)
            }
            Err(TryRecvError::Empty) => Ok(None),
            Err(TryRecvError::Disconnected) => Err(AiError::WorkerDisconnected),
        }
    }

    /// May wait for active inference, call only outside the render thread.
    pub fn close(mut self) {
        self.sender.take();
        if let Some(worker) = self.worker.take() {
            let _ = worker.join();
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub enum SoftwarePixelFormat {
    Xrgb8888,
    Rgb565,
    Rgb1555,
    Rgba8,
}

/// Native-endian Libretro software callback formats with row pitch.
/// None denotes a duplicate frame; hardware frame handles are not slices.
pub fn decode_software_frame(
    data: Option<&[u8]>,
    width: u32,
    height: u32,
    pitch: usize,
    format: SoftwarePixelFormat,
) -> Result<Option<FrameImage>, AiError> {
    let Some(data) = data else {
        return Ok(None);
    };
    let (w, h) = (width as usize, height as usize);
    let bpp = match format {
        SoftwarePixelFormat::Xrgb8888 | SoftwarePixelFormat::Rgba8 => 4,
        _ => 2,
    };
    if w == 0
        || h == 0
        || w.checked_mul(h).is_none_or(|n| n > 4_000_000)
        || w.checked_mul(bpp).is_none_or(|n| n > pitch)
        || pitch.checked_mul(h) != Some(data.len())
        || data.len() > 64 * 1024 * 1024
    {
        return Err(AiError::InvalidFrame(
            "invalid software video dimensions/pitch".into(),
        ));
    }
    let mut rgba = Vec::with_capacity(w * h * 4);
    for row in data.chunks_exact(pitch) {
        for px in row[..w * bpp].chunks_exact(bpp) {
            let pixel = match format {
                SoftwarePixelFormat::Rgba8 => [px[0], px[1], px[2], px[3]],
                SoftwarePixelFormat::Xrgb8888 => {
                    let v = u32::from_ne_bytes([px[0], px[1], px[2], px[3]]);
                    [(v >> 16) as u8, (v >> 8) as u8, v as u8, 255]
                }
                SoftwarePixelFormat::Rgb565 | SoftwarePixelFormat::Rgb1555 => {
                    let v = u16::from_ne_bytes([px[0], px[1]]);
                    let (shift, green) = if matches!(format, SoftwarePixelFormat::Rgb565) {
                        (11, 63)
                    } else {
                        (10, 31)
                    };
                    [
                        ((((v >> shift) & 31) * 255 + 15) / 31) as u8,
                        ((((v >> 5) & green) * 255 + green / 2) / green) as u8,
                        (((v & 31) * 255 + 15) / 31) as u8,
                        255,
                    ]
                }
            };
            rgba.extend_from_slice(&pixel);
        }
    }
    FrameImage::new(width, height, rgba)
        .map(Some)
        .map_err(|e| AiError::InvalidFrame(e.to_string()))
}
