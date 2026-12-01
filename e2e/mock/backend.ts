// Fake Tauri backend for the E2E tests: answers every command the UI sends, plays the engine,
// the transcription worker and the editor just far enough for the UI's journeys, and lets a
// test script events and replies through `window.mock`. It does not copy Rust's edit rules:
// edit tests check which commands the UI sends.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import type {
  EditSnapshot,
  EditTrack,
  EngineEvent,
  ModelStatus,
  ProjectFile,
  ProjectSnapshot,
  Source,
} from "../../src/types/protocol";

type Handler = (args: Record<string, unknown>) => unknown;

/** Set before the app loads with `page.addInitScript`. */
export type MockSetup = { modelReady?: boolean };

export type MockControl = {
  /** Every command the UI sent, in order. */
  calls: { cmd: string; args: Record<string, unknown> }[];
  /** Replaces the reply of one command. */
  on(cmd: string, handler: Handler): void;
  emit(event: string, payload: unknown): Promise<void>;
  sources: Source[];
  /** What the file dialog returns, and whether question dialogs are answered with OK. */
  pick: string[] | null;
  savePath: string | null;
  answer: boolean;
  /** Opens an edit with these tracks (or none), as Rust would report it. */
  openEdit(tracks: EditTrack[], extra?: Partial<EditSnapshot>): Promise<void>;
  edit: EditSnapshot | null;
  project: ProjectSnapshot | null;
  track: typeof track;
};

declare global {
  interface Window {
    mock: MockControl;
    mockSetup?: MockSetup;
  }
}

const FOLDER = "/home/flo/Musik/Talkloom/2026-12-01 18-40-00";

const sources: Source[] = [
  { id: "1", app: "Discord", title: "", playing: true },
  { id: "2", app: "Firefox", title: "Lofi Girl - beats to relax/study to", playing: true },
  { id: "3", app: "Spotify", title: "", playing: false },
];

const baseName = (path: string) => (path.split("/").pop() ?? path).replace(/\.[^.]+$/, "");
const folderOf = (path: string) => path.slice(0, path.lastIndexOf("/"));
const later = (ms: number, run: () => void) => setTimeout(run, ms);

/** A track of `seconds` length as one clip, like a freshly added file. */
export function track(id: number, name: string, seconds: number): EditTrack {
  const lengthMs = seconds * 1000;
  return {
    id,
    name,
    path: `/home/flo/Musik/Talkloom/Runde/${name}.flac`,
    lengthMs,
    gainDb: 0,
    muted: false,
    solo: false,
    audible: true,
    peaks: true,
    clips: [{ id, sourceStartMs: 0, sourceEndMs: lengthMs, positionMs: 0 }],
  };
}

/** Speech-like waveform bytes, one per 10 ms, the same for the same track. */
function peaksFor(edit: EditSnapshot | null, id: number): ArrayBuffer {
  const length = edit?.tracks.find((t) => t.id === id)?.lengthMs ?? 0;
  const values = new Uint8Array(Math.ceil(length / 10));
  for (let i = 0; i < values.length; i++) {
    const talking = Math.sin(i / (90 + id * 13)) + Math.sin(i / 37 + id) > 0.4;
    values[i] = talking ? 60 + ((i * 7919 + id * 104729) % 170) : (i * 31) % 12;
  }
  return values.buffer;
}

