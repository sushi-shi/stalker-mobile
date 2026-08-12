//! Structural verification of the N70 dialogue pack and its ledger.
//!
//! The ledger under `dialogues/n70/ledger.toml` is the complete accounting
//! of the recovered conversations: these tests fail whenever it and the
//! compiled graphs drift apart, whenever a dialogue-range text slot escapes
//! classification, or (with the corpus present) whenever a referenced slot
//! does not carry real text in the original archive.

use serde::Deserialize;
use stalker_content::{
    compile_dialogue, n70_localization_registry, Condition, DialogueGraph, TextKey,
    N70_DIALOGUE_LEDGER, N70_DIALOGUE_SOURCES,
};
use std::collections::{BTreeMap, BTreeSet};
use std::{fs, path::PathBuf};

#[derive(Debug, Deserialize)]
struct Ledger {
    dialogues: Vec<LedgerEntry>,
}

#[derive(Debug, Deserialize)]
struct LedgerEntry {
    id: String,
    speaker_id: i16,
    name_text_slot: usize,
    phases: Vec<i32>,
    initial_phase: i32,
    #[allow(dead_code)]
    external_phase_entries: Vec<ExternalPhaseEntry>,
    table_slots: Vec<usize>,
    referenced_slots: Vec<usize>,
    skipped_slots: Vec<SkippedSlot>,
    verified: bool,
    #[allow(dead_code)]
    notes: String,
}

#[derive(Debug, Deserialize)]
struct ExternalPhaseEntry {
    #[allow(dead_code)]
    phase: i32,
    #[allow(dead_code)]
    source: String,
}

#[derive(Debug, Deserialize)]
struct SkippedSlot {
    slot: usize,
    reason: String,
}

fn ledger() -> Ledger {
    toml::from_str(N70_DIALOGUE_LEDGER).expect("ledger.toml parses")
}

fn compiled_graphs() -> BTreeMap<String, DialogueGraph> {
    let registry = n70_localization_registry();
    N70_DIALOGUE_SOURCES
        .iter()
        .map(|(name, source)| {
            let graph = compile_dialogue(source, Some(&registry))
                .unwrap_or_else(|error| panic!("dialogue {name}: {error}"));
            (name.to_string(), graph)
        })
        .collect()
}

fn text_key_slot(key: &TextKey) -> usize {
    key.as_str()
        .strip_prefix("dialogue-line-")
        .unwrap_or_else(|| panic!("{key} is not a dialogue-line key"))
        .parse()
        .unwrap_or_else(|_| panic!("{key} has no slot number"))
}

fn referenced_slots(graph: &DialogueGraph) -> BTreeSet<usize> {
    let mut slots = BTreeSet::new();
    for phase in graph.phases.values() {
        for node in phase.nodes.values() {
            for speech in &node.speech {
                slots.insert(text_key_slot(&speech.text));
            }
            for choice in &node.choices {
                slots.insert(text_key_slot(&choice.text));
            }
        }
    }
    slots
}

