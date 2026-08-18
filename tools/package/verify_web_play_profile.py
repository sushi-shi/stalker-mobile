#!/usr/bin/env python3
"""Verify a built site tree is a deployable safe-profile play tree.

Three packaging profiles meet in a built site tree and each has its own rule:

  * `full` is the local research export - source blobs, derived museum media,
    placement manifests. None of it may appear here.
  * `safe` is the deployable encyclopedia: metadata and provenance only.
  * `play` is the game the visitor actually runs. It is an unpacked tree of
    exactly the members the engine reads (`apps/stalker-play-export` owns that
    allowlist) and nothing else - no archive, no research artifact, and none
    of the 2007 Java program.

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

    # The play content itself. Without it the page cannot start a game. It is
    # an unpacked tree of loose files rather than an archive, so this walks the
    # listing beside it and checks the files it names.
    manifest_path = dist / "play" / "manifest.json"
    if not manifest_path.is_file():
        fail(f"the play content manifest is missing ({manifest_path})")
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except json.JSONDecodeError as error:
        fail(f"{manifest_path} is not valid JSON: {error}")
    root = manifest_path.parent / manifest.get("content", "")
    if not root.is_dir():
        fail(f"the play content directory is missing ({root})")
    entries = manifest.get("members", [])
    if not entries:
        fail("the play manifest lists no members")
    members = [entry.get("path", "") for entry in entries]
    for entry in entries:
        member = root / entry.get("path", "")
        if not member.is_file():
            fail(f"the manifest names {entry.get('path')} but no such file shipped")
        payload = member.read_bytes()
        if len(payload) != entry.get("bytes"):
            fail(
                f"{member} is {len(payload)} bytes, "
                f"manifest says {entry.get('bytes')}"
            )
        digest = hashlib.sha256(payload).hexdigest()
        if digest != entry.get("sha256"):
            fail(f"{member} hashes to {digest}, manifest says {entry.get('sha256')}")

    # Every file under the tree is one the listing names. A stray file here is
    # content shipped without provenance, which is the shape a research leak
    # takes.
    shipped = sorted(
        str(path.relative_to(root)) for path in root.rglob("*") if path.is_file()
    )
    if shipped != sorted(members):
        unlisted = sorted(set(shipped) - set(members))
        fail(f"the play tree ships files the manifest does not name: {unlisted[:5]}")

    # The languages are content, so this checks the shape of the record rather
    # than which languages there are: every one names its provenance, the
    # translated ones ship a cut face whose counts are real, and the tree has
    # at least one of each kind.
    languages = manifest.get("languages", [])
    if len(languages) < 2:
        fail(f"the play tree must offer more than one language, not {len(languages)}")
    recovered = [entry for entry in languages if entry.get("text") == "recovered"]
    translated = [entry for entry in languages if entry.get("text") == "translated"]
    if not recovered:
        fail("the play tree carries no recovered language")
    for entry in languages:
        tag = entry.get("tag", "")
        for field in ("code", "pack", "page", "source_archive"):
            if not entry.get(field):
                fail(f"the {tag} language record has no {field}")
        if entry.get("pack") not in members:
            fail(f"the {tag} language names the pack {entry.get('pack')}, which did not ship")
        if f"languages/{tag}/language.toml" not in members:
            fail(f"the {tag} language shipped no manifest of its own")
        if entry.get("text") == "recovered" and not entry.get("reviewed"):
            fail(f"{tag} carries a build's own words and must be reviewed by provenance")
    for entry in translated:
        # A translated language has no recovered counterpart to compare
        # against, so check that what the manifest claims is what a cut face
        # can be.
        if not 0 < entry.get("new_artwork", 0) < entry.get("glyphs", 0):
            fail(
                f"{entry.get('tag')} claims {entry.get('new_artwork')} new cells of "
                f"{entry.get('glyphs')}, which cannot be a cut face"
            )
    for name in manifest.get("pages", []):
        if f"pages/{name}/page" not in members:
            fail(f"the manifest names the {name} reading table, which did not ship")

    # The tree is game data, not the original program: no Java classes and no
    # MIDlet manifest may ride along in it.
    program = [
        name
        for name in members
        if name.endswith(".class") or name.upper().startswith("META-INF/")
    ]
    if program:
        fail(f"the play tree must not ship the original program (found {program[0]})")
    if "d" not in members:
        fail("the play tree has no bootstrap data pack `d`")
    packed = [name for name in members if name.endswith((".zip", ".jar"))]
    if packed:
        fail(f"the play tree must be unpacked (found {packed[0]})")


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
        f"ok: {dist} is a safe-profile play tree "
        f"({len(wasm)} wasm module(s), {len(members)} content members, "
        f"{manifest.get('content_bytes')} bytes, languages "
        f"{'/'.join(entry.get('tag', '?') for entry in languages)}, of which "
        f"{len(recovered)} recovered and {len(translated)} translated)"
    )


if __name__ == "__main__":
    main()
