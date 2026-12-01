//! Messages between the app and the engine process, one JSON object per line.
//! Mirrored for the frontend in `src/types/protocol.ts`.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};

/// Stable id of an audio source for as long as it exists (PipeWire: `object.serial`).
pub type SourceId = String;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub id: SourceId,
    pub app: String,
    /// Tab or stream title, empty when the app gives no useful one.
    pub title: String,
    pub playing: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum RecordMode {
    /// One file with all sources mixed.
    Mix,
    /// One file per source.
    Tracks,
    Both,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Command {
    /// Ask for the full current state, e.g. after the window (re)loaded.
    Sync,
    #[serde(rename_all = "camelCase")]
    StartRecording {
        sources: Vec<SourceId>,
        mode: RecordMode,
    },
    StopRecording,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Event {
    Sources {
        sources: Vec<Source>,
    },
    /// Sent about 20 times a second.
    #[serde(rename_all = "camelCase")]
    Tick {
        /// Highest peak (0..1) per source since the last tick.
        levels: Vec<(SourceId, f32)>,
        /// Recorded time, `None` when not recording.
        recording_ms: Option<u64>,
    },
    #[serde(rename_all = "camelCase")]
    RecordingStarted {
        folder: PathBuf,
    },
    #[serde(rename_all = "camelCase")]
    RecordingFinished {
        folder: PathBuf,
        files: Vec<PathBuf>,
    },
    /// Recordings left over from a hard kill, now finished and playable.
    Repaired {
        files: Vec<PathBuf>,
    },
    Error {
        code: ErrorCode,
        message: String,
    },
}

/// Stable codes, so the UI can word each problem for people, not for developers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ErrorCode {
    /// Audio capture is not implemented on this OS yet.
    Unsupported,
    /// The audio system could not be reached (PipeWire not running, ...).
    AudioSystem,
    /// A file or folder could not be written.
    Write,
    /// A leftover recording could not be repaired.
    Repair,
    /// StartRecording with no usable source.
    NoSources,
    /// The engine process died and was restarted; a running recording was saved.
    EngineRestarted,
}
