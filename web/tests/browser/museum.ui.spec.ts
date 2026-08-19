import {
  test,
  expect,
  openLevel,
  openViewer,
  setPose,
  cameraState,
  levelCameraState,
} from "./helpers";

const grass = "15913695d01d2b3a1fbe9f102de8b35ae8daae0bb7c027f6ffac58d4f05f3825";
const countryHouse = "f53aa977ebab9ae27d41f5e3236cc5a56f57cf15ed77eb03d1dcca42a0e23c49";
const tinyPng = "1b4514ce5ac6902005648c3c4f2224657028b34c127005ea5bef119fac271184";
const directPng = "df8a80d38da19d2926d79210ca243bcc60aaf2a2b69297b3b03dbb028f66e2cb";
const n70Tree2 = "7c5ba8b0d3c22e5228c80d24fdb725cd4ed9f17b502d0713b9a94707f5d62ccb";
const uazK750 = "0584ffd3b272773097d240d20c86ee32de1ed3be4e3aa441105e8998690ad62d";
const uazK500 = "9d5e3311a633848651199ee77671d64e2a09505522545d1243a6acc86471be7b";
const twoRoomLevel = "b0ad2a3f56dc9c62d8491716822784e10b1f80181473b3b7e3a5100915fdf7b3";
const twoRoomLevelM3g = "dfd5a5dc87b5e89e6e6edf95cfc63928e34d066bb78a9d9f1a2ca1a92e5b44c9";
const l12M3g = "40c57149fecf12123212682940f7b24d3d9fe058cca4bb671ca7f5f1eafaf1a8";
const l15Mascot = "09d0fc4f4f055bc8c77b79bb9a381556e0112a8fa9d947ead4cd2f103eb6019d";
// The 2D editions' character sheets: seven subjects repeated at several
// uniform scales, which is what their `d` sprite tables lay out.
const characterSheet = "3d9a8c77ec73e152793d7fbe909239ddf38c7166b63f15630868ae0218152fc4";
const lowEndCharacterSheet = "56e812cf588e3425d4055ef008c804c6ca58bc9789c558470a3e723e0094aee9";
// `sfire1.png`: the recovered eight-column fire sheet the M3G levels place as
// an animated camera-facing sprite, 256x32 with five 200 ms frames.
const n70Fire = "ad458c0cc28831de242ab9d1cfc66f84c0fb96bbdc0388dc97d3017b1f5c0891";
const n70Glare = "bd45fa7a0afe8126dc4a15fc062588c97397a29a0d4c8b0e138537e5343f4d99";
const n70RedGlare = "f06302cdca0232f8e7a9ab5d6b5c23f5cb1281d480eacda8ebecae2bbfe24896";
const n70G2d = "f5e4e5d60a7b30b4e8d99e078749b473b5bd6ebd4e02232a5eb6c42892c68a3f";
const n70Character = "642315ad490375c0db7cce99069e75b66cc2b016185296eed14f15cac3940c06";
const mascotAk = "2b38edf03ab9838b0c7b812275074f9cd6ee6aba51d365f290bcd7a8a3e2324c";
// One Mascot model name, both of its payloads: 256x256 atlas (K750 builds) and
// 196x196 atlas (the other seven Sony Ericsson builds).
const woodTableK750 = "26fc4d5e072553ca432a8a98e6edefd715888018e8283f8bbbb965aad65a6007";
const woodTableK500 = "b1dd5fce16c659bac46645151ebe87da62b82ded7b7184023390e973c46845e3";
const n70RussianData = "1aa9c0f94dd5681640ab77e2ad113f72dc396cd8592f6bbc512ff9a1db21de7c";
const n70CzechData = "25d532291b19ae62c479fbc2636f0562d5f46c033b68021190f0bf8ff8ba9791";

test("the museum opens on the baseline build and `all` asks for the corpus", async ({ page, browserErrors: _browserErrors }) => {
  // Entering the museum shows one game, not 46 overlapping inventories. The
  // N70 is the quality-baseline device, with its language builds combined.
  await page.goto("/museum/", { waitUntil: "networkidle" });
  const selector = page.locator("[data-museum-index-build]");
  await expect(selector).toHaveValue("nokia-n70.jar");
  // Mascot models belong to builds this lens excludes.
  await expect(page.locator("#type-model-mascot-mbac")).toBeHidden();
  // Combining localization archives deduplicates identical bytes, not names:
  // the Czech and Russian `d` packs are distinct payloads and both survive.
  await expect(page.locator(`[data-resource-sha="${n70RussianData}"]`)).toBeVisible();
  await expect(page.locator(`[data-resource-sha="${n70CzechData}"]`)).toBeVisible();

  // The corpus view is still one selection away, and it names itself in the
  // URL so a reload or a shared link keeps it.
  await selector.selectOption("");
  await expect(page.locator("#type-model-mascot-mbac")).toBeVisible();
  await expect.poll(() => new URL(page.url()).searchParams.get("build")).toBe("all");
  await page.reload({ waitUntil: "networkidle" });
  await expect(selector).toHaveValue("");
  await expect(page.locator("#type-model-mascot-mbac")).toBeVisible();

  // An archive that no longer exists falls back to the baseline instead of
  // showing an empty museum.
  await page.goto("/museum/?build=stalker_ru_nokn70.jar", { waitUntil: "networkidle" });
  await expect(selector).toHaveValue("nokia-n70.jar");
});

