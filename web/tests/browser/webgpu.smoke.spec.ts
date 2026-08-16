import { test, expect, openViewer, openLevel, setPose, levelCameraState } from "./helpers";
import { existsSync, writeFileSync } from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";

const woodReel = "1175ae798b6fe8de2c96bce1e2f348ff20491d9930f6c140bebf0c9dc00be854";
const woodTable = "26fc4d5e072553ca432a8a98e6edefd715888018e8283f8bbbb965aad65a6007";
const twoRoomLevel = "b0ad2a3f56dc9c62d8491716822784e10b1f80181473b3b7e3a5100915fdf7b3";

// Real-readback capture analysis shared by the scope tests: the most frequent
// color is treated as the background, everything else as foreground.
const captureViewer = (page: Page, handle: string, width: number, height: number) =>
  page.evaluate(async (options) => {
    const viewer = (window as unknown as Record<string, any>)[options.handle];
    if (!viewer) throw new Error(`${options.handle} was not published`);
    const rgba: Uint8Array = await viewer.capture_thumbnail_rgba(options.width, options.height);
    const histogram = new Map<number, number>();
    let opaque = 0;
    for (let index = 0; index < rgba.length; index += 4) {
      const color = (rgba[index] << 16) | (rgba[index + 1] << 8) | rgba[index + 2];
      histogram.set(color, (histogram.get(color) ?? 0) + 1);
      if (rgba[index + 3] === 255) opaque += 1;
    }
    let backgroundColor = 0;
    let backgroundCount = 0;
    for (const [color, count] of histogram) {
      if (count > backgroundCount) {
        backgroundColor = color;
        backgroundCount = count;
      }
    }
    const canvas = document.createElement("canvas");
    canvas.width = options.width;
    canvas.height = options.height;
    const context = canvas.getContext("2d")!;
    context.putImageData(new ImageData(new Uint8ClampedArray(rgba), options.width, options.height), 0, 0);
    return {
      bytes: rgba.length,
      opaque,
      distinctColors: histogram.size,
      foregroundPixels: rgba.length / 4 - backgroundCount,
      backgroundColor,
      png: canvas.toDataURL("image/png"),
    };
  }, { handle, width, height });

const savePng = (filePath: string, dataUrl: string) =>
  writeFileSync(filePath, Buffer.from(dataUrl.slice(dataUrl.indexOf(",") + 1), "base64"));

test("WebGPU renders the Z-up Mascot canary without browser errors", async ({ page, browserErrors: _browserErrors }) => {
  const { canvas } = await openViewer(page, woodReel, "set-0", "webgpu");
  await setPose(page, { yawOffset: Math.PI, inspection: true });
  const dimensions = await canvas.evaluate((element) => {
    const target = element as HTMLCanvasElement;
    return [target.width, target.height];
  });
  expect(dimensions[0]).toBeGreaterThan(0);
  expect(dimensions[1]).toBeGreaterThan(0);
});

test("WebGPU renders the opaque WoodTable depth canary", async ({ page, browserErrors: _browserErrors }, testInfo) => {
  const { canvas } = await openViewer(page, woodTable, "set-0", "webgpu");
  await setPose(page);
  await canvas.screenshot({ path: testInfo.outputPath("wood-table-webgpu.png") });
});

