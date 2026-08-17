#!/usr/bin/env python3
"""Validate the reviewed content-layer policies against the catalogs.

`java/reconstruction/content/` holds claims about how builds differ in content:
which build each localisation directory came from, which builds ship which enemy
skins, and what varies along the language axis. Each claim is recomputed here
from `_reference/resources.sqlite3` and `_reference/java-symbols.sqlite3` so a
stale policy fails rather than quietly misleading a reader.

Claims that depend on a gitignored artifact are skipped when it is absent rather
than failing, so a fresh clone can still run the gate.
"""

from __future__ import annotations

import argparse
import collections
import hashlib
import json
import re
import sqlite3
import sys
import tomllib
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
CONTENT = ROOT / "java/reconstruction/content"
SKIN_NAME = re.compile(r"p[a-z]+\.png")


def connect(database: Path) -> sqlite3.Connection:
    return sqlite3.connect(f"file:{database}?mode=ro", uri=True)


def validate_localization(path: Path, resources: Path, extracted: Path) -> list[str]:
    """Check the recorded source pack, and the file hashes when present."""
    with path.open("rb") as stream:
        document = tomllib.load(stream)
    if document.get("schema_version") != 1:
        return [f"{path.name}: unsupported schema_version"]

    problems: list[str] = []
    connection = connect(resources)
    try:
        for language in document["languages"]:
            archive = language["source_archive"]
            row = connection.execute(
                """SELECT r.sha256 FROM occurrences o
                   JOIN builds b ON b.id=o.build_id
                   JOIN resources r ON r.id=o.resource_id
                   WHERE o.path='d' AND b.archive=?""",
                (archive,),
            ).fetchone()
            if row is None:
                problems.append(f"{path.name}: {archive} has no `d` pack")
                continue
            if row[0] != language["data_pack_sha256"]:
                problems.append(
                    f"{path.name}: {language['id']} records data pack "
                    f"{language['data_pack_sha256'][:12]} but {archive} ships "
                    f"{row[0][:12]}"
                )
            directory = extracted / language["id"]
            if not directory.exists():
                continue
            for entry in language.get("files", []):
                candidate = directory / entry["name"]
                if not candidate.exists():
                    problems.append(f"{path.name}: missing {candidate}")
                    continue
                payload = candidate.read_bytes()
                if hashlib.sha256(payload).hexdigest() != entry["sha256"]:
                    problems.append(f"{path.name}: {candidate} does not match")
                if len(payload) != entry["size"]:
                    problems.append(f"{path.name}: {candidate} size differs")
    finally:
        connection.close()
    return problems


def validate_enemy_skins(path: Path, resources: Path, symbols: Path) -> list[str]:
    """Recompute both tiers from packaged assets and from bytecode references."""
    with path.open("rb") as stream:
        document = tomllib.load(stream)
    if document.get("schema_version") != 1:
        return [f"{path.name}: unsupported schema_version"]

    problems: list[str] = []
    packaged: dict[str, set[str]] = collections.defaultdict(set)
    connection = connect(resources)
    try:
        for archive, resource_path in connection.execute(
            """SELECT b.archive, o.path FROM occurrences o
               JOIN builds b ON b.id=o.build_id
               WHERE b.lineage='m3g'"""
        ):
            if SKIN_NAME.fullmatch(resource_path):
                packaged[archive].add(resource_path)
    finally:
        connection.close()

    referenced: dict[str, set[str]] = collections.defaultdict(set)
    connection = connect(symbols)
    try:
        for archive, strings in connection.execute(
            """SELECT b.archive, m.strings_json FROM methods m
               JOIN classes c ON c.id=m.class_id
               JOIN builds b ON b.id=c.build_id
               WHERE b.lineage='m3g' AND m.strings_json IS NOT NULL"""
        ):
            for value in json.loads(strings):
                if SKIN_NAME.fullmatch(value):
                    referenced[archive].add(value)
    finally:
        connection.close()

    # The load-bearing claim: assets and code agree in every M3G build.
    for archive in sorted(set(packaged) | set(referenced)):
        if packaged.get(archive, set()) != referenced.get(archive, set()):
            problems.append(
                f"{path.name}: {archive} packages "
                f"{sorted(packaged.get(archive, set()))} but references "
                f"{sorted(referenced.get(archive, set()))}"
            )

    for policy in document["policies"]:
        expected = set(policy["textures"])
        declared = sorted(policy["archives"])
        if len(declared) != policy["archive_count"]:
            problems.append(f"{path.name}: {policy['id']} archive_count is stale")
        actual = sorted(a for a, skins in packaged.items() if skins == expected)
        if declared != actual:
            problems.append(
                f"{path.name}: {policy['id']} membership is stale; "
                f"catalog says {len(actual)} archives"
            )
    return problems


