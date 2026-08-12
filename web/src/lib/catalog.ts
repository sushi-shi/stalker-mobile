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

export function buildSlug(build: BuildRecord): string {
  const name = build.archive
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-|-$/g, "");
  return `${name}-${build.sha256.slice(0, 8)}`;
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
