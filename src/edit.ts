// The window's link to the editor. The edit lives in Rust; this mirrors it and keeps what only
// the window needs: selection, zoom, the playhead and the waveforms.

import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { computed, reactive, shallowReactive } from "vue";
import { isAudio } from "./names";
import type { Clip, EditCommand, EditSnapshot, EditTrack, Playhead, Span } from "./types/protocol";

export type ClipRef = { track: number; clip: number };

/** A marked stretch of time on some tracks; no tracks means all of them. */
export type Selection = Span & { tracks: number[] };

export const editor = reactive({
  edit: null as EditSnapshot | null,
  playing: false,
  /** Timeline time of the playhead. */
  positionMs: 0,
  /** A stretch of the timeline across all tracks. */
  selection: null as Selection | null,
  /** One chosen clip; only one of `selection` and `clip` is set. */
  clip: null as ClipRef | null,
  /** Pixels per second; `null` fits the whole edit into the view. */
  zoom: null as number | null,
});

/**
 * Waveforms per track id at falling resolutions: level 0 has one value per 10 ms of file time,
 * level k the loudest of 2^k of them. Drawing picks the level that fits the zoom, so a pixel
 * never has to look at more than a couple of values, however long the track.
 */
export const peaks = shallowReactive(new Map<number, Uint8Array[]>());

function levels(base: Uint8Array): Uint8Array[] {
  const out = [base];
  for (let level = base; level.length > 1;) {
    const next = new Uint8Array(Math.ceil(level.length / 2));
    for (let i = 0; i < next.length; i++) {
      next[i] = Math.max(level[2 * i]!, level[2 * i + 1] ?? 0);
    }
    out.push(next);
    level = next;
  }
  return out;
}

export const length = computed(() => editor.edit?.lengthMs ?? 0);

/** The clip of a track that plays at a timeline time, if any. */
export function clipAt(track: EditTrack, ms: number): Clip | undefined {
  return track.clips.find((c) => c.positionMs <= ms && ms < c.positionMs + clipLength(c));
}

export function clipLength(clip: Clip): number {
  return clip.sourceEndMs - clip.sourceStartMs;
}

export async function addFiles(paths: string[]): Promise<number> {
  const audio = paths.filter(isAudio);
  if (audio.length) await invoke("edit_add", { paths: audio });
  return paths.length - audio.length;
}

/** Looks for a missing file at its place again; true when it is back with its cuts. */
export async function findAgain(path: string): Promise<boolean> {
  const gone = await invoke<string[]>("edit_add", { paths: [path] });
  return gone.length === 0;
}

export async function closeEdit() {
  await invoke("edit_close");
  Object.assign(editor, {
    edit: null,
    playing: false,
    positionMs: 0,
    selection: null,
    clip: null,
    zoom: null,
  });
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

export function selectRange(span: Selection | null) {
  editor.selection = span;
  if (span) editor.clip = null;
}

/** Marks the whole timeline on all tracks. */
export function selectAll() {
  if (length.value > 0) selectRange({ startMs: 0, endMs: length.value, tracks: [] });
}

export function selectClip(clip: ClipRef | null) {
  editor.clip = clip;
  if (clip) editor.selection = null;
}

/** Removes the marked stretch from all tracks; `closeGap` moves what follows up. */
export async function removeSelection(closeGap: boolean) {
  const s = editor.selection;
  if (!s || s.endMs - s.startMs < 10) return;
  editor.selection = null;
  // While playing, Rust carries on at the same place and reports it.
  if (!editor.playing) editor.positionMs = s.startMs;
  await command({
    type: "remove",
    startMs: Math.round(s.startMs),
    endMs: Math.round(s.endMs),
    closeGap,
    tracks: s.tracks,
  });
}

export async function deleteClip() {
  const c = editor.clip;
  if (!c) return;
  editor.clip = null;
  await command({ type: "deleteClip", track: c.track, clip: c.clip });
}

/** Splits at the playhead: the chosen clip's track, or every track. */
export const split = () =>
  command({
    type: "split",
    atMs: Math.round(editor.positionMs),
    track: editor.clip?.track ?? null,
  });

/** The one key for "get rid of it": the marked stretch, else the chosen clip. */
export function deleteChosen(keepGap = false) {
  if (editor.selection) return removeSelection(!keepGap);
  return deleteClip();
}

export const matchLoudness = () => invoke("edit_match_loudness");
export const exportEdit = (path: string, perTrack: boolean) =>
  invoke("edit_export", { path, perTrack });
export const cancelJob = () => invoke("edit_cancel_job");

async function fetchPeaks(snapshot: EditSnapshot) {
  for (const track of snapshot.tracks) {
    if (track.peaks && !peaks.has(track.id)) {
      const bytes = await invoke<ArrayBuffer>("edit_peaks", { track: track.id });
      peaks.set(track.id, levels(new Uint8Array(bytes)));
    }
  }
  for (const id of peaks.keys()) {
    if (!snapshot.tracks.some((t) => t.id === id)) peaks.delete(id);
  }
}

function onEdit(snapshot: EditSnapshot) {
  editor.edit = snapshot;
  editor.positionMs = Math.min(editor.positionMs, snapshot.lengthMs);
  // A chosen clip that no longer exists (undo, split) is let go.
  const c = editor.clip;
  if (c && !snapshot.tracks.some((t) => t.id === c.track && t.clips.some((k) => k.id === c.clip))) {
    editor.clip = null;
  }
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

/** Shift-click on a track head: takes the track out of the marked stretch or adds it. */
export function toggleTrackInSelection(id: number) {
  const s = editor.selection;
  const all = editor.edit?.tracks.map((t) => t.id) ?? [];
  if (!s) return;
  const current = s.tracks.length ? s.tracks : all;
  const next = current.includes(id) ? current.filter((t) => t !== id) : [...current, id];
  if (next.length === 0) return;
  s.tracks = next.length === all.length ? [] : next;
}
