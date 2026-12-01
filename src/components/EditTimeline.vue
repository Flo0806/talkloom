<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { clipLength, command, editor, length, peaks, seek, selectClip, selectRange } from "../edit";
import { formatDuration } from "../format";
import type { Clip, EditTrack } from "../types/protocol";
import EditTrackHead from "./EditTrackHead.vue";
import StatusRing from "./StatusRing.vue";

const RULER = 30;
const LANE = 76;
const CLIP_INSET = 6;
const MAX_ZOOM = 400;
const SNAP_PX = 8;
const PEAKS_PER_MS = 0.1;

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
// Room after the end, so a clip can be moved past it.
const totalWidth = computed(() => Math.max(viewWidth.value, length.value * pxPerMs.value + 200));
const height = computed(() => RULER + LANE * tracks.value.length);

/** A clip or track being dragged, shown at its new place until it is dropped. */
const drag = ref<{ track: number; clip: number | null; deltaMs: number } | null>(null);

const toX = (ms: number) => ms * pxPerMs.value;
const msAt = (clientX: number) => {
  const box = scroller.value!.getBoundingClientRect();
  return Math.max(0, (clientX - box.left + scrollLeft.value) / pxPerMs.value);
};

function css(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

function shown(track: EditTrack, clip: Clip): number {
  const d = drag.value;
  const moved = d && d.track === track.id && (d.clip === null || d.clip === clip.id);
  return clip.positionMs + (moved ? d.deltaMs : 0);
}

/** Ruler steps that keep labels at least 90 px apart. */
const STEPS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600];

function roundRect(
  g: CanvasRenderingContext2D,
  x: number,
  y: number,
  w: number,
  h: number,
  r: number,
) {
  g.beginPath();
  g.roundRect(x, y, Math.max(1, w), h, Math.min(r, w / 2));
}

function draw() {
  const c = canvas.value;
  if (!c) return;
  const ratio = window.devicePixelRatio || 1;
  const width = viewWidth.value;
  c.width = width * ratio;
  c.height = height.value * ratio;
  c.style.width = `${width}px`;
  c.style.height = `${height.value}px`;
  const g = c.getContext("2d")!;
  g.setTransform(ratio, 0, 0, ratio, 0, 0);
  g.clearRect(0, 0, width, height.value);
  const left = scrollLeft.value;

  // Ruler.
  const step = STEPS.find((s) => s * zoom.value >= 90) ?? 3600;
  g.fillStyle = css("--text-3");
  g.font = "11px Inter Variable, system-ui, sans-serif";
  const first = Math.floor(left / pxPerMs.value / 1000 / step) * step;
  for (let s = first; ; s += step) {
    const x = toX(s * 1000) - left;
    if (x > width) break;
    g.fillRect(Math.round(x), RULER - 8, 1, 8);
    g.fillText(formatDuration(s * 1000), x + 4, RULER - 12);
  }

  const accent = css("--accent");
  const quiet = css("--text-3");
  const chosen = editor.clip;
  tracks.value.forEach((track, lane) => {
    const top = RULER + lane * LANE;
    g.fillStyle = css("--meter-track");
    g.fillRect(0, top + LANE - 1, width, 1);
    const values = peaks.get(track.id);
    const color = track.audible ? accent : quiet;
    for (const clip of track.clips) {
      const x0 = toX(shown(track, clip)) - left;
      const x1 = x0 + toX(clipLength(clip));
      if (x1 < 0 || x0 > width) continue;
      const y = top + CLIP_INSET;
      const h = LANE - CLIP_INSET * 2;
      const isChosen = chosen?.track === track.id && chosen.clip === clip.id;
      // The clip body, then its waveform.
      g.fillStyle = color;
      g.globalAlpha = isChosen ? 0.22 : 0.1;
      roundRect(g, x0 + 0.5, y, x1 - x0 - 1, h, 8);
      g.fill();
      g.globalAlpha = 1;
      if (isChosen) {
        g.strokeStyle = color;
        g.lineWidth = 2;
        g.stroke();
      }
      if (!values) continue;
      g.fillStyle = color;
      const middle = y + h / 2;
      const half = h / 2 - 4;
      const from = Math.max(0, Math.floor(x0));
      const to = Math.min(width, Math.ceil(x1));
      for (let x = from; x < to; x++) {
        const inClip = (x - x0) / pxPerMs.value;
        const a = Math.floor((clip.sourceStartMs + inClip) * PEAKS_PER_MS);
        const b = Math.max(
          a + 1,
          Math.ceil((clip.sourceStartMs + inClip + 1 / pxPerMs.value) * PEAKS_PER_MS),
        );
        let peak = 0;
        for (let i = a; i < b && i < values.length; i++) peak = Math.max(peak, values[i]!);
        const bar = Math.max(1, (peak / 255) * half);
        g.fillRect(x, middle - bar, 1, bar * 2);
      }
    }
  });
}

/** Snaps a clip start to the playhead, zero or another clip's edge when close. */
function snap(startMs: number, lengthMs: number, track: number, clip: number | null): number {
  const points = [0, editor.positionMs];
  for (const t of tracks.value) {
    for (const c of t.clips) {
      if (t.id === track && (clip === null || c.id === clip)) continue;
      points.push(c.positionMs, c.positionMs + clipLength(c));
    }
  }
  const range = SNAP_PX / pxPerMs.value;
  let best = startMs;
  let distance = range;
  for (const p of points) {
    for (const candidate of [p, p - lengthMs]) {
      const d = Math.abs(candidate - startMs);
      if (d < distance) [best, distance] = [candidate, d];
    }
  }
  return Math.max(0, best);
}

