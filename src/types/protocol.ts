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
