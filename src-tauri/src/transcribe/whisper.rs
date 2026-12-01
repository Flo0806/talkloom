//! Speech detection and recognition with whisper.cpp.
//!
//! Whisper invents text in long silence ("Untertitel im Auftrag des ZDF", loops). So the VAD
//! finds the speech first, and only stretches of the file around it are transcribed.
//!
//! The stretches stay contiguous: short pauses are kept as they are, so each window needs a
//! single offset and times stay exact. Packing speech from far apart into one window was tried
//! and dropped: Whisper's word times are too rough to split its sentences back apart.

use std::path::Path;

use thiserror::Error;
use whisper_rs::{
    FullParams, SamplingStrategy, WhisperContext, WhisperContextParameters, WhisperVadContext,
    WhisperVadContextParams, WhisperVadParams,
};

use super::{
    audio::WHISPER_RATE,
    conversation::{Segment, Word},
};

/// Speech parts with pauses up to this long share a window. Whisper invents text only in long
/// silence, and every window costs a full 30 s pass, so fewer windows are much faster.
const JOIN_GAP_S: f32 = 3.0;
/// Below Whisper's 30 s, so nothing at the end of a window gets cut off.
const MAX_WINDOW_S: f32 = 28.0;
/// Context around each speech part, so first and last syllables are not cut.
const PAD_S: f32 = 0.2;

/// Classic Whisper hallucinations on silence or music, trained in from subtitle files.
const HALLUCINATIONS: [&str; 5] = [
    "untertitel im auftrag des zdf",
    "untertitel der amara.org-community",
    "untertitelung des zdf",
    "vielen dank fürs zuschauen",
    "copyright wdr",
];

#[derive(Debug, Error)]
pub enum WhisperFailure {
    #[error("cannot load the speech model")]
    Load,
    #[error("speech recognition failed")]
    Run,
}

pub struct Transcriber {
    context: WhisperContext,
    vad: WhisperVadContext,
}

impl Transcriber {
    pub fn load(model: &Path, vad_model: &Path) -> Result<Self, WhisperFailure> {
        let model = model.to_str().ok_or(WhisperFailure::Load)?;
        let vad_model = vad_model.to_str().ok_or(WhisperFailure::Load)?;
        let mut params = WhisperContextParameters::default();
        params.use_gpu(true);
        let context =
            WhisperContext::new_with_params(model, params).map_err(|_| WhisperFailure::Load)?;
        let mut vad_params = WhisperVadContextParams::new();
        vad_params.set_n_threads(threads());
        let vad =
            WhisperVadContext::new(vad_model, vad_params).map_err(|_| WhisperFailure::Load)?;
        Ok(Self { context, vad })
    }

    /// `language` is an ISO code ("de") or `None` to detect it. `progress` gets 0..1.
    /// Returns the segments and the language used.
    pub fn run(
        &mut self,
        samples: &[f32],
        language: Option<&str>,
        mut progress: impl FnMut(f32),
    ) -> Result<(Vec<Segment>, Option<String>), WhisperFailure> {
        let windows = self.speech_windows(samples)?;
        let total: usize = windows.iter().map(|(a, b)| b - a).sum::<usize>().max(1);
        let mut state = self
            .context
            .create_state()
            .map_err(|_| WhisperFailure::Run)?;
        let eot = self.context.token_eot();
        let (mut segments, mut done) = (Vec::new(), 0);
        // Detected once, on the longest window, and then kept for the whole file: a short
        // "Ja." alone is easily taken for another language.
        let language = match language {
            Some(language) => Some(language.to_owned()),
            None => match windows.iter().max_by_key(|(a, b)| b - a) {
                Some(&(start, end)) => detect_language(&mut state, &samples[start..end])?,
                None => None,
            },
        };
        progress(0.0);

        for (start, end) in windows {
            let mut params = FullParams::new(SamplingStrategy::BeamSearch {
                beam_size: 5,
                patience: -1.0,
            });
            params.set_language(Some(language.as_deref().unwrap_or("auto")));
            params.set_n_threads(threads());
            params.set_token_timestamps(true);
            // Every window stands alone, so a hallucination cannot carry over into the next one.
            params.set_no_context(true);
            params.set_suppress_nst(true);
            params.set_print_special(false);
            params.set_print_progress(false);
            params.set_print_realtime(false);
            params.set_print_timestamps(false);
            state
                .full(params, &samples[start..end])
                .map_err(|_| WhisperFailure::Run)?;

            let offset_ms = start as u64 * 1000 / u64::from(WHISPER_RATE);
            let time = |centiseconds: i64| offset_ms + cs_to_ms(centiseconds);
            for segment in state.as_iter() {
                let text = segment
                    .to_str_lossy()
                    .map(|t| t.trim().to_owned())
                    .unwrap_or_default();
                if text.is_empty() || is_hallucination(&text) {
                    continue;
                }
                let mut words: Vec<Word> = Vec::new();
                for i in 0..segment.n_tokens() {
                    let Some(token) = segment.get_token(i) else {
                        continue;
                    };
                    if token.token_id() >= eot {
                        continue;
                    }
                    let piece = token
                        .to_str_lossy()
                        .map(|t| t.into_owned())
                        .unwrap_or_default();
                    let data = token.token_data();
                    let (t0, t1) = (time(data.t0), time(data.t1));
                    match words.last_mut() {
                        Some(word) if !piece.starts_with(' ') => {
                            word.text.push_str(&piece);
                            word.end_ms = t1.max(word.end_ms);
                            word.probability = word.probability.min(data.p);
                        }
                        _ => words.push(Word {
                            text: piece.trim_start().to_owned(),
                            start_ms: t0,
                            end_ms: t1,
                            probability: data.p,
                        }),
                    }
                }
                words.retain(|w| !w.text.is_empty());
                segments.push(Segment {
                    speaker: 0,
                    start_ms: time(segment.start_timestamp()),
                    end_ms: time(segment.end_timestamp()),
                    text,
                    words,
                });
            }
            done += end - start;
            progress(done as f32 / total as f32);
        }
        Ok((segments, language))
    }

