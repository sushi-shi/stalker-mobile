"""Tests for the content-layer policy validator.

The validator's whole value is failing when a reviewed claim drifts away from
the catalogs, so each case perturbs one claim in a copy of the real documents
and asserts the specific complaint.
"""

from __future__ import annotations

import shutil
import sys
import tempfile
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/corpus"))

import validate_content_policies as policies  # noqa: E402

CONTENT = ROOT / "java/reconstruction/content"
RESOURCES = ROOT / "_reference/resources.sqlite3"
SYMBOLS = ROOT / "_reference/java-symbols.sqlite3"
MANIFEST = ROOT / "java/reconstruction/builds.toml"
LOCALIZATION = ROOT / "_reference/localization"


@unittest.skipUnless(
    RESOURCES.exists() and SYMBOLS.exists(), "catalogs are not built"
)
class ContentPolicyTest(unittest.TestCase):
    def perturbed(self, name: str, old: str, new: str) -> Path:
        """Copy one policy document with a single substitution applied."""
        directory = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, directory)
        source = CONTENT / name
        text = source.read_text()
        self.assertIn(old, text, f"{name} no longer contains {old!r}")
        target = directory / name
        target.write_text(text.replace(old, new, 1))
        return target

    def test_the_real_documents_agree_with_the_catalogs(self):
        self.assertEqual(
            policies.validate_localization(
                CONTENT / "localization.toml", RESOURCES, LOCALIZATION
            ),
            [],
        )
        self.assertEqual(
            policies.validate_enemy_skins(
                CONTENT / "enemy-skins.toml", RESOURCES, SYMBOLS
            ),
            [],
        )
        self.assertEqual(
            policies.validate_language_axis(
                CONTENT / "language-axis.toml", RESOURCES, MANIFEST
            ),
            [],
        )
        self.assertEqual(
            policies.validate_weapon_audio(
                CONTENT / "weapon-audio.toml", RESOURCES, SYMBOLS
            ),
            [],
        )

    def test_every_m3g_build_lands_in_exactly_one_audio_tier(self):
        import tomllib

        with (CONTENT / "weapon-audio.toml").open("rb") as stream:
            document = tomllib.load(stream)
        declared = [a for p in document["policies"] for a in p["archives"]]
        self.assertEqual(len(declared), 20, "all 20 M3G builds must be covered")
        self.assertEqual(len(set(declared)), 20, "no build may appear twice")

    def test_a_stale_vibration_duration_is_rejected(self):
        # The silent tier's doubled 200 ms vibration is the load-bearing claim.
        path = self.perturbed(
            "weapon-audio.toml",
            "damage_vibration_millis = 200",
            "damage_vibration_millis = 100",
        )
        problems = policies.validate_weapon_audio(path, RESOURCES, SYMBOLS)
        self.assertTrue(any("vibrates for" in p for p in problems), problems)

    def test_a_build_moved_between_audio_tiers_is_rejected(self):
        path = self.perturbed(
            "weapon-audio.toml", '  "Stalker_ru_samz140v.jar",\n', ""
        )
        problems = policies.validate_weapon_audio(path, RESOURCES, SYMBOLS)
        self.assertTrue(any("membership is stale" in p for p in problems), problems)

    def test_a_wrong_localization_source_is_rejected(self):
        path = self.perturbed(
            "localization.toml",
            'source_archive = "Stalker_ru_nokn70.jar"',
            'source_archive = "Stalker_ru_nok6630.jar"',
        )
        problems = policies.validate_localization(path, RESOURCES, LOCALIZATION)
        self.assertTrue(any("records data pack" in p for p in problems), problems)

    def test_a_stale_skin_tier_membership_is_rejected(self):
        path = self.perturbed(
            "enemy-skins.toml", '  "Stalker_ru_nok7370.jar",\n', ""
        )
        problems = policies.validate_enemy_skins(path, RESOURCES, SYMBOLS)
        self.assertTrue(problems)

    def test_a_stale_language_pair_count_is_rejected(self):
        path = self.perturbed(
            "language-axis.toml", "pairs_affected = 14", "pairs_affected = 13"
        )
        problems = policies.validate_language_axis(path, RESOURCES, MANIFEST)
        self.assertTrue(any("affected pairs" in p for p in problems), problems)

    def test_an_unrecorded_varying_resource_is_rejected(self):
        # Dropping a whole [[resources]] block must not silently shrink the axis.
        text = (CONTENT / "language-axis.toml").read_text()
        start = text.index('[[resources]]\npath = "antirad.png"')
        end = text.index("[[resources]]", start + 10)
        directory = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, directory)
        path = directory / "language-axis.toml"
        path.write_text(text[:start] + text[end:])
        problems = policies.validate_language_axis(path, RESOURCES, MANIFEST)
        self.assertTrue(any("unrecorded" in p for p in problems), problems)


if __name__ == "__main__":
    unittest.main()
