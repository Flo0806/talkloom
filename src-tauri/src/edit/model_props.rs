//! The edit model's promises, checked after every step of random edit sequences.

use std::collections::BTreeMap;

use proptest::prelude::*;

use super::model::{Clip, Edge, EditCommand, EditModel, History, MIN_CLIP_MS, Track};

/// A timeline time: anywhere, or close to a clip edge where the rules have their corners.
#[derive(Debug, Clone, Copy)]
enum Time {
    Anywhere(f64),
    NearEdge {
        track: usize,
        clip: usize,
        end: bool,
        offset_ms: i64,
    },
}

fn time() -> impl Strategy<Value = Time> {
    prop_oneof![
        (0.0..1.2f64).prop_map(Time::Anywhere),
        (0..8usize, 0..8usize, any::<bool>(), -120..120i64).prop_map(
            |(track, clip, end, offset_ms)| Time::NearEdge {
                track,
                clip,
                end,
                offset_ms
            }
        ),
    ]
}

/// One step, with indices and times that are resolved against the model at that moment,
/// so most steps hit real tracks and clips.
#[derive(Debug, Clone)]
enum Step {
    Remove {
        at: Time,
        width: f64,
        close_gap: bool,
        track: Option<usize>,
    },
    Split {
        at: Time,
        track: Option<usize>,
    },
    MoveClip {
        track: usize,
        clip: usize,
        at: Time,
    },
    Trim {
        track: usize,
        clip: usize,
        start: bool,
        at: Time,
    },
    MoveTrack {
        track: usize,
        delta: f64,
    },
    DeleteClip {
        track: usize,
        clip: usize,
    },
    Undo,
    Redo,
    /// Saved and opened again.
    Reopen,
}

fn step() -> impl Strategy<Value = Step> {
    let index = 0..8usize;
    prop_oneof![
        (
            time(),
            prop_oneof![0.0..0.0005f64, 0.0..0.3f64],
            any::<bool>(),
            proptest::option::of(index.clone())
        )
            .prop_map(|(at, width, close_gap, track)| Step::Remove {
                at,
                width,
                close_gap,
                track
            }),
        (time(), proptest::option::of(index.clone()))
            .prop_map(|(at, track)| Step::Split { at, track }),
        (index.clone(), index.clone(), time()).prop_map(|(track, clip, at)| Step::MoveClip {
            track,
            clip,
            at
        }),
        (index.clone(), index.clone(), any::<bool>(), time()).prop_map(
            |(track, clip, start, at)| Step::Trim {
                track,
                clip,
                start,
                at
            }
        ),
        (index.clone(), -1.0..1.0f64).prop_map(|(track, delta)| Step::MoveTrack { track, delta }),
        (index.clone(), index).prop_map(|(track, clip)| Step::DeleteClip { track, clip }),
        Just(Step::Undo),
        Just(Step::Redo),
        Just(Step::Reopen),
    ]
}

fn initial() -> impl Strategy<Value = EditModel> {
    proptest::collection::vec(1_000..600_000u64, 1..5).prop_map(|lengths| {
        EditModel::with_tracks(
            lengths
                .into_iter()
                .enumerate()
                .map(|(i, length_ms)| Track {
                    id: i as u32 + 1,
                    path: format!("{i}.flac").into(),
                    name: i.to_string(),
                    length_ms,
                    gain_db: 0.0,
                    muted: false,
                    solo: false,
                    clips: Vec::new(),
                })
                .collect(),
        )
    })
}

/// Turns a step into a command on the current model; `None` for undo and redo.
fn resolve(model: &EditModel, step: &Step) -> Option<EditCommand> {
    let span = model.length().max(1_000) as f64;
    let track = |i: usize| &model.tracks[i % model.tracks.len()];
    let clip = |t: &Track, i: usize| t.clips.get(i % t.clips.len().max(1)).map(|c| c.id);
    let ms = |at: Time| match at {
        Time::Anywhere(f) => (f * span) as u64,
        Time::NearEdge {
            track: t,
            clip: c,
            end,
            offset_ms,
        } => {
            let t = track(t);
            let edge = t
                .clips
                .get(c % t.clips.len().max(1))
                .map_or(0, |c| if end { c.end_ms() } else { c.position_ms });
            (edge as i64 + offset_ms).max(0) as u64
        }
    };
    let missing_clip = u32::MAX;
    Some(match *step {
        Step::Remove {
            at,
            width,
            close_gap,
            track: t,
        } => EditCommand::Remove {
            start_ms: ms(at),
            end_ms: ms(at) + (width * span) as u64,
            close_gap,
            tracks: t.map(|i| vec![track(i).id]).unwrap_or_default(),
        },
        Step::Split { at, track: t } => EditCommand::Split {
            at_ms: ms(at),
            track: t.map(|i| track(i).id),
        },
        Step::MoveClip {
            track: t,
            clip: c,
            at,
        } => {
            let t = track(t);
            EditCommand::MoveClip {
                track: t.id,
                clip: clip(t, c).unwrap_or(missing_clip),
                position_ms: ms(at),
            }
        }
        Step::Trim {
            track: t,
            clip: c,
            start,
            at,
        } => {
            let t = track(t);
            EditCommand::TrimClip {
                track: t.id,
                clip: clip(t, c).unwrap_or(missing_clip),
                edge: if start { Edge::Start } else { Edge::End },
                at_ms: ms(at),
            }
        }
        Step::MoveTrack { track: t, delta } => EditCommand::MoveTrack {
            track: track(t).id,
            delta_ms: (delta * span) as i64,
        },
        Step::DeleteClip { track: t, clip: c } => {
            let t = track(t);
            EditCommand::DeleteClip {
                track: t.id,
                clip: clip(t, c).unwrap_or(missing_clip),
            }
        }
        Step::Undo | Step::Redo | Step::Reopen => return None,
    })
}

