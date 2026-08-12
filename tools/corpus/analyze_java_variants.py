#!/usr/bin/env python3
"""Summarize exact and normalized Java class-tree variants in the corpus."""

from __future__ import annotations

import argparse
import hashlib
import sqlite3
import tomllib
from collections import defaultdict
from dataclasses import dataclass
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]


@dataclass(frozen=True)
class BuildTree:
    archive: str
    lineage: str
    exact_sha256: str
    shape_sha256: str
    class_count: int


def _digest(lines: list[str]) -> str:
    digest = hashlib.sha256()
    for line in lines:
        digest.update(line.encode("utf-8"))
        digest.update(b"\n")
    return digest.hexdigest()


def load_build_trees(database: Path) -> list[BuildTree]:
    connection = sqlite3.connect(f"file:{database}?mode=ro", uri=True)
    try:
        rows = connection.execute(
            """SELECT b.archive, b.lineage, c.internal_name, c.sha256,
                      c.shape_sha256
               FROM builds b
               JOIN classes c ON c.build_id=b.id
               ORDER BY b.archive, c.internal_name"""
        )
        classes: dict[tuple[str, str], list[tuple[str, str, str]]] = defaultdict(list)
        for archive, lineage, internal_name, exact, shape in rows:
            classes[(archive, lineage)].append((internal_name, exact, shape))
    finally:
        connection.close()

    result = []
    for (archive, lineage), entries in sorted(classes.items()):
        exact_lines = [f"{name}\0{exact}" for name, exact, _ in entries]
        # Class names differ across obfuscation runs and lineages. The catalog's
        # class-shape hash already normalizes game-owned symbols, so its multiset
        # is the useful source-structure identity.
        shape_lines = sorted(shape for _, _, shape in entries)
        result.append(
            BuildTree(
                archive=archive,
                lineage=lineage,
                exact_sha256=_digest(exact_lines),
                shape_sha256=_digest(shape_lines),
                class_count=len(entries),
            )
        )
    return result


def load_class_maps(database: Path) -> dict[str, dict[str, tuple[str, str]]]:
    connection = sqlite3.connect(f"file:{database}?mode=ro", uri=True)
    try:
        rows = connection.execute(
            """SELECT b.archive, c.internal_name, c.sha256, c.shape_sha256
               FROM builds b
               JOIN classes c ON c.build_id=b.id
               ORDER BY b.archive, c.internal_name"""
        )
        result: dict[str, dict[str, tuple[str, str]]] = defaultdict(dict)
        for archive, internal_name, exact, shape in rows:
            result[archive][internal_name] = (exact, shape)
        return dict(result)
    finally:
        connection.close()


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--database", type=Path, default=ROOT / "_reference/java-symbols.sqlite3"
    )
    parser.add_argument(
        "--manifest", type=Path, default=ROOT / "java/reconstruction/builds.toml"
    )
    arguments = parser.parse_args()

    exact_groups: dict[tuple[str, str], list[BuildTree]] = defaultdict(list)
    shape_groups: dict[tuple[str, str], list[BuildTree]] = defaultdict(list)
    for tree in load_build_trees(arguments.database):
        exact_groups[(tree.lineage, tree.exact_sha256)].append(tree)
        shape_groups[(tree.lineage, tree.shape_sha256)].append(tree)

    print("exact class trees")
    for (lineage, fingerprint), builds in sorted(exact_groups.items()):
        archives = ", ".join(build.archive for build in builds)
        print(f"{lineage}\t{fingerprint}\t{len(builds)}\t{archives}")
    print("normalized class-shape trees")
    for (lineage, fingerprint), builds in sorted(shape_groups.items()):
        archives = ", ".join(build.archive for build in builds)
        print(f"{lineage}\t{fingerprint}\t{len(builds)}\t{archives}")

    with arguments.manifest.open("rb") as stream:
        manifest = tomllib.load(stream)
    representatives = {
        lineage["id"]: lineage["representative"] for lineage in manifest["lineages"]
    }
    build_lineages = {build["archive"]: build["lineage"] for build in manifest["builds"]}
    class_maps = load_class_maps(arguments.database)
    print("class deltas from lineage representative")
    print("lineage\tarchive\trepresentative\texact\tshape\tchanged\tonly_build\tonly_rep")
    for archive, lineage in sorted(build_lineages.items()):
        representative = representatives[lineage]
        build_classes = class_maps[archive]
        representative_classes = class_maps[representative]
        shared_names = set(build_classes) & set(representative_classes)
        exact = sum(
            build_classes[name][0] == representative_classes[name][0]
            for name in shared_names
        )
        shape = sum(
            build_classes[name][1] == representative_classes[name][1]
            for name in shared_names
        )
        changed = len(shared_names) - shape
        only_build = len(set(build_classes) - set(representative_classes))
        only_representative = len(set(representative_classes) - set(build_classes))
        print(
            f"{lineage}\t{archive}\t{representative}\t{exact}\t{shape}\t"
            f"{changed}\t{only_build}\t{only_representative}"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
