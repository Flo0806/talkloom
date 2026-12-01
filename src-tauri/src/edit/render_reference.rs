//! The renderer against a reference built sample by sample from the files: a large random edit
//! must play exactly the audio its clips say, apart from the short fades at clip edges.

use std::path::{Path, PathBuf};

use super::{
    model::{Edge, EditCommand, EditModel, Track},
    render::{CHANNELS, FADE_MS, Renderer},
};
use crate::{flac::Encoder, media::Reader};

const RATE: u32 = 48_000;
const SECONDS: u32 = 60;
const TRACKS: usize = 6;

struct Random(u64);

impl Random {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

/// Quiet noise, different per track, so a frame taken from the wrong place cannot match.
fn source(dir: &Path, track: usize) -> PathBuf {
    let path = dir.join(format!("{track}.flac"));
    let mut random = Random(0x9e37_79b9 + track as u64 * 7919);
    let samples: Vec<f32> = (0..RATE * SECONDS * CHANNELS as u32)
        .map(|_| (random.below(20_001) as f32 / 10_000.0 - 1.0) * 0.1)
        .collect();
    let mut encoder = Encoder::create_float(&path, RATE, CHANNELS as u32).unwrap();
    encoder.write_float(&samples).unwrap();
    encoder.finish().unwrap();
    path
}

fn decode(path: &Path) -> Vec<f32> {
    let mut reader = Reader::open(path).unwrap();
    let (mut all, mut block) = (Vec::new(), Vec::new());
    while reader.next_block(&mut block) {
        all.extend_from_slice(&block);
    }
    all
}

/// Splits, removes with and without closing the gap, moves, trims and shifts until the edit has
/// at least `clips` clips.
fn random_edit(paths: &[PathBuf], clips: usize, seed: u64) -> EditModel {
    let mut model = EditModel::with_tracks(
        paths
            .iter()
            .enumerate()
            .map(|(i, path)| Track {
                id: i as u32 + 1,
                path: path.clone(),
                name: i.to_string(),
                length_ms: u64::from(SECONDS) * 1000,
                gain_db: 0.0,
                muted: false,
                solo: false,
                clips: Vec::new(),
            })
            .collect(),
    );
    let mut random = Random(seed);
    let count = |m: &EditModel| m.tracks.iter().map(|t| t.clips.len()).sum::<usize>();
    for _ in 0..5_000 {
        if count(&model) >= clips {
            break;
        }
        let length = model.length().max(1_000);
        let track = random.below(TRACKS as u64) as u32 + 1;
        let t = &model.tracks[track as usize - 1];
        let clip =
            (!t.clips.is_empty()).then(|| t.clips[random.below(t.clips.len() as u64) as usize]);
        let command = match random.below(10) {
            0..=3 => EditCommand::Split {
                at_ms: random.below(length),
                track: (random.below(3) > 0).then_some(track),
            },
            4 => {
                let start = random.below(length);
                EditCommand::Remove {
                    start_ms: start,
                    end_ms: start + 200 + random.below(1_500),
                    close_gap: random.below(2) == 0,
                    tracks: if random.below(3) == 0 {
                        Vec::new()
                    } else {
                        vec![track]
                    },
                }
            }
            5 | 6 => match clip {
                Some(c) => EditCommand::MoveClip {
                    track,
                    clip: c.id,
                    position_ms: (c.position_ms + random.below(6_000)).saturating_sub(3_000),
                },
                None => continue,
            },
            7 | 8 => match clip {
                Some(c) => {
                    let start = random.below(2) == 0;
                    let edge_ms = if start { c.position_ms } else { c.end_ms() };
                    EditCommand::TrimClip {
                        track,
                        clip: c.id,
                        edge: if start { Edge::Start } else { Edge::End },
                        at_ms: (edge_ms + random.below(2_000)).saturating_sub(1_000),
                    }
                }
                None => continue,
            },
            _ => EditCommand::MoveTrack {
                track,
                delta_ms: random.below(4_000) as i64 - 2_000,
            },
        };
        model.apply(&command);
    }
    assert!(count(&model) >= clips, "only {} clips", count(&model));
    model
}

fn frames(ms: u64) -> u64 {
    ms * u64::from(RATE) / 1000
}

/// What frame `t` of the timeline must sound like, and whether it lies in a fade.
fn expected(model: &EditModel, sources: &[Vec<f32>], t: u64) -> ([f32; CHANNELS], bool) {
    let fade = frames(FADE_MS);
    let mut sum = [0.0f32; CHANNELS];
    let mut near_edge = false;
    for (track, data) in model.tracks.iter().zip(sources) {
        // Clips are sorted and apart: only the ones around `t` matter.
        let first = track
            .clips
            .partition_point(|c| frames(c.end_ms()) + fade <= t)
            .saturating_sub(1);
        for clip in track.clips.iter().skip(first).take(3) {
            let (start, end) = (frames(clip.position_ms), frames(clip.end_ms()));
            if t + fade >= start && t < end + fade {
                near_edge |= t < start + fade || t + fade >= end;
            }
            if (start..end).contains(&t) {
                let at = (frames(clip.source_start_ms) + t - start) as usize * CHANNELS;
                for (channel, value) in sum.iter_mut().enumerate() {
                    *value += data.get(at + channel).copied().unwrap_or(0.0);
                }
            }
        }
    }
    (sum, near_edge)
}

fn render(renderer: &mut Renderer) -> Vec<f32> {
    let (mut out, mut block) = (Vec::new(), vec![0.0; 1_777 * CHANNELS]);
    loop {
        let n = renderer.render(&mut block).unwrap();
        if n == 0 {
            return out;
        }
        out.extend_from_slice(&block[..n * CHANNELS]);
    }
}

fn compare(model: &EditModel, sources: &[Vec<f32>], out: &[f32], from: u64) {
    let (mut checked, mut faded) = (0usize, 0usize);
    for (i, frame) in out.chunks_exact(CHANNELS).enumerate() {
        let t = from + i as u64;
        let (want, near_edge) = expected(model, sources, t);
        if near_edge {
            faded += 1;
            continue;
        }
        assert_eq!(
            frame,
            want,
            "timeline frame {t} ({} ms)",
            t * 1000 / u64::from(RATE)
        );
        checked += 1;
    }
    assert!(
        checked > faded * 4,
        "too few frames outside fades: {checked} checked, {faded} in fades"
    );
}

#[test]
fn a_large_random_edit_plays_exactly_what_its_clips_say() {
    let dir = std::env::temp_dir().join(format!("talkloom-reference-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let paths: Vec<PathBuf> = (0..TRACKS).map(|i| source(&dir, i)).collect();
    let sources: Vec<Vec<f32>> = paths.iter().map(|p| decode(p)).collect();
    for seed in [1, 7, 2026] {
        let model = random_edit(&paths, 200, seed);
        let mut renderer = Renderer::new(&model, RATE).unwrap();
        let out = render(&mut renderer);
        assert_eq!(out.len() as u64, frames(model.length()) * CHANNELS as u64);
        compare(&model, &sources, &out, 0);
        // Playback starts anywhere: the same from a later point.
        let from_ms = model.length() / 3;
        renderer.seek(from_ms).unwrap();
        compare(&model, &sources, &render(&mut renderer), frames(from_ms));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
