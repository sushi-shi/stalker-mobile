import { expect, test as base, type Page } from "@playwright/test";

export const test = base.extend<{ browserErrors: string[] }>({
  browserErrors: async ({ page }, use) => {
    const errors: string[] = [];
    page.on("console", (message) => {
      if (message.type() === "error" && !message.location().url.endsWith("/favicon.ico")) {
        errors.push(`console: ${message.text()}`);
      }
    });
    page.on("pageerror", (error) => errors.push(`page: ${error.message}`));
    page.on("requestfailed", (request) => {
      // ERR_ABORTED is a cancellation, not a failure: museum selections
      // navigate, and navigating away aborts the idle warm's in-flight
      // fetches. Real network failures report their own error codes.
      if (request.failure()?.errorText === "net::ERR_ABORTED") return;
      errors.push(`request: ${request.method()} ${request.url()} (${request.failure()?.errorText})`);
    });
    await use(errors);
    expect(errors, "browser console/page/network errors").toEqual([]);
  },
});

export { expect };

export interface CameraPose {
  yawOffset?: number;
  pitch?: number;
  distanceScale?: number;
  inspection?: boolean;
  animationTimeMs?: number;
}

export async function openViewer(
  page: Page,
  sha256: string,
  textureSet = "set-0",
  expectedBackend = "webgl2",
  // An exhibit whose renderer is one card among several — the reconstructed
  // effect behind a plain texture — opens on that card by name.
  node?: string,
) {
  const address = `?textures=${textureSet}${node ? `&node=${node}` : ""}&test=1`;
  await page.goto(`/museum/${sha256}/${address}`, { waitUntil: "networkidle" });
  const host = page.locator("[data-rust-viewer]");
  await expect
    .poll(async () => {
      if (await host.getAttribute("data-viewer-error")) return "error";
      return await host.getAttribute("data-viewer-ready") === "true" ? "ready" : "pending";
    }, { timeout: 30_000, message: "viewer should become ready or report its initialization error" })
    .not.toBe("pending");
  const initializationError = await host.getAttribute("data-viewer-error");
  if (initializationError) throw new Error(`viewer initialization failed: ${initializationError}`);
  await expect(host).not.toHaveAttribute("data-viewer-error", /.+/);
  await expect(host).toHaveAttribute("data-renderer-backend", expectedBackend);
  await expect(host.locator("[data-viewer-loading]")).toHaveCount(0);
  await expect(host.locator(".viewer-fallback")).toHaveCount(0);
  return { host, canvas: host.locator("canvas") };
}

export async function setPose(page: Page, pose: CameraPose = {}) {
  await page.evaluate((requested) => {
    const viewer = (window as typeof window & { __stalkerMuseumViewer?: any }).__stalkerMuseumViewer;
    if (!viewer) throw new Error("test viewer handle was not published");
    const state = JSON.parse(viewer.camera_state_json());
    state.yaw += requested.yawOffset ?? 0;
    if (requested.pitch !== undefined) state.pitch = requested.pitch;
    state.distance *= requested.distanceScale ?? 1;
    viewer.set_camera_state_json(JSON.stringify(state));
    if (requested.inspection !== undefined) viewer.set_show_back_faces(requested.inspection);
    viewer.set_animation_playing(false);
    viewer.set_animation_time_ms(requested.animationTimeMs ?? 0);
  }, pose);
  await page.evaluate(() => new Promise<void>((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
  }));
}

export async function cameraState(page: Page) {
  return page.evaluate(() => {
    const viewer = (window as typeof window & { __stalkerMuseumViewer?: any }).__stalkerMuseumViewer;
    if (!viewer) throw new Error("test viewer handle was not published");
    return JSON.parse(viewer.camera_state_json());
  });
}

export async function openLevel(
  page: Page,
  sha256: string,
  parameters = "objects=set-0&test=1",
) {
  await page.goto(`/museum/${sha256}/?${parameters}`, { waitUntil: "networkidle" });
  const stage = page.locator("[data-level-scene-stage]");
  await expect
    .poll(async () => {
      // The ready attribute is probed first: a successfully started viewer
      // *removes* its loading node, and an auto-waiting textContent() on the
      // removed node would hang the poll instead of resolving it.
      if (await stage.getAttribute("data-viewer-ready") === "true") return "ready";
      const error = await stage
        .locator("[data-level-loading]")
        .textContent({ timeout: 250 })
        .catch(() => null);
      if (error?.startsWith("viewer error:")) return error;
      return "pending";
    }, { timeout: 60_000, message: "level viewer should become ready or report its initialization error" })
    .toBe("ready");
  return { stage, canvas: stage.locator("canvas") };
}

export async function levelCameraState(page: Page) {
  return page.evaluate(() => {
    const viewer = (window as typeof window & { __stalkerLevelViewer?: any }).__stalkerLevelViewer;
    if (!viewer) throw new Error("test level viewer handle was not published");
    return JSON.parse(viewer.camera_state_json());
  });
}

/// The deployed play page, ready to draw. The generous allowance is the
/// software adapter's first pipeline compile, not network time.
export async function openPlay(page: Page) {
  await page.goto("/play/?test=1", { waitUntil: "networkidle" });
  const canvas = page.locator("[data-play-canvas]");
  await expect(canvas).toHaveAttribute("data-render-ready", "true", { timeout: 120_000 });
  return canvas;
}

/// The recovered chrome flow's active screen, by its shared
/// `ChromeScreen::name()` (main_menu/narrative/playing/list/...).
export const chromeScreen = (page: Page) =>
  page.evaluate(() =>
    (window as typeof window & { __stalkerPlayGame?: any }).__stalkerPlayGame.chrome_screen());

/// A real keypress through the page's recovered key mapping. Focus is
/// blurred first so the key cannot re-activate the last clicked button.
export const pressKey = async (page: Page, code: string) => {
  await page.evaluate(() => (document.activeElement as HTMLElement | null)?.blur?.());
  await page.keyboard.press(code);
};

/// Drives the recovered boot flow into gameplay: the first-boot ENABLE_SOUND
/// confirmation ("yes" on the right soft key) when it is up, fire on the
/// default "New game" row, then the right-soft-key narrative skip. Every
/// step is screen-polled: fixed sleeps have already shipped one flake.
export const enterPlaying = async (page: Page) => {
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

/// A numeric DOM attribute, with absence kept distinguishable from zero.
///
/// `getAttribute` answers `null` for an attribute that is not there, and
/// `Number(null)` is `0` -- as is `Number("")`. So a HUD that stopped
/// publishing a value reads as a HUD publishing a legitimate zero, and every
/// count this project puts in the DOM (ammo, health, section index) has zero
/// as a real reachable value. Throwing here makes the two cases different
/// again, and names the attribute that went missing.
export async function numericAttribute(
  page: Page,
  selector: string,
  attribute: string,
): Promise<number> {
  const raw = await page.locator(selector).getAttribute(attribute);
  if (raw === null) throw new Error(`${selector} has no ${attribute} attribute`);
  if (!/^-?\d+(\.\d+)?$/.test(raw.trim())) {
    throw new Error(`${selector} ${attribute} is ${JSON.stringify(raw)}, not a number`);
  }
  return Number(raw);
}