def validate_weapon_audio(path: Path, resources: Path, symbols: Path) -> list[str]:
    """Recompute each build's combat-audio tier from bytecode and packaged assets.

    The tier follows from two machine-checkable facts, never from the archive
    name: whether `GameState.fireWeapon` reaches the build's MMAPI audio class,
    and whether its constants include 4, the pistol's own track index. The
    obfuscated letter of that audio class differs per build, so it is resolved
    per build from what the class actually touches.
    """
    with path.open("rb") as stream:
        document = tomllib.load(stream)
    if document.get("schema_version") != 1:
        return [f"{path.name}: unsupported schema_version"]

    problems: list[str] = []
    connection = connect(symbols)
    try:
        audio_classes: dict[str, set[str]] = collections.defaultdict(set)
        for archive, internal in connection.execute(
            """SELECT DISTINCT b.archive, c.internal_name FROM methods m
               JOIN classes c ON c.id=m.class_id JOIN builds b ON b.id=c.build_id
               WHERE b.lineage='m3g' AND m.calls_json LIKE '%microedition/media%'"""
        ):
            audio_classes[archive].add(internal)
        # Ordinal 32 is fireWeapon, 33 is applyDamage, per variants/game-state.toml.
        fire = dict(
            (archive, (json.loads(calls), json.loads(numbers)))
            for archive, calls, numbers in connection.execute(
                """SELECT b.archive, m.calls_json, m.numbers_json FROM methods m
                   JOIN classes c ON c.id=m.class_id JOIN builds b ON b.id=c.build_id
                   WHERE c.internal_name='g' AND m.ordinal=32 AND b.lineage='m3g'"""
            )
        )
        damage = dict(
            (archive, json.loads(numbers))
            for archive, numbers in connection.execute(
                """SELECT b.archive, m.numbers_json FROM methods m
                   JOIN classes c ON c.id=m.class_id JOIN builds b ON b.id=c.build_id
                   WHERE c.internal_name='g' AND m.ordinal=33 AND b.lineage='m3g'"""
            )
        )
    finally:
        connection.close()

    connection = connect(resources)
    try:
        tracks: collections.Counter = collections.Counter()
        for (archive,) in connection.execute(
            """SELECT b.archive FROM occurrences o JOIN builds b ON b.id=o.build_id
               JOIN resources r ON r.id=o.resource_id
               WHERE b.lineage='m3g' AND r.kind LIKE 'audio/%'"""
        ):
            tracks[archive] += 1
    finally:
        connection.close()

    observed: dict[str, str] = {}
    for archive, (calls, numbers) in fire.items():
        owners = audio_classes.get(archive, set())
        fires = any(call.split(".")[0] in owners for call in calls)
        if not fires:
            observed[archive] = "weapon-audio-silent"
        elif 4 in numbers:
            observed[archive] = "weapon-audio-pistol-distinct"
        else:
            observed[archive] = "weapon-audio-single-track"

    for policy in document["policies"]:
        declared = sorted(policy["archives"])
        actual = sorted(a for a, tier in observed.items() if tier == policy["id"])
        if declared != actual:
            missing = sorted(set(actual) - set(declared))
            extra = sorted(set(declared) - set(actual))
            problems.append(
                f"{path.name}: {policy['id']} membership is stale; bytecode "
                f"adds {missing} and drops {extra}"
            )
            continue
        if len(declared) != policy["archive_count"]:
            problems.append(f"{path.name}: {policy['id']} archive_count is stale")
        expected_tracks = policy.get("audio_track_count")
        for archive in declared:
            if expected_tracks is not None and tracks[archive] != expected_tracks:
                problems.append(
                    f"{path.name}: {archive} packages {tracks[archive]} audio "
                    f"resources, not the declared {expected_tracks}"
                )
            # 200 appears in applyDamage only as the doubled vibration duration.
            millis = 200 if 200 in damage.get(archive, []) else 100
            if millis != policy["damage_vibration_millis"]:
                problems.append(
                    f"{path.name}: {archive} vibrates for {millis} ms, not the "
                    f"declared {policy['damage_vibration_millis']}"
                )

    unclaimed = set(observed) - {a for p in document["policies"] for a in p["archives"]}
    for archive in sorted(unclaimed):
        problems.append(f"{path.name}: {archive} has no declared audio tier")
    return problems


