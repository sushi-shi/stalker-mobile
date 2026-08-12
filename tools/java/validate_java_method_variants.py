#!/usr/bin/env python3
"""Validate a reviewed method-variant ledger against original bytecode."""

from __future__ import annotations

import argparse
import hashlib
import sqlite3
import tomllib
from collections import defaultdict
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
CLASSIFICATIONS = {
    "common-semantic-with-policy",
    "lineage-adapter",
    "device-policy",
    "content-balance-policy",
    "localization-policy",
    "symbol-layout-adapter",
}


def archive_set_sha256(archives: list[str]) -> str:
    payload = "".join(f"{archive}\n" for archive in sorted(archives))
    return hashlib.sha256(payload.encode("utf-8")).hexdigest()


def validate(database: Path, ledger_path: Path) -> tuple[int, int, int, int, int]:
    with ledger_path.open("rb") as stream:
        ledger = tomllib.load(stream)
    if ledger.get("schema_version") != 1:
        raise ValueError(f"{ledger_path}: unsupported schema_version")

    owner = ledger.get("owner", {})
    internal_name = owner.get("internal_name")
    lineages = owner.get("lineages", [])
    if not internal_name or not lineages or len(lineages) != len(set(lineages)):
        raise ValueError(f"{ledger_path}: invalid owner selection")

    placeholders = ",".join("?" for _ in lineages)
    connection = sqlite3.connect(f"file:{database}?mode=ro", uri=True)
    try:
        rows = connection.execute(
            f"""SELECT b.archive, m.ordinal, m.obfuscated_name, m.descriptor,
                       m.shape_sha256
                FROM methods m
                JOIN classes c ON c.id=m.class_id
                JOIN builds b ON b.id=c.build_id
                WHERE c.internal_name=? AND b.lineage IN ({placeholders})
                ORDER BY b.archive, m.ordinal""",
            (internal_name, *lineages),
        ).fetchall()
    finally:
        connection.close()

    by_build: dict[str, dict[int, tuple[str, str, str]]] = defaultdict(dict)
    by_ordinal: dict[int, list[tuple[str, str, str, str]]] = defaultdict(list)
    for archive, ordinal, raw_name, descriptor, shape_sha256 in rows:
        if shape_sha256 is None:
            raise ValueError(
                f"{ledger_path}: {archive} ordinal {ordinal} has no method shape"
            )
        if ordinal in by_build[archive]:
            raise ValueError(f"{ledger_path}: duplicate {archive} ordinal {ordinal}")
        by_build[archive][ordinal] = (raw_name, descriptor, shape_sha256)
        by_ordinal[ordinal].append((archive, raw_name, descriptor, shape_sha256))

    expected_builds = owner.get("expected_builds")
    expected_methods = owner.get("expected_methods_per_build")
    if len(by_build) != expected_builds:
        raise ValueError(
            f"{ledger_path}: expected {expected_builds} builds, found {len(by_build)}"
        )
    for archive, methods in by_build.items():
        if len(methods) != expected_methods:
            raise ValueError(
                f"{ledger_path}: {archive} expected {expected_methods} methods, "
                f"found {len(methods)}"
            )

    common_ordinals = owner.get("common_exact_ordinals", [])
    if len(common_ordinals) != len(set(common_ordinals)):
        raise ValueError(f"{ledger_path}: duplicate common ordinal")
    varying_entries = ledger.get("methods", [])
    varying_ordinals = [entry.get("ordinal") for entry in varying_entries]
    if len(varying_ordinals) != len(set(varying_ordinals)):
        raise ValueError(f"{ledger_path}: duplicate varying ordinal")
    declared_ordinals = set(common_ordinals) | set(varying_ordinals)
    if set(common_ordinals) & set(varying_ordinals):
        raise ValueError(f"{ledger_path}: ordinal is both common and varying")
    if declared_ordinals != set(by_ordinal):
        raise ValueError(
            f"{ledger_path}: method ordinal coverage mismatch; "
            f"missing={sorted(set(by_ordinal) - declared_ordinals)}, "
            f"extra={sorted(declared_ordinals - set(by_ordinal))}"
        )

    total_shapes = 0
    for ordinal in common_ordinals:
        shapes = {row[3] for row in by_ordinal[ordinal]}
        if len(shapes) != 1:
            raise ValueError(
                f"{ledger_path}: common ordinal {ordinal} has {len(shapes)} shapes"
            )
        total_shapes += 1

    for entry in varying_entries:
        ordinal = entry["ordinal"]
        semantic_name = entry.get("semantic_name")
        if not semantic_name or not entry.get("evidence"):
            raise ValueError(f"{ledger_path}: ordinal {ordinal} lacks semantic evidence")
        rows_for_method = by_ordinal[ordinal]
        raw_names = {row[1] for row in rows_for_method}
        descriptors = {row[2] for row in rows_for_method}
        if raw_names != {entry.get("obfuscated_name")}:
            raise ValueError(f"{ledger_path}: ordinal {ordinal} raw name mismatch")
        if descriptors != {entry.get("descriptor")}:
            raise ValueError(f"{ledger_path}: ordinal {ordinal} descriptor mismatch")

        actual_groups: dict[str, list[str]] = defaultdict(list)
        for archive, _raw_name, _descriptor, shape_sha256 in rows_for_method:
            actual_groups[shape_sha256].append(archive)
        shapes = entry.get("shapes", [])
        declared_hashes = [shape.get("shape_sha256") for shape in shapes]
        if len(declared_hashes) != len(set(declared_hashes)):
            raise ValueError(f"{ledger_path}: ordinal {ordinal} duplicates a shape")
        if set(declared_hashes) != set(actual_groups):
            raise ValueError(f"{ledger_path}: ordinal {ordinal} shape set mismatch")
        for shape in shapes:
            digest = shape["shape_sha256"]
            archives = actual_groups[digest]
            if shape.get("classification") not in CLASSIFICATIONS:
                raise ValueError(
                    f"{ledger_path}: ordinal {ordinal} has invalid classification"
                )
            if not shape.get("policy") or not shape.get("evidence"):
                raise ValueError(
                    f"{ledger_path}: ordinal {ordinal} shape lacks policy evidence"
                )
            if shape.get("archive_count") != len(archives):
                raise ValueError(
                    f"{ledger_path}: ordinal {ordinal} shape archive count mismatch"
                )
            if shape.get("archives_sha256") != archive_set_sha256(archives):
                raise ValueError(
                    f"{ledger_path}: ordinal {ordinal} shape archive set changed"
                )
        total_shapes += len(shapes)

    expected_shapes = owner.get("expected_distinct_method_shapes")
    if total_shapes != expected_shapes:
        raise ValueError(
            f"{ledger_path}: expected {expected_shapes} distinct shapes, "
            f"accounted for {total_shapes}"
        )
    return (
        len(by_build),
        len(by_ordinal),
        len(common_ordinals),
        len(varying_entries),
        total_shapes,
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--database", type=Path, default=ROOT / "_reference/java-symbols.sqlite3"
    )
    parser.add_argument(
        "--ledger",
        type=Path,
        default=ROOT / "java/reconstruction/variants/game-state.toml",
    )
    arguments = parser.parse_args()
    builds, methods, common, varying, shapes = validate(
        arguments.database, arguments.ledger
    )
    print(
        f"validated {builds} builds, {methods} method ordinals, "
        f"{common} common methods, {varying} varying methods, and {shapes} shapes"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
