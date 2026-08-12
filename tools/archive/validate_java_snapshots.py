#!/usr/bin/env python3
"""Validate tracked Java source snapshots against bytecode and source hashes."""

from __future__ import annotations

import argparse
import hashlib
import sqlite3
import tomllib
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]
VALID_COVERAGE = {
    "name-only",
    "complete-contract",
    "complete-class",
    "partial-behavior",
}
VALID_ROLES = {
    "canonical-baseline",
    "semantic-reference",
    "landscape-variant",
    "lineage-reference",
    "device-language-variant",
}


def file_sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def reviewed_occurrences(symbol_map: dict, archive: str) -> dict[str, tuple[str, str, str]]:
    occurrences: dict[str, tuple[str, str, str]] = {}
    for semantic_class in symbol_map.get("classes", []):
        for occurrence in semantic_class.get("occurrences", []):
            if occurrence.get("archive") != archive:
                continue
            obfuscated_name = occurrence["obfuscated_name"]
            if obfuscated_name in occurrences:
                raise ValueError(
                    f"symbol map has two reviewed meanings for {archive}:{obfuscated_name}"
                )
            occurrences[obfuscated_name] = (
                semantic_class["id"],
                semantic_class["semantic_name"],
                occurrence["class_sha256"],
            )
    return occurrences


def validate_complete_class(
    connection: sqlite3.Connection,
    archive: str,
    obfuscated_class: str,
    semantic_class: dict,
    overlay_path: Path,
) -> None:
    original_fields = set(
        connection.execute(
            """SELECT f.obfuscated_name, f.descriptor
               FROM fields f
               JOIN classes c ON c.id=f.class_id
               JOIN builds b ON b.id=c.build_id
               WHERE b.archive=? AND c.internal_name=?""",
            (archive, obfuscated_class),
        )
    )
    reviewed_fields = {
        (occurrence["obfuscated_name"], occurrence["descriptor"])
        for field in semantic_class.get("fields", [])
        for occurrence in field.get("occurrences", [])
        if occurrence.get("archive") == archive
    }

    original_methods = set(
        connection.execute(
            """SELECT m.obfuscated_name, m.descriptor
               FROM methods m
               JOIN classes c ON c.id=m.class_id
               JOIN builds b ON b.id=c.build_id
               WHERE b.archive=? AND c.internal_name=?
                 AND m.obfuscated_name NOT IN ('<init>', '<clinit>')""",
            (archive, obfuscated_class),
        )
    )
    reviewed_methods: set[tuple[str, str]] = set()
    class_archives = [item["archive"] for item in semantic_class.get("occurrences", [])]
    for method in semantic_class.get("methods", []):
        method_occurrence = next(
            (
                item
                for item in method.get("occurrences", [])
                if item.get("archive") == archive
            ),
            None,
        )
        if method.get("occurrences"):
            if method_occurrence is None:
                continue
            obfuscated_name = method_occurrence["obfuscated_name"]
            descriptor = method_occurrence.get("descriptor")
            canonical_descriptor = method_occurrence.get("canonical_descriptor")
        else:
            if archive not in method.get("archives", class_archives):
                continue
            obfuscated_name = method["obfuscated_name"]
            descriptor = method.get("descriptor")
            canonical_descriptor = method.get("canonical_descriptor")
        descriptor_column = "m.descriptor" if descriptor else "m.canonical_descriptor"
        expected_descriptor = descriptor or canonical_descriptor
        reviewed_methods.update(
            connection.execute(
                f"""SELECT m.obfuscated_name, m.descriptor
                    FROM methods m
                    JOIN classes c ON c.id=m.class_id
                    JOIN builds b ON b.id=c.build_id
                    WHERE b.archive=? AND c.internal_name=?
                      AND m.obfuscated_name=? AND {descriptor_column}=?""",
                (
                    archive,
                    obfuscated_class,
                    obfuscated_name,
                    expected_descriptor,
                ),
            )
        )

    missing_fields = sorted(original_fields - reviewed_fields)
    extra_fields = sorted(reviewed_fields - original_fields)
    missing_methods = sorted(original_methods - reviewed_methods)
    extra_methods = sorted(reviewed_methods - original_methods)
    if missing_fields or extra_fields or missing_methods or extra_methods:
        raise ValueError(
            f"{overlay_path}: {obfuscated_class} complete-class mapping mismatch; "
            f"missing_fields={missing_fields}, extra_fields={extra_fields}, "
            f"missing_methods={missing_methods}, extra_methods={extra_methods}"
        )


