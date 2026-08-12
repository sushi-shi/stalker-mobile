import pathlib
import unittest


ROOT = pathlib.Path(__file__).resolve().parents[2]
MODERN_MANIFESTS = [
    ROOT / "crates/stalker-content/Cargo.toml",
    ROOT / "crates/stalker-engine/Cargo.toml",
    ROOT / "crates/stalker-present/Cargo.toml",
    ROOT / "crates/stalker-exhibit/Cargo.toml",
]


class ModernRuntimeBoundariesTest(unittest.TestCase):
    def test_production_crates_do_not_depend_on_transliteration(self):
        for manifest in MODERN_MANIFESTS:
            source = manifest.read_text(encoding="utf-8")
            self.assertNotIn("transliteration/", source, manifest)
            self.assertNotIn("stalker-game-xlat", source, manifest)
            self.assertNotIn("stalker-jvm", source, manifest)

    def test_museum_has_one_shared_level_inspection_owner(self):
        source = (ROOT / "apps/stalker-museum-wasm/src/lib.rs").read_text(
            encoding="utf-8"
        )
        self.assertIn("enum InspectionState", source)
        self.assertIn("Session(Rc<RefCell<InspectionSession>>)", source)
        self.assertNotIn("struct LevelPartitions {\n    sections: Vec<LevelSectionPartition>,\n    active:", source)

    def test_editor_uses_the_shared_gpu_viewer(self):
        source = (ROOT / "web/src/pages/museum/editor/index.astro").read_text(
            encoding="utf-8"
        )
        self.assertIn("data-editor-canvas", source)
        self.assertIn("inspection.start_viewer", source)
        self.assertIn("roomThumbnails", source)


if __name__ == "__main__":
    unittest.main()
