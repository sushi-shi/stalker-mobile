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
 * Case-insensitive natural order, repeating the exporter's `compare_natural`.
 *
 * `numeric` is what keeps the recovered `l0`…`l16` levels in map order: without
 * it the collator reads the names as text and lists `l1, l10, …, l16, l2`.
 *
 * Only listings use this. Picking *which* basename names a payload stays on
 * `compareText`, because that choice is an identity the version families group
 * by rather than a presentation order.
 */
function compareNatural(left: string, right: string): number {
  const collate: Intl.CollatorOptions = { numeric: true };
  const folded = left
    .toLocaleLowerCase("en")
    .localeCompare(right.toLocaleLowerCase("en"), "en", collate);
  return folded || left.localeCompare(right, "en", collate);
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

/**
 * Whether a resource is shown as a museum exhibit, i.e. whether
 * `/museum/<sha256>/` exists for it.
 *
 * One owner: the museum index, the museum routes, and every card that decides
 * where to link read this. Sixteen catalogued payloads answer `false` -- build
 * manifests, the `objects` registries, the Mascot `.mtra` tracks, and one
 * zero-byte file -- and they are presented where they belong instead: on the
 * build page that ships them, and on the model and level pages they drive.
 */
export function isExhibit(resource: ResourceRecord): boolean {
  return resource.render_status !== "metadata_only" || resource.kind.startsWith("model/");
}

/**
 * The texture atlas a model addresses, as `[width, height]`.
 *
 * Read from the shipped atlas' own header, which is the evidence that
 * separates the two payloads of every Mascot model name: identical geometry
 * whose texture coordinates index either a 196x196 or a 256x256 atlas.
 */
export function textureAtlasSize(resource: ResourceRecord): [number, number] | null {
  for (const set of resource.texture_sets) {
    for (const texture of set.textures) {
      if (texture.width && texture.height) return [texture.width, texture.height];
    }
  }
  return null;
}

/** `"256x256 atlas"`, or null when the resource addresses no sized atlas. */
export function textureAtlasLabel(resource: ResourceRecord): string | null {
  const size = textureAtlasSize(resource);
  return size ? `${size[0]}×${size[1]} atlas` : null;
}

/** Every build that ships a resource, in stable order. */
export function resourceArchives(resource: ResourceRecord): string[] {
  return [...new Set(resource.occurrences.map((occurrence) => occurrence.archive))].sort(compareText);
}

/**
 * One entry per named model, holding every byte-distinct payload of that name.
 *
 * Purely presentational: the catalog still carries all 616 payloads and every
 * occurrence, and each payload keeps its own museum page. Grouping only stops
 * the listing from showing all 82 Mascot models twice, once per texture atlas.
 * The preferred payload is the one addressing the largest atlas, so a visitor
 * meets the highest-resolution surviving variant first.
 */
export interface ModelFamily {
  key: string;
  preferred: ResourceRecord;
  variants: ResourceRecord[];
  /** Which payload each build ships, so a build lens can retarget the link. */
  buildTargets: Record<string, string>;
}

export function modelFamilies(resources: ResourceRecord[]): ModelFamily[] {
  const families = new Map<string, ResourceRecord[]>();
  for (const resource of resources) {
    const key = resourceVersionKey(resource);
    families.set(key, [...(families.get(key) ?? []), resource]);
  }
  return [...families].map(([key, variants]) => {
    const ordered = [...variants].sort((left, right) => {
      const leftSize = textureAtlasSize(left);
      const rightSize = textureAtlasSize(right);
      const leftArea = leftSize ? leftSize[0] * leftSize[1] : 0;
      const rightArea = rightSize ? rightSize[0] * rightSize[1] : 0;
      return rightArea - leftArea || compareResources(left, right);
    });
    const buildTargets: Record<string, string> = {};
    for (const variant of ordered) {
      for (const archive of resourceArchives(variant)) buildTargets[archive] = variant.sha256;
    }
    return { key, preferred: ordered[0], variants: ordered, buildTargets };
  });
}

/** Canonical website order: resource type, human-visible filename, then hash. */
export function compareResources(left: ResourceRecord, right: ResourceRecord): number {
  return compareText(left.kind, right.kind)
    || compareNatural(displayName(left), displayName(right))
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
