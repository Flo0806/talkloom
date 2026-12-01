<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import {
  clipLength,
  command,
  editor,
  findAgain,
  length,
  peaks,
  removeSelection,
  seek,
  selectAll,
  selectClip,
  selectRange,
} from "../edit";
import { notify } from "../engine";
import { openContextMenu, type ContextItem } from "../contextMenu";
import { fileName } from "../format";
import {
  drawLanes,
  drawRuler,
  HEADER,
  INSET,
  LANE,
  prepare,
  readPalette,
  RULER,
  type Palette,
  type View,
} from "../timeline";
import type { Clip, EditCommand, EditTrack } from "../types/protocol";
import EditTrackHead from "./EditTrackHead.vue";
import StatusRing from "./StatusRing.vue";

/** How close to a clip's edge the pointer trims instead of selecting. */
const EDGE_PX = 7;
const MAX_ZOOM = 400;
const SNAP_PX = 8;
/** How far past a neighbour's edge a clip stays docked before it starts pushing. */
const DOCK_PX = 28;
/** Rows under the tracks: files being read in and files that are gone. */
const LOADING_ROW = 52;
const MISSING_ROW = LANE;

const scroller = ref<HTMLElement>();
const canvas = ref<HTMLCanvasElement>();
const rulerCanvas = ref<HTMLCanvasElement>();
const viewWidth = ref(800);
const viewHeight = ref(300);
const scrollLeft = ref(0);
const scrollTop = ref(0);

const tracks = computed(() => editor.edit?.tracks ?? []);
const loading = computed(() => editor.edit?.loading ?? []);
const missing = computed(() => editor.edit?.missing ?? []);
const fitZoom = computed(() =>
  length.value ? (viewWidth.value - 40) / (length.value / 1000) : 50,
);
const zoom = computed(() => Math.min(MAX_ZOOM, Math.max(fitZoom.value, editor.zoom ?? 0)));
const pxPerMs = computed(() => zoom.value / 1000);
// Room after the end, so a clip can be moved or stretched past it.
const totalWidth = computed(() => Math.max(viewWidth.value, length.value * pxPerMs.value + 240));
const lanesHeight = computed(
  () =>
    LANE * tracks.value.length +
    LOADING_ROW * loading.value.length +
    MISSING_ROW * missing.value.length,
);
const height = computed(() => Math.max(viewHeight.value, lanesHeight.value));

/** The command a running drag would send, and the tracks as they would look after it. */
const pending = shallowRef<EditCommand | null>(null);
const preview = shallowRef<EditTrack[] | null>(null);
const dragging = ref(false);
const cursor = ref("default");
const drawn = computed(() => preview.value ?? tracks.value);

const toX = (ms: number) => ms * pxPerMs.value;
const msAt = (clientX: number) => {
  const box = scroller.value!.getBoundingClientRect();
  return Math.max(0, (clientX - box.left + scrollLeft.value) / pxPerMs.value);
};

let palette: Palette = { accent: "", quiet: "", line: "", text: "" };

// The preview is computed by the same Rust code as the drop, so both always agree. Only the
// newest request matters; one runs at a time.
let previewRunning = false;
async function showPreview() {
  if (previewRunning) return;
  previewRunning = true;
  while (pending.value && dragging.value) {
    const asked = pending.value;
    const result = await invoke<EditTrack[]>("edit_preview", { command: asked });
    if (dragging.value) preview.value = result;
    if (pending.value === asked) break;
  }
  previewRunning = false;
}

function propose(cmd: EditCommand) {
  pending.value = cmd;
  void showPreview();
}

// A new edit from Rust replaces the preview of the drag that caused it.
watch(
  () => editor.edit,
  () => {
    if (!dragging.value) preview.value = null;
  },
);

function draw() {
  const view: View = {
    width: viewWidth.value,
    height: viewHeight.value,
    left: scrollLeft.value,
    top: scrollTop.value,
    zoom: zoom.value,
  };
  if (rulerCanvas.value) {
    drawRuler(prepare(rulerCanvas.value, view.width, RULER), view, palette);
  }
  if (canvas.value) {
    const g = prepare(canvas.value, view.width, view.height);
    drawLanes(g, view, palette, drawn.value, peaks, editor.clip);
  }
}

