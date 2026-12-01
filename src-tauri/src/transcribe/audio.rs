//! Any common audio file in, 16 kHz mono f32 out (what Whisper expects).

use std::path::Path;

use crate::media::{AudioError, Reader, Resampler};

pub const WHISPER_RATE: u32 = 16_000;

/// Converted block by block, so the file never sits in memory at its own rate.
pub fn load(path: &Path) -> Result<Vec<f32>, AudioError> {
    let mut reader = Reader::open(path)?;
    let channels = reader.channels;
    let mut resampler = (reader.rate != WHISPER_RATE)
        .then(|| Resampler::new(reader.rate, WHISPER_RATE, 1))
        .transpose()
        .map_err(|_| AudioError::Resample)?;
    let (mut block, mut mono, mut direct) = (Vec::new(), Vec::new(), Vec::new());
    while reader.next_block(&mut block) {
        mono.clear();
        mono.extend(
            block
                .chunks_exact(channels)
                .map(|f| f.iter().sum::<f32>() / channels as f32),
        );
        match resampler.as_mut() {
            Some(r) => r.push(&mono).map_err(|_| AudioError::Resample)?,
            None => direct.extend_from_slice(&mono),
        }
    }
    match resampler {
        Some(r) => r.finish().map_err(|_| AudioError::Resample),
        None => Ok(direct),
    }
}