    fn speech_windows(&mut self, samples: &[f32]) -> Result<Vec<(usize, usize)>, WhisperFailure> {
        if samples.is_empty() {
            return Ok(Vec::new());
        }
        let speech = self
            .vad
            .segments_from_samples(WhisperVadParams::new(), samples)
            .map_err(|_| WhisperFailure::Run)?;
        // VAD times are centiseconds.
        let spans = speech.map(|s| (s.start / 100.0, s.end / 100.0));
        Ok(windows(spans, samples.len()))
    }
}

fn detect_language(
    state: &mut whisper_rs::WhisperState,
    audio: &[f32],
) -> Result<Option<String>, WhisperFailure> {
    let mut params = FullParams::new(SamplingStrategy::Greedy { best_of: 1 });
    params.set_language(Some("auto"));
    params.set_detect_language(true);
    params.set_n_threads(threads());
    params.set_print_progress(false);
    params.set_print_realtime(false);
    state.full(params, audio).map_err(|_| WhisperFailure::Run)?;
    Ok(whisper_rs::get_lang_str(state.full_lang_id_from_state()).map(str::to_owned))
}

/// Joins speech spans (seconds) into padded, contiguous windows (sample ranges).
fn windows(spans: impl Iterator<Item = (f32, f32)>, len: usize) -> Vec<(usize, usize)> {
    let mut joined: Vec<(f32, f32)> = Vec::new();
    for (start, end) in spans {
        match joined.last_mut() {
            Some(last)
                if start - last.1 <= JOIN_GAP_S && end - last.0 <= MAX_WINDOW_S - 2.0 * PAD_S =>
            {
                last.1 = end;
            }
            _ => joined.push((start, end)),
        }
    }
    let rate = WHISPER_RATE as f32;
    let to_sample = |s: f32| ((s.max(0.0) * rate) as usize).min(len);
    let max = to_sample(MAX_WINDOW_S).max(1);
    let mut windows = Vec::new();
    for (start, end) in joined {
        // A single speech part longer than a window is cut into window-sized stretches.
        let (mut a, b) = (to_sample(start - PAD_S), to_sample(end + PAD_S));
        while a < b {
            windows.push((a, (a + max).min(b)));
            a += max;
        }
    }
    windows
}

fn is_hallucination(text: &str) -> bool {
    let lower = text.to_lowercase();
    let core = lower.trim_matches(|c: char| !c.is_alphanumeric());
    HALLUCINATIONS.iter().any(|h| core.starts_with(h))
}

fn cs_to_ms(centiseconds: i64) -> u64 {
    centiseconds.max(0) as u64 * 10
}

fn threads() -> i32 {
    std::thread::available_parallelism().map_or(4, |n| n.get().min(8) as i32)
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: usize = WHISPER_RATE as usize;

    #[test]
    fn close_speech_shares_one_window() {
        let w = windows([(1.0, 2.0), (4.5, 5.0)].into_iter(), 10 * S);
        assert_eq!(
            w,
            vec![((0.8 * S as f32) as usize, (5.2 * S as f32) as usize)]
        );
    }

    #[test]
    fn long_pause_splits_windows() {
        assert_eq!(
            windows([(1.0, 2.0), (6.0, 7.0)].into_iter(), 10 * S).len(),
            2
        );
    }

    #[test]
    fn windows_never_exceed_the_limit() {
        let spans = (0..200).map(|i| (i as f32 * 2.0, i as f32 * 2.0 + 1.5));
        let w = windows(spans, 500 * S);
        assert!(w.len() > 1);
        assert!(
            w.iter()
                .all(|(a, b)| (b - a) as f32 / S as f32 <= MAX_WINDOW_S)
        );
    }

    #[test]
    fn long_speech_is_cut_without_losing_audio() {
        let w = windows([(0.0, 70.0)].into_iter(), 100 * S);
        let covered: usize = w.iter().map(|(a, b)| b - a).sum();
        assert_eq!(covered, (70.2 * S as f32) as usize);
        assert!(w.windows(2).all(|p| p[0].1 == p[1].0));
    }

    #[test]
    fn padding_stays_inside_the_audio() {
        assert_eq!(windows([(0.0, 1.0)].into_iter(), S / 2), vec![(0, S / 2)]);
    }

    #[test]
    fn known_hallucinations_are_dropped() {
        assert!(is_hallucination("Untertitel im Auftrag des ZDF, 2021"));
        assert!(is_hallucination(" Vielen Dank fürs Zuschauen!"));
        assert!(!is_hallucination("Wir sehen uns im ZDF."));
    }
}
