import { test, expect, openViewer, setPose } from "./helpers";
import { existsSync, writeFileSync } from "node:fs";
import path from "node:path";

const woodReel = "1175ae798b6fe8de2c96bce1e2f348ff20491d9930f6c140bebf0c9dc00be854";
const woodTable = "26fc4d5e072553ca432a8a98e6edefd715888018e8283f8bbbb965aad65a6007";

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
});
