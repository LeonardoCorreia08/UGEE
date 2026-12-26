use std::time::{Duration, Instant};

use crate::RendererError;

/// Frame RGBA8 recebido de um backend de emulação ou de outro produtor.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FrameImage {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl FrameImage {
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, RendererError> {
        if width == 0 || height == 0 {
            return Err(RendererError::InvalidFrame {
                reason: "largura e altura precisam ser maiores que zero".into(),
            });
        }
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|n| n.checked_mul(4))
            .ok_or_else(|| RendererError::InvalidFrame {
                reason: "dimensões excedem o limite de endereçamento".into(),
            })?;
        if pixels.len() != expected {
            return Err(RendererError::InvalidFrame {
                reason: format!(
                    "esperados {expected} bytes RGBA8, recebidos {}",
                    pixels.len()
                ),
            });
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn from_rgba8(width: u32, height: u32, pixels: &[u8]) -> Result<Self, RendererError> {
        Self::new(width, height, pixels.to_vec())
    }

    pub fn width(&self) -> u32 {
        self.width
    }
    pub fn height(&self) -> u32 {
        self.height
    }
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }
}

/// Métricas acumuladas do ciclo de frames.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FrameStats {
    pub submitted_frames: u64,
    pub frames_per_second: f64,
    pub average_frame_time_ms: f64,
    pub last_frame_time_ms: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameTiming {
    pub frame_index: u64,
    pub delta: Duration,
    pub stats: FrameStats,
}

/// Relógio simples e monotônico para medir o loop de renderização.
pub struct FrameScheduler {
    last_frame: Option<Instant>,
    window_start: Instant,
    frames_in_window: u32,
    submitted_frames: u64,
    accumulated_frame_time: Duration,
    stats: FrameStats,
}

impl Default for FrameScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl FrameScheduler {
    pub fn new() -> Self {
        let now = Instant::now();
        Self {
            last_frame: None,
            window_start: now,
            frames_in_window: 0,
            submitted_frames: 0,
            accumulated_frame_time: Duration::ZERO,
            stats: FrameStats::default(),
        }
    }

    /// Registra a submissão de um frame e atualiza FPS/tempo médio.
    pub fn mark_submitted_at(&mut self, now: Instant) -> FrameTiming {
        let delta = self
            .last_frame
            .map(|last| now.saturating_duration_since(last))
            .unwrap_or_default();
        self.last_frame = Some(now);
        self.submitted_frames = self.submitted_frames.saturating_add(1);
        self.frames_in_window = self.frames_in_window.saturating_add(1);
        self.accumulated_frame_time += delta;
        self.stats.submitted_frames = self.submitted_frames;
        self.stats.last_frame_time_ms = delta.as_secs_f64() * 1000.0;
        if self.submitted_frames > 1 {
            self.stats.average_frame_time_ms = self.accumulated_frame_time.as_secs_f64() * 1000.0
                / (self.submitted_frames - 1) as f64;
        }
        let elapsed = now.saturating_duration_since(self.window_start);
        if elapsed >= Duration::from_secs(1) {
            self.stats.frames_per_second = self.frames_in_window as f64 / elapsed.as_secs_f64();
            self.frames_in_window = 0;
            self.window_start = now;
        }
        FrameTiming {
            frame_index: self.submitted_frames,
            delta,
            stats: self.stats,
        }
    }

    pub fn mark_submitted(&mut self) -> FrameTiming {
        self.mark_submitted_at(Instant::now())
    }
    pub fn stats(&self) -> FrameStats {
        self.stats
    }
}