test("WebGPU renders a local N70 room and produces editor thumbnails", async ({ page, browserErrors: _browserErrors }, testInfo) => {
  const jar = path.resolve("../_originals/Stalker_ru_nokn70.jar");
  test.skip(!existsSync(jar), "original archives are intentionally not distributed");
  await page.goto("/museum/editor/?test=1", { waitUntil: "networkidle" });
  await page.locator("[data-editor-jar]").setInputFiles(jar);
  await expect(page.locator("[data-editor-status]")).toContainText("live 3D and thumbnails are ready", { timeout: 60_000 });
  await expect(page.locator("[data-editor-canvas]")).toHaveAttribute("data-render-ready", "true");
  await expect(page.locator("[data-editor-renderer]")).toHaveText("webgpu");
  const roomCount = await page.locator(".editor-room").count();
  expect(roomCount).toBeGreaterThan(0);
  await expect(page.locator(".editor-room image")).toHaveCount(roomCount);
  const roomObjectCounts = await page.locator(".editor-room .room-count").allTextContents();
  const fullestRoom = roomObjectCounts
    .map((text, index) => ({ index, count: Number.parseInt(text, 10) }))
    .sort((left, right) => right.count - left.count)[0].index;
  await page.locator(".editor-room").nth(fullestRoom).click();
  await expect.poll(async () => Number(await page.locator("[data-editor-renderer]").getAttribute("data-primitives"))).toBeGreaterThan(0);
  // Assert on the real GPU readback, not on PNG serialization length: a
  // clear-only or dead-device capture is a single flat color, so require
  // genuine color variety and foreground pixels that differ from the room
  // background (the most frequent color in the capture).
  const width = 160;
  const height = 120;
  const capture = await page.evaluate(async (size) => {
    const viewer = (window as typeof window & { __stalkerEditorViewer?: any }).__stalkerEditorViewer;
    if (!viewer) throw new Error("editor viewer handle was not published");
    const rgba: Uint8Array = await viewer.capture_thumbnail_rgba(size.width, size.height);
    const histogram = new Map<number, number>();
    let opaque = 0;
    for (let index = 0; index < rgba.length; index += 4) {
      const color = (rgba[index] << 16) | (rgba[index + 1] << 8) | rgba[index + 2];
      histogram.set(color, (histogram.get(color) ?? 0) + 1);
      if (rgba[index + 3] === 255) opaque += 1;
    }
    const backgroundCount = Math.max(...histogram.values());
    const canvas = document.createElement("canvas");
    canvas.width = size.width;
    canvas.height = size.height;
    const context = canvas.getContext("2d")!;
    context.putImageData(new ImageData(new Uint8ClampedArray(rgba), size.width, size.height), 0, 0);
    return {
      bytes: rgba.length,
      opaque,
      distinctColors: histogram.size,
      foregroundPixels: rgba.length / 4 - backgroundCount,
      png: canvas.toDataURL("image/png"),
    };
  }, { width, height });
  expect(capture.bytes).toBe(width * height * 4);
  expect(capture.opaque).toBe(width * height);
  expect(capture.distinctColors).toBeGreaterThanOrEqual(8);
  expect(capture.foregroundPixels).toBeGreaterThan(1_000);
  writeFileSync(
    testInfo.outputPath("n70-editor-thumbnail.png"),
    Buffer.from(capture.png.slice(capture.png.indexOf(",") + 1), "base64"),
  );
  await page.locator(".editor-room image").nth(fullestRoom).screenshot({ path: testInfo.outputPath("n70-editor-room.png") });

  // Board-thumbnail sky policy, evidenced: the same framed room with the
  // recovered sky box shown (the default live view above) and hidden (the
  // policy thumbnails use). Hiding the room-enclosing sky must still leave a
  // diverse interior image, not an empty frame.
  const skyHidden = await page.evaluate(() => {
    const viewer = (window as typeof window & { __stalkerEditorViewer?: any }).__stalkerEditorViewer;
    viewer.set_sky_visible(false);
    return viewer.sky_visible();
  });
  expect(skyHidden).toBe(false);
  const roomWithoutSky = await captureViewer(page, "__stalkerEditorViewer", width, height);
  await page.evaluate(() => (window as typeof window & { __stalkerEditorViewer?: any }).__stalkerEditorViewer!.set_sky_visible(true));
  savePng(testInfo.outputPath("n70-room-sky-hidden.png"), roomWithoutSky.png);
  expect(roomWithoutSky.opaque).toBe(width * height);
  expect(roomWithoutSky.distinctColors).toBeGreaterThanOrEqual(8);
  expect(roomWithoutSky.foregroundPixels).toBeGreaterThan(1_000);

  // Whole-level scope through the editor's own toggle: every room drawn at
  // once against black with skies hidden, framed on the full arrangement.
  const scopeToggle = page.locator("[data-editor-scope]");
  await expect(scopeToggle).toBeVisible();
  await scopeToggle.click();
  await expect(scopeToggle).toHaveAttribute("aria-pressed", "true");
  const scopeState = await page.evaluate(() => {
    const viewer = (window as typeof window & { __stalkerEditorViewer?: any }).__stalkerEditorViewer;
    return {
      scope: viewer.render_scope(),
      skyVisible: viewer.sky_visible(),
      camera: viewer.camera_state_json(),
    };
  });
  expect(scopeState.scope).toBe("level");
  expect(scopeState.skyVisible).toBe(false);
  const levelView = await captureViewer(page, "__stalkerEditorViewer", width, height);
  const levelCanary = await captureViewer(page, "__stalkerEditorViewer", 480, 360);
  savePng(testInfo.outputPath("n70-level-scope.png"), levelCanary.png);
  expect(levelView.opaque).toBe(width * height);
  // Black background, matching the recovered level-editor arrangement.
  expect(levelView.backgroundColor).toBe(0);
  expect(levelView.distinctColors).toBeGreaterThanOrEqual(8);

  // Per-owning-room lighting: with level scope active, changing the *active*
  // room must not relight a single pixel, because every draw is bound to its
  // owning room's light slice rather than the active room's.
  const sectionIndices = await page.$$eval(".editor-room", (rooms) =>
    rooms.map((room) => Number((room as SVGGElement).dataset.section)));
  const lightingInvariance = await page.evaluate(async (options) => {
    const viewer = (window as typeof window & { __stalkerEditorViewer?: any }).__stalkerEditorViewer;
    const before: Uint8Array = await viewer.capture_thumbnail_rgba(options.width, options.height);
    viewer.set_level_section(options.otherSection, false);
    const after: Uint8Array = await viewer.capture_thumbnail_rgba(options.width, options.height);
    viewer.set_level_section(options.activeSection, false);
    let differing = 0;
    for (let index = 0; index < before.length; index += 4) {
      if (
        before[index] !== after[index]
        || before[index + 1] !== after[index + 1]
        || before[index + 2] !== after[index + 2]
      ) differing += 1;
    }
    return { differing, total: before.length / 4 };
  }, {
    width,
    height,
    activeSection: sectionIndices[fullestRoom],
    otherSection: sectionIndices[(fullestRoom + 1) % sectionIndices.length],
  });
  console.log("level-scope lighting invariance", lightingInvariance);
  expect(lightingInvariance.differing).toBe(0);

  // Leaving level scope keeps the camera exactly where it was, so the same
  // vantage now draws only the active room; the whole-level frame must show
  // substantially more of the level than the single-room frame. The sky is
  // hidden for this capture too, so the comparison is room geometry against
  // room geometry rather than against the room-enclosing sky box.
  await scopeToggle.click();
  await expect(scopeToggle).toHaveAttribute("aria-pressed", "false");
  const sectionState = await page.evaluate(() => {
    const viewer = (window as typeof window & { __stalkerEditorViewer?: any }).__stalkerEditorViewer;
    const state = { scope: viewer.render_scope(), camera: viewer.camera_state_json() };
    viewer.set_sky_visible(false);
    return state;
  });
  expect(sectionState.scope).toBe("section");
  expect(sectionState.camera).toBe(scopeState.camera);
  const sectionFromSameVantage = await captureViewer(page, "__stalkerEditorViewer", width, height);
  await page.evaluate(() => (window as typeof window & { __stalkerEditorViewer?: any }).__stalkerEditorViewer!.set_sky_visible(true));
  savePng(testInfo.outputPath("n70-section-same-vantage.png"), sectionFromSameVantage.png);
  console.log("level scope evidence", {
    levelView: { foreground: levelView.foregroundPixels, colors: levelView.distinctColors, background: levelView.backgroundColor },
    sectionFromSameVantage: {
      foreground: sectionFromSameVantage.foregroundPixels,
      colors: sectionFromSameVantage.distinctColors,
      background: sectionFromSameVantage.backgroundColor,
    },
    roomWithoutSky: { foreground: roomWithoutSky.foregroundPixels, colors: roomWithoutSky.distinctColors },
    roomWithSky: { foreground: capture.foregroundPixels, colors: capture.distinctColors },
  });
  expect(levelView.foregroundPixels).toBeGreaterThan(sectionFromSameVantage.foregroundPixels * 1.3);
  expect(levelView.distinctColors).toBeGreaterThanOrEqual(sectionFromSameVantage.distinctColors);
});