type Gesture =
  | { kind: "range"; fromMs: number; x: number }
  | { kind: "clip"; track: EditTrack; clip: Clip; whole: boolean; fromMs: number; x: number };

let gesture: Gesture | null = null;

function hit(event: PointerEvent): { track: EditTrack; clip: Clip } | null {
  const box = scroller.value!.getBoundingClientRect();
  const y = event.clientY - box.top - RULER;
  if (y < 0) return null;
  const track = tracks.value[Math.floor(y / LANE)];
  if (!track) return null;
  const ms = msAt(event.clientX);
  const clip = track.clips.find((c) => c.positionMs <= ms && ms < c.positionMs + clipLength(c));
  return clip ? { track, clip } : null;
}

function down(event: PointerEvent) {
  if (event.button !== 0) return;
  (event.target as HTMLElement).setPointerCapture(event.pointerId);
  const ms = msAt(event.clientX);
  const found = hit(event);
  gesture = found
    ? { kind: "clip", ...found, whole: event.shiftKey, fromMs: ms, x: event.clientX }
    : { kind: "range", fromMs: ms, x: event.clientX };
}

function move(event: PointerEvent) {
  if (!gesture || Math.abs(event.clientX - gesture.x) < 3) return;
  const ms = msAt(event.clientX);
  if (gesture.kind === "range") {
    const at = Math.min(ms, length.value);
    selectRange({
      startMs: Math.min(gesture.fromMs, at),
      endMs: Math.max(gesture.fromMs, at),
      tracks: [],
    });
    return;
  }
  const { track, clip, whole } = gesture;
  const anchor = whole ? Math.min(...track.clips.map((c) => c.positionMs)) : clip.positionMs;
  const span = whole
    ? Math.max(...track.clips.map((c) => c.positionMs + clipLength(c))) - anchor
    : clipLength(clip);
  const start = snap(anchor + ms - gesture.fromMs, span, track.id, whole ? null : clip.id);
  drag.value = { track: track.id, clip: whole ? null : clip.id, deltaMs: start - anchor };
}

function up(event: PointerEvent) {
  const g = gesture;
  gesture = null;
  if (!g) return;
  const moved = Math.abs(event.clientX - g.x) >= 3;
  const d = drag.value;
  drag.value = null;
  if (!moved) {
    // A click: choose the clip (or nothing) and put the playhead there.
    selectClip(g.kind === "clip" ? { track: g.track.id, clip: g.clip.id } : null);
    if (g.kind === "range") selectRange(null);
    seek(g.fromMs);
    return;
  }
  if (g.kind === "clip" && d && Math.round(d.deltaMs) !== 0) {
    selectClip({ track: g.track.id, clip: g.clip.id });
    void command(
      d.clip === null
        ? { type: "moveTrack", track: d.track, deltaMs: Math.round(d.deltaMs) }
        : {
            type: "moveClip",
            track: d.track,
            clip: d.clip,
            positionMs: Math.round(g.clip.positionMs + d.deltaMs),
          },
    );
  }
}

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

const redraw = () => requestAnimationFrame(draw);
watch(
  [() => editor.edit, () => editor.clip, drag, zoom, () => peaks.size, viewWidth, scrollLeft],
  redraw,
  { deep: true },
);

let observer: ResizeObserver | undefined;
const themes = window.matchMedia("(prefers-color-scheme: dark)");
onMounted(() => {
  observer = new ResizeObserver(([entry]) => (viewWidth.value = entry!.contentRect.width));
  observer.observe(scroller.value!);
  themes.addEventListener("change", redraw);
});
onBeforeUnmount(() => {
  observer?.disconnect();
  themes.removeEventListener("change", redraw);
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
        :class="{ dragging: drag }"
        :style="{ width: `${totalWidth}px`, height: `${height}px` }"
        @pointerdown="down"
        @pointermove="move"
        @pointerup="up"
      >
        <canvas ref="canvas" class="wave" />
        <div
          class="ruler"
          :style="{ height: `${RULER}px` }"
          title="Ziehen markiert einen Bereich"
        />
        <div
          v-if="editor.selection"
          class="selection"
          :style="{
            left: `${toX(editor.selection.startMs)}px`,
            width: `${toX(editor.selection.endMs - editor.selection.startMs)}px`,
          }"
        />
        <div
          class="playhead"
          :class="{ playing: editor.playing }"
          :style="{ left: `${toX(editor.positionMs)}px` }"
        />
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
  cursor: grab;
}

.content.dragging {
  cursor: grabbing;
}

.wave {
  position: sticky;
  left: 0;
  display: block;
  pointer-events: none;
}

.ruler {
  position: absolute;
  top: 0;
  left: 0;
  right: 0;
  cursor: text;
}

.selection {
  position: absolute;
  top: 0;
  bottom: 0;
  background: color-mix(in srgb, var(--accent) 18%, transparent);
  box-shadow:
    inset 1px 0 0 var(--accent),
    inset -1px 0 0 var(--accent);
  pointer-events: none;
}

.playhead {
  position: absolute;
  top: 0;
  bottom: 0;
  width: 2px;
  margin-left: -1px;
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
