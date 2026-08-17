import {
  test,
  expect,
  openLevel,
  openViewer,
  setPose,
  cameraState,
  levelCameraState,
} from "./helpers";

const grass = "15913695d01d2b3a1fbe9f102de8b35ae8daae0bb7c027f6ffac58d4f05f3825";
const countryHouse = "f53aa977ebab9ae27d41f5e3236cc5a56f57cf15ed77eb03d1dcca42a0e23c49";
const tinyPng = "1b4514ce5ac6902005648c3c4f2224657028b34c127005ea5bef119fac271184";
const uazK750 = "0584ffd3b272773097d240d20c86ee32de1ed3be4e3aa441105e8998690ad62d";
const uazK500 = "9d5e3311a633848651199ee77671d64e2a09505522545d1243a6acc86471be7b";
const twoRoomLevel = "b0ad2a3f56dc9c62d8491716822784e10b1f80181473b3b7e3a5100915fdf7b3";
// The 2D editions' character sheets: seven subjects repeated at several
// uniform scales, which is what their `d` sprite tables lay out.
const characterSheet = "3d9a8c77ec73e152793d7fbe909239ddf38c7166b63f15630868ae0218152fc4";
const lowEndCharacterSheet = "56e812cf588e3425d4055ef008c804c6ca58bc9789c558470a3e723e0094aee9";
// One Mascot model name, both of its payloads: 256x256 atlas (K750 builds) and
// 196x196 atlas (the other seven Sony Ericsson builds).
const woodTableK750 = "26fc4d5e072553ca432a8a98e6edefd715888018e8283f8bbbb965aad65a6007";
const woodTableK500 = "b1dd5fce16c659bac46645151ebe87da62b82ded7b7184023390e973c46845e3";

test("each model is listed once and a build lens picks that build's payload", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/", { waitUntil: "networkidle" });
  // Both WoodTable payloads keep their own page; the listing shows one card,
  // opening on the larger atlas.
  const grouped = page.locator(`[data-resource-sha="${woodTableK750}"]`);
  await expect(grouped).toHaveCount(1);
  await expect(page.locator(`[data-resource-sha="${woodTableK500}"]`)).toHaveCount(0);
  const models = page.locator('#type-model-mascot-mbac [data-resource-card]');
  await expect(models).toHaveCount(82);
  const cardHref = () => grouped.locator("a").first().getAttribute("href");
  expect(await cardHref()).toContain(woodTableK750);

  const selector = page.locator("[data-museum-index-build]");
  await selector.selectOption("sony-ericsson-k300_en.jar");
  await expect.poll(cardHref).toContain(woodTableK500);
  expect(await cardHref()).toContain("build=sony-ericsson-k300_en.jar");

  await selector.selectOption("sony-ericsson-k750_en.jar");
  await expect.poll(cardHref).toContain(woodTableK750);
  // A build that ships no Mascot models hides the whole group rather than
  // linking cards it does not contain.
  await selector.selectOption("nokia-n70_ru.jar");
  await expect(page.locator("#type-model-mascot-mbac")).toBeHidden();
});

test("resource-kind tallies count what the build lens is showing", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/", { waitUntil: "networkidle" });
  const heading = (kind: string) => page.locator(`[data-museum-resource-group="${kind}"] h2 [data-museum-kind-count]`);
  const indexEntry = (kind: string) => page.locator(`[data-museum-kind-link="${kind}"]`);
  const visibleCards = (kind: string) =>
    page.locator(`[data-museum-resource-group="${kind}"] [data-resource-card]:not([hidden])`);

  // Whole corpus: 21 unique MIDI payloads across all 46 builds.
  await expect(heading("audio/midi")).toHaveText("21");
  await expect(indexEntry("audio/midi").locator("[data-museum-kind-count]")).toHaveText("21");

  // lg-c1100_ru ships 26 PNGs, 4 MIDIs and one `custom/data` blob, and no
  // Mascot models at all. Every tally must say so, not repeat the corpus
  // total.
  await page.locator("[data-museum-index-build]").selectOption("lg-c1100_ru.jar");
  await expect(heading("audio/midi")).toHaveText("4");
  await expect(indexEntry("audio/midi").locator("[data-museum-kind-count]")).toHaveText("4");
  await expect(visibleCards("audio/midi")).toHaveCount(4);
  await expect(heading("image/png")).toHaveText("26");
  await expect(visibleCards("image/png")).toHaveCount(26);
  await expect(heading("custom/data")).toHaveText("1");
  // An index entry whose section is empty under the lens leaves with it.
  await expect(indexEntry("model/mascot-mbac")).toBeHidden();

  // Clearing the lens restores the corpus totals.
  await page.locator("[data-museum-index-build]").selectOption("");
  await expect(heading("audio/midi")).toHaveText("21");
  await expect(indexEntry("model/mascot-mbac")).toBeVisible();
});

