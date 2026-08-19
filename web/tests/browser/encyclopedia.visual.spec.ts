import { test, expect } from "./helpers";

/**
 * The CPU reference renderer's own pixels, shown in a real browser.
 *
 * `/archive/resources/` and the persistent fallback beside the live viewer
 * were removed. The exported native snapshots remain museum payloads, so open
 * those PNGs directly and keep their renderer pixels under the same goldens.
 */
const snapshots = {
  lamp: "d81060af7522cfcfa60a9091e0337d8b1c8493b1b75383f7b39806c905f55feb",
  industryBuilding: "d598de3eda2f0c2536e0be4968e70c21a14117b5e726201306fab82ec31a79db",
  fire: "e29d46ba73e76f0856cb81304beba599296f35b13319da498ee7b1d0ee7a319c",
} as const;

for (const [name, sha256] of Object.entries(snapshots)) {
  test(`${name} museum snapshot preserves native renderer pixels`, async ({ page, browserErrors: _browserErrors }) => {
    await page.goto(`/generated/derived/${sha256}/snapshot-set-0.png`, { waitUntil: "networkidle" });
    const image = page.locator("img");
    await expect(image).toBeVisible();
    await expect(image).toHaveScreenshot(`encyclopedia-${name}.png`);
  });
}