#[test]
fn ledger_matches_the_compiled_graphs() {
    let ledger = ledger();
    let graphs = compiled_graphs();
    assert_eq!(ledger.dialogues.len(), 18);
    assert_eq!(graphs.len(), 18);

    let mut speaker_ids = BTreeSet::new();
    for entry in &ledger.dialogues {
        let graph = graphs
            .get(&entry.id)
            .unwrap_or_else(|| panic!("ledger lists unknown dialogue {}", entry.id));

        let ledger_phases: BTreeSet<String> =
            entry.phases.iter().map(|phase| phase.to_string()).collect();
        let graph_phases: BTreeSet<String> = graph.phases.keys().cloned().collect();
        assert_eq!(ledger_phases, graph_phases, "{} phases", entry.id);
        assert!(
            entry.phases.contains(&entry.initial_phase),
            "{} initial phase is listed",
            entry.id
        );

        let ledger_referenced: BTreeSet<usize> = entry.referenced_slots.iter().copied().collect();
        assert_eq!(
            ledger_referenced.len(),
            entry.referenced_slots.len(),
            "{} referenced slots are unique",
            entry.id
        );
        assert_eq!(
            referenced_slots(graph),
            ledger_referenced,
            "{} referenced slots",
            entry.id
        );

        let skipped: BTreeSet<usize> = entry.skipped_slots.iter().map(|slot| slot.slot).collect();
        assert_eq!(
            skipped.len(),
            entry.skipped_slots.len(),
            "{} skipped slots are unique",
            entry.id
        );
        for slot in &entry.skipped_slots {
            assert!(
                matches!(slot.reason.as_str(), "immediate-exit" | "unreachable"),
                "{} slot {} has reviewed reason {:?}",
                entry.id,
                slot.slot,
                slot.reason
            );
        }
        assert!(
            skipped.is_disjoint(&ledger_referenced),
            "{} slots are either referenced or skipped, never both",
            entry.id
        );
        let table: BTreeSet<usize> = entry.table_slots.iter().copied().collect();
        assert_eq!(table.len(), entry.table_slots.len());
        let mut accounted = ledger_referenced.clone();
        accounted.extend(&skipped);
        assert_eq!(
            accounted, table,
            "{} accounts for every table slot",
            entry.id
        );

        assert!(
            speaker_ids.insert(entry.speaker_id),
            "speaker {} is unique",
            entry.speaker_id
        );
        assert!(
            entry.verified,
            "{} must be branch-verified or removed from the shipped pack",
            entry.id
        );
        assert!((337..=353).contains(&entry.name_text_slot) || entry.name_text_slot == 387);
    }
    let expected_speakers: BTreeSet<i16> = (4..=21).collect();
    assert_eq!(speaker_ids, expected_speakers);
}

#[test]
fn every_dialogue_range_slot_is_accounted_for() {
    let ledger = ledger();
    let mut union = BTreeSet::new();
    for entry in &ledger.dialogues {
        for slot in &entry.table_slots {
            assert!(
                union.insert(*slot),
                "slot {slot} appears in two dialogue tables"
            );
        }
    }
    let mut expected: BTreeSet<usize> = (78..=308).collect();
    expected.insert(394);
    assert_eq!(
        union, expected,
        "the dialogue text range 78..=308 plus 394 is exactly covered"
    );
}

#[test]
fn conditions_stay_within_the_recovered_campaign_vocabulary() {
    // Every gate recovered from advanceDialogue is a flag, item, or money
    // test; anything else appearing in the N70 pack is a conversion error.
    for graph in compiled_graphs().values() {
        for phase in graph.phases.values() {
            for node in phase.nodes.values() {
                for choice in &node.choices {
                    if let Some(condition) = &choice.condition {
                        assert_recovered_condition(condition);
                    }
                }
            }
        }
    }
}

fn assert_recovered_condition(condition: &Condition) {
    match condition {
        Condition::Flag { .. } | Condition::HasItem { .. } | Condition::Money { .. } => {}
        Condition::Not { value } => assert_recovered_condition(value),
        Condition::All { values } | Condition::Any { values } => {
            values.iter().for_each(assert_recovered_condition);
        }
        other => panic!("unexpected condition in the N70 pack: {other:?}"),
    }
}

#[test]
fn referenced_slots_carry_real_text_in_the_original_archive() {
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/Stalker_ru_nokn70.jar");
    let Ok(bytes) = fs::read(&path) else {
        eprintln!("corpus absent; skipping archive text check");
        return;
    };
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes.as_slice())).unwrap();
    let mut data = Vec::new();
    std::io::Read::read_to_end(
        &mut archive.by_name("d").expect("bootstrap data pack"),
        &mut data,
    )
    .unwrap();
    let pack = stalker_formats::data_pack::parse(&data).unwrap();

    let ledger = ledger();
    for entry in &ledger.dialogues {
        for slot in &entry.referenced_slots {
            let text = pack
                .text
                .entry(*slot)
                .unwrap_or_else(|| panic!("{} references absent slot {slot}", entry.id));
            assert!(
                !text.is_empty(),
                "{} references empty slot {slot}",
                entry.id
            );
        }
        for slot in &entry.skipped_slots {
            assert!(
                pack.text.entry(slot.slot).is_some(),
                "{} skips a slot outside the table",
                entry.id
            );
        }
    }
}
