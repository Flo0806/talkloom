//! Turns an edit into sound: from any point of the timeline, the stereo mix of all tracks, each
//! playing its clips and silence between them, with a short fade at every clip edge. Playback and
//! export both use this, so what is heard is exactly what is exported. The mix goes through the
//! true-peak limiter; its look-ahead is rendered ahead, so timing stays exact.

use std::collections::VecDeque;

use super::{
    limiter::Limiter,
    model::{Clip, EditModel},
};
use crate::media::{AudioError, Reader, Resampler};

/// Long enough to hide the click of a cut, short enough not to be heard as a fade.
pub(crate) const FADE_MS: u64 = 10;
pub const CHANNELS: usize = 2;

/// One file, decoded and converted to the output rate on demand.
struct Source {
    reader: Reader,
    resampler: Option<Resampler>,
    /// Stereo samples at the output rate, ready to mix.
    ready: VecDeque<f32>,
    block: Vec<f32>,
    ended: bool,
}

impl Source {
    fn open(path: &std::path::Path) -> Result<Self, AudioError> {
        Ok(Self {
            reader: Reader::open(path)?,
            resampler: None,
            ready: VecDeque::new(),
            block: Vec::new(),
            ended: false,
        })
    }

    /// Continues at `ms` of the file, with a fresh resampler so nothing from before leaks in.
    fn seek(&mut self, ms: u64, rate: u32) -> Result<(), AudioError> {
        self.ready.clear();
        self.ended = self.reader.seek(ms).is_err();
        self.resampler = (self.reader.rate != rate)
            .then(|| Resampler::new(self.reader.rate, rate, CHANNELS))
            .transpose()
            .map_err(|_| AudioError::Resample)?;
        Ok(())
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

struct TrackPlayer {
    source: Source,
    clips: Vec<Clip>,
    gain: f32,
    /// Where reading would continue without a jump: (timeline frame, source frame).
    next: Option<(u64, u64)>,
}

pub struct Renderer {
    tracks: Vec<TrackPlayer>,
    rate: u32,
    /// Timeline frame of the next sample.
    position: u64,
    length: u64,
    limiter: Limiter,
}

impl Renderer {
    pub fn new(model: &EditModel, rate: u32) -> Result<Self, AudioError> {
        let tracks = model
            .tracks
            .iter()
            .map(|t| {
                Ok(TrackPlayer {
                    source: Source::open(&t.path)?,
                    clips: t.clips.clone(),
                    gain: 1.0,
                    next: None,
                })
            })
            .collect::<Result<Vec<_>, AudioError>>()?;
        let mut renderer = Self {
            tracks,
            rate,
            position: 0,
            length: 0,
            limiter: Limiter::new(rate),
        };
        renderer.length = renderer.frames(model.length());
        renderer.set_mix(model);
        renderer.prime()?;
        Ok(renderer)
    }

    /// Volumes, mute and solo, without jumping.
    pub fn set_mix(&mut self, model: &EditModel) {
        for (player, track) in self.tracks.iter_mut().zip(&model.tracks) {
            player.gain = if model.audible(track) {
                db_to_gain(track.gain_db)
            } else {
                0.0
            };
        }
    }

    /// Continues at a timeline time.
    pub fn seek(&mut self, ms: u64) -> Result<(), AudioError> {
        self.position = self.frames(ms).min(self.length);
        for track in &mut self.tracks {
            track.next = None;
        }
        self.limiter = Limiter::new(self.rate);
        self.prime()
    }

    /// Fills `out` (interleaved stereo); returns the frames written, 0 at the end.
    pub fn render(&mut self, out: &mut [f32]) -> Result<usize, AudioError> {
        let n = (out.len() / CHANNELS).min((self.length - self.position) as usize);
        let out = &mut out[..n * CHANNELS];
        self.mix(self.position + self.limiter.latency() as u64, out)?;
        self.limiter.process(out);
        self.position += n as u64;
        Ok(n)
    }

    /// Feeds the limiter its look-ahead, so the next `render` starts exactly at `position`.
    fn prime(&mut self) -> Result<(), AudioError> {
        let mut ahead = vec![0.0; self.limiter.latency() * CHANNELS];
        self.mix(self.position, &mut ahead)?;
        self.limiter.process(&mut ahead);
        Ok(())
    }

    /// The plain sum of all tracks for the timeline frames from `start`; silence past the end.
    fn mix(&mut self, start: u64, out: &mut [f32]) -> Result<(), AudioError> {
        out.fill(0.0);
        let rate = self.rate;
        for track in &mut self.tracks {
            render_track(track, start, out, rate)?;
        }
        Ok(())
    }

    fn frames(&self, ms: u64) -> u64 {
        to_frames(ms, self.rate)
    }
}

/// Mixes one track's clips for the timeline frames `start..start + out.len() / 2` into `out`.
fn render_track(
    track: &mut TrackPlayer,
    start: u64,
    out: &mut [f32],
    rate: u32,
) -> Result<(), AudioError> {
    let n = (out.len() / CHANNELS) as u64;
    let fade = to_frames(FADE_MS, rate).max(1);
    let mut at = start;
    while at < start + n {
        let Some(index) = track
            .clips
            .iter()
            .position(|c| to_frames(c.end_ms(), rate) > at)
        else {
            break;
        };
        let clip = track.clips[index];
        let (clip_start, clip_end) = (
            to_frames(clip.position_ms, rate),
            to_frames(clip.end_ms(), rate),
        );
        if clip_start > at {
            // A gap: silence until the clip begins.
            at = clip_start.min(start + n);
            continue;
        }
        let source_frame = to_frames(clip.source_start_ms, rate) + (at - clip_start);
        if track.next != Some((at, source_frame)) {
            track
                .source
                .seek(source_frame * 1000 / u64::from(rate), rate)?;
        }
        let count = (clip_end.min(start + n) - at) as usize;
        track.source.fill(count)?;
        let joined_before = index > 0 && track.clips[index - 1].continues_into(&clip);
        let joined_after = track
            .clips
            .get(index + 1)
            .is_some_and(|next| clip.continues_into(next));
        let offset = (at - start) as usize * CHANNELS;
        let samples = track.source.ready.drain(..count * CHANNELS);
        for (i, (o, s)) in out[offset..offset + count * CHANNELS]
            .iter_mut()
            .zip(samples)
            .enumerate()
        {
            let frame = at + (i / CHANNELS) as u64;
            let mut gain = track.gain;
            if !joined_before && frame - clip_start < fade {
                gain *= (frame - clip_start) as f32 / fade as f32;
            }
            if !joined_after && clip_end - frame <= fade {
                gain *= (clip_end - frame) as f32 / fade as f32;
            }
            *o += s * gain;
        }
        at += count as u64;
        track.next = Some((at, source_frame + count as u64));
    }
    Ok(())
}

fn to_frames(ms: u64, rate: u32) -> u64 {
    ms * u64::from(rate) / 1000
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
    const R: usize = RATE as usize;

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

    fn model(paths: &[(PathBuf, u64)]) -> EditModel {
        EditModel::with_tracks(
            paths
                .iter()
                .enumerate()
                .map(|(i, (path, seconds))| Track {
                    id: i as u32 + 1,
                    path: path.clone(),
                    name: i.to_string(),
                    length_ms: seconds * 1000,
                    gain_db: 0.0,
                    muted: false,
                    solo: false,
                    clips: Vec::new(),
                })
                .collect(),
        )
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

    fn remove(start_ms: u64, end_ms: u64, close_gap: bool) -> EditCommand {
        EditCommand::Remove {
            start_ms,
            end_ms,
            close_gap,
            tracks: Vec::new(),
        }
    }

    #[test]
    fn removing_skips_the_removed_seconds() {
        let path = counting_file("cut", 6);
        let mut m = model(&[(path.clone(), 6)]);
        m.apply(&remove(2000, 4000, true));
        let out = render_all(&mut Renderer::new(&m, RATE).unwrap());
        let _ = std::fs::remove_file(path);
        assert_eq!(out.len() / CHANNELS, 4 * R);
        assert_eq!(second_at(&out, R / 2), 0);
        assert_eq!(second_at(&out, 2 * R + R / 2), 4);
        assert_eq!(second_at(&out, 3 * R + R / 2), 5);
    }

    #[test]
    fn deleting_without_closing_plays_silence_there() {
        let path = counting_file("gap", 4);
        let mut m = model(&[(path.clone(), 4)]);
        m.apply(&remove(1000, 2000, false));
        let out = render_all(&mut Renderer::new(&m, RATE).unwrap());
        let _ = std::fs::remove_file(path);
        assert_eq!(out.len() / CHANNELS, 4 * R);
        assert_eq!(out[(R + R / 2) * CHANNELS], 0.0);
        assert_eq!(second_at(&out, 2 * R + R / 2), 2);
    }

    #[test]
    fn a_cut_fades_instead_of_clicking() {
        let path = counting_file("fade", 4);
        let mut m = model(&[(path.clone(), 4)]);
        m.apply(&remove(2000, 3000, true));
        let out = render_all(&mut Renderer::new(&m, RATE).unwrap());
        let _ = std::fs::remove_file(path);
        let cut = 2 * R;
        // Second 1 (0.01) fades out into the cut, second 3 (0.03) fades in after it.
        assert!(out[(cut - 1) * CHANNELS].abs() < 0.0005);
        assert!(out[cut * CHANNELS].abs() < 0.0005);
        assert_eq!(second_at(&out, cut - R / 10), 1);
        assert_eq!(second_at(&out, cut + R / 10), 3);
    }

    #[test]
    fn a_split_alone_is_inaudible() {
        let path = counting_file("split", 4);
        let mut m = model(&[(path.clone(), 4)]);
        m.apply(&EditCommand::Split {
            at_ms: 2500,
            track: None,
        });
        let out = render_all(&mut Renderer::new(&m, RATE).unwrap());
        let _ = std::fs::remove_file(path);
        let at = 2 * R + R / 2;
        assert_eq!(second_at(&out, at - 1), 2);
        assert_eq!(second_at(&out, at), 2);
    }

    #[test]
    fn a_moved_track_starts_later() {
        let (a, b) = (counting_file("still", 3), counting_file("moved", 3));
        let mut m = model(&[(a.clone(), 3), (b.clone(), 3)]);
        m.apply(&EditCommand::SetMuted {
            track: 1,
            muted: true,
        });
        m.apply(&EditCommand::MoveTrack {
            track: 2,
            delta_ms: 1000,
        });
        let out = render_all(&mut Renderer::new(&m, RATE).unwrap());
        let _ = (std::fs::remove_file(a), std::fs::remove_file(b));
        assert_eq!(out.len() / CHANNELS, 4 * R);
        assert_eq!(out[(R / 2) * CHANNELS], 0.0);
        assert_eq!(second_at(&out, 2 * R + R / 2), 1);
    }

    #[test]
    fn seeking_lands_on_the_timeline_time() {
        let path = counting_file("seek", 6);
        let mut m = model(&[(path.clone(), 6)]);
        m.apply(&remove(1000, 3000, true));
        let mut renderer = Renderer::new(&m, RATE).unwrap();
        renderer.seek(1500).unwrap(); // timeline 1.5 s plays file 3.5 s
        let mut out = vec![0.0; 1000 * CHANNELS];
        renderer.render(&mut out).unwrap();
        let _ = std::fs::remove_file(path);
        assert_eq!(second_at(&out, 500), 3);
    }

    #[test]
    fn muted_tracks_are_silent_and_gain_scales() {
        let path = counting_file("gain", 3);
        let mut m = model(&[(path.clone(), 3)]);
        m.apply(&EditCommand::SetGain {
            track: 1,
            gain_db: -6.0,
        });
        let out = render_all(&mut Renderer::new(&m, RATE).unwrap());
        let at = 2 * R + 100;
        assert!((out[at * CHANNELS] - 0.02 * db_to_gain(-6.0)).abs() < 0.001);
        m.apply(&EditCommand::SetMuted {
            track: 1,
            muted: true,
        });
        let out = render_all(&mut Renderer::new(&m, RATE).unwrap());
        let _ = std::fs::remove_file(path);
        assert!(out.iter().all(|s| *s == 0.0));
    }

    #[test]
    fn a_track_turned_up_too_far_is_limited() {
        let path = std::env::temp_dir().join(format!("talkloom-loud-{}.flac", std::process::id()));
        let mut encoder = Encoder::create_float(&path, RATE, 2).unwrap();
        let tone: Vec<f32> = (0..2 * R)
            .flat_map(|i| {
                let v = (i as f32 / RATE as f32 * 2.0 * std::f32::consts::PI * 997.0).sin() * 0.5;
                [v, v]
            })
            .collect();
        encoder.write_float(&tone).unwrap();
        encoder.finish().unwrap();
        let mut m = model(&[(path.clone(), 2)]);
        m.apply(&EditCommand::SetGain {
            track: 1,
            gain_db: 12.0,
        });
        let mut renderer = Renderer::new(&m, RATE).unwrap();
        let out = render_all(&mut renderer);
        renderer.seek(700).unwrap();
        let after_seek = render_all(&mut renderer);
        let _ = std::fs::remove_file(path);
        let mut meter = ebur128::EbuR128::new(2, RATE, ebur128::Mode::TRUE_PEAK).unwrap();
        meter.add_frames_f32(&out).unwrap();
        meter.add_frames_f32(&after_seek).unwrap();
        let peak = 20.0 * meter.true_peak(0).unwrap().log10();
        assert!(peak <= -1.0, "true peak {peak:.3} dBTP");
        assert!(peak > -2.0, "true peak {peak:.3} dBTP");
    }

    #[test]
    fn another_output_rate_keeps_the_timing() {
        let path = counting_file("rate", 3);
        let m = model(&[(path.clone(), 3)]);
        let out = render_all(&mut Renderer::new(&m, 44_100).unwrap());
        let _ = std::fs::remove_file(path);
        assert_eq!(out.len() / CHANNELS, 3 * 44_100);
        assert_eq!(second_at(&out, 44_100 + 22_050), 1);
    }
}
