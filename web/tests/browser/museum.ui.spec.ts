import { test, expect } from "./helpers";

const tinyPng = "1b4514ce5ac6902005648c3c4f2224657028b34c127005ea5bef119fac271184";
const directPng = "df8a80d38da19d2926d79210ca243bcc60aaf2a2b69297b3b03dbb028f66e2cb";
const n70Tree2 = "7c5ba8b0d3c22e5228c80d24fdb725cd4ed9f17b502d0713b9a94707f5d62ccb";
const twoRoomLevel = "b0ad2a3f56dc9c62d8491716822784e10b1f80181473b3b7e3a5100915fdf7b3";
const twoRoomLevelM3g = "dfd5a5dc87b5e89e6e6edf95cfc63928e34d066bb78a9d9f1a2ca1a92e5b44c9";
const l15Mascot = "09d0fc4f4f055bc8c77b79bb9a381556e0112a8fa9d947ead4cd2f103eb6019d";
const mascotOnlyFire = "72305b613dc9cc25104f81d54f3275ce72a5a3d9f19c6830dd601dd37ff61061";
// `sfire1.png`: the recovered eight-column fire sheet the M3G levels place as
// an animated camera-facing sprite, 256x32 with five 200 ms frames.
const n70Fire = "ad458c0cc28831de242ab9d1cfc66f84c0fb96bbdc0388dc97d3017b1f5c0891";
const n70Glare = "bd45fa7a0afe8126dc4a15fc062588c97397a29a0d4c8b0e138537e5343f4d99";
const n70G2d = "f5e4e5d60a7b30b4e8d99e078749b473b5bd6ebd4e02232a5eb6c42892c68a3f";
const n70Character = "642315ad490375c0db7cce99069e75b66cc2b016185296eed14f15cac3940c06";
// One Mascot model name, both of its payloads: 256x256 atlas (K750 builds) and
// 196x196 atlas (the other seven Sony Ericsson builds).
const woodTableK750 = "26fc4d5e072553ca432a8a98e6edefd715888018e8283f8bbbb965aad65a6007";
const woodTableK500 = "b1dd5fce16c659bac46645151ebe87da62b82ded7b7184023390e973c46845e3";
const woodTableZ1 = "30808eb0275d54f0d3b383153862a9ab6a9f72b163719fb509604308b88498c7";
const n70RussianData = "1aa9c0f94dd5681640ab77e2ad113f72dc396cd8592f6bbc512ff9a1db21de7c";
const n70CzechData = "25d532291b19ae62c479fbc2636f0562d5f46c033b68021190f0bf8ff8ba9791";
const n70RussianI10 = "58da1c523d084fa4dbf90b2519fc53999336bf80bce99ed0b1857ca79a22d7d6";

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

test("the Museum link returns to the build selected during this session", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/", { waitUntil: "networkidle" });
  const selector = page.locator("[data-museum-index-build]");
  await selector.selectOption("sony-ericsson-k750.jar");
  await expect.poll(() => new URL(page.url()).searchParams.get("build"))
    .toBe("sony-ericsson-k750.jar");

  await page.goto("/", { waitUntil: "networkidle" });
  await page.getByRole("link", { name: "Open museum" }).click();
  await expect(selector).toHaveValue("sony-ericsson-k750.jar");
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
  await expect(page.locator("[data-museum-filter]")).toHaveText("nokia-n70.jar");
  for (const link of await page.locator(".museum-bottom-nav a").all()) {
    await expect(link).toHaveAttribute("href", /build=nokia-n70\.jar/);
  }
  const firstUrl = page.url();
  await page.locator("[data-museum-next]").click();
  await page.waitForURL((url) => url.href !== firstUrl, { timeout: 30_000 });
  expect(new URL(page.url()).searchParams.get("build")).toBe("nokia-n70.jar");
  await expect(page.locator("[data-museum-filter]")).toHaveText("nokia-n70.jar");
  for (const link of await page.locator(".museum-bottom-nav a").all()) {
    await expect(link).toHaveAttribute("href", /build=nokia-n70\.jar/);
  }
});

