from pathlib import Path
import shutil
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/java"))

from validate_java_method_variants import validate  # noqa: E402


class JavaMethodVariantLedgerTest(unittest.TestCase):
    def test_game_state_corpus_is_fully_accounted(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/variants/game-state.toml",
            ),
            (29, 50, 33, 17, 79),
        )

    def test_m3g_world_corpus_is_fully_accounted(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/variants/world-m3g.toml",
            ),
            (20, 89, 79, 10, 109),
        )

    def test_m3g_loading_screen_corpus_is_fully_accounted(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/variants/loading-screen-m3g.toml",
            ),
            (20, 10, 6, 4, 19),
        )

    def test_mascot_loading_screen_is_exact_within_its_lineage(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/variants/loading-screen-mascot.toml",
            ),
            (9, 9, 9, 0, 9),
        )

    def test_m3g_game_canvas_corpus_is_fully_accounted(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/variants/game-canvas-m3g.toml",
            ),
            (20, 9, 2, 7, 18),
        )

    def test_mascot_game_canvas_is_exact_within_its_lineage(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/variants/game-canvas-mascot.toml",
            ),
            (9, 9, 9, 0, 9),
        )

    def test_archive_membership_digest_is_enforced(self) -> None:
        source = ROOT / "java/reconstruction/variants/game-state.toml"
        with tempfile.TemporaryDirectory() as temporary:
            ledger = Path(temporary) / "game-state.toml"
            shutil.copyfile(source, ledger)
            text = ledger.read_text()
            marker = 'archives_sha256 = "'
            start = text.index(marker) + len(marker)
            ledger.write_text(text[:start] + ("0" * 64) + text[start + 64 :])
            with self.assertRaisesRegex(ValueError, "archive set changed"):
                validate(ROOT / "_reference/java-symbols.sqlite3", ledger)


if __name__ == "__main__":
    unittest.main()
