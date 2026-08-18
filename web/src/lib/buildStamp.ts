import { createHash } from "node:crypto";
import { readFileSync, statSync } from "node:fs";
import { fileURLToPath } from "node:url";

/**
 * A short stamp identifying the engine build this page was rendered against.
 *
 * The pages load `wasm/stalker-web/stalker_web.js` by a fixed path, so a
 * browser that has cached it will happily run yesterday's glue against today's
 * page — which reads as a missing method rather than as a stale file, and cost
 * a playtest session exactly that way. Appending this to the URL makes a
 * rebuilt engine a different URL, so the cache cannot hold the old one.
 *
 * Derived from the wasm binary itself rather than from a clock, so an
 * unchanged engine keeps its URL and stays cached.
 */
function stamp(): string {
  const wasm = fileURLToPath(new URL("../../_public/wasm/stalker-web/stalker_web_bg.wasm", import.meta.url));
  try {
    return createHash("sha256").update(readFileSync(wasm)).digest("hex").slice(0, 12);
  } catch {
    // No engine built yet: fall back to the directory's own timestamp so a
    // later build still changes the URL.
    try {
      return String(statSync(wasm).mtimeMs);
    } catch {
      return "dev";
    }
  }
}

export const ENGINE_BUILD_STAMP = stamp();
