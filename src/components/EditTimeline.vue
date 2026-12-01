<script setup lang="ts">
import { invoke } from "@tauri-apps/api/core";
import { computed, onBeforeUnmount, onMounted, ref, shallowRef, watch } from "vue";
import {
  clipLength,
  command,
  editor,
  length,
  peaks,
  removeSelection,
  seek,
  selectClip,
  selectRange,
} from "../edit";
import { openContextMenu, type ContextItem } from "../contextMenu";
import { formatDuration } from "../format";
import type { Clip, EditCommand, EditTrack } from "../types/protocol";
import EditTrackHead from "./EditTrackHead.vue";
import StatusRing from "./StatusRing.vue";

const RULER = 30;
const LANE = 76;
const INSET = 5;
/** The strip at the top of a clip that moves it, like a region's name bar in GarageBand. */
const HEADER = 18;
/** How close to a clip's edge the pointer trims instead of selecting. */
const EDGE_PX = 7;
const MAX_ZOOM = 400;
const SNAP_PX = 8;
const PEAKS_PER_MS = 0.1;
/** How far past a neighbour's edge a clip stays docked before it starts pushing. */
const DOCK_PX = 28;

const scroller = ref<HTMLElement>();
const canvas = ref<HTMLCanvasElement>();
const viewWidth = ref(800);
const scrollLeft = ref(0);

const tracks = computed(() => editor.edit?.tracks ?? []);
const loading = computed(() => editor.edit?.loading ?? []);
const fitZoom = computed(() =>
  length.value ? (viewWidth.value - 40) / (length.value / 1000) : 50,
);
const zoom = computed(() => Math.min(MAX_ZOOM, Math.max(fitZoom.value, editor.zoom ?? 0)));
const pxPerMs = computed(() => zoom.value / 1000);
// Room after the end, so a clip can be moved or stretched past it.
const totalWidth = computed(() => Math.max(viewWidth.value, length.value * pxPerMs.value + 240));
const height = computed(() => RULER + LANE * tracks.value.length);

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

/** Theme colours, read once and again when the theme changes: reading styles is slow. */
const palette = { accent: "", quiet: "", line: "", text: "" };
function readPalette() {
  const style = getComputedStyle(document.documentElement);
  const read = (name: string) => style.getPropertyValue(name).trim();
  Object.assign(palette, {
    accent: read("--accent"),
    quiet: read("--text-3"),
    line: read("--meter-track"),
    text: read("--text"),
  });
}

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

/** Ruler steps that keep labels at least 90 px apart. */
const STEPS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600];

function draw() {
  const c = canvas.value;
  if (!c) return;
  const ratio = window.devicePixelRatio || 1;
  const width = viewWidth.value;
  // Resizing a canvas reallocates it; only when the size really changed.
  if (c.width !== Math.round(width * ratio) || c.height !== Math.round(height.value * ratio)) {
    c.width = Math.round(width * ratio);
    c.height = Math.round(height.value * ratio);
    c.style.width = `${width}px`;
    c.style.height = `${height.value}px`;
  }
  const g = c.getContext("2d")!;
  g.setTransform(ratio, 0, 0, ratio, 0, 0);
  g.clearRect(0, 0, width, height.value);
  const left = scrollLeft.value;

  // Ruler.
  const step = STEPS.find((s) => s * zoom.value >= 90) ?? 3600;
  g.fillStyle = palette.quiet;
  g.font = "11px Inter Variable, system-ui, sans-serif";
  const first = Math.floor(left / pxPerMs.value / 1000 / step) * step;
  for (let s = first; ; s += step) {
    const x = toX(s * 1000) - left;
    if (x > width) break;
    g.fillRect(Math.round(x), RULER - 8, 1, 8);
    g.fillText(formatDuration(s * 1000), x + 4, RULER - 12);
  }

  const { accent, quiet } = palette;
  const chosen = editor.clip;
  // The waveform level where one pixel covers one or two values.
  const valuesPerPx = PEAKS_PER_MS / pxPerMs.value;
  const level = Math.max(0, Math.floor(Math.log2(Math.max(1, valuesPerPx))));
  const scale = 2 ** level;
  drawn.value.forEach((track, lane) => {
    const top = RULER + lane * LANE;
    g.fillStyle = palette.line;
    g.fillRect(0, top + LANE - 1, width, 1);
    const all = peaks.get(track.id);
    const values = all?.[Math.min(level, all.length - 1)];
    const step = all ? 2 ** Math.min(level, all.length - 1) : scale;
    const color = track.audible ? accent : quiet;
    for (const clip of track.clips) {
      const x0 = toX(clip.positionMs) - left;
      const x1 = x0 + toX(clipLength(clip));
      if (x1 < 0 || x0 > width) continue;
      const y = top + INSET;
      const h = LANE - INSET * 2;
      const w = Math.max(2, x1 - x0 - 1);
      const isChosen = chosen?.track === track.id && chosen.clip === clip.id;

      // Body, header strip with the name, waveform.
      g.save();
      g.beginPath();
      g.roundRect(x0 + 0.5, y, w, h, Math.min(8, w / 2));
      g.clip();
      g.fillStyle = color;
      g.globalAlpha = isChosen ? 0.2 : 0.1;
      g.fillRect(x0, y, w + 1, h);
      g.globalAlpha = isChosen ? 0.55 : 0.32;
      g.fillRect(x0, y, w + 1, HEADER);
      g.globalAlpha = 1;
      if (w > 40) {
        g.fillStyle = palette.text;
        g.font = "600 11px Inter Variable, system-ui, sans-serif";
        g.fillText(track.name, Math.max(x0, 0) + 8, y + 13, w - 14);
      }
      if (values) {
        const middle = y + HEADER + (h - HEADER) / 2;
        const half = (h - HEADER) / 2 - 3;
        const from = Math.max(0, Math.floor(x0));
        const to = Math.min(width, Math.ceil(x1));
        // One path for all bars: far cheaper than a fill per pixel.
        g.beginPath();
        for (let x = from; x < to; x++) {
          const inClip = (x - x0) / pxPerMs.value;
          const a = Math.floor(((clip.sourceStartMs + inClip) * PEAKS_PER_MS) / step);
          const b = Math.max(
            a + 1,
            Math.ceil(((clip.sourceStartMs + inClip + 1 / pxPerMs.value) * PEAKS_PER_MS) / step),
          );
          let peak = 0;
          for (let i = a; i < b && i < values.length; i++) peak = Math.max(peak, values[i]!);
          const bar = Math.max(1, (peak / 255) * half);
          g.rect(x, middle - bar, 1, bar * 2);
        }
        g.fillStyle = color;
        g.fill();
      }
      g.restore();
      if (isChosen) {
        g.strokeStyle = color;
        g.lineWidth = 2;
        g.beginPath();
        g.roundRect(x0 + 0.5, y, w, h, Math.min(8, w / 2));
        g.stroke();
      }
    }
  });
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
  const y = event.clientY - box.top;
  if (y < RULER) return { kind: "ruler" };
  const lane = Math.min(tracks.value.length - 1, Math.floor((y - RULER) / LANE));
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
    const inLane = y - RULER - lane * LANE;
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
  (event.target as HTMLElement).setPointerCapture(event.pointerId);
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
    ];
  }
  openContextMenu(event, items);
}

