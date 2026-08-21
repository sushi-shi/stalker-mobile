import {
  test,
  expect,
  openViewer,
  openLevel,
  setPose,
  levelCameraState,
  numericAttribute,
} from "./helpers";
import { existsSync, writeFileSync } from "node:fs";
import path from "node:path";
import type { Page } from "@playwright/test";

const woodReel = "1175ae798b6fe8de2c96bce1e2f348ff20491d9930f6c140bebf0c9dc00be854";
const woodTable = "26fc4d5e072553ca432a8a98e6edefd715888018e8283f8bbbb965aad65a6007";
const woodTableLow = "b1dd5fce16c659bac46645151ebe87da62b82ded7b7184023390e973c46845e3";
const twoRoomLevel = "b0ad2a3f56dc9c62d8491716822784e10b1f80181473b3b7e3a5100915fdf7b3";
const connectedGrassLevel = "2160ff74ae96131015618e0a340d5b2b11279189a0bd99fefd98c561ccabdae0";
const skyDepthLevel = "b0f75e64cb76ba2287781bf90be8cfb524b31f79b784df8d83a6c3d8101a437e";
const objectDepthLevel = "29edaf0c1ca9638f44c1b5dd523d3ecc25003cbcb818386fac0101ca5ffbd611";

test("museum next reuses its WebGPU device", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  await openViewer(page, woodTable, "set-0", "webgpu");
  const itemName = page.locator("[data-viewer-item-name]");
  await expect(itemName).toHaveText("WoodTable1_00.mbac");
  const itemNameBox = await itemName.boundingBox();
  const orbitBox = await page.locator('[data-camera="orbit"]').boundingBox();
  expect(itemNameBox?.y).toBeLessThan(orbitBox?.y ?? 0);
  const next = page.locator("[data-museum-next]");
  await expect(next).toHaveAttribute("href", new RegExp(`/museum/${woodTableLow}/`));
  const nextHref = await next.getAttribute("href");
  if (!nextHref) throw new Error("next exhibit has no URL");
  await expect(page.locator("html")).toHaveClass(/museum/);
  expect(await page.locator("html").evaluate((root) => ({
    root: getComputedStyle(root).backgroundColor,
    transition: getComputedStyle(root, "::view-transition").backgroundColor,
    oldDuration: getComputedStyle(root, "::view-transition-old(root)").animationDuration,
    newDuration: getComputedStyle(root, "::view-transition-new(root)").animationDuration,
  }))).toEqual({
    root: "rgb(13, 15, 13)",
    transition: "rgb(5, 6, 5)",
    oldDuration: "0s",
    newDuration: "0s",
  });
  await expect.poll(() => page.evaluate(async (href) => {
    const url = new URL(href, window.location.href).href;
    const pages = (window as unknown as Record<string, Map<string, Promise<unknown>>>)
      .__stalkerMuseumWarmedPages;
    const preload = pages?.get(url);
    if (!preload) return false;
    await preload;
    return true;
  }, nextHref)).toBe(true);

  const before = await page.evaluate(() => {
    (window as unknown as Record<string, unknown>).__museumWindowToken = {};
    const viewer = (window as unknown as Record<string, any>).__stalkerActiveMuseumViewer;
    return viewer.renderer_device_id();
  });
  await next.click();
  await expect(page).toHaveURL(new RegExp(`/museum/${woodTableLow}/`));
  await expect(page.locator("[data-rust-viewer]")).toHaveAttribute("data-viewer-ready", "true", {
    timeout: 30_000,
  });
  const after = await page.evaluate(() => {
    const values = window as unknown as Record<string, any>;
    return {
      device: values.__stalkerActiveMuseumViewer.renderer_device_id(),
      sameWindow: Boolean(values.__museumWindowToken),
    };
  });
  expect(after.sameWindow).toBe(true);
  expect(after.device).toBe(before);
  await expect(page.locator("[data-viewer-item-name]")).toHaveText("WoodTable1_00.mbac");
});

test("M3G connected grass plots have no raster seam", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  const { stage, canvas } = await openLevel(
    page,
    connectedGrassLevel,
    "build=nokia-n70.jar&test=1",
  );
  await page.evaluate(() => {
    const viewer = (window as unknown as Record<string, any>).__stalkerLevelViewer;
    viewer.set_animation_playing(false);
    viewer.set_camera_state_json(JSON.stringify({
      mode: "fly",
      target: [-7.2, 0.2, -9],
      position: [-7.2, 1, -5],
      yaw: 0,
      pitch: 0.22,
      distance: 4,
    }));
  });
  await stage.locator(".viewer-toolbar, .fly-hint").evaluateAll((nodes) => {
    nodes.forEach((node) => ((node as HTMLElement).style.visibility = "hidden"));
  });
  await page.evaluate(() => new Promise<void>((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => {
      requestAnimationFrame(() => resolve());
    }));
  }));
  await expect(canvas).toHaveScreenshot("m3g-connected-grass.png");
});

test("M3G level skies stay behind trees protruding through the sky box", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  const { stage, canvas } = await openLevel(
    page,
    skyDepthLevel,
    "build=nokia-n70.jar&section=7&viewpoint=0&test=1",
  );
  await stage.locator(".viewer-toolbar, .fly-hint").evaluateAll((nodes) => {
    nodes.forEach((node) => ((node as HTMLElement).style.visibility = "hidden"));
  });
  await page.evaluate(() => new Promise<void>((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
  }));
  await expect(canvas).toHaveScreenshot("m3g-sky-behind-trees.png");
});

test("M3G l4s9 keeps barrels, cover, and bandits in per-pixel depth", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  const { stage, canvas } = await openLevel(
    page,
    objectDepthLevel,
    "build=nokia-n70.jar&section=9&viewpoint=0&test=1",
  );
  await stage.locator(".viewer-toolbar, .fly-hint").evaluateAll((nodes) => {
    nodes.forEach((node) => ((node as HTMLElement).style.visibility = "hidden"));
  });
  await page.evaluate(() => new Promise<void>((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
  }));
  await expect(canvas).toHaveScreenshot("m3g-l4s9-object-depth.png");
});
const armedMascotLevel = "2ef57b40bfa289caec008cab55825721b4329ef8a6bcab06400191c956f19da3";
const mascotAk = "2b38edf03ab9838b0c7b812275074f9cd6ee6aba51d365f290bcd7a8a3e2324c";
const mascotAkK750 = "49f5d8290f44dbc1db8b8808522c3afdc77b3bd063014c4f227b17c243f82110";
const mascotGroza = "7fcd0b02ffa6d9decc69b4b40516c215e87b3a63a31e924e8bf8a31f77ba1831";
const mascotGrozaK750 = "758c608a7a2eb41e818f812fe3b53fa6552fc980eff03bdf98097aee64b49ef8";
const m3gFire = "b3c93cbef9893bbb00b9f4279f0b854ff75c4f0f6db8e3441517d070a8853cd9";
const m3gGlare = "bd45fa7a0afe8126dc4a15fc062588c97397a29a0d4c8b0e138537e5343f4d99";
const m3gRedGlare = "f06302cdca0232f8e7a9ab5d6b5c23f5cb1281d480eacda8ebecae2bbfe24896";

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

test("WebGPU keeps standalone MBAC weapons static", async ({ page, browserErrors: _browserErrors }) => {
  const { host } = await openViewer(page, mascotAk, "set-0", "webgpu");
  expect(await page.evaluate(() =>
    (window as unknown as Record<string, any>).__stalkerMuseumViewer.animation_duration_ms())).toBe(0);
  await expect(host.locator("[data-animation-controls]")).toBeHidden();
  const framing = await page.evaluate(async (sha) => {
    const response = await fetch(`/generated/derived/${sha}/scene-v1.json`);
    const scene = await response.json();
    const viewer = (window as unknown as Record<string, any>).__stalkerMuseumViewer;
    return {
      boundsMinimum: scene.bounds.minimum as number[],
      boundsMaximum: scene.bounds.maximum as number[],
      cameraTarget: JSON.parse(viewer.camera_state_json()).target as number[],
      cameraPitch: JSON.parse(viewer.camera_state_json()).pitch as number,
    };
  }, mascotAk);
  expect(framing.cameraTarget).toHaveLength(3);
  // The scene bounds cover the full authored animation sweep. A standalone
  // weapon is frozen at frame zero and the viewer deliberately orbits that
  // posed weapon instead of the invisible sweep centre.
  for (let axis = 0; axis < 3; axis += 1) {
    expect(framing.cameraTarget[axis]).toBeGreaterThanOrEqual(framing.boundsMinimum[axis]);
    expect(framing.cameraTarget[axis]).toBeLessThanOrEqual(framing.boundsMaximum[axis]);
  }
  expect(framing.cameraPitch).toBeCloseTo(0, 5);
  const capture = await captureViewer(page, "__stalkerMuseumViewer", 160, 200);
  expect(capture.foregroundPixels).toBeGreaterThan(0);
});

test("WebGPU renders the M3G fire and glare effects", async ({ page, browserErrors: _browserErrors }) => {
  for (const [sha, duration] of [[m3gFire, 1_000], [m3gGlare, 0], [m3gRedGlare, 0]] as const) {
    await openViewer(page, sha, "set-0", "webgpu");
    expect(await page.evaluate(() =>
      (window as unknown as Record<string, any>).__stalkerMuseumViewer.animation_duration_ms()))
      .toBe(duration);
    const presentation = await page.evaluate(async (resourceSha) => {
      const scene = await (await fetch(`/generated/derived/${resourceSha}/scene-v1.json`)).json();
      return {
        primitiveCount: scene.primitives.length,
        fixedPlanes: scene.primitives.every((primitive: any) =>
          primitive.sprite && primitive.sprite.camera_aligned === false),
      };
    }, sha);
    expect(presentation).toEqual({ primitiveCount: 2, fixedPlanes: true });
    const capture = await captureViewer(page, "__stalkerMuseumViewer", 160, 200);
    expect(capture.foregroundPixels).toBeGreaterThan(0);
  }
});

