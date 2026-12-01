import { expect, test, type Page } from "@playwright/test";
import { start } from "./helpers";

// Pixel baselines of the four screens; a change shows up as a diff image to look at.
// Update after an intended change: pnpm exec playwright test e2e/visual.spec.ts --update-snapshots
const screens: [string, (page: Page) => Promise<void>][] = [
  ["home", async () => {}],
  [
    "record",
    async (page) => {
      await page.getByRole("button", { name: /Aufnehmen/ }).click();
      await page.getByRole("button", { name: /Discord/ }).click();
      await page.getByRole("button", { name: /Firefox/ }).click();
    },
  ],
  [
    "transcribe",
    async (page) => {
      await page.getByRole("button", { name: /Transkribieren/ }).click();
      await page.evaluate(() => {
        window.mock.pick = [
          "/home/flo/Musik/Runde 12/1-wallinga.flac",
          "/home/flo/Musik/Runde 12/2-kithalyn.flac",
          "/home/flo/Musik/Runde 12/5-flo_0806.flac",
        ];
      });
      await page.getByRole("button", { name: /Audiodateien hierher ziehen/ }).click();
      await page.getByRole("textbox", { name: "Name" }).first().waitFor();
    },
  ],
  [
    "edit",
    async (page) => {
      await page.getByRole("button", { name: /Schneiden/ }).click();
      await page.evaluate(async () => {
        const tracks = ["Lena", "Max", "Tom"].map((n, i) =>
          window.mock.track(i + 1, n, 600 + i * 90),
        );
        await window.mock.openEdit(tracks);
      });
      await page.locator(".timeline").waitFor();
      await page.keyboard.press("Control+a");
    },
  ],
];

for (const scheme of ["light", "dark"] as const) {
  for (const [name, open] of screens) {
    test(`${name}, ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
      await start(page);
      await open(page);
      await page.waitForTimeout(450);
      await expect(page).toHaveScreenshot(`${name}-${scheme}.png`, {
        animations: "disabled",
        maxDiffPixelRatio: 0.002,
      });
    });
  }
}
