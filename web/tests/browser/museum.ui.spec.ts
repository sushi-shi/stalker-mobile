import {
  test,
  expect,
  openLevel,
  openViewer,
  setPose,
  cameraState,
  levelCameraState,
} from "./helpers";
import { existsSync } from "node:fs";
import path from "node:path";

const grass = "15913695d01d2b3a1fbe9f102de8b35ae8daae0bb7c027f6ffac58d4f05f3825";
const countryHouse = "f53aa977ebab9ae27d41f5e3236cc5a56f57cf15ed77eb03d1dcca42a0e23c49";
const tinyPng = "1b4514ce5ac6902005648c3c4f2224657028b34c127005ea5bef119fac271184";
const uazK750 = "0584ffd3b272773097d240d20c86ee32de1ed3be4e3aa441105e8998690ad62d";
const uazK500 = "9d5e3311a633848651199ee77671d64e2a09505522545d1243a6acc86471be7b";
const twoRoomLevel = "b0ad2a3f56dc9c62d8491716822784e10b1f80181473b3b7e3a5100915fdf7b3";

test("museum exposes the local exhibit editor without bundled game resources", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/", { waitUntil: "networkidle" });
  await expect(page.getByRole("link", { name: "Open exhibit editor" })).toHaveAttribute("href", "/museum/editor/");
  await page.getByRole("link", { name: "Open exhibit editor" }).click();
  await expect(page.getByRole("heading", { name: "Exhibit editor" })).toBeVisible();
  await expect(page.locator("[data-editor-workspace]")).toBeHidden();
  await expect(page.locator("[data-editor-status]")).toHaveText("Waiting for a JAR.");
  expect(await page.locator("[data-editor-jar]").getAttribute("value")).toBeNull();
});

test("local JAR drives room editing, inspection, validation, and JSON export", async ({ page, browserErrors: _browserErrors }) => {
  const jar = path.resolve("../_originals/nokia-n70_ru.jar");
  test.skip(!existsSync(jar), "original archives are intentionally not distributed");
  await page.goto("/museum/editor/?test=1", { waitUntil: "networkidle" });
  await page.locator("[data-editor-jar]").setInputFiles(jar);
  await expect(page.locator("[data-editor-workspace]")).toBeVisible({ timeout: 30_000 });
  await expect(page.locator(".editor-room")).not.toHaveCount(0);
  await expect(page.locator("[data-editor-status]")).toContainText("Loaded");
  await expect(page.locator("[data-editor-canvas]")).toHaveAttribute("data-render-ready", "true");
  await expect(page.locator("[data-editor-renderer]")).toHaveText(/webgl2|webgpu/);
  await expect(page.locator(".editor-room image")).toHaveCount(await page.locator(".editor-room").count());
  // Real-readback assertion instead of PNG serialization length: a flat
  // clear-only capture has one color and no pixels differing from the room
  // background (the most frequent color in the capture).
  const capture = await page.evaluate(async () => {
    const viewer = (window as typeof window & { __stalkerEditorViewer?: any }).__stalkerEditorViewer;
    if (!viewer) throw new Error("editor viewer handle was not published");
    const rgba: Uint8Array = await viewer.capture_thumbnail_rgba(160, 120);
    const histogram = new Map<number, number>();
    for (let index = 0; index < rgba.length; index += 4) {
      const color = (rgba[index] << 16) | (rgba[index + 1] << 8) | rgba[index + 2];
      histogram.set(color, (histogram.get(color) ?? 0) + 1);
    }
    return {
      distinctColors: histogram.size,
      foregroundPixels: rgba.length / 4 - Math.max(...histogram.values()),
    };
  });
  expect(capture.distinctColors).toBeGreaterThanOrEqual(8);
  expect(capture.foregroundPixels).toBeGreaterThan(1_000);

  const firstRoom = page.locator(".editor-room").first();
  await firstRoom.click();
  await expect(page.locator("[data-editor-snapshot]")).toContainText("camera");
  await page.locator("[data-editor-portal-start]").click();
  await page.locator("[data-editor-level]").selectOption("levels/l1");
  await expect(page.locator("[data-editor-status]")).toContainText("levels/l1");
  await page.locator(".editor-room").first().click();
  await page.locator("[data-editor-portal-end]").click();
  await page.locator("[data-editor-bookmark]").click();
  await page.locator("[data-editor-annotation]").click();
  await page.locator("[data-editor-validate]").click();
  await expect(page.locator("[data-editor-diagnostics]")).toHaveText("Valid exhibit document.");
  expect(await page.locator("[data-editor-json]").inputValue()).toContain("camera-1");
  expect(await page.locator("[data-editor-json]").inputValue()).toContain("note-1");
  expect(await page.locator("[data-editor-json]").inputValue()).toContain("portal-1");
  expect(await page.locator("[data-editor-json]").inputValue()).toContain("levels/l0");
  expect(await page.locator("[data-editor-json]").inputValue()).toContain("levels/l1");

  const download = page.waitForEvent("download");
  await page.locator("[data-editor-export]").click();
  expect((await download).suggestedFilename()).toBe("new-exhibit.json");
});

