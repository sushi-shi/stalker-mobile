#!/usr/bin/env python3
"""Validate that recovered method bodies do not carry unexplained literals.

Naming every field and method still leaves the *values* inside those bodies
unexplained: serialized codes, table indices, and route bytes appear as bare
numbers. This validator closes that gap in two ways.

1. A reviewed ledger (``literals.toml``) explains literals by domain. A rule
   binds a source, an optional member and role, and an optional value set to a
   recovered meaning plus evidence. Literals matched by a rule are accounted
   for.

2. Everything still unexplained is counted per source file and compared with a
   checked-in budget. The budget is a ratchet: exceeding it fails, and matching
   a lower count fails too so the recorded numbers stay honest. New magic
   numbers therefore cannot be introduced, and the remaining ones can only be
   driven down.

Literals that are structural rather than serialized (0, 1, 2, -1) and the
generated semantic constant sources, which exist precisely to define these
domains, are exempt.
"""

from __future__ import annotations

import argparse
import collections
import sys
import tomllib
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

from java_literal_scan import STRUCTURAL_VALUES, Literal, scan_tree  # noqa: E402


ROOT = Path(__file__).resolve().parents[2]
CANONICAL = ROOT / "java/reconstruction/mappings/m3g-n70"
SOURCE_ROOT = ROOT / "java/src/main/java/defpackage"

def constant_holder_sources(class_map_path: Path) -> set[str]:
    """Auxiliary sources exist to define these domains.

    Their declarations are the explanation for a value, not a use of a magic
    number, so they are exempt. Reading the list from classes.toml keeps the
    exemption in step with the tree instead of drifting from a hardcoded copy.
    """
    with class_map_path.open("rb") as stream:
        class_map = tomllib.load(stream)
    return {f"{name}.java" for name in class_map.get("auxiliary_sources", [])}


# Populated from classes.toml at import time so tests and the CLI agree.
GENERATED_SOURCES = constant_holder_sources(CANONICAL / "classes.toml")


class Rule:
    def __init__(self, raw: dict, index: int):
        self.id = raw.get("id")
        if not self.id:
            raise ValueError(f"rule {index}: missing id")
        for field in ("domain", "meaning"):
            if not raw.get(field):
                raise ValueError(f"{self.id}: missing {field}")
        if not raw.get("evidence"):
            raise ValueError(f"{self.id}: at least one evidence note is required")
        self.domain = raw["domain"]
        self.meaning = raw["meaning"]
        self.evidence = raw["evidence"]
        self.sources = set(raw.get("sources", []))
        self.members = set(raw.get("members", []))
        self.member_contains = list(raw.get("member_contains", []))
        self.roles = set(raw.get("roles", []))
        self.values = {str(value) for value in raw.get("values", [])}
        value_range = raw.get("value_range")
        if value_range is not None and len(value_range) != 2:
            raise ValueError(f"{self.id}: value_range needs exactly two bounds")
        self.value_range = tuple(value_range) if value_range else None
        self.matched = 0

    def matches(self, literal: Literal) -> bool:
        if self.sources and literal.source not in self.sources:
            return False
        if self.members and literal.member not in self.members:
            return False
        if self.member_contains and not any(
            fragment in literal.member for fragment in self.member_contains
        ):
            return False
        if self.roles and literal.role not in self.roles:
            return False
        if self.values and literal.value not in self.values:
            return False
        if self.value_range is not None:
            try:
                value = int(literal.value, 0)
            except ValueError:
                return False
            if not self.value_range[0] <= value <= self.value_range[1]:
                return False
        return True


def load_ledger(path: Path) -> tuple[list[Rule], dict[str, int]]:
    with path.open("rb") as stream:
        document = tomllib.load(stream)
    if document.get("schema_version") != 1:
        raise ValueError(f"{path}: unsupported or missing schema_version")
    rules = [Rule(raw, index) for index, raw in enumerate(document.get("rules", []))]
    identifiers = [rule.id for rule in rules]
    if len(identifiers) != len(set(identifiers)):
        raise ValueError(f"{path}: duplicate rule ids")
    budget = document.get("unexplained_budget", {})
    if not isinstance(budget, dict):
        raise ValueError(f"{path}: unexplained_budget must be a table")
    return rules, {key: int(value) for key, value in budget.items()}


def classify_all(
    literals: list[Literal], rules: list[Rule]
) -> tuple[list[Literal], int]:
    unexplained: list[Literal] = []
    explained = 0
    for literal in literals:
        if literal.source in GENERATED_SOURCES:
            continue
        if literal.value in STRUCTURAL_VALUES:
            continue
        for rule in rules:
            if rule.matches(literal):
                rule.matched += 1
                explained += 1
                break
        else:
            unexplained.append(literal)
    return unexplained, explained


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--source-root", type=Path, default=SOURCE_ROOT)
    parser.add_argument("--ledger", type=Path, default=CANONICAL / "literals.toml")
    parser.add_argument(
        "--write-budget",
        action="store_true",
        help="rewrite the recorded budget from the current tree",
    )
    parser.add_argument("--list", type=str, default=None, help="list gaps for one source")
    arguments = parser.parse_args()

    rules, budget = load_ledger(arguments.ledger)
    literals = scan_tree(arguments.source_root)
    unexplained, explained = classify_all(literals, rules)
    counts = collections.Counter(literal.source for literal in unexplained)

    if arguments.list:
        for literal in unexplained:
            if literal.source == arguments.list:
                print(
                    f"{literal.source}:{literal.line} {literal.member} "
                    f"[{literal.role}] {literal.value}  {literal.context}"
                )
        return 0

    if arguments.write_budget:
        lines = [
            f'"{source}" = {count}' for source, count in sorted(counts.items())
        ]
        print("\n".join(lines))
        return 0

    failures: list[str] = []
    for source, count in sorted(counts.items()):
        allowed = budget.get(source)
        if allowed is None:
            failures.append(
                f"{source}: {count} unexplained literals but no recorded budget"
            )
        elif count > allowed:
            failures.append(
                f"{source}: {count} unexplained literals exceeds budget {allowed}"
            )
        elif count < allowed:
            failures.append(
                f"{source}: {count} unexplained literals is below the recorded "
                f"budget {allowed}; lower the budget to lock in the improvement"
            )
    for source in sorted(set(budget) - set(counts)):
        if budget[source] != 0:
            failures.append(
                f"{source}: recorded budget {budget[source]} but no unexplained "
                f"literals remain; set it to 0 or remove the entry"
            )
    unused = [rule.id for rule in rules if rule.matched == 0]
    if unused:
        failures.append(f"ledger rules match nothing: {', '.join(sorted(unused))}")

    if failures:
        for failure in failures:
            print(f"error: {failure}", file=sys.stderr)
        return 1

    total_unexplained = sum(counts.values())
    considered = explained + total_unexplained
    percent = 100.0 * explained / considered if considered else 100.0
    print(
        f"validated canonical literals: {explained}/{considered} explained "
        f"({percent:.1f}%) by {len(rules)} reviewed rules, "
        f"{total_unexplained} remaining within budget"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
