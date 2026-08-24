import { test, expect, openLevel, levelCameraState } from "./helpers";

const twoRoomLevel = "b0ad2a3f56dc9c62d8491716822784e10b1f80181473b3b7e3a5100915fdf7b3";

// Combined level families keep every renderer/build variant resident. Chromium's
// WebGL2 SwiftShader adapter cannot hold the nine-build l0 family, so these
// level-specific contracts run in the WebGPU project used by the game.
test("a built map build selector switches between resident M3G and Mascot variants", async ({ page, browserErrors: _browserErrors }) => {
  const { stage } = await openLevel(page, twoRoomLevel, "build=sony-ericsson-k300.jar&test=1");
  await expect(page.locator("[data-level-version]")).toHaveCount(0);
  const selector = page.locator("[data-level-set]");
  const residentCount = await page.evaluate(() => {
    const exhibit = document.querySelector<HTMLElement>("[data-level-exhibit]");
    const sets = JSON.parse(exhibit?.dataset.placementSets || "[]");
    const viewer = (window as any).__stalkerLevelViewer;
    viewer.set_animation_playing(false);
    viewer.set_animation_time_ms(777);
    (window as any).__residentLevelViewer = viewer;
    return { page: sets.length, viewer: viewer.level_build_count() };
  });
  expect(residentCount.viewer).toBe(residentCount.page);
  await expect(selector.locator("option")).toHaveCount(residentCount.page);
  await expect(selector.locator('option[value^="mascot:"]').first()).toContainText("Mascot");
  await expect(selector.locator('option[value^="m3g:"]').first()).toContainText("M3G");
  const runtimeOrder = await selector.locator("option").evaluateAll((options) =>
    options.map((option) => (option as HTMLOptionElement).value.split(":", 1)[0]));
  expect(runtimeOrder).toEqual([
    ...runtimeOrder.filter((runtime) => runtime === "m3g"),
    ...runtimeOrder.filter((runtime) => runtime === "mascot"),
  ]);
  const buildLabels = await selector.locator("option").allTextContents();
  expect(buildLabels.findIndex((label) => label.includes("sony-ericsson-k300.jar")))
    .toBeLessThan(buildLabels.findIndex((label) => label.includes("sony-ericsson-k750.jar")));

  // The museum intentionally warms five exhibits in each direction during
  // idle time. Finish that unrelated work before observing the stricter
  // resident-level contract below; otherwise its late fetches are wrongly
  // attributed to the build selector.
  await page.evaluate(async () => {
    const warm = (window as unknown as Record<string, Promise<unknown>>)
      .__stalkerMuseumAdjacentWarm;
    await warm;
  });

  // The residency contract is about THIS level: switching builds must fetch
  // none of its own payloads again. The switch also updates the build lens,
  // which legitimately re-points the idle adjacent warm at the lens
  // neighbors — that background traffic belongs to other exhibits and must
  // not fail this gate (it did, flakily, whenever the idle callback landed
  // inside this window).
  const residentResources: string[] = await page.evaluate(() =>
    JSON.parse(document.querySelector<HTMLElement>("[data-level-exhibit]")?.dataset.resources || "[]"));
  expect(residentResources.length).toBeGreaterThan(0);
  const lateRequests: string[] = [];
  page.on("request", (request) => {
    if (residentResources.some((sha) => request.url().includes(sha))) lateRequests.push(request.url());
  });
  const m3gBuild = await selector.locator('option[value^="m3g:"]').last().getAttribute("value");
  if (!m3gBuild) throw new Error("M3G build option is absent");
  await selector.selectOption(m3gBuild);
  await expect(stage).toHaveAttribute("data-active-level-runtime", "m3g");
  expect(new URL(page.url()).pathname).toContain(`/museum/${twoRoomLevel}/`);
  expect(new URL(page.url()).searchParams.get("renderer")).toBe("m3g");
  expect(await page.evaluate(() =>
    (window as any).__residentLevelViewer === (window as any).__stalkerLevelViewer)).toBe(true);
  expect(await page.evaluate(() => (window as any).__stalkerLevelViewer.animation_time_ms())).toBe(777);
  await expect(stage.locator("[data-level-loading]")).toHaveCount(0);
  expect(
    lateRequests,
    "a resident renderer switch must fetch none of this level's own payloads",
  ).toEqual([]);
});

