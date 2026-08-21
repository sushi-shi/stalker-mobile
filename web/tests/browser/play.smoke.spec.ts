// The deployed `/play/` page, driven in a real browser.
//
// Four claims, and each is worth a test because each has a plausible silent
// failure mode:
//
//   1. the game starts from content the site ships, with no upload and no
//      location dropdown — the page this profile replaced had both;
//   2. the recovered new-game flow decides where a campaign begins (l0s0),
//      not the page;
//   3. the in-game language row reaches the recovered text and the recovered
//      font, not just a label, in every language it offers;
//   4. travelling to another *level* puts that level on the canvas. The
//      engine changes level inside its own advance, so the page can only
//      learn about it by being told; a page that is not told keeps drawing
//      the level it uploaded, and because every level numbers its sections
//      from zero the result looks like a plausible room rather than an
//      error.
//
// The pixel evidence for (3) is `chrome_rgba()`, the CPU-rasterized 176x208
// chrome the overlay pass uploads. It is the same surface the native
// `locale_switch` gate asserts on, so a browser regression that native tests
// would miss still lands here. The evidence for (4) is the live viewer's own
// count of the primitives it issues draws for, pinned to the same two
// numbers as the native `level_arrival` gate.

import type { Page } from "@playwright/test";
import { expect, test } from "./helpers";

type Game = {
  locale(): string;
  locales_json(): string;
  default_locale(): string;
  set_locale(tag: string): void;
  chrome_rgba(): Uint8Array;
  chrome_screen(): string;
  chrome_key(code: string): string;
  font_atlas_png(index: number): Uint8Array;
  snapshot_json(): string;
  give_item(rawItemId: number): void;
  resident_level(): string;
  pending_level_reload(): string;
  render_bundle_json(): string;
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
  const canvas = page.locator("[data-play-canvas]");
  await expect(canvas).toHaveAttribute("data-render-ready", "true", { timeout: 60_000 });
  return canvas;
}

test("the fullscreen setting requests fullscreen on the game frame", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  await page.addInitScript(() => {
    HTMLElement.prototype.requestFullscreen = function requestFullscreen() {
      (window as unknown as Record<string, string>).__stalkerFullscreenTarget = this.className;
      return Promise.resolve();
    };
  });
  await openPlay(page);
  if ((await game(page, (game) => game.chrome_screen())) === "sound_confirm") {
    await page.keyboard.press("KeyE");
  }
  await expect.poll(() => game(page, (game) => game.chrome_screen())).toBe("main_menu");
  await page.keyboard.press("ArrowRight");
  await page.keyboard.press("Enter");
  await expect.poll(() => game(page, (game) => game.chrome_screen())).toBe("settings");
  // Fullscreen is the first row in both settings contexts.
  await page.keyboard.press("Enter");
  expect(
    await page.evaluate(
      () => (window as unknown as Record<string, string>).__stalkerFullscreenTarget,
    ),
  ).toBe("play-frame");
  await expect(page.locator("[data-play-status]")).toBeHidden();
});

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
  await expect(page.locator(".site-footer")).toHaveCount(0);

  // The positive half: the content is served by this site and the game runs.
  const manifest = await page.evaluate(async () => {
    const response = await fetch("/play/manifest.json");
    return response.ok ? await response.json() : null;
  });
  expect(manifest, "the play content manifest must ship with the site").not.toBeNull();
  expect(manifest.new_game_level).toBe("levels/l0");
  // The content is an unpacked tree of loose files, not an archive under
  // another name, and the languages are part of that tree rather than a list
  // in the engine. So this checks the shape rather than the names: more than
  // one language, each naming its own pack, each pack among the members.
  const paths: string[] = manifest.members.map((entry: { path: string }) => entry.path);
  expect(paths).toContain("d");
  expect(paths.some((path) => path.endsWith(".zip") || path.endsWith(".jar"))).toBe(false);
  expect(manifest.languages.length).toBeGreaterThan(1);
  for (const language of manifest.languages) {
    expect(paths, `${language.tag} pack`).toContain(language.pack);
    expect(paths, `${language.tag} manifest`).toContain(
      `languages/${language.tag}/language.toml`,
    );
  }

  const canvas = page.locator("[data-play-canvas]");
  await expect(canvas).toHaveAttribute("data-render-ready", "true", { timeout: 60_000 });
  // The recovered boot lands on a real chrome screen rather than a blank one.
  const screen = await game(page, (handle) => handle.chrome_screen());
  expect(["sound_confirm", "main_menu"]).toContain(screen);
});

