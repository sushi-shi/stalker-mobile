#!/usr/bin/env python3
"""Verify `_originals` against the provenance authority.

`java/reconstruction/builds.toml` records every payload occurrence with its
sha256. This checks, in both directions, that the evidence directory and the
manifest agree:

- every `[[builds]]` row's `archive` exists and hashes to its recorded sha256;
- every `.jar` on disk is claimed by at least one row;
- `.jad` companions are counted (they carry no per-file manifest hash; the
  resource release manifest covers them in tools/originals/fetch.py).

Exit code 0 only when everything reconciles.
"""

import argparse
import hashlib
import sys
import tomllib
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
ORIGINALS = ROOT / "_originals"
MANIFEST = ROOT / "java" / "reconstruction" / "builds.toml"


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1 << 20), b""):
            digest.update(chunk)
    return digest.hexdigest()


def verify(originals: Path = ORIGINALS, manifest_path: Path = MANIFEST) -> int:
    if originals.is_symlink() or not originals.is_dir():
        print(f"error: {originals} must be a real directory — run `just bootstrap` first")
        return 1
    manifest = tomllib.loads(manifest_path.read_text())
    rows = manifest.get("builds", [])
    problems = 0

    claimed: dict[str, set[str]] = {}
    for row in rows:
        claimed.setdefault(row["archive"], set()).add(row["sha256"])

    claimed_outer: set[str] = set()
    for archive, hashes in sorted(claimed.items()):
        if len(hashes) != 1:
            print(f"error: {archive}: manifest rows disagree on sha256")
            problems += 1
            continue
        expected = next(iter(hashes))
        # `outer.zip::inner.jar` names a payload wrapped in a distribution
        # zip; the hash covers the inner member.
        if "::" in archive:
            outer_name, inner = archive.split("::", 1)
            claimed_outer.add(outer_name)
            outer = originals / outer_name
            if not outer.is_file():
                print(f"error: {outer_name}: listed in builds.toml but absent on disk")
                problems += 1
                continue
            try:
                with zipfile.ZipFile(outer) as wrapper:
                    payload = wrapper.read(inner)
            except (KeyError, zipfile.BadZipFile) as error:
                print(f"error: {archive}: cannot read inner payload: {error}")
                problems += 1
                continue
            actual = hashlib.sha256(payload).hexdigest()
            if actual != expected:
                print(f"error: {archive}: sha256 {actual} != manifest {expected}")
                problems += 1
            continue
        claimed_outer.add(archive)
        path = originals / archive
        if not path.is_file():
            print(f"error: {archive}: listed in builds.toml but absent on disk")
            problems += 1
            continue
        actual = sha256(path)
        if actual != expected:
            print(f"error: {archive}: sha256 {actual} != manifest {expected}")
            problems += 1

    jars = sorted(path.name for path in originals.glob("*.jar"))
    for name in jars:
        if name not in claimed_outer:
            print(f"error: {name}: on disk but claimed by no builds.toml row")
            problems += 1
    for name in sorted(path.name for path in originals.glob("*.zip")):
        if name not in claimed_outer:
            print(f"error: {name}: on disk but claimed by no builds.toml row")
            problems += 1

    jads = sorted(path.name for path in originals.glob("*.jad"))
    strays = sorted(
        path.name
        for path in originals.iterdir()
        if path.suffix not in (".jar", ".jad", ".zip")
    )
    for name in strays:
        print(f"error: {name}: unexpected file in the evidence directory")
        problems += 1

    if problems:
        print(f"FAILED: {problems} problem(s)")
        return 1
    print(
        f"ok: {len(claimed)} payload occurrences verified against "
        f"{len(rows)} manifest rows; {len(jars)} jars, "
        f"{len(claimed_outer) - len(jars)} zip wrappers, "
        f"{len(jads)} jad companions on disk"
    )
    return 0


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--originals", type=Path, default=ORIGINALS)
    args = parser.parse_args()
    sys.exit(verify(args.originals))
