import type { Page } from "@playwright/test";
import type { MockSetup } from "./mock/backend";

/** Opens the app with the fake backend; `setup` applies before the app loads. */
export async function start(page: Page, setup: MockSetup = {}) {
  await page.addInitScript((s) => (window.mockSetup = s), setup);
  await page.goto("/");
}

/** The arguments of every call of one command so far. */
export const calls = (page: Page, cmd: string) =>
  page.evaluate((cmd) => window.mock.calls.filter((c) => c.cmd === cmd).map((c) => c.args), cmd);

/** The engine commands of one type the UI sent. */
export const engineCommands = (page: Page, type: string) =>
  page.evaluate(
    (type) =>
      window.mock.calls
        .filter((c) => c.cmd === "engine_send")
        .map((c) => c.args.command as { type: string })
        .filter((c) => c.type === type),
    type,
  );