test("the packaged game draws the Sony character artwork on the M3G level", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  const canvas = await openPlay(page);
  const models = await game(page, (handle) =>
    JSON.parse(handle.render_bundle_json()).assets
      .map((asset: { model: string }) => asset.model)
      .filter((model: string) => model.startsWith("ported/sony-k750/")),
  );
  expect(models).toContain("ported/sony-k750/pers_bandit.mbac");
  expect(models).toContain("ported/sony-k750/weap_AK74.mbac");
  // l0 only references the AK through its resident enemies. The player's
  // three possible third-person weapons are selected on movement sections,
  // but all of them must still be present in the deployable play tree.
  const manifest = await page.evaluate(async () =>
    (await fetch("/play/manifest.json")).json() as Promise<{
      members: Array<{ path: string }>;
    }>,
  );
  const memberPaths = manifest.members.map((member) => member.path);
  expect(memberPaths).toContain("ported/sony-k750/weap_AK74.mbac");
  expect(memberPaths).toContain("ported/sony-k750/weap_groza.mbac");
  expect(memberPaths).toContain("ported/sony-k750/weap_l85.mbac");
  await page.evaluate(async () => {
    const game = (window as unknown as Record<string, Game>).__stalkerPlayGame;
    for (let step = 0; step < 24; step += 1) {
      if (game.chrome_screen() === "playing") break;
      if (game.chrome_screen() === "sound_confirm" || game.chrome_screen() === "narrative") {
        game.chrome_key("F2");
      } else {
        game.chrome_key("Enter");
      }
      await new Promise((resolve) => requestAnimationFrame(resolve));
    }
    const viewer = (window as typeof window & { __stalkerPlayViewer?: any })
      .__stalkerPlayViewer;
    viewer.set_animation_playing(false);
    viewer.set_animation_time_ms(0);
  });
  await expect.poll(() => game(page, (handle) => handle.chrome_screen())).toBe("playing");
  expect(
    await page.evaluate(() =>
      (window as typeof window & { __stalkerPlayViewer?: { show_back_faces(): boolean } })
        .__stalkerPlayViewer?.show_back_faces(),
    ),
    "live play follows JSR-184 CULL_BACK rather than museum inspection mode",
  ).toBe(false);
  await expect(canvas).toHaveScreenshot("play-l0-sony-characters.png");
});

test("the recovered new-game flow starts the campaign in l0s0", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  await openPlay(page);
  // Past the recovered ENABLE_SOUND confirmation and into a new campaign.
  const result = await page.evaluate(async () => {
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
    const snapshot = JSON.parse(handle.snapshot_json());
    const gameplay = snapshot.gameplay;
    const section = gameplay.current_section as number;
    const bodyIndex = (gameplay.interactive_trigger_codes[section] as number[]).indexOf(101);
    return {
      level: snapshot.level ?? null,
      bodyIndex,
      minimumPitch: gameplay.interactives.min_pitch_degrees[bodyIndex] as number,
      maximumPitch: gameplay.interactives.max_pitch_degrees[bodyIndex] as number,
    };
  });
  expect(result.level, "a fresh campaign opens in l0s0").toBe("levels/l0");
  expect(result.bodyIndex, "the opening searchable body is present").toBeGreaterThanOrEqual(0);
  expect(
    result.maximumPitch,
    "New Game retains the resident model target instead of restoring the upright placement box",
  ).toBeLessThan(-5);
  expect(result.minimumPitch).toBeLessThan(result.maximumPitch);
});

