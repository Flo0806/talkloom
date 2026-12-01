//! FLAC files via libFLAC (built and linked statically, nothing to install).

mod repair;

use std::{ffi::CString, path::Path, ptr};

use libflac_sys as sys;
use thiserror::Error;

pub use repair::repair;

/// 24 bit keeps the full quality of the f32 we capture for any real-world level.
const BITS: u32 = 24;
const FULL_SCALE: f32 = ((1 << (BITS - 1)) - 1) as f32;

#[derive(Debug, Error)]
pub enum FlacError {
    #[error("cannot create {0}")]
    Create(String),
    #[error("cannot write audio")]
    Write,
    #[error("cannot read {0}")]
    Read(String),
}

/// Streams samples into a FLAC file. `finish` writes the final header; `Drop` finishes too,
/// so even an unwinding panic leaves a complete file.
pub struct Encoder {
    raw: *mut sys::FLAC__StreamEncoder,
    channels: u32,
    scratch: Vec<i32>,
    finished: bool,
}

impl Encoder {
    pub fn create(
        path: &Path,
        sample_rate: u32,
        channels: u32,
        bits: u32,
    ) -> Result<Self, FlacError> {
        let fail = || FlacError::Create(path.display().to_string());
        let c_path = path
            .to_str()
            .and_then(|p| CString::new(p).ok())
            .ok_or_else(fail)?;
        // SAFETY: the encoder is configured before init and owned by `Self` until `finish`.
        unsafe {
            let raw = sys::FLAC__stream_encoder_new();
            if raw.is_null() {
                return Err(fail());
            }
            let encoder = Self {
                raw,
                channels,
                scratch: Vec::new(),
                finished: false,
            };
            let configured = sys::FLAC__stream_encoder_set_channels(raw, channels) != 0
                && sys::FLAC__stream_encoder_set_bits_per_sample(raw, bits) != 0
                && sys::FLAC__stream_encoder_set_sample_rate(raw, sample_rate) != 0
                && sys::FLAC__stream_encoder_set_compression_level(raw, 5) != 0;
            let status =
                sys::FLAC__stream_encoder_init_file(raw, c_path.as_ptr(), None, ptr::null_mut());
            if !configured || status != sys::FLAC__STREAM_ENCODER_INIT_STATUS_OK {
                return Err(fail());
            }
            Ok(encoder)
        }
    }

    /// Opens a file for interleaved f32 samples, stored as 24 bit.
    pub fn create_float(path: &Path, sample_rate: u32, channels: u32) -> Result<Self, FlacError> {
        Self::create(path, sample_rate, channels, BITS)
    }

    pub fn write_float(&mut self, samples: &[f32]) -> Result<(), FlacError> {
        self.scratch.clear();
        self.scratch.extend(
            samples
                .iter()
                .map(|s| (s.clamp(-1.0, 1.0) * FULL_SCALE).round() as i32),
        );
        let frames = (self.scratch.len() / self.channels as usize) as u32;
        // SAFETY: `scratch` holds `frames * channels` samples.
        let ok = unsafe {
            sys::FLAC__stream_encoder_process_interleaved(self.raw, self.scratch.as_ptr(), frames)
        };
        if ok == 0 {
            Err(FlacError::Write)
        } else {
            Ok(())
        }
    }

    /// One slice per channel, each with `frames` samples, as libFLAC's decoder hands them out.
    ///
    /// # Safety
    /// `channels` must point to `self.channels` valid pointers with `frames` samples each.
    pub unsafe fn write_planar(
        &mut self,
        channels: *const *const i32,
        frames: u32,
    ) -> Result<(), FlacError> {
        let ok = unsafe { sys::FLAC__stream_encoder_process(self.raw, channels, frames) };
        if ok == 0 {
            Err(FlacError::Write)
        } else {
            Ok(())
        }
    }

    pub fn finish(mut self) -> Result<(), FlacError> {
        self.finish_inner()
    }

    fn finish_inner(&mut self) -> Result<(), FlacError> {
        if self.finished {
            return Ok(());
        }
        self.finished = true;
        // SAFETY: called once; the encoder was initialised in `create`.
        let ok = unsafe { sys::FLAC__stream_encoder_finish(self.raw) };
        if ok == 0 {
            Err(FlacError::Write)
        } else {
            Ok(())
        }
    }
}

impl Drop for Encoder {
    fn drop(&mut self) {
        let _ = self.finish_inner();
        // SAFETY: `raw` came from `FLAC__stream_encoder_new` and is not used afterwards.
        unsafe { sys::FLAC__stream_encoder_delete(self.raw) };
    }
}

// The raw encoder is only ever used from the thread that owns `Encoder`.
unsafe impl Send for Encoder {}
