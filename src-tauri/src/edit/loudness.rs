//! "Lautstärke angleichen": measures each track by EBU R128 (the broadcast loudness standard,
//! which ignores silence) and returns the gain that brings it to a common level.

use std::path::Path;

use ebur128::{EbuR128, Mode};

use super::model::{MAX_GAIN_DB, MIN_GAIN_DB};
use crate::media::{AudioError, Reader};

/// Comfortable for spoken word; several speakers mixed end up a little louder.
pub const TARGET_LUFS: f64 = -20.0;

/// Integrated loudness in LUFS, or `None` for a silent track.
pub fn measure(path: &Path) -> Result<Option<f64>, AudioError> {
    let mut reader = Reader::open(path)?;
    let mut meter = EbuR128::new(reader.channels as u32, reader.rate, Mode::I)
        .map_err(|_| AudioError::Format)?;
    let mut block = Vec::new();
    while reader.next_block(&mut block) {
        meter
            .add_frames_f32(&block)
            .map_err(|_| AudioError::Format)?;
    }
    let loudness = meter.loudness_global().map_err(|_| AudioError::Format)?;
    Ok(loudness.is_finite().then_some(loudness))
}

/// The gain in dB that moves `loudness` to the target, kept in the editor's range.
pub fn gain_for(loudness: Option<f64>) -> f32 {
    loudness.map_or(0.0, |l| {
        ((TARGET_LUFS - l) as f32).clamp(MIN_GAIN_DB, MAX_GAIN_DB)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flac::Encoder;

    fn tone(path: &Path, amplitude: f32) {
        let mut encoder = Encoder::create_float(path, 48_000, 1).unwrap();
        let samples: Vec<f32> = (0..48_000 * 5)
            .map(|i| (i as f32 * 2.0 * std::f32::consts::PI * 1000.0 / 48_000.0).sin() * amplitude)
            .collect();
        encoder.write_float(&samples).unwrap();
        encoder.finish().unwrap();
    }

    #[test]
    fn a_quieter_track_gets_more_gain_by_the_level_difference() {
        let dir = std::env::temp_dir().join(format!("talkloom-loud-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (loud, quiet) = (dir.join("loud.flac"), dir.join("quiet.flac"));
        tone(&loud, 0.5);
        tone(&quiet, 0.05);
        let (a, b) = (
            measure(&loud).unwrap().unwrap(),
            measure(&quiet).unwrap().unwrap(),
        );
        // 10x quieter is 20 dB, so the quiet track gets 20 dB more gain.
        assert!(((gain_for(Some(b)) - gain_for(Some(a))) - 20.0).abs() < 0.2);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn silence_keeps_its_volume() {
        assert_eq!(gain_for(None), 0.0);
    }
}