test("WebGPU renders a two-map exhibit with rooms from both maps in one capture", async ({ page, browserErrors: _browserErrors }, testInfo) => {
  test.setTimeout(240_000);
  const jar = path.resolve("../_originals/Stalker_ru_nokn70.jar");
  test.skip(!existsSync(jar), "original archives are intentionally not distributed");
  await page.goto("/museum/editor/?test=1", { waitUntil: "networkidle" });
  // Open directly on l4 and accumulate l5 -- the two largest recovered maps
  // (10 and 12 sections), so the measured exhibit is representative.
  await page.evaluate(() => {
    document.querySelector<HTMLSelectElement>("[data-editor-level]")!.value = "levels/l4";
  });
  await page.locator("[data-editor-jar]").setInputFiles(jar);
  await expect(page.locator("[data-editor-status]")).toContainText(/levels\/l4.*ready/, { timeout: 120_000 });
  // Accumulate the second map into the same exhibit document.
  await page.locator("[data-editor-level]").selectOption("levels/l5");
  await expect(page.locator("[data-editor-status]")).toContainText(/levels\/l5.*ready/, { timeout: 120_000 });

  // Arrange the two maps into disjoint board regions, preserving each map's
  // internal room arrangement: l4's rooms centered at board X -700, l5's at
  // +700. World placement is derived from exactly these positions in Rust.
  await page.evaluate(() => {
    const textarea = document.querySelector<HTMLTextAreaElement>("[data-editor-json]")!;
    const layout = JSON.parse(textarea.value);
    const levels = [...new Set<string>(layout.rooms.map((room: any) => room.room.level))];
    if (levels.length !== 2) throw new Error(`expected two maps, saw ${levels.join(", ")}`);
    for (const [index, level] of levels.entries()) {
      const rooms = layout.rooms.filter((room: any) => room.room.level === level);
      const centroidX = rooms.reduce((sum: number, room: any) => sum + room.board_position[0], 0) / rooms.length;
      const shift = (index === 0 ? -700 : 700) - centroidX;
      for (const room of rooms) room.board_position[0] += shift;
    }
    textarea.value = JSON.stringify(layout, null, 2);
    textarea.dispatchEvent(new Event("change"));
  });
  const exhibitToggle = page.locator("[data-editor-exhibit]");
  await expect(exhibitToggle).toBeVisible();
  await exhibitToggle.click();
  await expect(page.locator("[data-editor-canvas]")).toHaveAttribute("data-exhibit-ready", "true", { timeout: 120_000 });
  await expect(page.locator("[data-editor-status]")).toContainText("Exhibit preview: 2 maps");
  const exhibitState = await page.evaluate(() => {
    const viewer = (window as typeof window & { __stalkerExhibitViewer?: any }).__stalkerExhibitViewer;
    if (!viewer) throw new Error("exhibit viewer handle was not published");
    return {
      scope: viewer.render_scope(),
      skyVisible: viewer.sky_visible(),
      levels: viewer.exhibit_level_count(),
      report: JSON.parse(viewer.resident_buffer_report_json()),
    };
  });
  console.log("exhibit resident buffers", exhibitState.report);
  expect(exhibitState.scope).toBe("exhibit");
  expect(exhibitState.skyVisible).toBe(false);
  expect(exhibitState.levels).toBe(2);
  expect(exhibitState.report.exhibit_levels).toBe(2);
  // l4 contributes 10 sections and l5 contributes 12.
  expect(exhibitState.report.sections).toBe(22);

  // A near-top-down orbit view of the whole arrangement: with Y up, yaw 0 and
  // a high pitch, world +X (the board's X) maps to image right, so the two
  // clusters land in the left and right of one capture. Pull in slightly from
  // the default framing distance so the rooms occupy measurable pixel area.
  await page.evaluate(() => {
    const viewer = (window as typeof window & { __stalkerExhibitViewer?: any }).__stalkerExhibitViewer;
    const state = JSON.parse(viewer.camera_state_json());
    state.yaw = 0;
    state.pitch = 1.45;
    state.distance *= 0.7;
    viewer.set_camera_state_json(JSON.stringify(state));
  });
  await page.evaluate(() => new Promise<void>((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
  }));
  const width = 640;
  const height = 480;
  const analyzedCapture = (size: { width: number; height: number }) =>
    page.evaluate(async (options) => {
      const viewer = (window as typeof window & { __stalkerExhibitViewer?: any }).__stalkerExhibitViewer;
      const rgba: Uint8Array = await viewer.capture_thumbnail_rgba(options.width, options.height);
      const histogram = new Map<number, number>();
      let opaque = 0;
      let leftForeground = 0;
      let rightForeground = 0;
      const leftLimit = Math.floor(options.width * 0.4);
      const rightStart = Math.ceil(options.width * 0.6);
      for (let index = 0; index < rgba.length; index += 4) {
        const color = (rgba[index] << 16) | (rgba[index + 1] << 8) | rgba[index + 2];
        histogram.set(color, (histogram.get(color) ?? 0) + 1);
        if (rgba[index + 3] === 255) opaque += 1;
        if (color !== 0) {
          const column = (index / 4) % options.width;
          if (column < leftLimit) leftForeground += 1;
          else if (column >= rightStart) rightForeground += 1;
        }
      }
      let backgroundColor = 0;
      let backgroundCount = 0;
      for (const [color, count] of histogram) {
        if (count > backgroundCount) {
          backgroundColor = color;
          backgroundCount = count;
        }
      }
      const canvas = document.createElement("canvas");
      canvas.width = options.width;
      canvas.height = options.height;
      const context = canvas.getContext("2d")!;
      context.putImageData(new ImageData(new Uint8ClampedArray(rgba), options.width, options.height), 0, 0);
      return {
        bytes: rgba.length,
        opaque,
        distinctColors: histogram.size,
        backgroundColor,
        leftForeground,
        rightForeground,
        png: canvas.toDataURL("image/png"),
      };
    }, size);
  // Interior canary with the exhibit's default hidden skies: room contents
  // seen from above, both clusters against black.
  const interiors = await analyzedCapture({ width, height });
  savePng(testInfo.outputPath("two-map-exhibit-interiors.png"), interiors.png);
  expect(interiors.bytes).toBe(width * height * 4);
  expect(interiors.opaque).toBe(width * height);
  // Exhibit scope clears to black, like the reference editor's board.
  expect(interiors.backgroundColor).toBe(0);
  expect(interiors.distinctColors).toBeGreaterThanOrEqual(8);

  // Assertion capture with recovered game culling (back faces off): from
  // above, interior-facing ceilings are culled away and each room shows its
  // lit interior -- exactly how the reference level editor sees a map -- so
  // geometry owned by each map produces unambiguous bright regions in its
  // own board cluster.
  await page.evaluate(() => (window as typeof window & { __stalkerExhibitViewer?: any }).__stalkerExhibitViewer!.set_show_back_faces(false));
  const culled = await analyzedCapture({ width, height });
  await page.evaluate(() => (window as typeof window & { __stalkerExhibitViewer?: any }).__stalkerExhibitViewer!.set_show_back_faces(true));
  savePng(testInfo.outputPath("two-map-exhibit-culled-interiors.png"), culled.png);
  console.log("two-map exhibit capture", {
    interiors: {
      distinctColors: interiors.distinctColors,
      leftForeground: interiors.leftForeground,
      rightForeground: interiors.rightForeground,
    },
    culled: {
      distinctColors: culled.distinctColors,
      leftForeground: culled.leftForeground,
      rightForeground: culled.rightForeground,
    },
  });
  // Foreground from BOTH disjoint board regions in one frame: the left 40%
  // of the image holds l4's rooms, the right 40% holds l5's.
  expect(culled.backgroundColor).toBe(0);
  expect(culled.leftForeground).toBeGreaterThan(2_000);
  expect(culled.rightForeground).toBeGreaterThan(2_000);
  expect(interiors.leftForeground).toBeGreaterThan(0);
  expect(interiors.rightForeground).toBeGreaterThan(0);

  // Leaving the exhibit preview restores the per-level live viewer.
  await exhibitToggle.click();
  await expect(page.locator("[data-editor-status]")).toContainText("Back to the per-level live preview", { timeout: 60_000 });
  await expect(page.locator("[data-editor-canvas]")).toHaveAttribute("data-render-ready", "true");
});

