import fs from "node:fs";
import type { BuildRecord, CatalogV1, ResourceRecord } from "./types";

const catalogPath = new URL("../../_public/generated/catalog-v1.json", import.meta.url);

export function loadCatalog(): CatalogV1 {
  const catalog = JSON.parse(fs.readFileSync(catalogPath, "utf8")) as CatalogV1;
  catalog.resources.sort(compareResources);
  catalog.builds.sort((left, right) => compareText(left.archive, right.archive));
  return catalog;
}

function compareText(left: string, right: string): number {
  const folded = left.toLocaleLowerCase("en").localeCompare(right.toLocaleLowerCase("en"), "en");
  return folded || left.localeCompare(right, "en");
}

/**
 * The URL a build's page lives at: `nokia-n70_ru.jar` becomes `nokia-n70-ru`.
 *
 * Archives are named `<device>_<language>`, a pair `builds.toml` proves unique
 * across the corpus, so the slug needs neither the extension nor a
 * disambiguating hash. A build collected inside a ZIP is identified by that
 * ZIP, not by the JAR nested in it, which keeps its collected name. The
 * SHA-256 stays on the page itself, which is where provenance belongs.
 */
export function buildSlug(build: BuildRecord): string {
  return build.archive
    .split("::")[0]
    .replace(/\.[^.]+$/, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
}

/**
 * Every build's slug, refusing to return a set that contains a collision.
 *
 * Astro emits one route per returned param, so two builds sharing a slug would
 * quietly drop a payload out of the archive. Checking here fails the site build
 * instead, the moment a future device/language pair folds onto an existing one.
 */
export function buildSlugs(builds: BuildRecord[]): Map<string, BuildRecord> {
  const slugs = new Map<string, BuildRecord>();
  for (const build of builds) {
    const slug = buildSlug(build);
    if (!slug) throw new Error(`${build.archive} has an empty build slug`);
    const claimed = slugs.get(slug);
    if (claimed) {
      throw new Error(
        `build slug ${slug} is claimed by both ${claimed.archive} and ${build.archive}`,
      );
    }
    slugs.set(slug, build);
  }
  return slugs;
}

export function displayName(resource: ResourceRecord): string {
  const names = resource.occurrences
    .map((occurrence) => occurrence.path.split("/").filter(Boolean).at(-1))
    .filter((name): name is string => Boolean(name))
    .sort(compareText);
  return names[0] ?? resource.sha256.slice(0, 12);
}

/** Stable family key for byte-distinct versions of the same named resource. */
export function resourceVersionKey(resource: ResourceRecord): string {
  return `${resource.kind}:${displayName(resource).toLocaleLowerCase("en")}`;
}

/** Canonical website order: resource type, human-visible filename, then hash. */
export function compareResources(left: ResourceRecord, right: ResourceRecord): number {
  return compareText(left.kind, right.kind)
    || compareText(displayName(left), displayName(right))
    || left.sha256.localeCompare(right.sha256, "en");
}

export function kindLabel(kind: string): string {
  return kind
    .replace("custom/", "")
    .replace("model/", "")
    .replace("audio/", "")
    .replace("image/", "")
    .replaceAll("-", " ");
}

export function assetUrl(path: string | null, base: string): string | null {
  if (!path) return null;
  return `${base}${path}`.replace(/([^:]\/)\/+/g, "$1");
}

export function formatBytes(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  if (bytes < 1024 * 1024) return `${(bytes / 1024).toFixed(1)} KiB`;
  return `${(bytes / 1024 / 1024).toFixed(1)} MiB`;
}