/** Snaps a time to the playhead, zero or a clip edge nearby, leaving out the clip(s) in hand. */
function snapTime(ms: number, track: number, clip: number | null): number {
  const range = SNAP_PX / pxPerMs.value;
  let best = ms;
  let distance = range;
  for (const p of snapPoints(track, clip)) {
    const d = Math.abs(p - ms);
    if (d < distance) [best, distance] = [p, d];
  }
  return Math.max(0, best);
}

function snapPoints(track: number, clip: number | null): number[] {
  const points = [0, editor.positionMs];
  for (const t of tracks.value) {
    for (const c of t.clips) {
      if (t.id === track && (clip === null || c.id === clip)) continue;
      points.push(c.positionMs, c.positionMs + clipLength(c));
    }
  }
  return points;
}

/** Snaps a moved block by whichever of its two ends is closer to something. */
function snapBlock(start: number, span: number, track: number, clip: number | null): number {
  const byStart = snapTime(start, track, clip);
  const byEnd = snapTime(start + span, track, clip) - span;
  return Math.max(0, Math.abs(byStart - start) <= Math.abs(byEnd - start) ? byStart : byEnd);
}

type Zone =
  | { kind: "ruler" }
  | { kind: "empty"; lane: number }
  | { kind: "header" | "body"; lane: number; track: EditTrack; clip: Clip }
  | { kind: "edge"; lane: number; track: EditTrack; clip: Clip; edge: "start" | "end" };

function zoneAt(event: MouseEvent): Zone {
  const box = scroller.value!.getBoundingClientRect();
  // Above the lanes is the ruler; below the last track counts as its lane.
  const y = event.clientY - box.top + scrollTop.value;
  if (event.clientY < box.top) return { kind: "ruler" };
  const lane = Math.min(tracks.value.length - 1, Math.floor(y / LANE));
  const track = tracks.value[lane];
  if (!track) return { kind: "ruler" };
  const ms = msAt(event.clientX);
  const edge = EDGE_PX / pxPerMs.value;
  for (const clip of track.clips) {
    const end = clip.positionMs + clipLength(clip);
    if (ms < clip.positionMs - edge || ms > end + edge) continue;
    if (Math.abs(ms - clip.positionMs) <= edge)
      return { kind: "edge", lane, track, clip, edge: "start" };
    if (Math.abs(ms - end) <= edge) return { kind: "edge", lane, track, clip, edge: "end" };
    const inLane = y - lane * LANE;
    return { kind: inLane < INSET + HEADER ? "header" : "body", lane, track, clip };
  }
  return { kind: "empty", lane };
}

const CURSORS: Record<Zone["kind"], string> = {
  ruler: "text",
  empty: "text",
  body: "text",
  header: "grab",
  edge: "ew-resize",
};

type Gesture =
  | {
      kind: "range";
      fromMs: number;
      fromLane: number | null;
      x: number;
      clip: { track: EditTrack; clip: Clip } | null;
    }
  | { kind: "move"; track: EditTrack; clip: Clip; whole: boolean; fromMs: number; x: number }
  | { kind: "trim"; track: EditTrack; clip: Clip; edge: "start" | "end"; x: number };

let gesture: Gesture | null = null;

function down(event: PointerEvent) {
  if (event.button !== 0) return;
  // No text selection and no native drag and drop: the timeline handles every drag itself.
  event.preventDefault();
  (event.currentTarget as HTMLElement).setPointerCapture(event.pointerId);
  const zone = zoneAt(event);
  const ms = msAt(event.clientX);
  const x = event.clientX;
  if (zone.kind === "header") {
    gesture = {
      kind: "move",
      track: zone.track,
      clip: zone.clip,
      whole: event.shiftKey,
      fromMs: ms,
      x,
    };
  } else if (zone.kind === "edge") {
    gesture = { kind: "trim", track: zone.track, clip: zone.clip, edge: zone.edge, x };
  } else {
    const lane = zone.kind === "ruler" ? null : zone.lane;
    const clip = zone.kind === "body" ? { track: zone.track, clip: zone.clip } : null;
    gesture = { kind: "range", fromMs: ms, fromLane: lane, x, clip };
  }
}

