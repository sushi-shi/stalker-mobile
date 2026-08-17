"""The retail-vs-candidate gate covers every scenario that exists.

The failure this guards against is quiet: someone adds a scenario to
`ParseOracle.java`, wires the Rust arm, and never adds it to the gate. Nothing
breaks, the suite stays green, and the scenario is never compared again. So the
scenario list is derived from the Java dispatch and checked against the ratchet
rather than being maintained by hand in two places.
"""

from __future__ import annotations

import importlib.util
import io
import sys
import tempfile
import tomllib
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent


def load_module():
    path = ROOT / "tools/transliteration/compare_parse_oracle.py"
    spec = importlib.util.spec_from_file_location("compare_parse_oracle", path)
    module = importlib.util.module_from_spec(spec)
    sys.modules["compare_parse_oracle"] = module
    spec.loader.exec_module(module)
    return module


class DeclaredScenarios(unittest.TestCase):
    def setUp(self) -> None:
        self.module = load_module()
        self.scenarios = self.module.declared_scenarios()
        coverage_path = ROOT / "_reference" / "parse-oracle" / "coverage.toml"
        self.coverage = tomllib.loads(coverage_path.read_text())["scenario"]

    def test_the_java_oracle_declares_scenarios(self) -> None:
        """A parser change that stopped matching would silently pass `--all`."""
        self.assertGreater(len(self.scenarios), 10)
        self.assertIn("platform-util", self.scenarios)
        self.assertIn("data-pack", self.scenarios)

    def base_scenario(self, key: str) -> str:
        """A row is `scenario` or `scenario@archive`; this is the scenario."""
        return key.split("@", 1)[0]

    def test_every_declared_scenario_has_a_ratchet(self) -> None:
        recorded = {self.base_scenario(key) for key in self.coverage}
        missing = sorted(set(self.scenarios) - recorded)
        self.assertEqual(
            missing,
            [],
            f"declared but never compared: {missing}",
        )

    def test_the_ratchet_has_no_scenarios_the_oracle_dropped(self) -> None:
        """A stale entry would keep a budget alive for code nothing runs."""
        stale = sorted(
            {self.base_scenario(key) for key in self.coverage} - set(self.scenarios)
        )
        self.assertEqual(stale, [], f"recorded but not declared: {stale}")

    def test_per_archive_rows_are_only_for_archive_reading_scenarios(self) -> None:
        """A `scenario@archive` row for pure N70 game logic would be comparing
        the same code against itself with a different file open."""
        suffixed = {
            self.base_scenario(key) for key in self.coverage if "@" in key
        }
        unexpected = sorted(suffixed - set(self.module.ARCHIVE_SCENARIOS))
        self.assertEqual(unexpected, [], f"not archive-reading: {unexpected}")

    def test_every_archive_scenario_is_swept_across_every_lineage(self) -> None:
        """The sweep must not quietly cover three lineages out of four."""
        from pathlib import Path as _Path
        present = [
            name
            for name in self.module.LINEAGE_ARCHIVES
            if (ROOT / "_originals" / name).exists()
        ]
        self.assertGreater(len(present), 1, "no lineage archives present to sweep")
        for scenario in self.module.ARCHIVE_SCENARIOS:
            for name in present:
                key = self.module.ratchet_key(scenario, _Path(name))
                self.assertIn(
                    key,
                    self.coverage,
                    f"{scenario} is not compared against {name}",
                )

    def test_every_scenario_compares_something(self) -> None:
        """`compared = 0` with no differences is not a passing scenario."""
        empty = sorted(
            name for name, entry in self.coverage.items() if entry["compared"] == 0
        )
        self.assertEqual(empty, [], f"compare no fields at all: {empty}")

    def test_comparison_count_is_an_enforced_denominator(self) -> None:
        """Equal retail/candidate shrinkage must not remain green."""
        with tempfile.TemporaryDirectory() as directory:
            coverage = Path(directory) / "coverage.toml"
            coverage.write_text(
                "[scenario.probe]\n"
                "unmodelled_budget = 0\n"
                "compared = 2\n"
            )
            original_coverage = self.module.COVERAGE
            original_retail = self.module.emit_retail
            original_candidate = self.module.emit_candidate
            try:
                self.module.COVERAGE = coverage
                self.module.emit_retail = lambda _scenario, _archive: {"only": "1"}
                self.module.emit_candidate = lambda _scenario, _archive: {"only": "1"}
                with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()):
                    failed = self.module.compare_one(
                        "probe", Path("nokia-n70_ru.jar"), False
                    )
            finally:
                self.module.COVERAGE = original_coverage
                self.module.emit_retail = original_retail
                self.module.emit_candidate = original_candidate
            self.assertTrue(failed)

    def test_absent_lineage_archives_do_not_report_agreement(self) -> None:
        """The sweep's subject lives in Git-ignored `_originals`.

        Skipping every missing archive and then printing "every lineage
        representative agrees" let a checkout with no corpus claim full
        cross-lineage parser coverage after comparing nothing.
        """
        with tempfile.TemporaryDirectory() as directory:
            original_root = self.module.ROOT
            original_argv = sys.argv
            compared = []
            original_compare = self.module.compare_one
            try:
                self.module.ROOT = Path(directory)
                self.module.compare_one = lambda *arguments: compared.append(arguments)
                sys.argv = ["compare_parse_oracle.py", "--lineages"]
                stderr = io.StringIO()
                with redirect_stdout(io.StringIO()), redirect_stderr(stderr):
                    status = self.module.main()
            finally:
                self.module.ROOT = original_root
                self.module.compare_one = original_compare
                sys.argv = original_argv
            self.assertEqual(status, 1)
            self.assertEqual(compared, [])
            self.assertIn("lineage archives are absent", stderr.getvalue())


if __name__ == "__main__":
    unittest.main()
