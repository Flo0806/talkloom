<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from "vue";
import { cutMarks, editor, length, peaks, seek, toSource } from "../edit";
import { formatDuration } from "../format";
import EditTrackHead from "./EditTrackHead.vue";
import StatusRing from "./StatusRing.vue";

const RULER = 28;
const LANE = 76;
const MAX_ZOOM = 400;
const PEAKS_PER_MS = 0.1;

const scroller = ref<HTMLElement>();
const canvas = ref<HTMLCanvasElement>();
const viewWidth = ref(800);
const scrollLeft = ref(0);

const tracks = computed(() => editor.edit?.tracks ?? []);
const loading = computed(() => editor.edit?.loading ?? []);
const fitZoom = computed(() => (length.value ? viewWidth.value / (length.value / 1000) : 50));
const zoom = computed(() => Math.min(MAX_ZOOM, Math.max(fitZoom.value, editor.zoom ?? 0)));
const pxPerMs = computed(() => zoom.value / 1000);
const totalWidth = computed(() => Math.max(viewWidth.value, length.value * pxPerMs.value));
const height = computed(() => RULER + LANE * tracks.value.length);
const marks = computed(() => cutMarks(editor.edit?.cuts ?? []));

const toX = (ms: number) => ms * pxPerMs.value;
const msAt = (clientX: number) => {
  const box = scroller.value!.getBoundingClientRect();
  return Math.max(
    0,
    Math.min(length.value, (clientX - box.left + scrollLeft.value) / pxPerMs.value),
  );
};

function css(name: string): string {
  return getComputedStyle(document.documentElement).getPropertyValue(name).trim();
}

/** Ruler steps that keep labels at least 90 px apart. */
const STEPS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600];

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

  // Ruler.
  const step = STEPS.find((s) => s * zoom.value >= 90) ?? 3600;
  g.fillStyle = css("--text-3");
  g.strokeStyle = css("--meter-track");
  g.font = "11px Inter Variable, system-ui, sans-serif";
  const first = Math.floor(scrollLeft.value / pxPerMs.value / 1000 / step) * step;
  for (let s = first; s * 1000 <= length.value; s += step) {
    const x = toX(s * 1000) - scrollLeft.value;
    if (x > width) break;
    g.fillRect(Math.round(x), RULER - 8, 1, 8);
    g.fillText(formatDuration(s * 1000), x + 4, RULER - 12);
  }

  // Waveforms: per pixel column the loudest peak of the source time it shows.
  const cuts = editor.edit?.cuts ?? [];
  const accent = css("--accent");
  const muted = css("--text-3");
  tracks.value.forEach((track, lane) => {
    const top = RULER + lane * LANE;
    g.fillStyle = css("--meter-track");
    g.fillRect(0, top + LANE - 1, width, 1);
    const values = peaks.get(track.id);
    if (!values) return;
    g.fillStyle = track.audible ? accent : muted;
    const middle = top + LANE / 2;
    const half = LANE / 2 - 8;
    for (let x = 0; x < width; x++) {
      const from = (scrollLeft.value + x) / pxPerMs.value;
      if (from >= length.value) break;
      const to = from + 1 / pxPerMs.value;
      const a = Math.floor(toSource(from, cuts) * PEAKS_PER_MS);
      const b = Math.max(a + 1, Math.ceil(toSource(to, cuts) * PEAKS_PER_MS));
      let peak = 0;
      for (let i = a; i < b && i < values.length; i++) peak = Math.max(peak, values[i]!);
      const h = Math.max(1, (peak / 255) * half);
      g.fillRect(x, middle - h, 1, h * 2);
    }
  });
}

// Click sets the playhead, drag selects a stretch across all tracks.
let dragFrom: number | null = null;
let dragX = 0;
function down(event: PointerEvent) {
  if (event.button !== 0) return;
  dragFrom = msAt(event.clientX);
  dragX = event.clientX;
  (event.target as HTMLElement).setPointerCapture(event.pointerId);
}
function move(event: PointerEvent) {
  if (dragFrom === null || Math.abs(event.clientX - dragX) < 3) return;
  const at = msAt(event.clientX);
  editor.selection = { startMs: Math.min(dragFrom, at), endMs: Math.max(dragFrom, at) };
}
function up(event: PointerEvent) {
  if (dragFrom === null) return;
  if (Math.abs(event.clientX - dragX) < 3) {
    editor.selection = null;
    seek(dragFrom);
  }
  dragFrom = null;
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

watch([() => editor.edit, zoom, () => peaks.size, viewWidth, scrollLeft], () =>
  requestAnimationFrame(draw),
);

let observer: ResizeObserver | undefined;
const themes = window.matchMedia("(prefers-color-scheme: dark)");
const redraw = () => requestAnimationFrame(draw);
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
        :style="{ width: `${totalWidth}px`, height: `${height}px` }"
        @pointerdown="down"
        @pointermove="move"
        @pointerup="up"
      >
        <canvas ref="canvas" class="wave" />
        <div
          v-if="editor.selection"
          class="selection"
          :style="{
            left: `${toX(editor.selection.startMs)}px`,
            width: `${toX(editor.selection.endMs - editor.selection.startMs)}px`,
            top: `${RULER}px`,
          }"
        />
        <div
          v-for="(mark, i) in marks"
          :key="i"
          class="cut"
          :style="{ left: `${toX(mark)}px`, top: `${RULER}px` }"
          title="Hier wurde geschnitten"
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
  cursor: text;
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
  bottom: 0;
  background: color-mix(in srgb, var(--accent) 22%, transparent);
  box-shadow:
    inset 1px 0 0 var(--accent),
    inset -1px 0 0 var(--accent);
  pointer-events: none;
}

.cut {
  position: absolute;
  bottom: 0;
  width: 0;
  border-left: 1px dashed var(--text-3);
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
