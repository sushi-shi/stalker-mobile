#!/usr/bin/env python3
"""Reproduce the pinned release bundle without modifying any source archive."""

import argparse
from pathlib import Path
import tarfile

from fetch import load_manifest, validate
from verify import sha256, verify


def package(source: Path, output: Path, manifest: dict) -> None:
    validate(source, manifest)
    if verify(source / "originals"):
        raise ValueError("source resources failed provenance verification")
    output.parent.mkdir(parents=True, exist_ok=True)
    with tarfile.open(output, "w:xz", format=tarfile.USTAR_FORMAT) as bundle:
        for name in sorted(manifest["files"]):
            path = source / name
            info = tarfile.TarInfo(name)
            info.size = path.stat().st_size
            info.mode = 0o644
            info.mtime = 0
            with path.open("rb") as handle:
                bundle.addfile(info, handle)
    digest = sha256(output)
    if digest != manifest["sha256"]:
        raise ValueError(f"bundle SHA-256 {digest} differs from the release pin")
    output.with_name(output.name + ".sha256").write_text(f"{digest}  {output.name}\n")
    print(f"{output}: {output.stat().st_size} bytes; SHA-256 {digest}")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("--output", type=Path, default=Path("target/resources/stalker-mobile-resources.tar.xz"))
    args = parser.parse_args()
    package(args.source, args.output, load_manifest())
