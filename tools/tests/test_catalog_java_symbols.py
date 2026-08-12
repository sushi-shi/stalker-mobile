from __future__ import annotations

import io
import sys
import tomllib
import unittest
import zipfile
from pathlib import Path


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/corpus"))

import catalog_java_symbols as symbols  # noqa: E402
import validate_symbol_map  # noqa: E402
from catalog_resources import jar_payloads  # noqa: E402


class InstructionTests(unittest.TestCase):
    def test_decodes_variable_length_switches(self) -> None:
        table = (
            bytes([170, 0, 0, 0])
            + (0).to_bytes(4, "big", signed=True)
            + (2).to_bytes(4, "big", signed=True)
            + (3).to_bytes(4, "big", signed=True)
            + (0).to_bytes(8, "big", signed=True)
            + bytes([177])
        )
        self.assertEqual([opcode for _, opcode, _ in symbols.instructions(table)], [170, 177])

        lookup = (
            bytes([171, 0, 0, 0])
            + (0).to_bytes(4, "big", signed=True)
            + (1).to_bytes(4, "big", signed=True)
            + (7).to_bytes(4, "big", signed=True)
            + (0).to_bytes(4, "big", signed=True)
            + bytes([177])
        )
        self.assertEqual([opcode for _, opcode, _ in symbols.instructions(lookup)], [171, 177])

    def test_rejects_truncated_instruction(self) -> None:
        with self.assertRaises(symbols.ClassFormatError):
            list(symbols.instructions(bytes([187, 0])))


class CorpusTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.builds = symbols.load_builds()

    def test_catalogs_every_class_occurrence(self) -> None:
        self.assertEqual(len(self.builds), 46)
        self.assertEqual(sum(len(build.classes) for build in self.builds), 1578)
        self.assertEqual(
            sum(len(item.fields) for build in self.builds for item in build.classes),
            24700,
        )
        self.assertEqual(
            sum(len(item.methods) for build in self.builds for item in build.classes),
            18198,
        )
        self.assertEqual(
            {item.major_version for build in self.builds for item in build.classes},
            {45},
        )

    def test_parses_original_main_class_with_provenance(self) -> None:
        archive, payload = next(
            (archive, payload)
            for archive, payload in jar_payloads()
            if archive == "Stalker_en_nok6630.jar"
        )
        with zipfile.ZipFile(io.BytesIO(payload)) as jar:
            main = symbols.parse_class("Main.class", jar.read("Main.class"))
        self.assertEqual(archive, "Stalker_en_nok6630.jar")
        self.assertEqual(main.internal_name, "Main")
        self.assertEqual(main.super_name, "javax/microedition/midlet/MIDlet")
        self.assertTrue(any(method.name == "startApp" for method in main.methods))
        self.assertEqual(len(main.sha256), 64)
        self.assertEqual(len(main.shape_sha256), 64)

    def test_identical_screen_interfaces_match_across_lineages(self) -> None:
        by_archive = {build.archive: build for build in self.builds}
        m3g = next(
            item
            for item in by_archive["Stalker_en_nok6630.jar"].classes
            if item.internal_name == "j"
        )
        low = next(
            item
            for item in by_archive["Stalker_en_lgc1100.jar"].classes
            if item.internal_name == "h"
        )
        self.assertEqual(symbols.similarity(m3g, low), 1.0)
        self.assertEqual(m3g.shape_sha256, low.shape_sha256)

    def test_hud_variant_member_shapes_are_locked(self) -> None:
        by_archive = {build.archive: build for build in self.builds}
        expected = {
            "Stalker_en_nok6630.jar": ("x", 57, 33),
            "Stalker_ru_nokn70.jar": ("x", 57, 30),
            "Stalker_ru_noke61.jar": ("x", 56, 30),
            "Stalker_en_SerK300.jar": ("ab", 59, 32),
        }
        for archive, (internal_name, field_count, method_count) in expected.items():
            hud = next(
                item
                for item in by_archive[archive].classes
                if item.internal_name == internal_name
            )
            self.assertEqual(len(hud.fields), field_count, archive)
            self.assertEqual(len(hud.methods), method_count, archive)

    def test_hud_profile_differences_remain_explicit(self) -> None:
        with (ROOT / "java/reconstruction/symbols.toml").open("rb") as stream:
            reviewed = tomllib.load(stream)
        hud = next(
            item for item in reviewed["classes"] if item["semantic_name"] == "Hud"
        )
        self.assertEqual(
            {
                (item["archive"], item["obfuscated_name"])
                for item in hud["occurrences"]
            },
            {
                ("Stalker_en_nok6630.jar", "x"),
                ("Stalker_ru_nokn70.jar", "x"),
                ("Stalker_ru_noke61.jar", "x"),
                ("Stalker_en_SerK300.jar", "ab"),
            },
        )
        variant_fields = {
            item["semantic_name"]
            for item in hud["fields"]
            if item.get("variant_only") is True
        }
        self.assertEqual(
            variant_fields,
            {
                "dialogueOptionsAutoScrollOffset",
                "dialogueOptionsScrollStartedAt",
                "dialogueOptionsLastStepAt",
            },
        )
        variant_methods = {
            item["semantic_name"]
            for item in hud["methods"]
            if item.get("variant_only") is True
        }
        self.assertEqual(
            variant_methods,
            {
                "resetDialogueOptionsScroll",
                "drawScreenTitle",
                "loadWorldMapBackground",
                "unloadWorldMapBackground",
                "drawWorldMapMarker",
            },
        )

        fields = {item["semantic_name"]: item for item in hud["fields"]}
        self.assertNotIn(
            "Stalker_ru_noke61.jar",
            {item["archive"] for item in fields["hudFrameImage"]["occurrences"]},
        )
        self.assertNotIn(
            "Stalker_en_SerK300.jar",
            {item["archive"] for item in fields["loadingStepCount"]["occurrences"]},
        )

    def test_reviewed_map_resolves_to_exact_catalog_symbols(self) -> None:
        self.assertEqual(
            validate_symbol_map.validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/symbols.toml",
            ),
            (34, 188, 727, 3243, 439, 2084),
        )


if __name__ == "__main__":
    unittest.main()
