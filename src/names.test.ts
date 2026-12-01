import fc from "fast-check";
import { describe, expect, test } from "vitest";
import { isAudio, transcribable } from "./names";

const AUDIO = ["flac", "wav", "mp3", "ogg", "opus", "m4a", "aac", "mp4", "mkv", "webm"];
const stem = fc.stringMatching(/^[^/\\.]{1,20}$/);

describe("isAudio", () => {
  test("by the extension of the file name, in any case", () => {
    expect(isAudio("/x/Lena.FLAC")).toBe(true);
    expect(isAudio("/x/2026-12-01 18.40/Max.wav")).toBe(true);
    expect(isAudio("/x/notes.txt")).toBe(false);
    // A name without an extension is not audio, even if it is called like one.
    expect(isAudio("/musik/flac")).toBe(false);
    expect(isAudio("flac")).toBe(false);
    expect(isAudio("/musik.flac/notes")).toBe(false);
  });

  test("every audio extension, nothing else", () => {
    fc.assert(
      fc.property(stem, fc.constantFrom(...AUDIO), fc.boolean(), (name, ext, upper) => {
        const e = upper ? ext.toUpperCase() : ext;
        expect(isAudio(`/a b/${name}.${e}`)).toBe(true);
        expect(isAudio(`/a b/${name}.${e}.part`)).toBe(false);
      }),
    );
  });
});

describe("transcribable", () => {
  test("the tracks, not the mix; the mix when it is alone", () => {
    expect(transcribable(["/r/Mix.flac", "/r/Lena.flac", "/r/Max.flac"])).toEqual([
      "/r/Lena.flac",
      "/r/Max.flac",
    ]);
    expect(transcribable(["/r/Mix 2.flac", "/r/Lena.flac"])).toEqual(["/r/Lena.flac"]);
    expect(transcribable(["/r/Mix.flac"])).toEqual(["/r/Mix.flac"]);
    expect(transcribable(["/r/Mixtape.flac", "/r/Mix.flac"])).toEqual(["/r/Mixtape.flac"]);
  });

  test("never empty, never more, and a mix only when nothing else is there", () => {
    const file = fc.oneof(
      stem.map((s) => `/r/${s}.flac`),
      fc.nat(9).map((n) => (n ? `/r/Mix ${n}.flac` : "/r/Mix.flac")),
    );
    fc.assert(
      fc.property(fc.array(file, { minLength: 1, maxLength: 8 }), (files) => {
        const out = transcribable(files);
        expect(out.length).toBeGreaterThan(0);
        expect(out.every((f) => files.includes(f))).toBe(true);
        const isMix = (f: string) => /\/Mix(?: \d+)?\.flac$/.test(f);
        if (files.some((f) => !isMix(f))) expect(out.some(isMix)).toBe(false);
      }),
    );
  });
});