function move(event: PointerEvent) {
  if (!gesture) {
    cursor.value = CURSORS[zoneAt(event).kind];
    return;
  }
  if (Math.abs(event.clientX - gesture.x) < 3) return;
  const ms = msAt(event.clientX);
  if (gesture.kind === "range") {
    const at = Math.min(ms, length.value);
    const zone = zoneAt(event);
    const lane = zone.kind === "ruler" ? null : zone.lane;
    // From the ruler: all tracks. In the lanes: exactly the tracks swept over.
    let ids: number[] = [];
    if (gesture.fromLane !== null && lane !== null) {
      const [a, b] = [Math.min(gesture.fromLane, lane), Math.max(gesture.fromLane, lane)];
      ids = tracks.value.slice(a, b + 1).map((t) => t.id);
      if (ids.length === tracks.value.length) ids = [];
    }
    selectRange({
      startMs: Math.min(gesture.fromMs, at),
      endMs: Math.max(gesture.fromMs, at),
      tracks: ids,
    });
    return;
  }
  dragging.value = true;
  if (gesture.kind === "trim") {
    const { track, clip, edge } = gesture;
    const at = dockEdge(track, clip, edge, snapTime(ms, track.id, clip.id));
    propose({ type: "trimClip", track: track.id, clip: clip.id, edge, atMs: Math.round(at) });
    return;
  }
  const { track, clip, whole } = gesture;
  if (whole) {
    const anchor = Math.min(...track.clips.map((c) => c.positionMs));
    const span = Math.max(...track.clips.map((c) => c.positionMs + clipLength(c))) - anchor;
    const start = snapBlock(anchor + ms - gesture.fromMs, span, track.id, null);
    propose({ type: "moveTrack", track: track.id, deltaMs: Math.round(start - anchor) });
    return;
  }
  const wanted = snapBlock(
    clip.positionMs + ms - gesture.fromMs,
    clipLength(clip),
    track.id,
    clip.id,
  );
  const start = dockBlock(track, clip, wanted);
  propose({ type: "moveClip", track: track.id, clip: clip.id, positionMs: Math.round(start) });
}

/**
 * Docking: a clip that reaches its neighbour stays against it for a moment, so it can be set
 * edge to edge. Pulled further, Rust pushes the neighbour along.
 */
function dockBlock(track: EditTrack, clip: Clip, start: number): number {
  const at = track.clips.findIndex((c) => c.id === clip.id);
  const [prev, next] = [track.clips[at - 1], track.clips[at + 1]];
  const len = clipLength(clip);
  const dock = DOCK_PX / pxPerMs.value;
  if (next && start + len > next.positionMs && start + len - next.positionMs < dock) {
    return next.positionMs - len;
  }
  const prevEnd = prev ? prev.positionMs + clipLength(prev) : null;
  if (prevEnd !== null && start < prevEnd && prevEnd - start < dock) return prevEnd;
  return start;
}

function dockEdge(track: EditTrack, clip: Clip, edge: "start" | "end", at: number): number {
  const index = track.clips.findIndex((c) => c.id === clip.id);
  const dock = DOCK_PX / pxPerMs.value;
  if (edge === "end") {
    const next = track.clips[index + 1];
    return next && at > next.positionMs && at - next.positionMs < dock ? next.positionMs : at;
  }
  const prev = track.clips[index - 1];
  const prevEnd = prev ? prev.positionMs + clipLength(prev) : null;
  return prevEnd !== null && at < prevEnd && prevEnd - at < dock ? prevEnd : at;
}

/** Escape during a drag puts everything back where it was. */
function cancelGesture() {
  if (!gesture) return false;
  gesture = null;
  pending.value = null;
  dragging.value = false;
  preview.value = null;
  return true;
}

function up(event: PointerEvent) {
  const g = gesture;
  gesture = null;
  const proposed = pending.value;
  pending.value = null;
  dragging.value = false;
  if (!g) return;
  const moved = Math.abs(event.clientX - g.x) >= 3;
  if (!moved) {
    // A click: choose the clip under the pointer (or nothing) and put the playhead there.
    const hit = g.kind === "range" ? g.clip : { track: g.track, clip: g.clip };
    selectRange(null);
    selectClip(hit ? { track: hit.track.id, clip: hit.clip.id } : null);
    seek(msAt(event.clientX));
    return;
  }
  if (g.kind !== "range" && proposed) {
    selectClip({ track: g.track.id, clip: g.clip.id });
    // The preview stays until the new edit arrives, so nothing jumps back for a moment.
    void command(proposed).finally(() => {
      if (!dragging.value) preview.value = null;
    });
  } else {
    preview.value = null;
  }
}

