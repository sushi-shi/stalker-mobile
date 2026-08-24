import { defineConfig } from "@playwright/test";

const chromium = process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH;
if (!chromium) {
  throw new Error("PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH is unset; run tests through `nix develop`");
}

// `reuseExistingServer` will happily adopt whatever is already listening on
// this port, including a preview server another worktree left running over its
// own `_dist`. The suite then passes or fails on a site this checkout never
// built. Point parallel checkouts at different ports instead.
const port = Number(process.env.STALKER_SITE_PORT ?? 4323);

const deterministicArgs = [
  "--use-gl=angle",
  "--use-angle=swiftshader",
  "--enable-unsafe-swiftshader",
  "--enable-webgl",
  "--ignore-gpu-blocklist",
  "--disable-gpu-sandbox",
  "--force-color-profile=srgb",
  "--disable-lcd-text",
  "--font-render-hinting=none",
];

export default defineConfig({
  testDir: "./tests/browser",
  outputDir: "./_test-results",
  // Refuse to run against a `_dist` that predates the current `_public`:
  // `pnpm wasm` and the data exports write `_public`, only `astro build`
  // copies it forward, and the server below serves `_dist`.
  globalSetup: "./tests/browser/freshness.setup.mjs",
  snapshotPathTemplate: "{testDir}/snapshots/{projectName}/{arg}{ext}",
  fullyParallel: false,
  workers: 1,
  retries: 0,
  // A `test.only` left in any spec silently narrows the whole browser gate to
  // one test and still exits 0. `just check` cannot tell that run apart from a
  // full one, so refuse it outright rather than trusting the diff review.
  forbidOnly: true,
  reporter: [["list"], ["html", { outputFolder: "_playwright-report", open: "never" }]],
  expect: {
    timeout: 15_000,
    toHaveScreenshot: {
      animations: "disabled",
      caret: "hide",
      maxDiffPixelRatio: 0.001,
    },
  },
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    viewport: { width: 1_280, height: 800 },
    deviceScaleFactor: 1,
    colorScheme: "dark",
    locale: "en-US",
    timezoneId: "UTC",
    launchOptions: { executablePath: chromium },
  },
  webServer: {
    command: `python3 -m http.server ${port} --directory _dist`,
    url: `http://127.0.0.1:${port}/museum/`,
    reuseExistingServer: !process.env.CI,
    timeout: 30_000,
  },
  projects: [
    {
      name: "chromium-webgl2-swiftshader",
      testMatch: [/(museum\.(visual|ui)|encyclopedia\.visual|helpers)\.spec\.ts/],
      use: {
        launchOptions: {
          executablePath: chromium,
          args: [...deterministicArgs, "--disable-features=WebGPU,WebGPUService"],
        },
      },
    },
    {
      name: "chromium-webgpu-swiftshader-smoke",
      // The `/play/` specs join this project rather than the WebGL2 one: the
      // game's resident renderer needs a working adapter, and the local
      // Chromium WebGL2 SwiftShader build reports none environment-wide.
      testMatch: /(webgpu\.smoke|museum\.(level|viewer)\.ui|play\.(smoke|vibration))\.spec\.ts/,
      use: {
        launchOptions: {
          executablePath: chromium,
          // Vulkan compositing on SwiftShader is required, not cosmetic:
          // without it viz has no SharedImageBackingFactory that can serve
          // WebGPU swapchain usage, the first canvas present fails
          // ("Could not find SharedImageBackingFactory ...
          // WebGPUSwapBufferProvider"), and Chromium then destroys the
          // GPUDevice, which rejects every later mapAsync readback with
          // "A valid external Instance reference no longer exists".
          args: [
            ...deterministicArgs,
            "--enable-unsafe-webgpu",
            "--enable-features=Vulkan",
            "--use-vulkan=swiftshader",
          ],
        },
      },
    },
  ],
});