test("WebGPU keeps Sony Ericsson Mascot weapons attached in a level", async ({ page, browserErrors: _browserErrors }) => {
  const { canvas } = await openLevel(
    page,
    armedMascotLevel,
    "objects=mascot:set-0&section=0&viewpoint=0&test=1",
  );
  await page.evaluate(() => {
    const viewer = (window as unknown as Record<string, any>).__stalkerLevelViewer;
    viewer.set_animation_playing(false);
    viewer.set_animation_time_ms(0);
    const camera = JSON.parse(viewer.camera_state_json());
    camera.mode = "fly";
    camera.position = [-0.15, -0.0196, 0.025];
    camera.yaw = -Math.PI / 2;
    camera.pitch = 0.1;
    viewer.set_camera_state_json(JSON.stringify(camera));
    document.querySelectorAll<HTMLElement>(".viewer-toolbar,.fly-hint").forEach((node) => {
      node.style.visibility = "hidden";
    });
  });
  await page.evaluate(() => new Promise<void>((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
  }));
  await expect(canvas).toHaveScreenshot("mascot-level-armed-enemies.png");
});

// The shared character model, whose payload every M3G build carries.
const characterModel = "642315ad490375c0db7cce99069e75b66cc2b016185296eed14f15cac3940c06";

const selectCharacterMaterialSet = async (page: Page, materialSet: string) => {
  const selector = page.locator("[data-model-variant]");
  const option = selector.locator(
    `option:not([hidden])[data-resource="${characterModel}"][data-material-set="${materialSet}"]`,
  );
  const value = await option.getAttribute("value");
  if (!value) throw new Error(`character exhibit has no ${materialSet} model/material option`);
  await selector.selectOption(value);
};

const settleCharacter = async (page: Page) => {
  const host = page.locator("[data-rust-viewer]");
  await expect
    .poll(async () => {
      if (await host.getAttribute("data-viewer-error")) return "error";
      return await host.getAttribute("data-viewer-ready") === "true" ? "ready" : "pending";
    }, { timeout: 30_000 })
    .toBe("ready");
  await page.evaluate(() => {
    const viewer = (window as unknown as Record<string, any>).__stalkerMuseumViewer;
    viewer.set_animation_playing(false);
  });
  return host;
};

const openCharacter = async (page: Page, build: string) => {
  const query = build ? `build=${build}&test=1` : "test=1";
  await page.goto(`/museum/${characterModel}/?${query}`, { waitUntil: "networkidle" });
  return settleCharacter(page);
};

test("WebGPU opens pers.m3g weapon nodes without a character", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/", { waitUntil: "networkidle" });
  await page.evaluate((resource) => {
    const staleState = JSON.stringify({
      mode: "orbit",
      target: [999, 999, 999],
      position: [999, 999, 1001],
      yaw: 0,
      pitch: 0,
      distance: 2,
    });
    sessionStorage.setItem(`stalker-museum-camera:${resource}`, staleState);
    sessionStorage.setItem(`stalker-museum-camera:${resource}:node-22`, staleState);
  }, characterModel);
  await page.goto(`/museum/${characterModel}/?build=nokia-n70.jar&node=22&test=1`, {
    waitUntil: "networkidle",
  });
  const host = await settleCharacter(page);
  await expect(host.locator("[data-character-control]:visible")).toHaveCount(0);
  await expect(host.locator("[data-node-control], [data-model-node]")).toHaveCount(0);
  await expect(host.locator("[data-animation-controls]")).toBeHidden();
  await expect(page.locator("[data-m3g-animation]:visible")).toHaveCount(0);
  const meshVariants = host.locator("[data-model-variant]");
  const visibleMeshVariants = meshVariants.locator("option:not([hidden])");
  await expect(visibleMeshVariants).toHaveCount(4);
  expect(await visibleMeshVariants.evaluateAll((options) => options.map((option) => [
    option.getAttribute("data-resource"),
    option.getAttribute("data-material-set"),
  ]))).toEqual([
    [characterModel, "set-0"],
    [characterModel, "set-2"],
    [mascotAk, "set-0"],
    [mascotAkK750, "set-0"],
  ]);
  await expect(visibleMeshVariants.first()).toHaveAttribute("data-material-sets", "set-0 set-1");
  await expect(visibleMeshVariants.first()).toContainText("128×128");
  await expect(visibleMeshVariants.first()).not.toContainText("16×16");
  await expect(visibleMeshVariants.first()).not.toContainText("1×1");
  expect((await visibleMeshVariants.allTextContents()).slice(0, 2).every((label) =>
    label.startsWith("M3G · Nokia/Samsung"))).toBe(true);
  expect((await visibleMeshVariants.allTextContents()).slice(2).every((label) =>
    label.startsWith("Mascot MBAC · Sony Ericsson"))).toBe(true);
  await expect(page.locator("[data-viewer-item-name]")).toHaveText("AK-47");
  await expect(page).toHaveTitle("AK-47 · Museum");
  await expect(page.locator("[data-museum-previous]")).toHaveAttribute(
    "href",
    new RegExp(`/museum/${characterModel}/\\?build=nokia-n70\\.jar&test=1$`),
  );
  await expect(page.locator("[data-museum-next]")).toHaveAttribute("href", /node=23/);
  const state = await page.evaluate(() => {
    const viewer = (window as unknown as Record<string, any>).__stalkerMuseumViewer;
    const camera = JSON.parse(viewer.camera_state_json());
    return {
      archetype: viewer.character_archetype(),
      nodes: [...viewer.node_selection()],
      lights: JSON.parse(viewer.resident_buffer_report_json()).lights,
      distance: camera.distance,
      target: camera.target,
      pitch: camera.pitch,
      animationTime: viewer.animation_time_ms(),
    };
  });
  expect(state.archetype).toBe(-1);
  expect(state.nodes).toEqual([22]);
  // Node 50 is an animated muzzle locator, not scene illumination. The
  // standalone presentation replaces it with one neutral museum fill.
  expect(state.lights).toBe(1);
  expect(state.animationTime).toBe(0);
  expect(state.distance).toBeGreaterThan(0);
  expect(Number.isFinite(state.distance)).toBe(true);
  expect(state.target.every(Number.isFinite)).toBe(true);
  expect(state.target).not.toEqual([999, 999, 999]);
  expect(state.pitch).toBeCloseTo(0, 5);
  const capture = await captureViewer(page, "__stalkerMuseumViewer", 160, 200);
  // Raw weapon nodes use the museum's ordinary near-black clear, not the
  // composed character's 0x20242a contrast field.
  expect(capture.backgroundColor).toBe(0x020302);
  expect(capture.foregroundPixels).toBeGreaterThan(0);

  const viewerToken = await page.evaluate(() => {
    (window as unknown as Record<string, unknown>).__m3gNodeViewer =
      (window as unknown as Record<string, unknown>).__stalkerMuseumViewer;
    return true;
  });
  expect(viewerToken).toBe(true);
  await page.locator("[data-museum-next]").click();
  await expect.poll(() => new URL(page.url()).searchParams.get("node")).toBe("23");
  await expect(page.locator("[data-viewer-item-name]")).toHaveText("OC-14 Groza");
  expect(await page.evaluate(() => {
    const values = window as unknown as Record<string, unknown>;
    return values.__m3gNodeViewer === values.__stalkerMuseumViewer;
  })).toBe(true);
  expect(await page.evaluate(() => [
    ...(window as unknown as Record<string, any>).__stalkerMuseumViewer.node_selection(),
  ])).toEqual([23]);
  await expect(visibleMeshVariants).toHaveCount(4);
  expect(await visibleMeshVariants.evaluateAll((options) => options.map((option) =>
    option.getAttribute("data-resource")))).toEqual([
    characterModel,
    characterModel,
    mascotGroza,
    mascotGrozaK750,
  ]);

  // The comparison is bidirectional: choosing the high-resolution Mascot
  // mesh opens its static weapon exhibit, whose same control can return to
  // the exact M3G Groza node and texture tier.
  const mascotValue = await meshVariants.locator(
    `option:not([hidden])[data-resource="${mascotGrozaK750}"]`,
  ).getAttribute("value");
  expect(mascotValue).not.toBeNull();
  await meshVariants.selectOption(mascotValue!);
  await page.waitForURL(new RegExp(`/museum/${mascotGrozaK750}/`));
  const mascotHost = await settleCharacter(page);
  await expect(mascotHost.locator("[data-node-control], [data-model-node]")).toHaveCount(0);
  const mascotVariants = mascotHost.locator("[data-model-variant] option:not([hidden])");
  await expect(mascotVariants).toHaveCount(4);
  const m3gValue = await mascotHost.locator("[data-model-variant]").locator(
    `option:not([hidden])[data-resource="${characterModel}"][data-material-set="set-2"]`,
  ).getAttribute("value");
  expect(m3gValue).not.toBeNull();
  await mascotHost.locator("[data-model-variant]").selectOption(m3gValue!);
  await page.waitForURL(new RegExp(`/museum/${characterModel}/`));
  await expect.poll(() => new URL(page.url()).searchParams.get("node")).toBe("23");
  await settleCharacter(page);
});

const characterArchetype = (page: Page) =>
  page.evaluate(() => (window as unknown as Record<string, any>).__stalkerMuseumViewer.character_archetype());

