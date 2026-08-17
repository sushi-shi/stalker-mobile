/// Resident GPU memory of the level exhibits, measured in a real browser.
///
/// `Viewer::resident_buffer_report_json` has existed since the level exhibits
/// were built and nothing ever read it, so the only recorded number for the
/// two-room exhibit was taken by hand once. This harness reads it from the
/// live WebGL2 viewer and holds each exhibit to a written ceiling, so a change
/// that quietly multiplies texture uploads fails here instead of being
/// discovered on a phone.
///
/// The ceilings are not aspirations: they are the measured numbers plus a
/// small margin. A ceiling alone would be satisfied by an exhibit that stopped
/// loading textures at all, so each one is paired with a floor -- how many
/// distinct textures must still be uploaded, and how far the material slots
/// must outnumber them -- and with the number of builds that must be resident,
/// which is what says there is no working set quietly evicting anything.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { readFile, stat } from "node:fs/promises";
import { extname, join, resolve, sep } from "node:path";
import { createServer as createTcpServer } from "node:net";

const webRoot = resolve(import.meta.dirname, "../..");
const distRoot = join(webRoot, "_dist");
const viewport = { width: 1280, height: 800 };
const mimeTypes = new Map([
  [".css", "text/css"], [".html", "text/html"], [".js", "text/javascript"],
  [".json", "application/json"], [".png", "image/png"], [".svg", "image/svg+xml"],
  [".wasm", "application/wasm"],
]);

const MEBIBYTE = 1024 * 1024;

/// The exhibits measured, and what each one is here to catch.
///
/// `l0-two-set` is the level the Firefox goldens already drive, so a texture
/// regression shows up beside the pixels that prove the scene is still right.
/// `l0-seven-set` is the widest variant set in the corpus and therefore the
/// exhibit that a resident multi-build lens costs the most.
const exhibits = [
  {
    name: "l0-two-set",
    sha: "b0ad2a3f56dc9c62d8491716822784e10b1f80181473b3b7e3a5100915fdf7b3",
    query: "objects=set-0&test=1",
    builds: 2,
    // Measured 1.2 MiB with both builds resident, against 4.0 MiB for a single
    // build before uploads were shared. The ceiling is the measurement plus a
    // little room for a texture the exporter might newly resolve.
    textureCeilingMiB: 1.6,
    // Non-vacuity: with 54 material slots and 6 distinct uploads, a ceiling
    // alone could be met by an exhibit that simply stopped loading textures.
    maximumDistinctTextures: 12,
  },
  {
    name: "l0-seven-set",
    sha: "dfd5a5dc87b5e89e6e6edf95cfc63928e34d066bb78a9d9f1a2ca1a92e5b44c9",
    query: "objects=set-0&test=1",
    builds: 7,
    // The widest variant set in the corpus: seven builds, 1,519 material slots,
    // 17 distinct uploads, 0.5 MiB. A single build cost 4.6 MiB before sharing.
    textureCeilingMiB: 0.8,
    maximumDistinctTextures: 30,
  },
];

/// How much smaller the shared uploads must be than the naive per-slot sum.
///
/// Every material slot uploads at least the 4-byte white pixel, so
/// `materials * 4` is a floor on what an unshared exhibit would cost even if
/// every texture were 1x1. Comparing against the *distinct* count instead is
/// the honest test: an exhibit whose slots outnumber its uploads several times
/// over is sharing, and one where they are equal is not.
const MINIMUM_SHARING_RATIO = 3;

const delay = (milliseconds) => new Promise((done) => setTimeout(done, milliseconds));

async function freePort() {
  return new Promise((done, reject) => {
    const server = createTcpServer();
    server.once("error", reject);
    server.listen(0, "127.0.0.1", () => {
      const { port } = server.address();
      server.close((error) => (error ? reject(error) : done(port)));
    });
  });
}

