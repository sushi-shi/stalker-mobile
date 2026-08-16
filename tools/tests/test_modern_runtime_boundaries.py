import pathlib
import re
import unittest


ROOT = pathlib.Path(__file__).resolve().parents[2]
MODERN_MANIFESTS = [
    ROOT / "crates/stalker-content/Cargo.toml",
    ROOT / "crates/stalker-engine/Cargo.toml",
    ROOT / "crates/stalker-present/Cargo.toml",
    ROOT / "crates/stalker-exhibit/Cargo.toml",
]

# Every host that configures a real wgpu swapchain. All three draw output
# that is already display-encoded, so all three must pick the same way.
SWAPCHAIN_HOSTS = [
    ROOT / "apps/stalker-desktop/src/main.rs",
    ROOT / "apps/stalker-desktop/src/play.rs",
    ROOT / "apps/stalker-museum-wasm/src/lib.rs",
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

    def test_every_swapchain_host_picks_its_format_the_same_way(self):
        """All three hosts must take the swapchain format from one owner.

        The browser preferred the adapter's first advertised format, which
        on a WebGPU canvas is the sRGB one; the shader's output is already
        display-encoded, so that second encode lifted every mid-tone by a
        measured mean of 48/255 against the CPU reference. The numeric
        statement of that lives in
        `crates/stalker-gpu/tests/surface_color_space.rs`; this keeps the
        three hosts from drifting apart again, which is the part no pixel
        test on one host can see.
        """
        for host in SWAPCHAIN_HOSTS:
            source = host.read_text(encoding="utf-8")
            configured = re.findall(r"^\s*format,?\s*$", source, re.MULTILINE)
            picks = source.count("stalker_gpu::display_surface_format(")
            self.assertGreaterEqual(
                picks,
                1,
                f"{host} configures a surface without the shared format picker",
            )
            # The classic regression: taking the adapter's preferred entry,
            # which is the sRGB one wherever both are offered.
            self.assertNotIn("capabilities.formats[0]", source, host)
            self.assertNotIn("surface_capabilities.formats[0]", source, host)
            self.assertNotIn("get_default_config", source, host)
            self.assertTrue(
                configured,
                f"{host} names no surface format field; the check is stale",
            )

    def test_the_format_picker_states_the_non_srgb_rule(self):
        source = (ROOT / "crates/stalker-gpu/src/texture.rs").read_text(
            encoding="utf-8"
        )
        self.assertIn("pub fn display_surface_format(", source)
        self.assertIn("!format.is_srgb()", source)


if __name__ == "__main__":
    unittest.main()
