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

/// One file for the transcription worker. `id` is the file's id in its project.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct WorkerFile {
    pub id: u32,
    pub path: PathBuf,
}

/// Sent once to a transcription worker on stdin.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TranscribeJob {
    pub files: Vec<WorkerFile>,
    /// ISO code like "de", or `None` to detect it per file.
    pub language: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum TranscribeStage {
    LoadingModel,
    /// Reading the file and finding the speech; no fraction known.
    Preparing,
    Recognizing,
}

/// What a worker reports on stdout.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum WorkerEvent {
    /// `fraction` is 0..1 within the stage.
    Progress {
        file: u32,
        stage: TranscribeStage,
        fraction: f32,
    },
    #[serde(rename_all = "camelCase")]
    FileDone {
        file: u32,
        language: Option<String>,
        duration_ms: u64,
        segments: Vec<crate::transcribe::Segment>,
    },
    FileFailed {
        file: u32,
        code: TranscribeErrorCode,
        message: String,
    },
    /// The whole job failed (no model, ...); no more events follow.
    Failed {
        code: TranscribeErrorCode,
        message: String,
    },
    /// All files were handled.
    Done,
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum FileState {
    /// Not recognised yet, or marked to be recognised again.
    Pending,
    #[serde(rename_all = "camelCase")]
    Done {
        turns: usize,
        duration_ms: u64,
    },
    Failed {
        code: TranscribeErrorCode,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectFile {
    pub id: u32,
    pub path: PathBuf,
    pub speaker: String,
    #[serde(flatten)]
    pub state: FileState,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewLine {
    pub start_ms: u64,
    pub speaker: String,
    pub text: String,
    pub overlaps: bool,
}

/// Everything the window shows about the open transcript, sent after every change.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSnapshot {
    pub folder: PathBuf,
    pub files: Vec<ProjectFile>,
    /// Chosen language, `None` for automatic.
    pub language: Option<String>,
    /// What was detected, for "Deutsch erkannt".
    pub detected_language: Option<String>,
    pub markdown: Option<PathBuf>,
    pub json: Option<PathBuf>,
    pub preview: Vec<PreviewLine>,
    pub running: bool,
}

/// Progress of the running job, sent to the window as it comes.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum RunEvent {
    Progress {
        file: u32,
        stage: TranscribeStage,
        fraction: f32,
    },
    /// The job stopped before finishing everything.
    Failed { code: TranscribeErrorCode },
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

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditTrack {
    pub id: u32,
    pub name: String,
    pub path: PathBuf,
    pub length_ms: u64,
    pub gain_db: f32,
    pub muted: bool,
    pub solo: bool,
    /// Heard, taking mute and solo into account.
    pub audible: bool,
    /// The waveform is ready to fetch.
    pub peaks: bool,
    pub clips: Vec<crate::edit::model::Clip>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditJob {
    Loudness,
    Export,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EditSnapshot {
    pub folder: PathBuf,
    pub tracks: Vec<EditTrack>,
    /// Files still being read in.
    pub loading: Vec<PathBuf>,
    pub length_ms: u64,
    pub can_undo: bool,
    pub can_redo: bool,
    pub job: Option<EditJob>,
    pub job_fraction: f32,
    pub exported: Vec<PathBuf>,
    pub error: Option<EditError>,
    /// The file `error` is about, when it is about one.
    pub error_file: Option<PathBuf>,
    /// Files of the edit that are gone; their tracks and cuts wait until they are back.
    pub missing: Vec<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EditError {
    Unreadable,
    NoOutput,
    Playback,
    Write,
    /// Not a failure: the export was stopped and nothing was kept.
    Cancelled,
    /// The cuts could not be saved (disk full, data folder not writable).
    NotSaved,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playhead {
    pub playing: bool,
    pub position_ms: u64,
}
