// The browser suite serves `_dist`, but `pnpm wasm` and the `data:*` exports
// write `_public`, and only `astro build` copies `_public` forward. Without
// this gate a developer who rebuilds the engine and runs the tests validates
// yesterday's `_dist` — the suite passes or fails on a site this checkout
// never built, which this repository has been burned by before.
//
// The check is a full byte comparison of every `_public` member against its
// `_dist` twin: no sampling, no mtime heuristics, because a gate that can
// pass on stale bytes is the exact defect class it exists to close.
import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const here = path.dirname(fileURLToPath(import.meta.url));

function walk(dir) {
  return readdirSync(dir, { withFileTypes: true, recursive: true })
    .filter((entry) => entry.isFile())
    .map((entry) => path.join(entry.parentPath, entry.name));
}

function digest(file) {
  return createHash("sha256").update(readFileSync(file)).digest("hex");
}

export function assertDistIsFresh(publicDir, distDir) {
  if (!existsSync(publicDir)) {
    throw new Error(
      `${publicDir} does not exist; run \`pnpm build:full\` (or build:safe) before the browser tests`,
    );
  }
  if (!existsSync(distDir)) {
    throw new Error(
      `${distDir} does not exist; run \`astro build\` before the browser tests`,
    );
  }
  const stale = [];
  for (const file of walk(publicDir)) {
    const relative = path.relative(publicDir, file);
    const twin = path.join(distDir, relative);
    if (!existsSync(twin)) {
      stale.push(`${relative} (missing from _dist)`);
    } else if (digest(twin) !== digest(file)) {
      stale.push(relative);
    }
  }
  if (stale.length > 0) {
    const listed = stale.slice(0, 10).join("\n  ");
    const more = stale.length > 10 ? `\n  … and ${stale.length - 10} more` : "";
    throw new Error(
      `_dist is stale against _public — \`astro build\` has not run since the last wasm/data export.\n` +
        `Rebuild with \`pnpm build:full\` (or build:safe), then rerun the tests.\n` +
        `Stale members:\n  ${listed}${more}`,
    );
  }
}

export default function globalSetup() {
  assertDistIsFresh(path.join(here, "../../_public"), path.join(here, "../../_dist"));
}
