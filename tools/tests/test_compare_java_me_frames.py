"""Regression tests for failures that once made the live-frame oracle lie."""

from __future__ import annotations

import importlib.util
import sys
import tempfile
import tomllib
import unittest
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent


def load_module():
    path = ROOT / "tools/transliteration/compare_java_me_frames.py"
    spec = importlib.util.spec_from_file_location("compare_java_me_frames", path)
    module = importlib.util.module_from_spec(spec)
    sys.modules["compare_java_me_frames"] = module
    spec.loader.exec_module(module)
    return module


class CaptureIntegrity(unittest.TestCase):
    def setUp(self) -> None:
        self.module = load_module()
        self.shot = self.module.Shot("checkpoint", "route")

    @staticmethod
    def frame(root: Path, pass_number: int, contents: bytes) -> None:
        path = root / f"pass-{pass_number}" / "route" / "checkpoint.png"
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(contents)

    def test_missing_frame_in_any_pass_is_not_called_stable(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.frame(root, 1, b"first")
            (root / "pass-2").mkdir()

            unstable, missing = self.module.check_stability(root, [self.shot])

            self.assertEqual(unstable, [])
            self.assertEqual(missing, [("route/checkpoint", "pass-2")])

    def test_different_pass_bytes_are_unstable(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.frame(root, 1, b"first")
            self.frame(root, 2, b"second")

            unstable, missing = self.module.check_stability(root, [self.shot])

            self.assertEqual(missing, [])
            self.assertEqual(unstable[0][0], "route/checkpoint")

    def test_scoped_ratchet_update_preserves_other_routes(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            ratchet = Path(directory) / "agreement.toml"
            ratchet.write_text(
                '[shots."old-route/old"]\n'
                'layer = "2d"\n'
                'verdict = "compared"\n'
                'differing_pixels = 0\n'
            )
            result = self.module.Result(
                "new",
                "new-route",
                "2d",
                "compared",
                metrics={"differing_pixels": 0},
            )

            self.module.write_ratchet(ratchet, [result], preserve_existing=True)
            entries = tomllib.loads(ratchet.read_text())["shots"]

            self.assertEqual(set(entries), {"old-route/old", "new-route/new"})


if __name__ == "__main__":
    unittest.main()
