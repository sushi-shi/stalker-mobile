from pathlib import Path
import sys
import unittest


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/java"))

from report_named_java_coverage import load_coverage  # noqa: E402


class NamedJavaCoverageTest(unittest.TestCase):
    def test_n70_semantic_debt_is_fully_accounted(self) -> None:
        canonical = ROOT / "java/reconstruction/mappings/m3g-n70"
        coverage = load_coverage(
            ROOT / "_reference/java-symbols.sqlite3",
            canonical / "classes.toml",
            canonical / "mappings.tiny",
        )
        self.assertEqual(len(coverage), 35)
        self.assertEqual(sum(entry.fields for entry in coverage), 667)
        self.assertEqual(sum(entry.methods for entry in coverage), 402)
        self.assertEqual(sum(entry.reviewed_fields for entry in coverage), 667)
        self.assertEqual(sum(entry.reviewed_methods for entry in coverage), 402)


if __name__ == "__main__":
    unittest.main()
