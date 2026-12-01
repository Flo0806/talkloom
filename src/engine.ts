// The window's only link to the engine: one reactive state, one `send`.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { reactive } from "vue";
import { describeError } from "./messages";
import type { Command, EngineEvent, Source, SourceId } from "./types/protocol";

export type Notice = { id: number; tone: "info" | "error"; text: string };

export type LastRecording = { folder: string; files: string[] };

export const engine = reactive({
  sources: [] as Source[],
  levels: {} as Record<SourceId, number>,
  recording: false,
  recordingMs: 0,
  last: null as LastRecording | null,
  /** Set when capture cannot work at all; the record view shows it instead of sources. */
  blocked: null as string | null,
  notices: [] as Notice[],
});

let nextNotice = 1;

export function notify(tone: Notice["tone"], text: string) {
  const notice = { id: nextNotice++, tone, text };
  engine.notices.push(notice);
  setTimeout(() => dismiss(notice.id), tone === "error" ? 9000 : 5000);
}

export function dismiss(id: number) {
  engine.notices = engine.notices.filter((n) => n.id !== id);
}

export async function send(command: Command) {
  try {
    await invoke("engine_send", { command });
  } catch (error) {
    notify("error", `Talkloom konnte den Befehl nicht ausführen (${String(error)}).`);
  }
}

export function reveal(path: string) {
  return invoke("reveal", { path });
}

function onEvent(event: EngineEvent) {
  switch (event.type) {
    case "sources":
      engine.sources = event.sources;
      break;
    case "tick":
      engine.levels = Object.fromEntries(event.levels);
      engine.recording = event.recordingMs !== null;
      engine.recordingMs = event.recordingMs ?? 0;
      break;
    case "recordingStarted":
      engine.recording = true;
      engine.recordingMs = 0;
      engine.last = null;
      break;
    case "recordingFinished":
      engine.recording = false;
      engine.last = { folder: event.folder, files: event.files };
      break;
    case "repaired":
      notify(
        "info",
        event.files.length === 1
          ? "Eine abgebrochene Aufnahme wurde gerettet."
          : `${event.files.length} abgebrochene Aufnahmen wurden gerettet.`,
      );
      break;
    case "error": {
      const text = describeError(event.code);
      if (event.code === "engineRestarted") {
        // A fresh engine reports its own state; the old one's problems no longer apply.
        engine.recording = false;
        engine.blocked = null;
      }
      if (event.code === "unsupported" || event.code === "audioSystem") engine.blocked = text;
      else notify("error", text);
      console.warn(`engine error ${event.code}: ${event.message}`);
      break;
    }
  }
}

export async function connectEngine() {
  await listen<EngineEvent>("engine", (event) => onEvent(event.payload));
  await send({ type: "sync" });
}
