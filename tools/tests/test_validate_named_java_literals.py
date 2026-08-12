"""Tests for the canonical literal scanner, ledger, and ratchet."""

from __future__ import annotations

import subprocess
import sys
import textwrap
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/java"))

from java_literal_scan import (  # noqa: E402
    STRUCTURAL_VALUES,
    scan_source,
    scan_tree,
    strip_noise,
)  # noqa: E402
from validate_named_java_literals import Rule, classify_all, load_ledger  # noqa: E402


VALIDATOR = ROOT / "tools/java/validate_named_java_literals.py"
CANONICAL = ROOT / "java/reconstruction/mappings/m3g-n70"


class StripNoiseTest(unittest.TestCase):
    def test_comments_and_strings_are_blanked_without_moving_offsets(self):
        text = 'int a = 5; // 99\nString s = "77";\n/* 88 */ int b = 6;\n'
        stripped = strip_noise(text)
        self.assertEqual(len(stripped), len(text))
        self.assertIn("5", stripped)
        self.assertIn("6", stripped)
        self.assertNotIn("99", stripped)
        self.assertNotIn("77", stripped)
        self.assertNotIn("88", stripped)

    def test_escaped_quote_does_not_leak_the_rest_of_the_line(self):
        text = 'String s = "a\\"99"; int keep = 7;\n'
        stripped = strip_noise(text)
        self.assertNotIn("99", stripped)
        self.assertIn("7", stripped)


class ScanSourceTest(unittest.TestCase):
    def setUp(self):
        self.directory = Path(
            __import__("tempfile").mkdtemp(prefix="stalker-literal-test-")
        )

    def write(self, body: str) -> Path:
        path = self.directory / "Sample.java"
        path.write_text(textwrap.dedent(body))
        return path

    def test_roles_are_classified(self):
        path = self.write(
            """
            public final class Sample {
                public static final int table = 44;

                public static void render(int value) {
                    switch (value) {
                        case 37:
                            graphics.setColor(8421504);
                            break;
                    }
                    if (value == 21) {
                        other = (byte) 14;
                    }
                }
            }
            """
        )
        literals = scan_source(path)
        by_value = {literal.value: literal for literal in literals}
        self.assertEqual(by_value["37"].role, "case-label")
        self.assertEqual(by_value["37"].member, "render")
        self.assertEqual(by_value["8421504"].role, "call-argument")
        self.assertEqual(by_value["21"].role, "comparison")
        self.assertEqual(by_value["14"].role, "narrowing-cast")
        self.assertEqual(by_value["44"].member, "table")

    def test_negative_case_labels_keep_their_sign(self):
        path = self.write(
            """
            public final class Sample {
                public static void f(int value) {
                    switch (value) {
                        case -2:
                            break;
                    }
                }
            }
            """
        )
        values = {literal.value for literal in scan_source(path)}
        self.assertIn("-2", values)


class RuleTest(unittest.TestCase):
    def make(self, **overrides):
        raw = {
            "id": "r",
            "domain": "d",
            "meaning": "m",
            "evidence": ["e"],
        }
        raw.update(overrides)
        return Rule(raw, 0)

    def test_missing_evidence_is_rejected(self):
        with self.assertRaises(ValueError):
            Rule({"id": "r", "domain": "d", "meaning": "m"}, 0)

    def test_value_range_bounds_are_inclusive(self):
        rule = self.make(value_range=[10, 12])
        literal = scan_literal(value="10")
        self.assertTrue(rule.matches(literal))
        self.assertTrue(rule.matches(scan_literal(value="12")))
        self.assertFalse(rule.matches(scan_literal(value="13")))

    def test_member_contains_matches_fragments(self):
        rule = self.make(member_contains=["Dialogue"])
        self.assertTrue(rule.matches(scan_literal(member="rustyDialoguePhase")))
        self.assertFalse(rule.matches(scan_literal(member="render")))

    def test_all_constraints_must_match(self):
        rule = self.make(sources=["A.java"], roles=["case-label"], values=[5])
        self.assertTrue(
            rule.matches(scan_literal(source="A.java", role="case-label", value="5"))
        )
        self.assertFalse(
            rule.matches(scan_literal(source="B.java", role="case-label", value="5"))
        )
        self.assertFalse(
            rule.matches(scan_literal(source="A.java", role="comparison", value="5"))
        )


def scan_literal(**overrides):
    from java_literal_scan import Literal

    fields = {
        "source": "A.java",
        "line": 1,
        "column": 1,
        "value": "5",
        "role": "case-label",
        "context": "",
        "member": "render",
    }
    fields.update(overrides)
    return Literal(**fields)


class ClassifyTest(unittest.TestCase):
    def test_structural_values_and_generated_sources_are_exempt(self):
        literals = [
            scan_literal(value="0"),
            scan_literal(value="1"),
            scan_literal(source="TextId.java", value="367"),
        ]
        unexplained, explained = classify_all(literals, [])
        self.assertEqual(unexplained, [])
        self.assertEqual(explained, 0)

    def test_first_matching_rule_wins_and_counts(self):
        rule = Rule(
            {"id": "r", "domain": "d", "meaning": "m", "evidence": ["e"], "values": [9]},
            0,
        )
        unexplained, explained = classify_all([scan_literal(value="9")], [rule])
        self.assertEqual(unexplained, [])
        self.assertEqual(explained, 1)
        self.assertEqual(rule.matched, 1)

    def test_unmatched_literal_is_reported(self):
        unexplained, explained = classify_all([scan_literal(value="9")], [])
        self.assertEqual(len(unexplained), 1)
        self.assertEqual(explained, 0)


class CanonicalLedgerTest(unittest.TestCase):
    def test_checked_in_ledger_loads_and_every_rule_is_used(self):
        rules, budget = load_ledger(CANONICAL / "literals.toml")
        self.assertTrue(rules)
        # The budget is empty: every literal in the tree is explained, so any
        # unexplained one now fails outright rather than being tolerated.
        self.assertEqual(budget, {})
        for rule in rules:
            self.assertTrue(rule.evidence, f"{rule.id} has no evidence")
            constraints = (
                rule.sources or rule.members or rule.member_contains
                or rule.roles or rule.values or rule.value_range
            )
            self.assertTrue(constraints, f"{rule.id} matches everything")

    def test_validator_passes_on_the_checked_in_tree(self):
        result = subprocess.run(
            [sys.executable, str(VALIDATOR)], capture_output=True, text=True
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("validated canonical literals", result.stdout)

    def test_every_literal_in_the_tree_is_explained(self):
        rules, budget = load_ledger(CANONICAL / "literals.toml")
        literals = scan_tree(ROOT / "java/src/main/java/defpackage")
        self.assertTrue(literals)
        unexplained, explained = classify_all(literals, rules)
        self.assertEqual(
            [f"{item.source}:{item.line} {item.value}" for item in unexplained],
            [],
            "every non-structural literal must be explained by a reviewed rule",
        )
        self.assertEqual(budget, {}, "an empty budget is what makes that binding")
        self.assertGreater(explained, 0)

    def test_structural_values_are_the_documented_set(self):
        self.assertEqual(STRUCTURAL_VALUES, {"0", "-0", "1", "2", "-1"})


if __name__ == "__main__":
    unittest.main()
