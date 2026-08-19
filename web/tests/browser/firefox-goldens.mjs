import { spawn, spawnSync } from "node:child_process";
import { createServer } from "node:http";
import { mkdtemp, mkdir, readFile, stat, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { dirname, extname, join, resolve, sep } from "node:path";
import { createServer as createTcpServer } from "node:net";

const update = process.argv.includes("--update");
const webRoot = resolve(import.meta.dirname, "../..");
const distRoot = join(webRoot, "_dist");
const baselineRoot = join(import.meta.dirname, "snapshots", "firefox-webgl2");
const resource = "4ba85caf5d17b4fec48070fc18d19073ec8bcf13f4e3f3fa9ff2c471f7e0702c";
const uazK750 = "0584ffd3b272773097d240d20c86ee32de1ed3be4e3aa441105e8998690ad62d";
const uazK500 = "9d5e3311a633848651199ee77671d64e2a09505522545d1243a6acc86471be7b";
const twoRoomLevel = "b0ad2a3f56dc9c62d8491716822784e10b1f80181473b3b7e3a5100915fdf7b3";
// The M3G `l0` under the N70 object set: the lineage whose
// `ForestDecors.m3g` foliage declares `CompositingMode.ALPHA`. The Mascot
// `l0` above has none, so it cannot see that failure class at all.
const m3gLevel = "dfd5a5dc87b5e89e6e6edf95cfc63928e34d066bb78a9d9f1a2ca1a92e5b44c9";
const m3gLevelSet = "set-6";
const viewport = { width: 1280, height: 800 };
const poses = [
  { name: "room-z1-default", yawOffset: 0, pitch: 0.25 },
  { name: "room-z1-quarter", yawOffset: Math.PI / 2, pitch: 0.1 },
  { name: "room-z1-rear", yawOffset: Math.PI, pitch: 0.25 },
  { name: "room-z1-low", yawOffset: Math.PI * 1.5, pitch: -0.45 },
];
const mimeTypes = new Map([
  [".css", "text/css"], [".html", "text/html"], [".js", "text/javascript"],
  [".json", "application/json"], [".png", "image/png"], [".svg", "image/svg+xml"],
  [".wasm", "application/wasm"],
]);

/// A pixel counts as differing when any channel is off by more than this much
/// of the full range. "0" means exact: one step out of 255 on one channel is a
/// difference.
///
/// The previous `-fuzz 1%` masked everything up to 2.55/255, which is most of
/// the lighting and blending changes this gate exists to notice. Nothing needs
/// the slack: the browser, the driver, the software WebRender backend and the
/// scene are all pinned, the animation clock is stopped before every capture,
/// and repeated captures across separate Firefox sessions agree exactly.
const CHANNEL_TOLERANCE = "0";

/// How many pixels may differ before the gate fails.
///
/// Zero, for the same reason: the measured session-to-session drift is zero,
/// so any nonzero budget is slack nobody has evidence for -- and slack is how
/// this gate got here. If a genuinely nondeterministic pixel ever appears,
/// raise this deliberately with the count and the cause written down, rather
/// than widening `CHANNEL_TOLERANCE` and hiding it.
const MAXIMUM_DIFFERING_PIXELS = 0;

const delay = (milliseconds) => new Promise((resolveDelay) => setTimeout(resolveDelay, milliseconds));

async function freePort() {
  return new Promise((resolvePort, reject) => {
    const server = createTcpServer();
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close((error) => error ? reject(error) : resolvePort(port));
    });
  });
}

async function startStaticServer() {
  const server = createServer(async (request, response) => {
    try {
      const pathname = decodeURIComponent(new URL(request.url, "http://localhost").pathname);
      const relative = pathname.replace(/^\/+/, "");
      let target = resolve(distRoot, relative);
      if (!target.startsWith(`${distRoot}${sep}`) && target !== distRoot) {
        response.writeHead(403).end();
        return;
      }
      if (pathname.endsWith("/") || (await stat(target).catch(() => null))?.isDirectory()) {
        target = join(target, "index.html");
      }
      const body = await readFile(target);
      response.writeHead(200, { "content-type": mimeTypes.get(extname(target)) ?? "application/octet-stream" });
      response.end(body);
    } catch {
      response.writeHead(404).end();
    }
  });
  await new Promise((resolveListen, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", resolveListen);
  });
  return server;
}