/** Right-click: what can be done right there, Apple-style (verbs, groups, red for deleting). */
function contextMenuAt(event: MouseEvent) {
  const zone = zoneAt(event);
  const ms = Math.min(msAt(event.clientX), length.value);
  const s = editor.selection;
  const lane = zone.kind === "ruler" ? null : zone.lane;
  const inSelection =
    s &&
    ms >= s.startMs &&
    ms <= s.endMs &&
    (s.tracks.length === 0 || (lane !== null && s.tracks.includes(tracks.value[lane]!.id)));
  let items: ContextItem[];
  if (s && inSelection) {
    const splitAt = (atMs: number) =>
      s.tracks.length === 0
        ? [command({ type: "split", atMs: Math.round(atMs), track: null })]
        : s.tracks.map((track) => command({ type: "split", atMs: Math.round(atMs), track }));
    items = [
      { label: "Entfernen", shortcut: "Entf", action: () => void removeSelection(true) },
      {
        label: "Durch Stille ersetzen",
        shortcut: "⇧ Entf",
        action: () => void removeSelection(false),
      },
      { separator: true },
      {
        label: "An den Grenzen trennen",
        action: () => void Promise.all([...splitAt(s.startMs), ...splitAt(s.endMs)]),
      },
    ];
  } else if (zone.kind === "header" || zone.kind === "body" || zone.kind === "edge") {
    const { track, clip } = zone;
    selectClip({ track: track.id, clip: clip.id });
    const end = clip.positionMs + clipLength(clip);
    const playheadInside = editor.positionMs > clip.positionMs && editor.positionMs < end;
    items = [
      {
        label: "Hier trennen",
        disabled: ms <= clip.positionMs || ms >= end,
        action: () => void command({ type: "split", atMs: Math.round(ms), track: track.id }),
      },
      {
        label: "Am Abspielkopf trennen",
        shortcut: "S",
        disabled: !playheadInside,
        action: () =>
          void command({ type: "split", atMs: Math.round(editor.positionMs), track: track.id }),
      },
      { separator: true },
      {
        label: track.muted ? "Ton an" : "Stumm",
        action: () => void command({ type: "setMuted", track: track.id, muted: !track.muted }),
      },
      {
        label: track.solo ? "Alle Spuren hören" : "Nur diese Spur hören",
        action: () => void command({ type: "setSolo", track: track.id, solo: !track.solo }),
      },
      { separator: true },
      {
        label: "Löschen",
        shortcut: "Entf",
        destructive: true,
        action: () => void command({ type: "deleteClip", track: track.id, clip: clip.id }),
      },
    ];
  } else {
    items = [
      { label: "Abspielkopf hierher", action: () => seek(ms) },
      {
        label: "Alle Spuren hier trennen",
        disabled: !tracks.value.length,
        action: () => void command({ type: "split", atMs: Math.round(ms), track: null }),
      },
      { separator: true },
      {
        label: "Alles auswählen",
        shortcut: "Strg A",
        disabled: !length.value,
        action: selectAll,
      },
    ];
  }
  openContextMenu(event, items);
}

/** Where the marked stretch is drawn: only on its tracks (and on the ruler for all of them). */
const selectionBands = computed(() => {
  const s = editor.selection;
  if (!s) return [];
  const all = s.tracks.length === 0;
  return tracks.value
    .map((t, lane) => ({ t, lane }))
    .filter(({ t }) => all || s.tracks.includes(t.id))
    .map(({ lane }) => ({ lane, top: lane * LANE, height: LANE }));
});

/** Sets the zoom and keeps the time `anchorMs` at `anchorX` pixels from the left of the view. */
function setZoom(next: number, anchorMs: number, anchorX: number) {
  const z = Math.min(MAX_ZOOM, Math.max(fitZoom.value, next));
  editor.zoom = z <= fitZoom.value ? null : z;
  requestAnimationFrame(() => {
    scroller.value!.scrollLeft = (anchorMs * z) / 1000 - anchorX;
  });
}

