import { test, expect, openViewer, setPose, cameraState } from "./helpers";

// Chromium's WebGL2 SwiftShader adapter is unavailable in the browser-test
// environment. Firefox golden tests retain the WebGL2 pixel coverage; these
// renderer-independent viewer contracts run against the same Rust renderer
// through Chromium WebGPU.
const backend = "webgpu";
const grass = "15913695d01d2b3a1fbe9f102de8b35ae8daae0bb7c027f6ffac58d4f05f3825";
const countryHouse = "f53aa977ebab9ae27d41f5e3236cc5a56f57cf15ed77eb03d1dcca42a0e23c49";
const uazZ1 = "988885071bb84779b5532a019fe58fd92d4e264d0d1f81c7dd08d923afb5aaff";
const uazK750 = "0584ffd3b272773097d240d20c86ee32de1ed3be4e3aa441105e8998690ad62d";
const uazK500 = "9d5e3311a633848651199ee77671d64e2a09505522545d1243a6acc86471be7b";
const n70Fire = "ad458c0cc28831de242ab9d1cfc66f84c0fb96bbdc0388dc97d3017b1f5c0891";
const n70Glare = "bd45fa7a0afe8126dc4a15fc062588c97397a29a0d4c8b0e138537e5343f4d99";
const n70RedGlare = "f06302cdca0232f8e7a9ab5d6b5c23f5cb1281d480eacda8ebecae2bbfe24896";
const n70Character = "642315ad490375c0db7cce99069e75b66cc2b016185296eed14f15cac3940c06";
const mascotAk = "2b38edf03ab9838b0c7b812275074f9cd6ee6aba51d365f290bcd7a8a3e2324c";

test("a pending renderer keeps its prerendered exhibit visible without a loading cover", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  let releaseResource!: () => void;
  let markRequested!: () => void;
  const resourceReleased = new Promise<void>((resolve) => { releaseResource = resolve; });
  const resourceRequested = new Promise<void>((resolve) => { markRequested = resolve; });
  await page.route(`**/generated/blobs/${n70Character}`, async (route) => {
    markRequested();
    await resourceReleased;
    await route.continue();
  });

  await page.goto(`/museum/${n70Character}/?textures=set-0&test=1`, { waitUntil: "domcontentloaded" });
  await resourceRequested;
  const host = page.locator("[data-rust-viewer]");
  try {
    await expect(host.locator("[data-viewer-loading]")).toBeHidden();
    await expect(host.locator(".viewer-fallback")).toBeVisible();
    await expect(host).not.toHaveAttribute("data-viewer-ready", "true");
  } finally {
    releaseResource();
  }
  await expect(host).toHaveAttribute("data-viewer-ready", "true", { timeout: 30_000 });
  await expect(host.locator("[data-viewer-loading]")).toHaveCount(0);
  await expect(host.locator(".viewer-fallback")).toHaveCount(0);
});

test("the prerendered exhibit covers the canvas until Rust presents its first frame", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  await page.addInitScript(() => {
    const nativeRequestAnimationFrame = window.requestAnimationFrame.bind(window);
    const heldFrames: FrameRequestCallback[] = [];
    Object.assign(window, {
      __stalkerNativeRequestAnimationFrame: nativeRequestAnimationFrame,
      __stalkerHeldAnimationFrames: heldFrames,
    });
    window.requestAnimationFrame = (callback) => {
      heldFrames.push(callback);
      return heldFrames.length;
    };
  });
  await page.goto(`/museum/${n70Character}/?textures=set-0&test=1`, { waitUntil: "domcontentloaded" });
  const host = page.locator("[data-rust-viewer]");
  await expect.poll(() => page.evaluate(() => Boolean((window as any).__stalkerActiveMuseumViewer)), {
    timeout: 30_000,
  }).toBe(true);
  expect(await page.evaluate(() => (window as any).__stalkerActiveMuseumViewer.has_presented_frame())).toBe(false);
  await expect(host.locator(".viewer-fallback")).toBeVisible();
  expect(await host.locator(".viewer-fallback").evaluate((fallback) =>
    Number(getComputedStyle(fallback).zIndex))).toBeGreaterThan(
    await host.locator("canvas").evaluate((canvas) => Number(getComputedStyle(canvas).zIndex)),
  );

  await page.evaluate(() => {
    const window_ = window as any;
    const nativeRequestAnimationFrame = window_.__stalkerNativeRequestAnimationFrame;
    const heldFrames = window_.__stalkerHeldAnimationFrames.splice(0);
    window.requestAnimationFrame = nativeRequestAnimationFrame;
    heldFrames.forEach((callback: FrameRequestCallback) => nativeRequestAnimationFrame(callback));
  });
  await expect(host).toHaveAttribute("data-viewer-ready", "true", { timeout: 30_000 });
  expect(await page.evaluate(() => (window as any).__stalkerActiveMuseumViewer.has_presented_frame())).toBe(true);
  await expect(host.locator(".viewer-fallback")).toHaveCount(0);
});

