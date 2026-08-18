use crate::{Diagnostic, TextKey};
use fluent_bundle::{FluentArgs, FluentBundle, FluentResource};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    fmt,
};
use unic_langid::LanguageIdentifier;

pub const N70_TEXT_SLOT_COUNT: usize = 395;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MessageSpec {
    pub key: TextKey,
    pub subsystem: String,
    pub variables: BTreeSet<String>,
}

#[derive(Debug, Clone, Default)]
pub struct LocalizationRegistry {
    messages: BTreeMap<TextKey, MessageSpec>,
}

impl LocalizationRegistry {
    pub fn register(&mut self, spec: MessageSpec) -> Result<(), LocalizationError> {
        if self.messages.contains_key(&spec.key) {
            return Err(LocalizationError::one(
                "l10n.duplicate-key",
                format!("localization key {} is registered twice", spec.key),
            ));
        }
        self.messages.insert(spec.key.clone(), spec);
        Ok(())
    }

    pub fn contains(&self, key: &TextKey) -> bool {
        self.messages.contains_key(key)
    }

    pub fn get(&self, key: &TextKey) -> Option<&MessageSpec> {
        self.messages.get(key)
    }

    pub fn iter(&self) -> impl Iterator<Item = (&TextKey, &MessageSpec)> {
        self.messages.iter()
    }