/** Zooms around the playhead when it is in view, else around the middle. */
function zoomBy(factor: number) {
  const x = toX(editor.positionMs) - scrollLeft.value;
  const inView = x >= 0 && x <= viewWidth.value;
  const anchorX = inView ? x : viewWidth.value / 2;
  const anchorMs = inView ? editor.positionMs : (scrollLeft.value + anchorX) / pxPerMs.value;
  setZoom(zoom.value * factor, anchorMs, anchorX);
}

function showAll() {
  editor.zoom = null;
  requestAnimationFrame(() => (scroller.value!.scrollLeft = 0));
}

/** The marked stretch, else the chosen clip. */
const chosenSpan = computed(() => {
  if (editor.selection) return editor.selection;
  const c = editor.clip;
  const clip = c && tracks.value.find((t) => t.id === c.track)?.clips.find((k) => k.id === c.clip);
  return clip ? { startMs: clip.positionMs, endMs: clip.positionMs + clipLength(clip) } : null;
});

function showChosen() {
  const span = chosenSpan.value;
  if (!span) return;
  const margin = 40;
  const seconds = Math.max(0.05, (span.endMs - span.startMs) / 1000);
  setZoom((viewWidth.value - 2 * margin) / seconds, span.startMs, margin);
}

/** Ctrl/Cmd + wheel zooms around the pointer; the wheel alone scrolls. */
function wheel(event: WheelEvent) {
  if (!(event.ctrlKey || event.metaKey)) return;
  event.preventDefault();
  const box = scroller.value!.getBoundingClientRect();
  setZoom(
    zoom.value * Math.exp(-event.deltaY * 0.002),
    msAt(event.clientX),
    event.clientX - box.left,
  );
}

/** The wheel over the track heads scrolls the lanes, so both stay in line. */
function wheelHeads(event: WheelEvent) {
  if (event.ctrlKey || event.metaKey) return;
  scroller.value!.scrollTop += event.deltaY;
}

function key(event: KeyboardEvent) {
  if ((event.target as HTMLElement).closest("input, textarea, select")) return;
  const mod = event.ctrlKey || event.metaKey;
  if (event.key === "Escape" && cancelGesture()) {
    event.stopImmediatePropagation();
  } else if (mod && (event.key === "+" || event.key === "=")) {
    event.preventDefault();
    zoomBy(1.5);
  } else if (mod && event.key === "-") {
    event.preventDefault();
    zoomBy(1 / 1.5);
  } else if (mod && event.key === "0") {
    event.preventDefault();
    showAll();
  }
}

async function checkAgain(path: string) {
  if (!(await findAgain(path))) {
    notify("info", `„${fileName(path)}“ ist noch nicht wieder an seinem Platz.`);
  }
}

// Rust reports the position 30 times a second; in between the playhead keeps moving with the
// display, so it glides instead of stepping.
const headMs = ref(0);
let anchor = { ms: 0, at: 0 };
let glide = 0;
function follow() {
  headMs.value = Math.min(length.value, anchor.ms + (performance.now() - anchor.at));
  glide = requestAnimationFrame(follow);
}
watch(
  () => [editor.positionMs, editor.playing] as const,
  ([ms, playing]) => {
    anchor = { ms, at: performance.now() };
    headMs.value = ms;
    if (playing && !glide) glide = requestAnimationFrame(follow);
    if (!playing && glide) {
      cancelAnimationFrame(glide);
      glide = 0;
    }
  },
  { immediate: true },
);

// The playhead stays in view while playing.
watch(
  () => editor.positionMs,
  (ms) => {
    const el = scroller.value;
    if (!el || !editor.playing) return;
    const x = toX(ms);
    if (x < el.scrollLeft || x > el.scrollLeft + viewWidth.value - 40) el.scrollLeft = x - 40;
  },
);

// Many changes in one frame (scroll, preview, playhead) still draw once.
let frame = 0;
function redraw() {
  if (frame) return;
  frame = requestAnimationFrame(() => {
    frame = 0;
    draw();
  });
}
// Every change arrives as a new object, so a shallow watch sees it without walking all clips.
watch(
  [
    () => editor.edit,
    () => editor.clip,
    preview,
    zoom,
    () => peaks.size,
    viewWidth,
    viewHeight,
    scrollLeft,
    scrollTop,
  ],
  redraw,
);