test("museum lists every recovered map and restores its browsing position", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/", { waitUntil: "networkidle" });
  const maps = page.locator("#built-maps [data-resource-card]");
  await expect(maps).toHaveCount(34);
  await expect(maps.locator(".resource-preview img")).toHaveCount(34);
  const anchor = maps.first();
  await anchor.scrollIntoViewIfNeeded();
  const expectedTop = (await anchor.boundingBox())?.y;
  if (expectedTop === undefined) throw new Error("map card has no layout box");
  expect(await page.evaluate(() => window.scrollY)).toBeGreaterThan(0);
  const sha256 = await anchor.getAttribute("data-resource-sha");
  await anchor.locator("a").first().click();
  await page.waitForURL(/\/museum\/[a-f0-9]{64}\//);
  await page.goBack({ waitUntil: "networkidle" });
  await expect(page.locator("#built-maps")).toBeVisible();
  const restored = page.locator(`[data-resource-sha="${sha256}"]`);
  await expect.poll(async () => (await restored.boundingBox())?.y).toBeCloseTo(expectedTop, 0);
});

test("level starts at the recovered player pose in fly mode", async ({ page, browserErrors: _browserErrors }) => {
  const { stage } = await openLevel(page, twoRoomLevel);
  const state = await levelCameraState(page);
  const recovered = await page.evaluate(async () => {
    const exhibit = document.querySelector<HTMLElement>("[data-level-exhibit]");
    const sets = JSON.parse(exhibit?.dataset.placementSets || "[]");
    const manifest = await (await fetch(sets[0].placement_url)).json();
    const section = manifest.sections.find((entry: any) => entry.index === manifest.initial_section_index);
    const viewpoint = section.viewpoints.find((entry: any) => entry.index === manifest.initial_viewpoint_index);
    return {
      section: manifest.initial_section_index,
      viewpoint: manifest.initial_viewpoint_index,
      position: viewpoint.camera.position,
      yaw: viewpoint.camera.yaw_degrees * Math.PI / 180,
    };
  });
  expect(state.mode).toBe("fly");
  state.position.forEach((value: number, index: number) =>
    expect(value).toBeCloseTo(recovered.position[index], 5));
  expect(state.yaw).toBeCloseTo(recovered.yaw, 5);
  await expect(stage).toHaveAttribute("data-active-level-section", String(recovered.section));
  await expect(stage).toHaveAttribute("data-active-level-viewpoint", String(recovered.viewpoint));
});

test("fly canvas clicks navigate, capture an unbounded pointer, and Escape leaves fly", async ({ page, browserErrors: _browserErrors }) => {
  const { stage, canvas } = await openLevel(page, twoRoomLevel);
  const box = await canvas.boundingBox();
  if (!box) throw new Error("level canvas has no layout box");
  const center = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  const before = await levelCameraState(page);
  const cosine = Math.cos(before.pitch);
  const forward = [
    -Math.sin(before.yaw) * cosine,
    -Math.cos(before.yaw) * cosine,
    -Math.sin(before.pitch),
  ];
  const signedMovement = (left: number[], right: number[]) => right
    .map((value, index) => (value - left[index]) * forward[index])
    .reduce((sum, value) => sum + value, 0);

  await page.mouse.click(center.x, center.y, { button: "left" });
  await expect.poll(() => page.evaluate(() => document.pointerLockElement?.tagName || null)).toBe("CANVAS");
  const afterForward = await levelCameraState(page);
  expect(signedMovement(before.position, afterForward.position)).toBeGreaterThan(0);

  await page.mouse.click(center.x, center.y, { button: "right" });
  const afterBackward = await levelCameraState(page);
  expect(signedMovement(afterForward.position, afterBackward.position)).toBeLessThan(0);

  await page.keyboard.press("Escape");
  await expect.poll(() => page.evaluate(() => document.pointerLockElement)).toBeNull();
  await expect.poll(async () => (await levelCameraState(page)).mode).toBe("orbit");
  await expect(stage.locator('[data-level-camera="orbit"]')).toHaveAttribute("aria-pressed", "true");
});