def validate_overlay(
    connection: sqlite3.Connection,
    manifest_path: Path,
    manifest: dict,
    manifest_classes: dict[str, dict],
    symbol_map: dict,
    repository_root: Path,
) -> int:
    archive = manifest["archive"]
    expected = reviewed_occurrences(symbol_map, archive)
    semantic_classes = {entry["id"]: entry for entry in symbol_map.get("classes", [])}
    overlay_path = manifest_path.with_name("semantic-overlay.toml")
    if not expected:
        if overlay_path.exists():
            raise ValueError(f"{overlay_path}: archive has no reviewed symbol entries")
        return 0
    if not overlay_path.is_file():
        raise ValueError(f"{manifest_path}: missing semantic-overlay.toml")

    with overlay_path.open("rb") as stream:
        overlay = tomllib.load(stream)
    if overlay.get("schema_version") != 1:
        raise ValueError(f"{overlay_path}: unsupported schema_version")
    if overlay.get("archive") != archive:
        raise ValueError(f"{overlay_path}: archive differs from snapshot manifest")
    if overlay.get("snapshot_manifest") != manifest_path.name:
        raise ValueError(f"{overlay_path}: snapshot_manifest must be {manifest_path.name!r}")

    classes = overlay.get("classes", [])
    names = [entry.get("obfuscated_name") for entry in classes]
    ids = [entry.get("id") for entry in classes]
    semantic_names = [entry.get("semantic_name") for entry in classes]
    identities = (
        (names, "obfuscated names"),
        (ids, "semantic IDs"),
        (semantic_names, "semantic names"),
    )
    for values, label in identities:
        if len(values) != len(set(values)):
            raise ValueError(f"{overlay_path}: duplicate {label}")
    if set(names) != set(expected):
        missing = sorted(set(expected) - set(names))
        extra = sorted(set(names) - set(expected))
        raise ValueError(
            f"{overlay_path}: reviewed coverage mismatch; missing={missing}, extra={extra}"
        )

    for entry in classes:
        obfuscated_name = entry["obfuscated_name"]
        expected_identity = expected[obfuscated_name]
        identity = (entry.get("id"), entry.get("semantic_name"), entry.get("class_sha256"))
        if identity != expected_identity:
            raise ValueError(
                f"{overlay_path}: {obfuscated_name} differs from java/reconstruction/symbols.toml"
            )
        snapshot_class = manifest_classes[obfuscated_name]
        if entry.get("snapshot_source") != snapshot_class["source_path"]:
            raise ValueError(
                f"{overlay_path}: {obfuscated_name} source differs from snapshot manifest"
            )
        if entry.get("class_sha256") != snapshot_class["class_sha256"]:
            raise ValueError(
                f"{overlay_path}: {obfuscated_name} hash differs from snapshot manifest"
            )
        if entry.get("coverage") not in VALID_COVERAGE:
            raise ValueError(f"{overlay_path}: invalid coverage for {obfuscated_name}")
        reviewed_sources = entry.get("reviewed_sources", [])
        if entry["coverage"] != "name-only" and not reviewed_sources:
            raise ValueError(
                f"{overlay_path}: {obfuscated_name} claims source coverage without a reviewed source"
            )
        for source_name in reviewed_sources:
            relative = Path(source_name)
            if (
                relative.is_absolute()
                or ".." in relative.parts
                or relative.suffix != ".java"
            ):
                raise ValueError(f"{overlay_path}: unsafe reviewed source {source_name!r}")
            if not (repository_root / relative).is_file():
                raise ValueError(f"{overlay_path}: missing reviewed source {source_name!r}")
        if entry["coverage"] in {"complete-class", "complete-contract"}:
            validate_complete_class(
                connection,
                archive,
                obfuscated_name,
                semantic_classes[entry["id"]],
                overlay_path,
            )
    return len(classes)