test("a combined build advances from every byte-distinct family member", async ({ page, browserErrors: _browserErrors }) => {
  // These are known positions after another member of the same family: custom
  // data and PNG. The old build-lens projection selected the family's first
  // payload while rendering the exact later payload, which made its Next URL
  // a self-link. Navigation is projected for every resource by the same code,
  // so this also covers byte-distinct audio families.
  for (const sha256 of [n70CzechData, n70RussianI10]) {
    await page.goto(`/museum/${sha256}/?build=nokia-n70.jar`, { waitUntil: "networkidle" });
    const current = new URL(page.url());
    const next = page.locator("[data-museum-next]");
    const href = await next.getAttribute("href");
    expect(href, `${sha256} has a Next URL`).not.toBeNull();
    expect(new URL(href!, current).pathname, `${sha256} must not link to itself`)
      .not.toBe(current.pathname);
    await next.click();
    await page.waitForURL((url) => url.pathname !== current.pathname, { timeout: 30_000 });
    expect(new URL(page.url()).searchParams.get("build")).toBe("nokia-n70.jar");
  }
});

test("the museum warms five exhibits in both directions within the active build lens", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto(`/museum/${directPng}/?build=nokia-n70.jar`, { waitUntil: "networkidle" });
  await expect.poll(() => page.evaluate(() => {
    const warmed = (window as any).__stalkerMuseumWarmedPages as Map<string, Promise<unknown>> | undefined;
    const urls = [...(warmed?.keys() || [])];
    return urls.length >= 10
      && urls.every((source) => new URL(source).searchParams.get("build") === "nokia-n70.jar");
  }), { timeout: 60_000 }).toBe(true);
});

test("the exhibit footer names the corpus-wide lens", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto(`/museum/${directPng}/`, { waitUntil: "networkidle" });
  await expect(page.locator("[data-museum-filter]")).toHaveText("all builds");

  // The index persists this explicit spelling when its corpus lens is chosen;
  // detail pages treat it exactly like an absent build parameter.
  await page.goto(`/museum/${directPng}/?build=all`, { waitUntil: "networkidle" });
  await expect(page.locator("[data-museum-filter]")).toHaveText("all builds");
});