test("a build with no 3D payload is presented as the 2D sprite edition", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/", { waitUntil: "networkidle" });
  const lede = page.locator("[data-museum-build-lede]");
  await expect(lede).toBeHidden();

  const selector = page.locator("[data-museum-index-build]");
  await selector.selectOption("motorola-e398_en.jar");
  await expect(lede).toBeVisible();
  await expect(lede).toContainText("custom-general lineage");
  await expect(lede).toContainText("2D sprite edition");
  await expect(lede).toContainText("33 images");
  await expect(lede).toContainText("1 data pack");
  // The empty 3D shelves stay hidden; nothing about the build reads as broken.
  await expect(page.locator("#type-model-m3g")).toBeHidden();
  await expect(page.locator("#built-maps")).toBeHidden();

  // A build that does carry 3D payloads gets a plain inventory instead.
  await selector.selectOption("nokia-n70_ru.jar");
  await expect(lede).toContainText("m3g lineage");
  await expect(lede).not.toContainText("2D sprite edition");
});

test("the build's sprite table identifies an anonymous image", async ({ page, browserErrors: _browserErrors }) => {
  // The same payload is `i5.png` in lg-m4410 and `i13.png` in motorola-e398,
  // which is exactly why the identification has to follow the build lens.
  await page.goto(`/museum/${characterSheet}/?build=lg-m4410_en.jar`, { waitUntil: "networkidle" });
  const summary = page.locator("[data-sprite-atlas-summary]");
  await expect(summary).toContainText("image slot 5");
  await expect(summary).toContainText("sprite sheet");
  await expect(summary).toContainText("28 crops");
  await expect(summary).toContainText("4 scale tiers of 7 crops");
  const outlines = page.locator("[data-texture-crops] span");
  await expect(outlines).toHaveCount(28);
  await expect(page.locator("[data-texture-crops]")).toBeHidden();
  await page.locator("[data-texture-crops-toggle]").click();
  await expect(page.locator("[data-texture-crops]")).toBeVisible();

  await page.goto(`/museum/${characterSheet}/?build=motorola-e398_en.jar`, { waitUntil: "networkidle" });
  await expect(summary).toContainText("image slot 13");
  await expect(summary).toContainText("4 scale tiers of 7 crops");

  // The low-end sheet is the same idea at three scales of seven subjects.
  await page.goto(`/museum/${lowEndCharacterSheet}/?build=lg-c1100_ru.jar`, { waitUntil: "networkidle" });
  await expect(summary).toContainText("image slot 16");
  await expect(summary).toContainText("21 crops");
  await expect(summary).toContainText("3 scale tiers of 7 crops");
  await expect(page.locator("[data-texture-crops] span")).toHaveCount(21);
});

test("museum lists every recovered map and restores its browsing position", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/", { waitUntil: "networkidle" });
  const maps = page.locator("#built-maps [data-resource-card]");
  await expect(maps).toHaveCount(34);
  await expect(maps.locator(".resource-preview img")).toHaveCount(34);
  // Map order, not spelling order: the levels are `l0`..`l16` unpadded, so a
  // plain text sort would list `l1, l10, .., l16, l2`. Each name appears twice
  // because two byte-distinct payloads survive per level.
  expect(await maps.locator("h2").allInnerTexts()).toEqual(
    Array.from({ length: 17 }, (_, index) => [`l${index}`, `l${index}`]).flat(),
  );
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

// `Lights.m3g`: ten JSR-184 lights and no geometry at all.
const lightPalette = "dbdd8302b00dcf6c08ef0f656c4933c82eeb85d2e2aeda983aeb5a95e31232e2";

test("a geometry-free M3G palette is presented as its light table", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto(`/museum/${lightPalette}/`, { waitUntil: "networkidle" });
  // There is nothing to rasterize, so the exhibit is the recovered table
  // rather than an empty 3D canvas.
  await expect(page.locator("[data-rust-viewer]")).toHaveCount(0);
  const cards = page.locator(".light-card");
  await expect(cards).toHaveCount(10);

  // Attenuation is per light, not one value for the file.
  await expect(cards.nth(0)).toContainText("0, 0.7, 0");
  await expect(cards.nth(3)).toContainText("1, 0, 0");
  // The one spot light states its cone; the omni lights do not.
  await expect(cards.nth(5)).toContainText("spot");
  await expect(cards.nth(5)).toContainText("60° · exponent 0.5");
  await expect(cards.nth(0)).not.toContainText("cone");

  // The recovered pairings, as room sharing rather than as assertion: the
  // animated amber light shares every room it is placed in with the fire
  // sprite, and the acid-green light with the acid pool mesh.
  // `toContainText` reads concatenated text content, and a `dt` runs straight
  // into its `dd` there; the grid supplies the visual gap.
  await expect(cards.nth(1)).toContainText(/animated\s*colour, intensity/);
  await expect(cards.nth(1)).toContainText("sfire1.png [10] 7/7");
  await expect(cards.nth(8)).toContainText("GreenAcid1_00.z1 [98] 9/9");
  await expect(page.locator(".museum-panel")).toContainText("155 placements across 91 sections in 17 levels");
});
