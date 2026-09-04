#!/usr/bin/env python3
"""Inventory Java ME JAR payloads, including JARs nested in downloaded ZIPs."""

from __future__ import annotations

import argparse
import csv
import hashlib
import io
import struct
import sys
import zipfile
from collections import Counter
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
ORIGINALS = ROOT / "_originals"


def digest(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def png_dimensions(data: bytes) -> tuple[int, int] | None:
    if data[:8] == b"\x89PNG\r\n\x1a\n" and data[12:16] == b"IHDR":
        return struct.unpack(">II", data[16:24])
    return None


def payloads():
    for path in sorted(ORIGINALS.iterdir()):
        if path.suffix.lower() == ".jar":
            yield path.name, path.read_bytes()
        elif path.suffix.lower() == ".zip":
            with zipfile.ZipFile(path) as outer:
                for name in outer.namelist():
                    if name.lower().endswith(".jar"):
                        yield f"{path.name}::{name}", outer.read(name)


def classify(class_count: int, has_m3g: bool) -> str:
    if has_m3g:
        return "m3g"
    if class_count == 42:
        return "custom-se"
    if class_count <= 27:
        return "custom-low"
    return "custom-general"


def main(output=sys.stdout) -> int:
    writer = csv.writer(output, dialect="excel-tab", lineterminator="\n")
    writer.writerow(
        ("archive", "sha256", "bytes", "classes", "lineage", "png", "m3g", "z1", "audio", "png_sizes")
    )
    hashes: Counter[str] = Counter()
    rows = []
    for name, data in payloads():
        with zipfile.ZipFile(io.BytesIO(data)) as jar:
            names = [entry for entry in jar.namelist() if not entry.endswith("/")]
            class_count = sum(entry.endswith(".class") for entry in names)
            has_m3g = any(entry.lower().endswith(".m3g") for entry in names)
            dimensions = Counter(
                size
                for entry in names
                if (size := png_dimensions(jar.read(entry))) is not None
            )
        sha256 = digest(data)
        hashes[sha256] += 1
        rows.append(
            (
                name,
                sha256,
                len(data),
                class_count,
                classify(class_count, has_m3g),
                sum(dimensions.values()),
                sum(entry.lower().endswith(".m3g") for entry in names),
                sum(entry.lower().endswith(".z1") for entry in names),
                sum(entry.lower().endswith((".amr", ".mid", ".wav")) for entry in names),
                ",".join(f"{w}x{h}x{count}" for (w, h), count in sorted(dimensions.items())),
            )
        )
    writer.writerows(rows)
    duplicates = {value for value, count in hashes.items() if count > 1}
    if duplicates:
        print("\n# Exact duplicate payloads", file=sys.stderr)
        for row in rows:
            if row[1] in duplicates:
                print(f"{row[1]}  {row[0]}", file=sys.stderr)
    return 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--output", type=Path, help="write UTF-8 TSV without shell redirection")
    args = parser.parse_args()
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        with args.output.open("w", encoding="utf-8", newline="") as output:
            raise SystemExit(main(output))
    raise SystemExit(main())
