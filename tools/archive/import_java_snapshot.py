#!/usr/bin/env python3
"""Import one complete CFR tree as an immutable, hash-locked source snapshot."""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import sqlite3
import tomllib
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def toml_string(value: str) -> str:
    # JSON basic strings are also valid TOML basic strings for this ASCII data.
    return json.dumps(value, ensure_ascii=False)


def source_path(internal_name: str) -> Path:
    if "$" in internal_name:
        raise ValueError(
            f"{internal_name}: CFR nested classes must remain in their owning source file"
        )
    return Path(f"{internal_name}.java")


def semantic_overlay(symbol_map: Path, archive: str, manifest_name: str) -> str | None:
    with symbol_map.open("rb") as stream:
        symbols = tomllib.load(stream)
    reviewed: list[tuple[str, str, str, str]] = []
    for semantic_class in symbols.get("classes", []):
        for occurrence in semantic_class.get("occurrences", []):
            if occurrence.get("archive") == archive:
                reviewed.append(
                    (
                        semantic_class["id"],
                        semantic_class["semantic_name"],
                        occurrence["obfuscated_name"],
                        occurrence["class_sha256"],
                    )
                )
    if not reviewed:
        return None
    reviewed.sort(key=lambda entry: entry[2])
    lines = [
        "schema_version = 1",
        f"archive = {toml_string(archive)}",
        f"snapshot_manifest = {toml_string(manifest_name)}",
        "",
        "# Generated from accepted class occurrences in java/reconstruction/symbols.toml.",
        "# Add reviewed_sources only when a named source body has been reconstructed.",
        "",
    ]
    for semantic_id, semantic_name, obfuscated_name, class_hash in reviewed:
        lines.extend(
            [
                "[[classes]]",
                f"id = {toml_string(semantic_id)}",
                f"semantic_name = {toml_string(semantic_name)}",
                f"obfuscated_name = {toml_string(obfuscated_name)}",
                f"class_sha256 = {toml_string(class_hash)}",
                "snapshot_source = "
                f"{toml_string(str(Path('src') / source_path(obfuscated_name)))}",
                'coverage = "name-only"',
                "",
            ]
        )
    return "\n".join(lines)


def import_snapshot(
    database: Path,
    archive: str,
    source_root: Path,
    destination: Path,
    label: str,
    decompiler: str,
    symbol_map: Path,
) -> None:
    if destination.exists():
        raise ValueError(f"destination already exists: {destination}")

    connection = sqlite3.connect(f"file:{database}?mode=ro", uri=True)
    try:
        build = connection.execute(
            "SELECT sha256, size, lineage, class_count FROM builds WHERE archive = ?",
            (archive,),
        ).fetchone()
        if build is None:
            raise ValueError(f"archive is absent from the symbol database: {archive}")
        classes = connection.execute(
            """
            SELECT c.internal_name, c.path, c.sha256, c.shape_sha256,
                   c.field_count, c.method_count
            FROM classes c JOIN builds b ON b.id = c.build_id
            WHERE b.archive = ? ORDER BY c.internal_name
            """,
            (archive,),
        ).fetchall()
    finally:
        connection.close()

    jar_sha256, jar_size, lineage, class_count = build
    if len(classes) != class_count:
        raise ValueError(
            f"database build declares {class_count} classes but returned {len(classes)}"
        )

    expected_sources = {source_path(row[0]) for row in classes}
    actual_sources = {
        path.relative_to(source_root)
        for path in source_root.rglob("*.java")
        if path.is_file()
    }
    if actual_sources != expected_sources:
        missing = sorted(str(path) for path in expected_sources - actual_sources)
        extra = sorted(str(path) for path in actual_sources - expected_sources)
        raise ValueError(f"CFR source coverage mismatch; missing={missing}, extra={extra}")

    destination_source = destination / "src"
    destination_source.mkdir(parents=True)
    manifest_classes: list[tuple[tuple[object, ...], Path, str, int]] = []
    for row in classes:
        relative = source_path(row[0])
        source = source_root / relative
        data = source.read_bytes()
        target = destination_source / relative
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.copyfile(source, target)
        manifest_classes.append((row, relative, sha256(data), len(data)))

    lines = [
        "schema_version = 1",
        f"label = {toml_string(label)}",
        f"archive = {toml_string(archive)}",
        f"jar_sha256 = {toml_string(jar_sha256)}",
        f"jar_size = {jar_size}",
        f"lineage = {toml_string(lineage)}",
        f"decompiler = {toml_string(decompiler)}",
        'source_kind = "verbatim-decompiler-snapshot"',
        f"class_count = {class_count}",
        "",
    ]
    for row, relative, source_hash, source_size in manifest_classes:
        internal_name, class_path, class_hash, shape_hash, fields, methods = row
        lines.extend(
            [
                "[[classes]]",
                f"internal_name = {toml_string(str(internal_name))}",
                f"class_path = {toml_string(str(class_path))}",
                f"source_path = {toml_string(str(Path('src') / relative))}",
                f"class_sha256 = {toml_string(str(class_hash))}",
                f"shape_sha256 = {toml_string(str(shape_hash))}",
                f"source_sha256 = {toml_string(source_hash)}",
                f"source_size = {source_size}",
                f"field_count = {fields}",
                f"method_count = {methods}",
                "",
            ]
        )
    manifest_name = "manifest.toml"
    (destination / manifest_name).write_text("\n".join(lines), encoding="utf-8")
    overlay = semantic_overlay(symbol_map, archive, manifest_name)
    if overlay is not None:
        (destination / "semantic-overlay.toml").write_text(overlay, encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--database", type=Path, default=ROOT / "_reference/java-symbols.sqlite3"
    )
    parser.add_argument("--archive", required=True)
    parser.add_argument("--source-root", type=Path, required=True)
    parser.add_argument("--destination", type=Path, required=True)
    parser.add_argument("--label", required=True)
    parser.add_argument("--decompiler", default="CFR 0.152")
    parser.add_argument(
        "--symbol-map", type=Path, default=ROOT / "java/reconstruction/symbols.toml"
    )
    arguments = parser.parse_args()
    import_snapshot(
        arguments.database,
        arguments.archive,
        arguments.source_root,
        arguments.destination,
        arguments.label,
        arguments.decompiler,
        arguments.symbol_map,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
