// The window's link to the editor. The edit lives in Rust; this mirrors it and keeps what only
// the window needs: selection, zoom, the playhead and the waveforms.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { computed, reactive, shallowReactive } from "vue";
import { isAudio } from "./names";
import type { EditCommand, EditSnapshot, Playhead, Span } from "./types/protocol";

export const editor = reactive({
  edit: null as EditSnapshot | null,
  playing: false,
  /** Edited time of the playhead. */
  positionMs: 0,
  selection: null as Span | null,
  /** Pixels per second; `null` fits the whole edit into the view. */
  zoom: null as number | null,
});

/** Waveform bytes per track id (one per 10 ms of source time). */
export const peaks = shallowReactive(new Map<number, Uint8Array>());

export const length = computed(() => editor.edit?.editedLengthMs ?? 0);

/** Source time of an edited time: the removed stretches are skipped. */
export function toSource(editedMs: number, cuts: Span[]): number {
  let source = editedMs;
  for (const cut of cuts) {
    if (cut.startMs <= source) source += cut.endMs - cut.startMs;
    else break;
  }
  return source;
}

/** Where the cuts sit on the edited timeline. */
export function cutMarks(cuts: Span[]): number[] {
  let removed = 0;
  return cuts.map((cut) => {
    const at = cut.startMs - removed;
    removed += cut.endMs - cut.startMs;
    return at;
  });
}

export async function addFiles(paths: string[]): Promise<number> {
  const audio = paths.filter(isAudio);
  if (audio.length) await invoke("edit_add", { paths: audio });
  return paths.length - audio.length;
}

export async function closeEdit() {
  await invoke("edit_close");
  Object.assign(editor, { edit: null, playing: false, positionMs: 0, selection: null, zoom: null });
  peaks.clear();
}

export const command = (cmd: EditCommand) => invoke("edit_command", { command: cmd });
export const undo = () => invoke("edit_undo");
export const redo = () => invoke("edit_redo");

export function play(fromMs = editor.positionMs) {
  const at = fromMs >= length.value ? 0 : fromMs;
  editor.playing = true;
  return invoke("edit_play", { fromMs: Math.round(at) });
}

export const pause = () => invoke("edit_pause");
export const togglePlay = () => (editor.playing ? pause() : play());

export function seek(ms: number) {
  editor.positionMs = Math.max(0, Math.min(length.value, ms));
  if (editor.playing) void play(editor.positionMs);
}

export async function removeSelection() {
  const s = editor.selection;
  if (!s || s.endMs - s.startMs < 10) return;
  editor.selection = null;
  editor.positionMs = s.startMs;
  await command({ type: "remove", startMs: Math.round(s.startMs), endMs: Math.round(s.endMs) });
}

export const matchLoudness = () => invoke("edit_match_loudness");
export const exportEdit = (path: string, perTrack: boolean) =>
  invoke("edit_export", { path, perTrack });
export const cancelJob = () => invoke("edit_cancel_job");

async function fetchPeaks(snapshot: EditSnapshot) {
  for (const track of snapshot.tracks) {
    if (track.peaks && !peaks.has(track.id)) {
      const bytes = await invoke<ArrayBuffer>("edit_peaks", { track: track.id });
      peaks.set(track.id, new Uint8Array(bytes));
    }
  }
  for (const id of peaks.keys()) {
    if (!snapshot.tracks.some((t) => t.id === id)) peaks.delete(id);
  }
}

function onEdit(snapshot: EditSnapshot) {
  editor.edit = snapshot;
  editor.positionMs = Math.min(editor.positionMs, snapshot.editedLengthMs);
  void fetchPeaks(snapshot);
}

function onPlayhead(playhead: Playhead) {
  editor.playing = playhead.playing;
  editor.positionMs = playhead.positionMs;
}

export async function connectEditor() {
  await listen<EditSnapshot>("edit", (event) => onEdit(event.payload));
  await listen<Playhead>("playhead", (event) => onPlayhead(event.payload));
  const snapshot = await invoke<EditSnapshot | null>("edit_get");
  if (snapshot) onEdit(snapshot);
}