async function startStaticServer() {
  const server = createServer(async (request, response) => {
    try {
      const pathname = decodeURIComponent(new URL(request.url, "http://localhost").pathname);
      let target = resolve(distRoot, pathname.replace(/^\/+/, ""));
      if (!target.startsWith(`${distRoot}${sep}`) && target !== distRoot) {
        response.writeHead(403).end();
        return;
      }
      if (pathname.endsWith("/") || (await stat(target).catch(() => null))?.isDirectory()) {
        target = join(target, "index.html");
      }
      const body = await readFile(target);
      response.writeHead(200, {
        "content-type": mimeTypes.get(extname(target)) ?? "application/octet-stream",
      });
      response.end(body);
    } catch {
      response.writeHead(404).end();
    }
  });
  await new Promise((done, reject) => {
    server.once("error", reject);
    server.listen(0, "127.0.0.1", done);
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

async function waitFor(predicate, message, timeout = 60_000) {
  const deadline = Date.now() + timeout;
  let last;
  while (Date.now() < deadline) {
    last = await predicate();
    if (last) return last;
    await delay(100);
  }
  throw new Error(`${message}; last result: ${JSON.stringify(last)}`);
}

async function measureExhibits(targets) {
  const staticServer = await startStaticServer();
  const staticPort = staticServer.address().port;
  const driverPort = await freePort();
  const driver = spawn(
    process.env.GECKODRIVER_EXECUTABLE_PATH ?? "geckodriver",
    ["--port", String(driverPort)],
    { stdio: ["ignore", "pipe", "pipe"] },
  );
  let driverLog = "";
  driver.stdout.on("data", (chunk) => { driverLog += chunk; });
  driver.stderr.on("data", (chunk) => { driverLog += chunk; });
  const driverBase = `http://127.0.0.1:${driverPort}`;
  let sessionId;
  const measured = [];
  try {
    await waitFor(
      async () => fetch(`${driverBase}/status`).then((r) => r.ok).catch(() => false),
      "geckodriver did not start",
    );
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
    for (const exhibit of targets) {
      await webdriver("POST", `${session}/url`, {
        url: `http://127.0.0.1:${staticPort}/museum/${exhibit.sha}/?${exhibit.query}`,
      });
      const report = await waitFor(async () => {
        const result = await webdriver("POST", `${session}/execute/sync`, {
          script: "const stage=document.querySelector('[data-level-scene-stage]'),loading=document.querySelector('[data-level-loading]'); if(loading?.textContent?.startsWith('viewer error:'))throw new Error(loading.textContent); if(stage?.dataset.viewerReady!=='true'||!window.__stalkerLevelViewer)return null; return JSON.parse(window.__stalkerLevelViewer.resident_buffer_report_json());",
          args: [],
        });
        return result || false;
      }, `${exhibit.name}: viewer did not initialize`);
      measured.push({ ...exhibit, report });
    }
  } finally {
    if (sessionId) await webdriver("DELETE", `${driverBase}/session/${sessionId}`).catch(() => {});
    driver.kill("SIGTERM");
    staticServer.close();
    if (driver.exitCode && driver.exitCode !== 0) process.stderr.write(driverLog);
  }
  return measured;
}

async function main() {
  const bundle = join(distRoot, "wasm", "stalker-web", "stalker_web_bg.wasm");
  if (!(await stat(bundle).catch(() => null))) {
    throw new Error(`${bundle}: no wasm bundle; run \`just site-build\` first`);
  }
  const measured = await measureExhibits(exhibits);
  const failures = [];
  for (const exhibit of measured) {
    const { name, report, builds, textureCeilingMiB, maximumDistinctTextures } = exhibit;
    const megabytes = (bytes) => (bytes / MEBIBYTE).toFixed(2);
    const textureMiB = report.material_texture_bytes / MEBIBYTE;
    console.log(
      `${name}: ${report.resident_builds} builds resident · textures `
      + `${megabytes(report.material_texture_bytes)} MiB across `
      + `${report.distinct_material_textures} distinct uploads behind `
      + `${report.materials} material slots · vertices `
      + `${megabytes(report.vertex_bytes)} MiB · indices `
      + `${megabytes(report.index_bytes)} MiB · models `
      + `${megabytes(report.model_bytes)} MiB · ${report.primitives} primitives · `
      + `${report.sections} sections`,
    );
    // Every build is resident: there is no working-set bound, so nothing can
    // be silently evicted, and this is the assertion that says so.
    if (report.resident_builds !== builds) {
      failures.push(`${name}: ${report.resident_builds} builds resident, expected ${builds}`);
    }
    if (report.sections < builds) {
      failures.push(`${name}: ${report.sections} sections for ${builds} resident builds`);
    }
    if (textureMiB > textureCeilingMiB) {
      failures.push(`${name}: ${textureMiB.toFixed(2)} MiB of textures exceeds the ${textureCeilingMiB} MiB ceiling`);
    }
    if (report.distinct_material_textures > maximumDistinctTextures) {
      failures.push(`${name}: ${report.distinct_material_textures} distinct uploads exceeds ${maximumDistinctTextures}`);
    }
    if (report.materials < report.distinct_material_textures * MINIMUM_SHARING_RATIO) {
      failures.push(
        `${name}: ${report.materials} material slots resolved to `
        + `${report.distinct_material_textures} uploads, which is not the `
        + `${MINIMUM_SHARING_RATIO}x sharing this exhibit has -- either the `
        + `sharing regressed or the exhibit stopped loading its textures`,
      );
    }
    if (report.distinct_material_textures < 2) {
      failures.push(`${name}: ${report.distinct_material_textures} distinct textures; the exhibit is not textured`);
    }
  }
  if (failures.length) {
    throw new Error(`resident memory budget exceeded:\n${failures.join("\n")}`);
  }
  console.log(`every resident build of ${measured.length} exhibits is inside its written budget`);
}

main().catch((error) => {
  console.error(error instanceof Error ? error.stack : error);
  process.exitCode = 1;
});
