import fc from "fast-check";
import { beforeEach, describe, expect, test, vi } from "vitest";

vi.mock("@tauri-apps/api/core", () => ({ invoke: vi.fn(async () => null) }));
vi.mock("@tauri-apps/api/event", () => ({ listen: vi.fn(async () => () => {}) }));

const { clipAt, clipLength, editor, selectAll, selectClip, selectRange, toggleTrackInSelection } =
  await import("./edit");
import type { EditSnapshot, EditTrack } from "./types/protocol";

function track(id: number, clips: [number, number, number][]): EditTrack {
  return {
    id,
    name: `T${id}`,
    path: `/t/${id}.flac`,
    lengthMs: 60_000,
    gainDb: 0,
    muted: false,
    solo: false,
    audible: true,
    peaks: false,
    clips: clips.map(([positionMs, sourceStartMs, sourceEndMs], i) => ({
      id: id * 100 + i,
      positionMs,
      sourceStartMs,
      sourceEndMs,
    })),
  };
}

function open(tracks: EditTrack[]) {
  const lengthMs = Math.max(
    0,
    ...tracks.flatMap((t) => t.clips.map((c) => c.positionMs + clipLength(c))),
  );
  editor.edit = { tracks, lengthMs } as EditSnapshot;
}

beforeEach(() => {
  Object.assign(editor, { edit: null, selection: null, clip: null, positionMs: 0 });
});

describe("clips", () => {
  const t = track(1, [
    [0, 0, 1_000],
    [1_000, 5_000, 6_000],
    [4_000, 2_000, 3_000],
  ]);

  test("the clip playing at a time; edges belong to the clip that starts there", () => {
    expect(clipLength(t.clips[1]!)).toBe(1_000);
    expect(clipAt(t, 0)?.id).toBe(100);
    expect(clipAt(t, 999)?.id).toBe(100);
    expect(clipAt(t, 1_000)?.id).toBe(101);
    expect(clipAt(t, 2_000)).toBeUndefined();
    expect(clipAt(t, 4_500)?.id).toBe(102);
    expect(clipAt(t, 5_000)).toBeUndefined();
  });

  test("any time inside a clip finds exactly that clip", () => {
    fc.assert(
      fc.property(fc.integer({ min: 0, max: 6_000 }), (ms) => {
        const hit = clipAt(t, ms);
        const inside = t.clips.filter(
          (c) => c.positionMs <= ms && ms < c.positionMs + clipLength(c),
        );
        expect(hit).toEqual(inside[0]);
      }),
    );
  });
});

describe("selection", () => {
  test("a marked stretch and a chosen clip exclude each other", () => {
    selectClip({ track: 1, clip: 100 });
    selectRange({ startMs: 0, endMs: 10, tracks: [] });
    expect(editor.clip).toBeNull();
    selectClip({ track: 1, clip: 100 });
    expect(editor.selection).toBeNull();
  });

  test("select all marks the whole timeline on all tracks", () => {
    open([track(1, [[0, 0, 4_000]]), track(2, [[2_000, 0, 5_000]])]);
    selectClip({ track: 1, clip: 100 });
    selectAll();
    expect(editor.selection).toEqual({ startMs: 0, endMs: 7_000, tracks: [] });
    expect(editor.clip).toBeNull();
  });

  test("select all on an empty edit marks nothing", () => {
    open([]);
    selectAll();
    expect(editor.selection).toBeNull();
  });

  test("shift-click on a track head takes it out and puts it back", () => {
    open([track(1, []), track(2, []), track(3, [])]);
    selectRange({ startMs: 0, endMs: 1_000, tracks: [] });
    toggleTrackInSelection(2);
    expect(editor.selection?.tracks).toEqual([1, 3]);
    toggleTrackInSelection(1);
    toggleTrackInSelection(3);
    // The last track cannot be taken out: a stretch on no track is no stretch.
    expect(editor.selection?.tracks).toEqual([3]);
    toggleTrackInSelection(1);
    toggleTrackInSelection(2);
    // Back to all three: stored as "all", so new tracks count too.
    expect(editor.selection?.tracks).toEqual([]);
  });

  test("toggling a track twice changes nothing", () => {
    fc.assert(
      fc.property(
        fc.subarray([1, 2, 3, 4, 5], { minLength: 1 }),
        fc.constantFrom(1, 2, 3, 4, 5),
        (chosen, toggled) => {
          open([1, 2, 3, 4, 5].map((id) => track(id, [])));
          const tracks = chosen.length === 5 ? [] : chosen;
          selectRange({ startMs: 0, endMs: 1_000, tracks });
          const before = [
            ...(editor.selection!.tracks.length ? editor.selection!.tracks : [1, 2, 3, 4, 5]),
          ].sort();
          toggleTrackInSelection(toggled);
          toggleTrackInSelection(toggled);
          const after = [
            ...(editor.selection!.tracks.length ? editor.selection!.tracks : [1, 2, 3, 4, 5]),
          ].sort();
          // Taking out the only track is refused, so the double toggle may add it and remove it.
          expect(after).toEqual(before);
        },
      ),
    );
  });

  test("no selection, nothing to toggle", () => {
    open([track(1, [])]);
    toggleTrackInSelection(1);
    expect(editor.selection).toBeNull();
  });
});
