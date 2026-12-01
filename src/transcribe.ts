// The window's link to transcription. The project itself lives in Rust; this mirrors its
// snapshot and adds what only the window needs: per-file status and the time left.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { computed, reactive } from "vue";
import { describeTranscribeError } from "./messages";
import { isAudio } from "./names";
import type {
  ModelStatus,
  ProjectFile,
  ProjectSnapshot,
  RunEvent,
  TranscribeStage,
} from "./types/protocol";

export type RowStatus = "waiting" | "preparing" | "running" | "done" | "failed";

export const transcription = reactive({
  project: null as ProjectSnapshot | null,
  /** The file the worker is on, with its stage and progress. */
  current: null as { file: number; stage: TranscribeStage; fraction: number } | null,
  error: null as string | null,
  model: {
    ready: false,
    downloading: false,
    doneBytes: 0,
    totalBytes: 0,
    error: null,
  } as ModelStatus,
});

// Timing of the running job, for "noch etwa 4 Min.".
let runStarted = 0;
let fileStarted = 0;
let fileSeconds: number[] = [];

export const running = computed(() => transcription.project?.running ?? false);
export const files = computed(() => transcription.project?.files ?? []);
export const pending = computed(() => files.value.filter((f) => f.state !== "done"));
export const done = computed(() => files.value.filter((f) => f.state === "done"));

export function rowStatus(file: ProjectFile): RowStatus {
  const now = transcription.current;
  if (running.value && now?.file === file.id) {
    return now.stage === "recognizing" && now.fraction > 0 ? "running" : "preparing";
  }
  if (file.state === "done") return "done";
  if (file.state === "failed" && !running.value) return "failed";
  return "waiting";
}

/** Which of the files being worked on now, counted from 1, and how many there are. */
export const position = computed(() => {
  const queue = files.value.filter(
    (f) => f.state !== "done" || f.id === transcription.current?.file,
  );
  const index = queue.findIndex((f) => f.id === transcription.current?.file);
  return { index: Math.max(0, index) + 1, total: queue.length };
});

/** Seconds left, or null while there is nothing to estimate from yet. */
export const secondsLeft = computed(() => {
  const now = transcription.current;
  if (!running.value || !now || now.stage !== "recognizing" || now.fraction < 0.05) return null;
  const elapsed = (Date.now() - fileStarted) / 1000;
  const thisFile = elapsed / now.fraction;
  const perFile = fileSeconds.length ? average([...fileSeconds, thisFile]) : thisFile;
  const after = position.value.total - position.value.index;
  return Math.max(0, thisFile - elapsed + after * perFile);
});

export function overallFraction(): number {
  const now = transcription.current;
  const { index, total } = position.value;
  const within = now?.stage === "recognizing" ? now.fraction : 0;
  return total ? Math.min(1, (index - 1 + within) / total) : 0;
}

/** Adds files to the open transcript, or starts one; returns how many were not audio. */
export async function addFiles(paths: string[]): Promise<number> {
  const audio = paths.filter(isAudio);
  if (audio.length) await invoke("project_add", { paths: audio });
  return paths.length - audio.length;
}

/** Starts a new transcript with these files, e.g. the tracks of a recording. */
export async function startWith(paths: string[]) {
  if (running.value) return;
  await invoke("project_close");
  transcription.project = null;
  await addFiles(paths);
}

export async function closeProject() {
  await invoke("project_close");
  transcription.project = null;
  transcription.error = null;
}

export const rename = (file: number, speaker: string) =>
  invoke("project_rename", { file, speaker });
export const removeFile = (file: number) => invoke("project_remove", { file });
export const redo = (file: number) => invoke("project_redo", { file });
export const setLanguage = (language: string | null) => invoke("project_language", { language });

export async function discard() {
  await invoke("project_discard");
  transcription.project = null;
  transcription.error = null;
}

export async function start() {
  transcription.error = null;
  runStarted = Date.now();
  fileStarted = runStarted;
  fileSeconds = [];
  try {
    await invoke("transcribe_start");
  } catch (error) {
    transcription.error = `Talkloom konnte die Spracherkennung nicht starten (${String(error)}).`;
  }
}

export const cancel = () => invoke("transcribe_cancel");
export const downloadModel = () => invoke("models_download");
export const cancelDownload = () => invoke("models_cancel");
export const openFile = (path: string) => invoke("open_file", { path });

function onRun(event: RunEvent) {
  if (event.type === "failed") {
    transcription.error = describeTranscribeError(event.code, null);
    return;
  }
  if (transcription.current?.file !== event.file) {
    if (transcription.current) fileSeconds.push((Date.now() - fileStarted) / 1000);
    fileStarted = Date.now();
  }
  transcription.current = { file: event.file, stage: event.stage, fraction: event.fraction };
}

function onProject(snapshot: ProjectSnapshot) {
  transcription.project = snapshot;
  if (!snapshot.running) transcription.current = null;
}

function average(values: number[]): number {
  return values.reduce((a, b) => a + b, 0) / values.length;
}

export async function connectTranscription() {
  await listen<ProjectSnapshot>("project", (event) => onProject(event.payload));
  await listen<RunEvent>("run", (event) => onRun(event.payload));
  await listen<ModelStatus>("models", (event) => (transcription.model = event.payload));
  transcription.model = await invoke<ModelStatus>("models_status");
  transcription.project = await invoke<ProjectSnapshot | null>("project_get");
}
