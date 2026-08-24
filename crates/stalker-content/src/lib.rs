//! Validated, platform-neutral content for the modern runtime.
//!
//! This crate owns the boundary between original JAR bytes and modern typed
//! data. It has no filesystem or browser dependency: callers provide bytes and
//! receive a [`ContentDatabase`] or structured diagnostics.

mod definitions;
mod dialogue;
mod fonts;
mod id;
mod import;
mod languages;
mod levels;
mod localization;
mod n70;

pub use definitions::{
    CombatDefinitions, DefinitionError, DefinitionSet, EnemyRow, WeaponRow, DEFINITIONS_MEMBER,
    ENEMY_ARCHETYPE_NAMES, RECOVERED_DEFINITIONS_SOURCE, SHIPPED_DEFINITIONS_SOURCE,
    WEAPON_SLOT_NAMES,
};
pub use dialogue::{
    compile_dialogue, Action, Comparison, Condition, DialogueChoice, DialogueCompileError,
    DialogueGraph, DialogueNode, DialoguePhase, Speech, Transition,
};
pub use fonts::{
    apply_text_overrides, generate_font_pack, language_characters, with_generated_font_page,
    FontDonors, FontPackError, GeneratedFontPack, ACCENT_DONOR_ARCHIVE, ACCENT_DONOR_PAGE,
};
pub use id::{DialogueId, EntityId, ItemId, LevelId, StableIdError, TextKey};
pub use import::{
    AssetKind, AssetRecord, ContentDatabase, ContentError, ContentFingerprint, ContentProfile,
    ImportError, ImportedLevel,
};
pub use languages::{
    authored_languages_dir, manifest_tag, page_member_name, parse_language, shipped_manifest,
    AuthoredLanguages, CodePages, DialogueLabels, HelpLabels, InventoryLabels, Language,
    LanguageError, LanguageFont, LanguageSet, LanguageText, SaveLabels, SettingsLabels,
    TextOverride, TextSource, LANGUAGES_DIR, LANGUAGE_MANIFEST, LANGUAGE_PACK, PAGES_DIR,
};
pub use levels::{
    compile_level_source, compile_level_sources, compile_shipped_levels, parse_level_source,
    serialize_level_source, write_level_source, LevelSource, LevelSourceEnemy, LevelSourceError,
    LevelSourceInteractive, LevelSourceLight, LevelSourceLink, LevelSourceOrientedProp,
    LevelSourceScenery, LevelSourceSection, LevelSourceTransitionPath, LevelSourceViewpoint,
    LEVEL_SOURCE_FORMAT, SHIPPED_LEVEL_SOURCES,
};
pub use localization::{
    legacy_slot, n70_legacy_text_map, pseudo_localize, CatalogState, LegacyTextClass,
    LegacyTextEntry, LegacyTextMap, LocaleCatalog, LocalizationError, LocalizationRegistry,
    LocalizationReport, LocalizationSet, MessageSpec, N70_TEXT_SLOT_COUNT,
};
pub use n70::{
    install_n70_dialogues, n70_dialogue_bindings, n70_localization_registry, N70DialogueBinding,
    MODERN_COWARD_SOURCE, MODERN_PARENT_SOURCE, MODERN_WHISTLER_CAMP_SOURCE, N70_DIALOGUE_LEDGER,
    N70_DIALOGUE_SOURCES, WHISTLER_CAMP_DISMISSAL_KEY,
};

use serde::{Deserialize, Serialize};
use std::fmt;

/// Byte span in a human-authored source file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct SourceSpan {
    pub start: usize,
    pub end: usize,
    pub line: usize,
    pub column: usize,
}

/// One source-linked validation problem.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Diagnostic {
    pub code: String,
    pub message: String,
    pub span: Option<SourceSpan>,
}

impl Diagnostic {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            span: None,
        }
    }

    pub fn at(mut self, span: SourceSpan) -> Self {
        self.span = Some(span);
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(span) = self.span {
            write!(
                formatter,
                "{} at {}:{}: {}",
                self.code, span.line, span.column, self.message
            )
        } else {
            write!(formatter, "{}: {}", self.code, self.message)
        }
    }
}
