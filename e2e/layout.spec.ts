import { expect, test, type Page } from "@playwright/test";
import { start } from "./helpers";

/**
 * Every visible piece of text, with what is wrong with it: overlapping another piece of text, or
 * cut off by a box that hides overflow. Runs in the page.
 */
function textProblems(): string[] {
  const pieces: { text: string; rect: DOMRect; node: Text }[] = [];
  const walker = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  for (let node = walker.nextNode() as Text | null; node; node = walker.nextNode() as Text | null) {
    const text = node.data.trim();
    const parent = node.parentElement;
    if (!text || !parent || parent.closest("[aria-hidden='true'], script, style")) continue;
    const style = getComputedStyle(parent);
    if (style.visibility === "hidden" || style.display === "none") continue;
    let hidden = false;
    for (let el: Element | null = parent; el; el = el.parentElement) {
      if (Number(getComputedStyle(el).opacity) < 0.05) hidden = true;
    }
    if (hidden) continue;
    const range = document.createRange();
    range.selectNodeContents(node);
    for (const rect of range.getClientRects()) {
      if (rect.width > 0.5 && rect.height > 0.5) pieces.push({ text, rect, node });
    }
  }
  const problems: string[] = [];
  const inside = (a: DOMRect, b: DOMRect) =>
    a.left >= b.left - 1 &&
    a.right <= b.right + 1 &&
    a.top >= b.top - 1 &&
    a.bottom <= b.bottom + 1;
  for (const piece of pieces) {
    // Cut off by an ancestor that clips (scrolling areas excluded: their content is meant to scroll).
    for (let el = piece.node.parentElement; el; el = el.parentElement) {
      const style = getComputedStyle(el);
      const clips =
        /hidden|clip/.test(style.overflowX + style.overflowY) || style.textOverflow === "ellipsis";
      if (!clips) continue;
      if (/auto|scroll/.test(style.overflowX + style.overflowY)) break;
      const box = el.getBoundingClientRect();
      const truncated =
        el.scrollWidth > el.clientWidth + 1 || el.scrollHeight > el.clientHeight + 1;
      if (
        !inside(piece.rect, box) ||
        (truncated && el.contains(piece.node) && style.textOverflow === "ellipsis")
      ) {
        problems.push(`cut off: "${piece.text}" in ${el.className || el.tagName}`);
        break;
      }
    }
  }
  for (let i = 0; i < pieces.length; i++) {
    for (let j = i + 1; j < pieces.length; j++) {
      const [a, b] = [pieces[i]!, pieces[j]!];
      if (a.node === b.node) continue;
      const x = Math.min(a.rect.right, b.rect.right) - Math.max(a.rect.left, b.rect.left);
      const y = Math.min(a.rect.bottom, b.rect.bottom) - Math.max(a.rect.top, b.rect.top);
      if (x > 1 && y > 1) problems.push(`overlap: "${a.text}" and "${b.text}"`);
    }
  }
  return [...new Set(problems)];
}

type State = { name: string; open: (page: Page) => Promise<void> };

const goTo = (tile: RegExp) => async (page: Page) => {
  await page.getByRole("button", { name: tile }).click();
};

async function edit(page: Page) {
  await page.getByRole("button", { name: /Schneiden/ }).click();
  await page.evaluate(async () => {
    const names = ["Lena Wallinga", "Max", "Tom"];
    await window.mock.openEdit(names.map((n, i) => window.mock.track(i + 1, n, 1800 + i * 60)));
  });
  await page.locator(".timeline").waitFor();
}

const states: State[] = [
  { name: "home", open: async () => {} },
  {
    name: "record, two sources",
    open: async (page) => {
      await goTo(/Aufnehmen/)(page);
      await page.getByRole("button", { name: /Discord/ }).click();
      await page.getByRole("button", { name: /Firefox/ }).click();
    },
  },
  {
    name: "record, recording",
    open: async (page) => {
      await goTo(/Aufnehmen/)(page);
      await page.getByRole("button", { name: /Discord/ }).click();
      await page.getByRole("button", { name: "Aufnahme starten" }).click();
    },
  },
  {
    name: "record, saved",
    open: async (page) => {
      await goTo(/Aufnehmen/)(page);
      await page.getByRole("button", { name: /Discord/ }).click();
      await page.getByRole("button", { name: /Firefox/ }).click();
      await page.getByRole("button", { name: "Aufnahme starten" }).click();
      await page.getByRole("button", { name: "Aufnahme beenden" }).click();
      await page.getByText("Gespeichert").waitFor();
    },
  },
  {
    name: "transcribe, files",
    open: async (page) => {
      await goTo(/Transkribieren/)(page);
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
  },
  { name: "edit, idle", open: edit },
  {
    name: "edit, marked",
    open: async (page) => {
      await edit(page);
      await page.keyboard.press("Control+a");
    },
  },
  {
    name: "edit, clip chosen",
    open: async (page) => {
      await edit(page);
      const box = (await page.locator(".lanes").boundingBox())!;
      await page.mouse.click(box.x + 60, box.y + 50);
    },
  },
  {
    name: "edit, exporting",
    open: async (page) => {
      await edit(page);
      await page.evaluate(async () => {
        await window.mock.openEdit(window.mock.edit!.tracks, { job: "export", jobFraction: 0.42 });
      });
    },
  },
  {
    name: "edit, problem",
    open: async (page) => {
      await edit(page);
      await page.evaluate(async () => {
        await window.mock.openEdit(window.mock.edit!.tracks, {
          error: "unreadable",
          errorFile: "/r/1-wallinga.flac",
        });
      });
    },
  },
];

for (const width of [760, 1040, 1600]) {
  for (const scheme of ["light", "dark"] as const) {
    test(`no text overlaps or is cut off at ${width} px, ${scheme}`, async ({ page }) => {
      await page.emulateMedia({ colorScheme: scheme, reducedMotion: "reduce" });
      await page.setViewportSize({ width, height: 720 });
      const found: string[] = [];
      for (const state of states) {
        await start(page);
        await state.open(page);
        await page.waitForTimeout(450);
        for (const problem of await page.evaluate(textProblems))
          found.push(`${state.name}: ${problem}`);
      }
      expect(found).toEqual([]);
    });
  }
}