test("Play more games opens the modern site in a new tab", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  await page.addInitScript(() => {
    // Sound off skips the recovered boot confirmation so the test starts on
    // the menu. Keep vibration enabled and leave locale at the content-owned
    // default, exercising compatibility with a legacy two-bit record.
    localStorage.setItem("stalker-play-settings", "01");
    window.open = ((url?: string | URL, target?: string, features?: string) => {
      (window as unknown as Record<string, unknown>).__stalkerOpenedUrl = {
        url: String(url),
        target,
        features,
      };
      return null;
    }) as typeof window.open;
  });
  await openPlay(page);
  await expect.poll(() => game(page, (handle) => handle.chrome_screen())).toBe("main_menu");

  // New Game is index 1 and Play more games is index 5. Advance the shared
  // chrome directly and give every recovered 20-pixel slide enough actual
  // paints to settle; wall-clock sleeps are not a paint guarantee in a
  // throttled headless browser. Confirm once directly to pin the WASM action,
  // then again through the real key listener to exercise the page host.
  const action = await page.evaluate(async () => {
    const handle = (window as unknown as Record<string, Game>).__stalkerPlayGame;
    for (let move = 0; move < 4; move += 1) {
      handle.chrome_key("ArrowRight");
      for (let frame = 0; frame < 12; frame += 1) {
        await new Promise((resolve) => requestAnimationFrame(resolve));
      }
    }
    return JSON.parse(handle.chrome_key("Enter")).action as string;
  });
  expect(action).toBe("open_url:https://www.stalker2.com/");
  await page.keyboard.press("Enter");

  await expect
    .poll(() =>
      page.evaluate(
        () =>
          (window as unknown as Record<string, { url: string; target: string; features: string }>)
            .__stalkerOpenedUrl,
      ),
    )
    .toEqual({
      url: "https://www.stalker2.com/",
      target: "_blank",
      features: "noopener,noreferrer",
    });
});

test("the language row reaches every language the tree ships", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  await openPlay(page);

  // The offer comes from the shipped content tree, so this test names no
  // language either. It reads what the engine discovered and holds it to the
  // rules that must be true of any tree: more than one language, provenance on
  // each, and pixels that actually change.
  const locales = JSON.parse(await game(page, (handle) => handle.locales_json())) as Array<{
    tag: string;
    code: string;
    source_archive: string;
    recovered: boolean;
    reviewed: boolean;
  }>;
  expect(locales.length).toBeGreaterThan(1);
  for (const locale of locales) {
    expect(locale.code, `${locale.tag} code`).toMatch(/^[a-z]{2}$/);
    expect(locale.source_archive, `${locale.tag} provenance`).not.toBe("");
    if (locale.recovered) {
      expect(locale.reviewed, `${locale.tag} carries a build's own words`).toBe(true);
    }
  }
  // Offered is not reviewed: the tree ships translations that no native
  // speaker has signed off, and they are selectable all the same.
  const drafts = locales.filter((locale) => !locale.reviewed);
  expect(drafts.length, "the tree ships an unreviewed translation").toBeGreaterThan(0);
  for (const draft of drafts) {
    expect(draft.recovered).toBe(false);
  }

  // A fresh profile opens in the language the tree calls the default, over
  // that language's pixels: the readout is the flow's answer and the atlas is
  // the pack's, so a default that moved only one of them would show here.
  const manifest = await page.evaluate(async () => {
    const response = await fetch("/play/manifest.json");
    return await response.json();
  });
  const declared = manifest.languages.find((entry: { default: boolean }) => entry.default);
  expect(declared, "the tree names the language a fresh profile opens in").toBeTruthy();
  const fresh = await game(page, (handle) => handle.default_locale());
  expect(fresh).toBe(declared.tag);
  expect(await game(page, (handle) => handle.locale())).toBe(fresh);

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

  const sampled = new Map<string, Awaited<ReturnType<typeof sample>>>();
  for (const locale of locales) {
    const frame = await sample(locale.tag);
    expect(frame.locale, `${locale.tag} loads`).toBe(locale.tag);
    // The screen is not blank in any language: a swap that emptied the text
    // table would still "differ".
    expect(frame.inked, `${locale.tag} draws chrome`).toBeGreaterThan(1_000);
    sampled.set(locale.tag, frame);
  }
  // Every language draws a different screen. A selector that recorded a choice
  // and painted the same pixels is exactly the defect this file exists for.
  const screens = new Set([...sampled.values()].map((frame) => frame.chrome));
  expect(screens.size, "every language draws its own text").toBe(locales.length);
  // The font travels with the text: at least two atlases among them, and no
  // cut face is byte-identical to a recovered one.
  const atlases = new Set([...sampled.values()].map((frame) => frame.atlas));
  expect(atlases.size, "the font travels with the text").toBeGreaterThan(1);
  const recoveredAtlases = new Set(
    locales.filter((locale) => locale.recovered).map((locale) => sampled.get(locale.tag)!.atlas),
  );
  for (const draft of locales.filter((locale) => !locale.recovered)) {
    expect(
      recoveredAtlases.has(sampled.get(draft.tag)!.atlas),
      `${draft.tag} is drawn by a face cut for it, not by a recovered one`,
    ).toBe(false);
  }

  // Back where we started, and the page's nonvisual state carrier agrees.
  // The visible language metadata row was intentionally removed; the canvas
  // remains the authoritative user-facing chrome.
  await sample(fresh);
  await expect(page.locator("[data-play-hud]")).toHaveAttribute("data-locale", fresh);
});

