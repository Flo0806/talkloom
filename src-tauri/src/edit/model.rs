//! What an edit is: tracks made of clips. A clip is a stretch of its track's file placed at a
//! position on the timeline. Files are never touched; every change is a command that can be
//! taken back exactly.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub start_ms: u64,
    pub end_ms: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Clip {
    pub id: u32,
    /// The stretch of the file this clip plays.
    pub source_start_ms: u64,
    pub source_end_ms: u64,
    /// Where it starts on the timeline.
    pub position_ms: u64,
}

impl Clip {
    pub fn len(&self) -> u64 {
        self.source_end_ms - self.source_start_ms
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn end_ms(&self) -> u64 {
        self.position_ms + self.len()
    }

    /// Whether `next` continues this clip seamlessly, as after a split with nothing moved.
    pub fn continues_into(&self, next: &Clip) -> bool {
        next.position_ms == self.end_ms() && next.source_start_ms == self.source_end_ms
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: u32,
    pub path: PathBuf,
    pub name: String,
    pub length_ms: u64,
    pub gain_db: f32,
    pub muted: bool,
    pub solo: bool,
    /// Sorted by position, never overlapping.
    #[serde(default)]
    pub clips: Vec<Clip>,
}

/// Every change to an edit. The future AI assistant gets exactly these as its tools.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum EditCommand {
    /// Removes a stretch of the timeline. With `close_gap` everything after it moves up; without,
    /// silence stays. `tracks` empty means all tracks.
    #[serde(rename_all = "camelCase")]
    Remove {
        start_ms: u64,
        end_ms: u64,
        #[serde(default = "yes")]
        close_gap: bool,
        #[serde(default)]
        tracks: Vec<u32>,
    },
    /// Splits the clips under `at_ms`, on one track or on all.
    #[serde(rename_all = "camelCase")]
    Split {
        at_ms: u64,
        track: Option<u32>,
    },
    /// Moves one clip; it covers what lies under its new place, like laying a tape over another.
    #[serde(rename_all = "camelCase")]
    MoveClip {
        track: u32,
        clip: u32,
        position_ms: u64,
    },
    /// Drags one edge of a clip to a timeline time: inwards to shorten it, outwards to bring back
    /// what was cut off, never past the start or end of the file.
    #[serde(rename_all = "camelCase")]
    TrimClip {
        track: u32,
        clip: u32,
        edge: Edge,
        at_ms: u64,
    },
    /// Moves all clips of a track by the same amount.
    #[serde(rename_all = "camelCase")]
    MoveTrack {
        track: u32,
        delta_ms: i64,
    },
    /// Deletes one clip; the gap stays, so the track does not slip against the others.
    DeleteClip {
        track: u32,
        clip: u32,
    },
    #[serde(rename_all = "camelCase")]
    SetGain {
        track: u32,
        gain_db: f32,
    },
    SetMuted {
        track: u32,
        muted: bool,
    },
    SetSolo {
        track: u32,
        solo: bool,
    },
    /// Several volumes at once, e.g. after matching loudness; one step to undo.
    #[serde(rename_all = "camelCase")]
    SetGains {
        gains: Vec<(u32, f32)>,
    },
    RemoveTrack {
        track: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Edge {
    Start,
    End,
}

/// The shortest a clip can be trimmed to, so it never vanishes under the pointer.
pub const MIN_CLIP_MS: u64 = 50;

fn yes() -> bool {
    true
}

/// Gains stay in a range where nothing silly happens.
pub const MIN_GAIN_DB: f32 = -40.0;
pub const MAX_GAIN_DB: f32 = 20.0;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditModel {
    pub tracks: Vec<Track>,
    #[serde(default)]
    pub next_clip: u32,
    /// Cuts of the first editor version, which removed stretches from all tracks; read once and
    /// turned into clips.
    #[serde(default, rename = "cuts", skip_serializing)]
    legacy_cuts: Vec<Span>,
}

impl EditModel {
    /// An edit of these tracks, each one clip of its whole file.
    pub fn with_tracks(tracks: Vec<Track>) -> Self {
        let mut model = Self {
            tracks,
            ..Self::default()
        };
        model.complete();
        model
    }

    /// Gives every track its clips: a new track one clip of its whole file, an edit saved by the
    /// first editor version the stretches its cuts left.
    pub fn complete(&mut self) {
        let cuts = std::mem::take(&mut self.legacy_cuts);
        for index in 0..self.tracks.len() {
            if !self.tracks[index].clips.is_empty() {
                continue;
            }
            let length = self.tracks[index].length_ms;
            let mut position = 0;
            let mut at = 0;
            let mut pieces = Vec::new();
            for cut in cuts.iter().chain([&Span {
                start_ms: length,
                end_ms: length,
            }]) {
                let end = cut.start_ms.min(length);
                if end > at {
                    pieces.push((at, end, position));
                    position += end - at;
                }
                at = at.max(cut.end_ms);
            }
            for (start, end, position) in pieces {
                let id = self.new_clip_id();
                self.tracks[index].clips.push(Clip {
                    id,
                    source_start_ms: start,
                    source_end_ms: end,
                    position_ms: position,
                });
            }
        }
    }

    /// End of the last clip.
    pub fn length(&self) -> u64 {
        self.tracks
            .iter()
            .flat_map(|t| t.clips.iter().map(Clip::end_ms))
            .max()
            .unwrap_or(0)
    }

    pub fn apply(&mut self, command: &EditCommand) {
        match command {
            EditCommand::Remove {
                start_ms,
                end_ms,
                close_gap,
                tracks,
            } => {
                if end_ms <= start_ms {
                    return;
                }
                let shift = if *close_gap { end_ms - start_ms } else { 0 };
                for index in self.targets(tracks) {
                    self.cut(index, *start_ms, *end_ms, None);
                    for clip in &mut self.tracks[index].clips {
                        if clip.position_ms >= *end_ms {
                            clip.position_ms -= shift;
                        }
                    }
                }
            }
            EditCommand::Split { at_ms, track } => {
                let tracks: Vec<u32> = track.iter().copied().collect();
                for index in self.targets(&tracks) {
                    self.split(index, *at_ms);
                }
            }
            EditCommand::MoveClip {
                track,
                clip,
                position_ms,
            } => {
                let Some(index) = self.track_index(*track) else {
                    return;
                };
                let Some(moved) = self.tracks[index].clips.iter_mut().find(|c| c.id == *clip)
                else {
                    return;
                };
                moved.position_ms = *position_ms;
                let moved = *moved;
                self.cut(index, moved.position_ms, moved.end_ms(), Some(moved.id));
                self.sort(index);
            }
            EditCommand::TrimClip {
                track,
                clip,
                edge,
                at_ms,
            } => {
                let Some(index) = self.track_index(*track) else {
                    return;
                };
                let file_length = self.tracks[index].length_ms;
                let Some(c) = self.tracks[index].clips.iter_mut().find(|c| c.id == *clip) else {
                    return;
                };
                match edge {
                    Edge::Start => {
                        // The earliest start shows the file from its beginning.
                        let earliest = c.position_ms.saturating_sub(c.source_start_ms);
                        let at = (*at_ms).clamp(earliest, c.end_ms() - MIN_CLIP_MS.min(c.len()));
                        c.source_start_ms = c.source_start_ms + at - c.position_ms;
                        c.position_ms = at;
                    }
                    Edge::End => {
                        let latest = c.position_ms + (file_length - c.source_start_ms);
                        let at = (*at_ms).clamp(c.position_ms + MIN_CLIP_MS.min(c.len()), latest);
                        c.source_end_ms = c.source_start_ms + (at - c.position_ms);
                    }
                }
                let trimmed = *c;
                self.cut(
                    index,
                    trimmed.position_ms,
                    trimmed.end_ms(),
                    Some(trimmed.id),
                );
                self.sort(index);
            }
            EditCommand::MoveTrack { track, delta_ms } => {
                let Some(index) = self.track_index(*track) else {
                    return;
                };
                let clips = &mut self.tracks[index].clips;
                // Nothing moves before the start of the timeline.
                let earliest = clips.iter().map(|c| c.position_ms).min().unwrap_or(0) as i64;
                let delta = (*delta_ms).max(-earliest);
                for clip in clips {
                    clip.position_ms = (clip.position_ms as i64 + delta) as u64;
                }
            }
            EditCommand::DeleteClip { track, clip } => {
                if let Some(index) = self.track_index(*track) {
                    self.tracks[index].clips.retain(|c| c.id != *clip);
                }
            }
            EditCommand::SetGain { track, gain_db } => {
                if let Some(t) = self.track_mut(*track) {
                    t.gain_db = gain_db.clamp(MIN_GAIN_DB, MAX_GAIN_DB);
                }
            }
            EditCommand::SetMuted { track, muted } => {
                if let Some(t) = self.track_mut(*track) {
                    t.muted = *muted;
                }
            }
            EditCommand::SetSolo { track, solo } => {
                if let Some(t) = self.track_mut(*track) {
                    t.solo = *solo;
                }
            }
            EditCommand::SetGains { gains } => {
                for (track, gain_db) in gains {
                    if let Some(t) = self.track_mut(*track) {
                        t.gain_db = gain_db.clamp(MIN_GAIN_DB, MAX_GAIN_DB);
                    }
                }
            }
            EditCommand::RemoveTrack { track } => self.tracks.retain(|t| t.id != *track),
        }
    }

    /// Whether a track is heard: not muted, and not left out by another track's solo.
    pub fn audible(&self, track: &Track) -> bool {
        let any_solo = self.tracks.iter().any(|t| t.solo);
        !track.muted && (!any_solo || track.solo)
    }

    /// Removes the timeline stretch `start..end` from a track's clips, except clip `keep`.
    fn cut(&mut self, index: usize, start: u64, end: u64, keep: Option<u32>) {
        self.split(index, start);
        self.split(index, end);
        self.tracks[index]
            .clips
            .retain(|c| Some(c.id) == keep || c.end_ms() <= start || c.position_ms >= end);
    }

    /// Splits the clip that `at` falls inside of; nothing happens at an edge or in a gap.
    fn split(&mut self, index: usize, at: u64) {
        let Some(position) = self.tracks[index]
            .clips
            .iter()
            .position(|c| c.position_ms < at && at < c.end_ms())
        else {
            return;
        };
        let id = self.new_clip_id();
        let clips = &mut self.tracks[index].clips;
        let left = clips[position];
        let offset = at - left.position_ms;
        clips[position].source_end_ms = left.source_start_ms + offset;
        clips.insert(
            position + 1,
            Clip {
                id,
                source_start_ms: left.source_start_ms + offset,
                source_end_ms: left.source_end_ms,
                position_ms: at,
            },
        );
    }

    fn sort(&mut self, index: usize) {
        self.tracks[index].clips.sort_by_key(|c| c.position_ms);
    }

    fn targets(&self, tracks: &[u32]) -> Vec<usize> {
        (0..self.tracks.len())
            .filter(|&i| tracks.is_empty() || tracks.contains(&self.tracks[i].id))
            .collect()
    }

    fn new_clip_id(&mut self) -> u32 {
        self.next_clip += 1;
        self.next_clip
    }

    fn track_index(&self, id: u32) -> Option<usize> {
        self.tracks.iter().position(|t| t.id == id)
    }

    fn track_mut(&mut self, id: u32) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }
}

/// Undo and redo by keeping whole models: they are small (tracks and clip lists).
#[derive(Debug, Default)]
pub struct History {
    past: Vec<EditModel>,
    future: Vec<EditModel>,
}

const HISTORY_LIMIT: usize = 500;

impl History {
    pub fn apply(&mut self, model: &mut EditModel, command: &EditCommand) {
        let before = model.clone();
        model.apply(command);
        if *model != before {
            self.past.push(before);
            if self.past.len() > HISTORY_LIMIT {
                self.past.remove(0);
            }
            self.future.clear();
        }
    }

    pub fn undo(&mut self, model: &mut EditModel) {
        if let Some(previous) = self.past.pop() {
            self.future.push(std::mem::replace(model, previous));
        }
    }

    pub fn redo(&mut self, model: &mut EditModel) {
        if let Some(next) = self.future.pop() {
            self.past.push(std::mem::replace(model, next));
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: u32, length_ms: u64) -> Track {
        Track {
            id,
            path: format!("{id}.flac").into(),
            name: id.to_string(),
            length_ms,
            gain_db: 0.0,
            muted: false,
            solo: false,
            clips: Vec::new(),
        }
    }

    fn model(lengths: &[u64]) -> EditModel {
        let mut m = EditModel {
            tracks: lengths
                .iter()
                .enumerate()
                .map(|(i, &l)| track(i as u32 + 1, l))
                .collect(),
            ..EditModel::default()
        };
        m.complete();
        m
    }

    /// (position, source start, source end) of every clip of a track.
    fn clips(m: &EditModel, track: usize) -> Vec<(u64, u64, u64)> {
        m.tracks[track]
            .clips
            .iter()
            .map(|c| (c.position_ms, c.source_start_ms, c.source_end_ms))
            .collect()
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
    fn a_new_track_is_one_clip_of_its_file() {
        let m = model(&[10_000]);
        assert_eq!(clips(&m, 0), vec![(0, 0, 10_000)]);
        assert_eq!(m.length(), 10_000);
    }

    #[test]
    fn removing_closes_the_gap_on_all_tracks() {
        let mut m = model(&[10_000, 8000]);
        m.apply(&remove(2000, 3000, true));
        assert_eq!(clips(&m, 0), vec![(0, 0, 2000), (2000, 3000, 10_000)]);
        assert_eq!(clips(&m, 1), vec![(0, 0, 2000), (2000, 3000, 8000)]);
        assert_eq!(m.length(), 9000);
    }

    #[test]
    fn deleting_without_closing_leaves_silence() {
        let mut m = model(&[10_000]);
        m.apply(&remove(2000, 3000, false));
        assert_eq!(clips(&m, 0), vec![(0, 0, 2000), (3000, 3000, 10_000)]);
        assert_eq!(m.length(), 10_000);
    }

    #[test]
    fn removing_on_one_track_leaves_the_others() {
        let mut m = model(&[10_000, 10_000]);
        m.apply(&EditCommand::Remove {
            start_ms: 2000,
            end_ms: 3000,
            close_gap: false,
            tracks: vec![2],
        });
        assert_eq!(clips(&m, 0), vec![(0, 0, 10_000)]);
        assert_eq!(clips(&m, 1).len(), 2);
    }

    #[test]
    fn splitting_at_the_playhead_keeps_the_sound_seamless() {
        let mut m = model(&[10_000, 10_000]);
        m.apply(&EditCommand::Split {
            at_ms: 4000,
            track: Some(1),
        });
        assert_eq!(clips(&m, 0), vec![(0, 0, 4000), (4000, 4000, 10_000)]);
        assert_eq!(clips(&m, 1), vec![(0, 0, 10_000)]);
        let c = &m.tracks[0].clips;
        assert!(c[0].continues_into(&c[1]));
    }

    #[test]
    fn a_split_at_an_edge_does_nothing() {
        let mut m = model(&[10_000]);
        m.apply(&EditCommand::Split {
            at_ms: 0,
            track: None,
        });
        m.apply(&EditCommand::Split {
            at_ms: 10_000,
            track: None,
        });
        assert_eq!(m.tracks[0].clips.len(), 1);
    }

    #[test]
    fn a_moved_clip_covers_what_it_lands_on() {
        let mut m = model(&[10_000]);
        m.apply(&EditCommand::Split {
            at_ms: 8000,
            track: None,
        });
        let last = m.tracks[0].clips[1].id;
        // The last 2 s land on 1..3 s of the first clip.
        m.apply(&EditCommand::MoveClip {
            track: 1,
            clip: last,
            position_ms: 1000,
        });
        assert_eq!(
            clips(&m, 0),
            vec![(0, 0, 1000), (1000, 8000, 10_000), (3000, 3000, 8000)]
        );
    }

    #[test]
    fn moving_a_track_moves_all_its_clips_but_not_before_zero() {
        let mut m = model(&[10_000, 10_000]);
        m.apply(&EditCommand::Split {
            at_ms: 5000,
            track: Some(2),
        });
        m.apply(&EditCommand::MoveTrack {
            track: 2,
            delta_ms: 1500,
        });
        assert_eq!(clips(&m, 1), vec![(1500, 0, 5000), (6500, 5000, 10_000)]);
        m.apply(&EditCommand::MoveTrack {
            track: 2,
            delta_ms: -99_000,
        });
        assert_eq!(clips(&m, 1)[0].0, 0);
        assert_eq!(clips(&m, 0), vec![(0, 0, 10_000)]);
    }

    fn trim(clip: u32, edge: Edge, at_ms: u64) -> EditCommand {
        EditCommand::TrimClip {
            track: 1,
            clip,
            edge,
            at_ms,
        }
    }

    #[test]
    fn trimming_shortens_from_either_edge() {
        let mut m = model(&[10_000]);
        let id = m.tracks[0].clips[0].id;
        m.apply(&trim(id, Edge::Start, 2000));
        m.apply(&trim(id, Edge::End, 7000));
        assert_eq!(clips(&m, 0), vec![(2000, 2000, 7000)]);
    }

    #[test]
    fn trimming_outwards_brings_back_what_was_cut_but_not_past_the_file() {
        let mut m = model(&[10_000]);
        let id = m.tracks[0].clips[0].id;
        m.apply(&trim(id, Edge::Start, 3000));
        m.apply(&trim(id, Edge::End, 6000));
        m.apply(&trim(id, Edge::Start, 0));
        m.apply(&trim(id, Edge::End, 99_000));
        assert_eq!(clips(&m, 0), vec![(0, 0, 10_000)]);
    }

    #[test]
    fn a_moved_clip_cannot_be_trimmed_before_its_file_starts() {
        let mut m = model(&[10_000]);
        let id = m.tracks[0].clips[0].id;
        m.apply(&EditCommand::MoveClip {
            track: 1,
            clip: id,
            position_ms: 5000,
        });
        m.apply(&trim(id, Edge::Start, 1000));
        assert_eq!(clips(&m, 0), vec![(5000, 0, 10_000)]);
    }

    #[test]
    fn a_clip_never_trims_to_nothing() {
        let mut m = model(&[10_000]);
        let id = m.tracks[0].clips[0].id;
        m.apply(&trim(id, Edge::End, 0));
        assert_eq!(m.tracks[0].clips[0].len(), MIN_CLIP_MS);
    }

    #[test]
    fn trimming_over_a_neighbour_covers_it() {
        let mut m = model(&[10_000]);
        m.apply(&EditCommand::Split {
            at_ms: 5000,
            track: None,
        });
        m.apply(&remove(4000, 5000, false));
        let first = m.tracks[0].clips[0].id;
        // The first clip (0..4 s) grows back to 6 s and covers 5..6 s of the second.
        m.apply(&trim(first, Edge::End, 6000));
        assert_eq!(clips(&m, 0), vec![(0, 0, 6000), (6000, 6000, 10_000)]);
    }

    #[test]
    fn deleting_a_clip_leaves_its_gap() {
        let mut m = model(&[10_000]);
        m.apply(&EditCommand::Split {
            at_ms: 4000,
            track: None,
        });
        let first = m.tracks[0].clips[0].id;
        m.apply(&EditCommand::DeleteClip {
            track: 1,
            clip: first,
        });
        assert_eq!(clips(&m, 0), vec![(4000, 4000, 10_000)]);
    }

    #[test]
    fn an_edit_from_the_first_version_becomes_clips() {
        let json = r#"{"tracks":[{"id":1,"path":"a.flac","name":"A","lengthMs":10000,"gainDb":0,"muted":false,"solo":false}],
            "cuts":[{"startMs":2000,"endMs":3000},{"startMs":5000,"endMs":6000}]}"#;
        let mut m: EditModel = serde_json::from_str(json).unwrap();
        m.complete();
        assert_eq!(
            clips(&m, 0),
            vec![(0, 0, 2000), (2000, 3000, 5000), (4000, 6000, 10_000)]
        );
        assert_eq!(m.length(), 8000);
        assert!(!serde_json::to_string(&m).unwrap().contains("cuts"));
    }

    #[test]
    fn clips_never_overlap_after_any_command() {
        let mut m = model(&[20_000, 15_000]);
        let commands = [
            EditCommand::Split {
                at_ms: 3000,
                track: None,
            },
            EditCommand::Split {
                at_ms: 9000,
                track: Some(1),
            },
            remove(5000, 7000, true),
            EditCommand::MoveTrack {
                track: 2,
                delta_ms: 2500,
            },
            remove(1000, 2000, false),
        ];
        for command in &commands {
            m.apply(command);
            let id = m.tracks[0].clips.last().unwrap().id;
            m.apply(&EditCommand::MoveClip {
                track: 1,
                clip: id,
                position_ms: 500,
            });
            for track in &m.tracks {
                for pair in track.clips.windows(2) {
                    assert!(
                        pair[0].end_ms() <= pair[1].position_ms,
                        "{command:?} left overlapping clips"
                    );
                }
            }
        }
    }

    #[test]
    fn undo_and_redo_restore_exactly() {
        let mut m = model(&[10_000]);
        let original = m.clone();
        let mut h = History::default();
        h.apply(&mut m, &remove(1000, 2000, true));
        h.apply(
            &mut m,
            &EditCommand::SetGain {
                track: 1,
                gain_db: 6.0,
            },
        );
        let edited = m.clone();
        h.undo(&mut m);
        h.undo(&mut m);
        assert_eq!(m, original);
        h.redo(&mut m);
        h.redo(&mut m);
        assert_eq!(m, edited);
        assert!(!h.can_redo());
    }

    #[test]
    fn a_change_that_changes_nothing_is_not_an_undo_step() {
        let mut m = model(&[10_000]);
        let mut h = History::default();
        h.apply(&mut m, &remove(5000, 5000, true));
        assert!(!h.can_undo());
    }

    #[test]
    fn solo_silences_the_others() {
        let mut m = model(&[1000, 1000]);
        m.apply(&EditCommand::SetSolo {
            track: 2,
            solo: true,
        });
        assert!(!m.audible(&m.tracks[0]));
        assert!(m.audible(&m.tracks[1]));
    }

    #[test]
    fn gains_are_kept_in_range() {
        let mut m = model(&[1000]);
        m.apply(&EditCommand::SetGain {
            track: 1,
            gain_db: 99.0,
        });
        assert_eq!(m.tracks[0].gain_db, MAX_GAIN_DB);
    }
}