test("a catalog PNG without a redundant derivative opens its source blob", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto(`/museum/${directPng}/?build=nokia-n70.jar`, { waitUntil: "networkidle" });
  const viewer = page.locator("[data-texture-viewer]");
  await expect(viewer).toBeVisible();
  await expect(viewer.locator("[data-texture]")).toHaveAttribute(
    "src",
    new RegExp(`/generated/blobs/${directPng}$`),
  );
  await expect(page.getByText("Format research in progress", { exact: true })).toHaveCount(0);
  await expect(page.getByText("This artifact is cataloged but not yet renderable.", { exact: true })).toHaveCount(0);
  await expect(page.locator(".museum-panel")).toHaveCount(0);
  await expect(page.locator("[data-museum-build]")).toHaveCount(0);
  await expect(page.locator(".museum-bottom-nav a")).toHaveCount(2);
});

test("direct PNG resource cards use their source blobs as previews", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/?build=nokia-n70.jar", { waitUntil: "networkidle" });
  const tree = page.locator(`[data-resource-sha="${n70Tree2}"]`);
  await expect(tree).toBeVisible();
  await expect(tree.locator(".resource-preview img")).toHaveAttribute(
    "src",
    new RegExp(`/generated/blobs/${n70Tree2}$`),
  );

  const fireSource = page.locator(`#type-image-png [data-resource-sha="${n70Glare}"]`);
  await expect(fireSource.locator(".resource-preview img")).toHaveAttribute(
    "src",
    new RegExp(`/generated/blobs/${n70Glare}$`),
  );
  const fireEffect = page.locator(`#type-model-m3g-node [data-resource-sha="${n70Glare}"][data-resource-node="effect"]`);
  await expect(fireEffect.locator(".resource-preview img")).toHaveAttribute(
    "src",
    new RegExp(`/generated/derived/${n70Glare}/snapshot-set-0\\.png$`),
  );
});

test("each byte-distinct model is listed and a build lens picks that build's payload", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/?build=all", { waitUntil: "networkidle" });
  // Both WoodTable payloads keep their own card. They share a name but address
  // different atlas resolutions and therefore are not byte duplicates.
  const high = page.locator(`[data-resource-sha="${woodTableK750}"]`);
  const low = page.locator(`[data-resource-sha="${woodTableK500}"]`);
  await expect(high).toHaveCount(1);
  await expect(low).toHaveCount(1);
  const models = page.locator('#type-model-mascot-mbac [data-resource-card]');
  await expect(models).toHaveCount(164);

  const selector = page.locator("[data-museum-index-build]");
  await selector.selectOption("sony-ericsson-k300.jar");
  await expect(high).toBeHidden();
  await expect(low).toBeVisible();
  expect(await low.locator("a").first().getAttribute("href")).toContain("build=sony-ericsson-k300.jar");

  await selector.selectOption("sony-ericsson-k750.jar");
  await expect(high).toBeVisible();
  await expect(low).toBeHidden();
  // A build that ships no Mascot models hides the whole group rather than
  // linking cards it does not contain.
  await selector.selectOption("nokia-n70.jar");
  await expect(page.locator("#type-model-mascot-mbac")).toBeHidden();
});