// Primitives the section-scoped pass issues draws for, measured from the N70
// content by the native `level_arrival` gate. Two levels, two counts: this is
// what makes "which level is on the canvas" an observation rather than an
// assumption.
// Each M3G section includes one resident blood-marker primitive, hidden until
// a hit. The viewer reports resident slots rather than only visible draws.
const L0S0_PRIMITIVES = 16;
const L1S0_PRIMITIVES = 28;

test("travelling to l1 puts l1s0 on the canvas, not l0s0", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  // The recovered journey rides a wall clock, and a failing run has to wait
  // it out before it can report what was drawn instead.
  test.setTimeout(120_000);
  const canvas = await openPlay(page);

  // Into a fresh campaign, exactly as the new-game test does.
  await page.evaluate(async () => {
    const handle = (window as unknown as Record<string, Game>).__stalkerPlayGame;
    for (let step = 0; step < 24; step += 1) {
      const screen = handle.chrome_screen();
      if (screen === "playing") break;
      if (screen === "sound_confirm" || screen === "narrative") {
        // The right soft key answers the recovered ENABLE_SOUND question
        // and skips the opening narrative.
        handle.chrome_key("F2");
      } else {
        // The recovered main menu opens on "New game" (row 1; navigation
        // never reaches the "Continue" row above it), so confirm in place.
        handle.chrome_key("Enter");
      }
      await new Promise((resolve) => requestAnimationFrame(resolve));
    }
  });
  expect(await game(page, (handle) => handle.chrome_screen())).toBe("playing");
  expect(JSON.parse(await game(page, (handle) => handle.snapshot_json())).level).toBe("levels/l0");
  await expect(canvas).toHaveAttribute("data-resident-level", "levels/l0");
  const playBox = await canvas.boundingBox();
  if (!playBox) throw new Error("play canvas has no layout box");
  await page.mouse.click(playBox.x + playBox.width / 2, playBox.y + playBox.height / 2, {
    button: "left",
  });
  await expect
    .poll(() => page.evaluate(() => document.pointerLockElement?.tagName ?? null))
    .toBe("CANVAS");

  const drawnPrimitives = () =>
    page.evaluate(() => {
      const viewer = (window as typeof window & { __stalkerPlayViewer?: any }).__stalkerPlayViewer;
      if (!viewer) throw new Error("the play viewer handle was not published");
      return viewer.level_section_primitive_count() as number;
    });
  expect(await drawnPrimitives(), "a fresh campaign draws l0s0").toBe(L0S0_PRIMITIVES);

  // The recovered route to another level: the map unlock (item 100), the
  // right soft key's map arm, LEFT onto the repeatable stalker camp, and
  // confirm. Then ride the recovered wall-clock journey to arrival.
  await page.evaluate(async () => {
    const handle = (window as unknown as Record<string, Game>).__stalkerPlayGame;
    handle.give_item(100);
    await new Promise((resolve) => requestAnimationFrame(resolve));
    handle.chrome_key("KeyE");
    await new Promise((resolve) => requestAnimationFrame(resolve));
    handle.chrome_key("ArrowLeft");
    await new Promise((resolve) => requestAnimationFrame(resolve));
    handle.chrome_key("Enter");
  });
  await expect
    .poll(
      async () => JSON.parse(await game(page, (handle) => handle.snapshot_json())).level,
      { timeout: 60_000, message: "the recovered journey should arrive in l1" },
    )
    .toBe("levels/l1");

  // The claim, stated as what the canvas draws: standing in l1s0 the
  // section-scoped pass must issue l1s0's draws. Pre-fix it kept issuing
  // l0s0's while the camera and the enemies were l1's.
  await expect
    .poll(drawnPrimitives, {
      timeout: 20_000,
      message: `standing in l1s0 the canvas must draw l1s0's ${L1S0_PRIMITIVES} primitives, not l0s0's ${L0S0_PRIMITIVES}`,
    })
    .toBe(L1S0_PRIMITIVES);
  await expect(canvas).toHaveAttribute("data-resident-level", "levels/l1");
  expect(
    await page.evaluate(() => document.pointerLockElement?.matches("[data-play-canvas]") ?? false),
    "replacing the resident WebGPU surface must transfer pointer lock to its new canvas",
  ).toBe(true);
  expect(await game(page, (handle) => handle.pending_level_reload())).toBe("");
  expect(await game(page, (handle) => handle.resident_level())).toBe("levels/l1");

  // And the canvas is live over the new geometry: the engine withholds
  // frames while the two disagree, so a moving world clock after the reload
  // is proof the disagreement is closed.
  const clockAt = async () =>
    JSON.parse(await game(page, (handle) => handle.snapshot_json())).gameplay
      ?.simulation_time_millis ?? 0;
  const before = await clockAt();
  await expect.poll(clockAt, { timeout: 15_000, message: "the world clock resumes" }).toBeGreaterThan(before);
});

