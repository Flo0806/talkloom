//! Reading audio files and changing their sample rate, shared by transcription and the editor.

mod reader;
mod resample;

pub use reader::{AudioError, Reader};
pub use resample::Resampler;
