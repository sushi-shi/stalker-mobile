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
