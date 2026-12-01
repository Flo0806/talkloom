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
