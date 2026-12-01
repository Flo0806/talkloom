import { expect, test } from "@playwright/test";
import { calls, start } from "./helpers";

test("load the model, add files, rename, transcribe, and start anew only when asked", async ({
  page,
}) => {
  await start(page, { modelReady: false });
  await page.getByRole("button", { name: /Transkribieren/ }).click();

  await expect(page.getByText("Einmalig: Sprachmodell laden")).toBeVisible();
  await expect(page.getByText(/874 MB/)).toBeVisible();
  await page.getByRole("button", { name: "Modell laden" }).click();
  await expect(page.getByText(/von 874 MB/)).toBeVisible();
  await expect(page.getByText("Einmalig: Sprachmodell laden")).toBeHidden({ timeout: 4000 });

  await page.evaluate(() => {
    window.mock.pick = ["/home/flo/Runde/1-lena.flac", "/home/flo/Runde/2-max.flac"];
  });
  await page.getByRole("button", { name: /Audiodateien hierher ziehen/ }).click();
  const names = page.getByRole("textbox", { name: "Name" });
  await expect(names).toHaveCount(2);

  await names.first().fill("Lena");
  await names.first().press("Enter");
  expect((await calls(page, "project_rename")).at(-1)).toEqual({ file: 1, speaker: "Lena" });

  await page.locator(".bar").getByRole("button", { name: "Transkribieren", exact: true }).click();
  await expect(page.getByText(/Transkribiere 1 von 2/)).toBeVisible();
  await expect(page.locator(".bar").getByText("Fertig")).toBeVisible({ timeout: 5000 });
  await expect(page.locator(".preview")).toContainText("Lena");
  await expect(page.getByRole("button", { name: "Öffnen" })).toBeVisible();

  // "Neues Transkript" asks first; saying no keeps everything.
  await page.evaluate(() => (window.mock.answer = false));
  await page.getByRole("button", { name: "Neues Transkript" }).click();
  const asked = await calls(page, "plugin:dialog|message");
  expect(String(asked.at(-1)?.message)).toContain("Dein Transkript bleibt gespeichert");
  await expect(names).toHaveCount(2);
  await page.evaluate(() => (window.mock.answer = true));
  await page.getByRole("button", { name: "Neues Transkript" }).click();
  await expect(page.getByRole("button", { name: /Audiodateien hierher ziehen/ })).toBeVisible();
});
