// Fake Tauri backend for the E2E tests: answers every command the UI sends and lets a test
// script events and replies through `window.mock`.
import { mockIPC, mockWindows } from "@tauri-apps/api/mocks";
import { emit } from "@tauri-apps/api/event";
import type { EngineEvent, ModelStatus, Source } from "../../src/types/protocol";

type Handler = (args: Record<string, unknown>) => unknown;

export type MockControl = {
  /** Every command the UI sent, in order. */
  calls: { cmd: string; args: Record<string, unknown> }[];
  /** Replaces the reply of one command. */
  on(cmd: string, handler: Handler): void;
  emit(event: string, payload: unknown): Promise<void>;
  sources: Source[];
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

export function installBackend() {
  mockWindows("main");
  const handlers = new Map<string, Handler>();
  const control: MockControl = {
    calls: [],
    on: (cmd, handler) => handlers.set(cmd, handler),
    emit: (event, payload) => emit(event, payload),
    sources,
  };
  window.mock = control;

  const engine = (e: EngineEvent) => setTimeout(() => emit("engine", e), 5);
  handlers.set("engine_send", (args) => {
    const command = args.command as { type: string };
    if (command.type === "sync") engine({ type: "sources", sources: control.sources });
    return null;
  });
  handlers.set("models_status", () => model);

  mockIPC(
    (cmd, args) => {
      const payload = (args ?? {}) as Record<string, unknown>;
      control.calls.push({ cmd, args: payload });
      return handlers.get(cmd)?.(payload) ?? null;
    },
    { shouldMockEvents: true },
  );
}
