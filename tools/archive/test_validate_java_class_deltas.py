from pathlib import Path
import sys
import unittest


ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))

from validate_java_class_deltas import validate  # noqa: E402


class JavaFocusedClassDeltaTest(unittest.TestCase):
    def test_focused_sources_cover_every_rich_game_state_shape(self) -> None:
        self.assertEqual(
            validate(
                ROOT / "_reference/java-symbols.sqlite3",
                ROOT / "_reference/java-reconstruction/deltas",
                ROOT / "_reference/java-reconstruction/snapshots/index.toml",
            ),
            (32, 14, 426),
        )


if __name__ == "__main__":
    unittest.main()