export function installBackend() {
  const setup = window.mockSetup ?? {};
  mockWindows("main");
  const handlers = new Map<string, Handler>();
  const model: ModelStatus = {
    ready: setup.modelReady ?? true,
    downloading: false,
    doneBytes: 0,
    totalBytes: 874_000_000,
    error: null,
  };

  const control: MockControl = {
    calls: [],
    on: (cmd, handler) => handlers.set(cmd, handler),
    emit: (event, payload) => emit(event, payload),
    sources,
    pick: null,
    savePath: null,
    answer: true,
    edit: null,
    project: null,
    track,
    async openEdit(tracks, extra = {}) {
      control.edit = {
        folder: "/home/flo/Musik/Talkloom/Runde",
        tracks,
        loading: [],
        lengthMs: Math.max(0, ...tracks.map((t) => t.lengthMs)),
        canUndo: false,
        canRedo: false,
        job: null,
        jobFraction: 0,
        exported: [],
        error: null,
        errorFile: null,
        missing: [],
        ...extra,
      };
      await emit("edit", control.edit);
    },
  };
  window.mock = control;

  // Dialogs.
  handlers.set("plugin:dialog|open", () => control.pick);
  handlers.set("plugin:dialog|save", () => control.savePath);
  handlers.set("plugin:dialog|message", (args) => {
    // `ask` with own labels arrives as { OkCancelCustom: [ok, cancel] } and expects one back.
    const buttons = args.buttons as { OkCancelCustom?: [string, string] } | string | undefined;
    const [ok, cancel] =
      typeof buttons === "object" && buttons.OkCancelCustom
        ? buttons.OkCancelCustom
        : ["Yes", "No"];
    return control.answer ? ok : cancel;
  });

  // Engine: sources, recording with a running clock, the finished files.
  let recording: { since: number; sources: string[]; mode: string } | null = null;
  const engine = (e: EngineEvent) => later(5, () => void emit("engine", e));
  handlers.set("engine_send", (args) => {
    const command = args.command as { type: string; sources?: string[]; mode?: string };
    if (command.type === "sync") engine({ type: "sources", sources: control.sources });
    if (command.type === "startRecording") {
      recording = { since: Date.now(), sources: command.sources ?? [], mode: command.mode ?? "" };
      engine({ type: "recordingStarted", folder: FOLDER });
    }
    if (command.type === "stopRecording" && recording) {
      const names = recording.sources.map((id) => {
        const s = control.sources.find((x) => x.id === id)!;
        return s.title ? `${s.app} - ${s.title}` : s.app;
      });
      const tracks = recording.mode === "mix" ? [] : names.map((n) => `${FOLDER}/${n}.flac`);
      const mix = recording.mode === "tracks" ? [] : [`${FOLDER}/Mix.flac`];
      recording = null;
      engine({ type: "recordingFinished", folder: FOLDER, files: [...mix, ...tracks] });
    }
    return null;
  });
  setInterval(() => {
    if (!recording) return;
    const levels: [string, number][] = control.sources.map((s) => [s.id, s.playing ? 0.3 : 0]);
    engine({ type: "tick", levels, recordingMs: Date.now() - recording.since });
  }, 100);

  // Transcription: the model download, a project, a run that finishes every file.
  const models = () => void emit("models", { ...model });
  handlers.set("models_status", () => ({ ...model }));
  handlers.set("models_download", () => {
    model.downloading = true;
    let step = 0;
    const tick = setInterval(() => {
      step += 1;
      model.doneBytes = Math.min(model.totalBytes, (step * model.totalBytes) / 4);
      if (step >= 4) {
        clearInterval(tick);
        Object.assign(model, { downloading: false, ready: true });
      }
      models();
    }, 120);
    return null;
  });
  const project = () => {
    if (control.project) void emit("project", structuredClone(control.project));
  };
  handlers.set("project_get", () => control.project);
  handlers.set("project_close", () => {
    control.project = null;
    return null;
  });
  handlers.set("project_discard", () => {
    control.project = null;
    return null;
  });
  handlers.set("project_add", (args) => {
    const paths = args.paths as string[];
    control.project ??= {
      folder: folderOf(paths[0]!),
      files: [],
      language: null,
      detectedLanguage: null,
      markdown: null,
      json: null,
      preview: [],
      running: false,
    };
    const p = control.project;
    for (const path of paths) {
      if (p.files.some((f) => f.path === path)) continue;
      const id = Math.max(0, ...p.files.map((f) => f.id)) + 1;
      p.files.push({ id, path, speaker: baseName(path), state: "pending" });
    }
    project();
    return null;
  });
  handlers.set("project_rename", (args) => {
    const file = control.project?.files.find((f) => f.id === args.file);
    if (file) file.speaker = args.speaker as string;
    project();
    return null;
  });
  handlers.set("transcribe_start", () => {
    const p = control.project;
    if (!p) return null;
    p.running = true;
    project();
    const queue = p.files.filter((f) => f.state !== "done");
    let delay = 50;
    for (const file of queue) {
      for (const [stage, fraction] of [
        ["preparing", 0],
        ["recognizing", 0.3],
        ["recognizing", 0.7],
      ] as const) {
        later(
          (delay += 150),
          () => void emit("run", { type: "progress", file: file.id, stage, fraction }),
        );
      }
      later((delay += 150), () => {
        const done: ProjectFile = { ...file, state: "done", turns: 4, durationMs: 300_000 };
        p.files = p.files.map((f) => (f.id === file.id ? { ...done, speaker: f.speaker } : f));
        p.preview.push({
          startMs: p.preview.length * 4_000,
          speaker: p.files.find((f) => f.id === file.id)!.speaker,
          text: "Also, wo waren wir stehen geblieben?",
          overlaps: false,
        });
        project();
      });
    }
    later((delay += 100), () => {
      p.running = false;
      p.markdown = `${p.folder}/Transkript.md`;
      p.json = `${p.folder}/Transkript.json`;
      project();
    });
    return null;
  });

  // Editor: opens files as tracks; commands are recorded and make undo possible.
  const edited = () => {
    if (control.edit) void emit("edit", structuredClone(control.edit));
  };
  handlers.set("edit_get", () => control.edit);
  handlers.set("edit_peaks", (args) => peaksFor(control.edit, args.track as number));
  handlers.set("edit_preview", () => control.edit?.tracks ?? []);
  handlers.set("edit_add", (args) => {
    const paths = args.paths as string[];
    const tracks = control.edit?.tracks ?? [];
    for (const path of paths) {
      if (tracks.some((t) => t.path === path)) continue;
      const id = Math.max(0, ...tracks.map((t) => t.id)) + 1;
      tracks.push({ ...track(id, baseName(path), 300 + id * 60), path });
    }
    void control.openEdit(tracks, { folder: folderOf(paths[0]!) });
    return [];
  });
  handlers.set("edit_command", () => {
    if (control.edit) Object.assign(control.edit, { canUndo: true, canRedo: false });
    edited();
    return null;
  });
  handlers.set("edit_undo", () => {
    if (control.edit) Object.assign(control.edit, { canUndo: false, canRedo: true });
    edited();
    return null;
  });

  mockIPC(
    (cmd, args) => {
      const payload = (args ?? {}) as Record<string, unknown>;
      control.calls.push({ cmd, args: payload });
      return handlers.get(cmd)?.(payload) ?? null;
    },
    { shouldMockEvents: true },
  );
}