test("level starts at the recovered player pose in fly mode", async ({ page, browserErrors: _browserErrors }) => {
  const { stage } = await openLevel(page, twoRoomLevel);
  const state = await levelCameraState(page);
  const recovered = await page.evaluate(async () => {
    const exhibit = document.querySelector<HTMLElement>("[data-level-exhibit]");
    const sets = JSON.parse(exhibit?.dataset.placementSets || "[]");
    const activeBuild = (window as any).__stalkerLevelViewer.level_build();
    const activeSet = sets.find((entry: any) => entry.id === activeBuild);
    if (!activeSet) throw new Error(`active level build ${activeBuild} has no placement manifest`);
    const manifest = await (await fetch(activeSet.placement_url)).json();
    const section = manifest.sections.find((entry: any) => entry.index === manifest.initial_section_index);
    const viewpoint = section.viewpoints.find((entry: any) => entry.index === manifest.initial_viewpoint_index);
    return {
      section: manifest.initial_section_index,
      viewpoint: manifest.initial_viewpoint_index,
      position: viewpoint.camera.position,
      yaw: viewpoint.camera.yaw_degrees * Math.PI / 180,
    };
  });
  expect(state.mode).toBe("fly");
  state.position.forEach((value: number, index: number) =>
    expect(value).toBeCloseTo(recovered.position[index], 5));
  expect(state.yaw).toBeCloseTo(recovered.yaw, 5);
  await expect(stage).toHaveAttribute("data-active-level-section", String(recovered.section));
  await expect(stage).toHaveAttribute("data-active-level-viewpoint", String(recovered.viewpoint));
});

test("changing the exact level build selects a resident build without reloading", async ({ page, browserErrors: _browserErrors }) => {
  const { stage } = await openLevel(page, twoRoomLevel);
  const selector = stage.locator("[data-level-set]");
  const choices = await selector.locator("option").evaluateAll((options) =>
    options.map((option) => (option as HTMLOptionElement).value));
  expect(choices.length).toBeGreaterThan(1);
  expect(await page.evaluate(() => (window as any).__stalkerLevelViewer.level_build_count()))
    .toBe(choices.length);
  const initial = await selector.inputValue();
  // This contract asserts byte-for-byte camera preservation. Cross-runtime
  // switching has its own test below because it intentionally converts the
  // camera basis between M3G and Mascot coordinates.
  const runtime = initial.split(":", 1)[0];
  const target = choices.find((choice) => choice !== initial && choice.startsWith(`${runtime}:`));
  if (!target) throw new Error("combined level has no alternate build in the selected renderer family");
  const before = await page.evaluate(() => {
    const viewer = (window as any).__stalkerLevelViewer;
    const state = JSON.parse(viewer.camera_state_json());
    state.position = state.position.map((value: number, index: number) => value + [0.4, -0.2, 0.1][index]);
    state.yaw += 0.37;
    viewer.set_camera_state_json(JSON.stringify(state));
    (window as any).__stalkerLevelViewerIdentity = viewer;
    (window as any).__stalkerLevelPageToken = Math.random();
    return { ...state, token: (window as any).__stalkerLevelPageToken };
  });
  await selector.selectOption(target);
  await expect.poll(() => new URL(page.url()).searchParams.get("objects")).toBe(target);
  const after = await page.evaluate(() => {
    const viewer = (window as any).__stalkerLevelViewer;
    return {
      ...JSON.parse(viewer.camera_state_json()),
      same: viewer === (window as any).__stalkerLevelViewerIdentity,
      token: (window as any).__stalkerLevelPageToken,
      build: viewer.level_build(),
      loading: Boolean(document.querySelector("[data-level-loading]")),
    };
  });
  expect(after.same).toBe(true);
  expect(after.token).toBe(before.token);
  expect(after.loading).toBe(false);
  expect(after.build).toBe(target);
  expect(after.mode).toBe("fly");
  after.position.forEach((value: number, index: number) =>
    expect(value).toBeCloseTo(before.position[index], 5));
  expect(after.yaw).toBeCloseTo(before.yaw, 5);
  expect(after.pitch).toBeCloseTo(before.pitch, 5);

  await page.goBack();
  await expect
    .poll(() => page.evaluate(() => (window as any).__stalkerLevelViewer.level_build()))
    .toBe(initial);
  expect(await page.evaluate(() => (window as any).__stalkerLevelPageToken)).toBe(before.token);
  await expect(selector).toHaveValue(initial);
});

