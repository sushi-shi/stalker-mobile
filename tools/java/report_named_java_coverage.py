#!/usr/bin/env python3
"""Report reviewed semantic-member coverage for the canonical Java baseline.

``--summary-only`` is a gate, not a report: `just java-check` runs it beside ten
real checks. It used to print four ratios and `return 0` regardless of what they
said -- and one of the four, the class ratio, was `len(coverage)/len(coverage)`,
a hardcoded 100% that no input could disturb. Coverage could have collapsed to
12 of 667 fields with `just check` still green. The counts below are what the
canonical tree is reviewed to, and the gate holds the run to them.
"""

from __future__ import annotations

import argparse
import sqlite3
import sys
import tomllib
from dataclasses import dataclass
from pathlib import Path

from validate_named_java import read_class_mappings


ROOT = Path(__file__).resolve().parents[2]

# The canonical N70 tree's reviewed inventory. Every member of every class is
# named, so the reviewed and total figures are equal; they are recorded
# separately anyway, because a run where both numbers fall together is exactly
# the silent regression a bare "100%" cannot show. Raise these deliberately
# when the tree grows; never lower one to make a run pass.
EXPECTED_CLASSES = 35
EXPECTED_FIELDS = 667
EXPECTED_METHODS = 402


@dataclass(frozen=True)
class ClassCoverage:
    obfuscated_name: str
    semantic_name: str
    fields: int
    reviewed_fields: int
    methods: int
    reviewed_methods: int


def load_coverage(
    database_path: Path, class_map_path: Path, mappings_path: Path
) -> list[ClassCoverage]:
    with class_map_path.open("rb") as stream:
        class_map = tomllib.load(stream)
    archive = class_map["archive"]
    semantic_names = {
        entry["obfuscated_name"]: entry["semantic_name"]
        for entry in class_map["classes"]
    }
    _, member_mappings = read_class_mappings(mappings_path)
    reviewed = {
        (owner, kind, descriptor, obfuscated_name)
        for owner, kind, descriptor, obfuscated_name, _semantic_name in member_mappings
    }

    connection = sqlite3.connect(database_path)
    connection.row_factory = sqlite3.Row
    class_rows = connection.execute(
        """
        SELECT classes.id, classes.internal_name
        FROM classes
        JOIN builds ON builds.id = classes.build_id
        WHERE builds.archive = ?
        ORDER BY classes.internal_name
        """,
        (archive,),
    ).fetchall()
    database_names = {row["internal_name"] for row in class_rows}
    if database_names != set(semantic_names):
        raise ValueError(
            f"{database_path}: canonical class coverage differs from {class_map_path}"
        )

    result: list[ClassCoverage] = []
    for row in class_rows:
        owner = row["internal_name"]
        fields = connection.execute(
            "SELECT obfuscated_name, descriptor FROM fields WHERE class_id = ?",
            (row["id"],),
        ).fetchall()
        methods = connection.execute(
            """
            SELECT obfuscated_name, descriptor
            FROM methods
            WHERE class_id = ? AND obfuscated_name NOT IN ('<init>', '<clinit>')
            """,
            (row["id"],),
        ).fetchall()
        result.append(
            ClassCoverage(
                obfuscated_name=owner,
                semantic_name=semantic_names[owner],
                fields=len(fields),
                reviewed_fields=sum(
                    (owner, "f", field["descriptor"], field["obfuscated_name"])
                    in reviewed
                    for field in fields
                ),
                methods=len(methods),
                reviewed_methods=sum(
                    (owner, "m", method["descriptor"], method["obfuscated_name"])
                    in reviewed
                    for method in methods
                ),
            )
        )
    connection.close()
    return result


def main() -> int:
    canonical = ROOT / "java/reconstruction/mappings/m3g-n70"
    parser = argparse.ArgumentParser()
    parser.add_argument(
        "--database", type=Path, default=ROOT / "_reference/java-symbols.sqlite3"
    )
    parser.add_argument("--class-map", type=Path, default=canonical / "classes.toml")
    parser.add_argument("--mappings", type=Path, default=canonical / "mappings.tiny")
    parser.add_argument("--summary-only", action="store_true")
    arguments = parser.parse_args()
    coverage = load_coverage(
        arguments.database, arguments.class_map, arguments.mappings
    )

    if not arguments.summary_only:
        print("| Class | Fields | Methods |")
        print("|---|---:|---:|")
        for entry in sorted(coverage, key=lambda item: item.semantic_name.casefold()):
            print(
                f"| {entry.semantic_name} (`{entry.obfuscated_name}`) "
                f"| {entry.reviewed_fields}/{entry.fields} "
                f"| {entry.reviewed_methods}/{entry.methods} |"
            )
        print()
    reviewed_fields = sum(entry.reviewed_fields for entry in coverage)
    fields = sum(entry.fields for entry in coverage)
    reviewed_methods = sum(entry.reviewed_methods for entry in coverage)
    methods = sum(entry.methods for entry in coverage)
    unreviewed = [
        entry.semantic_name
        for entry in coverage
        if entry.reviewed_fields != entry.fields or entry.reviewed_methods != entry.methods
    ]
    print(
        f"Reviewed semantic coverage: {len(coverage)} classes, "
        f"{reviewed_fields}/{fields} fields, {reviewed_methods}/{methods} methods "
        "(constructors and class initializers excluded)."
    )
    if not arguments.summary_only:
        return 0

    errors = []
    if unreviewed:
        errors.append(f"classes with unreviewed members: {sorted(unreviewed)}")
    for label, found, expected in (
        ("classes", len(coverage), EXPECTED_CLASSES),
        ("reviewed fields", reviewed_fields, EXPECTED_FIELDS),
        ("total fields", fields, EXPECTED_FIELDS),
        ("reviewed methods", reviewed_methods, EXPECTED_METHODS),
        ("total methods", methods, EXPECTED_METHODS),
    ):
        if found != expected:
            errors.append(f"{label}: expected {expected}, found {found}")
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