test("a direct Mascot exhibit never drops a build lens that lacks that model", async ({ page, browserErrors: _browserErrors }) => {
  // Fire1_00.mbac exists only in Sony Ericsson builds. A deep link may still
  // inspect it under the N70 filter, but its footer and walk must remain N70:
  // Previous/Next rejoin the nearest N70 shelf entries instead of silently
  // changing to the all-builds walk.
  await page.goto(`/museum/${mascotOnlyFire}/?build=nokia-n70.jar`, { waitUntil: "networkidle" });
  await expect(page.locator("[data-museum-filter]")).toHaveText("nokia-n70.jar");
  for (const link of await page.locator(".museum-bottom-nav a").all()) {
    await expect(link).toHaveAttribute("href", /build=nokia-n70\.jar/);
  }
  const next = page.locator("[data-museum-next]");
  await next.click();
  await page.waitForURL((url) => url.pathname !== `/museum/${mascotOnlyFire}/`);
  expect(new URL(page.url()).searchParams.get("build")).toBe("nokia-n70.jar");
  await expect(page.locator("[data-museum-filter]")).toHaveText("nokia-n70.jar");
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

test("all builds folds pixel-identical PNG encodings into one exhibit", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/?build=all", { waitUntil: "networkidle" });
  const cards = page.locator('#type-image-png [data-resource-card]', { hasText: "sfire1.png" });
  await expect(cards).toHaveCount(1);
  await expect(page.locator(`#type-image-png [data-resource-sha="b3c93cbef9893bbb00b9f4279f0b854ff75c4f0f6db8e3441517d070a8853cd9"]`)).toHaveCount(0);

  // These source PNGs have different byte hashes and compressed sizes, but
  // decode to the same 256x32 RGBA pixels. Both provenance targets remain on
  // the one visual card, so selecting either phone still opens its own bytes.
  const targets = JSON.parse((await cards.getAttribute("data-resource-targets")) || "{}");
  expect(targets["nokia-n70.jar"]).toBe(n70Fire);
  expect(targets["nokia-6111.jar"]).toBe("b3c93cbef9893bbb00b9f4279f0b854ff75c4f0f6db8e3441517d070a8853cd9");
});

test("cross-format level objects share one card and a build lens picks that build's payload", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/museum/?build=all", { waitUntil: "networkidle" });
  // The Z1 object and both Mascot geometry/atlas tiers are one semantic card;
  // the per-build targets retain every byte-distinct source payload.
  const family = page.locator(`#type-model-level-object [data-resource-sha="${woodTableZ1}"]`);
  await expect(family).toHaveCount(1);
  const targets = JSON.parse((await family.getAttribute("data-resource-targets")) || "{}");
  expect(targets["nokia-n70.jar"]).toBe(woodTableZ1);
  expect(targets["sony-ericsson-k300.jar"]).toBe(woodTableK500);
  expect(targets["sony-ericsson-k750.jar"]).toBe(woodTableK750);
  await expect(page.locator('#type-model-level-object [data-resource-card]')).toHaveCount(63);
  const models = page.locator('#type-model-mascot-mbac [data-resource-card]');
  await expect(models).toHaveCount(38);

  const selector = page.locator("[data-museum-index-build]");
  await selector.selectOption("sony-ericsson-k300.jar");
  await expect(family).toBeVisible();
  expect(await family.locator("a").first().getAttribute("href")).toContain(woodTableK500);
  expect(await family.locator("a").first().getAttribute("href")).toContain("build=sony-ericsson-k300.jar");

  await selector.selectOption("sony-ericsson-k750.jar");
  await expect(family).toBeVisible();
  expect(await family.locator("a").first().getAttribute("href")).toContain(woodTableK750);
  // A build that ships no Mascot models hides the whole group rather than
  // linking cards it does not contain.
  await selector.selectOption("nokia-n70.jar");
  await expect(family).toBeVisible();
  expect(await family.locator("a").first().getAttribute("href")).toContain(woodTableZ1);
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

test("Mascot enemy weapon companions match the equivalent M3G character arms", async ({ page, browserErrors: _browserErrors }) => {
  for (const level of [twoRoomLevelM3g]) {
    await page.goto(`/museum/${level}/`, { waitUntil: "networkidle" });
    const result = await page.evaluate(async () => {
      const exhibit = document.querySelector<HTMLElement>("[data-level-exhibit]");
      const sets = JSON.parse(exhibit?.dataset.placementSets || "[]")
        .filter((set: any) => set.runtime_profile === "mascot");
      const enemies: any[] = [];
      for (const set of sets) {
        const manifest = await (await fetch(set.placement_url)).json();
        for (const section of manifest.sections) {
          enemies.push(...section.enemies);
        }
      }
      const armed = (character: any) =>
        (character.character_components || character.components || []).some((component: any) =>
          component.role === "weapon_or_accessory");
      return {
        enemyCount: enemies.length,
        unarmedEnemies: enemies.filter((enemy) => !armed(enemy)),
      };
    });
    expect(result.enemyCount, `${level} should exercise Mascot enemies`).toBeGreaterThan(0);
    expect(result.unarmedEnemies, `${level} contains an enemy missing its M3G-equivalent weapon`).toEqual([]);
  }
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
  await expect(page.locator("[data-viewer-item-name]")).toHaveText("Fort-12 pistol · fire and reload");
  await expect(page).toHaveTitle("Fort-12 pistol · fire and reload · Museum");
  await expect(page.locator("[data-museum-previous]")).toHaveAttribute("href", /node=image-6/);
  await expect(page.locator("[data-museum-next]")).toHaveAttribute("href", /node=weapon-1/);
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

  const pageToken = await page.evaluate(() => ((window as any).__g2dPageToken = Math.random()));
  await page.locator("[data-museum-next]").click();
  await expect.poll(() => new URL(page.url()).searchParams.get("node")).toBe("image-5");
  await expect(selector).toHaveValue("image-5");
  await expect(page.locator('[data-g2d-node-panel="image-5"]')).toBeVisible();
  await expect(page.locator("[data-viewer-item-name]")).toHaveText("Aim reticle · target · packed image 5");
  expect(await page.evaluate(() => (window as any).__g2dPageToken)).toBe(pageToken);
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

// `Lights.m3g`: ten JSR-184 lights and no geometry at all.
const lightPalette = "dbdd8302b00dcf6c08ef0f656c4933c82eeb85d2e2aeda983aeb5a95e31232e2";

// The museum lists what can be inspected. A model whose whole node table is
// lights is a table of numbers, which `docs/FORMATS.md` already carries and
// the rooms that place those lights already show; it keeps its catalog entry
// and its provenance, and loses only the exhibit.
test("a geometry-free M3G palette is not an exhibit", async ({ page, browserErrors: _browserErrors }) => {
  // Fetched rather than navigated to: a 404 navigation is a page error, and
  // this suite treats those as failures.
  const response = await page.request.get(`/museum/${lightPalette}/`);
  expect(response.status()).toBe(404);

  await page.goto("/museum/?build=all", { waitUntil: "networkidle" });
  await expect(page.locator(`[data-resource-card][data-resource-sha="${lightPalette}"]`)).toHaveCount(0);
});

test("the Fire1 effect does not repeat its source texture sheet", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto(`/museum/${n70Fire}/?node=effect&build=nokia-n70.jar&test=1`, { waitUntil: "networkidle" });
  await expect(page.locator("details.sprite-source-sheet")).toHaveCount(0);
  await expect(page.locator("[data-texture-viewer]")).toHaveCount(0);
  await expect(page.locator("[data-sprite-animation-toggle]")).toHaveCount(0);
  await expect(page.locator("[data-sprite-animation-speed]")).toHaveCount(0);
  await expect(page.locator("[data-viewer-item-name]")).toHaveText("Fire1");
  await expect(page).toHaveTitle("Fire1 · Museum");
  // Previous leads back into the weapon meshes that precede the effects on the
  // m3g-node shelf, never to this exhibit's own texture card.
  await expect(page.locator("[data-museum-previous]")).not.toHaveAttribute("href", new RegExp(n70Fire));
  const fireUrl = page.url();
  await page.locator("[data-museum-next]").click();
  await page.waitForURL((url) => url.href !== fireUrl, { timeout: 30_000 });
  expect(new URL(page.url()).pathname).toContain(n70Glare);
  await expect.poll(() => new URL(page.url()).searchParams.get("node")).toBe("effect");
  expect(new URL(page.url()).searchParams.get("build")).toBe("nokia-n70.jar");
  await expect(page.locator("[data-viewer-item-name]")).toHaveText("LampGlare1");
  await expect(page.locator("[data-museum-filter]")).toHaveText("nokia-n70.jar");
});

// Previous/Next walk the museum index. The m3g-node shelf lists the three
// weapon meshes and then the three reconstructed effects, so stepping through
// it visits exactly that, and leaves it only at its ends. The walk used to be
// a second sequence over raw resources, which stepped from the last weapon
// straight into the sound files and reached the effects somewhere else.
test("the walk follows the museum index's own shelf order", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto(`/museum/${n70Character}/?node=22&build=nokia-n70.jar&test=1`, { waitUntil: "networkidle" });
  await expect(page.locator("[data-viewer-item-name]")).toHaveText("AK-47");

  const shelf = ["OC-14 Groza", "Enfield L85S", "Fire1", "LampGlare1", "RedGlare"];
  for (const label of shelf) {
    await page.locator("[data-museum-next]").click();
    await expect(page.locator("[data-viewer-item-name]")).toHaveText(label, { timeout: 30_000 });
    expect(new URL(page.url()).searchParams.get("build")).toBe("nokia-n70.jar");
  }
  // Every effect card is the node card, never the bare texture behind it.
  expect(new URL(page.url()).searchParams.get("node")).toBe("effect");

  for (const label of [...shelf].reverse().slice(1)) {
    await page.locator("[data-museum-previous]").click();
    await expect(page.locator("[data-viewer-item-name]")).toHaveText(label, { timeout: 30_000 });
  }
  await page.locator("[data-museum-previous]").click();
  await expect(page.locator("[data-viewer-item-name]")).toHaveText("AK-47", { timeout: 30_000 });
  expect(new URL(page.url()).searchParams.get("node")).toBe("22");
});

// One payload, two cards: the museum lists `sfire1.png` on the image shelf and
// the reconstructed `Fire1` presentation on the m3g-node shelf, so the page
// opens the texture by default and the crossed sprites only under its node.
test("an effect texture opens as its own png and as the reconstructed effect", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto(`/museum/${n70Fire}/?test=1`, { waitUntil: "networkidle" });
  await expect(page.locator("[data-texture-viewer]")).toHaveCount(1);
  await expect(page.locator("[data-rust-viewer]")).toHaveCount(0);
  // The bare URL is the image card's own address and stays that way.
  expect(new URL(page.url()).searchParams.get("node")).toBeNull();

  await page.goto(`/museum/${n70Fire}/?node=effect&test=1`, { waitUntil: "networkidle" });
  await expect(page.locator("[data-rust-viewer]")).toHaveCount(1);
  await expect(page.locator("[data-texture-viewer]")).toHaveCount(0);
  await expect(page.locator("[data-viewer-item-name]")).toHaveText("Fire1");
});

test("a build choice survives a level change", async ({ page, browserErrors: _browserErrors }) => {
  // `?objects=<payload>` is the authoritative identity of the exact resident
  // build on screen. New selector URLs also carry its archive lens, but an
  // objects-only URL remains a valid durable/legacy link. A payload id means
  // nothing in another level, so the level selector has to resolve it back to
  // an archive -- the one name that means the same in every level.
  //
  // Driven through the URL rather than the viewer, so it holds without a GPU
  // adapter: `?objects=` is the authoritative half of the state an in-page
  // switch leaves behind.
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