test("an exact level build and its museum lens survive reload", async ({ page, browserErrors: _browserErrors }) => {
  const { stage } = await openLevel(page, twoRoomLevel, "build=nokia-n70.jar&test=1");
  const selector = stage.locator("[data-level-set]");
  const sets = JSON.parse(
    (await page.locator("[data-level-exhibit]").getAttribute("data-placement-sets")) || "[]",
  ) as Array<{ id: string; archives: string[] }>;
  const initial = await selector.inputValue();
  const target = sets.find((set) => set.id !== initial && set.archives.length > 0);
  if (!target) throw new Error("combined level has no alternate archive-bound build");

  await selector.selectOption(target.id);
  await expect.poll(() => new URL(page.url()).searchParams.get("objects")).toBe(target.id);
  const archive = new URL(page.url()).searchParams.get("build");
  expect(target.archives).toContain(archive);
  await expect(page.locator("[data-museum-filter]")).toHaveText(archive!);

  await page.reload({ waitUntil: "networkidle" });
  const reloadedStage = page.locator("[data-level-scene-stage]");
  await expect(reloadedStage).toHaveAttribute("data-viewer-ready", "true", { timeout: 60_000 });
  await expect(reloadedStage.locator("[data-level-set]")).toHaveValue(target.id);
  await expect.poll(() => page.evaluate(() =>
    (window as any).__stalkerLevelViewer?.level_build())).toBe(target.id);
  expect(new URL(page.url()).searchParams.get("objects")).toBe(target.id);
  expect(new URL(page.url()).searchParams.get("build")).toBe(archive);
  await expect(page.locator("[data-museum-filter]")).toHaveText(archive!);
});

test("framing a level uses the selected renderer's coordinate space", async ({ page, browserErrors: _browserErrors }) => {
  const { stage } = await openLevel(page, twoRoomLevel, "test=1");
  const selector = stage.locator("[data-level-set]");
  const m3g = await selector.locator('option[value^="m3g:"]').first().getAttribute("value");
  const mascot = await selector.locator('option[value^="mascot:"]').first().getAttribute("value");
  if (!m3g || !mascot) throw new Error("combined level needs both M3G and Mascot builds");

  const frame = async (build: string) => {
    await selector.selectOption(build);
    await expect.poll(() => page.evaluate(() =>
      (window as any).__stalkerLevelViewer.level_build())).toBe(build);
    await stage.locator('[data-level-camera="reset"]').click();
    return levelCameraState(page);
  };
  const m3gFrame = await frame(m3g);
  const mascotFrame = await frame(mascot);

  // `level_runtime_position`: M3G (x,y,z) -> Mascot (x,-z,y), then the
  // recovered 0.0245 placement scale. Equivalent maps need not have byte-for-
  // byte identical bounds, so use a content-sized tolerance while still
  // rejecting the old combined-scene centre (which was identical in both).
  const expectedMascotTarget = [
    m3gFrame.target[0],
    -m3gFrame.target[2],
    m3gFrame.target[1],
  ].map((value) => value * 0.0245);
  const expectedMascotPosition = [
    m3gFrame.position[0],
    -m3gFrame.position[2],
    m3gFrame.position[1],
  ].map((value) => value * 0.0245);
  mascotFrame.target.forEach((value: number, index: number) =>
    expect(value).toBeCloseTo(expectedMascotTarget[index], 1));
  mascotFrame.position.forEach((value: number, index: number) =>
    expect(value).toBeCloseTo(expectedMascotPosition[index], 1));
  expect(mascotFrame.distance).toBeCloseTo(m3gFrame.distance * 0.0245, 1);
  expect(mascotFrame.yaw).toBeCloseTo(Math.PI - m3gFrame.yaw, 5);
  expect(mascotFrame.pitch).toBeCloseTo(m3gFrame.pitch, 5);
  expect(m3gFrame.mode).toBe("fly");
  expect(mascotFrame.mode).toBe("fly");
});

