// The play page must survive a browser with no Vibration API.
//
// A playtest froze seconds after walking from `l0s0` into `l0s1`, the room
// with the two bandits. Nothing was looping: the recovered `applyDamage` asks
// the host for a 100 ms pulse on every hit the player takes, `l0s1` holds the
// campaign's first enemies, and so the first bandit shot was the first
// `navigator.vibrate` the game ever made. Desktop Firefox and Safari do not
// implement the Vibration API — the method is *undefined*, not merely
// ineffective — so wasm-bindgen's
// unguarded `navigator.vibrate(ms)` shim raised a `TypeError` inside a wasm
// import. That traps the module where it stands, unwinding no Rust
// destructor, so the `RefCell` guard the frame was holding stayed taken
// forever, the animation-frame loop was never rescheduled, and every later
// call panicked with "RefCell already mutably borrowed". The canvas kept its
// last frame and no key did anything: "the game freezed after loading".
//
// The gate deletes `navigator.vibrate` before the page loads rather than
// depending on which browser the suite happens to run, walks the recovered
// `l0s0` connection into `l0s1`, stands there until a bandit lands a hit,
// and requires the page to still be alive: no page errors, an engine that
// still answers, and a canvas that is still being repainted.

import { test, expect } from "./helpers";
import path from "node:path";
import { fileURLToPath } from "node:url";
import type { Page } from "@playwright/test";

const here = path.dirname(fileURLToPath(import.meta.url));
const jar = path.resolve(here, "../../../_originals/nokia-n70_ru.jar");

/// The engine's public snapshot, through the `?test=1` handle.
const snapshot = (page: Page) =>
  page.evaluate(() => JSON.parse((window as any).__stalkerPlayGame.snapshot_json()));

test("the play page survives a browser without the Vibration API", async ({
  page,
  browserErrors,
}) => {
  // Importing the archive, assembling the level and walking the recovered
  // transition all take real time on a software adapter.
  test.setTimeout(300_000);
  // Before any page script: make this browser look like desktop Firefox.
  await page.addInitScript(() => {
    delete (Navigator as unknown as { prototype: Record<string, unknown> }).prototype.vibrate;
    (window as any).__vibrateRemoved =
      typeof (navigator as unknown as { vibrate?: unknown }).vibrate === "undefined";
  });

  await page.goto("/play/?test=1", { waitUntil: "networkidle" });
  expect(
    await page.evaluate(() => (window as any).__vibrateRemoved),
    "the gate must actually remove navigator.vibrate, or it proves nothing",
  ).toBe(true);

  await page.setInputFiles("[data-play-jar]", jar);
  await expect(page.locator("[data-play-menu]")).toBeVisible({ timeout: 60_000 });
  await page.selectOption("[data-play-level]", "levels/l0");
  await page.click("[data-play-new]");
  const canvas = page.locator("[data-play-canvas]");
  await expect(canvas).toHaveAttribute("data-render-ready", "true", { timeout: 120_000 });

  // The recovered boot route on the canvas: the right soft key answers the
  // sound confirmation, fire starts a new game, the right soft key skips the
  // opening narrative.
  await page.keyboard.press("KeyE");
  await page.waitForTimeout(300);
  await page.keyboard.press("Enter");
  await page.waitForTimeout(600);
  await page.keyboard.press("KeyE");
  await page.waitForTimeout(600);
  expect((await snapshot(page)).gameplay.mode).toBe("playing");

  // Aim into `l0s0`'s recovered connection window toward `l0s1` and fire to
  // walk it, exactly as a player reaches the bandits.
  await page.evaluate(() => {
    const game = (window as any).__stalkerPlayGame;
    const state = JSON.parse(game.snapshot_json());
    const connections = state.gameplay.connections;
    game.queue_input_json(
      JSON.stringify([
        {
          kind: "aim",
          yaw_delta: connections.yaw_degrees[1] - state.gameplay.aim.yaw_degrees,
          pitch_delta:
            (connections.min_pitch_degrees[1] + connections.max_pitch_degrees[1]) / 2 -
            state.gameplay.aim.pitch_degrees,
        },
      ]),
    );
  });
  await page.waitForTimeout(300);
  await page.evaluate(() =>
    (window as any).__stalkerPlayGame.queue_input_json(JSON.stringify([{ kind: "fire" }])),
  );

  // Stand in `l0s1` until a hit lands. The vibration request rides
  // that hit, so this is the frame the freeze happened on. An explicit step
  // budget, not a wall clock: the defect stops frames entirely.
  const STEPS = 90;
  const STEP_MS = 400;
  let arrivedAt = -1;
  let damagedAt = -1;
  const shots: string[] = [];
  const timeline: string[] = [];
  for (let step = 0; step < STEPS; step += 1) {
    await page.waitForTimeout(STEP_MS);
    let health = -1;
    let section = -1;
    let mode = "<unreachable>";
    try {
      const state = await snapshot(page);
      mode = state.gameplay.mode;
      section = state.gameplay.current_section;
      health = state.gameplay.player.current_health;
    } catch (error) {
      // A trapped module makes every exported call throw; record and stop.
      timeline.push(`step ${step}: engine call threw: ${String(error).slice(0, 200)}`);
      break;
    }
    if (arrivedAt < 0 && section === 1 && mode === "playing") arrivedAt = step;
    if (damagedAt < 0 && health < 100) damagedAt = step;
    if (arrivedAt >= 0) shots.push((await canvas.screenshot()).toString("base64"));
    if (damagedAt >= 0 && shots.length >= 10) break;
  }

  expect(arrivedAt, `never reached l0s1:\n${timeline.join("\n")}`).toBeGreaterThanOrEqual(
    0,
  );
  expect(
    damagedAt,
    `no bandit ever landed a hit, so the vibration request never fired:\n${timeline.join("\n")}`,
  ).toBeGreaterThanOrEqual(0);

  // Alive: the engine still answers, and the canvas is still being repainted.
  const after = await snapshot(page);
  expect(after.gameplay.current_section).toBe(1);
  expect(
    new Set(shots).size,
    "the canvas stopped repainting: the frame loop died on the vibration request",
  ).toBeGreaterThan(1);
  // `browserErrors` is asserted empty by the fixture on teardown; a wasm trap
  // reports as a page error and a "panicked at ..." console line.
  expect(browserErrors, `browser errors:\n${browserErrors.join("\n---\n")}`).toEqual([]);
});