test("resource-kind tallies count what the build lens is showing", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/?build=all", { waitUntil: "networkidle" });
  const heading = (kind: string) => page.locator(`[data-museum-resource-group="${kind}"] h2 [data-museum-kind-count]`);
  const indexEntry = (kind: string) => page.locator(`[data-museum-kind-link="${kind}"]`);
  const visibleCards = (kind: string) =>
    page.locator(`[data-museum-resource-group="${kind}"] [data-resource-card]:not([hidden])`);

  // The complete dump lists every byte-distinct payload; identical occurrences
  // already share one catalog resource hash.
  await expect(heading("audio/midi")).toHaveText("21");
  await expect(indexEntry("audio/midi").locator("[data-museum-kind-count]")).toHaveText("21");

  // The combined LG C1100 device ships 26 deduplicated PNGs, 4 MIDIs, and two
  // byte-distinct localized `custom/data` blobs, with no Mascot models. Every
  // tally must say so, not repeat the corpus total.
  await page.locator("[data-museum-index-build]").selectOption("lg-c1100.jar");
  await expect(heading("audio/midi")).toHaveText("4");
  await expect(indexEntry("audio/midi").locator("[data-museum-kind-count]")).toHaveText("4");
  await expect(visibleCards("audio/midi")).toHaveCount(4);
  await expect(heading("image/png")).toHaveText("26");
  await expect(visibleCards("image/png")).toHaveCount(26);
  await expect(heading("custom/data")).toHaveText("2");
  // An index entry whose section is empty under the lens leaves with it.
  await expect(indexEntry("model/mascot-mbac")).toBeHidden();

  // Clearing the lens restores the corpus totals.
  await page.locator("[data-museum-index-build]").selectOption("");
  await expect(heading("audio/midi")).toHaveText("21");
  await expect(indexEntry("model/mascot-mbac")).toBeVisible();
});

test("a build with no 3D payload hides empty 3D shelves", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/?build=all", { waitUntil: "networkidle" });
  const selector = page.locator("[data-museum-index-build]");
  await selector.selectOption("motorola-e398.jar");
  // The empty 3D shelves stay hidden.
  await expect(page.locator("#type-model-m3g")).toBeHidden();
  await expect(page.locator("#built-maps")).toBeHidden();
});

test("the build's sprite table identifies an anonymous image", async ({ page, browserErrors: _browserErrors }) => {
  // The same payload is `i5.png` in lg-m4410 and `i13.png` in motorola-e398,
  // which is exactly why the identification has to follow the build lens.
  await page.goto(`/museum/${characterSheet}/?build=lg-m4410.jar`, { waitUntil: "networkidle" });
  const summary = page.locator("[data-sprite-atlas-summary]");
  await expect(summary).toContainText("image slot 5");
  await expect(summary).toContainText("sprite sheet");
  await expect(summary).toContainText("28 crops");
  await expect(summary).toContainText("4 scale tiers of 7 crops");
  const outlines = page.locator("[data-texture-crops] span");
  await expect(outlines).toHaveCount(28);
  await expect(page.locator("[data-texture-crops]")).toBeHidden();
  await page.locator("[data-texture-crops-toggle]").click();
  await expect(page.locator("[data-texture-crops]")).toBeVisible();

  await page.goto(`/museum/${characterSheet}/?build=motorola-e398.jar`, { waitUntil: "networkidle" });
  await expect(summary).toContainText("image slot 13");
  await expect(summary).toContainText("4 scale tiers of 7 crops");

  // The low-end sheet is the same idea at three scales of seven subjects.
  await page.goto(`/museum/${lowEndCharacterSheet}/?build=lg-c1100.jar`, { waitUntil: "networkidle" });
  await expect(summary).toContainText("image slot 16");
  await expect(summary).toContainText("21 crops");
  await expect(summary).toContainText("3 scale tiers of 7 crops");
  await expect(page.locator("[data-texture-crops] span")).toHaveCount(21);
});

test("museum lists every recovered map and restores its browsing position", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/?build=all", { waitUntil: "networkidle" });
  const maps = page.locator("#built-maps [data-resource-card]");
  await expect(maps).toHaveCount(17);
  await expect(maps.locator(".resource-preview img")).toHaveCount(17);
  // Map order, not spelling order: the levels are `l0`..`l16` unpadded, so a
  // plain text sort would list `l1, l10, .., l16, l2`. Each semantic map has
  // one card; its M3G and Mascot payloads are selected inside the exhibit.
  expect(await maps.locator("h2").allInnerTexts()).toEqual(
    Array.from({ length: 17 }, (_, index) => `l${index}`),
  );
  const l0 = page.locator(`[data-resource-sha="${twoRoomLevelM3g}"]`);
  await expect(l0).toHaveCount(1);
  await expect(l0).toHaveAttribute("data-builds", /sony-ericsson-k300\.jar/);
  const anchor = maps.first();
  await anchor.scrollIntoViewIfNeeded();
  const expectedTop = (await anchor.boundingBox())?.y;
  if (expectedTop === undefined) throw new Error("map card has no layout box");
  expect(await page.evaluate(() => window.scrollY)).toBeGreaterThan(0);
  const sha256 = await anchor.getAttribute("data-resource-sha");
  await anchor.locator("a").first().click();
  await page.waitForURL(/\/museum\/[a-f0-9]{64}\//);
  await page.goBack({ waitUntil: "networkidle" });
  await expect(page.locator("#built-maps")).toBeVisible();
  const restored = page.locator(`[data-resource-sha="${sha256}"]`);
  await expect.poll(async () => (await restored.boundingBox())?.y).toBeCloseTo(expectedTop, 0);
});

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

  const lateRequests: string[] = [];
  page.on("request", (request) => lateRequests.push(request.url()));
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
  expect(lateRequests, "a resident renderer switch must perform no request").toEqual([]);
});