function themeChanged() {
  palette = readPalette();
  redraw();
}

function scrolled(event: Event) {
  const el = event.target as HTMLElement;
  scrollLeft.value = el.scrollLeft;
  scrollTop.value = el.scrollTop;
}

let observer: ResizeObserver | undefined;
const themes = window.matchMedia("(prefers-color-scheme: dark)");
onMounted(() => {
  // The client size leaves out the scroll bars, which is what the canvas may cover.
  observer = new ResizeObserver(() => {
    viewWidth.value = scroller.value!.clientWidth;
    viewHeight.value = scroller.value!.clientHeight;
  });
  observer.observe(scroller.value!);
  themes.addEventListener("change", themeChanged);
  window.addEventListener("keydown", key, true);
  themeChanged();
});
onBeforeUnmount(() => {
  observer?.disconnect();
  themes.removeEventListener("change", themeChanged);
  window.removeEventListener("keydown", key, true);
  cancelAnimationFrame(frame);
  cancelAnimationFrame(glide);
});
</script>

<template>
  <div class="timeline glass">
    <div class="corner" :style="{ height: `${RULER}px` }">
      <div class="zoom" role="group" aria-label="Zoom">
        <button
          class="zoom-button"
          aria-label="Verkleinern"
          title="Verkleinern (Strg −)"
          :disabled="editor.zoom === null"
          @click="zoomBy(1 / 1.5)"
        >
          <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
            <path d="M3 8h10" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" />
          </svg>
        </button>
        <button
          class="zoom-button"
          aria-label="Vergrößern"
          title="Vergrößern (Strg +)"
          :disabled="zoom >= MAX_ZOOM"
          @click="zoomBy(1.5)"
        >
          <svg viewBox="0 0 16 16" width="13" height="13" aria-hidden="true">
            <path
              d="M3 8h10M8 3v10"
              stroke="currentColor"
              stroke-width="1.8"
              stroke-linecap="round"
            />
          </svg>
        </button>
      </div>
      <button
        class="zoom-text"
        title="Die ganze Bearbeitung zeigen (Strg 0)"
        :disabled="editor.zoom === null"
        @click="showAll"
      >
        Alles
      </button>
      <button
        class="zoom-text"
        title="Die Markierung oder den gewählten Clip groß zeigen"
        :disabled="!chosenSpan"
        @click="showChosen"
      >
        Auswahl
      </button>
    </div>

    <div
      class="ruler"
      :style="{ height: `${RULER}px` }"
      @pointerdown="down"
      @pointermove="move"
      @pointerup="up"
      @contextmenu="contextMenuAt"
      @dragstart.prevent
      @wheel="wheel"
    >
      <canvas ref="rulerCanvas" draggable="false" />
      <div
        v-if="editor.selection && editor.selection.tracks.length === 0"
        class="selection"
        :style="{
          left: `${toX(editor.selection.startMs) - scrollLeft}px`,
          width: `${toX(editor.selection.endMs - editor.selection.startMs)}px`,
          top: 0,
          height: `${RULER}px`,
        }"
      />
      <div class="knob" :style="{ transform: `translateX(${toX(headMs) - scrollLeft}px)` }" />
    </div>

    <div class="heads" @wheel="wheelHeads">
      <div class="heads-list" :style="{ transform: `translateY(${-scrollTop}px)` }">
        <EditTrackHead
          v-for="track in tracks"
          :key="track.id"
          :track="track"
          :style="{ height: `${LANE}px` }"
        />
        <div
          v-for="path in loading"
          :key="path"
          class="row loading"
          :style="{ height: `${LOADING_ROW}px` }"
        >
          <StatusRing status="preparing" />
          <span>Wird eingelesen…</span>
        </div>
        <div
          v-for="path in missing"
          :key="path"
          class="row missing"
          :style="{ height: `${MISSING_ROW}px` }"
        >
          <div class="missing-top">
            <strong :title="path">{{ fileName(path) }}</strong>
            <button class="secondary small" @click="checkAgain(path)">Erneut prüfen</button>
          </div>
          <span>Datei fehlt. Deine Schnitte bleiben gespeichert.</span>
        </div>
      </div>
    </div>

    <div ref="scroller" class="lanes" @scroll="scrolled" @wheel="wheel">
      <div
        class="content"
        :style="{
          width: `${totalWidth}px`,
          height: `${height}px`,
          cursor: dragging && cursor === 'grab' ? 'grabbing' : cursor,
        }"
        @pointerdown="down"
        @pointermove="move"
        @pointerup="up"
        @pointerleave="cursor = 'default'"
        @contextmenu="contextMenuAt"
        @dragstart.prevent
      >
        <canvas ref="canvas" class="wave" draggable="false" />
        <template v-if="editor.selection">
          <div
            v-for="band in selectionBands"
            :key="band.lane"
            class="selection"
            :style="{
              left: `${toX(editor.selection.startMs)}px`,
              width: `${toX(editor.selection.endMs - editor.selection.startMs)}px`,
              top: `${band.top}px`,
              height: `${band.height}px`,
            }"
          />
        </template>
        <div class="playhead" :style="{ transform: `translateX(${toX(headMs)}px)` }" />
      </div>
    </div>
  </div>
