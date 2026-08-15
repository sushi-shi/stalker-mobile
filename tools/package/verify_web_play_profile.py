#!/usr/bin/env python3
"""Verify a built site tree is a deployable safe-profile play bundle.

The safe profile must carry the playable page and the WASM engine while
exposing none of the local research corpus: no source blobs, no derived
media, no placement manifests, and no original archives. This runs as part
of `just package-web-play` and fails the recipe on any violation.
"""

from __future__ import annotations

import argparse
import pathlib
import sys


def fail(message: str) -> None:
    print(f"error: {message}", file=sys.stderr)
    sys.exit(1)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument(
        "dist",
        type=pathlib.Path,
        help="the built site directory (web/_dist)",
    )
    arguments = parser.parse_args()
    dist: pathlib.Path = arguments.dist
    if not dist.is_dir():
        fail(f"{dist} is not a directory; run the safe site build first")

    play = dist / "play" / "index.html"
    if not play.is_file():
        fail(f"the play page is missing ({play})")

    wasm = sorted((dist / "wasm").rglob("*.wasm")) if (dist / "wasm").is_dir() else []
    if not wasm:
        fail("no WASM engine bundle under wasm/")

    for forbidden in ["generated/blobs", "generated/derived"]:
        path = dist / forbidden
        if path.exists():
            fail(f"safe output must not contain {forbidden} (found {path})")

    jars = sorted(dist.rglob("*.jar"))
    if jars:
        fail(f"safe output must not ship original archives (found {jars[0]})")

    # Placement manifests and level source blobs are full-profile artifacts;
    # in the safe export every resource entry is metadata-only and no asset
    # or placement URLs are written. Guard the two concrete shapes.
    placements = [
        path
        for path in dist.rglob("*placement*")
        if path.is_file() and path.suffix in {".json", ".bin"}
    ]
    if placements:
        fail(f"safe output must not ship placement manifests (found {placements[0]})")

    print(f"ok: {dist} is a safe-profile play bundle ({len(wasm)} wasm module(s))")


if __name__ == "__main__":
    main()