const characterFrame = async (page: Page, stance: number, cycleMs: number) => {
  await page.evaluate((requested) => {
    const viewer = (window as unknown as Record<string, any>).__stalkerMuseumViewer;
    viewer.set_character_stance(requested.stance);
    viewer.set_animation_time_ms(requested.cycleMs);
  }, { stance, cycleMs });
  await page.evaluate(() => new Promise<void>((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
  }));
  const pose = await page.evaluate(() => {
    const viewer = (window as unknown as Record<string, any>).__stalkerMuseumViewer;
    return {
      pose: viewer.character_pose_time_ms(),
      clock: viewer.animation_time_ms(),
      archetype: viewer.character_archetype(),
    };
  });
  const capture = await captureViewer(page, "__stalkerMuseumViewer", 160, 200);
  return { ...pose, png: capture.png, foreground: capture.foregroundPixels };
};

test("WebGPU composes the character exhibit as one enemy group on the stance cycle", async ({ page, browserErrors: _browserErrors }, testInfo) => {
  const host = await openCharacter(page, "nokia-n70.jar");
  const factions = host.locator("[data-character-faction] option");
  // This build packages all four faction skins, so the lens offers four.
  await expect(factions).toHaveCount(4);
  await expect(host.locator("[data-character-weapon] option")).toHaveCount(3);
  // Five recovered movement stances plus `animateEnemyDeath`'s fall.
  await expect(host.locator("[data-character-stance] option")).toHaveCount(6);
  await expect(host.locator("[data-character-stance] option").last()).toHaveText(/death/);

  // The recovered cycle ramps to the window end over its first 250 ms and then
  // holds there through the middle of the 2,000 ms cycle.
  const enter = await characterFrame(page, 3, 0);
  const held = await characterFrame(page, 3, 250);
  const middle = await characterFrame(page, 3, 1_000);
  expect(enter.pose).toBe(1_200);
  expect(held.pose).toBe(1_400);
  expect(middle.pose).toBe(1_400);
  expect(held.png).toBe(middle.png);
  expect(enter.png).not.toBe(held.png);
  // The exhibit's timeline is the movement cycle, never the authored clip.
  expect(middle.clock).toBe(1_000);
  expect(enter.foreground).toBeGreaterThan(0);

  // Another stance is a different window of the same clip.
  const otherStance = await characterFrame(page, 1, 1_000);
  expect(otherStance.pose).toBe(1_100);
  expect(otherStance.png).not.toBe(middle.png);
  savePng(testInfo.outputPath("character-bandit-stance3.png"), middle.png);

  // Switching faction rebinds the body skin, so the same pose renders
  // differently while the composed group stays the same size.
  const bandit = middle;
  await page.selectOption("[data-character-faction]", "soldier");
  await expect
    .poll(() => page.evaluate(() => (window as unknown as Record<string, any>).__stalkerMuseumViewer.character_archetype()))
    .toBe(10);
  const soldier = await characterFrame(page, 3, 1_000);
  expect(soldier.pose).toBe(bandit.pose);
  expect(soldier.png).not.toBe(bandit.png);
  savePng(testInfo.outputPath("character-soldier-stance3.png"), soldier.png);

  // A different weapon mesh is a different silhouette at the same pose.
  await page.selectOption("[data-character-weapon]", "24");
  await expect
    .poll(() => page.evaluate(() => (window as unknown as Record<string, any>).__stalkerMuseumViewer.character_archetype()))
    .toBe(12);
  const otherWeapon = await characterFrame(page, 3, 1_000);
  expect(otherWeapon.png).not.toBe(soldier.png);
});

test("WebGPU plays the recovered death fall and then holds the corpse", async ({ page, browserErrors: _browserErrors }, testInfo) => {
  await openCharacter(page, "nokia-n70.jar");

  // The fall is entered *from* a stance rather than replacing one, so the
  // stance selected first chooses its window: 1700 for stances 1 to 3.
  await characterFrame(page, 3, 0);
  const enter = await characterFrame(page, 5, 0);
  const half = await characterFrame(page, 5, 250);
  const landed = await characterFrame(page, 5, 500);
  const corpse = await characterFrame(page, 5, 1_900);
  expect(enter.pose).toBe(1_700);
  expect(half.pose).toBe(1_850);
  expect(landed.pose).toBe(2_000);
  // The fall runs once; the rest of the timeline holds the frame it landed on.
  expect(corpse.pose).toBe(2_000);
  expect(landed.png).toBe(corpse.png);
  expect(enter.png).not.toBe(landed.png);
  expect(enter.foreground).toBeGreaterThan(0);
  savePng(testInfo.outputPath("character-corpse.png"), corpse.png);

  // Stances 0 and 4 fall from a different frame, and the death entry is not a
  // sixth stance: returning to a movement stance restores its own window.
  await characterFrame(page, 0, 0);
  const crouchedFall = await characterFrame(page, 5, 0);
  expect(crouchedFall.pose).toBe(1_500);
  expect(crouchedFall.png).not.toBe(enter.png);
  const restored = await characterFrame(page, 3, 1_000);
  expect(restored.pose).toBe(1_400);
});

test("WebGPU character exhibit keeps its enemy across a model/material choice", async ({ page, browserErrors: _browserErrors }) => {
  const host = await openCharacter(page, "");
  // Compose an enemy that is not the default in any of its three selections.
  await page.selectOption("[data-character-faction]", "soldier");
  await expect.poll(() => characterArchetype(page)).toBe(10);
  await page.selectOption("[data-character-weapon]", "24");
  await expect.poll(() => characterArchetype(page)).toBe(12);
  await page.selectOption("[data-character-stance]", "3");

  const selector = host.locator("[data-model-variant]");
  await expect(selector.locator("option")).toHaveCount(3);
  const otherOption = selector.locator("option:not(:checked)").first();
  const other = await otherOption.getAttribute("value");
  const otherMaterialSet = await otherOption.getAttribute("data-material-set");
  if (!other || !otherMaterialSet) throw new Error("the exhibit offers no second model/material choice");

  // The texture set is a synchronous resident-handle swap. Its URL state must
  // still preserve the other three controls.
  await selector.selectOption(other);
  await page.waitForURL(new RegExp(`textures=${otherMaterialSet}`));
  await settleCharacter(page);

  await expect(selector.locator("option:checked")).toHaveAttribute("data-material-set", otherMaterialSet);
  await expect(page.locator("[data-character-faction]")).toHaveValue("soldier");
  await expect(page.locator("[data-character-weapon]")).toHaveValue("24");
  await expect(page.locator("[data-character-stance]")).toHaveValue("3");
  expect(await characterArchetype(page)).toBe(12);
  const posed = await characterFrame(page, 3, 1_000);
  expect(posed.pose).toBe(1_400);
});

test("WebGPU character texture tiers stay on resident skinned material sets", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto(`/museum/${characterModel}/?archetype=7&stance=0&speed=0.5&textures=set-0&test=1`, {
    waitUntil: "networkidle",
  });
  const host = await settleCharacter(page);
  const selector = host.locator("[data-model-variant]");

  for (const textureSet of ["set-1", "set-0", "set-2", "set-0"]) {
    await selectCharacterMaterialSet(page, textureSet);
    await expect(selector.locator("option:checked")).toHaveAttribute("data-material-set", textureSet);
    await expect(host).toHaveAttribute("data-active-texture-set", textureSet);
    await expect.poll(() => page.evaluate(() =>
      (window as unknown as Record<string, any>).__stalkerMuseumViewer.material_set_id(),
    )).toMatch(/^character:skins-\d+:\d+$/);
  }
});

test("WebGPU character exhibit follows the build's enemy-skin tier", async ({ page, browserErrors: _browserErrors }) => {
  // Twelve of the twenty M3G builds package `pstalker.png` alone and draw
  // every enemy with it, so their lens must offer one skin, not four.
  const host = await openCharacter(page, "nokia-6111.jar");
  await expect(host.locator("[data-character-faction] option:enabled")).toHaveCount(1);
  await expect(host.locator("[data-character-faction] option:enabled")).toHaveText(/pstalker\.png/);

  // Without a lens the museum shows the complete dump, so it offers the
  // fullest tier rather than whichever payload happens to sort first.
  const unlensed = await openCharacter(page, "");
  await expect(unlensed.locator("[data-character-faction] option:enabled")).toHaveCount(4);
});

