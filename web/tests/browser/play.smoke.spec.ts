// The deployed `/play/` page, driven in a real browser.
//
// Three claims, and each is worth a test because each has a plausible silent
// failure mode:
//
//   1. the game starts from content the site ships, with no upload and no
//      location dropdown — the page this profile replaced had both;
//   2. the recovered new-game flow decides where a campaign begins (l0s0),
//      not the page;
//   3. the in-game language row reaches the recovered text and the recovered
//      font, not just a label.
//
// The pixel evidence for (3) is `chrome_rgba()`, the CPU-rasterized 176x208
// chrome the overlay pass uploads. It is the same surface the native
// `locale_switch` gate asserts on, so a browser regression that native tests
// would miss still lands here.

import type { Page } from "@playwright/test";
import { expect, test } from "./helpers";

type Game = {
  locale(): string;
  locales_json(): string;
  set_locale(tag: string): void;
  chrome_rgba(): Uint8Array;
  chrome_screen(): string;
  chrome_key(code: string): string;
  font_atlas_png(index: number): Uint8Array;
  snapshot_json(): string;
};

const game = <T>(page: Page, read: (game: Game) => T): Promise<T> =>
  page.evaluate(
    (source) => {
      const handle = (window as unknown as Record<string, Game>).__stalkerPlayGame;
      if (!handle) throw new Error("the play test handle was not published");
      // eslint-disable-next-line no-new-func
      return new Function("game", `return (${source})(game);`)(handle);
    },
    read.toString(),
  );

async function openPlay(page: Page) {
  await page.goto("/play/?test=1", { waitUntil: "networkidle" });
  await page.locator("[data-play-start]").click();
  const canvas = page.locator("[data-play-canvas]");
  await expect(canvas).toHaveAttribute("data-render-ready", "true", { timeout: 60_000 });
  return canvas;
}

test("the game starts from bundled content, with no upload and no location list", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  await page.goto("/play/?test=1", { waitUntil: "networkidle" });

  // The negative half: whatever else the page grows, it must never ask a
  // visitor for a JAR again, and it must not offer to start the campaign
  // anywhere but where the recovered flow starts it.
  await expect(page.locator('input[type="file"][accept*="jar"]')).toHaveCount(0);
  await expect(page.locator("[data-play-jar]")).toHaveCount(0);
  await expect(page.locator("[data-play-level]")).toHaveCount(0);
  await expect(page.locator("select")).toHaveCount(0);

  // The positive half: the content is served by this site and the game runs.
  const manifest = await page.evaluate(async () => {
    const response = await fetch("/play/manifest.json");
    return response.ok ? await response.json() : null;
  });
  expect(manifest, "the play bundle manifest must ship with the site").not.toBeNull();
  expect(manifest.new_game_level).toBe("levels/l0");
  expect(manifest.locales.map((entry: { tag: string }) => entry.tag).sort()).toEqual([
    "cz",
    "en",
    "ru",
  ]);

  await page.locator("[data-play-start]").click();
  const canvas = page.locator("[data-play-canvas]");
  await expect(canvas).toHaveAttribute("data-render-ready", "true", { timeout: 60_000 });
  // The recovered boot lands on a real chrome screen rather than a blank one.
  const screen = await game(page, (handle) => handle.chrome_screen());
  expect(["sound_confirm", "main_menu"]).toContain(screen);
});

test("the recovered new-game flow starts the campaign in l0s0", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  await openPlay(page);
  // Past the recovered ENABLE_SOUND confirmation and into a new campaign.
  const level = await page.evaluate(async () => {
    const handle = (window as unknown as Record<string, Game>).__stalkerPlayGame;
    for (let step = 0; step < 24; step += 1) {
      if (handle.chrome_screen() === "narrative" || handle.chrome_screen() === "playing") break;
      if (handle.chrome_screen() === "main_menu") {
        // "New game" is the second row; walk to it and confirm.
        handle.chrome_key("ArrowRight");
      }
      handle.chrome_key("Enter");
      await new Promise((resolve) => requestAnimationFrame(resolve));
    }
    return JSON.parse(handle.snapshot_json()).level ?? null;
  });
  expect(level, "a fresh campaign opens in l0s0").toBe("levels/l0");
});

test("the language row reaches the recovered text and the recovered font", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  await openPlay(page);

  const locales = JSON.parse(await game(page, (handle) => handle.locales_json())) as Array<{
    tag: string;
    code: string;
  }>;
  expect(locales.map((locale) => locale.tag)).toEqual(["ru", "en", "cz"]);
  expect(await game(page, (handle) => handle.locale())).toBe("ru");

  // A frame of the recovered chrome, plus the atlas it was drawn with, per
  // language. Reading both catches the two independent halves of the swap.
  const sample = async (tag: string) =>
    page.evaluate(async (locale) => {
      const handle = (window as unknown as Record<string, Game>).__stalkerPlayGame;
      handle.set_locale(locale);
      // Two frames: the flow paints on the next one.
      await new Promise((resolve) => requestAnimationFrame(resolve));
      await new Promise((resolve) => requestAnimationFrame(resolve));
      const hash = (bytes: Uint8Array) => {
        let value = 2_166_136_261;
        for (const byte of bytes) {
          value ^= byte;
          value = Math.imul(value, 16_777_619);
        }
        return value >>> 0;
      };
      return {
        locale: handle.locale(),
        chrome: hash(handle.chrome_rgba()),
        atlas: hash(handle.font_atlas_png(0)),
        inked: handle.chrome_rgba().reduce((sum, byte, index) => (index % 4 === 3 && byte > 0 ? sum + 1 : sum), 0),
      };
    }, tag);

  const russian = await sample("ru");
  const english = await sample("en");
  const czech = await sample("cz");

  expect(russian.locale).toBe("ru");
  expect(english.locale).toBe("en");
  expect(czech.locale).toBe("cz");
  // The screen is not blank in any language: a swap that emptied the text
  // table would still "differ".
  for (const sampled of [russian, english, czech]) {
    expect(sampled.inked, `${sampled.locale} draws chrome`).toBeGreaterThan(1_000);
  }
  // Different recovered text in every language.
  expect(english.chrome).not.toBe(russian.chrome);
  expect(czech.chrome).not.toBe(russian.chrome);
  expect(czech.chrome).not.toBe(english.chrome);
  // The Russian and English builds ship a byte-identical atlas; Czech does
  // not, and the font has to travel with the text.
  expect(english.atlas).toBe(russian.atlas);
  expect(czech.atlas).not.toBe(russian.atlas);

  // Back where we started, and the page's own readout agrees.
  await sample("ru");
  await expect(page.locator("[data-play-locale]")).toHaveText("ru");
});
