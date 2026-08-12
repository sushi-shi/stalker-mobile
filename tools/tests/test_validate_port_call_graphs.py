from __future__ import annotations

import sqlite3
import tempfile
import unittest
from contextlib import closing
from pathlib import Path

import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/transliteration"))

import validate_port_call_graphs as call_graphs


class PortCallGraphTests(unittest.TestCase):
    def test_function_parser_ignores_non_code_braces(self) -> None:
        source = r'''
fn target() {
    let text = "}";
    let raw = r#"{"#;
    // }
    /* { nested /* } */ } */
    wanted::callee();
}
'''
        body = call_graphs.rust_function_body(source, "target")
        self.assertIn("wanted::callee()", body)

    def test_function_parser_can_scope_duplicate_methods_to_an_impl(self) -> None:
        source = r'''
impl First {
    fn key_pressed(&mut self) { first::callee(); }
}
impl Second {
    fn key_pressed(&mut self) { second::callee(); }
}
'''
        body = call_graphs.rust_function_body(source, "Second::key_pressed")
        self.assertIn("second::callee()", body)
        self.assertNotIn("first::callee()", body)

    def test_checked_npc_graph_matches_original_and_port(self) -> None:
        manifest = (
            ROOT
            / "transliteration"
            / "audits"
            / "call-graphs"
            / "npc-dialogue.toml"
        )
        with closing(sqlite3.connect(call_graphs.DATABASE)) as connection:
            count, errors = call_graphs.check_manifest(manifest, connection)
        self.assertEqual(count, 30)
        self.assertEqual(errors, [])

    def test_every_checked_production_graph_matches_original_and_port(self) -> None:
        manifests = sorted(
            (ROOT / "transliteration" / "audits" / "call-graphs").glob("*.toml")
        )
        total = 0
        errors: list[str] = []
        with closing(sqlite3.connect(call_graphs.DATABASE)) as connection:
            for manifest in manifests:
                count, found = call_graphs.check_manifest(manifest, connection)
                total += count
                errors.extend(found)
        self.assertEqual(len(manifests), 64)
        self.assertEqual(total, 1405)
        self.assertEqual(errors, [])

    def test_graph_report_has_an_honest_original_edge_denominator(self) -> None:
        manifests = sorted(
            (ROOT / "transliteration" / "audits" / "call-graphs").glob("*.toml")
        )
        semantic_methods = call_graphs.reviewed_java_methods()
        with closing(sqlite3.connect(call_graphs.DATABASE)) as connection:
            original = call_graphs.reviewed_java_edges(
                connection, "Stalker_ru_nokn70.jar", semantic_methods
            )
        manifested = call_graphs.manifest_java_edges(manifests)
        cross_class = {
            edge
            for edge in original
            if call_graphs.java_owner(edge[0]) != call_graphs.java_owner(edge[1])
        }

        # The denominator prevents the larger semantic-hop count from being
        # mistaken for bytecode-graph coverage. Every reviewed original edge is
        # now manifested, including explicit adaptations whose Java call is
        # intentionally erased rather than represented by a fake Rust hop.
        self.assertEqual(len(original), 734)
        self.assertEqual(len(original & manifested), 734)
        self.assertEqual(len(cross_class), 442)
        self.assertEqual(len(cross_class & manifested), 442)

    def test_graph_report_has_an_external_platform_denominator(self) -> None:
        manifests = sorted(
            (ROOT / "transliteration" / "audits" / "call-graphs").glob("*.toml")
        )
        reviewed_bodies = call_graphs.reviewed_java_bodies()
        with closing(sqlite3.connect(call_graphs.DATABASE)) as connection:
            external = call_graphs.reviewed_external_java_edges(
                connection, "Stalker_ru_nokn70.jar", reviewed_bodies
            )
        manifested = call_graphs.manifest_java_edges(manifests)

        self.assertEqual(len(reviewed_bodies), 458)
        self.assertEqual(len(external), 626)
        self.assertEqual(len({callee for _caller, callee in external}), 168)
        self.assertEqual(len(external & manifested), 626)

    def test_an_erased_edge_needs_an_explicit_evidenced_adaptation(self) -> None:
        manifest = '''
scenario = "undocumented-erasure"
archive = "Stalker_ru_nokn70.jar"
edge_count = 1
[[edge]]
semantic = "IntervalTimer.reset -> IntervalTimer.poll"
java_caller = "n.a:()V"
java_callee = "n.a:()I"
'''
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "undocumented-erasure.toml"
            path.write_text(manifest)
            with closing(sqlite3.connect(call_graphs.DATABASE)) as connection:
                _, errors = call_graphs.check_manifest(path, connection)
        self.assertTrue(
            any("no Rust path or explicit adaptation" in error for error in errors),
            errors,
        )

    def test_an_adaptation_without_live_host_evidence_fails(self) -> None:
        manifest = '''
scenario = "unevidenced-adaptation"
archive = "Stalker_ru_nokn70.jar"
edge_count = 1
[[edge]]
semantic = "MainMenuScreen.renderForward -> MainMenuScreen.busyWaitMillis"
java_caller = "y.c:(Ljavax/microedition/lcdui/Graphics;)V"
java_callee = "y.a:(J)V"
adaptation = { reason = "host pacing", evidence_file = "transliteration/apps/stalker-xlat-runner/src/host.rs", evidence_caller = "Presenter::new", evidence_token = "not a real pacing policy" }
'''
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "unevidenced-adaptation.toml"
            path.write_text(manifest)
            with closing(sqlite3.connect(call_graphs.DATABASE)) as connection:
                _, errors = call_graphs.check_manifest(path, connection)
        self.assertTrue(any("adaptation evidence missing" in error for error in errors), errors)

    def test_an_erased_platform_call_can_cite_the_hash_locked_body_audit(self) -> None:
        manifest = '''
scenario = "audited-object-constructor"
archive = "Stalker_ru_nokn70.jar"
edge_count = 1
[[edge]]
semantic = "BitmapFont.<init> -> Object.<init>"
java_caller = "h.<init>:()V"
java_callee = "java/lang/Object.<init>:()V"
adaptation = { reason = "Rust has no Java Object superclass", audit_classification = "erased" }
'''
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "audited-object-constructor.toml"
            path.write_text(manifest)
            with closing(sqlite3.connect(call_graphs.DATABASE)) as connection:
                count, errors = call_graphs.check_manifest(path, connection)
        self.assertEqual(count, 1)
        self.assertEqual(errors, [])

    def test_a_body_audit_adaptation_ratchets_its_classification(self) -> None:
        manifest = '''
scenario = "wrong-audited-classification"
archive = "Stalker_ru_nokn70.jar"
edge_count = 1
[[edge]]
semantic = "BitmapFont.<init> -> Object.<init>"
java_caller = "h.<init>:()V"
java_callee = "java/lang/Object.<init>:()V"
adaptation = { reason = "Rust has no Java Object superclass", audit_classification = "equivalent" }
'''
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "wrong-audited-classification.toml"
            path.write_text(manifest)
            with closing(sqlite3.connect(call_graphs.DATABASE)) as connection:
                _, errors = call_graphs.check_manifest(path, connection)
        self.assertTrue(
            any("body classification changed" in error for error in errors), errors
        )

    def test_a_missing_rust_hop_fails_the_gate(self) -> None:
        manifest = '''
scenario = "broken"
archive = "Stalker_ru_nokn70.jar"
edge_count = 1
[[edge]]
semantic = "dialogue dispatch"
java_caller = "g.l:()V"
java_callee = "g.g:(B)V"
[[edge.rust]]
file = "transliteration/crates/stalker-game-xlat/src/gameplay_input.rs"
caller = "handle_gameplay_input"
callee = "a_function_that_does_not_exist("
'''
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "broken.toml"
            path.write_text(manifest)
            with closing(sqlite3.connect(call_graphs.DATABASE)) as connection:
                _, errors = call_graphs.check_manifest(path, connection)
        self.assertTrue(any("Rust hop missing" in error for error in errors), errors)

    def test_a_real_raw_edge_with_the_wrong_semantic_label_fails_the_gate(self) -> None:
        manifest = '''
scenario = "mislabelled"
archive = "Stalker_ru_nokn70.jar"
edge_count = 1
[[edge]]
semantic = "GameState.handleGameplayInput -> GameState.advanceDialogue"
java_caller = "g.l:()V"
java_callee = "g.m:()V"
[[edge.rust]]
file = "transliteration/crates/stalker-game-xlat/src/gameplay_input.rs"
caller = "handle_gameplay_input"
callee = "GameplayInputEffect::RebuildAvailableMapLocations"
[[edge.rust]]
file = "transliteration/apps/stalker-xlat-runner/src/session.rs"
caller = "apply_gameplay_effects"
callee = "map_travel::rebuild_available_map_locations("
'''
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "mislabelled.toml"
            path.write_text(manifest)
            with closing(sqlite3.connect(call_graphs.DATABASE)) as connection:
                _, errors = call_graphs.check_manifest(path, connection)
        self.assertTrue(any("semantic label mismatch" in error for error in errors), errors)

    def test_a_forbidden_candidate_only_edge_fails_the_gate(self) -> None:
        manifest = '''
scenario = "broken-extra-edge"
archive = "Stalker_ru_nokn70.jar"
edge_count = 0
forbidden_count = 1
[[forbidden_rust]]
semantic = "test fixture leaked into production"
glob = "transliteration/apps/stalker-xlat-runner/src/**/*.rs"
callee = "render_frame_with_fault("
'''
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "broken-extra-edge.toml"
            path.write_text(manifest)
            with closing(sqlite3.connect(call_graphs.DATABASE)) as connection:
                _, errors = call_graphs.check_manifest(path, connection)
        self.assertTrue(
            any("forbidden Rust edge present" in error for error in errors), errors
        )

    def test_an_out_of_order_rust_sequence_fails_the_gate(self) -> None:
        manifest = '''
scenario = "broken-order"
archive = "Stalker_ru_nokn70.jar"
edge_count = 0
sequence_count = 1
[[rust_sequence]]
semantic = "gameplay input order"
file = "transliteration/crates/stalker-game-xlat/src/gameplay_input.rs"
caller = "update"
callees = ["update_player_level_from_experience(", "handle_gameplay_input("]
'''
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "broken-order.toml"
            path.write_text(manifest)
            with closing(sqlite3.connect(call_graphs.DATABASE)) as connection:
                _, errors = call_graphs.check_manifest(path, connection)
        self.assertTrue(
            any("ordered Rust sequence missing/reordered" in error for error in errors),
            errors,
        )


if __name__ == "__main__":
    unittest.main()
