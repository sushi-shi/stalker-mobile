from pathlib import Path
import sys
import unittest


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/corpus"))

from validate_java_builds import validate  # noqa: E402


class JavaBuildManifestTest(unittest.TestCase):
    def test_manifest_covers_the_complete_catalog(self) -> None:
        summary = validate(
            ROOT / "_reference/java-symbols.sqlite3",
            ROOT / "java/reconstruction/builds.toml",
            ROOT / "java/reconstruction",
            ROOT / "_reference/resources.sqlite3",
        )
        self.assertEqual(summary.build_count, 46)
        self.assertEqual(summary.lineage_count, 4)
        self.assertEqual(summary.exact_class_tree_count, 44)
        self.assertEqual(summary.shape_class_tree_count, 44)


if __name__ == "__main__":
    unittest.main()
