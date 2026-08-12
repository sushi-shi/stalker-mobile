from pathlib import Path
import shutil
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))

from validate_java_snapshots import validate  # noqa: E402


class JavaSnapshotManifestTest(unittest.TestCase):
    def test_all_representative_sources_and_overlays_are_locked(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "_reference/java-reconstruction/snapshots",
                ROOT / "java/reconstruction/symbols.toml",
                ROOT,
            ),
            (8, 264, 188),
        )

    def test_complete_class_requires_every_original_member_mapping(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            snapshots = Path(temporary) / "snapshots"
            shutil.copytree(ROOT / "_reference/java-reconstruction/snapshots", snapshots)
            symbols = Path(temporary) / "symbols.toml"
            shutil.copyfile(ROOT / "java/reconstruction/symbols.toml", symbols)
            text = symbols.read_text()
            marker = 'id = "leather_jacket_stats"'
            before, game_state = text.split(marker, 1)
            occurrence = """[[classes.fields.occurrences]]
archive = "Stalker_ru_nokn70.jar"
obfuscated_name = "a"
descriptor = "[S"

"""
            self.assertIn(occurrence, game_state)
            game_state = game_state.replace(
                occurrence,
                "",
                1,
            )
            symbols.write_text(before + marker + game_state)
            with self.assertRaisesRegex(ValueError, "complete-class mapping mismatch"):
                validate(
                    ROOT / "_reference/java-symbols.sqlite3",
                    snapshots,
                    symbols,
                    ROOT,
                )


if __name__ == "__main__":
    unittest.main()