def validate_snapshot(
    connection: sqlite3.Connection,
    manifest_path: Path,
    symbol_map: dict,
    repository_root: Path,
) -> tuple[int, int]:
    with manifest_path.open("rb") as stream:
        manifest = tomllib.load(stream)
    if manifest.get("schema_version") != 1:
        raise ValueError(f"{manifest_path}: unsupported schema_version")
    if manifest.get("source_kind") != "verbatim-decompiler-snapshot":
        raise ValueError(f"{manifest_path}: invalid source_kind")
    if not manifest.get("decompiler"):
        raise ValueError(f"{manifest_path}: missing decompiler identity")

    archive = manifest.get("archive")
    build = connection.execute(
        "SELECT sha256, size, lineage, class_count FROM builds WHERE archive = ?",
        (archive,),
    ).fetchone()
    if build is None:
        raise ValueError(f"{manifest_path}: unknown archive {archive!r}")
    expected_build = (
        manifest.get("jar_sha256"),
        manifest.get("jar_size"),
        manifest.get("lineage"),
        manifest.get("class_count"),
    )
    if expected_build != build:
        raise ValueError(f"{manifest_path}: build identity differs from database")

    database_classes = {
        row[0]: row[1:]
        for row in connection.execute(
            """
            SELECT c.internal_name, c.path, c.sha256, c.shape_sha256,
                   c.field_count, c.method_count
            FROM classes c JOIN builds b ON b.id = c.build_id
            WHERE b.archive = ?
            """,
            (archive,),
        )
    }
    classes = manifest.get("classes", [])
    manifest_classes = {entry.get("internal_name"): entry for entry in classes}
    manifest_names = [entry.get("internal_name") for entry in classes]
    if len(manifest_names) != len(set(manifest_names)):
        raise ValueError(f"{manifest_path}: duplicate class entries")
    if set(manifest_names) != set(database_classes):
        missing = sorted(set(database_classes) - set(manifest_names))
        extra = sorted(set(manifest_names) - set(database_classes))
        raise ValueError(
            f"{manifest_path}: class coverage mismatch; missing={missing}, extra={extra}"
        )

    root = manifest_path.parent
    listed_sources: set[Path] = set()
    for entry in classes:
        internal_name = entry["internal_name"]
        database_identity = database_classes[internal_name]
        manifest_identity = (
            entry.get("class_path"),
            entry.get("class_sha256"),
            entry.get("shape_sha256"),
            entry.get("field_count"),
            entry.get("method_count"),
        )
        if manifest_identity != database_identity:
            raise ValueError(
                f"{manifest_path}: {internal_name} bytecode identity differs from database"
            )
        relative = Path(entry["source_path"])
        if relative.is_absolute() or ".." in relative.parts or relative.suffix != ".java":
            raise ValueError(f"{manifest_path}: unsafe source path {relative}")
        if relative in listed_sources:
            raise ValueError(f"{manifest_path}: duplicate source path {relative}")
        listed_sources.add(relative)
        source = root / relative
        if not source.is_file():
            raise ValueError(f"{manifest_path}: missing source {relative}")
        if source.stat().st_size != entry.get("source_size"):
            raise ValueError(f"{manifest_path}: {relative} size changed")
        if file_sha256(source) != entry.get("source_sha256"):
            raise ValueError(f"{manifest_path}: {relative} content changed")

    actual_sources = {
        path.relative_to(root)
        for path in (root / "src").rglob("*.java")
        if path.is_file()
    }
    if actual_sources != listed_sources:
        missing = sorted(str(path) for path in listed_sources - actual_sources)
        extra = sorted(str(path) for path in actual_sources - listed_sources)
        raise ValueError(
            f"{manifest_path}: source tree mismatch; missing={missing}, extra={extra}"
        )
    semantic_count = validate_overlay(
        connection, manifest_path, manifest, manifest_classes, symbol_map, repository_root
    )
    return len(classes), semantic_count