test("changing the exact level build preserves the fly camera", async ({ page, browserErrors: _browserErrors }) => {
  const { stage } = await openLevel(page, twoRoomLevel);
  const selector = stage.locator("[data-level-set]");
  await expect(selector.locator("option")).toHaveCount(2);
  const before = await page.evaluate(() => {
    const viewer = (window as any).__stalkerLevelViewer;
    const state = JSON.parse(viewer.camera_state_json());
    state.position = state.position.map((value: number, index: number) => value + [0.4, -0.2, 0.1][index]);
    state.yaw += 0.37;
    viewer.set_camera_state_json(JSON.stringify(state));
    return state;
  });
  await selector.selectOption("set-1");
  await page.waitForURL(/objects=set-1/);
  await expect(page.locator("[data-level-scene-stage]")).toHaveAttribute("data-viewer-ready", "true", { timeout: 60_000 });
  const after = await levelCameraState(page);
  expect(after.mode).toBe("fly");
  after.position.forEach((value: number, index: number) =>
    expect(value).toBeCloseTo(before.position[index], 5));
  expect(after.yaw).toBeCloseTo(before.yaw, 5);
  expect(after.pitch).toBeCloseTo(before.pitch, 5);
});

test("two-sided depth inspection is the default for every source format", async ({ page, browserErrors: _browserErrors }) => {
  const { host: z1Host } = await openViewer(page, grass);
  await expect(z1Host.locator("[data-back-faces]")).toHaveAttribute("aria-pressed", "true");
  expect(await page.evaluate(() => (window as any).__stalkerMuseumViewer.show_back_faces())).toBe(true);

  const { host: mascotHost } = await openViewer(page, countryHouse);
  await expect(mascotHost.locator("[data-back-faces]")).toHaveAttribute("aria-pressed", "true");
  expect(await page.evaluate(() => (window as any).__stalkerMuseumViewer.show_back_faces())).toBe(true);
});

test("texture variant switch preserves the inspection transform", async ({ page, browserErrors: _browserErrors }) => {
  const { host } = await openViewer(page, grass);
  await setPose(page, { yawOffset: 1.25, pitch: -0.2, distanceScale: 1.35 });
  const before = await cameraState(page);
  const selector = host.locator("[data-texture-set]");
  await expect(selector.locator("option")).toHaveCount(2);
  await selector.selectOption("set-1");
  await page.waitForURL(/textures=set-1/);
  await expect(page.locator("[data-rust-viewer]")).toHaveAttribute("data-viewer-ready", "true", { timeout: 30_000 });
  const after = await cameraState(page);
  expect(after.mode).toBe(before.mode);
  for (const field of ["yaw", "pitch", "distance"] as const) {
    expect(after[field]).toBeCloseTo(before[field], 5);
  }
  expect(after.target).toEqual(before.target);
});

test("same-name model versions are connected and preserve the inspection transform", async ({ page, browserErrors: _browserErrors }) => {
  const { host } = await openViewer(page, uazK750);
  await setPose(page, { yawOffset: 0.8, pitch: -0.25, distanceScale: 1.2 });
  const before = await cameraState(page);
  const selector = host.locator("[data-model-version]");
  await expect(selector.locator("option")).toHaveCount(2);
  await expect(page.locator("[data-model-version-link]")).toHaveCount(2);
  await expect(page.locator("[data-model-version-link]").first()).toHaveAttribute("href", new RegExp(uazK500));
  await expect(page.locator("[data-model-version-link]").last()).toHaveAttribute("href", new RegExp(uazK500));
  const targetOption = selector.locator(`option[value*="${uazK500}"]`);
  await expect(targetOption).toHaveCount(1);
  const targetValue = await targetOption.getAttribute("value");
  expect(targetValue).not.toBeNull();
  await selector.selectOption(targetValue!);
  await page.waitForURL(new RegExp(`/museum/${uazK500}/`));
  await expect(page.locator("[data-rust-viewer]")).toHaveAttribute("data-viewer-ready", "true", { timeout: 30_000 });
  const after = await cameraState(page);
  expect(after.mode).toBe(before.mode);
  for (const field of ["yaw", "pitch", "distance"] as const) {
    expect(after[field]).toBeCloseTo(before[field], 5);
  }
  expect(after.target).toEqual(before.target);
});