// `Viewer::set_playback_speed` existed with no UI at all. It is a viewing
// aid: it scales how much exhibit time a second of wall clock buys and
// nothing else, so the recovered rate stays the default and every reported
// pose time stays in recovered milliseconds at any setting.
test("WebGPU exhibits offer slower playback without moving the recovered clock", async ({ page, browserErrors: _browserErrors }) => {
  const host = await openCharacter(page, "nokia-n70.jar");
  const speed = host.locator("[data-animation-speed]");
  await expect(speed).toBeVisible();
  // The recovered rate leads the list and says so, so a slowed exhibit can
  // never be mistaken for the game's own timing.
  await expect(speed.locator("option").first()).toHaveText(/recovered rate/);
  await expect(speed).toHaveValue("1");
  const playbackSpeed = () => page.evaluate(() =>
    (window as unknown as Record<string, any>).__stalkerMuseumViewer.playback_speed());
  const timeline = () => page.evaluate(() => {
    const viewer = (window as unknown as Record<string, any>).__stalkerMuseumViewer;
    return {
      duration: viewer.animation_duration_ms(),
      scrubberMax: Number(document.querySelector("[data-animation-time]")!.getAttribute("max")),
    };
  });
  expect(await playbackSpeed()).toBe(1);
  const recoveredTimeline = await timeline();
  expect(recoveredTimeline.duration).toBe(2_000);
  expect(recoveredTimeline.scrubberMax).toBe(2_000);
  const recoveredPose = await characterFrame(page, 3, 1_000);
  expect(recoveredPose.pose).toBe(1_400);

  await speed.selectOption("0.25");
  expect(await playbackSpeed()).toBe(0.25);
  // The exhibit's own timeline is untouched: the cycle is still the recovered
  // 2,000 ms, and the same clock position still samples the same clip time.
  expect(await timeline()).toEqual(recoveredTimeline);
  const slowedPose = await characterFrame(page, 3, 1_000);
  expect(slowedPose.pose).toBe(recoveredPose.pose);
  expect(slowedPose.clock).toBe(recoveredPose.clock);
  expect(slowedPose.png).toBe(recoveredPose.png);

  // ...and it really is slower: the same wall-clock window buys a quarter of
  // the exhibit time. Measured with wide margins, because a headless frame
  // rate is not a contract.
  const advance = (requested: number) => page.evaluate(async (waitMs) => {
    const viewer = (window as unknown as Record<string, any>).__stalkerMuseumViewer;
    viewer.set_animation_time_ms(0);
    viewer.set_animation_playing(true);
    await new Promise((resolve) => setTimeout(resolve, waitMs));
    const advanced = viewer.animation_time_ms();
    viewer.set_animation_playing(false);
    return advanced;
  }, requested);
  const slowed = await advance(700);
  await speed.selectOption("1");
  expect(await playbackSpeed()).toBe(1);
  const recovered = await advance(700);
  console.log("playback speed evidence", { recovered, slowed });
  expect(slowed).toBeGreaterThan(0);
  expect(slowed).toBeLessThan(recovered / 2);

  // The choice persists across the page's own navigations, exactly like the
  // node, archetype and stance selections: it rides in the URL.
  await speed.selectOption("0.5");
  await expect.poll(() => page.url()).toContain("speed=0.5");
  const modelVariants = host.locator("[data-model-variant]");
  const otherOption = modelVariants.locator("option:not(:checked)").first();
  const other = await otherOption.getAttribute("value");
  const otherMaterialSet = await otherOption.getAttribute("data-material-set");
  if (!other || !otherMaterialSet) throw new Error("the exhibit offers no second model/material choice");
  await modelVariants.selectOption(other);
  await page.waitForURL(new RegExp(`textures=${otherMaterialSet}`));
  await settleCharacter(page);
  await expect(page.locator("[data-animation-speed]")).toHaveValue("0.5");
  expect(await playbackSpeed()).toBe(0.5);

  // Returning to the recovered rate clears the parameter, so a plain exhibit
  // URL is never a slowed one.
  await page.selectOption("[data-animation-speed]", "1");
  await expect.poll(() => page.url()).not.toContain("speed=");
  expect(await playbackSpeed()).toBe(1);
});

// A level room animates too -- sprite sheets, pattern cycles and the archival
// enemy poses -- so its toolbar carries the same control on the same terms.
test("WebGPU level rooms carry the same playback-speed control", async ({ page, browserErrors: _browserErrors }) => {
  const { stage } = await openLevel(page, twoRoomLevel);
  const speed = stage.locator("[data-level-animation-speed]");
  await expect(speed).toBeVisible();
  await expect(speed).toHaveValue("1");
  const levelPlaybackSpeed = () => page.evaluate(() =>
    (window as unknown as Record<string, any>).__stalkerLevelViewer.playback_speed());
  const levelDuration = () => page.evaluate(() =>
    (window as unknown as Record<string, any>).__stalkerLevelViewer.animation_duration_ms());
  expect(await levelPlaybackSpeed()).toBe(1);
  const recoveredDuration = await levelDuration();
  expect(recoveredDuration).toBe(2_000);

  await speed.selectOption("0.5");
  expect(await levelPlaybackSpeed()).toBe(0.5);
  // The room's recovered cycle is not a rate, so it does not move with it.
  expect(await levelDuration()).toBe(recoveredDuration);
  await expect.poll(() => page.url()).toContain("speed=0.5");
});

// Standalone artifacts are turntable exhibits. Fly is absent from the page,
// rejected by the viewer API, and normalized out of stale stored state, so a
// removed control cannot quietly survive through another entry path.
test("WebGPU model exhibits are orbit-only", async ({ page, browserErrors: _browserErrors }) => {
  const host = await openCharacter(page, "nokia-n70.jar");
  await expect(host.locator('[data-camera="orbit"]')).toHaveAttribute("aria-pressed", "true");
  await expect(host.locator('[data-camera="fly"]')).toHaveCount(0);
  await expect(host.locator("[data-fly-hint]")).toHaveCount(0);
  const contract = await page.evaluate(() => {
    const viewer = (window as unknown as Record<string, any>).__stalkerMuseumViewer;
    let rejected = "";
    try {
      viewer.set_camera_mode("fly");
    } catch (error) {
      rejected = String(error);
    }
    const stale = JSON.parse(viewer.camera_state_json());
    stale.mode = "fly";
    viewer.set_camera_state_json(JSON.stringify(stale));
    return { rejected, mode: viewer.camera_mode() };
  });
  expect(contract.rejected).toContain("orbit only");
  expect(contract.mode).toBe("orbit");
});

// `pers.m3g` is authored facing +Z (pinned natively by
// `the_composed_m3g_character_rig_is_authored_facing_forward`) and the
// museum's shared default camera stands on that side. Its recovered body
// textures also contain nearly black coat and backpack texels. A black clear
// made the rear look absent even though two-sided inspection was drawing it,
// so this browser half pins both the authored front and a contrast field that
// leaves the rear silhouette legible.
test("WebGPU keeps both sides of the composed M3G enemy visible", async ({ page, browserErrors: _browserErrors }, testInfo) => {
  await openCharacter(page, "nokia-n70.jar");
  await page.evaluate(() => {
    const viewer = (window as unknown as Record<string, any>).__stalkerMuseumViewer;
    viewer.set_animation_playing(false);
    viewer.set_animation_time_ms(1_000);
  });
  const litness = async (yawOffset: number) => {
    await page.evaluate((offset) => {
      const viewer = (window as unknown as Record<string, any>).__stalkerMuseumViewer;
      const state = JSON.parse(viewer.camera_state_json());
      state.mode = "orbit";
      state.yaw += offset;
      viewer.set_camera_state_json(JSON.stringify(state));
    }, yawOffset);
    await page.evaluate(() => new Promise<void>((resolve) => {
      requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
    }));
    const capture = await captureViewer(page, "__stalkerMuseumViewer", 160, 200);
    const contrast = await page.evaluate(async () => {
      const viewer = (window as unknown as Record<string, any>).__stalkerMuseumViewer;
      const rgba: Uint8Array = await viewer.capture_thumbnail_rgba(160, 200);
      const background = [rgba[0], rgba[1], rgba[2]];
      let count = 0;
      for (let index = 0; index < rgba.length; index += 4) {
        const distance = Math.abs(rgba[index] - background[0])
          + Math.abs(rgba[index + 1] - background[1])
          + Math.abs(rgba[index + 2] - background[2]);
        if (distance > 24) count += 1;
      }
      return { count, background };
    });
    return { contrast, foreground: capture.foregroundPixels, png: capture.png };
  };

  const front = await litness(0);
  const back = await litness(Math.PI);
  savePng(testInfo.outputPath("character-front.png"), front.png);
  savePng(testInfo.outputPath("character-back.png"), back.png);
  console.log("composed enemy front/back evidence", { front: front.contrast, back: back.contrast });
  expect(front.contrast.background).toEqual([32, 36, 42]);
  expect(back.contrast.background).toEqual([32, 36, 42]);
  // Both views draw the body, and enough of each side differs visibly from
  // the neutral field that the black backpack cannot merge into the clear.
  expect(front.foreground).toBeGreaterThan(200);
  expect(back.foreground).toBeGreaterThan(200);
  expect(front.contrast.count).toBeGreaterThan(500);
  expect(back.contrast.count).toBeGreaterThan(500);
});

