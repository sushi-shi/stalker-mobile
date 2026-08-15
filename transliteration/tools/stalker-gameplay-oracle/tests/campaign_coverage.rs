//! Machine check for `campaign_coverage.toml`: the campaign coverage ledger
//! must stay total and truthful as scenarios and content evolve.
//!
//! - the ending count matches the compiled dialogue corpus's
//!   `trigger_ending` actions (corpus-gated);
//! - all seventeen world-map locations are accounted for;
//! - every `covered_by` name is a real test function of this crate's
//!   integration suites;
//! - every branch either names a covering scenario or carries a reviewed
//!   reason;
//! - the branch dialogue lists cover all eighteen ledger conversations;
//! - every unreachable-content entry carries its blocker.

use serde::Deserialize;

const LEDGER: &str = include_str!("../campaign_coverage.toml");
const SCENARIO_SOURCES: [&str; 2] = [
    include_str!("n70_gameplay_oracle.rs"),
    include_str!("n70_campaign_oracle.rs"),
];

#[derive(Deserialize)]
struct Ledger {
    endings: Vec<Entry>,
    terminals: Vec<Entry>,
    locations: Vec<Location>,
    branches: Vec<Branch>,
    unreachable: Vec<Unreachable>,
}

#[derive(Deserialize)]
struct Entry {
    id: String,
    trigger: String,
    covered_by: Vec<String>,
}

#[derive(Deserialize)]
struct Location {
    id: i64,
    name: String,
    covered_by: Vec<String>,
}

#[derive(Deserialize)]
struct Branch {
    id: String,
    description: String,
    dialogues: Vec<String>,
    covered_by: Vec<String>,
    reason: Option<String>,
}

#[derive(Deserialize)]
struct Unreachable {
    id: String,
    description: String,
}

fn ledger() -> Ledger {
    toml::from_str(LEDGER).expect("the coverage ledger parses")
}

fn assert_scenarios_exist(names: &[String], at: &str) {
    for name in names {
        assert!(
            SCENARIO_SOURCES
                .iter()
                .any(|source| source.contains(&format!("fn {name}()"))),
            "{at}: covering scenario {name} is not a test function of this crate"
        );
    }
}

#[test]
fn the_ledger_accounts_for_every_location_and_branch() {
    let ledger = ledger();

    let mut location_ids: Vec<i64> = ledger.locations.iter().map(|entry| entry.id).collect();
    location_ids.sort_unstable();
    assert_eq!(
        location_ids,
        (0..17).collect::<Vec<i64>>(),
        "all seventeen locations are accounted for exactly once"
    );
    for location in &ledger.locations {
        assert!(
            !location.covered_by.is_empty(),
            "location {} ({}) has no covering scenario",
            location.id,
            location.name
        );
        assert_scenarios_exist(&location.covered_by, &location.name);
    }

    for entry in ledger.endings.iter().chain(&ledger.terminals) {
        assert!(!entry.trigger.is_empty(), "{}: empty trigger", entry.id);
        assert!(
            !entry.covered_by.is_empty(),
            "{}: no covering scenario",
            entry.id
        );
        assert_scenarios_exist(&entry.covered_by, &entry.id);
    }

    for branch in &ledger.branches {
        assert!(
            !branch.description.is_empty(),
            "{}: empty description",
            branch.id
        );
        assert!(
            !branch.covered_by.is_empty()
                || branch.reason.as_deref().is_some_and(|r| !r.is_empty()),
            "branch {} is neither covered nor excused",
            branch.id
        );
        assert_scenarios_exist(&branch.covered_by, &branch.id);
    }

    for entry in &ledger.unreachable {
        assert!(
            !entry.description.is_empty(),
            "{}: unreachable content without its blocker",
            entry.id
        );
    }
}

/// The eighteen recovered conversations must all appear in the branch
/// accounting; a nineteenth dialogue in the corpus fails the count below.
#[test]
fn the_branches_cover_all_eighteen_dialogues() {
    let ledger = ledger();
    let mut named: Vec<&str> = ledger
        .branches
        .iter()
        .flat_map(|branch| branch.dialogues.iter().map(String::as_str))
        .collect();
    named.sort_unstable();
    named.dedup();
    let mut expected: Vec<&str> = stalker_content::n70_dialogue_bindings()
        .iter()
        .map(|binding| binding.id.as_str())
        .collect();
    expected.sort_unstable();
    assert_eq!(
        named, expected,
        "the branch dialogue lists cover the ledger conversations exactly"
    );
}

/// Corpus-gated: the number of `[[endings]]` entries equals the number of
/// `trigger_ending` actions across every compiled dialogue graph, so a
/// hypothetical second ending in recovered content cannot go unaccounted.
#[test]
fn the_ending_count_matches_the_compiled_corpus() {
    let path = stalker_gameplay_oracle::jar_path();
    if !path.exists() {
        eprintln!("corpus absent; skipping the ending count");
        return;
    }
    let content = stalker_gameplay_oracle::content();
    let mut trigger_sites = 0usize;
    for id in content.dialogue_ids() {
        let graph = content.dialogue(id).expect("listed dialogues compile");
        for phase in graph.phases.values() {
            for node in phase.nodes.values() {
                trigger_sites += node
                    .actions
                    .iter()
                    .filter(|action| matches!(action, stalker_content::Action::TriggerEnding))
                    .count();
            }
        }
    }
    assert_eq!(
        trigger_sites,
        ledger().endings.len(),
        "every trigger_ending site in the corpus has a ledger ending"
    );
}
