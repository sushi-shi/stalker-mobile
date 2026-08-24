//! The recovered N70 dialogue pack.
//!
//! The eighteen conversation graphs of the Russian Nokia N70 build live as
//! DSL sources under `dialogues/n70/` beside their coverage ledger. They are
//! data, not code: this module only carries the bytes into the crate and
//! compiles them against the 395-slot legacy text registry so every `say`
//! and `choice` resolves to a registered `dialogue-line-<slot>` key.
//!
//! [`crate::ContentDatabase::import_jar`] installs the pack automatically
//! for the `FaithfulN70` profile, so every successful import carries the
//! complete original conversation set.

use crate::{ContentDatabase, ContentError, LocalizationRegistry};
use serde::Deserialize;
use std::sync::OnceLock;

/// Every recovered N70 dialogue source, in speaker-ID order
/// (`DialogueSpeaker.FIRST` through `LAST`).
pub const N70_DIALOGUE_SOURCES: [(&str, &str); 18] = [
    ("wonk", include_str!("../dialogues/n70/wonk.dlg")),
    ("fence", include_str!("../dialogues/n70/fence.dlg")),
    ("rusty", include_str!("../dialogues/n70/rusty.dlg")),
    ("galosh", include_str!("../dialogues/n70/galosh.dlg")),
    ("mole", include_str!("../dialogues/n70/mole.dlg")),
    ("parent", include_str!("../dialogues/n70/parent.dlg")),
    ("muzzle", include_str!("../dialogues/n70/muzzle.dlg")),
    ("gutalin", include_str!("../dialogues/n70/gutalin.dlg")),
    ("hose", include_str!("../dialogues/n70/hose.dlg")),
    ("belomor", include_str!("../dialogues/n70/belomor.dlg")),
    (
        "kainazovskiy",
        include_str!("../dialogues/n70/kainazovskiy.dlg"),
    ),
    ("coward", include_str!("../dialogues/n70/coward.dlg")),
    ("whistler", include_str!("../dialogues/n70/whistler.dlg")),
    (
        "manikovskiy",
        include_str!("../dialogues/n70/manikovskiy.dlg"),
    ),
    ("cap", include_str!("../dialogues/n70/cap.dlg")),
    ("kobold", include_str!("../dialogues/n70/kobold.dlg")),
    ("ghost", include_str!("../dialogues/n70/ghost.dlg")),
    ("radio", include_str!("../dialogues/n70/radio.dlg")),
];

/// The machine-checked conversion ledger beside the sources; tests validate
/// it against both the compiled graphs and the recovered tables.
pub const N70_DIALOGUE_LEDGER: &str = include_str!("../dialogues/n70/ledger.toml");

/// Accepted port additions beside the recovered pack. The recovered graphs
/// above remain the oracle inputs; production explicitly selects these IDs
/// only for their shipped campaign additions.
pub const MODERN_WHISTLER_CAMP_SOURCE: &str = include_str!("../dialogues/modern/whistler-camp.dlg");
pub const MODERN_COWARD_SOURCE: &str = include_str!("../dialogues/modern/coward-shipped.dlg");
pub const MODERN_PARENT_SOURCE: &str = include_str!("../dialogues/modern/parent-shipped.dlg");
pub const MODERN_WHISTLER_SOURCE: &str = include_str!("../dialogues/modern/whistler-shipped.dlg");
pub const MODERN_MANIKOVSKIY_SOURCE: &str =
    include_str!("../dialogues/modern/manikovskiy-shipped.dlg");

/// The camp dismissal's runtime-authored text key. It is deliberately not a
/// `dialogue-line-<slot>` key: the words come from the language tree's
/// dialogue labels, never from a recovered slot.
pub const WHISTLER_CAMP_DISMISSAL_KEY: &str = "whistler-camp-dismissal";

/// One ledger row's identity binding: the DSL dialogue, the recovered
/// `DialogueSpeaker` code its level triggers carry, and the phase a fresh
/// campaign starts it at (`resetDialoguePhases`).
#[derive(Debug, Clone, Deserialize)]
pub struct N70DialogueBinding {
    pub id: String,
    pub speaker_id: i16,
    pub initial_phase: i32,
}

