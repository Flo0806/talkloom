//! Turns an edit into sound: from any point of the timeline, the stereo mix of all tracks with
//! the removed stretches skipped and a short fade at every cut. Playback and export both use
//! this, so what is heard is exactly what is exported.

use std::collections::VecDeque;

use super::model::{EditModel, Span};
use crate::media::{AudioError, Reader, Resampler};

/// Long enough to hide the click of a cut, short enough not to be heard as a fade.
const FADE_MS: u64 = 10;
pub const CHANNELS: usize = 2;

struct Source {
    reader: Reader,
    resampler: Option<Resampler>,
    /// Stereo samples at the output rate, ready to mix.
    ready: VecDeque<f32>,
    block: Vec<f32>,
    ended: bool,
    gain: f32,
}

impl Source {
    fn open(path: &std::path::Path, rate: u32) -> Result<Self, AudioError> {
        let mut source = Self {
            reader: Reader::open(path)?,
            resampler: None,
            ready: VecDeque::new(),
            block: Vec::new(),
            ended: false,
            gain: 1.0,
        };
        source.restart(rate)?;
        Ok(source)
    }

    /// A fresh resampler after a jump, so no sound from before the jump leaks in.
    fn restart(&mut self, rate: u32) -> Result<(), AudioError> {
        self.ready.clear();
        self.ended = false;
        self.resampler = (self.reader.rate != rate)
            .then(|| Resampler::new(self.reader.rate, rate, CHANNELS))
            .transpose()
            .map_err(|_| AudioError::Resample)?;
        Ok(())
    }

    fn seek(&mut self, ms: u64, rate: u32) -> Result<(), AudioError> {
        // Past the end of a shorter track there is simply nothing to read.
        if self.reader.seek(ms).is_err() {
            self.restart(rate)?;
            self.ended = true;
            return Ok(());
        }
        self.restart(rate)
    }

    /// Makes `frames` stereo frames ready; silence once the file has ended.
    fn fill(&mut self, frames: usize) -> Result<(), AudioError> {
        while self.ready.len() < frames * CHANNELS && !self.ended {
            if !self.reader.next_block(&mut self.block) {
                self.ended = true;
                break;
            }
            let stereo = to_stereo(&self.block, self.reader.channels);
            match self.resampler.as_mut() {
                Some(r) => {
                    r.push(&stereo).map_err(|_| AudioError::Resample)?;
                    self.ready.extend(r.take());
                }
                None => self.ready.extend(stereo),
            }
        }
        if self.ready.len() < frames * CHANNELS {
            self.ready.resize(frames * CHANNELS, 0.0);
        }
        Ok(())
    }
}

pub struct Renderer {
    sources: Vec<Source>,
    kept: Vec<Span>,
    source_length: u64,
    rate: u32,
    /// Index into `kept` and frames already played of that span.
    span: usize,
    played: u64,
}

impl Renderer {
    pub fn new(model: &EditModel, rate: u32) -> Result<Self, AudioError> {
        let sources = model
            .tracks
            .iter()
            .map(|t| Source::open(&t.path, rate))
            .collect::<Result<Vec<_>, _>>()?;
        let mut renderer = Self {
            sources,
            kept: model.kept(),
            source_length: model.source_length(),
            rate,
            span: 0,
            played: 0,
        };
        renderer.set_mix(model);
        Ok(renderer)
    }

    /// Volumes, mute and solo, without jumping.
    pub fn set_mix(&mut self, model: &EditModel) {
        for (source, track) in self.sources.iter_mut().zip(&model.tracks) {
            source.gain = if model.audible(track) {
                db_to_gain(track.gain_db)
            } else {
                0.0
            };
        }
    }

    /// Continues at an edited time.
    pub fn seek(&mut self, edited_ms: u64) -> Result<(), AudioError> {
        let mut before = 0;
        self.span = self.kept.len();
        for (index, span) in self.kept.iter().enumerate() {
            if edited_ms < before + span.len() {
                self.span = index;
                self.played = self.frames(edited_ms - before);
                break;
            }
            before += span.len();
        }
        self.jump()
    }

