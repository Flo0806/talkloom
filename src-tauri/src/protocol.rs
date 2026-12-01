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

/// One file of a transcription job: one speaker per file.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SpeakerFile {
    pub path: PathBuf,
    pub speaker: String,
}

/// Sent once to a transcription worker on stdin.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscribeJob {
    pub files: Vec<SpeakerFile>,
    /// ISO code like "de", or `None` to detect it.
    pub language: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TranscribeStage {
    LoadingModel,
    Reading,
    Recognizing,
    Writing,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum TranscribeEvent {
    /// `file` indexes the job's files; `fraction` is 0..1 within the stage.
    Progress {
        file: usize,
        stage: TranscribeStage,
        fraction: f32,
    },
    #[serde(rename_all = "camelCase")]
    Finished {
        markdown: PathBuf,
        json: PathBuf,
        /// The first lines of the transcript, to show right away.
        preview: String,
    },
    Failed {
        code: TranscribeErrorCode,
        file: Option<usize>,
        message: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TranscribeErrorCode {
    ModelMissing,
    ModelBroken,
    Unreadable,
    Recognition,
    Write,
    /// The worker process ended without a result (crash, out of memory).
    Crashed,
}

/// State of the speech models, sent whenever it changes.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ModelStatus {
    pub ready: bool,
    pub downloading: bool,
    pub done_bytes: u64,
    pub total_bytes: u64,
    /// Why the last download failed, if it did.
    pub error: Option<ModelError>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelError {
    Network,
    Checksum,
    Write,
}
