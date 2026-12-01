import { expect, test, type Page } from "@playwright/test";
import type { EditCommand } from "../src/types/protocol";
import { calls, start } from "./helpers";

const LANE = 76;

/** Commands the UI sent to Rust (dropped) or asked a preview for (while dragging). */
const sent = async (page: Page, cmd: "edit_command" | "edit_preview") =>
  (await calls(page, cmd)).map((c) => c.command as EditCommand);

/** Track 1 has two clips with a gap (0-10 s, 20-30 s); tracks 2 and 3 one clip of 30 s. */
async function threeTracks(page: Page) {
  await page.evaluate(async () => {
    const [a, b, c] = [1, 2, 3].map((id) => window.mock.track(id, `Spur ${id}`, 30));
    a!.clips = [
      { id: 11, sourceStartMs: 0, sourceEndMs: 10_000, positionMs: 0 },
      { id: 12, sourceStartMs: 10_000, sourceEndMs: 20_000, positionMs: 20_000 },
    ];
    await window.mock.openEdit([a!, b!, c!]);
  });
  const lanes = page.locator(".lanes");
  const box = (await lanes.boundingBox())!;
  const width = await lanes.evaluate((el) => el.clientWidth);
  const pxPerS = (width - 40) / 30;
  return {
    x: (ms: number) => box.x + (ms / 1000) * pxPerS,
    header: (lane: number) => box.y + lane * LANE + 12,
    body: (lane: number) => box.y + lane * LANE + 48,
  };
}

async function drag(page: Page, from: [number, number], to: [number, number][]) {
  await page.mouse.move(...from);
  await page.mouse.down();
  for (const point of to) await page.mouse.move(...point, { steps: 6 });
  await page.mouse.up();
}

test("add tracks and cut: marquee on one track, remove, replace with silence", async ({ page }) => {
  await start(page);
  await page.getByRole("button", { name: /Schneiden/ }).click();
  await page.evaluate(() => {
    window.mock.pick = ["/r/Lena.flac", "/r/Max.flac", "/r/notes.txt"];
  });
  await page.getByRole("button", { name: /Spuren hierher ziehen/ }).click();
  await expect(page.locator(".heads .head")).toHaveCount(2);
  await expect(page.getByText("Eine Datei ist keine Audiodatei.")).toBeVisible();
  expect((await calls(page, "edit_add"))[0]).toEqual({ paths: ["/r/Lena.flac", "/r/Max.flac"] });

  const at = await threeTracks(page);
  await drag(page, [at.x(5_000), at.body(1)], [[at.x(8_000), at.body(1)]]);
  await expect(page.locator(".lanes .selection")).toHaveCount(1);
  await page.getByRole("button", { name: "Durch Stille ersetzen" }).click();
  await drag(page, [at.x(5_000), at.body(1)], [[at.x(8_000), at.body(2)]]);
  await expect(page.locator(".lanes .selection")).toHaveCount(2);
  await page.getByRole("button", { name: "Entfernen", exact: true }).click();

  const [silence, removal] = await sent(page, "edit_command");
  expect(silence).toMatchObject({ type: "remove", closeGap: false, tracks: [2] });
  expect(removal).toMatchObject({ type: "remove", closeGap: true, tracks: [2, 3] });
  for (const cut of [silence, removal] as { startMs: number; endMs: number }[]) {
    expect(Math.abs(cut.startMs - 5_000)).toBeLessThan(150);
    expect(Math.abs(cut.endMs - 8_000)).toBeLessThan(150);
  }
});

test("a dragged clip docks to its neighbour, then pushes; an edge trims", async ({ page }) => {
  await start(page);
  await page.getByRole("button", { name: /Schneiden/ }).click();
  const at = await threeTracks(page);
  const y = at.header(0);
  // Grab the second clip (20-30 s) by its header and pull it half a second into the first.
  await page.mouse.move(at.x(25_000), y);
  await page.mouse.down();
  await page.mouse.move(at.x(14_500), y, { steps: 8 });
  await expect
    .poll(async () => (await sent(page, "edit_preview")).at(-1))
    .toMatchObject({ type: "moveClip", track: 1, clip: 12, positionMs: 10_000 });
  // Further on, it pushes the first clip along instead of covering it.
  await page.mouse.move(at.x(11_000), y, { steps: 8 });
  await page.mouse.up();
  const moved = (await sent(page, "edit_command")).at(-1) as { positionMs: number };
  expect(moved).toMatchObject({ type: "moveClip", track: 1, clip: 12 });
  expect(Math.abs(moved.positionMs - 6_000)).toBeLessThan(150);

  await drag(page, [at.x(30_000) - 2, at.body(2)], [[at.x(26_000), at.body(2)]]);
  const trimmed = (await sent(page, "edit_command")).at(-1) as { atMs: number };
  expect(trimmed).toMatchObject({ type: "trimClip", track: 3, edge: "end" });
  expect(Math.abs(trimmed.atMs - 26_000)).toBeLessThan(150);
});

test("right-click offers what fits, disabled entries stay visible; undo", async ({ page }) => {
  await start(page);
  await page.getByRole("button", { name: /Schneiden/ }).click();
  const at = await threeTracks(page);
  const undo = page.getByRole("button", { name: "Rückgängig (Strg+Z)" });
  await expect(undo).toBeDisabled();

  await page.mouse.click(at.x(15_000), at.body(2), { button: "right" });
  const menu = page.getByRole("menu");
  await expect(menu.getByRole("menuitem")).toHaveText([
    "Hier trennen",
    /Am Abspielkopf trennen/,
    "Stumm",
    "Nur diese Spur hören",
    /Löschen/,
  ]);
  // The playhead is at 0:00, outside this clip.
  await expect(menu.getByRole("menuitem", { name: /Am Abspielkopf trennen/ })).toBeDisabled();
  await menu.getByRole("menuitem", { name: "Hier trennen" }).click();
  const split = (await sent(page, "edit_command")).at(-1) as { atMs: number };
  expect(split).toMatchObject({ type: "split", track: 3 });
  expect(Math.abs(split.atMs - 15_000)).toBeLessThan(150);

  await expect(undo).toBeEnabled();
  await undo.click();
  expect(await calls(page, "edit_undo")).toHaveLength(1);
  await expect(page.getByRole("button", { name: "Wiederholen (Strg+Umschalt+Z)" })).toBeEnabled();
});
