//! Planned: Core Audio process taps (macOS 14.4+).

use crossbeam_channel::Sender;

use super::{AudioCapture, CaptureError, CaptureEvent, CaptureHandle};

pub struct CoreAudioCapture;

impl AudioCapture for CoreAudioCapture {
    fn start(
        self: Box<Self>,
        _events: Sender<CaptureEvent>,
    ) -> Result<Box<dyn CaptureHandle>, CaptureError> {
        Err(CaptureError::Unsupported("macOS"))
    }
}
