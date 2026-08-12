#!/usr/bin/env python3
"""Build a deduplicated SQLite catalog of every non-class JAR resource."""

from __future__ import annotations

import argparse
import csv
import hashlib
import io
import json
import sqlite3
import struct
import zipfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
ORIGINALS = ROOT / "_originals"


def sha256(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def parse_properties(data: bytes) -> dict[str, str]:
    text = data.decode("latin1").replace("\r\n ", "")
    return dict(line.split(": ", 1) for line in text.splitlines() if ": " in line)


def png_dimensions(data: bytes) -> tuple[int | None, int | None]:
    if data[:8] == b"\x89PNG\r\n\x1a\n" and data[12:16] == b"IHDR":
        return struct.unpack(">II", data[16:24])
    return None, None


def resource_kind(path: str, data: bytes) -> str:
    lower = path.lower()
    name = Path(lower).name
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return "image/png"
    if data.startswith(b"MThd"):
        return "audio/midi"
    if data.startswith(b"#!AMR"):
        return "audio/amr"
    if lower.endswith(".m3g"):
        return "model/m3g"
    if lower.endswith(".mbac"):
        return "model/mascot-mbac"
    if lower.endswith(".mtra"):
        return "animation/mascot-mtra"
    if lower.endswith(".bmp"):
        return "image/bmp"
    if lower.endswith(".mmf"):
        return "audio/mmf"
    if lower.endswith(".z1"):
        return "custom/z1"
    if name == "d":
        return "custom/data"
    if name == "g2d":
        return "custom/g2d"
    if name == "objects":
        return "custom/objects"
    if name.startswith("l") and name[1:].isdigit():
        return "custom/level"
    if lower == "meta-inf/manifest.mf":
        return "metadata/manifest"
    suffix = Path(lower).suffix
    return f"unknown/{suffix[1:]}" if suffix else "unknown/extensionless"


def lineage(class_count: int, has_m3g: bool) -> str:
    if has_m3g:
        return "m3g"
    if class_count == 42:
        return "custom-se"
    if class_count <= 27:
        return "custom-low"
    return "custom-general"


def jar_payloads():
    for path in sorted(ORIGINALS.iterdir()):
        if path.suffix.lower() == ".jar":
            yield path.name, path.read_bytes()
        elif path.suffix.lower() == ".zip":
            with zipfile.ZipFile(path) as outer:
                for name in outer.namelist():
                    if name.lower().endswith(".jar"):
                        yield f"{path.name}::{name}", outer.read(name)


SCHEMA = """
PRAGMA foreign_keys = ON;

CREATE TABLE builds (
    id INTEGER PRIMARY KEY,
    archive TEXT NOT NULL UNIQUE,
    sha256 TEXT NOT NULL,
    size INTEGER NOT NULL,
    lineage TEXT NOT NULL,
    class_count INTEGER NOT NULL,
    manifest_json TEXT NOT NULL
);

CREATE TABLE resources (
    id INTEGER PRIMARY KEY,
    sha256 TEXT NOT NULL UNIQUE,
    size INTEGER NOT NULL,
    kind TEXT NOT NULL,
    extension TEXT NOT NULL,
    width INTEGER,
    height INTEGER,
    data BLOB NOT NULL
);

CREATE TABLE occurrences (
    build_id INTEGER NOT NULL REFERENCES builds(id),
    path TEXT NOT NULL,
    resource_id INTEGER NOT NULL REFERENCES resources(id),
    compressed_size INTEGER NOT NULL,
    crc32 INTEGER NOT NULL,
    PRIMARY KEY (build_id, path)
);

CREATE TABLE jads (
    path TEXT PRIMARY KEY,
    sha256 TEXT NOT NULL,
    size INTEGER NOT NULL,
    fields_json TEXT NOT NULL,
    data BLOB NOT NULL
);

CREATE INDEX occurrences_resource_idx ON occurrences(resource_id);
CREATE INDEX resources_kind_idx ON resources(kind);
"""


def build_database(output: Path, tsv_output: Path) -> None:
    output.parent.mkdir(parents=True, exist_ok=True)
    output.unlink(missing_ok=True)
    connection = sqlite3.connect(output)
    connection.executescript(SCHEMA)

    for archive, payload in jar_payloads():
        with zipfile.ZipFile(io.BytesIO(payload)) as jar:
            infos = [info for info in jar.infolist() if not info.is_dir()]
            class_count = sum(info.filename.endswith(".class") for info in infos)
            has_m3g = any(info.filename.lower().endswith(".m3g") for info in infos)
            try:
                manifest = parse_properties(jar.read("META-INF/MANIFEST.MF"))
            except KeyError:
                manifest = {}
            cursor = connection.execute(
                "INSERT INTO builds(archive, sha256, size, lineage, class_count, manifest_json) VALUES (?, ?, ?, ?, ?, ?)",
                (archive, sha256(payload), len(payload), lineage(class_count, has_m3g), class_count, json.dumps(manifest, sort_keys=True)),
            )
            build_id = cursor.lastrowid
            for info in infos:
                if info.filename.endswith(".class"):
                    continue
                data = jar.read(info)
                digest = sha256(data)
                width, height = png_dimensions(data)
                kind = resource_kind(info.filename, data)
                extension = Path(info.filename.lower()).suffix
                connection.execute(
                    "INSERT OR IGNORE INTO resources(sha256, size, kind, extension, width, height, data) VALUES (?, ?, ?, ?, ?, ?, ?)",
                    (digest, len(data), kind, extension, width, height, data),
                )
                resource_id = connection.execute("SELECT id FROM resources WHERE sha256 = ?", (digest,)).fetchone()[0]
                connection.execute(
                    "INSERT INTO occurrences(build_id, path, resource_id, compressed_size, crc32) VALUES (?, ?, ?, ?, ?)",
                    (build_id, info.filename, resource_id, info.compress_size, info.CRC),
                )

    for path in sorted(ORIGINALS.glob("*.jad")):
        data = path.read_bytes()
        connection.execute(
            "INSERT INTO jads(path, sha256, size, fields_json, data) VALUES (?, ?, ?, ?, ?)",
            (path.name, sha256(data), len(data), json.dumps(parse_properties(data), sort_keys=True), data),
        )

    connection.commit()

    with tsv_output.open("w", newline="", encoding="utf-8") as stream:
        writer = csv.writer(stream, dialect="excel-tab", lineterminator="\n")
        writer.writerow(("archive", "path", "sha256", "bytes", "kind", "width", "height"))
        writer.writerows(
            connection.execute(
                """
                SELECT b.archive, o.path, r.sha256, r.size, r.kind,
                       COALESCE(r.width, ''), COALESCE(r.height, '')
                FROM occurrences o
                JOIN builds b ON b.id = o.build_id
                JOIN resources r ON r.id = o.resource_id
                ORDER BY b.archive, o.path
                """
            )
        )
    connection.close()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--output", type=Path, default=ROOT / "_reference/resources.sqlite3")
    parser.add_argument("--tsv", type=Path, default=ROOT / "_reference/resources.tsv")
    args = parser.parse_args()
    build_database(args.output, args.tsv)
    print(args.output)
    print(args.tsv)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
