//! Planned: WASAPI process loopback (Windows 10 2004+).

use crossbeam_channel::Sender;

use super::{AudioCapture, CaptureError, CaptureEvent, CaptureHandle};

pub struct WasapiCapture;

impl AudioCapture for WasapiCapture {
    fn start(
        self: Box<Self>,
        _events: Sender<CaptureEvent>,
    ) -> Result<Box<dyn CaptureHandle>, CaptureError> {
        Err(CaptureError::Unsupported("Windows"))
    }
}
