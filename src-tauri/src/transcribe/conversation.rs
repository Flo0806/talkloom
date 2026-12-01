//! Turns per-speaker segments into one conversation and writes it as Markdown and JSON.
//! Pure, so the format is easy to test.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Word {
    pub text: String,
    pub start_ms: u64,
    pub end_ms: u64,
    pub probability: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Segment {
    /// Index into the speaker list; set when a transcript is put together.
    pub speaker: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    pub words: Vec<Word>,
}

/// One block of speech by one person, as shown in the transcript.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Turn {
    pub speaker: usize,
    pub start_ms: u64,
    pub end_ms: u64,
    pub text: String,
    /// Starts while someone else is still talking.
    pub overlaps: bool,
    pub segments: Vec<Segment>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Header {
    pub speakers: Vec<String>,
    pub files: Vec<String>,
    pub duration_ms: u64,
    pub model: String,
    pub created: String,
}

/// Gaps up to this long between two segments of one speaker stay in one turn.
const JOIN_GAP_MS: u64 = 1500;
const OVERLAP_LOOKBACK: usize = 32;

/// Sorts all segments by time and joins consecutive ones of the same speaker into turns.
pub fn conversation(mut segments: Vec<Segment>) -> Vec<Turn> {
    segments.sort_by_key(|s| (s.start_ms, s.speaker));
    let mut turns: Vec<Turn> = Vec::new();
    for segment in segments {
        if let Some(last) = turns.last_mut()
            && last.speaker == segment.speaker
            && segment.start_ms <= last.end_ms + JOIN_GAP_MS
        {
            last.end_ms = last.end_ms.max(segment.end_ms);
            last.text.push(' ');
            last.text.push_str(&segment.text);
            last.segments.push(segment);
            continue;
        }
        // A long earlier turn can still be running behind shorter later ones, so look back over
        // several turns instead of stopping at the first that has ended.
        let overlaps = turns
            .iter()
            .rev()
            .take(OVERLAP_LOOKBACK)
            .any(|t| t.speaker != segment.speaker && t.end_ms > segment.start_ms);
        turns.push(Turn {
            speaker: segment.speaker,
            start_ms: segment.start_ms,
            end_ms: segment.end_ms,
            text: segment.text.clone(),
            overlaps,
            segments: vec![segment],
        });
    }
    turns
}

pub fn markdown(header: &Header, turns: &[Turn]) -> String {
    let mut out = String::from("# Transkript\n\n");
    out += &format!("- **Sprecher:** {}\n", header.speakers.join(", "));
    out += &format!("- **Dateien:** {}\n", header.files.join(", "));
    out += &format!("- **Dauer:** {}\n", clock(header.duration_ms));
    out += &format!("- **Modell:** {}\n", header.model);
    out += &format!("- **Erstellt:** {}\n\n", header.created);
    for turn in turns {
        let name = header
            .speakers
            .get(turn.speaker)
            .map_or("?", String::as_str);
        let overlap = if turn.overlaps {
            " *(gleichzeitig)*"
        } else {
            ""
        };
        out += &format!(
            "[{}-{}] **{name}:**{overlap} {}\n\n",
            clock(turn.start_ms),
            clock(turn.end_ms),
            turn.text
        );
    }
    out
}

pub fn json(header: &Header, turns: &[Turn]) -> String {
    #[derive(Serialize)]
    struct Document<'a> {
        header: &'a Header,
        turns: &'a [Turn],
    }
    serde_json::to_string_pretty(&Document { header, turns }).expect("plain data serializes")
}

/// `00:12:03`
pub fn clock(ms: u64) -> String {
    let s = ms / 1000;
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seg(speaker: usize, start: u64, end: u64, text: &str) -> Segment {
        Segment {
            speaker,
            start_ms: start,
            end_ms: end,
            text: text.into(),
            words: Vec::new(),
        }
    }

    #[test]
    fn sorts_speakers_into_one_timeline() {
        let turns = conversation(vec![
            seg(1, 5000, 6000, "Hallo Lena."),
            seg(0, 1000, 2000, "Hallo Tom."),
        ]);
        let order: Vec<_> = turns.iter().map(|t| t.speaker).collect();
        assert_eq!(order, vec![0, 1]);
    }

    #[test]
    fn joins_close_segments_of_one_speaker() {
        let turns = conversation(vec![seg(0, 0, 1000, "Eins."), seg(0, 2000, 3000, "Zwei.")]);
        assert_eq!(turns.len(), 1);
        assert_eq!(turns[0].text, "Eins. Zwei.");
        assert_eq!((turns[0].start_ms, turns[0].end_ms), (0, 3000));
    }

    #[test]
    fn keeps_turns_apart_after_a_long_pause() {
        let turns = conversation(vec![seg(0, 0, 1000, "Eins."), seg(0, 9000, 9500, "Zwei.")]);
        assert_eq!(turns.len(), 2);
    }

    #[test]
    fn another_speaker_in_between_splits_the_turn() {
        let turns = conversation(vec![
            seg(0, 0, 1000, "A"),
            seg(1, 1100, 1200, "B"),
            seg(0, 1300, 2000, "C"),
        ]);
        assert_eq!(
            turns.iter().map(|t| t.text.as_str()).collect::<Vec<_>>(),
            vec!["A", "B", "C"]
        );
    }

    #[test]
    fn marks_interruptions() {
        let turns = conversation(vec![
            seg(0, 0, 5000, "Lang."),
            seg(1, 3000, 4000, "Dazwischen."),
        ]);
        assert!(!turns[0].overlaps);
        assert!(turns[1].overlaps);
    }

    #[test]
    fn long_earlier_turn_still_counts_as_running() {
        let turns = conversation(vec![
            seg(0, 0, 10_000, "Lange Rede."),
            seg(1, 1000, 1500, "Ja."),
            seg(2, 3000, 3500, "Genau."),
        ]);
        assert!(turns[2].overlaps);
    }

    #[test]
    fn markdown_shows_time_name_and_overlap() {
        let header = Header {
            speakers: vec!["Lena".into(), "Tom".into()],
            files: vec!["Lena.flac".into(), "Tom.flac".into()],
            duration_ms: 3_723_000,
            model: "large-v3-turbo".into(),
            created: "2026-12-01 19:30".into(),
        };
        let turns = conversation(vec![
            seg(0, 723_000, 727_000, "Na?"),
            seg(1, 725_000, 726_000, "Ja!"),
        ]);
        let md = markdown(&header, &turns);
        assert!(md.contains("- **Dauer:** 01:02:03"));
        assert!(md.contains("[00:12:03-00:12:07] **Lena:** Na?"));
        assert!(md.contains("[00:12:05-00:12:06] **Tom:** *(gleichzeitig)* Ja!"));
    }
}
