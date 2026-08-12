from pathlib import Path
import shutil
import sys
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/java"))

from validate_java_signature_variants import validate  # noqa: E402


class JavaSignatureVariantLedgerTest(unittest.TestCase):
    def test_custom_general_game_canvas_corpus_is_fully_accounted(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/variants/game-canvas-custom-general.toml",
            ),
            (14, 11, 3, 6, 2, 24, 130),
        )

    def test_custom_low_game_canvas_corpus_is_fully_accounted(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/variants/game-canvas-custom-low.toml",
            ),
            (3, 9, 4, 5, 0, 14, 27),
        )

    def test_m3g_resource_manager_is_fully_accounted(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/variants/resource-manager-m3g.toml",
            ),
            (20, 26, 17, 7, 2, 40, 496),
        )

    def test_mascot_resource_manager_is_fully_accounted(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/variants/resource-manager-mascot.toml",
            ),
            (9, 25, 24, 1, 0, 28, 225),
        )

    def test_m3g_application_is_fully_accounted(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/variants/application-m3g.toml",
            ),
            (20, 14, 6, 4, 4, 21, 240),
        )

    def test_mascot_application_is_exact_within_its_lineage(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/variants/application-mascot.toml",
            ),
            (9, 11, 11, 0, 0, 11, 99),
        )

    def test_custom_general_application_is_fully_accounted(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/variants/application-custom-general.toml",
            ),
            (14, 17, 7, 4, 6, 29, 197),
        )

    def test_custom_low_application_is_fully_accounted(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "java/reconstruction/variants/application-custom-low.toml",
            ),
            (3, 14, 11, 2, 1, 16, 41),
        )

    def test_optional_method_membership_digest_is_enforced(self) -> None:
        source = ROOT / "java/reconstruction/variants/resource-manager-m3g.toml"
        with tempfile.TemporaryDirectory() as temporary:
            ledger = Path(temporary) / source.name
            shutil.copyfile(source, ledger)
            text = ledger.read_text()
            marker = 'archives_sha256 = "'
            start = text.index(marker) + len(marker)
            ledger.write_text(text[:start] + ("0" * 64) + text[start + 64 :])
            with self.assertRaisesRegex(ValueError, "archive set changed"):
                validate(ROOT / "_reference/java-symbols.sqlite3", ledger)


if __name__ == "__main__":
    unittest.main()
