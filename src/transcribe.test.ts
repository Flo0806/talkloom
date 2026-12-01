import { afterEach, beforeEach, describe, expect, test, vi } from "vitest";
import type { ProjectFile, ProjectSnapshot, RunEvent } from "./types/protocol";

// The store only talks to Rust through these two; the test plays Rust.
const listeners = new Map<string, (event: { payload: unknown }) => void>();
vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(async (name: string, handler: (event: { payload: unknown }) => void) => {
    listeners.set(name, handler);
    return () => {};
  }),
}));
vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => null) }));

const store = await import("./transcribe");
await store.connectTranscription();

const send = (name: "project" | "run", payload: ProjectSnapshot | RunEvent) =>
  listeners.get(name)!({ payload });

function file(id: number, state: "pending" | "done"): ProjectFile {
  return state === "done"
    ? { id, path: `/r/${id}.flac`, speaker: `S${id}`, state, turns: 3, durationMs: 1_000 }
    : { id, path: `/r/${id}.flac`, speaker: `S${id}`, state };
}

function project(files: ProjectFile[], running: boolean): ProjectSnapshot {
  return {
    folder: "/r",
    files,
    language: null,
    detectedLanguage: null,
    markdown: null,
    json: null,
    preview: [],
    running,
  };
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(0);
});
afterEach(() => vi.useRealTimers());

describe("transcription progress", () => {
  test("position counts the files of this run, done ones before it excluded", async () => {
    await store.start();
    send("project", project([file(1, "done"), file(2, "pending"), file(3, "pending")], true));
    send("run", { type: "progress", file: 2, stage: "recognizing", fraction: 0.5 });
    expect(store.position.value).toEqual({ index: 1, total: 2 });
    expect(store.overallFraction()).toBeCloseTo(0.25);
    // File 2 is saved before the worker reports file 3: the count must not jump meanwhile.
    send("project", project([file(1, "done"), file(2, "done"), file(3, "pending")], true));
    expect(store.position.value).toEqual({ index: 1, total: 2 });
    send("project", project([file(1, "done"), file(2, "done"), file(3, "pending")], true));
    send("run", { type: "progress", file: 3, stage: "preparing", fraction: 0 });
    // The finished file 2 is no longer in the queue, file 3 is the only one left.
    expect(store.position.value).toEqual({ index: 1, total: 1 });
    expect(store.rowStatus(file(3, "pending"))).toBe("preparing");
    expect(store.rowStatus(file(2, "done"))).toBe("done");
  });

  test("time left: nothing to say early, then this file plus the ones after", async () => {
    send("project", project([file(1, "pending"), file(2, "pending")], true));
    await store.start();
    send("run", { type: "progress", file: 1, stage: "recognizing", fraction: 0.02 });
    expect(store.secondsLeft.value).toBeNull();
    vi.setSystemTime(30_000);
    send("run", { type: "progress", file: 1, stage: "recognizing", fraction: 0.25 });
    // 30 s for a quarter: 90 s left of this file, 120 s for the next.
    expect(store.secondsLeft.value).toBeCloseTo(210);
    vi.setSystemTime(120_000);
    send("run", { type: "progress", file: 2, stage: "recognizing", fraction: 0.5 });
    vi.setSystemTime(150_000);
    send("run", { type: "progress", file: 2, stage: "recognizing", fraction: 0.5 });
    // File 1 took 120 s, file 2 half done after 30 s: its 30 s are what is left.
    expect(store.secondsLeft.value).toBeCloseTo(30);
  });

  test("after the run nothing is current and no time is guessed", () => {
    send("project", project([file(1, "done")], false));
    expect(store.transcription.current).toBeNull();
    expect(store.secondsLeft.value).toBeNull();
    expect(store.running.value).toBe(false);
  });
});
