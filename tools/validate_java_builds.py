#!/usr/bin/env python3
"""Validate the curated multi-build Java preservation model."""

from __future__ import annotations

import argparse
import sqlite3
import tomllib
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

from analyze_java_variants import load_build_trees


ROOT = Path(__file__).resolve().parents[1]
LANGUAGES = {"en", "ru", "cz", "unprefixed"}
REVIEW_STATUSES = {
    "fingerprinted",
    "lineage-reference",
    "semantic-reference",
    "canonical-baseline",
    "intentional-alias",
}


@dataclass(frozen=True)
class ValidationSummary:
    build_count: int
    lineage_count: int
    exact_class_tree_count: int
    shape_class_tree_count: int


def validate(
    database: Path, manifest_path: Path, java_root: Path
) -> ValidationSummary:
    with manifest_path.open("rb") as stream:
        manifest = tomllib.load(stream)
    if manifest.get("schema_version") != 1:
        raise ValueError("unsupported or missing build-manifest schema_version")

    lineages = manifest.get("lineages", [])
    lineage_by_id = {lineage.get("id"): lineage for lineage in lineages}
    if len(lineage_by_id) != len(lineages) or None in lineage_by_id:
        raise ValueError("lineage IDs must be present and unique")

    connection = sqlite3.connect(f"file:{database}?mode=ro", uri=True)
    try:
        catalog_rows = connection.execute(
            "SELECT archive, sha256, lineage FROM builds ORDER BY archive"
        ).fetchall()
    finally:
        connection.close()
    catalog = {archive: (sha256, lineage) for archive, sha256, lineage in catalog_rows}
    catalog_lineages = {lineage for _, lineage in catalog.values()}
    if set(lineage_by_id) != catalog_lineages:
        raise ValueError(
            f"manifest lineages {sorted(lineage_by_id)} do not match catalog "
            f"{sorted(catalog_lineages)}"
        )

    builds = manifest.get("builds", [])
    archive_counts = Counter(build.get("archive") for build in builds)
    duplicates = sorted(archive for archive, count in archive_counts.items() if count != 1)
    if duplicates:
        raise ValueError(f"build archives must occur exactly once: {duplicates}")
    manifest_archives = set(archive_counts)
    if manifest_archives != set(catalog):
        missing = sorted(set(catalog) - manifest_archives)
        extra = sorted(manifest_archives - set(catalog))
        raise ValueError(f"build coverage mismatch; missing={missing}, extra={extra}")

    build_by_archive = {}
    for build in builds:
        archive = build["archive"]
        expected_sha256, expected_lineage = catalog[archive]
        if build.get("sha256") != expected_sha256:
            raise ValueError(f"{archive}: JAR hash does not match the catalog")
        if build.get("lineage") != expected_lineage:
            raise ValueError(f"{archive}: lineage does not match the catalog")
        if build.get("language") not in LANGUAGES:
            raise ValueError(f"{archive}: invalid or missing language policy")
        if not build.get("device"):
            raise ValueError(f"{archive}: missing device policy")
        if build.get("review_status") not in REVIEW_STATUSES:
            raise ValueError(f"{archive}: invalid review_status")
        build_by_archive[archive] = build

    baseline = manifest.get("canonical_baseline")
    semantic_reference = manifest.get("semantic_reference")
    if baseline not in build_by_archive:
        raise ValueError("canonical_baseline is not a cataloged build")
    if semantic_reference not in build_by_archive:
        raise ValueError("semantic_reference is not a cataloged build")
    if build_by_archive[baseline]["review_status"] != "canonical-baseline":
        raise ValueError("canonical_baseline build must have canonical-baseline status")
    if build_by_archive[semantic_reference]["review_status"] != "semantic-reference":
        raise ValueError("semantic_reference build must have semantic-reference status")
    if not manifest.get("baseline_evidence"):
        raise ValueError("baseline choice needs explicit evidence")

    for lineage_id, lineage in lineage_by_id.items():
        representative = lineage.get("representative")
        if representative not in build_by_archive:
            raise ValueError(f"{lineage_id}: representative is not cataloged")
        if build_by_archive[representative]["lineage"] != lineage_id:
            raise ValueError(f"{lineage_id}: representative belongs to another lineage")
        source_layers = lineage.get("source_layers", [])
        if not source_layers or source_layers[0] != "common":
            raise ValueError(f"{lineage_id}: source layers must begin with common")
        if len(source_layers) != len(set(source_layers)):
            raise ValueError(f"{lineage_id}: duplicate source layer")
        for source_layer in source_layers:
            if not (java_root / source_layer).is_dir():
                raise ValueError(
                    f"{lineage_id}: source layer {source_layer!r} does not exist"
                )

    # Preserve the one known same-payload device alias as two provenance rows.
    alias_builds = [
        build for build in builds if build["review_status"] == "intentional-alias"
    ]
    if len(alias_builds) != 2 or len({build["sha256"] for build in alias_builds}) != 1:
        raise ValueError("intentional Motorola alias pair is missing or no longer exact")

    trees = load_build_trees(database)
    exact_tree_count = len({(tree.lineage, tree.exact_sha256) for tree in trees})
    shape_tree_count = len({(tree.lineage, tree.shape_sha256) for tree in trees})
    return ValidationSummary(
        build_count=len(builds),
        lineage_count=len(lineages),
        exact_class_tree_count=exact_tree_count,
        shape_class_tree_count=shape_tree_count,
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--database", type=Path, default=ROOT / "reference/java-symbols.sqlite3"
    )
    parser.add_argument(
        "--manifest", type=Path, default=ROOT / "preservation/builds.toml"
    )
    parser.add_argument(
        "--java-root", type=Path, default=ROOT / "preservation/java"
    )
    arguments = parser.parse_args()
    summary = validate(arguments.database, arguments.manifest, arguments.java_root)
    print(
        f"validated {summary.build_count} build occurrences in "
        f"{summary.lineage_count} lineages; {summary.exact_class_tree_count} exact and "
        f"{summary.shape_class_tree_count} normalized class trees"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