/** Where the marked stretch is drawn: only on its tracks. */
const selectionBands = computed(() => {
  const s = editor.selection;
  if (!s) return [];
  const all = s.tracks.length === 0;
  return tracks.value
    .map((t, lane) => ({ t, lane }))
    .filter(({ t }) => all || s.tracks.includes(t.id))
    .map(({ lane }) => ({
      lane,
      top: all && lane === 0 ? 0 : RULER + lane * LANE,
      height: all && lane === 0 ? RULER + LANE : LANE,
    }));
});

/** Ctrl/Cmd + wheel zooms around the pointer; the wheel alone scrolls. */
function wheel(event: WheelEvent) {
  if (!(event.ctrlKey || event.metaKey)) return;
  event.preventDefault();
  const at = msAt(event.clientX);
  const next = Math.min(
    MAX_ZOOM,
    Math.max(fitZoom.value, zoom.value * Math.exp(-event.deltaY * 0.002)),
  );
  editor.zoom = next;
  requestAnimationFrame(() => {
    const box = scroller.value!.getBoundingClientRect();
    scroller.value!.scrollLeft = at * (next / 1000) - (event.clientX - box.left);
  });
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
  [() => editor.edit, () => editor.clip, preview, zoom, () => peaks.size, viewWidth, scrollLeft],
  redraw,
);

function themeChanged() {
  readPalette();
  redraw();
}

let observer: ResizeObserver | undefined;
const themes = window.matchMedia("(prefers-color-scheme: dark)");
onMounted(() => {
  observer = new ResizeObserver(([entry]) => (viewWidth.value = entry!.contentRect.width));
  observer.observe(scroller.value!);
  themes.addEventListener("change", themeChanged);
  themeChanged();
});
onBeforeUnmount(() => {
  observer?.disconnect();
  themes.removeEventListener("change", themeChanged);
  cancelAnimationFrame(frame);
  cancelAnimationFrame(glide);
});
</script>

<template>
  <div class="timeline glass">
    <div class="heads">
      <div class="ruler-space" :style="{ height: `${RULER}px` }" />
      <EditTrackHead
        v-for="track in tracks"
        :key="track.id"
        :track="track"
        :style="{ height: `${LANE}px` }"
      />
      <div v-for="path in loading" :key="path" class="loading">
        <StatusRing status="preparing" />
        <span>Wird eingelesen…</span>
      </div>
    </div>
    <div
      ref="scroller"
      class="lanes"
      @scroll="scrollLeft = ($event.target as HTMLElement).scrollLeft"
      @wheel="wheel"
    >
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
  border-radius: var(--radius-xl);
  overflow: hidden;
  min-height: 0;
}

.heads {
  border-right: 1px solid var(--glass-edge);
  overflow: hidden;
}

.loading {
  height: 52px;
  display: flex;
  align-items: center;
  gap: var(--space-2);
  padding: 0 var(--space-4);
  color: var(--text-2);
  font-size: 13px;
}

.lanes {
  position: relative;
  overflow-x: auto;
  overflow-y: hidden;
}

.content {
  position: relative;
  touch-action: none;
}

.wave {
  position: sticky;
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

.playhead::before {
  content: "";
  position: absolute;
  top: 0;
  left: -5px;
  width: 12px;
  height: 10px;
  border-radius: 3px 3px 6px 6px;
  background: var(--record);
}
</style>