test("the museum's level selector lands on the level it names", async ({
  page,
  browserErrors: _browserErrors,
}) => {
  const levelName = () =>
    page.locator("[data-level-exhibit]").getAttribute("data-level-name");
  const residentPayload = () =>
    page.locator("[data-level-exhibit]").getAttribute("data-resource");
  const drawnPrimitives = () =>
    page.evaluate(() => (window as any).__stalkerLevelViewer.level_section_primitive_count() as number);

  await openLevel(page, twoRoomLevel, "test=1");
  expect(await levelName()).toBe("l0");
  const l0Primitives = await drawnPrimitives();
  expect(l0Primitives).toBeGreaterThan(0);
  await page.evaluate(() => {
    sessionStorage.setItem("stalker-museum-level-camera:custom/level:l1", JSON.stringify({
      mode: "fly",
      target: [999, 999, 999],
      position: [999, 999, 1001],
      yaw: 1.7,
      pitch: -0.4,
      distance: 2,
    }));
  });

  await Promise.all([
    page.waitForURL((url) => !url.pathname.includes(twoRoomLevel), { timeout: 30_000 }),
    page.locator("[data-level-select]").selectOption("l1"),
  ]);
  const stage = page.locator("[data-level-scene-stage]");
  await expect
    .poll(() => stage.getAttribute("data-viewer-ready"), {
      timeout: 60_000,
      message: "the level the selector navigated to should open its viewer",
    })
    .toBe("true");

  expect(await levelName()).toBe("l1");
  const landed = await residentPayload();
  const catalogued = await page.evaluate(async (sha) => {
    const response = await fetch("/generated/catalog-v1.json");
    const catalog = await response.json();
    const resources = Array.isArray(catalog) ? catalog : catalog.resources;
    const resource = resources.find((entry: any) => entry.sha256 === sha);
    return resource?.occurrences?.[0]?.path ?? null;
  }, landed);
  expect(catalogued, `the payload on screen (${landed}) must be a recovered l1`).toBe("l1");
  expect(
    await drawnPrimitives(),
    "the viewer on l1's page must draw l1's room, not the l0 room it navigated away from",
  ).not.toBe(l0Primitives);
  await expect(page.locator("[data-level-section] option").first()).toHaveText(/^l1s/);
  const arrival = await page.evaluate(async () => {
    const exhibit = document.querySelector<HTMLElement>("[data-level-exhibit]");
    const stage = document.querySelector<HTMLElement>("[data-level-scene-stage]");
    const sets = JSON.parse(exhibit?.dataset.placementSets || "[]");
    const selected = sets.find((set: any) => set.id === stage?.dataset.activeLevelBuild);
    const manifest = await (await fetch(selected.placement_url)).json();
    const section = manifest.sections.find((entry: any) => entry.index === manifest.initial_section_index);
    const viewpoint = section.viewpoints.find((entry: any) => entry.index === manifest.initial_viewpoint_index);
    return {
      expected: viewpoint.camera,
      actual: JSON.parse((window as any).__stalkerLevelViewer.camera_state_json()),
    };
  });
  arrival.actual.position.forEach((value: number, index: number) =>
    expect(value).toBeCloseTo(arrival.expected.position[index], 5));
  expect(arrival.actual.yaw).toBeCloseTo(arrival.expected.yaw_degrees * Math.PI / 180, 5);
});
