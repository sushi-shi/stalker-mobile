from __future__ import annotations

import tempfile
import unittest
from pathlib import Path

import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools/transliteration"))

import validate_port_state_ownership as ownership


class PortStateOwnershipTests(unittest.TestCase):
    def validate(self, source: str, ledger_rows: str, manifest: str) -> list[str]:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "state.rs").write_text(source)
            ledger = root / "ownership.tsv"
            ledger.write_text(
                "java_class\tjava_field\tdescriptor\trust_owner\trust_type\thandle\tnotes\n"
                + ledger_rows
            )
            manifest_path = root / "state.toml"
            manifest_path.write_text(manifest)
            errors, _ = ownership.validate(root, manifest_path, ledger)
            return errors

    def test_complete_repository_inventory_has_one_representation_per_field(self) -> None:
        errors, counts = ownership.validate(
            ROOT, ROOT / "transliteration/audits/state-ownership.toml", ROOT / "transliteration/audits/generated/ownership.tsv"
        )
        self.assertEqual(errors, [])
        self.assertEqual(counts["java"], 667)
        self.assertEqual(counts["direct"] + counts["exceptional"], 667)

    def test_two_persistent_owners_are_rejected(self) -> None:
        errors = self.validate(
            "pub struct First {\n pub value: i32,\n}\npub struct Second {\n pub value: i32,\n}\n",
            "State\tvalue\tI\tgame.state\ti32\tno\t\n",
            '''
[[class]]
java_class = "State"
roots = [
  { file = "state.rs", rust_struct = "First" },
  { file = "state.rs", rust_struct = "Second" },
]
''',
        )
        self.assertTrue(any("multiple persistent Rust owners" in error for error in errors), errors)

    def test_narrowed_java_array_is_rejected(self) -> None:
        errors = self.validate(
            "pub struct State {\n pub values: Vec<i16>,\n}\n",
            "State\tvalues\t[I\tgame.state\tVec<i32>\tno\t\n",
            '''
[[class]]
java_class = "State"
roots = [{ file = "state.rs", rust_struct = "State" }]
''',
        )
        self.assertTrue(any("JVM [I does not match Vec<i16>" in error for error in errors), errors)

    def test_missing_java_field_needs_a_reviewed_representation(self) -> None:
        errors = self.validate(
            "pub struct State {\n pub present: i32,\n}\n",
            "State\tmissing\tI\tgame.state\ti32\tno\t\n",
            '''
[[class]]
java_class = "State"
roots = [{ file = "state.rs", rust_struct = "State" }]
''',
        )
        self.assertIn("State.missing: no Rust field or reviewed representation", errors)

    def test_java_shaped_local_mirror_is_rejected_by_reverse_scan(self) -> None:
        errors = self.validate(
            '''
pub struct Canonical {
    pub value: i32,
}
pub struct Other {
    pub other: i32,
    pub value: i32,
}
''',
            "Canonical\tvalue\tI\tgame.canonical\ti32\tno\t\n"
            "Other\tother\tI\tgame.other\ti32\tno\t\n",
            '''
[[class]]
java_class = "Canonical"
roots = [{ file = "state.rs", rust_struct = "Canonical" }]
[[class]]
java_class = "Other"
roots = [{ file = "state.rs", rust_struct = "Other" }]
''',
        )
        self.assertTrue(
            any("Other.value: unclassified Java-shaped persistent field" in error for error in errors),
            errors,
        )

    def test_mutable_field_copy_round_trip_is_detected(self) -> None:
        source = """
fn adapter(host: &mut Host) {
    let mut damage = host.game_state.fields.damage_applied;
    update(&mut damage);
    host.game_state.fields.damage_applied = damage;
}
"""
        self.assertEqual(
            ownership.mutable_field_copy_round_trips(source),
            [("damage", "host.game_state.fields.damage_applied", 3)],
        )

    def test_renamed_aggregate_mirror_is_rejected_by_shape(self) -> None:
        errors = self.validate(
            '''
pub struct Canonical {
    pub first_value: i32,
    pub second_value: i32,
    pub third_value: i32,
    pub fourth_value: i32,
}
pub struct InnocentName {
    pub first_value: i32,
    pub second_value: i32,
    pub third_value: i32,
    pub fourth_value: i32,
}
''',
            "Canonical\tfirstValue\tI\tgame.canonical\ti32\tno\t\n"
            "Canonical\tsecondValue\tI\tgame.canonical\ti32\tno\t\n"
            "Canonical\tthirdValue\tI\tgame.canonical\ti32\tno\t\n"
            "Canonical\tfourthValue\tI\tgame.canonical\ti32\tno\t\n",
            '''
[aggregate_mirror_scan]
minimum_fields = 4
minimum_fraction = 0.6
[[class]]
java_class = "Canonical"
roots = [{ file = "state.rs", rust_struct = "Canonical" }]
''',
        )
        self.assertTrue(any("probable renamed aggregate mirror" in error for error in errors), errors)

    def test_immutable_derived_view_is_not_a_mutable_mirror(self) -> None:
        source = """
fn adapter(host: &Host) {
    let damage = host.game_state.fields.damage_applied;
    render(damage);
}
"""
        self.assertEqual(ownership.mutable_field_copy_round_trips(source), [])


if __name__ == "__main__":
    unittest.main()