test("museum build lens crosses model hashes and preserves its camera", async ({ page, browserErrors: _browserErrors }) => {
  await openViewer(page, uazK750);
  await setPose(page, { yawOffset: -0.55, pitch: 0.3 });
  const before = await cameraState(page);
  const selector = page.locator("[data-museum-build]");
  await expect(selector.locator("option")).toHaveCount(47);
  await expect(selector.locator('option[value=""]')).toHaveText("all builds · complete dump");
  await selector.selectOption("sony-ericsson-k500_en.jar");
  await page.waitForURL(new RegExp(`/museum/${uazK500}/.*build=sony-ericsson-k500_en`));
  await expect(page.locator("[data-rust-viewer]")).toHaveAttribute("data-viewer-ready", "true", { timeout: 30_000 });
  await expect(page.locator("[data-museum-build]")).toHaveValue("sony-ericsson-k500_en.jar");
  const after = await cameraState(page);
  for (const field of ["yaw", "pitch", "distance"] as const) {
    expect(after[field]).toBeCloseTo(before[field], 5);
  }
  expect(after.target).toEqual(before.target);
});

test("small PNG starts centered at maximum useful zoom and reset restores it", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto(`/museum/${tinyPng}/?test=1`, { waitUntil: "networkidle" });
  const viewer = page.locator("[data-texture-viewer]");
  const image = viewer.locator("[data-texture]");
  const stage = viewer.locator(".texture-stage");
  await expect(image).toBeVisible();
  await expect(viewer.locator("[data-zoom]")).toHaveText("1600%");
  const centered = async () => {
    const imageBox = await image.boundingBox();
    const stageBox = await stage.boundingBox();
    if (!imageBox || !stageBox) throw new Error("texture boxes are unavailable");
    return {
      x: imageBox.x + imageBox.width / 2 - (stageBox.x + stageBox.width / 2),
      y: imageBox.y + imageBox.height / 2 - (stageBox.y + stageBox.height / 2),
    };
  };
  await expect.poll(async () => Math.abs((await centered()).x)).toBeLessThanOrEqual(1);
  await expect.poll(async () => Math.abs((await centered()).y)).toBeLessThanOrEqual(1);
  await viewer.locator('[data-action="out"]').click();
  await expect(viewer.locator("[data-zoom]")).toHaveText("800%");
  await viewer.locator('[data-action="reset"]').click();
  await expect(viewer.locator("[data-zoom]")).toHaveText("1600%");
});

test("oversized CSS canvas is aspect-clamped to the adapter limit", async ({ page, browserErrors: _browserErrors }) => {
  await page.setViewportSize({ width: 2_300, height: 1_350 });
  const { host, canvas } = await openViewer(page, grass);
  await host.evaluate((element) => {
    Object.assign((element as HTMLElement).style, {
      position: "fixed",
      inset: "0 auto auto 0",
      width: "2220px",
      height: "1290px",
      zIndex: "20",
    });
    window.dispatchEvent(new Event("resize"));
  });
  await expect.poll(() => canvas.evaluate((element) => [
    (element as HTMLCanvasElement).width,
    (element as HTMLCanvasElement).height,
  ])).not.toEqual([2_220, 1_290]);
  const [width, height, clientWidth, clientHeight] = await canvas.evaluate((element) => {
    const target = element as HTMLCanvasElement;
    return [target.width, target.height, target.clientWidth, target.clientHeight];
  });
  expect(width).toBeLessThanOrEqual(2_048);
  expect(height).toBeLessThanOrEqual(2_048);
  expect(clientWidth).toBe(2_220);
  expect(clientHeight).toBe(1_290);
  expect(width / height).toBeCloseTo(clientWidth / clientHeight, 2);
});