test("Mascot weapon companions match the equivalent M3G character arms", async ({ page, browserErrors: _browserErrors }) => {
  for (const level of [twoRoomLevelM3g, l12M3g]) {
    await page.goto(`/museum/${level}/`, { waitUntil: "networkidle" });
    const result = await page.evaluate(async () => {
      const exhibit = document.querySelector<HTMLElement>("[data-level-exhibit]");
      const sets = JSON.parse(exhibit?.dataset.placementSets || "[]")
        .filter((set: any) => set.runtime_profile === "mascot");
      const enemies: any[] = [];
      const specialCharacters: any[] = [];
      for (const set of sets) {
        const manifest = await (await fetch(set.placement_url)).json();
        for (const section of manifest.sections) {
          specialCharacters.push(...section.instances.filter((instance: any) => instance.object_type === 4));
          enemies.push(...section.enemies);
        }
      }
      const armed = (character: any) =>
        (character.character_components || character.components || []).some((component: any) =>
          component.role === "weapon_or_accessory");
      return {
        enemyCount: enemies.length,
        unarmedEnemies: enemies.filter((enemy) => !armed(enemy)),
        specialCount: specialCharacters.length,
        mismatchedSpecialCharacters: specialCharacters.filter((character) =>
          armed(character) !== [22, 23, 24].includes(character.render_mode)),
      };
    });
    expect(result.enemyCount + result.specialCount, `${level} should exercise Mascot characters`).toBeGreaterThan(0);
    expect(result.unarmedEnemies, `${level} contains an enemy missing its M3G-equivalent weapon`).toEqual([]);
    expect(result.mismatchedSpecialCharacters, `${level} special-character weapons differ from M3G`).toEqual([]);
  }
});

