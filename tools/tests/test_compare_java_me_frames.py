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


class CaptureProvenance(unittest.TestCase):
    """The manifests both capture scripts write are read, and can say no.

    Every route hash in the checked-in captures had drifted from the route on
    disk, and two emulator patches had been added since, while the comparison
    reported per-label agreement as though the same keystrokes had driven both
    runtimes. Nothing read the manifests that recorded all of it.
    """

    def setUp(self) -> None:
        self.module = load_module()
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        base = Path(self.directory.name)

        self.route_dir = base / "routes"
        self.route_dir.mkdir()
        (self.route_dir / "00-boot.txt").write_text("shot boot-splash\n")
        self.module.ROUTE_DIR = self.route_dir

        self.patch_dir = base / "patches"
        self.patch_dir.mkdir()
        (self.patch_dir / "one.patch").write_text("--- a\n+++ b\n")
        self.module.PATCH_DIR = self.patch_dir

        self.jar = base / "archive.jar"
        self.jar.write_bytes(b"archive")

        self.roots = {"emulator": base / "emulator", "port": base / "port"}
        for root in self.roots.values():
            (root / "pass-1" / "00-boot").mkdir(parents=True)
            (root / "pass-2" / "00-boot").mkdir(parents=True)
        self.write_manifests()

    def write_manifests(self, **override: str) -> None:
        route = self.module.sha256_of(self.route_dir / "00-boot.txt")
        jar = self.module.sha256_of(self.jar)
        patch = self.module.sha256_of(self.patch_dir / "one.patch")
        rows = {
            "jar_sha256": jar,
            "passes": "2",
            "route": route,
            "patch": patch,
            "commit": "373c3636042a5ae80c745647e08d3633d08a95eb",
            **override,
        }
        shared = f"jar_sha256\t{rows['jar_sha256']}\npasses\t{rows['passes']}\n"
        shared += f"route_sha256\t00-boot\t{rows['route']}\n"
        (self.roots["port"] / "manifest.tsv").write_text("# port\n" + shared)
        (self.roots["emulator"] / "manifest.tsv").write_text(
            "# emulator\n"
            + shared
            + f"emulator_commit\t{rows['commit']}\n"
            + f"emulator_patch\tone.patch\t{rows['patch']}\n"
        )

    def check(self) -> list:
        return self.module.check_capture_provenance(
            self.roots, self.jar, {"00-boot"}, {"emulator": 2, "port": 2}
        )

    def test_matching_manifests_pass(self) -> None:
        self.assertEqual(self.check(), [])

    def test_an_edited_route_is_refused(self) -> None:
        (self.route_dir / "00-boot.txt").write_text("shot boot-splash\nkey 5\n")
        failures = self.check()
        self.assertEqual(len(failures), 2, failures)
        for failure in failures:
            self.assertIn("different keystrokes", failure)

    def test_an_added_emulator_patch_is_refused(self) -> None:
        (self.patch_dir / "two.patch").write_text("--- c\n+++ d\n")
        self.assertIn("applied since=['two.patch']", "\n".join(self.check()))

    def test_a_different_archive_is_refused(self) -> None:
        self.jar.write_bytes(b"a different archive")
        self.assertEqual(len(self.check()), 2, self.check())

    def test_a_missing_manifest_is_refused(self) -> None:
        (self.roots["port"] / "manifest.tsv").unlink()
        self.assertIn("no manifest.tsv", "\n".join(self.check()))

    def test_a_route_with_no_recorded_capture_is_refused(self) -> None:
        (self.route_dir / "01-menu.txt").write_text("shot menu\n")
        failures = self.module.check_capture_provenance(
            self.roots, self.jar, {"00-boot", "01-menu"}, {"emulator": 2, "port": 2}
        )
        self.assertEqual(
            len([line for line in failures if "01-menu was never captured" in line]), 2
        )

    def test_a_pass_count_claim_larger_than_the_captures_is_refused(self) -> None:
        self.write_manifests(passes="4")
        self.assertIn("records 4 passes, 2 are on disk", "\n".join(self.check()))


if __name__ == "__main__":
    unittest.main()
