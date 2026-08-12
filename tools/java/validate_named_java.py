#!/usr/bin/env python3
"""Validate completeness and provenance of the canonical named Java tree."""

from __future__ import annotations

import argparse
import re
import sqlite3
import tomllib
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
DECLARATION = re.compile(
    r"public\s+(?:final\s+)?(?:class|interface|enum)\s+(\w+)"
)
FATAL_MARKERS = (
    "??",
    "JADX ERROR",
    "Method not decompiled",
    "UnsupportedOperationException(\"Method not decompiled",
)
VALID_CONFIDENCE = {"high", "medium", "provisional"}


def read_class_mappings(
    path: Path,
) -> tuple[dict[str, str], list[tuple[str, str, str, str, str]]]:
    classes: dict[str, str] = {}
    members: list[tuple[str, str, str, str, str]] = []
    owner: str | None = None
    for line_number, raw_line in enumerate(path.read_text().splitlines(), 1):
        if not raw_line or raw_line.startswith("#") or raw_line.startswith("tiny\t"):
            continue
        columns = raw_line.split("\t")
        if columns[0] == "c" and len(columns) == 3:
            owner = columns[1]
            if owner in classes:
                raise ValueError(f"{path}:{line_number}: duplicate class mapping")
            classes[owner] = columns[2]
        elif columns[0] == "" and len(columns) == 5 and columns[1] in {"f", "m"}:
            if owner is None:
                raise ValueError(f"{path}:{line_number}: member without an owner")
            members.append(
                (owner, columns[1], columns[2], columns[3], columns[4])
            )
        else:
            raise ValueError(f"{path}:{line_number}: unsupported Tiny mapping row")
    return classes, members


def reviewed_members(
    symbols: dict, archive: str
) -> set[tuple[str, str, str, str, str]]:
    accepted: set[tuple[str, str, str, str, str]] = set()
    for semantic_class in symbols.get("classes", []):
        class_occurrence = next(
            (
                occurrence
                for occurrence in semantic_class.get("occurrences", [])
                if occurrence.get("archive") == archive
            ),
            None,
        )
        if class_occurrence is None:
            continue
        owner = class_occurrence["obfuscated_name"]
        for kind, table in (("f", "fields"), ("m", "methods")):
            for member in semantic_class.get(table, []):
                for occurrence in member.get("occurrences", []):
                    if occurrence.get("archive") == archive:
                        accepted.add(
                            (
                                owner,
                                kind,
                                occurrence["descriptor"],
                                occurrence["obfuscated_name"],
                                member["semantic_name"],
                            )
                        )
        for method in semantic_class.get("methods", []):
            archives = method.get(
                "archives",
                [
                    occurrence["archive"]
                    for occurrence in semantic_class.get("occurrences", [])
                ],
            )
            descriptor = method.get("descriptor") or method.get(
                "archive_descriptors", {}
            ).get(archive)
            if archive in archives and descriptor:
                accepted.add(
                    (
                        owner,
                        "m",
                        descriptor,
                        method["obfuscated_name"],
                        method["semantic_name"],
                    )
                )
    return accepted