test("level starts at the recovered player pose in fly mode", async ({ page, browserErrors: _browserErrors }) => {
  const { stage } = await openLevel(page, twoRoomLevel);
  const state = await levelCameraState(page);
  const recovered = await page.evaluate(async () => {
    const exhibit = document.querySelector<HTMLElement>("[data-level-exhibit]");
    const sets = JSON.parse(exhibit?.dataset.placementSets || "[]");
    const manifest = await (await fetch(sets[0].placement_url)).json();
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
  await expect(selector.locator("option")).toHaveCount(2);
  // Every build of this level is resident before the visitor touches anything,
  // which is what lets the switch be a selection at all.
  expect(await page.evaluate(() => (window as any).__stalkerLevelViewer.level_build_count())).toBe(2);
  const before = await page.evaluate(() => {
    const viewer = (window as any).__stalkerLevelViewer;
    const state = JSON.parse(viewer.camera_state_json());
    state.position = state.position.map((value: number, index: number) => value + [0.4, -0.2, 0.1][index]);
    state.yaw += 0.37;
    viewer.set_camera_state_json(JSON.stringify(state));
    // Stamped on the page, not on the viewer: a reload destroys both, and two
    // independent witnesses are what stop this from passing against the old
    // navigate-and-restore-the-camera behaviour.
    (window as any).__stalkerLevelViewerIdentity = viewer;
    (window as any).__stalkerLevelPageToken = Math.random();
    return { ...state, token: (window as any).__stalkerLevelPageToken };
  });
  await selector.selectOption("set-1");
  await page.waitForURL(/objects=set-1/);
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
  expect(after.build).toBe("set-1");
  expect(after.mode).toBe("fly");
  after.position.forEach((value: number, index: number) =>
    expect(value).toBeCloseTo(before.position[index], 5));
  expect(after.yaw).toBeCloseTo(before.yaw, 5);
  expect(after.pitch).toBeCloseTo(before.pitch, 5);
  // The URL still describes the view, so Back is the visitor's undo.
  await page.goBack();
  await expect
    .poll(() => page.evaluate(() => (window as any).__stalkerLevelViewer.level_build()))
    .toBe("set-0");
  expect(await page.evaluate(() => (window as any).__stalkerLevelPageToken)).toBe(before.token);
  await expect(selector).toHaveValue("set-0");
});

test("two-sided depth inspection is the default for every source format", async ({ page, browserErrors: _browserErrors }) => {
  const { host: z1Host } = await openViewer(page, grass);
  await expect(z1Host.locator("[data-back-faces]")).toHaveAttribute("aria-pressed", "true");
  expect(await page.evaluate(() => (window as any).__stalkerMuseumViewer.show_back_faces())).toBe(true);

  const { host: mascotHost } = await openViewer(page, countryHouse);
  await expect(mascotHost.locator("[data-back-faces]")).toHaveAttribute("aria-pressed", "true");
  expect(await page.evaluate(() => (window as any).__stalkerMuseumViewer.show_back_faces())).toBe(true);
});

test("preloaded texture switching preserves the live viewer and inspection transform", async ({ page, browserErrors: _browserErrors }) => {
  const { host } = await openViewer(page, grass);
  await setPose(page, { yawOffset: 1.25, pitch: -0.2, distanceScale: 1.35 });
  const before = await cameraState(page);
  await page.evaluate(() => {
    (window as any).__stalkerTexturePageToken = Math.random();
    (window as any).__stalkerTextureChanges = 0;
    document.querySelector("[data-rust-viewer]")?.addEventListener("stalker-texture-set-change", () => {
      (window as any).__stalkerTextureChanges += 1;
    });
  });
  const token = await page.evaluate(() => (window as any).__stalkerTexturePageToken);
  const lateAssetRequests: string[] = [];
  page.on("request", (request) => {
    if (/\/(generated|wasm)\//.test(request.url())) lateAssetRequests.push(request.url());
  });
  const selector = host.locator("[data-texture-set]");
  await expect(selector.locator("option")).toHaveCount(2);
  await selector.selectOption("set-1");
  await page.waitForURL(/textures=set-1/);
  expect(await page.evaluate(() => (window as any).__stalkerTexturePageToken)).toBe(token);
  expect(await page.evaluate(() => (window as any).__stalkerTextureChanges)).toBe(1);
  await expect(host).toHaveAttribute("data-active-texture-set", "set-1");
  await expect(host.locator("[data-viewer-loading]")).toHaveCount(0);
  const after = await cameraState(page);
  expect(after.mode).toBe(before.mode);
  for (const field of ["yaw", "pitch", "distance"] as const) {
    expect(after[field]).toBeCloseTo(before[field], 5);
  }
  expect(after.target).toEqual(before.target);
  expect(lateAssetRequests).toEqual([]);
});

test("N70 exposes weapon-only M3G nodes and keeps 2D previews to fire and reload", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/?build=nokia-n70.jar", { waitUntil: "networkidle" });
  await expect(page.locator("[data-museum-weapons]")).toHaveCount(0);
  const characterRig = page.locator(`#type-model-m3g [data-resource-sha="${n70Character}"]`);
  await expect(characterRig).toBeVisible();
  await expect(characterRig.locator("h2")).toHaveText("pers.m3g");
  await expect(characterRig.locator("h2 a")).toHaveAttribute(
    "href",
    new RegExp(`/museum/${n70Character}/\\?build=nokia-n70\\.jar$`),
  );
  await expect(page.locator("#type-model-m3g-node > h2")).toContainText("m3g nodes");
  const weaponNodes = page.locator("#type-model-m3g-node [data-resource-card]:not([hidden])");
  await expect(weaponNodes).toHaveCount(6);
  for (const [userId, name] of [[22, "AK-47"], [23, "OC-14 Groza"], [24, "Enfield L85S"]] as const) {
    const node = weaponNodes.filter({ hasText: name });
    await expect(node).toHaveCount(1);
    await expect(node.locator("h2")).toHaveText(name);
    await expect(node.locator("h2 a")).toHaveAttribute("href", new RegExp(`node=${userId}`));
  }
  for (const name of ["Fire1", "LampGlare1", "RedGlare"]) {
    await expect(weaponNodes.filter({ hasText: name })).toHaveCount(1);
  }
  const nodes = page.locator('#type-custom-g2d [data-resource-card]:not([hidden])');
  await expect(nodes).toHaveCount(11);
  await expect(nodes.locator('a[href*="node="]')).toHaveCount(22);
  const fortCard = nodes.filter({ hasText: "Fort-12 pistol · fire and reload" });
  await expect(fortCard.locator('img[src$="weapon-0.gif"]')).toHaveCount(1);

  await page.goto(`/museum/${n70G2d}/?build=nokia-n70.jar&node=weapon-0`, { waitUntil: "networkidle" });
  const selector = page.locator("[data-g2d-node]");
  await expect(selector.locator("option")).toHaveCount(11);
  const weapon = page.locator('[data-g2d-node-panel]:not([hidden]) img[src$="weapon-0.gif"]');
  await expect(weapon).toHaveCount(1);
  await expect.poll(() => weapon.evaluate((image: HTMLImageElement) => image.naturalHeight)).toBe(112);
  for (const weapon of ["Fort-12 pistol", "AK-47", "OC-14 Groza", "Enfield L85S"]) {
    await expect(selector.locator("option", { hasText: `${weapon} · fire and reload` })).toHaveCount(1);
  }
  await expect(selector.locator("option", { hasText: "switch" })).toHaveCount(0);
  const token = await page.evaluate(() => ((window as any).__g2dToken = Math.random()));
  await selector.selectOption("image-4");
  await expect(page.locator('[data-g2d-node-panel="image-4"]')).toBeVisible();
  expect(await page.evaluate(() => (window as any).__g2dToken)).toBe(token);
  expect(new URL(page.url()).searchParams.get("node")).toBe("image-4");
});

test("N70 fire and glow exhibits preserve recovered presentation boundaries", async ({ page, browserErrors: _browserErrors }) => {
  for (const [sha, duration] of [[n70Fire, 1_000], [n70Glare, 0], [n70RedGlare, 0]] as const) {
    const record = await page.request.get(`/generated/resources/${sha}.json`);
    expect(record.ok()).toBe(true);
    const resource = await record.json();
    expect(resource.preview_url).toMatch(/snapshot-set-0\.png$/);
    const sceneAsset = resource.derivatives.find((asset: { kind: string }) =>
      asset.kind === "application/vnd.stalker.scene+json");
    expect(sceneAsset).toBeTruthy();
    const sceneResponse = await page.request.get(`/${sceneAsset.url}`);
    expect(sceneResponse.ok()).toBe(true);
    const scene = await sceneResponse.json();
    expect(scene.primitives).toHaveLength(2);
    expect(scene.primitives.every((primitive: { sprite?: { camera_aligned: boolean } }) =>
      primitive.sprite?.camera_aligned === false)).toBe(true);
    const { host } = await openViewer(page, sha);
    await expect(host).toHaveAttribute("data-format", "scene");
    await expect(page.locator("details.sprite-source-sheet")).toHaveCount(0);
    expect(await page.evaluate(() => (window as any).__stalkerMuseumViewer.renderer_backend())).toBe("webgl2");
    expect(await page.evaluate(() => (window as any).__stalkerMuseumViewer.animation_duration_ms()))
      .toBe(duration);
  }
});

test("standalone MBAC weapons stay static", async ({ page, browserErrors: _browserErrors }) => {
  const { host } = await openViewer(page, mascotAk);
  await expect(host).toHaveAttribute("data-blob", /inspection-scene-v1\.json$/);
  expect(await page.evaluate(() => (window as any).__stalkerMuseumViewer.animation_duration_ms())).toBe(0);
  await expect(host.locator("[data-animation-controls]")).toBeHidden();
  await expect(page.locator(".resource-facts", { hasText: "animation track" })).toHaveCount(0);

  const resource = await (await page.request.get(`/generated/resources/${mascotAk}.json`)).json();
  const levelScene = resource.derivatives.find((asset: { url: string }) =>
    asset.url.endsWith("/scene-v1.json"));
  const scene = await (await page.request.get(`/${levelScene.url}`)).json();
  expect(scene.animation_duration_ms).toBeGreaterThan(0);
  expect(scene.skeleton.action).not.toBeNull();
});

test("K300 l15 military weapons use animated level scenes, not frozen inspection scenes", async ({ page, browserErrors: _browserErrors }) => {
  const placement = await (await page.request.get(
    `/generated/derived/${l15Mascot}/placement-set-0-v5.json`,
  )).json();
  expect(placement.archives.some((archive: string) =>
    archive.startsWith("sony-ericsson-k300_"))).toBe(true);
  const military = placement.sections.flatMap((section: any) => section.enemies)
    .filter((enemy: any) => enemy.archetype >= 10);
  expect(military.length).toBeGreaterThan(0);
  for (const enemy of military) {
    const weapon = enemy.components.find((component: any) =>
      component.role === "weapon_or_accessory");
    expect(weapon.model.asset_url).toMatch(/\/scene-v1\.json$/);
    expect(weapon.model.asset_url).not.toContain("inspection-scene");
    const scene = await (await page.request.get(`/${weapon.model.asset_url}`)).json();
    expect(scene.animation_duration_ms).toBeGreaterThan(0);
    expect(scene.skeleton.action).not.toBeNull();
  }
});

test("an M3G character viewer parses the original M3G payload", async ({ page, browserErrors: _browserErrors }) => {
  const { host } = await openViewer(page, n70Character);
  await expect(host).toHaveAttribute("data-format", "m3g");
  await expect(host).toHaveAttribute("data-blob", new RegExp(`/generated/blobs/[0-9a-f]{64}$`));
  expect(await page.evaluate(() => (window as any).__stalkerMuseumViewer.renderer_backend())).toBe("webgl2");
});

test("same-name model versions are connected and preserve the inspection transform", async ({ page, browserErrors: _browserErrors }) => {
  const { host } = await openViewer(page, uazK750);
  await setPose(page, { yawOffset: 0.8, pitch: -0.25, distanceScale: 1.2 });
  const before = await cameraState(page);
  const selector = host.locator("[data-model-version]");
  await expect(selector.locator("option")).toHaveCount(2);
  await expect(page.locator("[data-model-version-link]")).toHaveCount(0);
  const targetOption = selector.locator(`option[value*="${uazK500}"]`);
  await expect(targetOption).toHaveCount(1);
  const targetValue = await targetOption.getAttribute("value");
  expect(targetValue).not.toBeNull();
  await selector.selectOption(targetValue!);
  await page.waitForURL(new RegExp(`/museum/${uazK500}/`));
  await expect(page.locator("[data-rust-viewer]")).toHaveAttribute("data-viewer-ready", "true", { timeout: 30_000 });
  const after = await cameraState(page);
  expect(after.mode).toBe(before.mode);
  for (const field of ["yaw", "pitch", "distance"] as const) {
    expect(after[field]).toBeCloseTo(before[field], 5);
  }
  expect(after.target).toEqual(before.target);
});

test("small PNG starts centered at maximum useful zoom and reset restores it", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto(`/museum/${tinyPng}/?test=1`, { waitUntil: "networkidle" });
  const viewer = page.locator("[data-texture-viewer]");
  const image = viewer.locator("[data-texture]");
  const stage = viewer.locator(".texture-stage");
  await expect(image).toBeVisible();
  await expect(viewer.locator("[data-zoom]")).toHaveText("1600%");
  const centered = async () => {
    const imageBox = await image.boundingBox();
    const stageBox = await stage.boundingBox();
    if (!imageBox || !stageBox) throw new Error("texture boxes are unavailable");
    return {
      x: imageBox.x + imageBox.width / 2 - (stageBox.x + stageBox.width / 2),
      y: imageBox.y + imageBox.height / 2 - (stageBox.y + stageBox.height / 2),
    };
  };
  await expect.poll(async () => Math.abs((await centered()).x)).toBeLessThanOrEqual(1);
  await expect.poll(async () => Math.abs((await centered()).y)).toBeLessThanOrEqual(1);
  await viewer.locator('[data-action="out"]').click();
  await expect(viewer.locator("[data-zoom]")).toHaveText("800%");
  await viewer.locator('[data-action="reset"]').click();
  await expect(viewer.locator("[data-zoom]")).toHaveText("1600%");
});

test("oversized CSS canvas is aspect-clamped to the adapter limit", async ({ page, browserErrors: _browserErrors }) => {
  await page.setViewportSize({ width: 2_300, height: 1_350 });
  const { host, canvas } = await openViewer(page, grass);
  await host.evaluate((element) => {
    Object.assign((element as HTMLElement).style, {
      position: "fixed",
      inset: "0 auto auto 0",
      width: "2220px",
      height: "1290px",
      zIndex: "20",
    });
    window.dispatchEvent(new Event("resize"));
  });
  await expect.poll(() => canvas.evaluate((element) => [
    (element as HTMLCanvasElement).width,
    (element as HTMLCanvasElement).height,
  ])).not.toEqual([2_220, 1_290]);
  const [width, height, clientWidth, clientHeight] = await canvas.evaluate((element) => {
    const target = element as HTMLCanvasElement;
    return [target.width, target.height, target.clientWidth, target.clientHeight];
  });
  expect(width).toBeLessThanOrEqual(2_048);
  expect(height).toBeLessThanOrEqual(2_048);
  expect(clientWidth).toBe(2_220);
  expect(clientHeight).toBe(1_290);
  expect(width / height).toBeCloseTo(clientWidth / clientHeight, 2);
});

// `Lights.m3g`: ten JSR-184 lights and no geometry at all.
const lightPalette = "dbdd8302b00dcf6c08ef0f656c4933c82eeb85d2e2aeda983aeb5a95e31232e2";

test("a geometry-free M3G palette is presented as its light table", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto(`/museum/${lightPalette}/`, { waitUntil: "networkidle" });
  // There is nothing to rasterize, so the exhibit is the recovered table
  // rather than an empty 3D canvas.
  await expect(page.locator("[data-rust-viewer]")).toHaveCount(0);
  const cards = page.locator(".light-card");
  await expect(cards).toHaveCount(10);

  // Attenuation is per light, not one value for the file.
  await expect(cards.nth(0)).toContainText("0, 0.7, 0");
  await expect(cards.nth(3)).toContainText("1, 0, 0");
  // The one spot light states its cone; the omni lights do not.
  await expect(cards.nth(5)).toContainText("spot");
  await expect(cards.nth(5)).toContainText("60° · exponent 0.5");
  await expect(cards.nth(0)).not.toContainText("cone");

  // The recovered pairings, as room sharing rather than as assertion: the
  // animated amber light shares every room it is placed in with the fire
  // sprite, and the acid-green light with the acid pool mesh.
  // `toContainText` reads concatenated text content, and a `dt` runs straight
  // into its `dd` there; the grid supplies the visual gap.
  await expect(cards.nth(1)).toContainText(/animated\s*colour, intensity/);
  await expect(cards.nth(1)).toContainText("sfire1.png [10] 7/7");
  await expect(cards.nth(8)).toContainText("GreenAcid1_00.z1 [98] 9/9");
  await expect(page.locator(".museum-panel")).toHaveCount(0);
  await expect(page.locator(".museum-bottom-nav a")).toHaveCount(2);
});

