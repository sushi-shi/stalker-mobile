#!/usr/bin/env python3
"""Materialize the pinned public resource release, or a local checkout/git URL."""

import argparse
import json
import os
from pathlib import Path, PurePosixPath
import shutil
import subprocess
import sys
import tarfile
import tempfile
import urllib.request

from verify import ROOT, sha256, verify

MANIFEST = ROOT / "tools/originals/resources.json"
DESTINATIONS = {
    "originals": "_originals",
    "audio": "crates/stalker-audio/assets",
    "fixtures": "crates/stalker-formats/tests/fixtures",
}


def load_manifest(path: Path = MANIFEST) -> dict:
    manifest = json.loads(path.read_text())
    if not manifest["files"]:
        raise ValueError("empty resource inventory")
    for name in manifest["files"]:
        parts = PurePosixPath(name).parts
        if len(parts) != 2 or parts[0] not in DESTINATIONS or parts[1] in (".", ".."):
            raise ValueError(f"invalid resource path: {name}")
    return manifest


def resource_paths(root: Path, *, installed: bool = False) -> dict[str, Path]:
    paths = {}
    for group, destination in DESTINATIONS.items():
        directory = root / (destination if installed else group)
        for parent in (directory, *directory.parents):
            if parent.is_symlink():
                raise ValueError(f"resource directory must not be a symlink: {parent}")
            if parent == root:
                break
        if directory.exists():
            for path in directory.iterdir():
                if path.is_symlink() or not path.is_file():
                    raise ValueError(f"resource must be a regular file: {path}")
                paths[f"{group}/{path.name}"] = path
    return paths


def validate(root: Path, manifest: dict, *, installed: bool = False, partial: bool = False) -> bool:
    paths = resource_paths(root, installed=installed)
    expected = manifest["files"]
    extra = paths.keys() - expected.keys()
    missing = expected.keys() - paths.keys()
    if extra:
        raise ValueError(f"unexpected resources (preserved): {', '.join(sorted(extra))}")
    if missing and not partial:
        raise ValueError(f"missing resources: {', '.join(sorted(missing))}")
    for name, path in paths.items():
        if sha256(path) != expected[name]:
            raise ValueError(f"resource SHA-256 mismatch (preserved): {path}")
    return not missing


def unpack(archive: Path, destination: Path, manifest: dict) -> None:
    if sha256(archive) != manifest["sha256"]:
        raise ValueError(f"release SHA-256 mismatch: {archive}")
    # Only exact inventory members are accepted; no links or arbitrary paths.
    with tarfile.open(archive, "r:xz") as bundle:
        members = bundle.getmembers()
        names = [member.name for member in members]
        if len(names) != len(set(names)) or set(names) != set(manifest["files"]):
            raise ValueError("release members differ from the pinned inventory")
        if any(not member.isfile() for member in members):
            raise ValueError("release contains a non-regular file")
        bundle.extractall(destination, filter="data")
    validate(destination, manifest)


def download(root: Path, manifest: dict) -> Path:
    cache = root / "_temp/resources"
    cache.mkdir(parents=True, exist_ok=True)
    archive = cache / f"{manifest['sha256']}.tar.xz"
    if archive.exists() and sha256(archive) == manifest["sha256"]:
        return archive
    print(f"Downloading {manifest['url']}", flush=True)
    with tempfile.NamedTemporaryFile(dir=cache, delete=False) as handle:
        temporary = Path(handle.name)
        try:
            request = urllib.request.Request(manifest["url"], headers={"User-Agent": "stalker-mobile-bootstrap"})
            with urllib.request.urlopen(request, timeout=60) as response:
                shutil.copyfileobj(response, handle)
            handle.close()
            if sha256(temporary) != manifest["sha256"]:
                raise ValueError("downloaded release SHA-256 mismatch")
            temporary.replace(archive)
        finally:
            temporary.unlink(missing_ok=True)
    return archive


def materialize(source: Path, root: Path, manifest: dict) -> None:
    validate(source, manifest)
    if verify(source / "originals", root / "java/reconstruction/builds.toml"):
        raise ValueError("source resources failed provenance verification")
    # Check every existing file before writing anything; never delete or replace
    # conflicting archival evidence. Missing files may safely be restored.
    validate(root, manifest, installed=True, partial=True)
    for name in manifest["files"]:
        group, filename = name.split("/")
        target = root / DESTINATIONS[group] / filename
        target.parent.mkdir(parents=True, exist_ok=True)
        if not target.exists():
            with target.open("xb") as output, (source / name).open("rb") as input_file:
                shutil.copyfileobj(input_file, output)
    validate(root, manifest, installed=True)


def fetch(root: Path, source: str = "") -> None:
    manifest = load_manifest(root / "tools/originals/resources.json")
    if not source and validate(root, manifest, installed=True, partial=True):
        if verify(root / "_originals", root / "java/reconstruction/builds.toml"):
            raise ValueError("installed resources failed provenance verification")
        print("Pinned resources already verified; no download needed.")
        return
    with tempfile.TemporaryDirectory(prefix="stalker-resources-") as temporary:
        staging = Path(temporary) / "resources"
        if source and Path(source).is_dir():
            staging = Path(source)
        elif source and not Path(source).is_file():
            subprocess.run(["git", "clone", "--quiet", "--depth", "1", "--", source, str(staging)], check=True)
        else:
            archive = Path(source) if source else download(root, manifest)
            unpack(archive, staging, manifest)
        materialize(staging, root, manifest)
    print(f"Installed and verified {len(manifest['files'])} resource files.")


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", nargs="?", default="", help="local bundle, checkout, or git URL (default: public release)")
    args = parser.parse_args()
    try:
        fetch(ROOT, args.source or os.environ.get("STALKER_RESOURCES", ""))
    except (OSError, ValueError, tarfile.TarError, subprocess.CalledProcessError) as error:
        print(f"error: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