// The reported defect, in one pass. A level opens in fly, so before this the
// camera followed a pointer merely crossing the canvas -- no click, no lock --
// and Esc, which the browser reserves for releasing the lock, flipped the mode
// to orbit and stranded the visitor there, because the click that re-acquires
// the lock was itself gated on still being in fly.
test("WebGPU level fly look follows the pointer lock, not the mode, and Esc keeps fly", async ({ page, browserErrors: _browserErrors }) => {
  const { stage, canvas } = await openLevel(page, twoRoomLevel);
  await expect(stage.locator('[data-level-camera="orbit"]')).toHaveCount(0);
  const cameraContract = await page.evaluate(() => {
    const viewer = (window as unknown as Record<string, any>).__stalkerLevelViewer;
    let rejected = "";
    try {
      viewer.set_camera_mode("orbit");
    } catch (error) {
      rejected = String(error);
    }
    const stale = JSON.parse(viewer.camera_state_json());
    stale.mode = "orbit";
    viewer.set_camera_state_json(JSON.stringify(stale));
    return { rejected, mode: viewer.camera_mode() };
  });
  expect(cameraContract.rejected).toContain("fly only");
  expect(cameraContract.mode).toBe("fly");
  const box = await canvas.boundingBox();
  if (!box) throw new Error("level canvas has no layout box");
  const center = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  const flyHint = stage.locator("[data-level-fly-hint]");
  const locked = () => page.evaluate(() => document.pointerLockElement?.tagName || null);
  // `document.pointerLockElement` is set before `pointerlockchange` is
  // delivered, so the viewer's own view of the lock is what the waits key on;
  // polling the DOM instead raced the handler that suspends look input.
  const captured = () => page.evaluate(() =>
    (window as unknown as Record<string, any>).__stalkerLevelViewer.pointer_captured());
  const facing = (state: any) => [state.yaw, state.pitch, ...state.position];
  // A trusted `page.mouse.click` is what acquires the real pointer lock, but a
  // synthesized *move* carries no movementX/Y through CDP, so the pointer
  // delta is dispatched explicitly. It reaches the production `pointermove`
  // listener unchanged -- which is the handler on trial here.
  const movePointer = (movementX: number) => page.evaluate((movement) => {
    document.querySelector("[data-level-scene-stage] canvas")!.dispatchEvent(
      new PointerEvent("pointermove", { movementX: movement, movementY: 7, bubbles: true }),
    );
  }, movementX);

  // Opened in fly, with no lock: the affordance asks for the click, and a
  // pointer crossing the canvas must not turn the view by one radian.
  const opened = await levelCameraState(page);
  expect(opened.mode).toBe("fly");
  expect(await locked()).toBeNull();
  await expect(flyHint).toBeVisible();
  await movePointer(90);
  expect(facing(await levelCameraState(page))).toEqual(facing(opened));

  // The click the browser requires does exactly one thing: acquire the lock.
  // It must not also spend a step of forward locomotion.
  await page.mouse.click(center.x, center.y, { button: "left" });
  await expect.poll(captured).toBe(true);
  expect(await locked()).toBe("CANVAS");
  const acquired = await levelCameraState(page);
  expect(acquired.mode).toBe("fly");
  expect(facing(acquired)).toEqual(facing(opened));
  await expect(flyHint).toBeHidden();

  // Now the pointer is the scene's: the same delta that was ignored a moment
  // ago turns the view, and a click steps along it.
  await movePointer(90);
  const turned = await levelCameraState(page);
  expect(turned.yaw).not.toBe(opened.yaw);
  const cosine = Math.cos(turned.pitch);
  const forward = [
    -Math.sin(turned.yaw) * cosine,
    -Math.cos(turned.yaw) * cosine,
    -Math.sin(turned.pitch),
  ];
  const signedMovement = (left: number[], right: number[]) => right
    .map((value, index) => (value - left[index]) * forward[index])
    .reduce((sum, value) => sum + value, 0);
  await page.mouse.click(center.x, center.y, { button: "left" });
  const afterForward = await levelCameraState(page);
  expect(signedMovement(turned.position, afterForward.position)).toBeGreaterThan(0);
  await page.mouse.click(center.x, center.y, { button: "right" });
  const afterBackward = await levelCameraState(page);
  expect(signedMovement(afterForward.position, afterBackward.position)).toBeLessThan(0);

  // Esc releases the lock and nothing else: still fly, still framed on the
  // same pose, and inert to a hovering pointer again.
  await page.keyboard.press("Escape");
  await expect.poll(captured).toBe(false);
  expect(await locked()).toBeNull();
  expect((await levelCameraState(page)).mode).toBe("fly");
  await expect(stage.locator('[data-level-camera="fly"]')).toHaveAttribute("aria-pressed", "true");
  await expect(flyHint).toBeVisible();
  const released = await levelCameraState(page);
  await movePointer(-90);
  expect(facing(await levelCameraState(page))).toEqual(facing(released));

  // ...and a later click re-acquires it, so flight resumes.
  await page.mouse.click(center.x, center.y, { button: "left" });
  await expect.poll(captured).toBe(true);
  expect(await locked()).toBe("CANVAS");
  expect(facing(await levelCameraState(page))).toEqual(facing(released));
  await movePointer(-90);
  expect((await levelCameraState(page)).yaw).not.toBe(released.yaw);
});

