#!/usr/bin/env python3
"""Verify a built site tree is a deployable safe-profile play bundle.

Three packaging profiles meet in a built site tree and each has its own rule:

  * `full` is the local research export - source blobs, derived museum media,
    placement manifests. None of it may appear here.
  * `safe` is the deployable encyclopedia: metadata and provenance only.
  * `play` is the game the visitor actually runs. It carries exactly the
    archive members the engine reads (`apps/stalker-play-export` owns that
    allowlist) and nothing else - no original archive, no research artifact,
    and none of the 2007 Java program.

So this checks two things at once: that the research corpus is absent, and
that the playable content *is* present, because a site that ships the page
and the engine but no content is not a playable bundle - it is the JAR-upload
page this profile replaced. Runs as part of `just package-web-play`.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import pathlib
import sys
import zipfile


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

    # The play content itself. Without it the page cannot start a game.
    manifest_path = dist / "play" / "manifest.json"
    if not manifest_path.is_file():
        fail(f"the play bundle manifest is missing ({manifest_path})")
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        fail(f"{manifest_path} is not valid JSON: {error}")
    bundle = manifest_path.parent / manifest.get("bundle", "")
    if not bundle.is_file():
        fail(f"the play bundle is missing ({bundle})")
    if bundle.stat().st_size != manifest.get("bundle_bytes"):
        fail(
            f"{bundle} is {bundle.stat().st_size} bytes, "
            f"manifest says {manifest.get('bundle_bytes')}"
        )
    digest = hashlib.sha256(bundle.read_bytes()).hexdigest()
    if digest != manifest.get("bundle_sha256"):
        fail(f"{bundle} hashes to {digest}, manifest says {manifest.get('bundle_sha256')}")
    locales = [entry.get("tag") for entry in manifest.get("locales", [])]
    if sorted(locales) != ["cz", "en", "ru"]:
        fail(f"the play bundle must carry the three recovered languages, not {locales}")
    # The bundle is game data, not the original program: no Java classes and
    # no MIDlet manifest may ride along inside it.
    with zipfile.ZipFile(bundle) as archive:
        members = archive.namelist()
    program = [
        name
        for name in members
        if name.endswith(".class") or name.upper().startswith("META-INF/")
    ]
    if program:
        fail(f"the play bundle must not ship the original program (found {program[0]})")
    if "d" not in members:
        fail("the play bundle has no bootstrap data pack `d`")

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

    print(
        f"ok: {dist} is a safe-profile play bundle "
        f"({len(wasm)} wasm module(s), {len(members)} content members, "
        f"{bundle.stat().st_size} bytes, languages {'/'.join(sorted(locales))})"
    )


if __name__ == "__main__":
    main()
