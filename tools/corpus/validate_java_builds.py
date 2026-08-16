#!/usr/bin/env python3
"""Validate the curated multi-build Java preservation model."""

from __future__ import annotations

import argparse
import collections
import re
import sqlite3
import tomllib
from collections import Counter
from dataclasses import dataclass
from pathlib import Path

from analyze_java_variants import load_build_trees


ROOT = Path(__file__).resolve().parents[2]
LANGUAGES = {"en", "ru", "cz"}
ORIENTATIONS = {"portrait", "landscape"}
CANVAS_EVIDENCE = {"full-screen-assets", "device-documented"}
# Full-screen UI images are named /i<n>.png and loaded by ResourceManager. Their
# most common size is the canvas the build actually draws, which is not always
# the handset's screen: the M4410 and E398 builds draw 176x208 on a 176x220
# device. Anything smaller than this is a sprite, not a screen.
MINIMUM_CANVAS_EDGE = 128
FULL_SCREEN_IMAGE = re.compile(r"i\d+\.png")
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


def derive_canvas_sizes(resources: Path) -> dict[str, tuple[int, int]]:
    """Archive -> the canvas size its full-screen UI images agree on.

    Builds with no full-screen asset (the LG C1100 pair ships nothing larger
    than a 246x146 banner) are absent from the result and must declare
    `canvas_evidence = "device-documented"` instead.
    """
    if not resources.exists():
        return {}
    connection = sqlite3.connect(f"file:{resources}?mode=ro", uri=True)
    try:
        rows = connection.execute(
            """SELECT b.archive, o.path, r.width, r.height
               FROM occurrences o
               JOIN builds b ON b.id=o.build_id
               JOIN resources r ON r.id=o.resource_id
               WHERE r.kind='image/png' AND r.width IS NOT NULL"""
        ).fetchall()
    finally:
        connection.close()

    counts: dict[str, collections.Counter] = collections.defaultdict(
        collections.Counter
    )
    for archive, path, width, height in rows:
        if FULL_SCREEN_IMAGE.fullmatch(path):
            counts[archive][(width, height)] += 1

    derived: dict[str, tuple[int, int]] = {}
    for archive, sizes in counts.items():
        (width, height), _ = max(
            sizes.items(), key=lambda item: (item[1], item[0][0] * item[0][1])
        )
        if width >= MINIMUM_CANVAS_EDGE and height >= MINIMUM_CANVAS_EDGE:
            derived[archive] = (width, height)
    return derived


def validate_archive_names(builds: list[dict]) -> None:
    """Every archive is named `<device>_<language>` and keeps its collected name.

    The pair is unique across the corpus, so the name needs no disambiguating
    hash and the website can spend it directly as a URL. `_originals/` is not
    version controlled, so `collected_as` is the only surviving record of the
    curatorial filename each payload arrived under.
    """
    collected_counts: Counter[str] = Counter()
    for build in builds:
        archive = build["archive"]
        # A JAR nested in a collected ZIP keeps its own name: renaming it would
        # mean repackaging the archive, which would not preserve the payload.
        outer = archive.split("::", 1)[0]
        stem, _, extension = outer.rpartition(".")
        expected = f"{build.get('device')}_{build.get('language')}"
        if stem != expected:
            raise ValueError(
                f"{archive}: archive must be named {expected}.{extension}"
            )
        collected = build.get("collected_as")
        if not collected:
            raise ValueError(f"{archive}: missing collected_as provenance")
        collected_counts[collected] += 1
    reused = sorted(name for name, count in collected_counts.items() if count != 1)
    if reused:
        raise ValueError(f"collected_as must identify one payload each: {reused}")


def validate(
    database: Path, manifest_path: Path, java_root: Path, resources: Path
) -> ValidationSummary:
    canvas_sizes = derive_canvas_sizes(resources)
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

    validate_archive_names(builds)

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

        width = build.get("canvas_width")
        height = build.get("canvas_height")
        if not isinstance(width, int) or not isinstance(height, int):
            raise ValueError(f"{archive}: missing canvas_width/canvas_height")
        if width < MINIMUM_CANVAS_EDGE or height < MINIMUM_CANVAS_EDGE:
            raise ValueError(f"{archive}: canvas {width}x{height} is implausibly small")
        orientation = build.get("orientation")
        if orientation not in ORIENTATIONS:
            raise ValueError(f"{archive}: invalid orientation")
        expected_orientation = "landscape" if width > height else "portrait"
        if orientation != expected_orientation:
            raise ValueError(
                f"{archive}: orientation {orientation!r} disagrees with "
                f"{width}x{height}"
            )
        evidence = build.get("canvas_evidence")
        if evidence not in CANVAS_EVIDENCE:
            raise ValueError(f"{archive}: invalid canvas_evidence")
        observed = canvas_sizes.get(archive)
        if evidence == "full-screen-assets":
            if observed is None:
                raise ValueError(
                    f"{archive}: claims asset-derived canvas but ships no "
                    f"full-screen image"
                )
            if observed != (width, height):
                raise ValueError(
                    f"{archive}: declared canvas {width}x{height} disagrees with "
                    f"the {observed[0]}x{observed[1]} full-screen assets"
                )
        elif observed is not None:
            raise ValueError(
                f"{archive}: canvas is documented-only but full-screen assets "
                f"show {observed[0]}x{observed[1]}"
            )
        expected_balance_profile = None
        if expected_lineage == "m3g":
            expected_balance_profile = (
                "m3g-czech-n70"
                if archive == "nokia-n70_cz.jar"
                else "m3g"
            )
        elif expected_lineage == "custom-se":
            expected_balance_profile = "mascot"
        if build.get("balance_profile") != expected_balance_profile:
            raise ValueError(
                f"{archive}: expected balance_profile "
                f"{expected_balance_profile!r}"
            )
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
        "--database", type=Path, default=ROOT / "_reference/java-symbols.sqlite3"
    )
    parser.add_argument(
        "--manifest", type=Path, default=ROOT / "java/reconstruction/builds.toml"
    )
    parser.add_argument(
        "--java-root", type=Path, default=ROOT / "java/reconstruction"
    )
    parser.add_argument(
        "--resources", type=Path, default=ROOT / "_reference/resources.sqlite3"
    )
    arguments = parser.parse_args()
    summary = validate(
        arguments.database,
        arguments.manifest,
        arguments.java_root,
        arguments.resources,
    )
    print(
        f"validated {summary.build_count} build occurrences in "
        f"{summary.lineage_count} lineages; {summary.exact_class_tree_count} exact and "
        f"{summary.shape_class_tree_count} normalized class trees"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