async function webdriver(method, endpoint, body) {
  const response = await fetch(endpoint, {
    method,
    headers: body === undefined ? undefined : { "content-type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const payload = await response.json();
  if (!response.ok || payload.value?.error) {
    throw new Error(payload.value?.message ?? `WebDriver ${method} ${endpoint} failed`);
  }
  return payload.value;
}

async function waitFor(predicate, message, timeout = 30_000) {
  const deadline = Date.now() + timeout;
  let last;
  while (Date.now() < deadline) {
    last = await predicate();
    if (last) return last;
    await delay(100);
  }
  throw new Error(`${message}; last result: ${JSON.stringify(last)}`);
}

/// Refuse to compare goldens against a bundle that predates the renderer.
///
/// This harness serves a prebuilt `web/_dist`; it does not build one. So a
/// renderer change that is never compiled into the bundle leaves this test
/// reporting "matched 4 goldens" for code it never ran -- which was verified
/// by gutting the rasteriser's lighting and watching this stay green. The
/// staleness check is here rather than a `site-build` dependency so the target
/// stays a fast canary, but it must now say so out loud instead of lying.
async function assertBundleIsNotStale() {
  const bundlePath = join(distRoot, "wasm", "stalker-web", "stalker_web_bg.wasm");
  const bundle = await stat(bundlePath).catch(() => null);
  if (!bundle) {
    // Not "skip": a moved bundle would silently disable this check, which is
    // the same class of failure it exists to catch.
    throw new Error(`${bundlePath}: no wasm bundle; run \`just site-build\` first`);
  }
  const sources = [
    join(webRoot, "..", "apps", "stalker-museum-wasm", "src"),
    join(webRoot, "..", "crates", "stalker-gpu", "src"),
    join(webRoot, "..", "crates", "stalker-scene", "src"),
    join(webRoot, "..", "crates", "stalker-formats", "src"),
  ];
  let newest = 0;
  let newestPath = "";
  for (const root of sources) {
    for (const file of await collectFiles(root)) {
      const info = await stat(file);
      if (info.mtimeMs > newest) {
        newest = info.mtimeMs;
        newestPath = file;
      }
    }
  }
  if (newest > bundle.mtimeMs) {
    throw new Error(
      `web/_dist is older than ${newestPath}; the goldens would be compared ` +
      "against a bundle that predates the renderer. Run `just site-build` first.",
    );
  }
}

async function collectFiles(root) {
  const { readdir } = await import("node:fs/promises");
  const entries = await readdir(root, { withFileTypes: true });
  const out = [];
  for (const entry of entries) {
    const full = join(root, entry.name);
    if (entry.isDirectory()) {
      out.push(...(await collectFiles(full)));
    } else {
      out.push(full);
    }
  }
  return out;
}

function magick(args, what) {
  const result = spawnSync("magick", args, { encoding: "utf8" });
  if (result.error) throw new Error(`${what}: could not run magick: ${result.error.message}`);
  if (result.status !== 0) {
    throw new Error(`${what}: magick exited ${result.status}: ${(result.stderr ?? "").trim()}`);
  }
  return (result.stdout ?? "").trim();
}

function imageSize(path) {
  const printed = magick(["identify", "-format", "%wx%h", path], `identify ${path}`);
  const match = /^(\d+)x(\d+)$/.exec(printed);
  if (!match) throw new Error(`identify ${path}: expected WxH, got ${JSON.stringify(printed)}`);
  return { width: Number(match[1]), height: Number(match[2]) };
}

/// The number of pixels where `actual` is off `baseline` by more than
/// `tolerance` on some channel, plus a mask showing which ones.
///
/// Deliberately not `magick compare -metric AE`. That metric is documented as
/// "number of different pixels", and this harness believed it: it read the
/// printed value and compared it against 0.1% of the canvas. It is not a pixel
/// count on ImageMagick 7.1.2. It prints the quantum-scaled sum of the mean
/// per-channel absolute error, so one black-to-white pixel prints as "65535"
/// while a hundred pixels one step off in one channel print as "8566.67" --
/// two numbers that a pixel budget cannot order correctly, at a scale a future
/// release is free to redefine again. (The first defect was smaller and
/// upstream of this one: the value arrived as "3.5848e+09" and `parseInt`
/// stopped at the ".", so 54,700 wrong pixels read as "3" and cleared a
/// 626-pixel budget for months.)
///
/// So the quantity is built here instead of read from a tool: threshold the
/// per-pixel maximum channel difference to a 0/1 mask, and the mask's mean
/// times its pixel count is exactly the number of differing pixels. It is an
/// integer bounded by the image, it means one thing, and `verifyComparator`
/// re-derives it from known perturbations on every run.
function differingPixels(baselinePath, actualPath, maskPath, tolerance = CHANNEL_TOLERANCE) {
  const printed = magick([
    baselinePath, actualPath,
    "-compose", "difference", "-composite",
    "-separate", "-evaluate-sequence", "max",
    "-threshold", tolerance,
    ...(maskPath ? ["-write", maskPath] : []),
    "-format", "%[fx:int(mean*w*h+0.5)]", "info:",
  ], `compare ${baselinePath} against ${actualPath}`);
  // Whole digits only. Scientific notation, a float, or a stray word is the
  // tool telling us it no longer means what we think, and that must stop the
  // gate rather than round to something plausible.
  if (!/^\d+$/.test(printed)) {
    throw new Error(`compare ${baselinePath}: expected a whole pixel count, got ${JSON.stringify(printed)}`);
  }
  return Number(printed);
}

/// Compare one capture, returning a failure line or `null`.
function compareGolden(name, baselinePath, actualPath, maskPath) {
  const baselineSize = imageSize(baselinePath);
  const actualSize = imageSize(actualPath);
  // `-compose difference -composite` takes the first image's geometry, so a
  // capture larger than its baseline would be compared only where they
  // overlap. Refuse instead of comparing a crop.
  if (baselineSize.width !== actualSize.width || baselineSize.height !== actualSize.height) {
    return `${name}: captured ${actualSize.width}x${actualSize.height}, baseline is ${baselineSize.width}x${baselineSize.height}`;
  }
  const total = baselineSize.width * baselineSize.height;
  const differing = differingPixels(baselinePath, actualPath, maskPath);
  if (differing > total) {
    throw new Error(`${name}: ${differing} differing pixels in a ${total}-pixel image; the comparator is not returning a count`);
  }
  if (differing > MAXIMUM_DIFFERING_PIXELS) {
    return `${name}: ${differing} of ${total} pixels differ (allowed ${MAXIMUM_DIFFERING_PIXELS}); mask ${maskPath}`;
  }
  console.log(`  ${name}: ${differing} of ${total} pixels differ`);
  return null;
}

/// Prove the comparator can both agree and disagree, before trusting it.
///
/// A gate that never fails and a gate that cannot fail look identical from a
/// green run; this one was the second kind for its whole life. So every run
/// now re-establishes, from perturbations whose differing-pixel count is known
/// by construction, that the number `compareGolden` reports is that count --
/// and that the budget rejects one pixel over it and accepts one pixel under.
async function verifyComparator(scratch) {
  const base = join(scratch, "comparator-base.png");
  const oneStep = join(scratch, "comparator-one-step.png");
  const block = join(scratch, "comparator-block.png");
  const overBudget = join(scratch, "comparator-over-budget.png");
  const atBudget = join(scratch, "comparator-at-budget.png");
  const span = 7;
  // Same geometry as a golden, so the self-test exercises the sizes the real
  // comparison uses; flat and known, so every perturbation below has a
  // differing-pixel count that is certain rather than argued. The perturbed
  // regions below are one row tall, so they stay inside this width.
  const width = 950;
  const height = 658;
  magick(["-size", `${width}x${height}`, "xc:rgb(40,60,40)", `PNG24:${base}`], "build the self-test image");
  // One pixel, one channel, one step out of 255: the smallest difference the
  // gate claims to see. If a fuzz ever creeps back in, this stops being 1.
  magick([base, "+antialias", "-fill", "rgb(41,60,40)", "-draw", "point 400,300", `PNG24:${oneStep}`], "build the one-step image");
  magick([base, "-region", `${span}x${span}+100+100`, "-negate", `PNG24:${block}`], "build the block image");
  const known = [
    ["identical images", base, base, 0],
    ["one pixel one step off", base, oneStep, 1],
    [`a ${span}x${span} block`, base, block, span * span],
  ];
  for (const [label, left, right, expected] of known) {
    const measured = differingPixels(left, right, undefined);
    if (measured !== expected) {
      throw new Error(`comparator self-test: ${label} counted ${measured}, expected ${expected}`);
    }
  }
  // ...and that the budget is applied to that count at exactly the right
  // place. `compareGolden` returns a failure line, so these assert on the
  // production decision and not on a number some other code re-derives.
  magick([base, "-region", `${MAXIMUM_DIFFERING_PIXELS + 1}x1+50+50`, "-negate", `PNG24:${overBudget}`], "build the over-budget image");
  if (compareGolden("self-test", base, base, undefined) !== null) {
    throw new Error("comparator self-test: an identical image did not pass");
  }
  const rejected = compareGolden("self-test", base, overBudget, undefined);
  if (rejected === null || !rejected.includes(`${MAXIMUM_DIFFERING_PIXELS + 1} of ${width * height} pixels differ`)) {
    throw new Error(`comparator self-test: ${MAXIMUM_DIFFERING_PIXELS + 1} differing pixels were not rejected (got ${rejected})`);
  }
  if (MAXIMUM_DIFFERING_PIXELS > 0) {
    magick([base, "-region", `${MAXIMUM_DIFFERING_PIXELS}x1+50+50`, "-negate", `PNG24:${atBudget}`], "build the at-budget image");
    if (compareGolden("self-test", base, atBudget, undefined) !== null) {
      throw new Error(`comparator self-test: ${MAXIMUM_DIFFERING_PIXELS} differing pixels were rejected inside the budget`);
    }
  }
  console.log(
    `comparator self-test: counts are exact, and the budget rejects `
    + `${MAXIMUM_DIFFERING_PIXELS + 1} differing pixel(s)`,
  );
}

async function main() {
  const actualRoot = await mkdtemp(join(tmpdir(), "stalker-firefox-goldens-"));
  // Before the browser, before the bundle: if the comparator cannot tell two
  // images apart there is no point capturing any.
  await verifyComparator(actualRoot);
  if (process.argv.includes("--self-test-only")) return;
  await assertBundleIsNotStale();
  await stat(join(distRoot, "museum", resource, "index.html"));
  const levelManifest = JSON.parse(await readFile(join(
    distRoot,
    "generated",
    "derived",
    twoRoomLevel,
    "placement-set-0-v5.json",
  ), "utf8"));
  const destinationCamera = levelManifest.sections[1].viewpoints[0].camera;
  const staticServer = await startStaticServer();
  const staticPort = staticServer.address().port;
  const driverPort = await freePort();
  const driver = spawn(process.env.GECKODRIVER_EXECUTABLE_PATH ?? "geckodriver", ["--port", String(driverPort)], {
    stdio: ["ignore", "pipe", "pipe"],
  });
  let driverLog = "";
  driver.stdout.on("data", (chunk) => { driverLog += chunk; });
  driver.stderr.on("data", (chunk) => { driverLog += chunk; });
  const driverBase = `http://127.0.0.1:${driverPort}`;
  let sessionId;
  try {
    await waitFor(async () => fetch(`${driverBase}/status`).then((response) => response.ok).catch(() => false), "geckodriver did not start");
    const created = await webdriver("POST", `${driverBase}/session`, {
      capabilities: { alwaysMatch: {
        browserName: "firefox",
        "moz:firefoxOptions": {
          binary: process.env.FIREFOX_EXECUTABLE_PATH,
          args: ["-headless"],
          prefs: {
            "browser.cache.disk.enable": false,
            "browser.cache.memory.enable": false,
            "gfx.webrender.software": true,
            "webgl.force-enabled": true,
          },
        },
      } },
    });
    sessionId = created.sessionId;
    const session = `${driverBase}/session/${sessionId}`;
    await webdriver("POST", `${session}/window/rect`, { x: 0, y: 0, ...viewport });
    await webdriver("POST", `${session}/url`, {
      url: `http://127.0.0.1:${staticPort}/museum/${resource}/?textures=set-0&test=1`,
    });
    const ready = await waitFor(async () => {
      const result = await webdriver("POST", `${session}/execute/sync`, {
        script: "const host=document.querySelector('[data-rust-viewer]'); return {ready:host?.dataset.viewerReady==='true',error:host?.dataset.viewerError,backend:host?.dataset.rendererBackend};",
        args: [],
      });
      if (result.error) throw new Error(`viewer initialization failed: ${result.error}`);
      return result.ready ? result : false;
    }, "viewer did not initialize");
    if (ready.backend !== "webgl2") throw new Error(`expected webgl2, got ${ready.backend}`);
    const baseState = await webdriver("POST", `${session}/execute/sync`, {
      script: "document.querySelectorAll('.viewer-toolbar,.fly-hint').forEach((node)=>node.style.visibility='hidden'); const viewer=window.__stalkerMuseumViewer; viewer.set_animation_playing(false); viewer.set_animation_time_ms(0); viewer.set_show_back_faces(true); return JSON.parse(viewer.camera_state_json());",
      args: [],
    });
    const element = await webdriver("POST", `${session}/element`, { using: "css selector", value: "[data-rust-viewer] canvas" });
    const elementId = element["element-6066-11e4-a52e-4f735466cecf"];
    const failures = [];
    for (const pose of poses) {
      await webdriver("POST", `${session}/execute/async`, {
        script: "const state=arguments[0],done=arguments[1]; const viewer=window.__stalkerMuseumViewer; viewer.set_camera_state_json(JSON.stringify(state)); requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(done)));",
        args: [{ ...baseState, yaw: baseState.yaw + pose.yawOffset, pitch: pose.pitch }],
      });
      const png = await webdriver("GET", `${session}/element/${elementId}/screenshot`);
      const actualPath = join(actualRoot, `${pose.name}.png`);
      await writeFile(actualPath, Buffer.from(png, "base64"));
      const baselinePath = join(baselineRoot, `${pose.name}.png`);
      if (update) {
        await mkdir(dirname(baselinePath), { recursive: true });
        await writeFile(baselinePath, Buffer.from(png, "base64"));
        continue;
      }
      if (!(await stat(baselinePath).catch(() => null))) {
        failures.push(`${pose.name}: missing baseline (run with --update)`);
        continue;
      }
      const failure = compareGolden(
        pose.name,
        baselinePath,
        actualPath,
        join(actualRoot, `${pose.name}.diff.png`),
      );
      if (failure) failures.push(`${failure}; captured ${actualPath}`);
    }
    // Standalone texture variants are decoded and uploaded before the loading
    // cover leaves. Prove that the selector is a resident bind-group swap: no
    // navigation, no second loading state, no resource request, and no camera
    // reconstruction that merely happens to resemble the old pose.
    const textureSwitch = await webdriver("POST", `${session}/execute/async`, {
      script: "const done=arguments[arguments.length-1],host=document.querySelector('[data-rust-viewer]'),selector=document.querySelector('[data-texture-set]'),viewer=window.__stalkerMuseumViewer,before=JSON.parse(viewer.camera_state_json()),resources=performance.getEntriesByType('resource').length; if(selector.options.length!==2)throw new Error('texture selector is incomplete'); window.__stalkerTextureViewerIdentity=viewer; window.__stalkerTexturePageToken=Math.random(); selector.value='set-1'; selector.dispatchEvent(new Event('change',{bubbles:true})); setTimeout(()=>done({same:window.__stalkerMuseumViewer===window.__stalkerTextureViewerIdentity,token:window.__stalkerTexturePageToken,loading:Boolean(document.querySelector('[data-viewer-loading]')),active:host.dataset.activeTextureSet,query:new URL(location.href).searchParams.get('textures'),resourcesBefore:resources,resourcesAfter:performance.getEntriesByType('resource').length,before,after:JSON.parse(window.__stalkerMuseumViewer.camera_state_json())}),500);",
      args: [],
    });
    if (!textureSwitch.same || typeof textureSwitch.token !== "number") {
      throw new Error("texture switching replaced the viewer or its document");
    }
    if (textureSwitch.loading) throw new Error("texture switching re-entered the loading state");
    if (textureSwitch.active !== "set-1" || textureSwitch.query !== "set-1") {
      throw new Error(`texture selector, viewer, and URL disagree: ${JSON.stringify(textureSwitch)}`);
    }
    if (textureSwitch.resourcesAfter !== textureSwitch.resourcesBefore) {
      throw new Error(`texture switching loaded another resource: ${JSON.stringify(textureSwitch)}`);
    }
    if (
      textureSwitch.after.mode !== textureSwitch.before.mode
      || !textureSwitch.after.target.every((value, index) => Math.abs(value - textureSwitch.before.target[index]) < 1e-5)
      || Math.abs(textureSwitch.after.yaw - textureSwitch.before.yaw) >= 1e-5
      || Math.abs(textureSwitch.after.pitch - textureSwitch.before.pitch) >= 1e-5
      || Math.abs(textureSwitch.after.distance - textureSwitch.before.distance) >= 1e-5
    ) throw new Error(`texture switching changed the camera: ${JSON.stringify(textureSwitch)}`);
    await webdriver("POST", `${session}/url`, {
      url: `http://127.0.0.1:${staticPort}/museum/${uazK750}/?test=1`,
    });
    await waitFor(async () => webdriver("POST", `${session}/execute/sync`, {
      script: "return document.querySelector('[data-rust-viewer]')?.dataset.viewerReady==='true';",
      args: [],
    }), "UAZ viewer did not initialize");
    const beforeBuildSwitch = await webdriver("POST", `${session}/execute/sync`, {
      script: "const viewer=window.__stalkerMuseumViewer,state=JSON.parse(viewer.camera_state_json()); state.yaw+=0.42; state.pitch=-0.31; viewer.set_camera_state_json(JSON.stringify(state)); const model=document.querySelector('[data-model-version]'); const build=document.querySelector('[data-museum-build]'); if(model.options.length!==2||document.querySelectorAll('[data-model-version-link]').length!==2||build.options.length!==26) throw new Error('version/build controls are incomplete'); build.value='sony-ericsson-k500.jar'; build.dispatchEvent(new Event('change',{bubbles:true})); return JSON.parse(viewer.camera_state_json());",
      args: [],
    });
    const afterBuildSwitch = await waitFor(async () => {
      const result = await webdriver("POST", `${session}/execute/sync`, {
        script: "const host=document.querySelector('[data-rust-viewer]'); if(!location.pathname.includes(arguments[0])||host?.dataset.viewerReady!=='true'||!window.__stalkerMuseumViewer)return null; return {state:JSON.parse(window.__stalkerMuseumViewer.camera_state_json()),build:document.querySelector('[data-museum-build]').value,previous:document.querySelector('[data-museum-previous]').href,next:document.querySelector('[data-museum-next]').href};",
        args: [uazK500],
      });
      return result || false;
    }, "museum build lens did not route to the SEK500 UAZ");
    for (const field of ["yaw", "pitch", "distance"]) {
      if (Math.abs(beforeBuildSwitch[field] - afterBuildSwitch.state[field]) > 1e-5) {
        throw new Error(`museum build switch changed camera ${field}`);
      }
    }
    if (
      afterBuildSwitch.build !== "sony-ericsson-k500.jar"
      || !afterBuildSwitch.previous.includes("build=sony-ericsson-k500.jar")
      || !afterBuildSwitch.next.includes("build=sony-ericsson-k500.jar")
    ) throw new Error("museum build lens did not scope exhibit navigation");
    await webdriver("POST", `${session}/url`, {
      url: `http://127.0.0.1:${staticPort}/museum/${twoRoomLevel}/?objects=set-0&scope=section&test=1`,
    });
    await waitFor(async () => {
      const result = await webdriver("POST", `${session}/execute/sync`, {
        script: "const stage=document.querySelector('[data-level-scene-stage]'),loading=document.querySelector('[data-level-loading]'); return {ready:stage?.dataset.viewerReady==='true',error:loading?.textContent?.startsWith('viewer error:')?loading.textContent:null};",
        args: [],
      });
      if (result.error) throw new Error(result.error);
      return result.ready;
    }, "two-room level viewer did not initialize", 60_000);
    const initialSection = levelManifest.initial_section_index;
    const initialViewpoint = levelManifest.initial_viewpoint_index;
    const playerCamera = levelManifest.sections
      .find((section) => section.index === initialSection)
      ?.viewpoints.find((viewpoint) => viewpoint.index === initialViewpoint)?.camera;
    const flyBefore = await webdriver("POST", `${session}/execute/sync`, {
      script: "const viewer=window.__stalkerLevelViewer; viewer.set_animation_playing(false); viewer.set_animation_time_ms(0); const stage=document.querySelector('[data-level-scene-stage]'); return {state:JSON.parse(viewer.camera_state_json()),section:Number(stage.dataset.activeLevelSection),viewpoint:Number(stage.dataset.activeLevelViewpoint)};",
      args: [],
    });
    if (
      !playerCamera
      || flyBefore.state.mode !== "fly"
      || flyBefore.section !== initialSection
      || flyBefore.viewpoint !== initialViewpoint
      || !playerCamera.position.every((value, index) => Math.abs(value - flyBefore.state.position[index]) < 1e-5)
      || Math.abs(playerCamera.yaw_degrees * Math.PI / 180 - flyBefore.state.yaw) >= 1e-5
    ) throw new Error(`level did not start at the recovered player pose: ${JSON.stringify(flyBefore)}`);
    const levelCanvas = await webdriver("POST", `${session}/element`, {
      using: "css selector",
      value: "[data-level-scene-stage] canvas",
    });
    const levelCanvasId = levelCanvas["element-6066-11e4-a52e-4f735466cecf"];
    // A WebDriver element screenshot crops the viewport, so anything drawn
    // over the canvas lands in the golden: the toolbar and, because a level
    // opens in fly without the pointer lock, the "click the scene" hint. The
    // old baseline captured a toolbar reading "Stalker_SEK500.jar", so this
    // renderer gate has already once been a build-label gate wearing a
    // renderer's name. Hide the chrome the way the room poses do and let the
    // UI suites own the UI.
    await webdriver("POST", `${session}/execute/sync`, {
      script: "document.querySelectorAll('.viewer-toolbar,.fly-hint').forEach((node)=>node.style.visibility='hidden');",
      args: [],
    });
    await webdriver("POST", `${session}/execute/async`, {
      script: "const done=arguments[0]; requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(done)));",
      args: [],
    });
    const levelPng = await webdriver("GET", `${session}/element/${levelCanvasId}/screenshot`);
    await webdriver("POST", `${session}/execute/sync`, {
      script: "document.querySelectorAll('.viewer-toolbar,.fly-hint').forEach((node)=>node.style.visibility='');",
      args: [],
    });
    const levelName = "level-l0-player-start";
    const levelActualPath = join(actualRoot, `${levelName}.png`);
    const levelBaselinePath = join(baselineRoot, `${levelName}.png`);
    await writeFile(levelActualPath, Buffer.from(levelPng, "base64"));
    if (update) {
      await mkdir(dirname(levelBaselinePath), { recursive: true });
      await writeFile(levelBaselinePath, Buffer.from(levelPng, "base64"));
    } else if (!(await stat(levelBaselinePath).catch(() => null))) {
      failures.push(`${levelName}: missing baseline (run with --update)`);
    } else {
      const failure = compareGolden(
        levelName,
        levelBaselinePath,
        levelActualPath,
        join(actualRoot, `${levelName}.diff.png`),
      );
      if (failure) failures.push(`${failure}; captured ${levelActualPath}`);
    }

    await webdriver("POST", `${session}/actions`, { actions: [{
      type: "pointer",
      id: "fly-mouse",
      parameters: { pointerType: "mouse" },
      actions: [
        { type: "pointerMove", duration: 0, origin: { "element-6066-11e4-a52e-4f735466cecf": levelCanvasId }, x: 100, y: 100 },
        { type: "pointerDown", button: 0 },
        { type: "pointerUp", button: 0 },
      ],
    }] });
    const flyState = () => webdriver("POST", `${session}/execute/sync`, {
      script: "const canvas=document.querySelector('[data-level-scene-stage] canvas'),viewer=window.__stalkerLevelViewer; return {state:JSON.parse(viewer.camera_state_json()),locked:document.pointerLockElement===canvas&&viewer.pointer_captured()};",
      args: [],
    });
    const cosine = Math.cos(flyBefore.state.pitch);
    const forward = [
      -Math.sin(flyBefore.state.yaw) * cosine,
      -Math.cos(flyBefore.state.yaw) * cosine,
      -Math.sin(flyBefore.state.pitch),
    ];
    const signedMovement = (before, after) => after.position
      .map((value, index) => (value - before.position[index]) * forward[index])
      .reduce((sum, value) => sum + value, 0);
    // Pointer Lock is only granted from a trusted gesture, so the click that
    // grants it does exactly one thing and must not also charge the visitor a
    // step forward; the exhibit asks for that click by name.
    const flyLocked = await waitFor(async () => {
      const result = await flyState();
      return result.locked ? result : false;
    }, "trusted LMB did not capture the fly pointer");
    if (signedMovement(flyBefore.state, flyLocked.state) !== 0) {
      throw new Error(`the pointer-lock click also moved the fly camera: ${JSON.stringify(flyLocked)}`);
    }
    // With the lock held, the same click is locomotion.
    await webdriver("POST", `${session}/actions`, { actions: [{
      type: "pointer",
      id: "fly-mouse",
      parameters: { pointerType: "mouse" },
      actions: [
        { type: "pointerDown", button: 0 },
        { type: "pointerUp", button: 0 },
      ],
    }] });
    const flyForward = await flyState();
    if (!flyForward.locked || signedMovement(flyBefore.state, flyForward.state) <= 0) {
      throw new Error(`trusted LMB did not move the captured fly camera: ${JSON.stringify(flyForward)}`);
    }
    // The first synthetic move after pointer lock engages reports movement
    // relative to the pre-lock cursor position, so it can carry the wrong sign
    // regardless of the direction requested. Discard one move, then measure the
    // next -- the assertion below is unchanged and still fails if rightward
    // motion turns the camera left.
    await webdriver("POST", `${session}/actions`, { actions: [{
      type: "pointer",
      id: "fly-mouse",
      parameters: { pointerType: "mouse" },
      actions: [
        { type: "pointerMove", duration: 0, origin: "pointer", x: 40, y: 0 },
      ],
    }] });
    const flySettled = await webdriver("POST", `${session}/execute/sync`, {
      script: "return JSON.parse(window.__stalkerLevelViewer.camera_state_json());",
      args: [],
    });
    await webdriver("POST", `${session}/actions`, { actions: [{
      type: "pointer",
      id: "fly-mouse",
      parameters: { pointerType: "mouse" },
      actions: [
        { type: "pointerMove", duration: 0, origin: "pointer", x: 40, y: 0 },
      ],
    }] });
    const flyTurnedRight = await webdriver("POST", `${session}/execute/sync`, {
      script: "return JSON.parse(window.__stalkerLevelViewer.camera_state_json());",
      args: [],
    });
    if (flyTurnedRight.yaw <= flySettled.yaw) {
      throw new Error(`rightward mouse motion inverted fly yaw: ${JSON.stringify(flyTurnedRight)}`);
    }
    await webdriver("POST", `${session}/actions`, { actions: [{
      type: "pointer",
      id: "fly-mouse",
      parameters: { pointerType: "mouse" },
      actions: [
        { type: "pointerDown", button: 2 },
        { type: "pointerUp", button: 2 },
      ],
    }] });
    const flyBackward = await webdriver("POST", `${session}/execute/sync`, {
      script: "return JSON.parse(window.__stalkerLevelViewer.camera_state_json());",
      args: [],
    });
    if (signedMovement(flyForward.state, flyBackward) >= 0) {
      throw new Error(`trusted RMB did not move fly camera backward: ${JSON.stringify(flyBackward)}`);
    }
    await webdriver("POST", `${session}/actions`, { actions: [{
      type: "key",
      id: "fly-keyboard",
      actions: [
        { type: "keyDown", value: "\uE00C" },
        { type: "keyUp", value: "\uE00C" },
      ],
    }] });
    // Escape is the browser's own release key, so the page cannot keep the
    // lock through it -- and must not read the release as a request to leave
    // fly, which is the mode change the visitor never asked for. It gives the
    // mouse back and asks for the click again; nothing else moves.
    const flyReleased = await waitFor(async () => webdriver("POST", `${session}/execute/sync`, {
      script: "const viewer=window.__stalkerLevelViewer,state=JSON.parse(viewer.camera_state_json()); return document.pointerLockElement===null&&!viewer.pointer_captured() ? state : null;",
      args: [],
    }), "Escape did not release the pointer lock");
    if (flyReleased.mode !== "fly") throw new Error("Escape left fly mode as well as releasing the pointer");
    if (signedMovement(flyBackward, flyReleased) !== 0) {
      throw new Error(`Escape moved the fly camera: ${JSON.stringify(flyReleased)}`);
    }
    await webdriver("DELETE", `${session}/actions`).catch(() => {});
    // The level build lens is an in-page selection over resident builds, not a
    // navigation. Two independent facts prove that, and both of them are
    // destroyed by a page load whatever the URL ends up saying: the viewer
    // object survives, and the loading node this page removed once stays
    // removed. Asserting only that the camera came back would pass just as
    // well against the old reload-and-restore-from-sessionStorage path, which
    // is exactly the vacuous gate this replaces.
    const beforeLevelBuildSwitch = await webdriver("POST", `${session}/execute/sync`, {
      script: "const viewer=window.__stalkerLevelViewer,state=JSON.parse(viewer.camera_state_json()); state.mode='fly'; state.position=state.position.map((value,index)=>value+[0.4,-0.2,0.1][index]); state.yaw+=0.37; viewer.set_camera_state_json(JSON.stringify(state)); const exhibit=document.querySelector('[data-level-exhibit]'),selector=document.querySelector('[data-level-set]'),sets=JSON.parse(exhibit.dataset.placementSets); if(selector.options.length!==sets.length)throw new Error('cross-runtime build selector is incomplete'); if(document.querySelector('[data-level-version]'))throw new Error('renderer has a duplicate selector'); if(viewer.level_build_count()!==sets.length)throw new Error(`viewer holds ${viewer.level_build_count()} builds resident, expected ${sets.length}`); if(viewer.level_build()!=='mascot:set-0')throw new Error(`viewer opened on ${viewer.level_build()}`); if(document.querySelector('[data-level-loading]'))throw new Error('the exhibit is still loading'); window.__stalkerLevelViewerIdentity=viewer; window.__stalkerLevelPageToken=Math.random(); state.token=window.__stalkerLevelPageToken; selector.value='mascot:set-1'; selector.dispatchEvent(new Event('change',{bubbles:true})); return state;",
      args: [],
    });
    const afterLevelBuildSwitch = await waitFor(async () => webdriver("POST", `${session}/execute/sync`, {
      script: "const stage=document.querySelector('[data-level-scene-stage]'),viewer=window.__stalkerLevelViewer; if(new URL(location.href).searchParams.get('objects')!=='mascot:set-1'||stage?.dataset.viewerReady!=='true'||!viewer)return null; const state=JSON.parse(viewer.camera_state_json()); state.same=viewer===window.__stalkerLevelViewerIdentity; state.token=window.__stalkerLevelPageToken; state.loading=Boolean(document.querySelector('[data-level-loading]')); state.build=viewer.level_build(); state.selector=document.querySelector('[data-level-set]').value; state.lens=new URL(location.href).searchParams.get('build'); return state;",
      args: [],
    }), "level build switch did not select the second resident build", 60_000);
    if (!afterLevelBuildSwitch.same || afterLevelBuildSwitch.token !== beforeLevelBuildSwitch.token) {
      throw new Error("the level build switch reloaded the page instead of selecting a resident build");
    }
    if (afterLevelBuildSwitch.loading) {
      throw new Error("the level build switch re-entered the loading state, so it was not resident");
    }
    if (afterLevelBuildSwitch.build !== "mascot:set-1" || afterLevelBuildSwitch.selector !== "mascot:set-1") {
      throw new Error(`the viewer and its selector disagree on the build: ${JSON.stringify(afterLevelBuildSwitch)}`);
    }
    // An explicit payload choice outranks the archive lens, so the lens is
    // dropped from the URL rather than left contradicting `?objects=`.
    if (afterLevelBuildSwitch.lens !== null) {
      throw new Error(`the explicit build choice left a stale archive lens: ${afterLevelBuildSwitch.lens}`);
    }
    if (
      afterLevelBuildSwitch.mode !== "fly"
      || !afterLevelBuildSwitch.position.every((value, index) => Math.abs(value - beforeLevelBuildSwitch.position[index]) < 1e-5)
      || Math.abs(afterLevelBuildSwitch.yaw - beforeLevelBuildSwitch.yaw) >= 1e-5
      || Math.abs(afterLevelBuildSwitch.pitch - beforeLevelBuildSwitch.pitch) >= 1e-5
    ) throw new Error(`level build switch changed the camera: ${JSON.stringify(afterLevelBuildSwitch)}`);
    // The URL still describes the view, so Back is the visitor's undo for the
    // comparison they just made -- and it must move the lens without reloading
    // either.
    await webdriver("POST", `${session}/execute/sync`, { script: "history.back();", args: [] });
    const afterLevelBuildBack = await waitFor(async () => webdriver("POST", `${session}/execute/sync`, {
      script: "const viewer=window.__stalkerLevelViewer; if(!viewer||viewer.level_build()!=='mascot:set-0')return null; return {same:viewer===window.__stalkerLevelViewerIdentity,token:window.__stalkerLevelPageToken,objects:new URL(location.href).searchParams.get('objects'),selector:document.querySelector('[data-level-set]').value,camera:JSON.parse(viewer.camera_state_json())};",
      args: [],
    }), "Back did not return the level exhibit to the previous build", 30_000);
    if (!afterLevelBuildBack.same || afterLevelBuildBack.token !== beforeLevelBuildSwitch.token) {
      throw new Error("Back reloaded the level exhibit instead of reselecting a resident build");
    }
    if (afterLevelBuildBack.selector !== "mascot:set-0") {
      throw new Error(`Back left the selector on ${afterLevelBuildBack.selector}`);
    }
    if (
      !afterLevelBuildBack.camera.position.every((value, index) => Math.abs(value - beforeLevelBuildSwitch.position[index]) < 1e-5)
      || Math.abs(afterLevelBuildBack.camera.yaw - beforeLevelBuildSwitch.yaw) >= 1e-5
    ) throw new Error(`Back moved the camera: ${JSON.stringify(afterLevelBuildBack)}`);
    // The archive lens above the exhibit resolves to the same resident sets, so
    // picking a phone that ships this payload is the same selection rather than
    // a second boot. It settles before reading back, because
    // `window.location.href = …` is asynchronous: a handler that dispatched the
    // event and *then* navigated would still look correct to a synchronous read
    // taken immediately after the dispatch, so waiting a beat is what makes
    // this assert on the navigation's absence rather than on the microsecond
    // before it starts.
    const afterArchiveLens = await webdriver("POST", `${session}/execute/async`, {
      script: "const done=arguments[arguments.length-1]; const build=document.querySelector('[data-museum-build]'); const set1=JSON.parse(document.querySelector('[data-level-exhibit]').dataset.placementSets).find((set)=>set.id==='mascot:set-1'); const archive=set1.archives[0]; build.value=archive; build.dispatchEvent(new Event('change',{bubbles:true})); setTimeout(()=>{const viewer=window.__stalkerLevelViewer; const url=new URL(location.href); done({archive,same:Boolean(viewer)&&viewer===window.__stalkerLevelViewerIdentity,token:window.__stalkerLevelPageToken,build:viewer?viewer.level_build():null,lens:url.searchParams.get('build'),objects:url.searchParams.get('objects')});},1500);",
      args: [],
    }).catch((error) => {
      // The driver reports a mid-script navigation as an unloaded document.
      // That is precisely the failure this gate exists to name.
      if (/unloaded|no such window|stale/i.test(error.message)) {
        throw new Error("the archive lens navigated the page instead of selecting a resident build");
      }
      throw error;
    });
    if (
      !afterArchiveLens.same
      || afterArchiveLens.token !== beforeLevelBuildSwitch.token
      || afterArchiveLens.build !== "mascot:set-1"
      || afterArchiveLens.lens !== afterArchiveLens.archive
      || afterArchiveLens.objects !== null
    ) throw new Error(`the archive lens did not select a resident build in place: ${JSON.stringify(afterArchiveLens)}`);
    // Leave the exhibit on set-1 with `?objects=`, which is the state the room
    // assertions below were written against.
    await webdriver("POST", `${session}/execute/sync`, {
      script: "const selector=document.querySelector('[data-level-set]'); selector.value='mascot:set-0'; selector.dispatchEvent(new Event('change',{bubbles:true})); selector.value='mascot:set-1'; selector.dispatchEvent(new Event('change',{bubbles:true}));",
      args: [],
    });
    const initialRoom = await webdriver("POST", `${session}/execute/sync`, {
      script: "const viewer=window.__stalkerLevelViewer,selector=document.querySelector('[data-level-section]'),route=document.querySelector('[data-level-room-links] button'); const state={count:viewer.level_section_count(),section:viewer.level_section(),viewpoints0:viewer.level_viewpoint_count(0),viewpoints1:viewer.level_viewpoint_count(1),options:selector.querySelectorAll('option').length,routes:document.querySelectorAll('[data-level-room-links] button').length,label:route?.textContent}; viewer.set_show_back_faces(false); route.click(); return state;",
      args: [],
    });
    if (
      initialRoom.count !== 2
      || initialRoom.section !== 0
      || initialRoom.viewpoints0 !== 2
      || initialRoom.viewpoints1 !== 1
      || initialRoom.options !== 2
      || initialRoom.routes !== 1
      || !initialRoom.label.includes("entry 1")
    ) throw new Error(`initial multi-room controls are incomplete: ${JSON.stringify(initialRoom)}`);
    const switchedRoom = await waitFor(async () => webdriver("POST", `${session}/execute/sync`, {
      script: "const viewer=window.__stalkerLevelViewer,stage=document.querySelector('[data-level-scene-stage]'); if(stage?.dataset.activeLevelSection!=='1')return null; const parameters=new URL(location.href).searchParams; return {same:viewer===window.__stalkerLevelViewerIdentity,section:viewer.level_section(),viewpoint:stage.dataset.activeLevelViewpoint,backFaces:viewer.show_back_faces(),query:parameters.get('section'),queryViewpoint:parameters.get('viewpoint'),routes:document.querySelectorAll('[data-level-room-links] button').length,camera:JSON.parse(viewer.camera_state_json())};",
      args: [],
    }), "room selector did not switch the resident level section");
    const cameraPositionMatches = destinationCamera.position.every(
      (value, index) => Math.abs(value - switchedRoom.camera.position[index]) < 1e-5,
    );
    const cameraYawMatches = Math.abs(
      destinationCamera.yaw_degrees * Math.PI / 180 - switchedRoom.camera.yaw,
    ) < 1e-5;
    if (
      !switchedRoom.same
      || switchedRoom.section !== 1
      || switchedRoom.viewpoint !== "0"
      || switchedRoom.backFaces
      || switchedRoom.query !== "1"
      || switchedRoom.queryViewpoint !== "0"
      || switchedRoom.routes !== 1
      || !cameraPositionMatches
      || !cameraYawMatches
    ) throw new Error(`room switch reloaded or lost viewer state: ${JSON.stringify(switchedRoom)}`);
    // Picking a room out of the selector must land on that room's *recovered*
    // entry viewpoint, not on a framing of its bounding box -- a camera the
    // game never had. It must also drop the portal viewpoint it arrived with
    // rather than keeping room 1's entry while showing room 0.
    const sourceCamera = levelManifest.sections
      .find((section) => section.index === 0)
      ?.viewpoints.find((viewpoint) => viewpoint.index === 0)?.camera;
    if (!sourceCamera) throw new Error("the two-room level lost section 0 viewpoint 0");
    const dropdownRoom = await webdriver("POST", `${session}/execute/sync`, {
      script: "const selector=document.querySelector('[data-level-section]'); selector.value='0'; selector.dispatchEvent(new Event('change',{bubbles:true})); const stage=document.querySelector('[data-level-scene-stage]'),parameters=new URL(location.href).searchParams; return {same:window.__stalkerLevelViewer===window.__stalkerLevelViewerIdentity,section:window.__stalkerLevelViewer.level_section(),viewpoint:stage.dataset.activeLevelViewpoint??null,query:parameters.get('section'),queryViewpoint:parameters.get('viewpoint'),href:location.href,camera:JSON.parse(window.__stalkerLevelViewer.camera_state_json())};",
      args: [],
    });
    const sameCamera = (expected, actual) => expected.position
      .every((value, index) => Math.abs(value - actual.position[index]) < 1e-5)
      && Math.abs(expected.yaw_degrees * Math.PI / 180 - actual.yaw) < 1e-5;
    if (
      !dropdownRoom.same
      || dropdownRoom.section !== 0
      || dropdownRoom.viewpoint !== "0"
      || dropdownRoom.query !== "0"
      || dropdownRoom.queryViewpoint !== "0"
      || !sameCamera(sourceCamera, dropdownRoom.camera)
    ) throw new Error(`room selection did not enter the recovered viewpoint: ${JSON.stringify(dropdownRoom)}`);
    // ...and the URL it wrote must reproduce that camera on a cold load, so
    // arriving by selector and arriving by link are the same arrival.
    await webdriver("POST", `${session}/url`, { url: dropdownRoom.href });
    const reloadedRoom = await waitFor(async () => webdriver("POST", `${session}/execute/sync`, {
      script: "const viewer=window.__stalkerLevelViewer,stage=document.querySelector('[data-level-scene-stage]'),loading=document.querySelector('[data-level-loading]'); if(loading?.textContent?.startsWith('viewer error:'))throw new Error(loading.textContent); if(stage?.dataset.viewerReady!=='true'||!viewer)return null; return {section:viewer.level_section(),viewpoint:stage.dataset.activeLevelViewpoint,camera:JSON.parse(viewer.camera_state_json())};",
      args: [],
    }), "the selector's own URL did not reload", 60_000);
    if (
      reloadedRoom.section !== 0
      || reloadedRoom.viewpoint !== "0"
      || !sameCamera(sourceCamera, reloadedRoom.camera)
    ) throw new Error(`the selector's URL gave a different camera: ${JSON.stringify(reloadedRoom)}`);
    await webdriver("POST", `${session}/url`, {
      url: `http://127.0.0.1:${staticPort}/museum/${twoRoomLevel}/?objects=set-0&section=1&viewpoint=0&test=1`,
    });
    const deepLinkedRoom = await waitFor(async () => webdriver("POST", `${session}/execute/sync`, {
      script: "const viewer=window.__stalkerLevelViewer,stage=document.querySelector('[data-level-scene-stage]'),loading=document.querySelector('[data-level-loading]'); if(loading?.textContent?.startsWith('viewer error:'))throw new Error(loading.textContent); if(stage?.dataset.viewerReady!=='true'||!viewer)return null; return {section:viewer.level_section(),viewpoint:stage.dataset.activeLevelViewpoint,camera:JSON.parse(viewer.camera_state_json())};",
      args: [],
    }), "deep-linked portal viewpoint did not initialize", 60_000);
    const deepLinkPositionMatches = destinationCamera.position.every(
      (value, index) => Math.abs(value - deepLinkedRoom.camera.position[index]) < 1e-5,
    );
    const deepLinkYawMatches = Math.abs(
      destinationCamera.yaw_degrees * Math.PI / 180 - deepLinkedRoom.camera.yaw,
    ) < 1e-5;
    if (
      deepLinkedRoom.section !== 1
      || deepLinkedRoom.viewpoint !== "0"
      || !deepLinkPositionMatches
      || !deepLinkYawMatches
    ) throw new Error(`deep-linked portal camera is incorrect: ${JSON.stringify(deepLinkedRoom)}`);

    // The museum-only vantage a visitor reported the foliage depth defect
    // from: outside the `l0s0` tree ring, at canopy height, looking back
    // across it towards the recovered player start.
    //
    // It is a *different level payload* from every pose above, and
    // deliberately so. `twoRoomLevel` is the Mascot `l0`, whose foliage is
    // vendor-coded and never declares `CompositingMode.ALPHA`; the
    // `ForestDecors.m3g` curtains the report is about live in the M3G `l0`,
    // under the N70 object set. That is exactly why none of the existing
    // goldens moved by a single pixel when the cutout rule landed, and why
    // this one had to be added rather than assumed covered.
    //
    // The pose is the recovered cluster's own geometry -- centre
    // (0.005, 13.07, 0), radius 94.7 -- with the eye 1.2 radii beyond it on
    // the far side from the player start, so it is reproducible from the
    // content rather than hand-flown.
    await webdriver("POST", `${session}/url`, {
      url: `http://127.0.0.1:${staticPort}/museum/${m3gLevel}/?objects=${m3gLevelSet}&scope=section&test=1`,
    });
    await waitFor(async () => webdriver("POST", `${session}/execute/sync`, {
      script: "const stage=document.querySelector('[data-level-scene-stage]'),loading=document.querySelector('[data-level-loading]'); if(loading?.textContent?.startsWith('viewer error:'))throw new Error(loading.textContent); return stage?.dataset.viewerReady==='true'&&!!window.__stalkerLevelViewer;",
      args: [],
    }), "M3G l0 viewer did not initialize", 60_000);
    const behindTreesCanvas = await webdriver("POST", `${session}/element`, {
      using: "css selector",
      value: "[data-level-scene-stage] canvas",
    });
    const behindTreesCanvasId = behindTreesCanvas["element-6066-11e4-a52e-4f735466cecf"];
    const behindTreesState = await webdriver("POST", `${session}/execute/sync`, {
      script: "const viewer=window.__stalkerLevelViewer; viewer.set_animation_playing(false); viewer.set_animation_time_ms(0); viewer.set_show_back_faces(true); const state=JSON.parse(viewer.camera_state_json()); state.mode='fly'; state.position=[66.10925,13.074249,-92.456894]; state.yaw=2.5208864; state.pitch=0; viewer.set_camera_state_json(JSON.stringify(state)); document.querySelectorAll('.viewer-toolbar,.fly-hint').forEach((node)=>node.style.visibility='hidden'); return JSON.parse(viewer.camera_state_json());",
      args: [],
    });
    if (
      Math.abs(behindTreesState.position[0] - 66.10925) >= 1e-3
      || Math.abs(behindTreesState.yaw - 2.5208864) >= 1e-5
    ) throw new Error(`the behind-the-trees pose was not accepted: ${JSON.stringify(behindTreesState)}`);
    await webdriver("POST", `${session}/execute/async`, {
      script: "const done=arguments[0]; requestAnimationFrame(()=>requestAnimationFrame(()=>requestAnimationFrame(done)));",
      args: [],
    });
    const behindTreesPng = await webdriver("GET", `${session}/element/${behindTreesCanvasId}/screenshot`);
    const behindTreesName = "level-l0-behind-the-trees";
    const behindTreesActualPath = join(actualRoot, `${behindTreesName}.png`);
    const behindTreesBaselinePath = join(baselineRoot, `${behindTreesName}.png`);
    await writeFile(behindTreesActualPath, Buffer.from(behindTreesPng, "base64"));
    if (update) {
      await mkdir(dirname(behindTreesBaselinePath), { recursive: true });
      await writeFile(behindTreesBaselinePath, Buffer.from(behindTreesPng, "base64"));
    } else if (!(await stat(behindTreesBaselinePath).catch(() => null))) {
      failures.push(`${behindTreesName}: missing baseline (run with --update)`);
    } else {
      const failure = compareGolden(
        behindTreesName,
        behindTreesBaselinePath,
        behindTreesActualPath,
        join(actualRoot, `${behindTreesName}.diff.png`),
      );
      if (failure) failures.push(`${failure}; captured ${behindTreesActualPath}`);
    }

    if (update) {
      await writeFile(join(baselineRoot, "manifest.json"), `${JSON.stringify({
        resource,
        browser: created.capabilities.browserVersion,
        backend: ready.backend,
        image_magick: magick(["-version"], "read the magick version").split("\n")[0],
        viewport,
        device_pixel_ratio: 1,
        chrome_hidden: [".viewer-toolbar", ".fly-hint"],
        channel_tolerance: CHANNEL_TOLERANCE,
        maximum_differing_pixels: MAXIMUM_DIFFERING_PIXELS,
        poses,
      }, null, 2)}\n`);
      console.log(`updated ${poses.length + 2} Firefox/WebGL2 goldens in ${baselineRoot}`);
    } else if (failures.length) {
      throw new Error(`Firefox/WebGL2 golden mismatch:\n${failures.join("\n")}\nactual images: ${actualRoot}`);
    } else {
      console.log(`matched ${poses.length} Firefox/WebGL2 multi-angle goldens for Room1_00.z1, the l0 player start, and the l0s0 view from behind the trees`);
    }
  } finally {
    if (sessionId) await webdriver("DELETE", `${driverBase}/session/${sessionId}`).catch(() => {});
    driver.kill("SIGTERM");
    staticServer.close();
    if (driver.exitCode && driver.exitCode !== 0) process.stderr.write(driverLog);
  }
}

main().catch((error) => {
  console.error(error instanceof Error ? error.stack : error);
  process.exitCode = 1;
});