#[derive(Debug, Deserialize)]
struct LedgerBindings {
    dialogues: Vec<N70DialogueBinding>,
}

/// The parsed speaker-to-dialogue bindings of the conversion ledger, in
/// ledger order. The gameplay runtime resolves level dialogue-trigger codes
/// through this table; the ledger file itself remains the reviewed source.
pub fn n70_dialogue_bindings() -> &'static [N70DialogueBinding] {
    static BINDINGS: OnceLock<Vec<N70DialogueBinding>> = OnceLock::new();
    BINDINGS.get_or_init(|| {
        let parsed: LedgerBindings =
            toml::from_str(N70_DIALOGUE_LEDGER).expect("the embedded ledger parses");
        parsed.dialogues
    })
}

/// The localization registry every N70 dialogue compiles against: the full
/// 395-slot legacy ledger mapping.
pub fn n70_localization_registry() -> LocalizationRegistry {
    let mut registry = LocalizationRegistry::default();
    crate::n70_legacy_text_map()
        .register_mapped_keys(&mut registry)
        .expect("the generated N70 ledger registers each key exactly once");
    registry
}

/// Compiles and installs the complete N70 dialogue pack plus the explicitly
/// selected modern campaign graphs.
pub fn install_n70_dialogues(database: &mut ContentDatabase) -> Result<(), ContentError> {
    let mut registry = n70_localization_registry();
    for (name, source) in N70_DIALOGUE_SOURCES {
        let id = database.install_dialogue_source(source, Some(&registry))?;
        debug_assert_eq!(id.as_str(), name, "dialogue file name matches its ID");
    }
    registry
        .register(crate::MessageSpec {
            key: crate::TextKey::new(WHISTLER_CAMP_DISMISSAL_KEY)
                .expect("the camp dismissal key is a valid text key"),
            subsystem: "dialogue".into(),
            variables: std::collections::BTreeSet::new(),
        })
        .expect("the camp dismissal key collides with no recovered key");
    let id = database.install_dialogue_source(MODERN_WHISTLER_CAMP_SOURCE, Some(&registry))?;
    debug_assert_eq!(id.as_str(), "whistler-camp");
    let id = database.install_dialogue_source(MODERN_COWARD_SOURCE, Some(&registry))?;
    debug_assert_eq!(id.as_str(), "coward-shipped");
    let id = database.install_dialogue_source(MODERN_PARENT_SOURCE, Some(&registry))?;
    debug_assert_eq!(id.as_str(), "parent-shipped");
    let id = database.install_dialogue_source(MODERN_WHISTLER_SOURCE, Some(&registry))?;
    debug_assert_eq!(id.as_str(), "whistler-shipped");
    let id = database.install_dialogue_source(MODERN_MANIKOVSKIY_SOURCE, Some(&registry))?;
    debug_assert_eq!(id.as_str(), "manikovskiy-shipped");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pack_compiles_against_the_legacy_registry() {
        let registry = n70_localization_registry();
        for (name, source) in N70_DIALOGUE_SOURCES {
            let graph = crate::compile_dialogue(source, Some(&registry))
                .unwrap_or_else(|error| panic!("dialogue {name}: {error}"));
            assert_eq!(graph.id.as_str(), name);
        }
        let graph = crate::compile_dialogue(MODERN_COWARD_SOURCE, Some(&registry))
            .expect("the shipped Coward quest compiles");
        assert_eq!(graph.id.as_str(), "coward-shipped");
        let graph = crate::compile_dialogue(MODERN_PARENT_SOURCE, Some(&registry))
            .expect("the shipped Parent quest compiles");
        assert_eq!(graph.id.as_str(), "parent-shipped");
        let graph = crate::compile_dialogue(MODERN_WHISTLER_SOURCE, Some(&registry))
            .expect("the shipped Whistler conversation compiles");
        assert_eq!(graph.id.as_str(), "whistler-shipped");
        let graph = crate::compile_dialogue(MODERN_MANIKOVSKIY_SOURCE, Some(&registry))
            .expect("the shipped Manikovskiy conversation compiles");
        assert_eq!(graph.id.as_str(), "manikovskiy-shipped");
    }
}
