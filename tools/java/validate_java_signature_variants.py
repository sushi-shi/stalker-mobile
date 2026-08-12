#!/usr/bin/env python3
"""Validate class variants whose method sets change between builds.

Ordinal ledgers are appropriate when every build has the same method table.  This
validator instead keys methods by their original name and descriptor, and also
locks optional-method presence.  It is intentionally strict: an added method, a
removed method, a changed body shape, or a changed archive grouping all require a
reviewed ledger update.
"""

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


def method_key(entry: dict[str, object]) -> tuple[str, str]:
    raw_name = entry.get("obfuscated_name")
    descriptor = entry.get("descriptor")
    if not isinstance(raw_name, str) or not isinstance(descriptor, str):
        raise ValueError("method entry lacks an obfuscated name or descriptor")
    return raw_name, descriptor


def validate(
    database: Path, ledger_path: Path
) -> tuple[int, int, int, int, int, int, int]:
    with ledger_path.open("rb") as stream:
        ledger = tomllib.load(stream)
    if ledger.get("schema_version") != 1:
        raise ValueError(f"{ledger_path}: unsupported schema_version")

    owner = ledger.get("owner", {})
    internal_name = owner.get("internal_name")
    lineage = owner.get("lineage")
    if not internal_name or not lineage:
        raise ValueError(f"{ledger_path}: invalid owner selection")

    connection = sqlite3.connect(f"file:{database}?mode=ro", uri=True)
    try:
        rows = connection.execute(
            """SELECT b.archive, m.obfuscated_name, m.descriptor, m.shape_sha256
               FROM methods m
               JOIN classes c ON c.id=m.class_id
               JOIN builds b ON b.id=c.build_id
               WHERE c.internal_name=? AND b.lineage=?
               ORDER BY b.archive, m.ordinal""",
            (internal_name, lineage),
        ).fetchall()
    finally:
        connection.close()

    by_build: dict[str, dict[tuple[str, str], str]] = defaultdict(dict)
    by_signature: dict[tuple[str, str], list[tuple[str, str]]] = defaultdict(list)
    for archive, raw_name, descriptor, shape_sha256 in rows:
        if shape_sha256 is None:
            raise ValueError(
                f"{ledger_path}: {archive} {raw_name}{descriptor} has no shape"
            )
        key = (raw_name, descriptor)
        if key in by_build[archive]:
            raise ValueError(f"{ledger_path}: duplicate {archive} {raw_name}{descriptor}")
        by_build[archive][key] = shape_sha256
        by_signature[key].append((archive, shape_sha256))

    expected_builds = owner.get("expected_builds")
    if len(by_build) != expected_builds:
        raise ValueError(
            f"{ledger_path}: expected {expected_builds} builds, found {len(by_build)}"
        )
    occurrence_count = sum(len(methods) for methods in by_build.values())
    if occurrence_count != owner.get("expected_method_occurrences"):
        raise ValueError(f"{ledger_path}: method occurrence count changed")
    if len(by_signature) != owner.get("expected_distinct_signatures"):
        raise ValueError(f"{ledger_path}: distinct signature count changed")

    common_entries = owner.get("common_exact_signatures", [])
    varying_entries = ledger.get("methods", [])
    common_keys = [method_key(entry) for entry in common_entries]
    varying_keys = [method_key(entry) for entry in varying_entries]
    declared_keys = common_keys + varying_keys
    if len(declared_keys) != len(set(declared_keys)):
        raise ValueError(f"{ledger_path}: duplicate declared method signature")
    if set(declared_keys) != set(by_signature):
        raise ValueError(
            f"{ledger_path}: signature coverage mismatch; "
            f"missing={sorted(set(by_signature) - set(declared_keys))}, "
            f"extra={sorted(set(declared_keys) - set(by_signature))}"
        )

    for entry in common_entries:
        key = method_key(entry)
        rows_for_method = by_signature[key]
        if not entry.get("semantic_name"):
            raise ValueError(f"{ledger_path}: common {key} lacks a semantic name")
        if len(rows_for_method) != expected_builds:
            raise ValueError(f"{ledger_path}: common {key} is not universal")
        if len({shape for _archive, shape in rows_for_method}) != 1:
            raise ValueError(f"{ledger_path}: common {key} is not exact")

    universal_varying = 0
    variant_only = 0
    total_shapes = len(common_entries)
    for entry in varying_entries:
        key = method_key(entry)
        rows_for_method = by_signature[key]
        presence = entry.get("presence")
        expected_presence = (
            "universal" if len(rows_for_method) == expected_builds else "variant-only"
        )
        if presence != expected_presence:
            raise ValueError(
                f"{ledger_path}: {key} presence is {expected_presence}, not {presence}"
            )
        if presence == "universal":
            universal_varying += 1
        else:
            variant_only += 1
        if not entry.get("semantic_name") or not entry.get("evidence"):
            raise ValueError(f"{ledger_path}: {key} lacks semantic evidence")
        if entry.get("archive_count") != len(rows_for_method):
            raise ValueError(f"{ledger_path}: {key} archive count mismatch")
        method_archives = [archive for archive, _shape in rows_for_method]
        if entry.get("archives_sha256") != archive_set_sha256(method_archives):
            raise ValueError(f"{ledger_path}: {key} archive set changed")

        actual_groups: dict[str, list[str]] = defaultdict(list)
        for archive, shape_sha256 in rows_for_method:
            actual_groups[shape_sha256].append(archive)
        shapes = entry.get("shapes", [])
        declared_hashes = [shape.get("shape_sha256") for shape in shapes]
        if len(declared_hashes) != len(set(declared_hashes)):
            raise ValueError(f"{ledger_path}: {key} duplicates a shape")
        if set(declared_hashes) != set(actual_groups):
            raise ValueError(f"{ledger_path}: {key} shape set mismatch")
        for shape in shapes:
            digest = shape["shape_sha256"]
            archives = actual_groups[digest]
            if shape.get("classification") not in CLASSIFICATIONS:
                raise ValueError(f"{ledger_path}: {key} has invalid classification")
            if not shape.get("semantic_name") or not shape.get("policy") or not shape.get("evidence"):
                raise ValueError(f"{ledger_path}: {key} shape lacks semantic policy evidence")
            if shape.get("archive_count") != len(archives):
                raise ValueError(f"{ledger_path}: {key} shape archive count mismatch")
            if shape.get("archives_sha256") != archive_set_sha256(archives):
                raise ValueError(f"{ledger_path}: {key} shape archive set changed")
        total_shapes += len(shapes)

    if total_shapes != owner.get("expected_distinct_signature_shapes"):
        raise ValueError(f"{ledger_path}: distinct signature-shape count changed")
    return (
        len(by_build),
        len(by_signature),
        len(common_entries),
        universal_varying,
        variant_only,
        total_shapes,
        occurrence_count,
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--database", type=Path, default=ROOT / "_reference/java-symbols.sqlite3"
    )
    parser.add_argument("--ledger", type=Path, required=True)
    arguments = parser.parse_args()
    builds, signatures, common, varying, optional, shapes, occurrences = validate(
        arguments.database, arguments.ledger
    )
    print(
        f"validated {builds} builds, {signatures} signatures, {common} exact-common, "
        f"{varying} universal-varying, {optional} variant-only, {shapes} shapes, "
        f"and {occurrences} method occurrences"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