test("the Fire1 effect does not repeat its source texture sheet", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto(`/museum/${n70Fire}/?node=effect&build=nokia-n70.jar&test=1`, { waitUntil: "networkidle" });
  await expect(page.locator("details.sprite-source-sheet")).toHaveCount(0);
  await expect(page.locator("[data-texture-viewer]")).toHaveCount(0);
  await expect(page.locator("[data-sprite-animation-toggle]")).toHaveCount(0);
  await expect(page.locator("[data-sprite-animation-speed]")).toHaveCount(0);
});

// The museum's own level change. It is a different mechanism from the play
// page's — a whole-document navigation to another payload's page, not an
// in-place reload — and it had no coverage at all, so "does the museum have
// the same defect as `/play/`?" was unanswerable without this.
//
// The check is not "l1's page opened". It is that the geometry on the canvas
// after the selector settles is the geometry of the payload the catalog calls
// l1, which is the only question a viewer can get wrong silently.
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

  // The selector is a `change` handler that navigates; drive it as a visitor
  // does and wait for the next document's viewer.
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

  // The page says l1; the catalog is asked whether the payload it actually
  // loaded is l1, so the page cannot vouch for itself.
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

  // And the canvas is drawing that level's room, not the one it came from.
  expect(
    await drawnPrimitives(),
    "the viewer on l1's page must draw l1's room, not the l0 room it navigated away from",
  ).not.toBe(l0Primitives);
  // The room list names the level it belongs to, so a stale list is visible
  // rather than plausible.
  await expect(page.locator("[data-level-section] option").first()).toHaveText(/^l1s/);
});

