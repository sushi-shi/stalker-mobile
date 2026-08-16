import { test, expect } from "./helpers";

/**
 * Build pages are addressed by the archive's own `<device>_<language>` name.
 *
 * `builds.toml` proves that pair unique across all 46 payloads, so the URL
 * carries no disambiguating hash. These tests are what makes that claim
 * load-bearing: a future payload whose device/language folds onto an existing
 * one fails here rather than quietly overwriting another build's page.
 */

const READABLE_SLUG = /^[a-z0-9]+(-[a-z0-9]+)*$/;
const TRAILING_HASH = /-[0-9a-f]{8}$/;

async function buildLinks(page: import("@playwright/test").Page) {
  await page.goto("/archive/builds/", { waitUntil: "domcontentloaded" });
  return page.locator(".build-table tbody a[data-build-page]");
}

test("every build page has a distinct, readable, hash-free URL", async ({ page, browserErrors: _browserErrors }) => {
  const links = await buildLinks(page);
  await expect(links).toHaveCount(46);

  const slugs = await links.evaluateAll((anchors) =>
    anchors.map((anchor) => new URL((anchor as HTMLAnchorElement).href).pathname.split("/").filter(Boolean).at(-1) ?? ""),
  );

  expect(new Set(slugs).size, `build slugs collide: ${slugs.join(", ")}`).toBe(slugs.length);
  for (const slug of slugs) {
    expect(slug, "slug should be readable lowercase words").toMatch(READABLE_SLUG);
    expect(slug, "slug should not carry a hash suffix").not.toMatch(TRAILING_HASH);
  }
  expect(slugs).toContain("nokia-n70-ru");
  expect(slugs).toContain("nokia-6630-en");
  // Collected inside a ZIP; the URL names the build, not the nested JAR.
  expect(slugs).toContain("nokia-e50-ru");
});

test("the readable URL resolves and the payload's SHA-256 stays on the page", async ({ page, browserErrors: _browserErrors }) => {
  await page.goto("/archive/builds/nokia-n70-ru/", { waitUntil: "domcontentloaded" });
  await expect(page.locator("h1")).toHaveText("nokia-n70_ru.jar");
  await expect(page.locator(".metadata")).toContainText(
    "6cee6edeff457c3ee89339e148ca02b07b2e84e789c0fe457560ab1ac80346c9",
  );
});
