#!/usr/bin/env python3
"""Regenerate `_reference/localization/` from the recorded provenance.

`java/reconstruction/content/localization.toml` names the build and `d` blob each
language directory comes from. This reads that blob straight out of the
resource catalog and runs `stalker-extract data` over it, so the directory is
reproducible like every other derived artifact instead of being an undocumented
by-product of an old manual run.

`--check` regenerates into a temporary directory and compares against what is
on disk, which is the useful mode once the files already exist.
"""

from __future__ import annotations

import argparse
import filecmp
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import tomllib
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
POLICY = ROOT / "java/reconstruction/content/localization.toml"


def extract_blob(resources: Path, digest: str) -> bytes:
    connection = sqlite3.connect(f"file:{resources}?mode=ro", uri=True)
    try:
        row = connection.execute(
            "SELECT data FROM resources WHERE sha256=?", (digest,)
        ).fetchone()
    finally:
        connection.close()
    if row is None:
        raise SystemExit(f"error: no catalog blob with sha256 {digest}")
    return row[0]


def extract_language(extractor: Path, blob: bytes, target: Path) -> None:
    target.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory() as scratch:
        pack = Path(scratch) / "d"
        pack.write_bytes(blob)
        subprocess.run(
            [str(extractor), "data", str(pack), str(target)],
            check=True,
        )


def build_extractor() -> Path:
    """Build the release extractor once and return its path."""
    subprocess.run(
        ["cargo", "build", "--release", "-p", "stalker-formats", "--bin",
         "stalker-extract"],
        cwd=ROOT,
        check=True,
    )
    return ROOT / "target/release/stalker-extract"


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--resources", type=Path, default=ROOT / "_reference/resources.sqlite3"
    )
    parser.add_argument(
        "--output", type=Path, default=ROOT / "_reference/localization"
    )
    parser.add_argument(
        "--check",
        action="store_true",
        help="regenerate elsewhere and fail if the result differs",
    )
    arguments = parser.parse_args()

    with POLICY.open("rb") as stream:
        languages = tomllib.load(stream)["languages"]

    extractor = build_extractor()
    destination = arguments.output
    scratch: tempfile.TemporaryDirectory | None = None
    if arguments.check:
        scratch = tempfile.TemporaryDirectory()
        destination = Path(scratch.name)

    try:
        differences: list[str] = []
        for language in languages:
            blob = extract_blob(arguments.resources, language["data_pack_sha256"])
            target = destination / language["id"]
            extract_language(extractor, blob, target)
            if not arguments.check:
                print(f"extracted {language['id']} from {language['source_archive']}")
                continue
            existing = arguments.output / language["id"]
            if not existing.exists():
                differences.append(f"{existing} does not exist")
                continue
            names = sorted(entry["name"] for entry in language["files"])
            match, mismatch, errors = filecmp.cmpfiles(
                existing, target, names, shallow=False
            )
            differences += [f"{existing}/{name} differs" for name in mismatch]
            differences += [f"{existing}/{name} is missing" for name in errors]
            extra = {p.name for p in target.iterdir()} - set(names)
            differences += [
                f"{language['id']}/{name} is produced but not recorded in "
                "localization.toml"
                for name in sorted(extra)
            ]
    finally:
        if scratch is not None:
            scratch.cleanup()

    if arguments.check:
        if differences:
            for difference in differences:
                print(f"error: {difference}", file=sys.stderr)
            return 1
        print(
            f"_reference/localization/ reproduces exactly from "
            f"{len(languages)} recorded data packs"
        )
    return 0


if __name__ == "__main__":
    if shutil.which("cargo") is None:
        raise SystemExit("error: cargo is required; run inside `nix develop`")
    raise SystemExit(main())
