import { defineConfig } from "@playwright/test";

const chromium = process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH;
if (!chromium) {
  throw new Error("PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH is unset; run tests through `nix develop`");
}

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
  snapshotPathTemplate: "{testDir}/snapshots/{projectName}/{arg}{ext}",
  fullyParallel: false,
  workers: 1,
  retries: 0,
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
    baseURL: "http://127.0.0.1:4323",
    viewport: { width: 1_280, height: 800 },
    deviceScaleFactor: 1,
    colorScheme: "dark",
    locale: "en-US",
    timezoneId: "UTC",
    launchOptions: { executablePath: chromium },
  },
  webServer: {
    command: "python3 -m http.server 4323 --directory _dist",
    url: "http://127.0.0.1:4323/museum/",
    reuseExistingServer: !process.env.CI,
    timeout: 30_000,
  },
  projects: [
    {
      name: "chromium-webgl2-swiftshader",
      testMatch: [/(museum\.(visual|ui)|encyclopedia\.visual|archive\.urls)\.spec\.ts/],
      use: {
        launchOptions: {
          executablePath: chromium,
          args: [...deterministicArgs, "--disable-features=WebGPU,WebGPUService"],
        },
      },
    },
    {
      name: "chromium-webgpu-swiftshader-smoke",
      testMatch: /webgpu\.smoke\.spec\.ts/,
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