    /// Fills `out` (interleaved stereo); returns the frames written, 0 at the end.
    pub fn render(&mut self, out: &mut [f32]) -> Result<usize, AudioError> {
        let wanted = out.len() / CHANNELS;
        let mut written = 0;
        while written < wanted {
            let Some(span) = self.kept.get(self.span).copied() else {
                break;
            };
            let span_frames = self.frames(span.len());
            if self.played >= span_frames {
                self.span += 1;
                self.played = 0;
                self.jump()?;
                continue;
            }
            let n = (wanted - written).min((span_frames - self.played) as usize);
            let chunk = &mut out[written * CHANNELS..(written + n) * CHANNELS];
            chunk.fill(0.0);
            for source in &mut self.sources {
                source.fill(n)?;
                for (o, s) in chunk.iter_mut().zip(source.ready.drain(..n * CHANNELS)) {
                    *o += s * source.gain;
                }
            }
            self.fade(span, span_frames, chunk);
            self.played += n as u64;
            written += n;
        }
        Ok(written)
    }

    /// Fades in after a cut and out before one; the very start and end of the file stay as is.
    fn fade(&self, span: Span, span_frames: u64, chunk: &mut [f32]) {
        let fade = self.frames(FADE_MS).max(1);
        let fade_in = span.start_ms > 0;
        let fade_out = span.end_ms < self.source_length;
        for (i, frame) in chunk.chunks_exact_mut(CHANNELS).enumerate() {
            let at = self.played + i as u64;
            let mut gain = 1.0f32;
            if fade_in && at < fade {
                gain = gain.min(at as f32 / fade as f32);
            }
            if fade_out && span_frames - at <= fade {
                gain = gain.min((span_frames - at) as f32 / fade as f32);
            }
            if gain < 1.0 {
                frame.iter_mut().for_each(|s| *s *= gain);
            }
        }
    }

    fn jump(&mut self) -> Result<(), AudioError> {
        let Some(span) = self.kept.get(self.span).copied() else {
            return Ok(());
        };
        let source_ms = span.start_ms + self.played * 1000 / u64::from(self.rate);
        for source in &mut self.sources {
            source.seek(source_ms, self.rate)?;
        }
        Ok(())
    }

    fn frames(&self, ms: u64) -> u64 {
        ms * u64::from(self.rate) / 1000
    }
}

pub fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

