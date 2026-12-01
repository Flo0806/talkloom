import { expect, test } from "@playwright/test";

test("home shows the three tasks and opens recording", async ({ page }) => {
  await page.goto("/");
  await expect(page.getByRole("heading", { name: "Was möchtest du tun?" })).toBeVisible();
  for (const task of ["Aufnehmen", "Schneiden", "Transkribieren"]) {
    await expect(page.getByRole("button", { name: new RegExp(task) })).toBeVisible();
  }
  await page.getByRole("button", { name: /Aufnehmen/ }).click();
  await expect(page.getByText("Discord")).toBeVisible();
});
