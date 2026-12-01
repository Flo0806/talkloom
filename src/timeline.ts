// Drawing the timeline: the ruler and the lanes with their clips and waveforms. Pure drawing on
// a canvas, no state; the component decides what is visible and when to draw.

import { clipLength } from "./edit";
import { formatDuration } from "./format";
import type { EditTrack } from "./types/protocol";

export const RULER = 30;
export const LANE = 76;
export const INSET = 5;
/** The strip at the top of a clip that moves it, like a region's name bar in GarageBand. */
export const HEADER = 18;
/** Waveform values per millisecond of file time (level 0). */
export const PEAKS_PER_MS = 0.1;

/** The visible part of the timeline. */
export type View = {
  width: number;
  height: number;
  /** Scroll offsets in pixels. */
  left: number;
  top: number;
  /** Pixels per second. */
  zoom: number;
};

export type Palette = { accent: string; quiet: string; line: string; text: string };

/** Theme colours; reading styles is slow, so this runs once and again when the theme changes. */
export function readPalette(): Palette {
  const style = getComputedStyle(document.documentElement);
  const read = (name: string) => style.getPropertyValue(name).trim();
  return {
    accent: read("--accent"),
    quiet: read("--text-3"),
    line: read("--meter-track"),
    text: read("--text"),
  };
}

/** Sizes the canvas for the display (only when it changed: that reallocates) and clears it. */
export function prepare(canvas: HTMLCanvasElement, width: number, height: number) {
  const ratio = window.devicePixelRatio || 1;
  const [w, h] = [Math.round(width * ratio), Math.round(height * ratio)];
  if (canvas.width !== w || canvas.height !== h) {
    canvas.width = w;
    canvas.height = h;
    canvas.style.width = `${width}px`;
    canvas.style.height = `${height}px`;
  }
  const g = canvas.getContext("2d")!;
  g.setTransform(ratio, 0, 0, ratio, 0, 0);
  g.clearRect(0, 0, width, height);
  return g;
}

/** Ruler steps in seconds that keep labels at least 90 px apart. */
const STEPS = [1, 2, 5, 10, 15, 30, 60, 120, 300, 600, 900, 1800, 3600];

export function drawRuler(g: CanvasRenderingContext2D, view: View, palette: Palette) {
  const pxPerMs = view.zoom / 1000;
  const step = STEPS.find((s) => s * view.zoom >= 90) ?? 3600;
  g.fillStyle = palette.quiet;
  g.font = "11px Inter Variable, system-ui, sans-serif";
  const first = Math.floor(view.left / pxPerMs / 1000 / step) * step;
  for (let s = first; ; s += step) {
    const x = s * 1000 * pxPerMs - view.left;
    if (x > view.width) break;
    g.fillRect(Math.round(x), RULER - 8, 1, 8);
    g.fillText(formatDuration(s * 1000), x + 4, RULER - 12);
  }
}

export function drawLanes(
  g: CanvasRenderingContext2D,
  view: View,
  palette: Palette,
  tracks: EditTrack[],
  peaks: Map<number, Uint8Array[]>,
  chosen: { track: number; clip: number } | null,
) {
  const pxPerMs = view.zoom / 1000;
  const toX = (ms: number) => ms * pxPerMs;
  const { accent, quiet } = palette;
  // The waveform level where one pixel covers one or two values.
  const valuesPerPx = PEAKS_PER_MS / pxPerMs;
  const level = Math.max(0, Math.floor(Math.log2(Math.max(1, valuesPerPx))));
  tracks.forEach((track, lane) => {
    const top = lane * LANE - view.top;
    if (top > view.height || top + LANE < 0) return;
    g.fillStyle = palette.line;
    g.fillRect(0, top + LANE - 1, view.width, 1);
    const all = peaks.get(track.id);
    const values = all?.[Math.min(level, all.length - 1)];
    const step = all ? 2 ** Math.min(level, all.length - 1) : 2 ** level;
    const color = track.audible ? accent : quiet;
    for (const clip of track.clips) {
      const x0 = toX(clip.positionMs) - view.left;
      const x1 = x0 + toX(clipLength(clip));
      if (x1 < 0 || x0 > view.width) continue;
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
        const to = Math.min(view.width, Math.ceil(x1));
        // One path for all bars: far cheaper than a fill per pixel.
        g.beginPath();
        for (let x = from; x < to; x++) {
          const inClip = (x - x0) / pxPerMs;
          const a = Math.floor(((clip.sourceStartMs + inClip) * PEAKS_PER_MS) / step);
          const b = Math.max(
            a + 1,
            Math.ceil(((clip.sourceStartMs + inClip + 1 / pxPerMs) * PEAKS_PER_MS) / step),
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