</template>

<style scoped>
.timeline {
  display: grid;
  grid-template-columns: 210px minmax(0, 1fr);
  grid-template-rows: auto minmax(0, 1fr);
  border-radius: var(--radius-xl);
  overflow: hidden;
  min-height: 0;
}

.corner {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 0 var(--space-2);
  border-right: 1px solid var(--glass-edge);
  border-bottom: 1px solid var(--glass-edge);
}

.zoom {
  display: flex;
  border-radius: 7px;
  background: var(--meter-track);
}

.zoom-button,
.zoom-text {
  height: 22px;
  border-radius: 7px;
  color: var(--text-2);
  font-size: 12px;
  font-weight: 550;
}

.zoom-button {
  width: 26px;
  display: grid;
  place-items: center;
}

.zoom-text {
  padding: 0 8px;
  background: var(--meter-track);
}

.zoom-button:hover:not(:disabled),
.zoom-text:hover:not(:disabled) {
  color: var(--text);
  background: color-mix(in srgb, var(--accent) 18%, transparent);
}

.zoom-button:disabled,
.zoom-text:disabled {
  color: var(--text-3);
  opacity: 0.6;
  cursor: default;
}

.ruler {
  position: relative;
  overflow: hidden;
  border-bottom: 1px solid var(--glass-edge);
  cursor: text;
  touch-action: none;
}

.ruler canvas {
  position: absolute;
  inset: 0;
  pointer-events: none;
}

.knob {
  position: absolute;
  bottom: 0;
  left: -6px;
  width: 12px;
  height: 10px;
  border-radius: 3px 3px 6px 6px;
  background: var(--record);
  will-change: transform;
  pointer-events: none;
}

.heads {
  border-right: 1px solid var(--glass-edge);
  overflow: hidden;
  min-height: 0;
}

.heads-list {
  will-change: transform;
}

.row {
  display: flex;
  align-items: center;
  gap: var(--space-2);
  padding: 0 var(--space-3) 0 var(--space-4);
  color: var(--text-2);
  font-size: 13px;
}

.missing {
  flex-direction: column;
  align-items: stretch;
  justify-content: center;
  gap: 4px;
  border-bottom: 1px solid var(--meter-track);
}

.missing-top {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: var(--space-2);
  min-width: 0;
}

.missing-top strong {
  min-width: 0;
  color: var(--text);
  font-weight: 600;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.missing span {
  font-size: 11.5px;
  line-height: 1.3;
}

.small {
  flex: none;
  padding: 4px 10px;
  font-size: 12px;
}

.lanes {
  position: relative;
  overflow: auto;
  min-height: 0;
}

.content {
  position: relative;
  touch-action: none;
}

.wave {
  position: sticky;
  top: 0;
  left: 0;
  display: block;
  pointer-events: none;
}

.selection {
  position: absolute;
  background: color-mix(in srgb, var(--accent) 20%, transparent);
  box-shadow:
    inset 1px 0 0 var(--accent),
    inset -1px 0 0 var(--accent);
  pointer-events: none;
}

.playhead {
  position: absolute;
  top: 0;
  bottom: 0;
  left: 0;
  width: 2px;
  margin-left: -1px;
  will-change: transform;
  background: var(--record);
  border-radius: 1px;
  pointer-events: none;
  box-shadow: 0 0 0 0.5px rgb(255 255 255 / 0.4);
}
</style>
