import { test, expect, numericAttribute } from "./helpers";

/// The test helpers are gate machinery, so they get gates of their own.
///
/// `Number(getAttribute(...))` was reading a *missing* attribute as a
/// legitimate zero: `getAttribute` answers `null` for an absent attribute and
/// `Number(null)` is `0`, as is `Number("")`. Every count this project puts in
/// the DOM -- ammo, health, section index -- has zero as a real reachable
/// value, so "the HUD agrees with the engine" stayed true for a HUD that had
/// stopped publishing anything at the moment the magazine ran dry.
test.describe("numericAttribute", () => {
  const page_with = (html: string) => `data:text/html,${encodeURIComponent(html)}`;

  test("reads a present numeric attribute", async ({ page, browserErrors: _browserErrors }) => {
    await page.goto(page_with(`<div data-hud data-ammo="7"></div>`));
    expect(await numericAttribute(page, "[data-hud]", "data-ammo")).toBe(7);
  });

  test("reads a genuine zero as zero", async ({ page, browserErrors: _browserErrors }) => {
    await page.goto(page_with(`<div data-hud data-ammo="0"></div>`));
    expect(await numericAttribute(page, "[data-hud]", "data-ammo")).toBe(0);
  });

  test("refuses a missing attribute instead of answering zero", async ({
    page,
    browserErrors: _browserErrors,
  }) => {
    await page.goto(page_with(`<div data-hud></div>`));
    await expect(numericAttribute(page, "[data-hud]", "data-ammo")).rejects.toThrow(
      /has no data-ammo attribute/,
    );
  });

  test("refuses an empty attribute instead of answering zero", async ({
    page,
    browserErrors: _browserErrors,
  }) => {
    await page.goto(page_with(`<div data-hud data-ammo=""></div>`));
    await expect(numericAttribute(page, "[data-hud]", "data-ammo")).rejects.toThrow(
      /is "", not a number/,
    );
  });

  test("refuses a non-numeric attribute", async ({ page, browserErrors: _browserErrors }) => {
    await page.goto(page_with(`<div data-hud data-ammo="empty"></div>`));
    await expect(numericAttribute(page, "[data-hud]", "data-ammo")).rejects.toThrow(
      /not a number/,
    );
  });
});