test("a build choice survives a level change", async ({ page, browserErrors: _browserErrors }) => {
  // Picking a build is in-page state now, and it records itself in the URL as
  // `?objects=<payload>` rather than `?build=`, because a payload set is the
  // exact thing on screen. A payload id means nothing in another level, so the
  // level selector has to resolve the lens back to an archive -- the one name
  // that means the same in every level. Reading only `?build=` sent the visitor
  // to the next level's default payload and silently dropped their choice.
  //
  // Driven through the URL rather than the viewer, so it holds without a GPU
  // adapter: `?objects=` is exactly the state an in-page switch leaves behind.
  await page.goto(`/museum/${twoRoomLevel}/`, { waitUntil: "networkidle" });
  const sets = JSON.parse(
    (await page.locator("[data-level-exhibit]").getAttribute("data-placement-sets")) || "[]",
  ) as Array<{ id: string; archives: string[] }>;
  const chosen = sets.find((set) => set.archives.length > 0);
  test.skip(!chosen, "this level ships no archive-bound payload set");

  await page.goto(`/museum/${twoRoomLevel}/?objects=${chosen!.id}`, { waitUntil: "networkidle" });
  const levelSelector = page.locator("[data-level-select]");
  const levels = await levelSelector.locator("option").evaluateAll((options) =>
    options.map((option) => (option as HTMLOptionElement).value),
  );
  const current = await levelSelector.inputValue();
  const next = levels.find((level) => level !== current)!;
  // Wait for a *different* level page: the pattern every museum URL matches
  // is satisfied by the page being left, so waiting on it alone measures the
  // departure point rather than the arrival -- which is how an earlier version
  // of this test reported a failure the page did not have.
  await Promise.all([
    page.waitForURL((url) => !url.href.includes(twoRoomLevel), { timeout: 30_000 }),
    levelSelector.selectOption(next),
  ]);

  // The lens survived the level change, named as the archive that ships the
  // payload the visitor had chosen.
  expect(new URL(page.url()).searchParams.get("build")).toBe(chosen!.archives[0]);
  await expect(page.locator("[data-museum-build]")).toHaveCount(0);
  for (const link of await page.locator(".museum-bottom-nav a").all()) {
    await expect(link).toHaveAttribute("href", new RegExp(`build=${chosen!.archives[0]}`));
  }
});