def validate(
    database: Path,
    snapshots_root: Path,
    symbol_map_path: Path,
    repository_root: Path,
) -> tuple[int, int, int]:
    index_path = snapshots_root / "index.toml"
    with index_path.open("rb") as stream:
        index = tomllib.load(stream)
    if index.get("schema_version") != 1:
        raise ValueError(f"{index_path}: unsupported schema_version")
    indexed = index.get("snapshots", [])
    labels = [entry.get("label") for entry in indexed]
    archives = [entry.get("archive") for entry in indexed]
    if len(labels) != len(set(labels)) or len(archives) != len(set(archives)):
        raise ValueError(f"{index_path}: duplicate labels or archives")
    if not indexed:
        raise ValueError(f"{index_path}: no tracked snapshots")
    for entry in indexed:
        label = entry.get("label")
        if not isinstance(label, str) or not label or Path(label).name != label:
            raise ValueError(f"{index_path}: unsafe snapshot label {label!r}")
        if entry.get("role") not in VALID_ROLES:
            raise ValueError(f"{index_path}: invalid role for {label}")

    expected_manifests = {
        snapshots_root / label / "manifest.toml" for label in labels
    }
    actual_manifests = set(snapshots_root.glob("*/manifest.toml"))
    if actual_manifests != expected_manifests:
        missing = sorted(str(path) for path in expected_manifests - actual_manifests)
        extra = sorted(str(path) for path in actual_manifests - expected_manifests)
        raise ValueError(
            f"{index_path}: snapshot set mismatch; missing={missing}, extra={extra}"
        )
    manifests = sorted(actual_manifests)
    with symbol_map_path.open("rb") as stream:
        symbol_map = tomllib.load(stream)
    connection = sqlite3.connect(f"file:{database}?mode=ro", uri=True)
    try:
        counts = [
            validate_snapshot(connection, manifest, symbol_map, repository_root)
            for manifest in manifests
        ]
    finally:
        connection.close()
    manifest_identities = {}
    for manifest_path in manifests:
        with manifest_path.open("rb") as stream:
            manifest = tomllib.load(stream)
        manifest_identities[manifest["label"]] = manifest["archive"]
    expected_identities = {entry["label"]: entry["archive"] for entry in indexed}
    if manifest_identities != expected_identities:
        raise ValueError(f"{index_path}: snapshot identities differ from manifests")
    return (
        len(manifests),
        sum(count[0] for count in counts),
        sum(count[1] for count in counts),
    )


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--database", type=Path, default=ROOT / "_reference/java-symbols.sqlite3"
    )
    parser.add_argument(
        "--snapshots-root",
        type=Path,
        default=ROOT / "_reference/java-reconstruction/snapshots",
    )
    parser.add_argument(
        "--symbol-map", type=Path, default=ROOT / "java/reconstruction/symbols.toml"
    )
    parser.add_argument("--repository-root", type=Path, default=ROOT)
    arguments = parser.parse_args()
    snapshot_count, class_count, semantic_count = validate(
        arguments.database,
        arguments.snapshots_root,
        arguments.symbol_map,
        arguments.repository_root,
    )
    print(
        f"validated {snapshot_count} tracked Java source snapshot(s) "
        f"covering {class_count} classes and {semantic_count} reviewed class overlays"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
