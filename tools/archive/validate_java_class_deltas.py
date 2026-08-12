#!/usr/bin/env python3
"""Validate focused decompiler evidence and representative shape coverage."""

from __future__ import annotations

import argparse
import hashlib
import sqlite3
import tomllib
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]


def validate(
    database: Path, delta_root: Path, snapshot_index: Path
) -> tuple[int, int, int]:
    with (delta_root / "index.toml").open("rb") as stream:
        index = tomllib.load(stream)
    if index.get("schema_version") != 1:
        raise ValueError("unsupported focused-delta index schema")
    entries = index.get("deltas", [])
    labels = [entry.get("label") for entry in entries]
    if len(labels) != len(set(labels)):
        raise ValueError("duplicate focused-delta label")
    coverages = index.get("coverage", [])
    coverage_by_id = {item.get("id"): item for item in coverages}
    if len(coverage_by_id) != len(coverages) or None in coverage_by_id:
        raise ValueError("focused-delta coverage IDs must be present and unique")

    connection = sqlite3.connect(f"file:{database}?mode=ro", uri=True)
    delta_archives_by_coverage: dict[str, set[str]] = {
        coverage_id: set() for coverage_id in coverage_by_id
    }
    try:
        for entry in entries:
            directory = delta_root / entry["label"]
            with (directory / "manifest.toml").open("rb") as stream:
                manifest = tomllib.load(stream)
            if manifest.get("schema_version") != 1:
                raise ValueError(f"{directory}: unsupported manifest schema")
            for key in ("label", "archive", "internal_name"):
                if manifest.get(key) != entry.get(key):
                    raise ValueError(f"{directory}: index {key} mismatch")
            coverage_id = entry.get("coverage")
            if coverage_id not in coverage_by_id:
                raise ValueError(f"{directory}: unknown coverage group")
            coverage = coverage_by_id[coverage_id]
            if manifest["internal_name"] != coverage.get("internal_name"):
                raise ValueError(f"{directory}: coverage owner mismatch")
            delta_archives_by_coverage[coverage_id].add(manifest["archive"])
            source = directory / manifest["source_path"]
            data = source.read_bytes()
            if len(data) != manifest["source_size"]:
                raise ValueError(f"{source}: source size mismatch")
            if hashlib.sha256(data).hexdigest() != manifest["source_sha256"]:
                raise ValueError(f"{source}: source hash mismatch")

            class_row = connection.execute(
                """SELECT c.sha256, c.shape_sha256, c.field_count, c.method_count
                   FROM classes c JOIN builds b ON b.id=c.build_id
                   WHERE b.archive=? AND c.internal_name=?""",
                (manifest["archive"], manifest["internal_name"]),
            ).fetchone()
            expected_class = (
                manifest["class_sha256"],
                manifest["class_shape_sha256"],
                manifest["field_count"],
                manifest["method_count"],
            )
            if class_row != expected_class:
                raise ValueError(f"{directory}: class catalog mismatch")
            method_rows = connection.execute(
                """SELECT m.ordinal, m.obfuscated_name, m.descriptor,
                          m.shape_sha256
                   FROM methods m JOIN classes c ON c.id=m.class_id
                   JOIN builds b ON b.id=c.build_id
                   WHERE b.archive=? AND c.internal_name=? ORDER BY m.ordinal""",
                (manifest["archive"], manifest["internal_name"]),
            ).fetchall()
            declared = [
                (
                    method["ordinal"],
                    method["obfuscated_name"],
                    method["descriptor"],
                    method["shape_sha256"],
                )
                for method in manifest.get("methods", [])
            ]
            if method_rows != declared:
                raise ValueError(f"{directory}: method catalog mismatch")
        with snapshot_index.open("rb") as stream:
            snapshots = tomllib.load(stream)
        representative_archives = {
            item["archive"] for item in snapshots.get("snapshots", [])
        }
        total_corpus_shapes = 0
        for coverage_id, coverage in coverage_by_id.items():
            lineages = coverage.get("lineages", [])
            if not lineages:
                raise ValueError(f"{coverage_id}: missing lineage selection")
            key_mode = coverage.get("key_mode", "ordinal")
            if key_mode == "ordinal":
                shape_columns = "m.ordinal, m.shape_sha256"
            elif key_mode == "signature":
                shape_columns = (
                    "m.obfuscated_name, m.descriptor, m.shape_sha256"
                )
            else:
                raise ValueError(f"{coverage_id}: unknown key mode {key_mode}")
            lineage_placeholders = ",".join("?" for _ in lineages)
            evidence_archives = (
                representative_archives | delta_archives_by_coverage[coverage_id]
            )
            archive_placeholders = ",".join("?" for _ in evidence_archives)
            parameters = (
                coverage["internal_name"],
                *lineages,
                *sorted(evidence_archives),
            )
            evidence_shapes = set(
                connection.execute(
                    f"""SELECT {shape_columns} FROM methods m
                         JOIN classes c ON c.id=m.class_id
                         JOIN builds b ON b.id=c.build_id
                         WHERE c.internal_name=?
                           AND b.lineage IN ({lineage_placeholders})
                           AND b.archive IN ({archive_placeholders})""",
                    parameters,
                )
            )
            corpus_shapes = set(
                connection.execute(
                    f"""SELECT {shape_columns} FROM methods m
                         JOIN classes c ON c.id=m.class_id
                         JOIN builds b ON b.id=c.build_id
                         WHERE c.internal_name=?
                           AND b.lineage IN ({lineage_placeholders})""",
                    (coverage["internal_name"], *lineages),
                )
            )
            if len(corpus_shapes) != coverage.get("expected_method_shapes"):
                raise ValueError(f"{coverage_id}: corpus shape count changed")
            if evidence_shapes != corpus_shapes:
                raise ValueError(
                    f"{coverage_id}: focused delta evidence is incomplete; "
                    f"missing={sorted(corpus_shapes - evidence_shapes)}"
                )
            total_corpus_shapes += len(corpus_shapes)
    finally:
        connection.close()
    return len(entries), len(coverages), total_corpus_shapes


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--database", type=Path, default=ROOT / "_reference/java-symbols.sqlite3"
    )
    parser.add_argument(
        "--delta-root", type=Path, default=ROOT / "_reference/java-reconstruction/deltas"
    )
    parser.add_argument(
        "--snapshot-index",
        type=Path,
        default=ROOT / "_reference/java-reconstruction/snapshots/index.toml",
    )
    arguments = parser.parse_args()
    deltas, coverage_groups, corpus_shapes = validate(
        arguments.database, arguments.delta_root, arguments.snapshot_index
    )
    print(
        f"validated {deltas} focused class deltas across {coverage_groups} "
        f"coverage groups and all {corpus_shapes} method shapes"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