// The aim rate comes from the recovered steps, but modern play integrates it
// continuously instead of exposing the handset's paint cadence as jumps.
//
// The original steps the aim once per painted device frame, so this page used
// to add a whole 2/8-degree step per `requestAnimationFrame` — four to six
// times the rate the handset turned at, and a rate that changed with the
// monitor. The engine now owns the model and the page reports only key
// edges, which is exactly the property this measures: a quarter second of a
// held ArrowLeft may not turn further than the recovered paint frames inside
// that quarter second allow. The pre-fix page pinned the aim against the
// viewpoint's yaw bound in that time, so the bound below separates the two.
test("a held turn key moves smoothly at the recovered-derived rate", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  await openPlay(page);

  // Into the recovered PLAYING mode through the real chrome flow, then a few
  // settled frames so the section's own camera work is finished and the
  // baseline yaw is the one a player would be turning from.
  await page.evaluate(async () => {
    const handle = (window as unknown as Record<string, Game>).__stalkerPlayGame;
    const seen: string[] = [];
    for (let step = 0; step < 60; step += 1) {
      const screen = handle.chrome_screen();
      seen.push(screen);
      if (screen === "playing") {
        for (let settle = 0; settle < 10; settle += 1) {
          await new Promise((resolve) => requestAnimationFrame(resolve));
        }
        return;
      }
      // The boot ENABLE_SOUND confirm and the narrative are soft-key
      // screens; a fresh profile has no Continue row, so the main menu's
      // first row is already "New game". Anything else is backed out of.
      if (screen === "sound_confirm" || screen === "narrative") handle.chrome_key("KeyE");
      else if (screen === "main_menu") handle.chrome_key("Enter");
      else handle.chrome_key("Escape");
      await new Promise((resolve) => requestAnimationFrame(resolve));
    }
    throw new Error(`the recovered flow never reached PLAYING: ${seen.join(",")}`);
  });

  const read = () =>
    page.evaluate(() => {
      const handle = (window as unknown as Record<string, Game>).__stalkerPlayGame;
      const snapshot = JSON.parse(handle.snapshot_json());
      return {
        now: snapshot.now_milliseconds as number,
        yaw: snapshot.gameplay.aim.yaw_degrees as number,
        snapping: snapshot.gameplay.aim.snap_active as boolean,
      };
    });

  // Count the page's own animation frames across the hold. They are what the
  // pre-fix model stepped on, so they also decide whether this browser can
  // tell the two models apart at all.
  await page.evaluate(() => {
    const window_ = window as unknown as Record<string, unknown>;
    window_.__aimFrames = 0;
    window_.__aimCounting = true;
    const tick = () => {
      (window_.__aimFrames as number) += 1;
      if (window_.__aimCounting) requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  });

  const before = await read();
  expect(before.snapping, "the aim snap would drive the yaw itself").toBe(false);

  // Long enough to cross the recovered 200 ms acceleration threshold, so the
  // measurement covers the fast arm the complaint was about.
  const window_millis = 400;
  await page.keyboard.down("ArrowLeft");
  const smoothSamples = await page.evaluate(async () => {
    const handle = (window as unknown as Record<string, Game>).__stalkerPlayGame;
    const samples: number[] = [];
    for (let frame = 0; frame < 10; frame += 1) {
      await new Promise((resolve) => requestAnimationFrame(resolve));
      samples.push(JSON.parse(handle.snapshot_json()).gameplay.aim.yaw_degrees as number);
    }
    return samples;
  });
  const distinctSamples = new Set(smoothSamples.map((yaw) => yaw.toFixed(3))).size;
  expect(
    distinctSamples,
    `held aim exposed only ${distinctSamples} positions across ${smoothSamples.length} browser frames: ${smoothSamples.join(", ")}`,
  ).toBeGreaterThanOrEqual(7);
  await page.waitForFunction(
    ([start, span]) => {
      const handle = (window as unknown as Record<string, { snapshot_json(): string }>)
        .__stalkerPlayGame;
      return JSON.parse(handle.snapshot_json()).now_milliseconds - start >= span;
    },
    [before.now, window_millis] as [number, number],
    { timeout: 15_000 },
  );
  await page.keyboard.up("ArrowLeft");
  const after = await read();
  const frames = await page.evaluate(() => {
    const window_ = window as unknown as Record<string, unknown>;
    window_.__aimCounting = false;
    return window_.__aimFrames as number;
  });

  expect(after.snapping, "the aim snap would drive the yaw itself").toBe(false);

  const elapsed = after.now - before.now;
  const turned = after.yaw - before.yaw;
  // The measurement is only meaningful if the browser kept up: a stalled tab
  // would widen the allowance until it stopped separating the two models.
  expect(elapsed, "the hold window must stay close to its nominal length").toBeLessThan(
    window_millis + 250,
  );
  expect(turned, "a held key must turn").toBeGreaterThan(0);
  // And the run has to have been able to fail: a browser painting no faster
  // than the recovered cadence would satisfy the allowance under the pre-fix
  // per-animation-frame model too, and would prove nothing.
  expect(
    frames * 100,
    `this browser painted ${frames} frames in ${elapsed} ms, too few to separate the display rate from the recovered one`,
  ).toBeGreaterThan(elapsed * 2);
  // At most one 8-degree step per recovered 100 ms paint frame, plus the
  // partial frame the hold started inside.
  const allowance = 8 * (Math.floor(elapsed / 100) + 1);
  expect(
    turned,
    `${elapsed} ms of held ArrowLeft turned ${turned} degrees over ${frames} animation frames; the recovered rate allows at most ${allowance}`,
  ).toBeLessThanOrEqual(allowance);
});