fn to_stereo(block: &[f32], channels: usize) -> Vec<f32> {
    match channels {
        2 => block.to_vec(),
        1 => block.iter().flat_map(|&s| [s, s]).collect(),
        n => block.chunks_exact(n).flat_map(|f| [f[0], f[1]]).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::edit::model::{EditCommand, Track};
    use crate::flac::Encoder;
    use std::path::PathBuf;

    const RATE: u32 = 48_000;

    /// A stereo FLAC whose left channel counts seconds: every sample is its second index / 100.
    fn counting_file(name: &str, seconds: u32) -> PathBuf {
        let path = std::env::temp_dir().join(format!(
            "talkloom-render-{name}-{}.flac",
            std::process::id()
        ));
        let mut encoder = Encoder::create_float(&path, RATE, 2).unwrap();
        for second in 0..seconds {
            let value = second as f32 / 100.0;
            let samples: Vec<f32> = (0..RATE).flat_map(|_| [value, 0.0]).collect();
            encoder.write_float(&samples).unwrap();
        }
        encoder.finish().unwrap();
        path
    }

    fn model(path: PathBuf, seconds: u64) -> EditModel {
        EditModel {
            tracks: vec![Track {
                id: 1,
                path,
                name: "A".into(),
                length_ms: seconds * 1000,
                gain_db: 0.0,
                muted: false,
                solo: false,
            }],
            cuts: Vec::new(),
        }
    }

    fn render_all(renderer: &mut Renderer) -> Vec<f32> {
        let mut out = Vec::new();
        let mut buffer = vec![0.0; 4096 * CHANNELS];
        loop {
            let n = renderer.render(&mut buffer).unwrap();
            if n == 0 {
                return out;
            }
            out.extend_from_slice(&buffer[..n * CHANNELS]);
        }
    }

    /// The second a frame comes from, read from the left channel.
    fn second_at(out: &[f32], frame: usize) -> u32 {
        (out[frame * CHANNELS] * 100.0).round() as u32
    }

    #[test]
    fn a_cut_skips_the_removed_seconds() {
        let path = counting_file("cut", 6);
        let mut m = model(path.clone(), 6);
        m.apply(&EditCommand::Remove {
            start_ms: 2000,
            end_ms: 4000,
        });
        let out = render_all(&mut Renderer::new(&m, RATE).unwrap());
        let _ = std::fs::remove_file(path);
        assert_eq!(out.len() / CHANNELS, 4 * RATE as usize);
        assert_eq!(second_at(&out, RATE as usize / 2), 0);
        assert_eq!(second_at(&out, 2 * RATE as usize + RATE as usize / 2), 4);
        assert_eq!(second_at(&out, 3 * RATE as usize + RATE as usize / 2), 5);
    }

    #[test]
    fn the_cut_fades_instead_of_clicking() {
        let path = counting_file("fade", 4);
        let mut m = model(path.clone(), 4);
        m.apply(&EditCommand::Remove {
            start_ms: 2000,
            end_ms: 3000,
        });
        let out = render_all(&mut Renderer::new(&m, RATE).unwrap());
        let _ = std::fs::remove_file(path);
        let cut = 2 * RATE as usize;
        // Second 1 (0.01) fades out into the cut, second 3 (0.03) fades in after it.
        assert!(out[(cut - 1) * CHANNELS].abs() < 0.0005);
        assert!(out[cut * CHANNELS].abs() < 0.0005);
        assert_eq!(second_at(&out, cut - RATE as usize / 10), 1);
        assert_eq!(second_at(&out, cut + RATE as usize / 10), 3);
    }

    #[test]
    fn seeking_lands_on_the_edited_time() {
        let path = counting_file("seek", 6);
        let mut m = model(path.clone(), 6);
        m.apply(&EditCommand::Remove {
            start_ms: 1000,
            end_ms: 3000,
        });
        let mut renderer = Renderer::new(&m, RATE).unwrap();
        renderer.seek(1500).unwrap(); // edited 1.5 s is source 3.5 s
        let mut out = vec![0.0; 1000 * CHANNELS];
        renderer.render(&mut out).unwrap();
        let _ = std::fs::remove_file(path);
        assert_eq!(second_at(&out, 500), 3);
    }

    #[test]
    fn muted_tracks_are_silent_and_gain_scales() {
        let path = counting_file("gain", 3);
        let mut m = model(path.clone(), 3);
        m.apply(&EditCommand::SetGain {
            track: 1,
            gain_db: -6.0,
        });
        let mut renderer = Renderer::new(&m, RATE).unwrap();
        let out = render_all(&mut renderer);
        let at = 2 * RATE as usize + 100;
        assert!((out[at * CHANNELS] - 0.02 * db_to_gain(-6.0)).abs() < 0.001);
        m.apply(&EditCommand::SetMuted {
            track: 1,
            muted: true,
        });
        let mut renderer = Renderer::new(&m, RATE).unwrap();
        let out = render_all(&mut renderer);
        let _ = std::fs::remove_file(path);
        assert!(out.iter().all(|s| *s == 0.0));
    }

    #[test]
    fn another_output_rate_keeps_the_timing() {
        let path = counting_file("rate", 3);
        let m = model(path.clone(), 3);
        let out = render_all(&mut Renderer::new(&m, 44_100).unwrap());
        let _ = std::fs::remove_file(path);
        assert_eq!(out.len() / CHANNELS, 3 * 44_100);
        assert_eq!(second_at(&out, 44_100 + 22_050), 1);
    }
}
