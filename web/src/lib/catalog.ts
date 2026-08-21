import fs from "node:fs";
import type { BuildRecord, CatalogV1, DerivedAsset, ResourceRecord } from "./types";

const catalogPath = new URL("../../_public/generated/catalog-v1.json", import.meta.url);

export interface MuseumSyntheticNode {
  userId: number | string;
  label: string;
  eyebrow?: string;
  kind?: string;
  derivative?: DerivedAsset;
}

const M3G_EFFECT_LABELS = new Map<string, readonly [string, string]>([
  ["sfire1.png", ["Fire1", "M3G effect · animated crossed sprites"]],
  ["sglare1.png", ["LampGlare1", "M3G effect · static crossed sprites"]],
  ["sredglare1.png", ["RedGlare", "M3G effect · static crossed sprites"]],
] as const);

export function loadCatalog(): CatalogV1 {
  const catalog = validateCatalog(JSON.parse(fs.readFileSync(catalogPath, "utf8")));
  combineMuseumDeviceBuilds(catalog);
  catalog.resources.sort(compareResources);
  catalog.builds.sort((left, right) => compareText(left.archive, right.archive));
  return catalog;
}

function record(value: unknown, label: string): Record<string, unknown> {
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    throw new TypeError(`${label} must be an object`);
  }
  return value as Record<string, unknown>;
}

function array(value: unknown, label: string): unknown[] {
  if (!Array.isArray(value)) throw new TypeError(`${label} must be an array`);
  return value;
}

/** Build-time validation of the Rust exporter/TypeScript catalog boundary. */
function validateCatalog(value: unknown): CatalogV1 {
  const catalog = record(value, "catalog");
  if (catalog.schema_version !== 1) {
    throw new TypeError(`unsupported catalog schema ${String(catalog.schema_version)}`);
  }
  if (catalog.profile !== "full" && catalog.profile !== "safe") {
    throw new TypeError(`invalid catalog profile ${String(catalog.profile)}`);
  }
  array(catalog.builds, "catalog.builds");
  for (const [resourceIndex, rawResource] of array(catalog.resources, "catalog.resources").entries()) {
    const resource = record(rawResource, `catalog.resources[${resourceIndex}]`);
    if (typeof resource.sha256 !== "string" || typeof resource.kind !== "string") {
      throw new TypeError(`catalog.resources[${resourceIndex}] has no string identity`);
    }
    for (const [setIndex, rawSet] of array(
      resource.level_object_sets,
      `catalog.resources[${resourceIndex}].level_object_sets`,
    ).entries()) {
      const set = record(rawSet, `level_object_sets[${setIndex}]`);
      array(set.enemy_archetypes, `level_object_sets[${setIndex}].enemy_archetypes`);
      for (const [objectIndex, rawObject] of array(set.objects, `level_object_sets[${setIndex}].objects`).entries()) {
        const object = record(rawObject, `level_object_sets[${setIndex}].objects[${objectIndex}]`);
        array(object.material_textures, `level object ${objectIndex}.material_textures`);
        array(object.character_components, `level object ${objectIndex}.character_components`);
      }
    }
  }
  record(catalog.counts, "catalog.counts");
  return catalog as unknown as CatalogV1;
}

/**
 * Museum-facing identity of one device build.
 *
 * The research catalog keeps all 46 source archives distinct. The museum is
 * a view of phones rather than localization packages, so its build lens folds
 * `_ru`/`_en`/`_cz` siblings (including JARs recovered from ZIP containers)
 * into one `<vendor>-<device>.jar` identity. Byte-distinct localized payloads
 * remain separate resources inside that identity.
 */
export function museumBuildArchive(archive: string): string {
  const nested = archive.match(/::Stalker_(?:ru|en|cz|be|pl|uk)_nok([a-z0-9-]+)\.jar$/i);
  if (nested) return `nokia-${nested[1].toLocaleLowerCase("en")}.jar`;
  return archive.replace(/_(?:ru|en|cz|be|pl|uk)\.jar$/i, ".jar");
}

function canonicalArchives(archives: string[]): string[] {
  return [...new Set(archives.map(museumBuildArchive))].sort(compareText);
}

function preferredBuild(builds: BuildRecord[]): BuildRecord {
  const languageRank = (archive: string) => {
    if (/(?:_|Stalker_)ru(?:\.jar|_)/i.test(archive)) return 0;
    if (/(?:_|Stalker_)en(?:\.jar|_)/i.test(archive)) return 1;
    return 2;
  };
  return [...builds].sort((left, right) =>
    languageRank(left.archive) - languageRank(right.archive)
    || compareText(left.archive, right.archive))[0];
}

