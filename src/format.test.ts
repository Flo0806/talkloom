import { describe, expect, test } from "vitest";
import { formatDuration } from "./format";

describe("formatDuration", () => {
  test("minutes and hours", () => {
    expect(formatDuration(7_000)).toBe("0:07");
    expect(formatDuration(754_000)).toBe("12:34");
    expect(formatDuration(3_723_000)).toBe("1:02:03");
  });
});
