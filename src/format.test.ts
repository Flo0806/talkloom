import fc from "fast-check";
import { describe, expect, test } from "vitest";
import { fileName, formatBytes, formatDuration, formatRemaining, languageName } from "./format";

describe("formatDuration", () => {
  test("minutes and hours", () => {
    expect(formatDuration(0)).toBe("0:00");
    expect(formatDuration(7_999)).toBe("0:07");
    expect(formatDuration(754_000)).toBe("12:34");
    expect(formatDuration(3_723_000)).toBe("1:02:03");
  });

  test("reads back as the whole seconds it was given", () => {
    fc.assert(
      fc.property(fc.integer({ min: 0, max: 100 * 3_600_000 }), (ms) => {
        const text = formatDuration(ms);
        expect(text).toMatch(/^(\d+:[0-5]\d:[0-5]\d|[1-5]?\d:[0-5]\d)$/);
        const seconds = text.split(":").reduce((sum, part) => sum * 60 + Number(part), 0);
        expect(seconds).toBe(Math.floor(ms / 1000));
      }),
    );
  });
});

describe("formatBytes", () => {
  test("German decimals", () => {
    expect(formatBytes(874_000_000)).toBe("874 MB");
    expect(formatBytes(1_200_000_000)).toBe("1,2 GB");
    expect(formatBytes(999_999_999)).toBe("1000 MB");
    expect(formatBytes(1_000_000_000)).toBe("1 GB");
  });

  test("GB from one billion bytes on, MB below", () => {
    fc.assert(
      fc.property(fc.integer({ min: 0, max: 50e9 }), (bytes) => {
        expect(formatBytes(bytes)).toMatch(bytes >= 1e9 ? /^\d+(,\d)? GB$/ : /^\d+ MB$/);
      }),
    );
  });
});

describe("formatRemaining", () => {
  test("examples", () => {
    expect(formatRemaining(10)).toBe("gleich fertig");
    expect(formatRemaining(240)).toBe("noch etwa 4 Min.");
    expect(formatRemaining(3_590)).toBe("noch etwa 1 Std. 0 Min.");
    expect(formatRemaining(3_720)).toBe("noch etwa 1 Std. 2 Min.");
  });

  test("never shows 60 minutes or more as minutes", () => {
    fc.assert(
      fc.property(fc.double({ min: 0, max: 86_400, noNaN: true }), (seconds) => {
        const text = formatRemaining(seconds);
        const minutes = /(\d+) Min\./.exec(text)?.[1];
        if (minutes) expect(Number(minutes)).toBeLessThan(60);
      }),
    );
  });
});

describe("names", () => {
  test("language names in German, unknown codes as they are", () => {
    expect(languageName("de")).toBe("Deutsch");
    expect(languageName("en")).toBe("Englisch");
    expect(languageName("!!")).toBe("!!");
  });

  test("file names from Linux and Windows paths", () => {
    expect(fileName("/home/flo/Musik/Lena.flac")).toBe("Lena.flac");
    expect(fileName("C:\\Users\\Flo\\Max.wav")).toBe("Max.wav");
    fc.assert(
      fc.property(fc.array(fc.stringMatching(/^[^/\\]+$/), { minLength: 1 }), (parts) => {
        expect(fileName(parts.join("/"))).toBe(parts.at(-1));
        expect(fileName(parts.join("\\"))).toBe(parts.at(-1));
      }),
    );
  });
});