function combineMuseumDeviceBuilds(catalog: CatalogV1): void {
  const sourceNames = catalog.builds.map((build) => build.archive);
  const groups = new Map<string, BuildRecord[]>();
  for (const build of catalog.builds) {
    const archive = museumBuildArchive(build.archive);
    groups.set(archive, [...(groups.get(archive) ?? []), build]);
  }

  for (const resource of catalog.resources) {
    // A byte-identical path occurring in several language packages is one
    // museum item. A byte-distinct payload lives in another ResourceRecord and
    // therefore survives this per-resource collapse as a selectable variant.
    resource.occurrences = [...new Map(resource.occurrences.map((occurrence) => {
      const canonical = { ...occurrence, archive: museumBuildArchive(occurrence.archive) };
      return [`${canonical.archive}\0${canonical.path}`, canonical] as const;
    })).values()];
    resource.texture_sets.forEach((set) => { set.archives = canonicalArchives(set.archives); });
    resource.character_skin_sets.forEach((set) => { set.archives = canonicalArchives(set.archives); });
    resource.sprite_atlas_sets.forEach((set) => { set.archives = canonicalArchives(set.archives); });
    resource.level_object_sets.forEach((set) => { set.archives = canonicalArchives(set.archives); });
    resource.model_nodes.forEach((node) => {
      node.usage.archives = canonicalArchives(node.usage.archives);
    });
    // Snapshot labels are prose generated from a representative source build;
    // keep their URLs/IDs intact but present the same device identity as the
    // selector and occurrence lists.
    resource.derivatives.forEach((asset) => {
      for (const source of sourceNames) {
        asset.label = asset.label.replaceAll(source, museumBuildArchive(source));
      }
    });
  }

  catalog.builds = [...groups].map(([archive, builds]) => {
    const preferred = preferredBuild(builds);
    const resources = catalog.resources.filter((resource) =>
      resource.occurrences.some((occurrence) => occurrence.archive === archive));
    return {
      ...preferred,
      archive,
      class_count: Math.max(...builds.map((build) => build.class_count)),
      resource_count: resources.length,
    };
  });
  catalog.counts.builds = catalog.builds.length;
  catalog.counts.occurrences = catalog.resources.reduce(
    (total, resource) => total + resource.occurrences.length,
    0,
  );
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

export function displayName(resource: ResourceRecord): string {
  const names = resource.occurrences
    .map((occurrence) => occurrence.path.split("/").filter(Boolean).at(-1))
    .filter((name): name is string => Boolean(name))
    .sort(compareText);
  return names[0] ?? resource.sha256.slice(0, 12);
}

/** Synthetic museum exhibits which select one runtime-addressable M3G node. */
export function museumM3gNodes(resource: ResourceRecord): MuseumSyntheticNode[] {
  if (resource.kind === "model/m3g" && resource.character_skin_sets.length > 0) {
    const names = new Map(resource.character_skin_sets.flatMap((set) =>
      set.archetypes.map((option) => [option.weapon_user_id, option.weapon_name] as const)));
    return resource.model_nodes
      .filter((node) => node.kind === "mesh" && node.role === "enemy weapon")
      .map((node) => ({
        userId: node.user_id,
        label: names.get(node.user_id) ?? `Weapon node ${node.user_id}`,
        derivative: resource.derivatives.find((asset) =>
          asset.url.endsWith(`/snapshot-weapon-${node.user_id}.png`)),
      }));
  }
  if (resource.kind !== "image/png") return [];
  const effect = M3G_EFFECT_LABELS.get(displayName(resource).toLocaleLowerCase("en"));
  if (!effect) return [];
  const [label, eyebrow] = effect;
  return [{ userId: "effect", label, eyebrow }];
}

/** Gameplay-equivalent M3G user ID for a standalone Mascot enemy weapon. */
export function museumMascotWeaponNode(resource: ResourceRecord): number | null {
  if (resource.kind !== "model/mascot-mbac") return null;
  switch (displayName(resource).toLocaleLowerCase("en")) {
    case "weap_ak74.mbac": return 22;
    case "weap_groza.mbac": return 23;
    case "weap_l85.mbac": return 24;
    default: return null;
  }
}

/** Image panels stored as individually addressable nodes in one recovered G2D pack. */
export function museumG2dNodes(resource: ResourceRecord): MuseumSyntheticNode[] {
  if (resource.kind !== "custom/g2d") return [];
  return resource.derivatives
    .filter((asset) => asset.kind.startsWith("image/"))
    .map((derivative) => ({
      userId: derivative.url.split("/").at(-1)?.replace(/\.[^.]+$/, "") ?? derivative.id,
      label: derivative.label,
      kind: "custom/g2d",
      derivative,
    }));
}

/** Stable family key for byte-distinct or cross-renderer versions of one resource. */
export function resourceVersionKey(resource: ResourceRecord): string {
  return resource.model_version_family
    ?? `${resource.kind}:${displayName(resource).toLocaleLowerCase("en")}`;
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