def validate_language_axis(path: Path, resources: Path, manifest: Path) -> list[str]:
    """Recount how many same-device pairs each recorded resource path affects."""
    with path.open("rb") as stream:
        document = tomllib.load(stream)
    if document.get("schema_version") != 1:
        return [f"{path.name}: unsupported schema_version"]

    with manifest.open("rb") as stream:
        builds = tomllib.load(stream)["builds"]
    axes = {b["archive"]: (b["device"], b["language"]) for b in builds}

    connection = connect(resources)
    try:
        contents: dict[str, dict[str, str]] = collections.defaultdict(dict)
        for archive, resource_path, digest in connection.execute(
            """SELECT b.archive, o.path, r.sha256 FROM occurrences o
               JOIN builds b ON b.id=o.build_id
               JOIN resources r ON r.id=o.resource_id"""
        ):
            contents[archive][resource_path] = digest
    finally:
        connection.close()

    counts: collections.Counter = collections.Counter()
    pairs = 0
    archives = sorted(axes)
    for index, first in enumerate(archives):
        for second in archives[index + 1 :]:
            device_a, language_a = axes[first]
            device_b, language_b = axes[second]
            if device_a != device_b or language_a == language_b:
                continue
            pairs += 1
            left, right = contents[first], contents[second]
            for resource_path in set(left) & set(right):
                if left[resource_path] != right[resource_path]:
                    counts[resource_path] += 1

    problems: list[str] = []
    for entry in document["resources"]:
        if entry["of_pairs"] != pairs:
            problems.append(
                f"{path.name}: {entry['path']} records {entry['of_pairs']} pairs "
                f"but the corpus has {pairs}"
            )
        if counts.get(entry["path"], 0) != entry["pairs_affected"]:
            problems.append(
                f"{path.name}: {entry['path']} records "
                f"{entry['pairs_affected']} affected pairs but the catalog says "
                f"{counts.get(entry['path'], 0)}"
            )
    recorded = {entry["path"] for entry in document["resources"]}
    for resource_path in counts:
        if resource_path not in recorded:
            problems.append(
                f"{path.name}: {resource_path} varies by language but is unrecorded"
            )
    return problems


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--resources", type=Path, default=ROOT / "_reference/resources.sqlite3"
    )
    parser.add_argument(
        "--symbols", type=Path, default=ROOT / "_reference/java-symbols.sqlite3"
    )
    parser.add_argument(
        "--manifest", type=Path, default=ROOT / "java/reconstruction/builds.toml"
    )
    parser.add_argument(
        "--localization", type=Path, default=ROOT / "_reference/localization"
    )
    parser.add_argument(
        "--skip-without-catalogs",
        action="store_true",
        help="return success when the generated catalogs are absent, saying so "
        "on stderr; without it a missing catalog is a failure",
    )
    arguments = parser.parse_args()

    # A gate whose inputs are Git-ignored cannot treat their absence as a pass.
    # `just java-builds-check` runs this inside `just check`, and returning 0
    # here silently retired four policy validators -- localisation provenance,
    # enemy-skin tiers, the language axis and weapon-audio tiers -- on every
    # machine whose catalogs were not built. `--skip-without-catalogs` keeps the
    # old behaviour for callers that genuinely want it, but it has to be asked
    # for, and it says on stderr that nothing was checked.
    missing = [
        str(path)
        for path in (arguments.resources, arguments.symbols)
        if not path.exists()
    ]
    if missing:
        if arguments.skip_without_catalogs:
            print(
                f"NOT CHECKED: content policies need catalogs {missing}; "
                "run `just catalog` and `just java-symbols`",
                file=sys.stderr,
            )
            return 0
        print(
            f"content policy catalogs are missing: {missing}. Build them with "
            "`just catalog` and `just java-symbols`, or pass "
            "--skip-without-catalogs to accept an unchecked run.",
            file=sys.stderr,
        )
        return 1

    problems: list[str] = []
    problems += validate_localization(
        CONTENT / "localization.toml", arguments.resources, arguments.localization
    )
    problems += validate_enemy_skins(
        CONTENT / "enemy-skins.toml", arguments.resources, arguments.symbols
    )
    problems += validate_language_axis(
        CONTENT / "language-axis.toml", arguments.resources, arguments.manifest
    )
    problems += validate_weapon_audio(
        CONTENT / "weapon-audio.toml", arguments.resources, arguments.symbols
    )

    if problems:
        for problem in problems:
            print(f"error: {problem}", file=sys.stderr)
        return 1
    print(
        "validated content policies: localisation provenance, enemy skin tiers, "
        "the language axis, and combat audio tiers"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
