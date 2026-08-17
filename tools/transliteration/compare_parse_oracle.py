#!/usr/bin/env python3
"""Compare retail (recovered Java) and candidate (Rust port) state dumps.

This is the central equivalence gate for the port. Both sides run the same
scenario over the same original bytes and serialise the resulting state in one
deterministic format; this compares them.

Three distinct outcomes, deliberately kept apart:

  * a key present in both whose values differ -> **failure**. The candidate
    computes something different from the recovered original.
  * a key only the candidate emits -> **failure**. The candidate has invented
    state the reconstruction does not have, which usually means a field was
    named or shaped wrong.
  * a key only retail emits -> *unmodelled*, counted against a per-scenario
    ratchet in `_reference/parse-oracle/coverage.toml`. The port is built
    incrementally, so this starts high and must only ever fall.

The ratchet is what stops "compared 0 fields, 0 differences" from looking like
success.

Usage:
    python3 tools/transliteration/compare_parse_oracle.py [--scenario data-pack | --all]
                                          [--archive _originals/....jar]
                                          [--update-ratchet]

`--all` walks every scenario the retail oracle declares, so a scenario cannot
be added and then quietly left out of the gate.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from pathlib import Path

try:
    import tomllib
except ModuleNotFoundError:  # pragma: no cover - Python < 3.11
    import tomli as tomllib  # type: ignore[no-redef]

ROOT = Path(__file__).resolve().parents[2]
COVERAGE = ROOT / "_reference" / "parse-oracle" / "coverage.toml"
DEFAULT_ARCHIVE = "nokia-n70_ru.jar"

# One representative per engine lineage, per docs/VARIANTS.md. Every scenario
# that reads original bytes should agree on all four; the port models N70's
# *code*, but its parsers are meant to read any build's *data*.
LINEAGE_ARCHIVES = [
    DEFAULT_ARCHIVE,          # M3G, the semantic and code baseline
    "nokia-6630_en.jar", # M3G, the English semantic reference
    "nokia-e61_ru.jar",  # M3G, landscape
    "sony-ericsson-k300_en.jar", # custom-SE/Mascot
]

# Scenarios that read the archive rather than exercising N70-only game logic.
# Only these are swept across lineages; the rest would be comparing N70 code
# against itself with a different file open, which proves nothing.
ARCHIVE_SCENARIOS = [
    "data-pack",
    "level-parse",
    "game-level-parse",
    "packed-png",
    "text-layout",
    "text-render",
    "text-wrap",
]


def parse_dump(text: str) -> dict[str, str]:
    values: dict[str, str] = {}
    for line in text.splitlines():
        if line.startswith("#") or "=" not in line:
            continue
        key, value = line.split("=", 1)
        values[key] = value
    return values


def emit_retail(scenario: str, archive: Path) -> dict[str, str]:
    result = subprocess.run(
        [
            str(ROOT / "tools/transliteration/emit_parse_oracle.sh"),
            scenario,
            str(archive),
        ],
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise SystemExit(f"retail oracle failed:\n{result.stderr}")
    return parse_dump(result.stdout)


def emit_candidate(scenario: str, archive: Path) -> dict[str, str]:
    result = subprocess.run(
        [
            "cargo", "run", "-q", "-p", "stalker-game-xlat",
            "--bin", "stalker-parse-oracle", "--",
            scenario, str(archive),
        ],
        cwd=ROOT,
        capture_output=True,
        text=True,
    )
    if result.returncode != 0:
        raise SystemExit(f"candidate oracle failed:\n{result.stderr}")
    return parse_dump(result.stdout)


ORACLE_SOURCE = (
    ROOT / "java/src/test/java/defpackage/ParseOracle.java"
)


def declared_scenarios() -> list[str]:
    """Every scenario the retail oracle dispatches on.

    Read from the Java rather than from the ratchet, so a scenario that exists
    but has never been compared shows up as missing coverage instead of being
    silently skipped by a gate that only walks what it already knows about.
    """
    names = re.findall(r'case "([a-z0-9-]+)":', ORACLE_SOURCE.read_text())
    return sorted(set(names))


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--scenario", default="data-pack")
    parser.add_argument(
        "--all",
        action="store_true",
        help="run every scenario the retail oracle declares",
    )
    parser.add_argument(
        "--lineages",
        action="store_true",
        help="run the archive-reading scenarios across one build per lineage",
    )
    parser.add_argument(
        "--archive",
        default=str(ROOT / "_originals" / "nokia-n70_ru.jar"),
    )
    parser.add_argument(
        "--update-ratchet",
        action="store_true",
        help="record improved coverage after reviewing it",
    )
    arguments = parser.parse_args()

    archive = Path(arguments.archive)

    if arguments.lineages:
        failures = []
        declared = set(declared_scenarios())
        # The archives are this sweep's entire subject, and they live in
        # Git-ignored `_originals`. Skipping an absent one and then printing
        # "every lineage representative agrees" let a checkout with no corpus
        # report full cross-lineage coverage after comparing nothing at all, so
        # a missing archive is a failure rather than a note.
        missing = [
            name for name in LINEAGE_ARCHIVES if not (ROOT / "_originals" / name).is_file()
        ]
        if missing:
            print(
                "lineage archives are absent, so nothing would be swept: "
                f"{missing}",
                file=sys.stderr,
            )
            return 1
        expected = len(ARCHIVE_SCENARIOS) * len(LINEAGE_ARCHIVES)
        compared = 0
        for name in ARCHIVE_SCENARIOS:
            if name not in declared:
                print(f"{name}: not declared by the retail oracle", file=sys.stderr)
                return 1
            for archive_name in LINEAGE_ARCHIVES:
                candidate = ROOT / "_originals" / archive_name
                if compare_one(name, candidate, arguments.update_ratchet):
                    failures.append(f"{name}@{candidate.stem}")
                compared += 1
                print()
        if failures:
            print(f"failed: {', '.join(failures)}", file=sys.stderr)
            return 1
        if compared != expected:
            print(
                f"only {compared} of {expected} scenario/archive pairs were compared",
                file=sys.stderr,
            )
            return 1
        print(
            f"every lineage representative agrees over {compared} "
            f"scenario/archive pairs"
        )
        return 0

    if arguments.all:
        scenarios = declared_scenarios()
        if not scenarios:
            print("no scenarios declared in ParseOracle.java", file=sys.stderr)
            return 1
        failures = []
        for scenario in scenarios:
            if compare_one(scenario, archive, arguments.update_ratchet):
                failures.append(scenario)
            print()
        print(f"{len(scenarios) - len(failures)}/{len(scenarios)} scenarios clean")
        if failures:
            print(f"failed: {', '.join(failures)}", file=sys.stderr)
            return 1
        return 0

    return 1 if compare_one(arguments.scenario, archive, arguments.update_ratchet) else 0


def ratchet_key(scenario: str, archive: Path) -> str:
    """The coverage row a comparison is held against.

    Keyed by archive as well as scenario for anything but the N70 baseline: the
    builds genuinely differ in what they contain -- the Mascot-lineage K300 has
    1,589 text records where N70 has 1,581 -- so one shared row would either
    fail on a real difference or hide one.
    """
    if archive.name == DEFAULT_ARCHIVE:
        return scenario
    return f"{scenario}@{archive.stem}"


def compare_one(scenario: str, archive: Path, update_ratchet: bool) -> bool:
    """Compares one scenario. Returns True if it failed."""
    retail = emit_retail(scenario, archive)
    candidate = emit_candidate(scenario, archive)

    shared = sorted(set(retail) & set(candidate))
    differing = [key for key in shared if retail[key] != candidate[key]]
    invented = sorted(set(candidate) - set(retail))
    unmodelled = sorted(set(retail) - set(candidate))

    print(
        f"scenario={scenario} archive={archive.name}\n"
        f"  retail fields   : {len(retail)}\n"
        f"  candidate fields: {len(candidate)}\n"
        f"  compared        : {len(shared)}\n"
        f"  differing       : {len(differing)}\n"
        f"  unmodelled      : {len(unmodelled)}"
    )

    failed = False

    if differing:
        failed = True
        print("\nvalues differ between retail and candidate:", file=sys.stderr)
        for key in differing:
            print(f"  {key}", file=sys.stderr)
            print(f"    retail   : {retail[key][:200]}", file=sys.stderr)
            print(f"    candidate: {candidate[key][:200]}", file=sys.stderr)

    if invented:
        failed = True
        print("\ncandidate emits state retail does not have:", file=sys.stderr)
        for key in invented:
            print(f"  {key}", file=sys.stderr)

    coverage = {}
    if COVERAGE.exists():
        coverage = tomllib.loads(COVERAGE.read_text()).get("scenario", {})
    ratchet_name = ratchet_key(scenario, archive)
    recorded = coverage.get(ratchet_name, {})
    budget = recorded.get("unmodelled_budget")
    recorded_compared = recorded.get("compared")

    if update_ratchet:
        lines = [
            "# Retail fields each scenario's candidate does not model yet.",
            "#",
            "# A one-way ratchet: the gate fails both when the number rises (the",
            "# candidate regressed) and when it falls without being recorded (so",
            "# progress is deliberate and reviewed, not accidental).",
            "#",
            "# Update with:",
            "#   python3 tools/transliteration/compare_parse_oracle.py --update-ratchet",
            "",
        ]
        merged = dict(coverage)
        merged[ratchet_name] = {
            "unmodelled_budget": len(unmodelled),
            "compared": len(shared),
        }
        for name in sorted(merged):
            # `data-pack@sony-ericsson-k300_en` is not a bare TOML key.
            toml_key = name if "@" not in name else f'"{name}"'
            lines.append(f"[scenario.{toml_key}]")
            lines.append(f"unmodelled_budget = {merged[name]['unmodelled_budget']}")
            lines.append(f"compared = {merged[name]['compared']}")
            lines.append("")
        COVERAGE.parent.mkdir(parents=True, exist_ok=True)
        COVERAGE.write_text("\n".join(lines))
        print(f"\nrecorded ratchet for {ratchet_name}: "
              f"{len(unmodelled)} unmodelled, {len(shared)} compared")
        return failed

    if budget is None:
        print(
            f"\nno ratchet recorded for {ratchet_name}; "
            "run with --update-ratchet",
            file=sys.stderr,
        )
        failed = True
    elif len(unmodelled) > budget:
        failed = True
        print(
            f"\ncoverage regressed: {len(unmodelled)} unmodelled fields, "
            f"budget is {budget}",
            file=sys.stderr,
        )
        for key in unmodelled:
            print(f"  {key}", file=sys.stderr)
    elif len(unmodelled) < budget:
        failed = True
        print(
            f"\ncoverage improved to {len(unmodelled)} unmodelled fields "
            f"(budget {budget}); rerun with --update-ratchet to record it",
            file=sys.stderr,
        )

    # `compared` is a denominator, not documentation. Without this check the
    # retail fixture and candidate can both delete the same observations and
    # remain perfectly equal with zero unmodelled fields. That is exactly the
    # reference-adapts-to-candidate false green this ratchet is meant to stop.
    if recorded_compared is None:
        failed = True
        print(
            f"\nno compared-field ratchet recorded for {ratchet_name}; "
            "rerun with --update-ratchet",
            file=sys.stderr,
        )
    elif len(shared) != recorded_compared:
        failed = True
        print(
            f"\ncompared-field denominator changed: {len(shared)} fields, "
            f"recorded {recorded_compared}; review both oracle outputs and "
            "rerun with --update-ratchet",
            file=sys.stderr,
        )

    return failed


if __name__ == "__main__":
    raise SystemExit(main())
