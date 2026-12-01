// Fake Tauri backend for the E2E tests: answers every command the UI sends and lets a test
// script events and replies through `window.mock`.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import type {
  EditSnapshot,
  EditTrack,
  EngineEvent,
  ModelStatus,
  Source,
} from "../../src/types/protocol";

type Handler = (args: Record<string, unknown>) => unknown;

export type MockControl = {
  /** Every command the UI sent, in order. */
  calls: { cmd: string; args: Record<string, unknown> }[];
  /** Replaces the reply of one command. */
  on(cmd: string, handler: Handler): void;
  emit(event: string, payload: unknown): Promise<void>;
  sources: Source[];
  /** Opens an edit with these tracks (or none), as Rust would report it. */
  openEdit(tracks: EditTrack[], extra?: Partial<EditSnapshot>): Promise<void>;
  edit: EditSnapshot | null;
  track: typeof track;
};

declare global {
  interface Window {
    mock: MockControl;
  }
}

const sources: Source[] = [
  { id: "1", app: "Discord", title: "", playing: true },
  { id: "2", app: "Firefox", title: "Lofi Girl - beats to relax/study to", playing: true },
  { id: "3", app: "Spotify", title: "", playing: false },
];

const model: ModelStatus = {
  ready: true,
  downloading: false,
  doneBytes: 0,
  totalBytes: 0,
  error: null,
};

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
  mockWindows("main");
  const handlers = new Map<string, Handler>();
  const control: MockControl = {
    calls: [],
    on: (cmd, handler) => handlers.set(cmd, handler),
    emit: (event, payload) => emit(event, payload),
    sources,
    edit: null,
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

  const engine = (e: EngineEvent) => setTimeout(() => emit("engine", e), 5);
  handlers.set("engine_send", (args) => {
    const command = args.command as { type: string };
    if (command.type === "sync") engine({ type: "sources", sources: control.sources });
    return null;
  });
  handlers.set("models_status", () => model);
  handlers.set("edit_get", () => control.edit);
  handlers.set("edit_peaks", (args) => peaksFor(control.edit, args.track as number));
  handlers.set("edit_preview", () => control.edit?.tracks ?? []);
  handlers.set("edit_add", () => []);

  mockIPC(
    (cmd, args) => {
      const payload = (args ?? {}) as Record<string, unknown>;
      control.calls.push({ cmd, args: payload });
      return handlers.get(cmd)?.(payload) ?? null;
    },
    { shouldMockEvents: true },
  );
}
