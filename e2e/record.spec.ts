import { expect, test } from "@playwright/test";
import { calls, engineCommands, start } from "./helpers";

test("record two sources, stop, and hand the tracks to transcription", async ({ page }) => {
  await start(page);
  await page.getByRole("button", { name: /Aufnehmen/ }).click();
  const record = page.getByRole("button", { name: "Aufnahme starten" });
  await expect(record).toBeDisabled();

  await page.getByRole("button", { name: /Discord/ }).click();
  await page.getByRole("button", { name: /Firefox/ }).click();
  await expect(page.getByRole("button", { name: /Discord/ })).toHaveAttribute(
    "aria-pressed",
    "true",
  );
  // With two sources the way of saving can be chosen; "Beides" is the default.
  await expect(page.getByRole("radio", { name: "Beides" })).toHaveAttribute("aria-checked", "true");

  await record.click();
  await expect(page.locator(".status .time")).toHaveText(/0:0[1-9]/, { timeout: 4000 });
  const [started] = await engineCommands(page, "startRecording");
  expect(started).toEqual({ type: "startRecording", sources: ["1", "2"], mode: "both" });
  // Sources cannot be changed while recording.
  await expect(page.getByRole("button", { name: /Discord/ })).toBeDisabled();

  await page.getByRole("button", { name: "Aufnahme beenden" }).click();
  await expect(page.getByText("Gespeichert")).toBeVisible();
  await expect(page.locator(".saved-files")).toContainText("Mix.flac");

  await page.getByRole("button", { name: "Transkribieren", exact: true }).click();
  await expect(page.getByRole("heading", { name: "Transkribieren" })).toBeVisible();
  // One file per person: the mix stays out.
  const added = await calls(page, "project_add");
  expect(added.at(-1)?.paths).toEqual([
    "/home/flo/Musik/Talkloom/2026-12-01 18-40-00/Discord.flac",
    "/home/flo/Musik/Talkloom/2026-12-01 18-40-00/Firefox - Lofi Girl - beats to relax/study to.flac",
  ]);
  await expect(page.getByRole("textbox", { name: "Name" })).toHaveCount(2);
});