def validate(
    class_map_path: Path,
    mappings_path: Path,
    database_path: Path,
    symbols_path: Path,
    source_root: Path,
) -> tuple[int, int, int]:
    with class_map_path.open("rb") as stream:
        class_map = tomllib.load(stream)
    with symbols_path.open("rb") as stream:
        symbols = tomllib.load(stream)

    if class_map.get("schema_version") != 1:
        raise ValueError(f"{class_map_path}: unsupported schema_version")
    entries = class_map.get("classes", [])
    obfuscated_names = [entry.get("obfuscated_name") for entry in entries]
    semantic_names = [entry.get("semantic_name") for entry in entries]
    if len(obfuscated_names) != len(set(obfuscated_names)):
        raise ValueError(f"{class_map_path}: duplicate obfuscated names")
    if len(semantic_names) != len(set(semantic_names)):
        raise ValueError(f"{class_map_path}: duplicate semantic names")
    for entry in entries:
        if entry.get("confidence") not in VALID_CONFIDENCE:
            raise ValueError(
                f"{class_map_path}: invalid confidence for {entry.get('obfuscated_name')}"
            )
        if not entry.get("role") or not entry.get("evidence"):
            raise ValueError(
                f"{class_map_path}: incomplete evidence for {entry.get('obfuscated_name')}"
            )

    archive = class_map["archive"]
    connection = sqlite3.connect(f"file:{database_path}?mode=ro", uri=True)
    try:
        original_names = {
            row[0]
            for row in connection.execute(
                """SELECT c.internal_name FROM classes c
                   JOIN builds b ON b.id=c.build_id WHERE b.archive=?""",
                (archive,),
            )
        }
    finally:
        connection.close()
    if set(obfuscated_names) != original_names:
        missing = sorted(original_names - set(obfuscated_names))
        extra = sorted(set(obfuscated_names) - original_names)
        raise ValueError(
            f"{class_map_path}: original-bytecode coverage mismatch; "
            f"missing={missing}, extra={extra}"
        )

    mappings, member_mappings = read_class_mappings(mappings_path)
    expected_mappings = dict(zip(obfuscated_names, semantic_names, strict=True))
    if mappings != expected_mappings:
        raise ValueError(f"{mappings_path}: class mappings differ from classes.toml")

    accepted_members = reviewed_members(symbols, archive)
    unknown_members = [member for member in member_mappings if member not in accepted_members]
    if unknown_members:
        raise ValueError(f"{mappings_path}: unreviewed member mappings {unknown_members}")

    auxiliary_sources = class_map.get("auxiliary_sources", [])
    if len(auxiliary_sources) != len(set(auxiliary_sources)):
        raise ValueError(f"{class_map_path}: duplicate auxiliary sources")
    expected_sources = {
        Path(f"{name}.java") for name in [*semantic_names, *auxiliary_sources]
    }
    actual_sources = {
        path.relative_to(source_root)
        for path in source_root.rglob("*.java")
        if path.is_file()
    }
    if actual_sources != expected_sources:
        missing = sorted(str(path) for path in expected_sources - actual_sources)
        extra = sorted(str(path) for path in actual_sources - expected_sources)
        raise ValueError(
            f"{source_root}: source coverage mismatch; missing={missing}, extra={extra}"
        )

    warning_count = 0
    reverse_mappings = {semantic: obfuscated for obfuscated, semantic in mappings.items()}
    source_texts: dict[str, str] = {}
    for relative in sorted(actual_sources):
        source = source_root / relative
        text = source.read_text()
        semantic_name = relative.stem
        source_texts[semantic_name] = text
        declaration = DECLARATION.search(text)
        if declaration is None or declaration.group(1) != semantic_name:
            raise ValueError(f"{source}: public declaration does not match filename")
        obfuscated_name = reverse_mappings.get(semantic_name)
        if obfuscated_name is not None and f"renamed from: {obfuscated_name}" not in text:
            raise ValueError(f"{source}: missing original class-name provenance")
        for marker in FATAL_MARKERS:
            if marker in text:
                raise ValueError(f"{source}: contains fatal decompiler marker {marker!r}")
        warning_count += text.count("JADX WARN")

    for owner, _kind, _descriptor, _obfuscated_name, semantic_name in member_mappings:
        owner_source = source_texts[mappings[owner]]
        if re.search(rf"\b{re.escape(semantic_name)}\b", owner_source) is None:
            raise ValueError(
                f"{source_root / (mappings[owner] + '.java')}: mapped member "
                f"{semantic_name!r} is absent from its owner source"
            )

    game_state = (source_root / "GameState.java").read_text()
    semantic_guards = (
        "class ArmorStats",
        "ArmorStats leatherJacketStats",
        "itemWeightTenths(ItemType itemType)",
        "itemPrice(ItemType itemType)",
        "applyArmorStats(ArmorStats armorStats",
    )
    for semantic_guard in semantic_guards:
        if semantic_guard not in game_state:
            raise ValueError(
                f"{source_root / 'GameState.java'}: missing reviewed semantic guard "
                f"{semantic_guard!r}"
            )
    if "short[] leatherJacketStats" in game_state:
        raise ValueError(
            f"{source_root / 'GameState.java'}: armor stats regressed to raw short arrays"
        )

    return len(entries), len(member_mappings), warning_count


def main() -> int:
    parser = argparse.ArgumentParser()
    canonical = ROOT / "java/reconstruction/mappings/m3g-n70"
    parser.add_argument("--class-map", type=Path, default=canonical / "classes.toml")
    parser.add_argument("--mappings", type=Path, default=canonical / "mappings.tiny")
    parser.add_argument(
        "--database",
        type=Path,
        default=ROOT / "_reference/java-symbols.sqlite3",
    )
    parser.add_argument(
        "--symbols", type=Path, default=ROOT / "java/reconstruction/symbols.toml"
    )
    parser.add_argument(
        "--source-root", type=Path, default=ROOT / "java/src/main/java/defpackage"
    )
    arguments = parser.parse_args()
    class_count, member_count, warning_count = validate(
        arguments.class_map,
        arguments.mappings,
        arguments.database,
        arguments.symbols,
        arguments.source_root,
    )
    print(
        f"validated complete named N70 baseline: {class_count} classes, "
        f"{member_count} reviewed member mappings, {warning_count} JADX warnings pending review"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
