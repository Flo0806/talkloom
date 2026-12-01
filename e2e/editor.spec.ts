import { expect, test, type Page } from "@playwright/test";
import type { EditSnapshot, EditTrack } from "../src/types/protocol";

const NAMES = ["Lena", "Max", "Tom", "Anna", "Jo", "Kai", "Mia", "Ben", "Ida", "Leo"];

/** Opens the editor with tracks built in the page by the mock's `track()`. */
async function openEditor(page: Page, lengths: number[], extra: Partial<EditSnapshot> = {}) {
  await page.goto("/");
  await page.getByRole("button", { name: /Schneiden/ }).click();
  await page.evaluate(
    async ([lengths, names, extra]) => {
      const tracks: EditTrack[] = lengths.map((s, i) => window.mock.track(i + 1, names[i]!, s));
      await window.mock.openEdit(tracks, extra);
    },
    [lengths, NAMES, extra] as const,
  );
  await page.locator(".timeline").waitFor();
}

const calls = (page: Page, cmd: string) =>
  page.evaluate((cmd) => window.mock.calls.filter((c) => c.cmd === cmd).map((c) => c.args), cmd);

test("ten tracks scroll together with their heads, the ruler stays", async ({ page }) => {
  await openEditor(
    page,
    NAMES.map((_, i) => 600 + i * 30),
  );
  const lanes = page.locator(".lanes");
  const ruler = page.locator(".ruler");
  const rulerTop = (await ruler.boundingBox())!.y;
  await lanes.evaluate((el) => (el.scrollTop = 10_000));
  const leoHead = page.locator(".head", { hasText: "Leo" });
  await expect(leoHead).toBeInViewport();
  await expect(page.locator(".head", { hasText: "Lena" })).not.toBeInViewport();
  expect((await ruler.boundingBox())!.y).toBe(rulerTop);
  // Head and lane of the last track line up.
  const laneTop = await lanes.evaluate((el) => {
    const box = el.getBoundingClientRect();
    return box.top + 9 * 76 - el.scrollTop;
  });
  expect(Math.abs((await leoHead.boundingBox())!.y - laneTop)).toBeLessThan(1.5);
  // The wheel over the heads scrolls the lanes too.
  await lanes.evaluate((el) => (el.scrollTop = 0));
  await leoHead.evaluate(() => undefined);
  await page.locator(".heads").hover();
  await page.mouse.wheel(0, 300);
  await expect.poll(() => lanes.evaluate((el) => el.scrollTop)).toBeGreaterThan(0);
});

test("zoom buttons: in, out, show all, show the chosen clip", async ({ page }) => {
  await openEditor(page, [600, 600, 60]);
  const width = () => page.locator(".lanes > .content").evaluate((el) => el.scrollWidth);
  const fit = await width();
  const zoomIn = page.getByRole("button", { name: "Vergrößern" });
  const zoomOut = page.getByRole("button", { name: "Verkleinern" });
  const all = page.getByRole("button", { name: "Alles", exact: true });
  const chosen = page.getByRole("button", { name: "Auswahl", exact: true });
  await expect(zoomOut).toBeDisabled();
  await expect(all).toBeDisabled();
  await expect(chosen).toBeDisabled();
  await zoomIn.click();
  await expect.poll(width).toBeGreaterThan(fit * 1.3);
  await zoomOut.click();
  await expect.poll(width).toBe(fit);
  await zoomIn.click();
  await zoomIn.click();
  await all.click();
  await expect.poll(width).toBe(fit);
  // Choose Tom's one-minute clip (third lane, below its header) and show it.
  const box = (await page.locator(".lanes").boundingBox())!;
  await page.mouse.click(box.x + 20, box.y + 2 * 76 + 50);
  await expect(chosen).toBeEnabled();
  await chosen.click();
  // One minute fills the view: ten times the fit zoom of ten minutes, roughly.
  await expect.poll(width).toBeGreaterThan(fit * 6);
});

test("Ctrl+A marks everything, Escape and a click on empty space let go", async ({ page }) => {
  await openEditor(page, [600, 300, 300]);
  await page.keyboard.press("Control+a");
  await expect(page.locator(".lanes .selection")).toHaveCount(3);
  await expect(page.locator(".ruler .selection")).toHaveCount(1);
  await expect(page.getByRole("button", { name: "Entfernen" })).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator(".selection")).toHaveCount(0);
  // Through the context menu on empty space.
  const box = (await page.locator(".lanes").boundingBox())!;
  await page.mouse.click(box.x + box.width - 30, box.y + 76 + 40, { button: "right" });
  await page.getByRole("menuitem", { name: /Alles auswählen/ }).click();
  await expect(page.locator(".lanes .selection")).toHaveCount(3);
  await page.mouse.click(box.x + box.width - 30, box.y + 76 + 40);
  await expect(page.locator(".selection")).toHaveCount(0);
});

const problems: [Partial<EditSnapshot>, RegExp, "error" | "quiet"][] = [
  [
    { error: "unreadable", errorFile: "/x/Paul.flac" },
    /„Paul.flac“ lässt sich nicht lesen/,
    "error",
  ],
  [{ error: "noOutput" }, /keine Lautsprecher oder Kopfhörer/, "error"],
  [{ error: "playback" }, /Wiedergabe ließ sich nicht starten/, "error"],
  [{ error: "write" }, /anderen Ordner/, "error"],
  [{ error: "cancelled" }, /Export abgebrochen/, "quiet"],
  [{ error: "notSaved" }, /Schnitte konnten nicht gespeichert werden/, "error"],
];

for (const [state, text, tone] of problems) {
  test(`problem shown: ${state.error}`, async ({ page }) => {
    await openEditor(page, [300], state);
    const message = page.locator(".message", { hasText: text });
    await expect(message).toBeVisible();
    await expect(message).toHaveClass(new RegExp(tone));
  });
}

test("a missing file is named, keeps its cuts and can be looked for again", async ({ page }) => {
  await openEditor(page, [300], { missing: ["/home/flo/Musik/Talkloom/Runde/Paul.flac"] });
  const row = page.locator(".missing");
  await expect(row).toContainText("Paul.flac");
  await expect(row).toContainText("Deine Schnitte bleiben gespeichert");
  await page.evaluate(() => window.mock.on("edit_add", (args) => args.paths));
  await row.getByRole("button", { name: "Erneut prüfen" }).click();
  expect(await calls(page, "edit_add")).toEqual([
    { paths: ["/home/flo/Musik/Talkloom/Runde/Paul.flac"] },
  ]);
  await expect(page.getByText("„Paul.flac“ ist noch nicht wieder an seinem Platz.")).toBeVisible();
});
