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
) {
  await page.goto(`/museum/${sha256}/?textures=${textureSet}&test=1`, { waitUntil: "networkidle" });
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
