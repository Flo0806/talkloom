// The window's link to transcription: one reactive state, a few actions.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { reactive } from "vue";
import { fileName } from "./format";
import { describeTranscribeError } from "./messages";
import { isAudio, speakerName } from "./names";
import type { ModelStatus, SpeakerFile, TranscribeEvent, TranscribeStage } from "./types/protocol";

export type Phase = "idle" | "running" | "done" | "failed";

export type Result = { markdown: string; json: string; preview: string };

export const transcription = reactive({
  files: [] as SpeakerFile[],
  /** ISO code, or null to detect it. */
  language: (navigator.language.toLowerCase().startsWith("de") ? "de" : null) as string | null,
  phase: "idle" as Phase,
  file: 0,
  stage: "loadingModel" as TranscribeStage,
  fraction: 0,
  result: null as Result | null,
  error: null as string | null,
  model: {
    ready: false,
    downloading: false,
    doneBytes: 0,
    totalBytes: 0,
    error: null,
  } as ModelStatus,
});

/** Adds audio files, skipping ones already in the list; returns how many were not audio. */
export function addFiles(paths: string[]): number {
  const audio = paths.filter(isAudio);
  for (const path of audio) {
    if (!transcription.files.some((f) => f.path === path)) {
      transcription.files.push({ path, speaker: speakerName(path) });
    }
  }
  if (transcription.phase !== "running") resetResult();
  return paths.length - audio.length;
}

/** Starts fresh with the given files, e.g. the tracks of a recording. */
export function useFiles(paths: string[]) {
  transcription.files = [];
  addFiles(paths);
}

export function removeFile(path: string) {
  transcription.files = transcription.files.filter((f) => f.path !== path);
  resetResult();
}

export async function start() {
  if (transcription.files.length === 0 || transcription.phase === "running") return;
  resetResult();
  Object.assign(transcription, { phase: "running", file: 0, stage: "loadingModel", fraction: 0 });
  const files = transcription.files.map((f) => ({
    path: f.path,
    speaker: f.speaker.trim() || speakerName(f.path),
  }));
  try {
    await invoke("transcribe_start", { job: { files, language: transcription.language } });
  } catch (error) {
    fail(`Talkloom konnte die Spracherkennung nicht starten (${String(error)}).`);
  }
}

export async function cancel() {
  await invoke("transcribe_cancel");
  transcription.phase = "idle";
}

export const downloadModel = () => invoke("models_download");
export const cancelDownload = () => invoke("models_cancel");
export const openFile = (path: string) => invoke("open_file", { path });

function resetResult() {
  transcription.result = null;
  transcription.error = null;
  if (transcription.phase !== "running") transcription.phase = "idle";
}

function fail(text: string) {
  transcription.phase = "failed";
  transcription.error = text;
}

function onEvent(event: TranscribeEvent) {
  if (transcription.phase !== "running") return;
  switch (event.type) {
    case "progress":
      Object.assign(transcription, {
        file: event.file,
        stage: event.stage,
        fraction: event.fraction,
      });
      break;
    case "finished":
      transcription.phase = "done";
      transcription.result = {
        markdown: event.markdown,
        json: event.json,
        preview: event.preview,
      };
      break;
    case "failed": {
      const file = event.file === null ? null : transcription.files[event.file]?.path;
      fail(describeTranscribeError(event.code, file ? fileName(file) : null));
      console.warn(`transcription failed ${event.code}: ${event.message}`);
      break;
    }
  }
}

export async function connectTranscription() {
  await listen<TranscribeEvent>("transcribe", (event) => onEvent(event.payload));
  await listen<ModelStatus>("models", (event) => (transcription.model = event.payload));
  transcription.model = await invoke<ModelStatus>("models_status");
}