// The play page's engine-state hook: the same public GameSnapshot the
// engine's native tests consume, read through the ModernGame handle.
const playGameplay = (page: Page) =>
  page.evaluate(() => {
    const game = (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame;
    if (!game) throw new Error("play game handle was not published");
    const snapshot = JSON.parse(game.snapshot_json());
    return { gameplay: snapshot.gameplay, level: snapshot.level, random: snapshot.random_state };
  });

// Queues engine InputCommands through the exact boundary the page's own
// pointer-lock mouse handler feeds (headless Chromium cannot deliver real
// pointer-lock movement deltas deterministically).
const queuePlayInput = (page: Page, commands: Array<Record<string, unknown>>) =>
  page.evaluate((queued) => {
    (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame.queue_input_json(
      JSON.stringify(queued),
    );
  }, commands);

// A real Space keypress through the page's recovered key mapping. Focus is
// blurred first so Space cannot re-activate the last clicked button.
const pressFire = async (page: Page) => {
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur?.());
  await page.keyboard.press("Space");
};

const pressKey = async (page: Page, code: string) => {
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur?.());
  await page.keyboard.press(code);
};

// The recovered chrome flow's active screen (main_menu/narrative/playing/list).
const chromeScreen = (page: Page) =>
  page.evaluate(() => (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame.chrome_screen());

// Drives the recovered boot flow into gameplay: the first-boot ENABLE_SOUND
// confirmation ("yes" on the right soft key) when it is up, fire on the
// default "New game" row, then the right-soft-key narrative skip.
const enterPlaying = async (page: Page) => {
  if ((await chromeScreen(page)) === "sound_confirm") {
    await pressKey(page, "KeyE");
  }
  await expect.poll(() => chromeScreen(page)).toBe("main_menu");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("narrative");
  await pressKey(page, "KeyE");
  await expect.poll(() => chromeScreen(page)).toBe("playing");
  // Let the render loop draw the first gameplay frame (the chrome overlay
  // texture updates inside the frame loop).
  await page.evaluate(() => new Promise<void>((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
  }));
};

// Exact-coordinate pixels from the composited 176x208 frame (scene pass plus
// the recovered chrome overlay), as 0xRRGGBB.
const capturePixels = (page: Page, points: Array<[number, number]>) =>
  page.evaluate(async (probe) => {
    const viewer = (window as unknown as Record<string, any>).__stalkerPlayViewer;
    const rgba: Uint8Array = await viewer.capture_thumbnail_rgba(176, 208);
    return probe.map(([x, y]) => {
      const offset = (y * 176 + x) * 4;
      return (rgba[offset] << 16) | (rgba[offset + 1] << 8) | rgba[offset + 2];
    });
  }, points);

// One capture from a fixed observation camera beside bandit 0's recovered
// spawn (its rail viewpoint hides both bandits behind a tree and the camp
// tent -- the encounter genuinely fights from cover). The camera is set and
// the capture guard acquired in one synchronous JS sequence, so the render
// loop cannot restore the gameplay camera in between; the next game frame
// restores it afterwards. `slot` stashes the RGBA for a later pixel diff.
const bandit0Observation = (page: Page, slot: string) =>
  page.evaluate(async (options) => {
    const viewer = (window as unknown as Record<string, any>).__stalkerPlayViewer;
    viewer.set_camera_state_json(JSON.stringify({
      mode: "fly",
      target: [237, 1, 7],
      position: [237, 1, 8],
      yaw: 0,
      pitch: 0,
      distance: 1,
    }));
    const rgba: Uint8Array = await viewer.capture_thumbnail_rgba(352, 416);
    const stash = window as unknown as Record<string, unknown>;
    const previous = stash[options.slot] as Uint8Array | undefined;
    let differing = 0;
    if (previous) {
      for (let index = 0; index < rgba.length; index += 4) {
        if (
          previous[index] !== rgba[index]
          || previous[index + 1] !== rgba[index + 1]
          || previous[index + 2] !== rgba[index + 2]
        ) differing += 1;
      }
    }
    stash[options.slot] = rgba;
    const histogram = new Set<number>();
    for (let index = 0; index < rgba.length; index += 4) {
      histogram.add((rgba[index] << 16) | (rgba[index + 1] << 8) | rgba[index + 2]);
    }
    const canvas = document.createElement("canvas");
    canvas.width = 352;
    canvas.height = 416;
    const context = canvas.getContext("2d")!;
    context.putImageData(new ImageData(new Uint8ClampedArray(rgba), 352, 416), 0, 0);
    return { distinctColors: histogram.size, differing, png: canvas.toDataURL("image/png") };
  }, { slot });

test("WebGPU plays the live gameplay slice on the play page", async ({ page, browserErrors: _browserErrors }, testInfo) => {
  test.setTimeout(300_000);
  const jar = path.resolve("../_originals/Stalker_ru_nokn70.jar");
  test.skip(!existsSync(jar), "original archives are intentionally not distributed");

  // Menu -> new game on l0, the campaign's recovered starting location.
  await page.goto("/play/?test=1", { waitUntil: "networkidle" });
  await page.locator("[data-play-jar]").setInputFiles(jar);
  await expect(page.locator("[data-play-menu]")).toBeVisible({ timeout: 60_000 });
  await page.locator("[data-play-new]").click();
  await expect(page.locator("[data-play-canvas]")).toHaveAttribute("data-render-ready", "true", { timeout: 120_000 });
  await expect(page.locator("[data-play-renderer]")).toHaveText("webgpu");

  // The recovered boot flow opens on the first-boot ENABLE_SOUND
  // confirmation (the original asks on every boot while sound is on): the
  // dialog frame with the centered question, drawn by the shared chrome and
  // composited by the overlay pass.
  const confirmFrame = await captureViewer(page, "__stalkerPlayViewer", 176, 208);
  savePng(testInfo.outputPath("play-sound-confirm.png"), confirmFrame.png);
  expect(await chromeScreen(page)).toBe("sound_confirm");
  expect(confirmFrame.distinctColors).toBeGreaterThanOrEqual(4);
  expect(confirmFrame.foregroundPixels).toBeGreaterThan(500);

  // Yes -> main menu -> new game -> the bytecode-proven opening narrative
  // -> gameplay, through the recovered key flow. The menu frame is captured
  // on the way for the recovered full-frame artwork.
  await expect.poll(() => chromeScreen(page)).toBe("sound_confirm");
  await pressKey(page, "KeyE");
  await expect.poll(() => chromeScreen(page)).toBe("main_menu");
  const menuFrame = await captureViewer(page, "__stalkerPlayViewer", 176, 208);
  savePng(testInfo.outputPath("play-main-menu.png"), menuFrame.png);
  expect(menuFrame.distinctColors).toBeGreaterThanOrEqual(8);
  expect(menuFrame.foregroundPixels).toBeGreaterThan(2_000);
  await enterPlaying(page);

  // Live-rendered pixels from the real readback path at the faithful
  // 176x208 logical size: genuine color variety, not a clear-only frame.
  const camp = await captureViewer(page, "__stalkerPlayViewer", 176, 208);
  savePng(testInfo.outputPath("play-l0-camp.png"), camp.png);
  expect(camp.bytes).toBe(176 * 208 * 4);
  expect(camp.opaque).toBe(176 * 208);
  expect(camp.distinctColors).toBeGreaterThanOrEqual(8);
  expect(camp.foregroundPixels).toBeGreaterThan(1_000);

  // Recovered HUD chrome pixels at exact recovered coordinates: the
  // three-row health bar at the HEALTH_OVERLAY part-1 anchor (x 20, rows
  // 13..15), outer rows #8d2b1e, center row #efa383, 55 pixels wide at
  // full health (columns 20..74).
  const [barTop, barCenter, barEnd, pastBar] = await capturePixels(page, [
    [20, 13],
    [20, 14],
    [74, 13],
    [75, 13],
  ]);
  expect(barTop).toBe(0x8d2b1e);
  expect(barCenter).toBe(0xefa383);
  expect(barEnd).toBe(0x8d2b1e);
  expect(pastBar).not.toBe(0x8d2b1e);

  // The pause menu's Inventory row (recovered InventoryController context 3)
  // through the real key model: grant something equippable, pause, step past
  // the blank row the recovered list skips, and confirm into the equipment
  // screen. Then equip with the recovered fire toggle and check the engine.
  await page.evaluate(() => {
    (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame.give_item(110);
  });
  await pressKey(page, "Escape");
  await expect.poll(() => chromeScreen(page)).toBe("list");
  await pressKey(page, "ArrowDown");
  await pressKey(page, "ArrowDown");
  // The activation and the very first carousel key, inside one synchronous
  // block so no `requestAnimationFrame` can run between them -- exactly what
  // a loaded machine, a background tab, or a heavy first frame produces.
  // `EquipmentScreen.render` is what assigns `ItemCarousel.context`, and
  // `EquipmentScreen.keyPressed` never sets it (unlike the transfer and
  // trade screens, which re-establish the static themselves), so the arrow
  // only survives because the host services the repaint `showScreen` posts
  // at activation -- the ordering MIDP's single serialized event queue gives
  // the original for free. `chrome_key` is the page's own keydown entry
  // point; calling it directly is what removes the animation-frame gap a
  // real `page.keyboard.press` pair would leave.
  const activated = await page.evaluate(() => {
    const game = (window as unknown as Record<string, any>).__stalkerPlayGame;
    game.chrome_key("Enter");
    const screen: string = game.chrome_screen();
    // Slot 0 is the unremovable pistol; one step right reaches the grant.
    game.chrome_key("ArrowRight");
    return screen;
  });
  expect(activated, "the pause row opened the equipment screen").toBe("inventory");
  const inventoryFrame = await captureViewer(page, "__stalkerPlayViewer", 176, 208);
  savePng(testInfo.outputPath("play-inventory.png"), inventoryFrame.png);
  expect(inventoryFrame.distinctColors).toBeGreaterThanOrEqual(8);
  expect(inventoryFrame.foregroundPixels).toBeGreaterThan(1_000);
  // The equipment screen is opaque chrome, so the composited WebGPU frame
  // must be byte-identical to the shared CPU chrome reference -- with no
  // settle at all: every composite refreshes the overlay texture from the
  // chrome surface, so a screen a key opened between two animation frames
  // still composites as itself.
  const inventoryMismatch = await page.evaluate(async () => {
    const viewer = (window as unknown as Record<string, any>).__stalkerPlayViewer;
    const game = (window as unknown as Record<string, any>).__stalkerPlayGame;
    const rgba: Uint8Array = await viewer.capture_thumbnail_rgba(176, 208);
    const chrome: Uint8Array = game.chrome_rgba();
    let mismatched = 0;
    for (let index = 0; index < rgba.length; index += 4) {
      if (
        rgba[index] !== chrome[index]
        || rgba[index + 1] !== chrome[index + 1]
        || rgba[index + 2] !== chrome[index + 2]
      ) mismatched += 1;
    }
    return mismatched;
  });
  expect(inventoryMismatch, "the equipment screen composites byte-identically").toBe(0);

  // The recovered fire toggle equips whatever the early arrow selected. It
  // reaches the jacket only if that arrow was honored: a dropped one leaves
  // the cursor on the pistol, which `deactivateInventoryItem` refuses to
  // unequip, so nothing at all would change.
  await pressKey(page, "Enter");
  await expect
    .poll(async () =>
      (await playGameplay(page)).gameplay.player.equipped_item_ids_by_slot.includes(110))
    .toBe(true);
  savePng(
    testInfo.outputPath("play-inventory-equipped.png"),
    (await captureViewer(page, "__stalkerPlayViewer", 176, 208)).png,
  );

  // Back out through the recovered right soft key and resume play: the list
  // reopens on row 0, whose confirm is Resume.
  await pressKey(page, "KeyE");
  await expect.poll(() => chromeScreen(page)).toBe("list");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("playing");

  // Travel: aim at the recovered connection toward the bandit room and use
  // the fire key to enter it, waiting out the recovered transition modes.
  for (let attempt = 0; attempt < 150; attempt += 1) {
    const { gameplay } = await playGameplay(page);
    if (gameplay.current_section === 1 && gameplay.mode === "playing") break;
    if (gameplay.mode === "playing" && gameplay.current_section === 0) {
      if (gameplay.connections.inside_aim[1]) {
        await pressFire(page);
      } else {
        const pitch =
          (gameplay.connections.min_pitch_degrees[1] + gameplay.connections.max_pitch_degrees[1]) / 2;
        await queuePlayInput(page, [{
          kind: "aim",
          yaw_delta: gameplay.connections.yaw_degrees[1] - gameplay.aim.yaw_degrees,
          pitch_delta: pitch - gameplay.aim.pitch_degrees,
        }]);
      }
    }
    await page.waitForTimeout(200);
  }
  const arrival = await playGameplay(page);
  expect(arrival.gameplay.current_section, "the fire key entered the recovered connection").toBe(1);
  const bandits = await captureViewer(page, "__stalkerPlayViewer", 352, 416);
  savePng(testInfo.outputPath("play-l0-bandits.png"), bandits.png);
  expect(bandits.distinctColors).toBeGreaterThanOrEqual(8);
  expect(bandits.foregroundPixels).toBeGreaterThan(1_000);
  // Positive render evidence for the live bandit: an observation capture
  // beside its spawn, resolved through the same resident scene the game
  // camera draws.
  const banditLive = await bandit0Observation(page, "__stalkerBandit0Rgba");
  savePng(testInfo.outputPath("play-l0-bandit-live.png"), banditLive.png);
  expect(banditLive.distinctColors).toBeGreaterThanOrEqual(8);

  // Combat: follow the live enemy runtime's aim windows and fire with the
  // real key mapping until both bandits fall. Ammo consumption is the
  // state-visible consequence beside the defeats themselves. Bandit 0's
  // recovered stance point stands in the open (bandit 1's cover point sits
  // behind the camp tent), so the aimed canary is captured on bandit 0.
  const ammoSeen = new Set<number>();
  let aimedCanary = false;
  for (let attempt = 0; attempt < 400; attempt += 1) {
    const { gameplay } = await playGameplay(page);
    ammoSeen.add(gameplay.player.weapon_ammo_by_slot[0]);
    if (gameplay.defeated[1].every(Boolean)) break;
    if (gameplay.mode === "playing") {
      const active = gameplay.enemies.active;
      if (gameplay.player.hostile_target_in_crosshair) {
        if (active === 0 && !aimedCanary) {
          // The aim snap has locked onto the exposed bandit: capture once
          // before the shot lands.
          aimedCanary = true;
          const aimed = await captureViewer(page, "__stalkerPlayViewer", 352, 416);
          savePng(testInfo.outputPath("play-l0-bandit-aimed.png"), aimed.png);
          expect(aimed.distinctColors).toBeGreaterThanOrEqual(8);
        }
        await pressFire(page);
      } else if (active >= 0 && !gameplay.defeated[1][active]) {
        const pitch =
          (gameplay.enemies.min_pitch_degrees[active] + gameplay.enemies.max_pitch_degrees[active]) / 2;
        await queuePlayInput(page, [{
          kind: "aim",
          yaw_delta: gameplay.enemies.yaw_degrees[active] - gameplay.aim.yaw_degrees,
          pitch_delta: pitch - gameplay.aim.pitch_degrees,
        }]);
      }
    }
    await page.waitForTimeout(150);
  }
  const afterCombat = await playGameplay(page);
  expect(afterCombat.gameplay.defeated[1].every(Boolean), "both bandits were defeated").toBe(true);
  expect(aimedCanary, "the aimed-bandit canary was captured").toBe(true);

  // Audio: the same real inputs drove the recovered trigger table through
  // the shared director. The menu edge started the menu music (rendered by
  // the shared placeholder synth), entering play latched the weapon-switch
  // midpoint cue, and every trusted fire key above started the pistol
  // track. The five AMR effects stay honestly deferred (no AMR PCM decoder
  // ships yet): counted and labeled, never silently faked. The keyboard
  // gestures resumed the autoplay-gated context.
  const audio = await page.evaluate(() => {
    const game = (window as unknown as { __stalkerPlayGame?: { audio_stats_json(): string } }).__stalkerPlayGame;
    if (!game) throw new Error("play game handle was not published");
    return JSON.parse(game.audio_stats_json());
  });
  expect(audio.director.started["menu-music"] ?? 0).toBeGreaterThanOrEqual(1);
  expect(audio.director.started["weapon-switch"] ?? 0).toBeGreaterThanOrEqual(1);
  expect(audio.director.started["pistol-fire"] ?? 0).toBeGreaterThanOrEqual(1);
  expect(audio.director.unknown_assets).toEqual({});
  expect(audio.director.suppressed_plays).toBe(0);
  expect(audio.sink.tracks["menu-music"]).toBe("ready");
  for (const effect of ["rifle-fire", "weapon-reload", "weapon-switch", "pistol-fire", "footstep"]) {
    expect(audio.sink.tracks[effect], effect).toMatch(/^deferred \(amr pcm/);
  }
  expect(["running", "suspended"], "the context resumed or awaits a gesture").toContain(audio.sink.context);
  await expect(page.locator("[data-play-audio]")).toContainText("ctx");
  expect(
    afterCombat.gameplay.cleared_by_location[afterCombat.gameplay.current_location][1],
    "the encounter section cleared",
  ).toBe(true);
  // The defeat is pixel-visible: the same observation camera now sees the
  // corpse holding the recovered death-end frame instead of the live stance.
  const banditCorpse = await bandit0Observation(page, "__stalkerBandit0Rgba");
  savePng(testInfo.outputPath("play-l0-bandit-corpse.png"), banditCorpse.png);
  expect(banditCorpse.differing, "the defeat changed the rendered enemy").toBeGreaterThan(1_000);
  expect(Math.min(...ammoSeen), "firing consumed pistol ammo").toBeLessThan(12);
  // The HUD reflects the same engine numbers.
  await expect
    .poll(async () => {
      const hudAmmo = Number(await page.locator("[data-play-hud]").getAttribute("data-ammo"));
      const { gameplay } = await playGameplay(page);
      return hudAmmo === gameplay.player.weapon_ammo_by_slot[0] ? "consistent" : `hud ${hudAmmo}`;
    })
    .toBe("consistent");
  console.log("play combat evidence", {
    ammoSeen: [...ammoSeen],
    defeated: afterCombat.gameplay.defeated[1],
    health: afterCombat.gameplay.player.current_health,
  });

  // Save, spend ammo, restore: the engine's SaveGame bytes round-trip the
  // whole gameplay state in the browser.
  await page.locator("[data-play-save]").click();
  const saved = await playGameplay(page);
  const savedAmmo = saved.gameplay.player.weapon_ammo_by_slot[0];
  for (let attempt = 0; attempt < 40; attempt += 1) {
    const { gameplay } = await playGameplay(page);
    if (gameplay.mode === "playing" && gameplay.player.weapon_ammo_by_slot[0] !== savedAmmo) break;
    await pressFire(page);
    await page.waitForTimeout(150);
  }
  expect((await playGameplay(page)).gameplay.player.weapon_ammo_by_slot[0]).not.toBe(savedAmmo);
  await page.locator("[data-play-restore]").click();
  await expect
    .poll(async () => (await playGameplay(page)).gameplay.player.weapon_ammo_by_slot[0])
    .toBe(savedAmmo);
  expect((await playGameplay(page)).gameplay.defeated).toEqual(saved.gameplay.defeated);

  // Dialogue: a fresh game on l1, whose recovered spawn section is the camp.
  // Aim at the speaker-range interactive (Wonk, speaker code 4) and press
  // fire to open the ledger-bound conversation.
  await page.locator("[data-play-level]").selectOption("levels/l1");
  await page.locator("[data-play-new]").click();
  // The restart replaces the canvas and republishes the hooks; wait for the
  // new session (its level) rather than a stale render-ready attribute.
  await expect
    .poll(async () => (await playGameplay(page)).level, { timeout: 120_000 })
    .toBe("levels/l1");
  await expect(page.locator("[data-play-canvas]")).toHaveAttribute("data-render-ready", "true", { timeout: 120_000 });
  await enterPlaying(page);
  const campCodes = (await playGameplay(page)).gameplay.interactive_trigger_codes[0] as number[];
  // The camp carries several speakers (galosh 7, fence 5, rusty 6, wonk 4);
  // engage Wonk so the asserted lines are his ledger slots.
  const speakerIndex = campCodes.findIndex((code) => code === 4);
  expect(speakerIndex, "the camp section carries the Wonk speaker").toBeGreaterThanOrEqual(0);
  for (let attempt = 0; attempt < 150; attempt += 1) {
    const { gameplay } = await playGameplay(page);
    if (gameplay.mode === "dialogue") break;
    if (gameplay.mode === "playing") {
      if (gameplay.interactives.inside_aim[speakerIndex]) {
        await pressFire(page);
      } else {
        const pitch =
          (gameplay.interactives.min_pitch_degrees[speakerIndex]
            + gameplay.interactives.max_pitch_degrees[speakerIndex]) / 2;
        await queuePlayInput(page, [{
          kind: "aim",
          yaw_delta: gameplay.interactives.yaw_degrees[speakerIndex] - gameplay.aim.yaw_degrees,
          pitch_delta: pitch - gameplay.aim.pitch_degrees,
        }]);
      }
    }
    await page.waitForTimeout(150);
  }
  expect((await playGameplay(page)).gameplay.mode).toBe("dialogue");

  // The recovered dialogue screen draws in-canvas: Wonk's opening line is
  // ledger slot 144 (`wonk` phase 0, node n0-p0), projected through the
  // shared glyph layer; the screen fills black with the speaker panel and
  // the wrapped title inside the recovered 10/27/150/65 clip.
  const dialogueState = await page.evaluate(() => {
    const game = (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame;
    return JSON.parse(game.dialogue_json());
  });
  expect(dialogueState.active).toBe(true);
  expect(dialogueState.speech.at(-1).slot).toBe(144);
  const dialogueFrame = await captureViewer(page, "__stalkerPlayViewer", 176, 208);
  savePng(testInfo.outputPath("play-l1-wonk-dialogue.png"), dialogueFrame.png);
  const dialogueInk = await page.evaluate(async () => {
    const viewer = (window as unknown as Record<string, any>).__stalkerPlayViewer;
    const game = (window as unknown as Record<string, any>).__stalkerPlayGame;
    const rgba: Uint8Array = await viewer.capture_thumbnail_rgba(176, 208);
    // The dialogue screen is opaque chrome: the composited GPU frame must be
    // byte-identical to the CPU chrome reference (RGB), the same differential
    // check the native headless play test applies.
    const chrome: Uint8Array = game.chrome_rgba();
    let mismatched = 0;
    let titleInk = 0;
    for (let index = 0; index < rgba.length; index += 4) {
      if (
        rgba[index] !== chrome[index]
        || rgba[index + 1] !== chrome[index + 1]
        || rgba[index + 2] !== chrome[index + 2]
      ) mismatched += 1;
    }
    for (let y = 27; y < 92; y += 1) {
      for (let x = 10; x < 160; x += 1) {
        const offset = (y * 176 + x) * 4;
        if ((rgba[offset] | rgba[offset + 1] | rgba[offset + 2]) !== 0) titleInk += 1;
      }
    }
    return { titleInk, mismatched };
  });
  // Wonk's recovered opening line is short ("-Тише!"): modest but genuine ink.
  expect(dialogueInk.titleInk, "the recovered title glyphs draw in-canvas").toBeGreaterThan(50);
  expect(dialogueInk.mismatched, "the dialogue screen composites byte-identically").toBe(0);

  // Fire confirms the selected option through the recovered input model:
  // n0-p0 -> n1-p1 (slot 146).
  await pressKey(page, "Enter");
  await expect
    .poll(async () => {
      const game = await page.evaluate(() => {
        const handle = (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame;
        return JSON.parse(handle.dialogue_json());
      });
      return game.speech.at(-1)?.slot;
    }, { timeout: 15_000 })
    .toBe(146);
});

test("WebGPU whole-level scope on the public level page keeps flight seamless", async ({ page, browserErrors: _browserErrors }, testInfo) => {
  test.setTimeout(120_000);
  const { stage } = await openLevel(page, twoRoomLevel);
  const toggle = stage.locator("[data-level-scope]");
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  expect(await stage.getAttribute("data-render-scope")).toBe("section");
  const playerPose = await levelCameraState(page);
  expect(playerPose.mode).toBe("fly");

  // Entering whole-level scope must not snap the fly camera: the same player
  // pose keeps rendering, now with every room resident around it.
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "true");
  expect(await stage.getAttribute("data-render-scope")).toBe("level");
  expect(await levelCameraState(page)).toEqual(playerPose);
  const scopeState = await page.evaluate(() => {
    const viewer = (window as typeof window & { __stalkerLevelViewer?: any }).__stalkerLevelViewer;
    return { scope: viewer.render_scope(), skyVisible: viewer.sky_visible() };
  });
  expect(scopeState).toEqual({ scope: "level", skyVisible: false });
  const playerView = await captureViewer(page, "__stalkerLevelViewer", 320, 240);
  savePng(testInfo.outputPath("level-page-player-pose-level-scope.png"), playerView.png);
  expect(playerView.opaque).toBe(320 * 240);
  expect(playerView.distinctColors).toBeGreaterThanOrEqual(8);
  expect(playerView.foregroundPixels).toBeGreaterThan(1_000);

  // Framing in level scope shows the whole two-room arrangement; the same
  // vantage in section scope must show strictly less.
  await stage.locator('[data-level-camera="reset"]').click();
  const wholeLevel = await captureViewer(page, "__stalkerLevelViewer", 320, 240);
  savePng(testInfo.outputPath("level-page-whole-level.png"), wholeLevel.png);
  expect(wholeLevel.backgroundColor).toBe(0);
  await toggle.click();
  await expect(toggle).toHaveAttribute("aria-pressed", "false");
  expect(await stage.getAttribute("data-render-scope")).toBe("section");
  // Sky hidden here too: the comparison is room geometry against room
  // geometry, not against the active room's enclosing sky box.
  await page.evaluate(() => (window as typeof window & { __stalkerLevelViewer?: any }).__stalkerLevelViewer!.set_sky_visible(false));
  const sectionVantage = await captureViewer(page, "__stalkerLevelViewer", 320, 240);
  await page.evaluate(() => (window as typeof window & { __stalkerLevelViewer?: any }).__stalkerLevelViewer!.set_sky_visible(true));
  savePng(testInfo.outputPath("level-page-section-same-vantage.png"), sectionVantage.png);
  console.log("public level scope evidence", {
    wholeLevel: { foreground: wholeLevel.foregroundPixels, colors: wholeLevel.distinctColors },
    sectionVantage: { foreground: sectionVantage.foregroundPixels, colors: sectionVantage.distinctColors },
  });
  expect(wholeLevel.foregroundPixels).toBeGreaterThan(sectionVantage.foregroundPixels * 1.3);
});