test("mouse buttons and wheel route through the recovered game controls", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  const canvas = await openPlay(page);
  await page.evaluate(async () => {
    const handle = (window as unknown as Record<string, Game>).__stalkerPlayGame;
    for (let step = 0; step < 60 && handle.chrome_screen() !== "playing"; step += 1) {
      const screen = handle.chrome_screen();
      if (screen === "sound_confirm" || screen === "narrative") handle.chrome_key("KeyE");
      else if (screen === "main_menu") handle.chrome_key("Enter");
      else handle.chrome_key("Escape");
      await new Promise((resolve) => requestAnimationFrame(resolve));
    }
  });
  expect(await game(page, (handle) => handle.chrome_screen())).toBe("playing");

  const box = await canvas.boundingBox();
  if (!box) throw new Error("play canvas has no layout box");
  const center = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  const player = async () =>
    JSON.parse(await game(page, (handle) => handle.snapshot_json())).gameplay.player;
  await expect
    .poll(async () => {
      const state = await player();
      return state.current_weapon_slot === 0
        && !state.switch_animation_active
        && !state.reload_animation_active;
    })
    .toBe(true);
  await page.mouse.click(center.x, center.y, { button: "left" });
  await expect
    .poll(() => page.evaluate(() => document.pointerLockElement?.tagName ?? null))
    .toBe("CANVAS");
  await canvas.dispatchEvent("pointermove", { movementX: -500, movementY: 0 });
  await expect
    .poll(async () => {
      const gameplay = JSON.parse(
        await game(page, (handle) => handle.snapshot_json()),
      ).gameplay;
      return !gameplay.connections.inside_aim.some((inside: boolean) => inside)
        && !gameplay.interactives.inside_aim.some((inside: boolean) => inside);
    })
    .toBe(true);
  const ammoBefore = (await player()).weapon_ammo_by_slot[0] as number;
  await canvas.dispatchEvent("pointerdown", { button: 0 });
  await expect.poll(async () => (await player()).weapon_ammo_by_slot[0]).toBe(ammoBefore - 1);
  expect(JSON.parse(await game(page, (handle) => handle.snapshot_json())).gameplay.mode).toBe(
    "playing",
  );

  const contextMenuAllowed = await canvas.evaluate((element) =>
    element.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true })),
  );
  expect(contextMenuAllowed).toBe(false);
  await page.evaluate(async () => {
    const handle = (window as unknown as Record<string, Game>).__stalkerPlayGame;
    handle.give_item(100);
    await new Promise((resolve) => requestAnimationFrame(resolve));
  });
  await canvas.dispatchEvent("pointerdown", { button: 2 });
  await expect
    .poll(
      async () => JSON.parse(await game(page, (handle) => handle.snapshot_json())).gameplay.mode,
    )
    .toBe("world_map");
  await canvas.dispatchEvent("pointerdown", { button: 2 });
  await expect
    .poll(
      async () => JSON.parse(await game(page, (handle) => handle.snapshot_json())).gameplay.mode,
    )
    .toBe("playing");

  await canvas.dispatchEvent("pointerdown", { button: 1 });
  await expect.poll(async () => game(page, (handle) => handle.chrome_screen())).toBe("list");
  const menuBefore = await game(page, (handle) => Array.from(handle.chrome_rgba()));
  await canvas.dispatchEvent("wheel", { deltaY: 100 });
  await expect
    .poll(async () => {
      const current = await game(page, (handle) => Array.from(handle.chrome_rgba()));
      return current.some((value, index) => value !== menuBefore[index]);
    })
    .toBe(true);
});
