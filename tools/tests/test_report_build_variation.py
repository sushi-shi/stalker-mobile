"""Tests for the cross-build variation reporter."""

from __future__ import annotations

import subprocess
import sys
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/corpus"))

from report_build_variation import (  # noqa: E402
    archive_set_sha256,
    build_axes,
    load_manifest,
    match_classes,
)

REPORTER = ROOT / "tools/corpus/report_build_variation.py"
LEDGERS = sorted((ROOT / "java/reconstruction/variants").glob("*.toml"))
BASELINE = "Stalker_ru_nokn70.jar"
CZECH_N70 = "Stalker_cz_nokn70.jar"


def run(*arguments: str) -> subprocess.CompletedProcess:
    return subprocess.run(
        [sys.executable, str(REPORTER), *arguments],
        capture_output=True,
        text=True,
    )


class ArchiveDigestTest(unittest.TestCase):
    def test_digest_matches_the_ledger_validator_convention(self):
        # Newline-terminated, sorted; must stay byte-identical to the two
        # validators or --expand-shapes would silently disagree with them.
        self.assertEqual(
            archive_set_sha256(["b.jar", "a.jar"]),
            archive_set_sha256(["a.jar", "b.jar"]),
        )
        import hashlib

        expected = hashlib.sha256(b"a.jar\nb.jar\n").hexdigest()
        self.assertEqual(archive_set_sha256(["b.jar", "a.jar"]), expected)


class MatchClassesTest(unittest.TestCase):
    def entry(self, shape, super_name="java/lang/Object", fields=0, methods=1):
        return {
            "exact": f"exact-{shape}",
            "shape": shape,
            "super": super_name,
            "fields": fields,
            "methods": methods,
        }

    def test_identical_names_and_shapes_pair_up(self):
        left = {"a": self.entry("s1"), "b": self.entry("s2")}
        pairs, only_left, only_right = match_classes(left, dict(left))
        self.assertEqual(pairs, [("a", "a"), ("b", "b")])
        self.assertEqual((only_left, only_right), ([], []))

    def test_permuted_obfuscation_letters_are_matched_by_shape(self):
        # This is real: the Czech and Russian N70 builds swap `i` and `j`.
        left = {"i": self.entry("carousel"), "j": self.entry("screen")}
        right = {"i": self.entry("screen"), "j": self.entry("carousel")}
        pairs, only_left, only_right = match_classes(left, right)
        self.assertEqual(sorted(pairs), [("i", "j"), ("j", "i")])
        self.assertEqual((only_left, only_right), ([], []))

    def test_changed_class_still_pairs_by_name(self):
        left = {"a": self.entry("s1"), "b": self.entry("s2")}
        right = {"a": self.entry("CHANGED"), "b": self.entry("s2")}
        pairs, only_left, only_right = match_classes(left, right)
        self.assertIn(("a", "a"), pairs)
        self.assertIn(("b", "b"), pairs)
        self.assertEqual((only_left, only_right), ([], []))

    def test_added_and_removed_classes_are_reported(self):
        left = {"a": self.entry("s1"), "gone": self.entry("s9", fields=7)}
        right = {"a": self.entry("s1"), "new": self.entry("s8", fields=4)}
        pairs, only_left, only_right = match_classes(left, right)
        self.assertEqual(pairs, [("a", "a")])
        self.assertEqual(only_left, ["gone"])
        self.assertEqual(only_right, ["new"])

    def test_ambiguous_shapes_do_not_pair_arbitrarily(self):
        # Two classes sharing one shape on each side cannot be paired safely by
        # shape, so the name has to settle it.
        left = {"a": self.entry("same"), "b": self.entry("same")}
        right = {"a": self.entry("same"), "b": self.entry("same")}
        pairs, only_left, only_right = match_classes(left, right)
        self.assertEqual(sorted(pairs), [("a", "a"), ("b", "b")])
        self.assertEqual((only_left, only_right), ([], []))


class ManifestAxesTest(unittest.TestCase):
    def test_every_build_carries_all_three_axes(self):
        axes = build_axes(load_manifest(ROOT / "java/reconstruction/builds.toml"))
        self.assertEqual(len(axes), 46)
        for archive, values in axes.items():
            for key in ("lineage", "language", "device"):
                self.assertTrue(values[key], f"{archive} has no {key}")


class ReporterCliTest(unittest.TestCase):
    def test_pair_names_the_language_delta_of_the_n70_builds(self):
        result = run("--pair", BASELINE, CZECH_N70, "--methods")
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("axis\tlanguage\tru\tcz\tDIFFERS", result.stdout)
        self.assertIn("axis\tdevice\tnokia-n70\tnokia-n70\tsame", result.stdout)
        # The d pack is the language axis; it must always be named.
        self.assertIn("resource-differs\td", result.stdout)
        # The obfuscator swaps letters between these two builds; that must be
        # reported as a rename, never as a pair of changed classes.
        self.assertIn("class-renamed", result.stdout)
        # GameState carries the Czech item-weight swap.
        self.assertIn("GameState", result.stdout)

    def test_pair_rejects_an_unknown_archive(self):
        result = run("--pair", BASELINE, "Stalker_not_a_build.jar")
        self.assertNotEqual(result.returncode, 0)

    def test_axis_language_rollup_puts_the_data_pack_first(self):
        result = run("--axis", "language")
        self.assertEqual(result.returncode, 0, result.stderr)
        rollup = result.stdout.split("rollup-resource-path\tpairs_affected\n")[1]
        first = rollup.splitlines()[0].split("\t")
        self.assertEqual(first[0], "d", "the d pack must lead the language axis")

    def test_every_ledger_expands_and_membership_verifies(self):
        self.assertTrue(LEDGERS, "no variant ledgers found")
        groups = presence = 0
        for ledger in LEDGERS:
            with self.subTest(ledger=ledger.name):
                result = run("--expand-shapes", str(ledger))
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertIn("0 membership mismatches", result.stdout)
                self.assertNotIn("MISMATCH", result.stdout)
                summary = result.stdout.strip().splitlines()[-1]
                groups += int(summary.split("expanded ")[1].split(" ")[0])
                presence += int(summary.split("and ")[1].split(" ")[0])
        # Locked so a ledger cannot quietly stop being expanded. Presence sets
        # are the archives declaring a method at all, which is a different claim
        # from any one shape's membership.
        self.assertEqual(groups, 205)
        self.assertEqual(presence, 44)

    def test_a_ledger_with_no_varying_methods_says_why_it_is_empty(self):
        # Three Mascot classes are exact-common at every ordinal. A bare "0
        # shape groups" reads as a tool failure, so it must explain itself.
        result = run(
            "--expand-shapes",
            str(ROOT / "java/reconstruction/variants/loading-screen-mascot.toml"),
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertIn("no varying methods", result.stdout)
        self.assertIn("9 ordinals are exact-common", result.stdout)


if __name__ == "__main__":
    unittest.main()