// The play page's engine-state hook: the same public GameSnapshot the
// engine's native tests consume, read through the ModernGame handle.
const playGameplay = (page: Page) =>
  page.evaluate(() => {
    const game = (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame;
    if (!game) throw new Error("play game handle was not published");
    const snapshot = JSON.parse(game.snapshot_json());
    return {
      gameplay: snapshot.gameplay,
      level: snapshot.level,
      random: snapshot.random_state,
      inventory: snapshot.inventory,
      flags: snapshot.flags,
    };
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

test("the Rust menu stays interactive while l0 loads in the background", async ({ page, browserErrors: _browserErrors }) => {
  test.setTimeout(180_000);
  const jar = path.resolve("../_originals/nokia-n70_ru.jar");
  test.skip(!existsSync(jar), "original archives are intentionally not distributed");

  let releaseLevel!: () => void;
  const levelGate = new Promise<void>((resolve) => { releaseLevel = resolve; });
  await page.addInitScript(() => localStorage.removeItem("stalker-play-settings"));
  await page.route("**/play/content/l0", async (route) => {
    await levelGate;
    await route.continue();
  });
  await page.goto("/play/?test=1", { waitUntil: "domcontentloaded" });
  await expect.poll(() => page.evaluate(() => Boolean(
    (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame,
  ))).toBe(true);
  await expect(page.locator("[data-play-canvas]")).not.toHaveAttribute("data-render-ready", "true");
  await expect(page.locator("[data-play-boot-canvas]")).toBeVisible();

  await expect.poll(() => chromeScreen(page)).toBe("sound_confirm");
  await pressKey(page, "KeyE");
  await expect.poll(() => chromeScreen(page)).toBe("main_menu");
  await expect.poll(() => page.evaluate(() => {
    const boot = (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame;
    const audio = JSON.parse(boot.audio_stats_json());
    return {
      context: audio.sink.context,
      menuBuffered: audio.sink.buffered.includes("menu-music"),
      effectsBuffered: [
        "rifle-fire",
        "weapon-reload",
        "weapon-switch",
        "pistol-fire",
        "footstep",
      ].every((track) => audio.sink.buffered.includes(track)),
      menuSource: audio.sink.menu_source_active,
      menuStarts: audio.director.started["menu-music"] ?? 0,
    };
  }), { timeout: 30_000 }).toEqual({
    context: "running",
    menuBuffered: true,
    effectsBuffered: true,
    menuSource: true,
    menuStarts: 1,
  });
  await pressKey(page, "ArrowRight");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("settings");

  releaseLevel();
  await expect(page.locator("[data-play-canvas]")).toHaveAttribute("data-render-ready", "true", { timeout: 120_000 });
  await expect.poll(() => chromeScreen(page)).toBe("settings");
  await expect(page.locator("[data-play-boot-canvas]")).toBeHidden();
  await expect.poll(() => page.evaluate(() => {
    const game = (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame;
    return JSON.parse(game.audio_stats_json()).sink.death_music;
  })).toMatch(/^ready:/);
});

test("a background browser tab keeps menu music alive", async ({ page, browserErrors: _browserErrors }) => {
  test.setTimeout(180_000);
  const jar = path.resolve("../_originals/nokia-n70_ru.jar");
  test.skip(!existsSync(jar), "original archives are intentionally not distributed");

  await page.goto("/play/?test=1", { waitUntil: "domcontentloaded" });
  await expect.poll(() => page.evaluate(() => Boolean(
    (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame,
  ))).toBe(true);
  if ((await chromeScreen(page)) === "sound_confirm") await pressKey(page, "KeyE");
  await expect.poll(() => chromeScreen(page)).toBe("main_menu");
  await expect.poll(() => page.evaluate(() => {
    const game = (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame;
    return JSON.parse(game.audio_stats_json()).director.started["menu-music"] ?? 0;
  })).toBeGreaterThanOrEqual(1);

  const stops = await page.evaluate(() => {
    const game = (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame;
    const before = JSON.parse(game.audio_stats_json()).director.stop_commands;
    Object.defineProperty(document, "hidden", { configurable: true, value: true });
    document.dispatchEvent(new Event("visibilitychange"));
    const after = JSON.parse(game.audio_stats_json()).director.stop_commands;
    return { before, after };
  });
  expect(stops.after).toBe(stops.before);
});

test("main and in-game menus share fullscreen and save-transfer settings", async ({ page, browserErrors: _browserErrors }) => {
  test.setTimeout(180_000);
  const jar = path.resolve("../_originals/nokia-n70_ru.jar");
  test.skip(!existsSync(jar), "original archives are intentionally not distributed");

  await page.addInitScript(() => {
    HTMLElement.prototype.requestFullscreen = function requestFullscreen() {
      (window as unknown as Record<string, string>).__stalkerFullscreenTarget = this.className;
      return Promise.resolve();
    };
    HTMLAnchorElement.prototype.click = function click() {
      (window as unknown as Record<string, string>).__stalkerDownloadName = this.download;
    };
  });
  await page.goto("/play/?test=1", { waitUntil: "networkidle" });
  await expect(page.locator("[data-play-canvas]")).toHaveAttribute("data-render-ready", "true", {
    timeout: 120_000,
  });

  if ((await chromeScreen(page)) === "sound_confirm") await pressKey(page, "KeyE");
  await expect.poll(() => chromeScreen(page)).toBe("main_menu");
  await pressKey(page, "ArrowRight");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("settings");
  // Fullscreen leads in both settings contexts.
  await pressKey(page, "Enter");
  expect(await page.evaluate(() =>
    (window as unknown as Record<string, string>).__stalkerFullscreenTarget
  )).toBe("play-frame");

  // Pass Sound and Language to reach Aim Assist, which starts disabled. The
  // same flow persists its third settings bit when Settings closes.
  await pressKey(page, "ArrowDown");
  await pressKey(page, "ArrowDown");
  await pressKey(page, "ArrowDown");
  await pressKey(page, "Enter");

  // Upload Save directly follows Aim Assist.
  await page.evaluate(() => {
    document.querySelector("[data-play-load]")?.addEventListener("click", (event) => {
      event.preventDefault();
      (window as unknown as Record<string, boolean>).__stalkerUploadOpened = true;
    });
  });
  await pressKey(page, "ArrowDown");
  await pressKey(page, "Enter");
  expect(await page.evaluate(() =>
    (window as unknown as Record<string, boolean>).__stalkerUploadOpened
  )).toBe(true);

  // Download Save is the next action row. It activates once the shared slot
  // exists and delegates the file creation to the browser host.
  await page.evaluate(() => {
    (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame.save_current();
  });
  await pressKey(page, "ArrowDown");
  await pressKey(page, "Enter");
  await expect.poll(() => page.evaluate(() =>
    (window as unknown as Record<string, string>).__stalkerDownloadName
  )).toBe("stalker-save.json");
  await pressKey(page, "Escape");
  await expect.poll(() => chromeScreen(page)).toBe("main_menu");
  expect(await page.evaluate(() =>
    localStorage.getItem("stalker-play-settings")?.[2]
  )).toBe("1");

  // Reload to the default New Game cursor, enter play, and open the pause
  // menu's Settings row. Starting a fresh game leaves Load Game out of that
  // session's pause list, so Settings follows Journal at row six. It must be
  // the same screen and return to the exact list parent.
  await page.reload({ waitUntil: "networkidle" });
  await expect(page.locator("[data-play-canvas]")).toHaveAttribute("data-render-ready", "true", {
    timeout: 120_000,
  });
  await enterPlaying(page);
  await pressKey(page, "Escape");
  await expect.poll(() => chromeScreen(page)).toBe("list");
  for (let row = 0; row < 6; row += 1) await pressKey(page, "ArrowDown");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("settings");
  await pressKey(page, "Escape");
  await expect.poll(() => chromeScreen(page)).toBe("list");
});

test("uploading a save installs the startup Load Game row without loading it", async ({ page, browserErrors: _browserErrors }) => {
  test.setTimeout(180_000);
  const jar = path.resolve("../_originals/nokia-n70_ru.jar");
  test.skip(!existsSync(jar), "original archives are intentionally not distributed");

  await page.goto("/play/?test=1", { waitUntil: "networkidle" });
  await expect(page.locator("[data-play-canvas]")).toHaveAttribute("data-render-ready", "true", { timeout: 120_000 });
  await expect.poll(() => chromeScreen(page)).toBe("sound_confirm");
  await pressKey(page, "KeyE");
  await expect.poll(() => chromeScreen(page)).toBe("main_menu");

  const bytes = Buffer.from(await page.evaluate(() =>
    Array.from((window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame.save_bytes())
  ));
  await page.locator("[data-play-load]").setInputFiles({
    name: "startup-save.json",
    mimeType: "application/json",
    buffer: bytes,
  });

  await expect.poll(() => page.evaluate(() =>
    (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame.has_save()
  )).toBe(true);
  await expect.poll(() => chromeScreen(page)).toBe("main_menu");
  await expect(page.locator("[data-play-status]")).toBeHidden();

  await pressKey(page, "ArrowRight");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("playing");
  await expect.poll(() => page.evaluate(() => {
    const game = (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame;
    return JSON.parse(game.hud_json()).paused;
  })).toBe(false);
  await pressKey(page, "Escape");
  await expect.poll(() => chromeScreen(page)).toBe("list");
  await expect(page.locator("[data-play-status]")).toBeHidden();
});

test("saving then returning to the main menu exposes the same slot", async ({ page, browserErrors: _browserErrors }) => {
  test.setTimeout(180_000);
  const jar = path.resolve("../_originals/nokia-n70_ru.jar");
  test.skip(!existsSync(jar), "original archives are intentionally not distributed");

  await page.goto("/play/?test=1", { waitUntil: "networkidle" });
  await expect(page.locator("[data-play-canvas]")).toHaveAttribute("data-render-ready", "true", { timeout: 120_000 });
  await expect.poll(() => chromeScreen(page)).toBe("sound_confirm");
  await pressKey(page, "KeyE");
  await expect.poll(() => chromeScreen(page)).toBe("main_menu");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("narrative");
  await pressKey(page, "KeyE");
  await expect.poll(() => chromeScreen(page)).toBe("playing");

  await pressKey(page, "Escape");
  await expect.poll(() => chromeScreen(page)).toBe("list");
  await pressKey(page, "ArrowDown");
  await pressKey(page, "Enter");
  await expect.poll(() => page.evaluate(() =>
    (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame.has_save()
  )).toBe(true);
  await expect(page.locator("[data-play-status]")).toBeHidden();

  // A later pause-menu visit has not saved yet. Saving into the occupied
  // single slot must therefore ask before overwriting it, retain the exact
  // Save Game row when cancelled, and only mark this visit safe after Yes.
  await pressKey(page, "ArrowUp");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("playing");
  await pressKey(page, "Escape");
  await expect.poll(() => chromeScreen(page)).toBe("list");
  await pressKey(page, "ArrowDown");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("confirmation");
  await pressKey(page, "Escape");
  await expect.poll(() => chromeScreen(page)).toBe("list");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("confirmation");
  await pressKey(page, "KeyE");
  await expect.poll(() => chromeScreen(page)).toBe("list");

  // Main Menu is deliberately last: from Save Game, move through Resume and
  // wrap to the final row.
  await pressKey(page, "ArrowUp");
  await pressKey(page, "ArrowUp");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("main_menu");
  await pressKey(page, "ArrowRight");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("playing");
  await expect.poll(() => page.evaluate(() => {
    const game = (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame;
    return JSON.parse(game.hud_json()).paused;
  })).toBe(false);
  await pressKey(page, "Escape");
  await expect.poll(() => chromeScreen(page)).toBe("list");
  await expect(page.locator("[data-play-status]")).toBeHidden();
});

test("typing letov on the main menu schedules the hidden track", async ({ page, browserErrors: _browserErrors }) => {
  test.setTimeout(180_000);
  const jar = path.resolve("../_originals/nokia-n70_ru.jar");
  test.skip(!existsSync(jar), "original archives are intentionally not distributed");

  await page.goto("/play/?test=1", { waitUntil: "networkidle" });
  await expect(page.locator("[data-play-canvas]")).toHaveAttribute("data-render-ready", "true", { timeout: 120_000 });
  if ((await chromeScreen(page)) === "sound_confirm") await pressKey(page, "KeyE");
  await expect.poll(() => chromeScreen(page)).toBe("main_menu");

  await page.keyboard.type("letov");
  await expect.poll(() => chromeScreen(page)).toBe("main_menu");
  const audio = await page.evaluate(() => JSON.parse(
    (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame.audio_stats_json(),
  ));
  expect(audio.director.started["menu-easter-egg"]).toBe(1);
  expect(audio.director.letov_easter_egg).toBe(true);
  expect(audio.sink.easter_egg).toMatch(/^ready:/);
});

test("sound confirmation starts preprocessed menu music without blocking menu paint", async ({ page, browserErrors: _browserErrors }) => {
  test.setTimeout(180_000);
  const jar = path.resolve("../_originals/nokia-n70_ru.jar");
  test.skip(!existsSync(jar), "original archives are intentionally not distributed");

  await page.addInitScript(() => localStorage.removeItem("stalker-play-settings"));
  await page.goto("/play/?test=1", { waitUntil: "networkidle" });
  await expect(page.locator("[data-play-canvas]")).toHaveAttribute("data-render-ready", "true", { timeout: 120_000 });
  await expect.poll(() => chromeScreen(page)).toBe("sound_confirm");
  await page.evaluate(() => {
    let keyStarted = 0;
    let previousFrame = performance.now();
    const frameGaps: number[] = [];
    const sampleFrame = (now: number) => {
      frameGaps.push(now - previousFrame);
      previousFrame = now;
      if (frameGaps.length < 20) requestAnimationFrame(sampleFrame);
      else (window as unknown as Record<string, unknown>).__stalkerAudioFrameGaps = frameGaps;
    };
    requestAnimationFrame(sampleFrame);
    window.addEventListener("keydown", () => {
      keyStarted = performance.now();
      requestAnimationFrame(() => {
        const game = (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame;
        (window as unknown as Record<string, unknown>).__stalkerFirstMenuFrame = {
          screen: game.chrome_screen(),
          audio: JSON.parse(game.audio_stats_json()),
        };
      });
    }, { capture: true, once: true });
    window.addEventListener("keydown", () => {
      (window as unknown as Record<string, unknown>).__stalkerSoundConfirmHandlerMs =
        performance.now() - keyStarted;
    }, { once: true });
  });
  await pressKey(page, "KeyE");

  await expect.poll(() => page.evaluate(() =>
    (window as unknown as Record<string, any>).__stalkerFirstMenuFrame ?? null
  )).not.toBeNull();
  const painted = await page.evaluate(() =>
    (window as unknown as Record<string, any>).__stalkerFirstMenuFrame
  );
  expect(painted.screen).toBe("main_menu");
  expect(await page.evaluate(() =>
    (window as unknown as Record<string, number>).__stalkerSoundConfirmHandlerMs
  )).toBeLessThan(100);
  expect(painted.audio.sink.tracks["menu-music"]).toMatch(/^(pending|ready:)/);

  await expect.poll(() => page.evaluate(() => {
    const audio = JSON.parse(
      (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame.audio_stats_json(),
    );
    const sink = audio.sink;
    return {
      directorActive: audio.director.active,
      directorStarts: audio.director.started["menu-music"] ?? 0,
      buffered: sink.buffered.includes("menu-music"),
      source: sink.menu_source_active,
      variant: sink.menu_variant,
    };
  })).toMatchObject({
    directorActive: "menu-music",
    directorStarts: 1,
    buffered: true,
    source: true,
    variant: expect.stringMatching(/^(Nokia N70|Sony Ericsson\/Samsung)$/),
  });
  await expect.poll(() => page.evaluate(() =>
    (window as unknown as Record<string, number[]>).__stalkerAudioFrameGaps ?? null
  )).not.toBeNull();
  const frameGaps = await page.evaluate(() =>
    (window as unknown as Record<string, number[]>).__stalkerAudioFrameGaps
  );
  expect(Math.max(...frameGaps)).toBeLessThan(100);
});

test("WebGPU plays the live gameplay slice on the play page", async ({ page, browserErrors: _browserErrors }, testInfo) => {
  test.setTimeout(300_000);
  const jar = path.resolve("../_originals/nokia-n70_ru.jar");
  test.skip(!existsSync(jar), "original archives are intentionally not distributed");

  // Menu -> new game on l0, the campaign's recovered starting location.
  await page.goto("/play/?test=1", { waitUntil: "networkidle" });
  // The page ships its own game content now: there is no page-level launch,
  // fullscreen, or save-transfer toolbar. Those actions live in the shared
  // Rust Settings widget, and the recovered flow chooses the starting level.
  await expect(page.locator(".play-controls")).toHaveCount(0);
  await expect(page.locator("[data-play-canvas]")).toHaveAttribute("data-render-ready", "true", { timeout: 120_000 });
  await expect(page.locator("[data-play-renderer]")).toHaveText("webgpu");
  const renderSize = await page.locator("[data-play-canvas]").evaluate((canvas: HTMLCanvasElement) => ({
    width: canvas.width,
    height: canvas.height,
    clientWidth: canvas.clientWidth,
    clientHeight: canvas.clientHeight,
    ratio: Math.min(2, Math.max(1, window.devicePixelRatio)),
  }));
  expect(renderSize.width).toBe(Math.floor(renderSize.clientWidth * renderSize.ratio));
  expect(renderSize.height).toBe(Math.floor(renderSize.clientHeight * renderSize.ratio));
  expect(renderSize.width).toBeGreaterThan(176);
  expect(renderSize.height).toBeGreaterThan(208);
  const [frameBox, diagnosticsBox] = await Promise.all([
    page.locator(".play-frame").boundingBox(),
    page.locator(".play-side").boundingBox(),
  ]);
  expect(frameBox).not.toBeNull();
  expect(diagnosticsBox).not.toBeNull();
  expect(diagnosticsBox!.y).toBeGreaterThanOrEqual(frameBox!.y + frameBox!.height);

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
  // Reproduce the real re-entry route: start an ordinary campaign, leave it
  // through the pause menu, type the code only after returning to Main Menu,
  // then begin again. The request must survive that reset until l1s4 is
  // actually entered.
  await enterPlaying(page);
  await pressKey(page, "Escape");
  await expect.poll(() => chromeScreen(page)).toBe("list");
  await pressKey(page, "ArrowUp");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("confirmation");
  await pressKey(page, "KeyE");
  await expect.poll(() => chromeScreen(page)).toBe("main_menu");
  await page.keyboard.type("letov");
  await expect.poll(() => page.evaluate(() => JSON.parse(
    (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame.audio_stats_json(),
  ).director.letov_easter_egg)).toBe(true);
  await expect(page.locator("[data-play-canvas]")).toHaveAttribute("data-resident-scene", "");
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
  // Save Game (Load Game is absent while the slot is empty), and confirm into
  // the equipment screen. Then equip with the recovered fire toggle and check
  // the engine.
  await page.evaluate(() => {
    const game = (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame;
    game.give_item(110);
    // Keep enough items behind the jacket to force the plain equipment strip
    // to scroll. The trade canary's short player list never reaches this
    // right-edge case.
    for (let item = 0; item < 12; item += 1) game.give_item(101);
  });
  await pressKey(page, "Escape");
  await expect.poll(() => chromeScreen(page)).toBe("list");
  for (let row = 0; row < 2; row += 1) await pressKey(page, "ArrowDown");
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
  // The service-repaint above proves that the key cannot overtake the
  // screen's first paint. Let the ordinary game frame paint the selection
  // change itself before inspecting its colour and bottom edge.
  await page.evaluate(() => new Promise<void>((resolve) => {
    requestAnimationFrame(() => resolve());
  }));
  const selectionTilePixels = await page.evaluate(async () => {
    const viewer = (window as unknown as Record<string, any>).__stalkerPlayViewer;
    const rgba: Uint8Array = await viewer.capture_thumbnail_rgba(176, 208);
    // INVENTORY_PANEL parts 14/15 author the complete y=164..179 row. The
    // player's two-pixel item inset must not move or shrink the selected
    // jacket's 24×16 cyan grid footprint away from those lines.
    const cyanAt = (y: number) => Array.from({ length: 176 }, (_, x) => x).filter((x) => {
      const offset = (y * 176 + x) * 4;
      return ((rgba[offset] << 16) | (rgba[offset + 1] << 8) | rgba[offset + 2]) === 0x10e0c8;
    });
    return { top: cyanAt(164), bottom: cyanAt(179) };
  });
  expect(selectionTilePixels.top).toHaveLength(24);
  expect(selectionTilePixels.bottom).toEqual(selectionTilePixels.top);
  expect((selectionTilePixels.top[0] - 17) % 8, "the selector starts on the tile grid").toBe(0);

  // The pistol and quarter-turned jacket are three minor grid cells wide. The
  // selector follows that presentation footprint, but remains snapped to the
  // same eight-pixel grid rather than following raw sprite pixels.
  await pressKey(page, "ArrowLeft");
  await page.evaluate(() => new Promise<void>((resolve) => {
    requestAnimationFrame(() => resolve());
  }));
  const pistolSelectionWidth = await page.evaluate(async () => {
    const viewer = (window as unknown as Record<string, any>).__stalkerPlayViewer;
    const rgba: Uint8Array = await viewer.capture_thumbnail_rgba(176, 208);
    let amber = 0;
    for (let x = 17; x < 162; x += 1) {
      const offset = (164 * 176 + x) * 4;
      const color = (rgba[offset] << 16) | (rgba[offset + 1] << 8) | rgba[offset + 2];
      if (color === 0xee9d31) amber += 1;
    }
    return amber;
  });
  expect(pistolSelectionWidth).toBe(24);
  await pressKey(page, "ArrowRight");
  await page.evaluate(() => new Promise<void>((resolve) => {
    requestAnimationFrame(() => resolve());
  }));
  // The recovered fire toggle equips whatever the early arrow selected. It
  // reaches the jacket only if that arrow was honored: a dropped one leaves
  // the cursor on the pistol, which `deactivateInventoryItem` refuses to
  // unequip, so nothing at all would change.
  await pressKey(page, "Enter");
  await expect
    .poll(async () => {
      const snapshot = await playGameplay(page);
      const jacket = snapshot.inventory.find((item: { item_type: number }) => item.item_type === 110);
      return jacket !== undefined
        && snapshot.gameplay.player.equipped_item_instance_ids_by_slot.includes(jacket.id);
    })
    .toBe(true);
  savePng(
    testInfo.outputPath("play-inventory-equipped.png"),
    (await captureViewer(page, "__stalkerPlayViewer", 176, 208)).png,
  );

  // The jacket remains selected after equipping. Walk to the final carried
  // item and inspect the live browser composite: the cyan selector must keep
  // the panel's x=17 + 8n grid phase after the viewport scrolls.
  for (let item = 0; item < 12; item += 1) await pressKey(page, "ArrowRight");
  const scrolledInventory = await captureViewer(page, "__stalkerPlayViewer", 176, 208);
  savePng(testInfo.outputPath("play-inventory-scrolled.png"), scrolledInventory.png);
  const scrolledSelectorLeft = await page.evaluate(async () => {
    const viewer = (window as unknown as Record<string, any>).__stalkerPlayViewer;
    const rgba: Uint8Array = await viewer.capture_thumbnail_rgba(176, 208);
    for (let x = 17; x < 162; x += 1) {
      // INVENTORY_PANEL part 14 plus its recovered two-pixel inset.
      const offset = (166 * 176 + x) * 4;
      const color = (rgba[offset] << 16) | (rgba[offset + 1] << 8) | rgba[offset + 2];
      if (color === 0x10e0c8) return x;
    }
    return -1;
  });
  expect(scrolledSelectorLeft, "the scrolled selector stays visible").toBeGreaterThanOrEqual(17);
  expect((scrolledSelectorLeft - 17) % 8, "the scrolled selector stays on the tile grid").toBe(0);

  // Back out through the recovered right soft key. The generic window stack
  // restores the Inventory row rather than resetting the list, so walk back
  // through Save Game to Resume.
  await pressKey(page, "KeyE");
  await expect.poll(() => chromeScreen(page)).toBe("list");
  for (let row = 0; row < 2; row += 1) await pressKey(page, "ArrowUp");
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
  // the shared director. The browser decoded one build-time Ogg derivative
  // for every source format; the menu edge started a recovered composition,
  // entering play
  // latched the weapon-switch midpoint cue, and every trusted fire key above
  // started the pistol track. The keyboard gestures resumed the
  // autoplay-gated context.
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
  // Every browser track is preprocessed to Ogg and decoded eagerly through
  // the same WebAudio path at the AudioContext's 48 kHz output rate.
  expect(audio.sink.tracks["menu-music"]).toMatch(/^ready: \d{6,} at 48000 Hz$/);
  for (const effect of [
    "rifle-fire",
    "weapon-reload",
    "weapon-switch",
    "pistol-fire",
    "footstep",
  ]) {
    expect(audio.sink.tracks[effect], effect).toMatch(/^ready: \d+ at 48000 Hz$/);
    expect(audio.sink.buffered).toContain(effect);
  }
  expect(audio.sink.buffered).toEqual(expect.arrayContaining([
    "menu-music",
    "rifle-fire",
    "weapon-reload",
    "weapon-switch",
    "pistol-fire",
    "footstep",
  ]));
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
  // The HUD reflects the same engine numbers. `numericAttribute` refuses a
  // missing `data-ammo` rather than reading it as `Number(null) === 0`: the
  // player has just been fired dry, so an empty magazine is the expected
  // engine value and a HUD that published nothing would have agreed with it.
  await expect
    .poll(async () => {
      const hudAmmo = await numericAttribute(page, "[data-play-hud]", "data-ammo");
      const { gameplay } = await playGameplay(page);
      return hudAmmo === gameplay.player.weapon_ammo_by_slot[0] ? "consistent" : `hud ${hudAmmo}`;
    })
    .toBe("consistent");
  console.log("play combat evidence", {
    ammoSeen: [...ammoSeen],
    defeated: afterCombat.gameplay.defeated[1],
    health: afterCombat.gameplay.player.current_health,
  });

  // The Letov latch makes this a terminal Easter-egg run. Save Game remains
  // selectable for menu navigation but is grey and inert, and the host never
  // receives a persisted slot.
  await pressKey(page, "Escape");
  await expect.poll(() => chromeScreen(page)).toBe("list");
  await pressKey(page, "ArrowDown");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("list");
  await expect.poll(() => page.evaluate(() =>
    (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame.has_save()
  )).toBe(false);
  await pressKey(page, "ArrowUp");
  await pressKey(page, "Enter");
  await expect.poll(() => chromeScreen(page)).toBe("playing");

  // Dialogue on l1, whose recovered spawn section is the stalker camp. The
  // page has no location list: the way to another level is the way a player
  // takes, so travel there. The map unlock (item 100), the right soft key's
  // map arm, LEFT onto the repeatable camp, confirm, and the recovered
  // wall-clock journey.
  await page.evaluate(async () => {
    const handle = (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame;
    handle.give_item(100);
    await new Promise((resolve) => requestAnimationFrame(resolve));
    handle.chrome_key("KeyE");
    await new Promise((resolve) => requestAnimationFrame(resolve));
    handle.chrome_key("ArrowLeft");
    await new Promise((resolve) => requestAnimationFrame(resolve));
    handle.chrome_key("Enter");
  });
  await expect
    .poll(async () => (await playGameplay(page)).level, { timeout: 120_000 })
    .toBe("levels/l1");
  // Travel re-decodes and re-uploads the level and republishes the viewer
  // handle; the canvas names what it is holding once that lands. Level travel
  // deliberately leaves the existing status alone instead of publishing an
  // "Arrived in ..." banner.
  await expect(page.locator("[data-play-canvas]")).toHaveAttribute("data-resident-level", "levels/l1", { timeout: 120_000 });
  await expect(page.locator("[data-play-canvas]")).toHaveAttribute("data-resident-scene", "autumn_camp");
  await expect(page.locator("[data-play-location]")).toHaveText("l1s4");
  await expect.poll(() => chromeScreen(page)).toBe("playing");
  await expect(page.locator("[data-play-status]")).toBeHidden();
  const terminalCampaign = await playGameplay(page);
  expect(terminalCampaign.inventory.map((item: { item_type: number }) => item.item_type)).not.toContain(116);
  expect(terminalCampaign.flags).not.toContain("map-available");
  const autumnCamp = await captureViewer(page, "__stalkerPlayViewer", 176, 208);
  savePng(testInfo.outputPath("play-autumn-camp.png"), autumnCamp.png);
  expect(autumnCamp.bytes).toBe(176 * 208 * 4);
  expect(autumnCamp.opaque).toBe(176 * 208);
  expect(autumnCamp.distinctColors).toBeGreaterThanOrEqual(8);
  expect(autumnCamp.foregroundPixels).toBeGreaterThan(1_000);
  const autumnAudio = await page.evaluate(() => JSON.parse(
    (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame.audio_stats_json(),
  ));
  expect(autumnAudio.director.death_music).toBe(true);
  expect(autumnAudio.director.started.death_music).toBe(1);
  expect(autumnAudio.sink.death_music).toMatch(/^ready:/);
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

  // In autumn_camp Fire advances Selivanov's scene-owned monologue without
  // advancing the mounted retail dialogue graph. Its speech therefore stays
  // on slot 144 while presentation moves to the second supplied line.
  await pressKey(page, "Enter");
  await expect
    .poll(async () => {
      const game = await page.evaluate(() => {
        const handle = (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame;
        return JSON.parse(handle.dialogue_json());
      });
      return game.speech.at(-1)?.slot;
    }, { timeout: 15_000 })
    .toBe(144);
});

test("WebGPU level page is fixed to the whole level", async ({ page, browserErrors: _browserErrors }) => {
  // Old shared links may still ask for a single room. The public museum drops
  // that parameter, omits the toggle, and the Rust boundary rejects the old
  // state rather than allowing DOM state to be the only guard.
  const { stage } = await openLevel(page, twoRoomLevel, "objects=set-0&scope=section&test=1");
  expect(await stage.getAttribute("data-render-scope")).toBe("level");
  await expect(stage.locator("[data-level-scope]")).toHaveCount(0);
  await expect(page.locator("[data-level-mode]")).toHaveCount(0);
  expect(new URL(page.url()).searchParams.has("scope")).toBe(false);
  const rejection = await page.evaluate(() => {
    const viewer = (window as unknown as Record<string, any>).__stalkerLevelViewer;
    try {
      viewer.set_render_scope("section");
      return "accepted";
    } catch (error) {
      return String(error);
    }
  });
  expect(rejection).toContain("always render the whole level");
  expect(await page.evaluate(() =>
    (window as unknown as Record<string, any>).__stalkerLevelViewer.render_scope())).toBe("level");
});

test("WebGPU whole-level framing keeps the level fly-only", async ({ page, browserErrors: _browserErrors }, testInfo) => {
  test.setTimeout(120_000);
  const { stage } = await openLevel(page, twoRoomLevel);
  expect(await stage.getAttribute("data-render-scope")).toBe("level");
  const playerPose = await levelCameraState(page);
  expect(playerPose.mode).toBe("fly");

  const scopeState = await page.evaluate(() => {
    const viewer = (window as typeof window & { __stalkerLevelViewer?: any }).__stalkerLevelViewer;
    return { scope: viewer.render_scope(), skyVisible: viewer.sky_visible() };
  });
  // Whole-level scope keeps the recovered sky rather than suppressing it; the
  // room-enclosing boxes are made non-occluding by residency instead, so only
  // the sky of the room holding the camera is drawn.
  expect(scopeState).toEqual({ scope: "level", skyVisible: true });
  const playerView = await captureViewer(page, "__stalkerLevelViewer", 320, 240);
  savePng(testInfo.outputPath("level-page-player-pose-level-scope.png"), playerView.png);
  expect(playerView.opaque).toBe(320 * 240);
  expect(playerView.distinctColors).toBeGreaterThanOrEqual(8);
  expect(playerView.foregroundPixels).toBeGreaterThan(1_000);

  // Framing uses the whole resident level's bounds and must not drop the
  // camera into the removed orbit mode.
  await stage.locator('[data-level-camera="reset"]').click();
  const wholeLevel = await captureViewer(page, "__stalkerLevelViewer", 320, 240);
  savePng(testInfo.outputPath("level-page-whole-level.png"), wholeLevel.png);
  // The recovered background, read from the level's own manifest rather than
  // hard-coded: `configureSublevelEnvironment` disables the M3G colour clear
  // and `fillWorldBackground` paints this colour across the viewport, in every
  // scope. Whole-level scope used to answer black here regardless, which is
  // how a sky-blue level came to be exhibited as a black void.
  const recoveredBackground = await page.evaluate(async () => {
    const exhibit = document.querySelector<HTMLElement>("[data-level-exhibit]");
    const sets = JSON.parse(exhibit?.dataset.placementSets || "[]");
    const manifest = await (await fetch(sets[0].placement_url)).json();
    return manifest.sections.map((section: any) => section.background_color);
  });
  expect(new Set(recoveredBackground).size).toBe(1);
  expect(recoveredBackground[0]).not.toBe(0);
  expect(wholeLevel.backgroundColor).toBe(recoveredBackground[0]);
  expect((await levelCameraState(page)).mode).toBe("fly");
});

// `ForestDecors.m3g`: seven meshes in one palette file, five of them reachable.
const forestDecors = "69e03807ddb703512aa188a12ec2aadadcb9e577b6cbdfac4cd23f9937c1a901";

test("WebGPU M3G palette exhibit draws one node at a time", async ({ page, browserErrors: _browserErrors }, testInfo) => {
  await openViewer(page, forestDecors, "set-0", "webgpu");
  const selector = page.locator("[data-model-node]");
  // Seven addressable meshes plus the explicit whole-file option.
  await expect(selector.locator("option")).toHaveCount(8);
  // The two unreachable twins are labelled as such rather than silently drawn.
  await expect(selector.locator('option[value="6"]')).toHaveText(/unused/);
  await expect(selector.locator('option[value="7"]')).toHaveText(/unused/);
  await expect(page.locator(".museum-panel")).toHaveCount(0);

  const selection = () =>
    page.evaluate(() => [...(window as unknown as Record<string, any>).__stalkerMuseumViewer.node_selection()]);
  const settle = () => page.evaluate(() => new Promise<void>((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
  }));
  // The exhibit opens on a single placed node, and says so in the URL.
  expect(await selection()).toEqual([1]);
  expect(new URL(page.url()).searchParams.get("node")).toBe("1");

  await settle();
  const single = await captureViewer(page, "__stalkerMuseumViewer", 200, 160);
  const pose = await page.evaluate(() =>
    (window as unknown as Record<string, any>).__stalkerMuseumViewer.camera_state_json());

  // A different palette entry is a different exhibit, not a different corner
  // of the same one.
  await selector.selectOption("6");
  expect(await selection()).toEqual([6]);
  await settle();
  const twin = await captureViewer(page, "__stalkerMuseumViewer", 200, 160);
  expect(twin.png).not.toBe(single.png);
  expect(twin.foregroundPixels).toBeGreaterThan(0);
  savePng(testInfo.outputPath("forest-decors-node-6.png"), twin.png);

  // The whole file is reachable, and from the same camera it is visibly more
  // than any one entry -- which is exactly the arrangement the game never had.
  await selector.selectOption("all");
  expect(await selection()).toEqual([]);
  await page.evaluate((state) => {
    (window as unknown as Record<string, any>).__stalkerMuseumViewer.set_camera_state_json(state);
  }, pose);
  await settle();
  const whole = await captureViewer(page, "__stalkerMuseumViewer", 200, 160);
  expect(whole.foregroundPixels).toBeGreaterThan(single.foregroundPixels);
  savePng(testInfo.outputPath("forest-decors-whole-palette.png"), whole.png);
});
