#!/usr/bin/env python3
"""Import one focused CFR class source as hash-locked delta evidence."""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import sqlite3
from pathlib import Path


ROOT = Path(__file__).resolve().parents[1]


def quoted(value: str) -> str:
    return json.dumps(value, ensure_ascii=False)


def import_delta(
    database: Path,
    archive: str,
    internal_name: str,
    source: Path,
    destination: Path,
    label: str,
    decompiler: str,
) -> None:
    if destination.exists():
        raise ValueError(f"destination already exists: {destination}")
    connection = sqlite3.connect(f"file:{database}?mode=ro", uri=True)
    try:
        row = connection.execute(
            """SELECT c.sha256, c.shape_sha256, c.field_count, c.method_count
               FROM classes c JOIN builds b ON b.id=c.build_id
               WHERE b.archive=? AND c.internal_name=?""",
            (archive, internal_name),
        ).fetchone()
        methods = connection.execute(
            """SELECT m.ordinal, m.obfuscated_name, m.descriptor, m.shape_sha256
               FROM methods m JOIN classes c ON c.id=m.class_id
               JOIN builds b ON b.id=c.build_id
               WHERE b.archive=? AND c.internal_name=? ORDER BY m.ordinal""",
            (archive, internal_name),
        ).fetchall()
    finally:
        connection.close()
    if row is None:
        raise ValueError(f"catalog has no {archive}:{internal_name}")
    if len(methods) != row[3]:
        raise ValueError("catalog method count mismatch")

    data = source.read_bytes()
    destination.mkdir(parents=True)
    target = destination / f"{internal_name}.java"
    shutil.copyfile(source, target)
    lines = [
        "schema_version = 1",
        f"label = {quoted(label)}",
        f"archive = {quoted(archive)}",
        f"internal_name = {quoted(internal_name)}",
        f"decompiler = {quoted(decompiler)}",
        'source_kind = "focused-verbatim-decompiler-evidence"',
        f"source_path = {quoted(target.name)}",
        f"source_sha256 = {quoted(hashlib.sha256(data).hexdigest())}",
        f"source_size = {len(data)}",
        f"class_sha256 = {quoted(row[0])}",
        f"class_shape_sha256 = {quoted(row[1])}",
        f"field_count = {row[2]}",
        f"method_count = {row[3]}",
        "",
    ]
    for ordinal, raw_name, descriptor, shape in methods:
        lines.extend(
            [
                "[[methods]]",
                f"ordinal = {ordinal}",
                f"obfuscated_name = {quoted(raw_name)}",
                f"descriptor = {quoted(descriptor)}",
                f"shape_sha256 = {quoted(shape)}",
                "",
            ]
        )
    (destination / "manifest.toml").write_text("\n".join(lines), encoding="utf-8")


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--database", type=Path, default=ROOT / "_reference/java-symbols.sqlite3"
    )
    parser.add_argument("--archive", required=True)
    parser.add_argument("--internal-name", default="g")
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--destination", type=Path, required=True)
    parser.add_argument("--label", required=True)
    parser.add_argument("--decompiler", default="CFR 0.152")
    arguments = parser.parse_args()
    import_delta(
        arguments.database,
        arguments.archive,
        arguments.internal_name,
        arguments.source,
        arguments.destination,
        arguments.label,
        arguments.decompiler,
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