test("two-sided depth inspection is the default for every source format", async ({ page, browserErrors: _browserErrors }) => {
  const { host: z1Host } = await openViewer(page, grass, "set-0", backend);
  await expect(z1Host.locator("[data-back-faces]")).toHaveAttribute("aria-pressed", "true");
  expect(await page.evaluate(() => (window as any).__stalkerMuseumViewer.show_back_faces())).toBe(true);

  const { host: mascotHost } = await openViewer(page, countryHouse, "set-0", backend);
  await expect(mascotHost.locator("[data-back-faces]")).toHaveAttribute("aria-pressed", "true");
  expect(await page.evaluate(() => (window as any).__stalkerMuseumViewer.show_back_faces())).toBe(true);
});

test("the combined model and texture selector keeps same-model textures resident", async ({ page, browserErrors: _browserErrors }) => {
  const { host } = await openViewer(page, grass, "set-0", backend);
  await setPose(page, { yawOffset: 1.25, pitch: -0.2, distanceScale: 1.35 });
  const before = await cameraState(page);
  await page.evaluate(() => {
    (window as any).__stalkerTexturePageToken = Math.random();
    (window as any).__stalkerTextureChanges = 0;
    document.querySelector("[data-rust-viewer]")?.addEventListener("stalker-texture-set-change", () => {
      (window as any).__stalkerTextureChanges += 1;
    });
  });
  const token = await page.evaluate(() => (window as any).__stalkerTexturePageToken);
  // The museum intentionally warms five exhibits in each direction during
  // idle time. Finish that unrelated work before observing the stricter
  // residency contract below; otherwise its late fetches are wrongly
  // attributed to the texture selector.
  await page.evaluate(async () => {
    const warm = (window as unknown as Record<string, Promise<unknown>>)
      .__stalkerMuseumAdjacentWarm;
    await warm;
  });
  const lateAssetRequests: string[] = [];
  page.on("request", (request) => {
    if (/\/(generated|wasm)\//.test(request.url())) lateAssetRequests.push(request.url());
  });
  const selector = host.locator("[data-model-variant]");
  const sameModelOptions = selector.locator(`option[data-resource="${grass}"]`);
  await expect(sameModelOptions).toHaveCount(2);
  await expect(host.locator("select[data-texture-set], select[data-model-version]")).toHaveCount(0);
  const targetValue = await selector.locator(
    `option[data-resource="${grass}"][data-material-set="set-1"]`,
  ).getAttribute("value");
  expect(targetValue).not.toBeNull();
  await selector.selectOption(targetValue!);
  await page.waitForURL(/textures=set-1/);
  expect(await page.evaluate(() => (window as any).__stalkerTexturePageToken)).toBe(token);
  expect(await page.evaluate(() => (window as any).__stalkerTextureChanges)).toBe(1);
  await expect(host).toHaveAttribute("data-active-texture-set", "set-1");
  await expect(host.locator("[data-viewer-loading]")).toHaveCount(0);
  const after = await cameraState(page);
  expect(after.mode).toBe(before.mode);
  for (const field of ["yaw", "pitch", "distance"] as const) {
    expect(after[field]).toBeCloseTo(before[field], 5);
  }
  expect(after.target).toEqual(before.target);
  expect(lateAssetRequests).toEqual([]);
});

test("N70 fire and glow exhibits preserve recovered presentation boundaries", async ({ page, browserErrors: _browserErrors }) => {
  for (const [sha, duration] of [[n70Fire, 1_000], [n70Glare, 0], [n70RedGlare, 0]] as const) {
    const record = await page.request.get(`/generated/resources/${sha}.json`);
    expect(record.ok()).toBe(true);
    const resource = await record.json();
    expect(resource.preview_url).toMatch(/snapshot-set-0\.png$/);
    const sceneAsset = resource.derivatives.find((asset: { kind: string }) =>
      asset.kind === "application/vnd.stalker.scene+json");
    expect(sceneAsset).toBeTruthy();
    const sceneResponse = await page.request.get(`/${sceneAsset.url}`);
    expect(sceneResponse.ok()).toBe(true);
    const scene = await sceneResponse.json();
    expect(scene.primitives).toHaveLength(2);
    expect(scene.primitives.every((primitive: { sprite?: { camera_aligned: boolean } }) =>
      primitive.sprite?.camera_aligned === false)).toBe(true);
    const { host } = await openViewer(page, sha, "set-0", backend, "effect");
    await expect(host).toHaveAttribute("data-format", "scene");
    await expect(page.locator("details.sprite-source-sheet")).toHaveCount(0);
    expect(await page.evaluate(() => (window as any).__stalkerMuseumViewer.renderer_backend())).toBe(backend);
    expect(await page.evaluate(() => (window as any).__stalkerMuseumViewer.animation_duration_ms()))
      .toBe(duration);
  }
});

test("standalone MBAC weapons stay static", async ({ page, browserErrors: _browserErrors }) => {
  const { host } = await openViewer(page, mascotAk, "set-0", backend);
  await expect(host).toHaveAttribute("data-blob", /inspection-scene-v1\.json$/);
  expect(await page.evaluate(() => (window as any).__stalkerMuseumViewer.animation_duration_ms())).toBe(0);
  await expect(host.locator("[data-animation-controls]")).toBeHidden();
  await expect(page.locator(".resource-facts", { hasText: "animation track" })).toHaveCount(0);

  const resource = await (await page.request.get(`/generated/resources/${mascotAk}.json`)).json();
  const levelScene = resource.derivatives.find((asset: { url: string }) =>
    asset.url.endsWith("/scene-v1.json"));
  const scene = await (await page.request.get(`/${levelScene.url}`)).json();
  expect(scene.animation_duration_ms).toBeGreaterThan(0);
  expect(scene.skeleton.action).not.toBeNull();
});

test("an M3G character viewer parses the original M3G payload", async ({ page, browserErrors: _browserErrors }) => {
  const { host } = await openViewer(page, n70Character, "set-0", backend);
  await expect(host).toHaveAttribute("data-format", "m3g");
  await expect(host).toHaveAttribute("data-blob", new RegExp(`/generated/blobs/[0-9a-f]{64}$`));
  expect(await page.evaluate(() => (window as any).__stalkerMuseumViewer.renderer_backend())).toBe(backend);
});

test("the combined model and texture selector preserves cross-format inspection transforms", async ({ page, browserErrors: _browserErrors }) => {
  const footprint = () => page.evaluate(async () => {
    const viewer = (window as any).__stalkerMuseumViewer;
    const width = 240;
    const height = 180;
    const rgba: Uint8Array = await viewer.capture_thumbnail_rgba(width, height);
    const histogram = new Map<number, number>();
    for (let offset = 0; offset < rgba.length; offset += 4) {
      const color = (rgba[offset] << 16) | (rgba[offset + 1] << 8) | rgba[offset + 2];
      histogram.set(color, (histogram.get(color) ?? 0) + 1);
    }
    const background = [...histogram].sort((left, right) => right[1] - left[1])[0][0];
    let minimumX = width;
    let minimumY = height;
    let maximumX = -1;
    let maximumY = -1;
    for (let pixel = 0; pixel < width * height; pixel += 1) {
      const offset = pixel * 4;
      const color = (rgba[offset] << 16) | (rgba[offset + 1] << 8) | rgba[offset + 2];
      if (color === background) continue;
      const x = pixel % width;
      const y = Math.floor(pixel / width);
      minimumX = Math.min(minimumX, x);
      minimumY = Math.min(minimumY, y);
      maximumX = Math.max(maximumX, x);
      maximumY = Math.max(maximumY, y);
    }
    return {
      width: maximumX - minimumX + 1,
      height: maximumY - minimumY + 1,
    };
  });

  const { host } = await openViewer(page, uazZ1, "set-0", backend);
  await setPose(page, { yawOffset: 0.8, pitch: -0.25, distanceScale: 1.2 });
  const before = await cameraState(page);
  const beforeFootprint = await footprint();
  const selector = host.locator("[data-model-variant]");
  await expect(selector.locator("option")).toHaveCount(4);
  const orderedVariants = await selector.locator("option").allTextContents();
  expect(orderedVariants.slice(0, 2).every((label) => label.startsWith("Z1 · Nokia/Samsung"))).toBe(true);
  expect(orderedVariants.slice(2).every((label) => label.startsWith("Mascot MBAC · Sony Ericsson"))).toBe(true);
  expect(await selector.locator("option").evaluateAll((options) => options.map((option) =>
    option.getAttribute("data-resource")))).toEqual([uazZ1, uazZ1, uazK500, uazK750]);
  await expect(selector.locator(`option[data-resource="${uazZ1}"]`)).toHaveCount(2);
  await expect(selector.locator(`option[value*="${uazZ1}"]`).first()).toContainText("Z1 · Nokia/Samsung");
  await expect(selector.locator(`option[value*="${uazK750}"]`)).toContainText("Mascot MBAC · Sony Ericsson");
  await expect(host.locator("select[data-texture-set], select[data-model-version]")).toHaveCount(0);
  const targetOption = selector.locator(`option[value*="${uazK500}"]`);
  await expect(targetOption).toHaveCount(1);
  const targetValue = await targetOption.getAttribute("value");
  expect(targetValue).not.toBeNull();
  await selector.selectOption(targetValue!);
  await page.waitForURL(new RegExp(`/museum/${uazK500}/`));
  await expect(page.locator("[data-rust-viewer]")).toHaveAttribute("data-viewer-ready", "true", { timeout: 30_000 });
  const after = await cameraState(page);
  const afterFootprint = await footprint();
  expect(after.mode).toBe(before.mode);
  for (const field of ["yaw", "pitch", "distance"] as const) {
    expect(after[field]).toBeCloseTo(before[field], 5);
  }
  expect(after.target).toEqual(before.target);
  // These source files use different fixed-point encodings, but the selector
  // presents them in one coordinate space. With the same camera, neither
  // model may collapse into the distance by the old 40.96 scale ratio.
  expect(afterFootprint.width / beforeFootprint.width).toBeGreaterThan(0.75);
  expect(afterFootprint.width / beforeFootprint.width).toBeLessThan(1.25);
  expect(afterFootprint.height / beforeFootprint.height).toBeGreaterThan(0.75);
  expect(afterFootprint.height / beforeFootprint.height).toBeLessThan(1.25);

  const bounds = await page.evaluate(async ([z1, mbac]) => Promise.all([z1, mbac].map(async (sha) =>
    (await (await fetch(`/generated/derived/${sha}/scene-v1.json`)).json()).bounds,
  )), [uazZ1, uazK500]);
  for (const field of ["minimum", "maximum", "center"] as const) {
    for (let axis = 0; axis < 3; axis += 1) {
      expect(bounds[0][field][axis]).toBeCloseTo(bounds[1][field][axis], 5);
    }
  }
  expect(bounds[0].radius).toBeCloseTo(bounds[1].radius, 5);
});

test("oversized CSS canvas is aspect-clamped to the adapter limit", async ({ page, browserErrors: _browserErrors }) => {
  await page.setViewportSize({ width: 2_300, height: 1_350 });
  const { host, canvas } = await openViewer(page, grass, "set-0", backend);
  await host.evaluate((element) => {
    Object.assign((element as HTMLElement).style, {
      position: "fixed",
      inset: "0 auto auto 0",
      width: "10000px",
      height: "6000px",
      zIndex: "20",
    });
    // Flush the style write before the synthetic window resize. Otherwise the
    // WASM listener can read the previous 2300px layout while the assertions
    // immediately below observe the new 10000px CSS box.
    void (element as HTMLElement).clientWidth;
    window.dispatchEvent(new Event("resize"));
  });
  await expect.poll(() => canvas.evaluate((element) => {
    const target = element as HTMLCanvasElement;
    return target.clientWidth === 10_000
      && target.clientHeight === 6_000
      && target.width < target.clientWidth
      && Math.abs(target.width / target.height - target.clientWidth / target.clientHeight) < 0.005;
  })).toBe(true);
  const [width, height, clientWidth, clientHeight] = await canvas.evaluate((element) => {
    const target = element as HTMLCanvasElement;
    return [target.width, target.height, target.clientWidth, target.clientHeight];
  });
  expect(width).toBeLessThan(clientWidth);
  expect(height).toBeLessThan(clientHeight);
  expect(clientWidth).toBe(10_000);
  expect(clientHeight).toBe(6_000);
  expect(width / height).toBeCloseTo(clientWidth / clientHeight, 2);
});
