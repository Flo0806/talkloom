//! What an edit is: tracks with their volume, and the stretches removed from all of them.
//! Removed stretches are kept in source time (the files' own clock), so the files are never
//! touched and every cut can be taken back exactly. The timeline shows "edited" time: source
//! time with the removed stretches closed up.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Span {
    pub start_ms: u64,
    pub end_ms: u64,
}

impl Span {
    pub fn len(&self) -> u64 {
        self.end_ms - self.start_ms
    }

    pub fn is_empty(&self) -> bool {
        self.end_ms <= self.start_ms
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
}

/// Every change to an edit. The future AI assistant gets exactly these as its tools.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum EditCommand {
    /// Removes a stretch of edited time from all tracks.
    #[serde(rename_all = "camelCase")]
    Remove {
        start_ms: u64,
        end_ms: u64,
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

/// Gains stay in a range where nothing silly happens.
pub const MIN_GAIN_DB: f32 = -40.0;
pub const MAX_GAIN_DB: f32 = 20.0;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditModel {
    pub tracks: Vec<Track>,
    /// Sorted, never overlapping or touching.
    pub cuts: Vec<Span>,
}

impl EditModel {
    pub fn source_length(&self) -> u64 {
        self.tracks.iter().map(|t| t.length_ms).max().unwrap_or(0)
    }

    pub fn edited_length(&self) -> u64 {
        let length = self.source_length();
        let removed: u64 = self
            .cuts
            .iter()
            .map(|c| c.end_ms.min(length).saturating_sub(c.start_ms))
            .sum();
        length - removed
    }

    /// The source time an edited time plays. A time at a cut plays what follows the cut.
    pub fn to_source(&self, edited_ms: u64) -> u64 {
        let mut source = edited_ms;
        for cut in &self.cuts {
            if cut.start_ms <= source {
                source += cut.len();
            } else {
                break;
            }
        }
        source
    }

    /// The edited time of a source time; a time inside a removed stretch maps to where it was.
    pub fn to_edited(&self, source_ms: u64) -> u64 {
        let removed: u64 = self
            .cuts
            .iter()
            .take_while(|c| c.start_ms < source_ms)
            .map(|c| c.end_ms.min(source_ms) - c.start_ms)
            .sum();
        source_ms - removed
    }

    /// The source stretches that are still played, in order.
    pub fn kept(&self) -> Vec<Span> {
        let mut kept = Vec::new();
        let mut at = 0;
        for cut in &self.cuts {
            if cut.start_ms > at {
                kept.push(Span {
                    start_ms: at,
                    end_ms: cut.start_ms,
                });
            }
            at = cut.end_ms;
        }
        let end = self.source_length();
        if end > at {
            kept.push(Span {
                start_ms: at,
                end_ms: end,
            });
        }
        kept
    }

    pub fn apply(&mut self, command: &EditCommand) {
        match command {
            EditCommand::Remove { start_ms, end_ms } => {
                let end = (*end_ms).min(self.edited_length());
                if end <= *start_ms {
                    return;
                }
                // Removing edited time can span earlier cuts: take each kept piece inside it.
                let (from, to) = (self.to_source(*start_ms), self.to_source(end));
                let pieces: Vec<Span> = self
                    .kept()
                    .into_iter()
                    .filter_map(|k| {
                        let span = Span {
                            start_ms: k.start_ms.max(from),
                            end_ms: k.end_ms.min(to),
                        };
                        (span.end_ms > span.start_ms).then_some(span)
                    })
                    .collect();
                self.cuts.extend(pieces);
                self.normalize_cuts();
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

    fn track_mut(&mut self, id: u32) -> Option<&mut Track> {
        self.tracks.iter_mut().find(|t| t.id == id)
    }

    fn normalize_cuts(&mut self) {
        self.cuts.sort_by_key(|c| c.start_ms);
        let mut merged: Vec<Span> = Vec::new();
        for cut in self.cuts.drain(..) {
            match merged.last_mut() {
                Some(last) if cut.start_ms <= last.end_ms => {
                    last.end_ms = last.end_ms.max(cut.end_ms)
                }
                _ => merged.push(cut),
            }
        }
        self.cuts = merged;
    }
}

/// Undo and redo by keeping whole models: they are small (tracks and cut lists).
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

    fn model(length_ms: u64) -> EditModel {
        EditModel {
            tracks: vec![Track {
                id: 1,
                path: "a.flac".into(),
                name: "A".into(),
                length_ms,
                gain_db: 0.0,
                muted: false,
                solo: false,
            }],
            cuts: Vec::new(),
        }
    }

    fn remove(start_ms: u64, end_ms: u64) -> EditCommand {
        EditCommand::Remove { start_ms, end_ms }
    }

    #[test]
    fn removing_shortens_the_timeline() {
        let mut m = model(10_000);
        m.apply(&remove(2000, 3000));
        assert_eq!(m.edited_length(), 9000);
        assert_eq!(m.to_source(1999), 1999);
        assert_eq!(m.to_source(2000), 3000);
        assert_eq!(m.to_edited(3500), 2500);
        assert_eq!(m.to_edited(2500), 2000);
    }

    #[test]
    fn a_second_cut_is_in_edited_time() {
        let mut m = model(10_000);
        m.apply(&remove(2000, 3000));
        // Edited 4000..5000 is source 5000..6000.
        m.apply(&remove(4000, 5000));
        assert_eq!(
            m.cuts,
            vec![
                Span {
                    start_ms: 2000,
                    end_ms: 3000
                },
                Span {
                    start_ms: 5000,
                    end_ms: 6000
                }
            ]
        );
        assert_eq!(m.edited_length(), 8000);
    }

    #[test]
    fn removing_across_an_earlier_cut_merges_them() {
        let mut m = model(10_000);
        m.apply(&remove(4000, 5000));
        m.apply(&remove(3000, 4500)); // source 3000..4000 and 5000..5500
        assert_eq!(
            m.cuts,
            vec![Span {
                start_ms: 3000,
                end_ms: 5500
            }]
        );
        assert_eq!(m.edited_length(), 7500);
    }

    #[test]
    fn kept_and_cuts_cover_the_file() {
        let mut m = model(10_000);
        m.apply(&remove(0, 1000));
        m.apply(&remove(3000, 4000));
        m.apply(&remove(7000, 99_000));
        let kept: u64 = m.kept().iter().map(Span::len).sum();
        assert_eq!(kept, m.edited_length());
        assert_eq!(m.kept().first().unwrap().start_ms, 1000);
    }

    #[test]
    fn edited_and_source_time_round_trip_outside_cuts() {
        let mut m = model(60_000);
        for (a, b) in [(5000, 7000), (10_000, 10_500), (20_000, 30_000)] {
            m.apply(&remove(a, b));
        }
        for edited in (0..m.edited_length()).step_by(97) {
            assert_eq!(m.to_edited(m.to_source(edited)), edited);
        }
    }

    #[test]
    fn undo_and_redo_restore_exactly() {
        let mut m = model(10_000);
        let mut h = History::default();
        h.apply(&mut m, &remove(1000, 2000));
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
        assert_eq!(m, model(10_000));
        h.redo(&mut m);
        h.redo(&mut m);
        assert_eq!(m, edited);
        assert!(!h.can_redo());
    }

    #[test]
    fn a_change_that_changes_nothing_is_not_an_undo_step() {
        let mut m = model(10_000);
        let mut h = History::default();
        h.apply(&mut m, &remove(5000, 5000));
        assert!(!h.can_undo());
    }

    #[test]
    fn solo_silences_the_others() {
        let mut m = model(1000);
        m.tracks.push(Track {
            id: 2,
            name: "B".into(),
            ..m.tracks[0].clone()
        });
        m.apply(&EditCommand::SetSolo {
            track: 2,
            solo: true,
        });
        assert!(!m.audible(&m.tracks[0]));
        assert!(m.audible(&m.tracks[1]));
    }

    #[test]
    fn gains_are_kept_in_range() {
        let mut m = model(1000);
        m.apply(&EditCommand::SetGain {
            track: 1,
            gain_db: 99.0,
        });
        assert_eq!(m.tracks[0].gain_db, MAX_GAIN_DB);
    }
}
