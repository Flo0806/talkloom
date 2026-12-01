//! Platform seam for audio capture. The engine only sees `AudioCapture`, `CaptureHandle` and
//! `CaptureEvent`; each OS lives in its own module.

use crossbeam_channel::Sender;
use thiserror::Error;

use crate::protocol::{Source, SourceId};

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

/// Every tap delivers interleaved f32 at this rate and channel count; backends convert.
pub const SAMPLE_RATE: u32 = 48_000;
pub const CHANNELS: u32 = 2;

pub type TapId = u32;

/// One capture node fed by one or more sources. Several sources are mixed by the platform.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TapSpec {
    pub id: TapId,
    pub sources: Vec<SourceId>,
}

#[derive(Debug)]
pub enum CaptureEvent {
    /// The full list of sources, sent whenever it changes.
    Sources(Vec<Source>),
    /// Interleaved samples, see `SAMPLE_RATE` and `CHANNELS`.
    Audio { tap: TapId, samples: Vec<f32> },
    /// The backend stopped and will send nothing more.
    Failed(CaptureError),
}

#[derive(Debug, Error)]
pub enum CaptureError {
    // Only the Windows and macOS scaffolds report this for now.
    #[cfg_attr(target_os = "linux", allow(dead_code))]
    #[error("audio capture is not supported on {0} yet")]
    Unsupported(&'static str),
    #[error("audio system: {0}")]
    AudioSystem(String),
}

/// Controls a running backend. Dropping it stops the backend.
pub trait CaptureHandle {
    /// Declares the complete set of taps that should exist; the backend creates, changes and
    /// removes taps to match.
    fn set_taps(&self, taps: Vec<TapSpec>);
}

pub trait AudioCapture {
    /// Starts the backend on its own thread. Events arrive on `events`.
    fn start(
        self: Box<Self>,
        events: Sender<CaptureEvent>,
    ) -> Result<Box<dyn CaptureHandle>, CaptureError>;
}

pub fn backend() -> Box<dyn AudioCapture> {
    #[cfg(target_os = "linux")]
    return Box::new(linux::PipeWireCapture);
    #[cfg(target_os = "macos")]
    return Box::new(macos::CoreAudioCapture);
    #[cfg(target_os = "windows")]
    return Box::new(windows::WasapiCapture);
}