    pub fn len(&self) -> usize {
        self.messages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.messages.is_empty()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CatalogState {
    Draft,
    Release,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocaleCatalog {
    pub locale: String,
    pub state: CatalogState,
    source: String,
    messages: BTreeMap<TextKey, CatalogMessage>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CatalogMessage {
    value: String,
    variables: BTreeSet<String>,
}

impl LocaleCatalog {
    /// Parses a Fluent resource and inventories IDs and variable signatures.
    pub fn parse_ftl(
        locale: impl Into<String>,
        state: CatalogState,
        source: &str,
    ) -> Result<Self, LocalizationError> {
        let locale = locale.into();
        let _: LanguageIdentifier = locale.parse().map_err(|error| {
            LocalizationError::one("l10n.locale", format!("invalid locale {locale:?}: {error}"))
        })?;
        if let Err((_resource, errors)) = FluentResource::try_new(source.to_owned()) {
            return Err(LocalizationError {
                diagnostics: errors
                    .into_iter()
                    .map(|error| Diagnostic::new("l10n.fluent-syntax", error.to_string()))
                    .collect(),
            });
        }
        let mut messages = BTreeMap::new();
        let mut current_key: Option<TextKey> = None;
        let mut current_value = String::new();
        let mut diagnostics = Vec::new();

        let finish = |key: Option<TextKey>,
                      value: &mut String,
                      messages: &mut BTreeMap<TextKey, CatalogMessage>,
                      diagnostics: &mut Vec<Diagnostic>| {
            if let Some(key) = key {
                let variables = fluent_variables(value, diagnostics);
                if messages
                    .insert(
                        key.clone(),
                        CatalogMessage {
                            value: std::mem::take(value),
                            variables,
                        },
                    )
                    .is_some()
                {
                    diagnostics.push(Diagnostic::new(
                        "l10n.duplicate-message",
                        format!("Fluent message {key} is declared twice"),
                    ));
                }
            }
        };

        for (line_index, line) in source.lines().enumerate() {
            let trimmed = line.trim();
            if trimmed.is_empty() || trimmed.starts_with('#') {
                continue;
            }
            let is_continuation = line.starts_with(' ') || line.starts_with('\t');
            if is_continuation {
                if current_key.is_none() {
                    diagnostics.push(Diagnostic::new(
                        "l10n.orphan-continuation",
                        format!("line {} continues no Fluent message", line_index + 1),
                    ));
                } else {
                    current_value.push('\n');
                    current_value.push_str(trimmed);
                }
                continue;
            }
            let Some((raw_key, value)) = line.split_once('=') else {
                diagnostics.push(Diagnostic::new(
                    "l10n.syntax",
                    format!("line {} is not a Fluent message", line_index + 1),
                ));
                continue;
            };
            finish(
                current_key.take(),
                &mut current_value,
                &mut messages,
                &mut diagnostics,
            );
            match TextKey::new(raw_key.trim()) {
                Ok(key) => {
                    current_key = Some(key);
                    current_value.push_str(value.trim());
                }
                Err(error) => diagnostics.push(Diagnostic::new(
                    "l10n.invalid-key",
                    format!("line {}: {error}", line_index + 1),
                )),
            }
        }
        finish(
            current_key,
            &mut current_value,
            &mut messages,
            &mut diagnostics,
        );
        if diagnostics.is_empty() {
            Ok(Self {
                locale,
                state,
                source: source.to_owned(),
                messages,
            })
        } else {
            Err(LocalizationError { diagnostics })
        }
    }

    pub fn message(&self, key: &TextKey) -> Option<&str> {
        self.messages.get(key).map(|message| message.value.as_str())
    }

    /// Formats through Fluent itself, including selectors and plural rules.
    pub fn format(
        &self,
        key: &TextKey,
        arguments: &BTreeMap<String, String>,
    ) -> Result<String, LocalizationError> {
        let language: LanguageIdentifier = self.locale.parse().map_err(|error| {
            LocalizationError::one("l10n.locale", format!("invalid locale: {error}"))
        })?;
        let resource = FluentResource::try_new(self.source.clone()).map_err(|(_, errors)| {
            LocalizationError {
                diagnostics: errors
                    .into_iter()
                    .map(|error| Diagnostic::new("l10n.fluent-syntax", error.to_string()))
                    .collect(),
            }
        })?;
        let mut bundle = FluentBundle::new(vec![language]);
        bundle
            .add_resource(resource)
            .map_err(|errors| LocalizationError {
                diagnostics: errors
                    .into_iter()
                    .map(|error| Diagnostic::new("l10n.bundle", error.to_string()))
                    .collect(),
            })?;
        let message = bundle.get_message(key.as_str()).ok_or_else(|| {
            LocalizationError::one("l10n.missing", format!("message {key} is absent"))
        })?;
        let pattern = message.value().ok_or_else(|| {
            LocalizationError::one("l10n.value", format!("message {key} has no value"))
        })?;
        let mut fluent_arguments = FluentArgs::new();
        for (name, value) in arguments {
            fluent_arguments.set(name, value.as_str());
        }
        let mut errors = Vec::new();
        let rendered = bundle.format_pattern(pattern, Some(&fluent_arguments), &mut errors);
        if errors.is_empty() {
            Ok(rendered.into_owned())
        } else {
            Err(LocalizationError {
                diagnostics: errors
                    .into_iter()
                    .map(|error| Diagnostic::new("l10n.format", error.to_string()))
                    .collect(),
            })
        }
    }

    pub fn validate(&self, registry: &LocalizationRegistry) -> LocalizationReport {
        let mut missing = Vec::new();
        let mut stale = Vec::new();
        let mut incompatible = Vec::new();
        for (key, spec) in registry.iter() {
            match self.messages.get(key) {
                None => missing.push(key.clone()),
                Some(message) if message.variables != spec.variables => {
                    incompatible.push(VariableMismatch {
                        key: key.clone(),
                        expected: spec.variables.clone(),
                        actual: message.variables.clone(),
                    });
                }
                Some(_) => {}
            }
        }
        for key in self.messages.keys() {
            if !registry.contains(key) {
                stale.push(key.clone());
            }
        }
        LocalizationReport {
            locale: self.locale.clone(),
            state: self.state,
            translated: registry
                .len()
                .saturating_sub(missing.len() + incompatible.len()),
            required: registry.len(),
            missing,
            stale,
            incompatible,
        }
    }

    pub fn verify_release(
        &self,
        registry: &LocalizationRegistry,
    ) -> Result<LocalizationReport, LocalizationError> {
        let report = self.validate(registry);
        if self.state == CatalogState::Release && !report.is_complete() {
            return Err(LocalizationError {
                diagnostics: report.diagnostics(),
            });
        }
        Ok(report)
    }
}

/// Catalog collection used by the player-facing language selector.
#[derive(Debug, Clone, Default)]
pub struct LocalizationSet {
    catalogs: BTreeMap<String, LocaleCatalog>,
}

impl LocalizationSet {
    pub fn insert(&mut self, catalog: LocaleCatalog) -> Result<(), LocalizationError> {
        if self
            .catalogs
            .insert(catalog.locale.clone(), catalog)
            .is_some()
        {
            return Err(LocalizationError::one(
                "l10n.duplicate-locale",
                "locale catalog is registered twice",
            ));
        }
        Ok(())
    }

    pub fn catalog(&self, locale: &str) -> Option<&LocaleCatalog> {
        self.catalogs.get(locale)
    }

    /// The catalogs a native speaker has signed off, and that cover the whole
    /// ledger.
    ///
    /// This reports review state and nothing else. It is deliberately not the
    /// list the settings row offers: the player asked for the draft machine
    /// translations to be selectable, so `stalker_content::FONT_LOCALES` is
    /// what the row cycles and `FontLocale::reviewed` is what carries this
    /// distinction to a caller that needs it. Keeping the two apart is the
    /// point — "offered" must never quietly come to mean "reviewed".
    pub fn reviewed_locales<'a>(
        &'a self,
        registry: &'a LocalizationRegistry,
    ) -> impl Iterator<Item = &'a str> + 'a {
        self.catalogs.values().filter_map(move |catalog| {
            (catalog.state == CatalogState::Release && catalog.validate(registry).is_complete())
                .then_some(catalog.locale.as_str())
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VariableMismatch {
    pub key: TextKey,
    pub expected: BTreeSet<String>,
    pub actual: BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalizationReport {
    pub locale: String,
    pub state: CatalogState,
    pub translated: usize,
    pub required: usize,
    pub missing: Vec<TextKey>,
    pub stale: Vec<TextKey>,
    pub incompatible: Vec<VariableMismatch>,
}

impl LocalizationReport {
    pub fn is_complete(&self) -> bool {
        self.missing.is_empty() && self.stale.is_empty() && self.incompatible.is_empty()
    }

    fn diagnostics(&self) -> Vec<Diagnostic> {
        let mut diagnostics = Vec::new();
        for key in &self.missing {
            diagnostics.push(Diagnostic::new(
                "l10n.missing",
                format!("{} is missing message {key}", self.locale),
            ));
        }
        for key in &self.stale {
            diagnostics.push(Diagnostic::new(
                "l10n.stale",
                format!("{} has unknown message {key}", self.locale),
            ));
        }
        for mismatch in &self.incompatible {
            diagnostics.push(Diagnostic::new(
                "l10n.variables",
                format!(
                    "{} message {} has variables {:?}, expected {:?}",
                    self.locale, mismatch.key, mismatch.actual, mismatch.expected
                ),
            ));
        }
        diagnostics
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "kind")]
pub enum LegacyTextClass {
    Mapped { key: TextKey },
    IntentionalBlank,
    Unused { reason: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyTextEntry {
    pub slot: usize,
    pub class: LegacyTextClass,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LegacyTextMap {
    pub expected_slots: usize,
    pub entries: Vec<LegacyTextEntry>,
}

impl LegacyTextMap {
    pub fn validate(
        &self,
        actual_slots: usize,
        registry: &LocalizationRegistry,
    ) -> Result<(), LocalizationError> {
        let mut diagnostics = Vec::new();
        if actual_slots != self.expected_slots {
            diagnostics.push(Diagnostic::new(
                "l10n.legacy-count",
                format!(
                    "legacy table has {actual_slots} slots, ledger expects {}",
                    self.expected_slots
                ),
            ));
        }
        let mut seen = vec![false; self.expected_slots];
        for entry in &self.entries {
            if entry.slot >= self.expected_slots {
                diagnostics.push(Diagnostic::new(
                    "l10n.legacy-range",
                    format!("legacy slot {} is outside the ledger", entry.slot),
                ));
                continue;
            }
            if std::mem::replace(&mut seen[entry.slot], true) {
                diagnostics.push(Diagnostic::new(
                    "l10n.legacy-duplicate",
                    format!("legacy slot {} is classified twice", entry.slot),
                ));
            }
            if let LegacyTextClass::Mapped { key } = &entry.class {
                if !registry.contains(key) {
                    diagnostics.push(Diagnostic::new(
                        "l10n.legacy-key",
                        format!("legacy slot {} maps to unregistered key {key}", entry.slot),
                    ));
                }
            }
        }
        for (slot, present) in seen.into_iter().enumerate() {
            if !present {
                diagnostics.push(Diagnostic::new(
                    "l10n.legacy-missing",
                    format!("legacy slot {slot} has no classification"),
                ));
            }
        }
        if diagnostics.is_empty() {
            Ok(())
        } else {
            Err(LocalizationError { diagnostics })
        }
    }

    pub fn register_mapped_keys(
        &self,
        registry: &mut LocalizationRegistry,
    ) -> Result<(), LocalizationError> {
        for entry in &self.entries {
            if let LegacyTextClass::Mapped { key } = &entry.class {
                registry.register(MessageSpec {
                    key: key.clone(),
                    subsystem: if (78..=308).contains(&entry.slot) || entry.slot == 394 {
                        "dialogue"
                    } else {
                        "legacy-ui"
                    }
                    .to_owned(),
                    variables: BTreeSet::new(),
                })?;
            }
        }
        Ok(())
    }
}

/// The text-table slot a generated N70 ledger key names, if it names one.
///
/// The `dialogue-line-<slot>` / `legacy-text-<slot>` convention is minted by
/// [`n70_legacy_text_map`], so its inverse belongs beside it rather than being
/// re-derived by every consumer that has a key and wants the shipped glyphs.
pub fn legacy_slot(key: &TextKey) -> Option<usize> {
    key.as_str()
        .rsplit_once('-')
        .and_then(|(prefix, digits)| {
            matches!(prefix, "dialogue-line" | "legacy-text").then(|| digits.parse().ok())
        })
        .flatten()
}

/// Complete slot classification for the 395-entry N70 text table.
///
/// Dialogue slots retain numeric identity until their DSL conversion assigns
/// reviewed node-level names. The important preservation invariant is that no
/// source slot can disappear silently during that conversion.
pub fn n70_legacy_text_map() -> LegacyTextMap {
    const BLANKS: &[usize] = &[0, 18, 19, 29, 63, 314, 315, 316];
    let entries = (0..N70_TEXT_SLOT_COUNT)
        .map(|slot| LegacyTextEntry {
            slot,
            class: if BLANKS.contains(&slot) {
                LegacyTextClass::IntentionalBlank
            } else {
                let prefix = if (78..=308).contains(&slot) || slot == 394 {
                    "dialogue-line"
                } else {
                    "legacy-text"
                };
                LegacyTextClass::Mapped {
                    key: TextKey::new(format!("{prefix}-{slot}"))
                        .expect("generated N70 localization keys are valid"),
                }
            },
        })
        .collect();
    LegacyTextMap {
        expected_slots: N70_TEXT_SLOT_COUNT,
        entries,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LocalizationError {
    pub diagnostics: Vec<Diagnostic>,
}

impl LocalizationError {
    fn one(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            diagnostics: vec![Diagnostic::new(code, message)],
        }
    }
}

impl fmt::Display for LocalizationError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, diagnostic) in self.diagnostics.iter().enumerate() {
            if index != 0 {
                formatter.write_str("; ")?;
            }
            diagnostic.fmt(formatter)?;
        }
        Ok(())
    }
}

impl std::error::Error for LocalizationError {}

fn fluent_variables(value: &str, diagnostics: &mut Vec<Diagnostic>) -> BTreeSet<String> {
    let mut variables = BTreeSet::new();
    let bytes = value.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'$' {
            let start = index + 1;
            let mut end = start;
            while end < bytes.len()
                && matches!(bytes[end], b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'-')
            {
                end += 1;
            }
            if end == start {
                diagnostics.push(Diagnostic::new(
                    "l10n.variable-syntax",
                    "malformed Fluent variable reference",
                ));
                index += 1;
                continue;
            }
            variables.insert(value[start..end].to_owned());
            index = end;
        } else {
            index += 1;
        }
    }
    variables
}

/// Deterministic expansion of already-formatted text for Unicode, clipping,
/// and wrapping tests shared by native and browser frontends.
pub fn pseudo_localize(value: &str) -> String {
    let mut output = String::with_capacity(value.len() * 2 + 8);
    output.push_str("[!! ");
    for character in value.chars() {
        output.push(match character {
            'a' => 'á',
            'e' => 'ë',
            'i' => 'ï',
            'o' => 'ô',
            'u' => 'ü',
            'A' => 'Á',
            'E' => 'Ë',
            'I' => 'Ï',
            'O' => 'Ô',
            'U' => 'Ü',
            other => other,
        });
        if matches!(character.to_ascii_lowercase(), 'a' | 'e' | 'i' | 'o' | 'u') {
            output.push('~');
        }
    }
    output.push_str(" !!]");
    output
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registry() -> LocalizationRegistry {
        let mut registry = LocalizationRegistry::default();
        registry
            .register(MessageSpec {
                key: TextKey::new("greeting").unwrap(),
                subsystem: "dialogue".into(),
                variables: BTreeSet::from(["name".into()]),
            })
            .unwrap();
        registry
    }

    #[test]
    fn release_catalog_requires_complete_compatible_keys() {
        let good =
            LocaleCatalog::parse_ftl("en", CatalogState::Release, "greeting = Hello, { $name }!")
                .unwrap();
        assert!(good.verify_release(&registry()).unwrap().is_complete());
        assert_eq!(
            good.format(
                &TextKey::new("greeting").unwrap(),
                &BTreeMap::from([("name".into(), "Marked One".into())]),
            )
            .unwrap(),
            "Hello, \u{2068}Marked One\u{2069}!"
        );

        let bad =
            LocaleCatalog::parse_ftl("en", CatalogState::Release, "greeting = Hello!").unwrap();
        assert!(bad.verify_release(&registry()).is_err());
    }

    #[test]
    fn draft_catalog_may_be_incomplete_but_reports_it() {
        let draft = LocaleCatalog::parse_ftl("pl", CatalogState::Draft, "").unwrap();
        let report = draft.verify_release(&registry()).unwrap();
        assert_eq!(report.missing.len(), 1);
    }

    #[test]
    fn n70_ledger_accounts_for_every_slot() {
        let ledger = n70_legacy_text_map();
        let mut registry = LocalizationRegistry::default();
        ledger.register_mapped_keys(&mut registry).unwrap();
        ledger.validate(N70_TEXT_SLOT_COUNT, &registry).unwrap();
        assert_eq!(ledger.entries.len(), N70_TEXT_SLOT_COUNT);
        assert_eq!(registry.len(), N70_TEXT_SLOT_COUNT - 8);
    }

    #[test]
    fn the_reviewed_list_hides_drafts_and_incomplete_releases() {
        let mut catalogs = LocalizationSet::default();
        catalogs
            .insert(
                LocaleCatalog::parse_ftl(
                    "en",
                    CatalogState::Release,
                    "greeting = Hello, { $name }!",
                )
                .unwrap(),
            )
            .unwrap();
        catalogs
            .insert(LocaleCatalog::parse_ftl("pl", CatalogState::Draft, "").unwrap())
            .unwrap();
        assert_eq!(
            catalogs.reviewed_locales(&registry()).collect::<Vec<_>>(),
            ["en"]
        );
        assert!(pseudo_localize("Inventory").len() > "Inventory".len());
    }
}
