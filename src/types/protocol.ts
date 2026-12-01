// Mirror of `src-tauri/src/protocol.rs`. Keep both in sync.

export type SourceId = string;

export type Source = {
  id: SourceId;
  app: string;
  title: string;
  playing: boolean;
};

export type RecordMode = "mix" | "tracks" | "both";

export type Command =
  | { type: "sync" }
  | { type: "startRecording"; sources: SourceId[]; mode: RecordMode }
  | { type: "stopRecording" };

export type ErrorCode =
  | "unsupported"
  | "audioSystem"
  | "write"
  | "repair"
  | "noSources"
  | "engineRestarted";

export type EngineEvent =
  | { type: "sources"; sources: Source[] }
  | { type: "tick"; levels: [SourceId, number][]; recordingMs: number | null }
  | { type: "recordingStarted"; folder: string }
  | { type: "recordingFinished"; folder: string; files: string[] }
  | { type: "repaired"; files: string[] }
  | { type: "error"; code: ErrorCode; message: string };

export type TranscribeStage = "loadingModel" | "preparing" | "recognizing";

export type TranscribeErrorCode =
  | "modelMissing"
  | "modelBroken"
  | "unreadable"
  | "recognition"
  | "write"
  | "crashed";

export type FileState =
  | { state: "pending" }
  | { state: "done"; turns: number; durationMs: number }
  | { state: "failed"; code: TranscribeErrorCode };

export type ProjectFile = { id: number; path: string; speaker: string } & FileState;

export type PreviewLine = { startMs: number; speaker: string; text: string; overlaps: boolean };

export type ProjectSnapshot = {
  folder: string;
  files: ProjectFile[];
  language: string | null;
  detectedLanguage: string | null;
  markdown: string | null;
  json: string | null;
  preview: PreviewLine[];
  running: boolean;
};

export type RunEvent =
  | { type: "progress"; file: number; stage: TranscribeStage; fraction: number }
  | { type: "failed"; code: TranscribeErrorCode };

export type ModelError = "network" | "checksum" | "write";

export type ModelStatus = {
  ready: boolean;
  downloading: boolean;
  doneBytes: number;
  totalBytes: number;
  error: ModelError | null;
};

export type Span = { startMs: number; endMs: number };

export type Clip = { id: number; sourceStartMs: number; sourceEndMs: number; positionMs: number };

export type EditCommand =
  | { type: "remove"; startMs: number; endMs: number; closeGap: boolean; tracks: number[] }
  | { type: "split"; atMs: number; track: number | null }
  | { type: "moveClip"; track: number; clip: number; positionMs: number }
  | { type: "trimClip"; track: number; clip: number; edge: "start" | "end"; atMs: number }
  | { type: "moveTrack"; track: number; deltaMs: number }
  | { type: "deleteClip"; track: number; clip: number }
  | { type: "setGain"; track: number; gainDb: number }
  | { type: "setMuted"; track: number; muted: boolean }
  | { type: "setSolo"; track: number; solo: boolean }
  | { type: "removeTrack"; track: number };

export type EditTrack = {
  id: number;
  name: string;
  path: string;
  lengthMs: number;
  gainDb: number;
  muted: boolean;
  solo: boolean;
  audible: boolean;
  peaks: boolean;
  clips: Clip[];
};

export type EditError = "unreadable" | "noOutput" | "playback" | "write" | "cancelled" | "notSaved";

export type EditSnapshot = {
  folder: string;
  tracks: EditTrack[];
  loading: string[];
  lengthMs: number;
  canUndo: boolean;
  canRedo: boolean;
  job: "loudness" | "export" | null;
  jobFraction: number;
  exported: string[];
  error: EditError | null;
  /** The file `error` is about, when it is about one. */
  errorFile: string | null;
  /** Files of the edit that are gone; their tracks and cuts wait until they are back. */
  missing: string[];
};

export type Playhead = { playing: boolean; positionMs: number };