/// Every clip by (track, clip id): what it plays.
fn audio(model: &EditModel) -> BTreeMap<(u32, u32), (u64, u64)> {
    model
        .tracks
        .iter()
        .flat_map(|t| {
            t.clips
                .iter()
                .map(move |c| ((t.id, c.id), (c.source_start_ms, c.source_end_ms)))
        })
        .collect()
}

fn check_shape(model: &EditModel, context: &str) -> Result<(), TestCaseError> {
    for track in &model.tracks {
        let mut previous: Option<&Clip> = None;
        for clip in &track.clips {
            prop_assert!(
                clip.source_start_ms < clip.source_end_ms && clip.source_end_ms <= track.length_ms,
                "{context}: clip {clip:?} outside its file of {} ms",
                track.length_ms
            );
            prop_assert!(
                clip.len() >= MIN_CLIP_MS,
                "{context}: clip {clip:?} shorter than {MIN_CLIP_MS} ms"
            );
            if let Some(p) = previous {
                prop_assert!(
                    p.end_ms() <= clip.position_ms,
                    "{context}: {p:?} overlaps or comes after {clip:?}"
                );
            }
            previous = Some(clip);
        }
        let mut ids: Vec<u32> = track.clips.iter().map(|c| c.id).collect();
        ids.sort_unstable();
        ids.dedup();
        prop_assert_eq!(ids.len(), track.clips.len(), "{}: clip ids repeat", context);
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig { cases: 2000, ..ProptestConfig::default() })]

    #[test]
    fn any_sequence_of_edits_keeps_the_promises(
        start in initial(),
        steps in proptest::collection::vec(step(), 1..40),
    ) {
        let mut model = start;
        let mut history = History::default();
        // Our own record of what undo and redo must bring back.
        let (mut past, mut future): (Vec<EditModel>, Vec<EditModel>) = (Vec::new(), Vec::new());
        for (n, step) in steps.iter().enumerate() {
            let before = model.clone();
            let context = format!("step {n} {step:?}");
            match resolve(&model, step) {
                Some(command) => {
                    let context = format!("{context} = {command:?}");
                    history.apply(&mut model, &command);
                    if model != before {
                        past.push(before.clone());
                        future.clear();
                    }
                    if let EditCommand::MoveClip { track, clip, .. }
                    | EditCommand::TrimClip { track, clip, .. } = command
                    {
                        // Only the clip in hand changes what it plays; the others only move.
                        let (mut a, mut b) = (audio(&before), audio(&model));
                        a.remove(&(track, clip));
                        b.remove(&(track, clip));
                        prop_assert_eq!(a, b, "{}: other clips lost audio", context);
                    }
                    if let EditCommand::MoveTrack { .. } = command {
                        prop_assert_eq!(audio(&before), audio(&model), "{}", context);
                    }
                    check_shape(&model, &context)?;
                }
                None if matches!(step, Step::Reopen) => {
                    let mut reopened: EditModel =
                        serde_json::from_slice(&serde_json::to_vec(&model).unwrap()).unwrap();
                    reopened.complete();
                    prop_assert_eq!(&reopened, &model, "{}: reopening changed the edit", context);
                }
                None if matches!(step, Step::Undo) => {
                    history.undo(&mut model);
                    if let Some(expected) = past.pop() {
                        future.push(before);
                        prop_assert_eq!(&model, &expected, "{}: undo", context);
                    } else {
                        prop_assert_eq!(&model, &before, "{}: undo with nothing to undo", context);
                    }
                }
                None => {
                    history.redo(&mut model);
                    if let Some(expected) = future.pop() {
                        past.push(before);
                        prop_assert_eq!(&model, &expected, "{}: redo", context);
                    } else {
                        prop_assert_eq!(&model, &before, "{}: redo with nothing to redo", context);
                    }
                }
            }
        }
    }
}
