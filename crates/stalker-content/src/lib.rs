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
mod locales;
mod localization;
mod n70;

pub use definitions::{
    DefinitionError, DefinitionSet, EnemyDefinition, ItemDefinition, LocationDefinition,
    NpcDefinition, WeaponDefinition,
};
pub use dialogue::{
    compile_dialogue, Action, Comparison, Condition, DialogueChoice, DialogueCompileError,
    DialogueGraph, DialogueNode, DialoguePhase, Speech, Transition,
};
pub use fonts::{
    font_locale, generate_font_pack, generate_font_packs, next_player_locale, FontDonors,
    FontLocale, FontPackError, GeneratedFontPack, SlotText, ACCENT_DONOR_ARCHIVE, DEFAULT_LOCALE,
    FONT_DONOR_ARCHIVES, FONT_LOCALES,
};
pub use id::{DialogueId, EntityId, ItemId, LevelId, StableIdError, TextKey};
pub use import::{
    AssetKind, AssetRecord, ContentDatabase, ContentError, ContentFingerprint, ContentProfile,
    ImportError, ImportedLevel,
};
pub use locales::{
    locale_catalog, n70_locale_catalogs, recovered_locale, LocaleSource, RecoveredLocale,
    LOCALE_SOURCES, RECOVERED_LOCALES,
};
pub use localization::{
    legacy_slot, n70_legacy_text_map, pseudo_localize, CatalogState, LegacyTextClass,
    LegacyTextEntry, LegacyTextMap, LocaleCatalog, LocalizationError, LocalizationRegistry,
    LocalizationReport, LocalizationSet, MessageSpec, N70_TEXT_SLOT_COUNT,
};
pub use n70::{
    install_n70_dialogues, n70_dialogue_bindings, n70_localization_registry, N70DialogueBinding,
    N70_DIALOGUE_LEDGER, N70_DIALOGUE_SOURCES,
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
