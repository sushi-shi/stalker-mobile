//! The languages the game offers, discovered from content rather than listed
//! in code.
//!
//! A language is a directory. `languages/<tag>/language.toml` says what the
//! language is — the code the settings row draws, where it sits in the order,
//! whose words it carries, and which recovered code page its atlas is read
//! through — and `languages/<tag>/d` is the font-and-text pack the runtime
//! loads. Nothing else decides which languages exist: the set is whatever the
//! tree holds, so adding one is a directory and removing one is a deletion,
//! and neither is an edit to a Rust literal.
//!
//! Two trees carry the same schema at two moments.
//!
//! *The authored tree* lives beside this crate ([`authored_languages_dir`]).
//! It carries the manifests and, for the languages whose words are a
//! translation, the Fluent catalog those words live in. It is the exporter's
//! input.
//!
//! *The shipped tree* is the one the player's copy holds: the same manifests,
//! minus the build-only catalog reference, each beside the `d` pack the
//! exporter built for it. It is the runtime's input, discovered straight off
//! the imported member names.
//!
//! What survives the move is provenance. A recovered language carries the
//! original build's own words and names the archive they were read from; a
//! translated one names the review state of the catalog it was formatted
//! from. Both are fields, so a caller asking "is this the original's text or
//! a machine translation?" reads the answer out of the content instead of
//! matching on a tag.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use stalker_formats::text::{CodePage, CODE_PAGE_FILE};

use crate::localization::{CatalogState, LocaleCatalog, LocalizationError, LocalizationSet};

/// The directory name a language tree lives under, in both trees.
pub const LANGUAGES_DIR: &str = "languages";
/// The manifest file inside one language's directory.
pub const LANGUAGE_MANIFEST: &str = "language.toml";
/// The data pack inside one language's directory.
pub const LANGUAGE_PACK: &str = "d";
/// The directory the reading tables live under, in both trees.
pub const PAGES_DIR: &str = "pages";

/// Where a language's words come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TextSource {
    /// The original build's own words, read out of that build's text table.
    /// The shipped pack uses that `d` as its base; any modern corrections are
    /// enumerated by [`LanguageText::overrides`].
    Recovered,
    /// A translation of the baseline, formatted out of a Fluent catalog into
    /// a font resource cut for it. The shipped pack is generated.
    Translated,
}

/// Whose words this language carries, and how far they have been reviewed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LanguageText {
    pub source: TextSource,
    /// The recovered archive the words were read from. Required when the
    /// source is [`TextSource::Recovered`]; absent otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub archive: Option<String>,
    /// The Fluent catalog file, relative to the language's directory.
    ///
    /// Build-time only: the runtime loads a finished `d` pack and never a
    /// catalog, so the shipped manifest omits this. A recovered language may
    /// still name one — the reviewed reading of its own recovered table,
    /// which is what the re-encode gate holds it to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub catalog: Option<String>,
    /// The review state of that catalog. A recovered language is reviewed by
    /// provenance and this says nothing about it.
    #[serde(default = "draft_state")]
    pub state: CatalogState,
    /// Authored corrections applied to legacy text slots when the deployable
    /// language pack is built. The recovered archive remains the provenance
    /// base; changed slots stay explicit here instead of becoming locale
    /// branches in presentation code.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<TextOverride>,
}

/// One explicit correction to a recovered legacy text slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextOverride {
    pub slot: usize,
    pub value: String,
}

fn draft_state() -> CatalogState {
    CatalogState::Draft
}

/// The recovered atlas this language's face is cut from, and the reading
/// table it is read through.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LanguageFont {
    /// The recovered archive whose `d` pack supplies the cells, the metrics
    /// and the palettes.
    pub archive: String,
    /// The name of the reading table in the tree's `pages/` directory. Two
    /// languages may name the same table, and often do: the Russian build's
    /// atlas is read as Cyrillic for the Cyrillic languages and as Latin for
    /// the Latin ones, because the two builds ship identical pixels.
    pub page_name: String,
    /// That table, resolved. A cut face keeps the basic run whole and in its
    /// recovered order, so this table still spells anything in that run
    /// whichever way the face was made.
    pub page: CodePage,
}

/// One language the game offers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Language {
    /// BCP-47 tag; the directory name.
    pub tag: String,
    /// The localized labels for every settings row, kept together so modern
    /// fullscreen/language rows cannot drift away from sound and vibration.
    pub settings: SettingsLabels,
    /// Localized descriptions for the modern keyboard help page. The key
    /// bindings themselves belong to the shared Help binding table; these are
    /// only the words drawn beside them.
    pub help: HelpLabels,
    /// Localized labels for the modern single-slot save rows added to the
    /// in-game pause menu.
    pub saves: SaveLabels,
    /// Localized action labels added to the recovered inventory chrome.
    pub inventory: InventoryLabels,
    /// Localized in-world HUD copy added by the modern port.
    pub hud: HudLabels,
    /// Localized dialogue copy added by the modern port without occupying or
    /// rewriting one of the recovered 395 legacy text slots.
    pub dialogue: DialogueLabels,
    /// The two-letter code the settings row draws.
    ///
    /// Deliberately lowercase ASCII: the row is painted in whichever face is
    /// loaded, the basic page is the only span every face shares, and every
    /// recovered atlas draws its lowercase run as small capitals — an
    /// uppercase code stands a head taller than every other row on screen.
    pub code: String,
    /// Where this language sits in the order the selector cycles. Ties break
    /// on the tag, so the order is total whatever the tree holds.
    pub order: i64,
    /// Whether a fresh profile opens in this language.
    pub default: bool,
    /// Whether this is the content baseline — the build the shipped tree is
    /// made from, whose pack is the archive's own `d`.
    pub baseline: bool,
    /// The member name of this language's pack, defaulting to
    /// `languages/<tag>/d`. The baseline names the archive's own `d` instead
    /// of shipping a second copy of it.
    pub pack: String,
    pub text: LanguageText,
    pub font: LanguageFont,
}

/// The settings-row labels, in semantic rather than screen order.
///
/// Recovered languages copy `sound` and `vibration` exactly from legacy text
/// slots 42 and 43. `language` is new because a 2007 build offered only one
/// language, but it is authored and consumed through the same object as its
/// neighbours.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettingsLabels {
    pub sound: String,
    pub vibration: String,
    pub aim_assist: String,
    /// The row that opens the gameplay subwindow.
    pub gameplay: String,
    /// Pulling the trigger on an empty magazine reloads it.
    pub auto_reload: String,
    /// The recovered camera kick after a shot.
    pub recoil: String,
    /// A cleared room's items enter the inventory instead of waiting on the
    /// searchable body.
    pub auto_pickup: String,
    pub fullscreen: String,
    pub language: String,
}

impl SettingsLabels {
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        [
            &self.sound,
            &self.vibration,
            &self.aim_assist,
            &self.gameplay,
            &self.auto_reload,
            &self.recoil,
            &self.auto_pickup,
            &self.fullscreen,
            &self.language,
        ]
        .into_iter()
        .map(String::as_str)
    }
}

/// The descriptions beside each group of keyboard bindings on Help.
///
/// Keeping semantic descriptions here lets every language use the same
/// renderer and the same binding table. No locale carries a pre-wrapped copy
/// of the page, so line breaks cannot drift when a binding is added.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HelpLabels {
    pub aim: String,
    pub fire: String,
    pub menu: String,
    pub action: String,
    pub reload: String,
    pub first_aid: String,
    pub return_through_door: String,
    pub pause: String,
    /// The host fullscreen toggle (`F` / `F11` on PC).
    pub fullscreen: String,
    /// Opening the PDA's map (`Z` on PC), once the PDA is carried.
    pub pda_map: String,
    /// The Enfield's telescopic sight toggle (`C` on PC).
    pub zoom: String,
}

/// The symmetrical actions for the game's one save slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SaveLabels {
    pub save_game: String,
    pub load_game: String,
    pub upload_save: String,
    pub download_save: String,
    pub discard_progress_warning: String,
    pub overwrite_save_warning: String,
}

/// Inventory, exchange, and character-screen labels whose recovered chrome
/// is either a caption sprite or an untranslated legacy slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InventoryLabels {
    pub equipment: String,
    pub info: String,
    pub search: String,
    pub trade: String,
    pub character: String,
    pub parameters: String,
    pub weight: String,
    pub price: String,
    pub use_item: String,
}

impl InventoryLabels {
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        [
            &self.equipment,
            &self.info,
            &self.search,
            &self.trade,
            &self.character,
            &self.parameters,
            &self.weight,
            &self.price,
            &self.use_item,
        ]
        .into_iter()
        .map(String::as_str)
    }
}

/// Modern in-world HUD copy the recovered 395-slot table has no entry for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HudLabels {
    /// The title drawn across the frozen world while the game is paused.
    /// The recovered build showed nothing at all; a paused screen that looks
    /// identical to a hung one is the defect this closes.
    pub paused: String,
    /// The title of the PDA map screen. The device is a modern addition, so
    /// it has no recovered text slot to draw from.
    pub pda: String,
}

impl HudLabels {
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        [&self.paused, &self.pda].into_iter().map(String::as_str)
    }
}

/// Modern dialogue copy that supplements, but never mutates, recovered slots.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DialogueLabels {
    /// Continued inline after Whistler's recovered successful-rescue reply.
    pub whistler_key_hint: String,
    /// The rescued Whistler's one-line camp dismissal at the l1s0 fire, the
    /// whole of the modern `whistler-camp` dialogue.
    pub whistler_camp_dismissal: String,
}

impl DialogueLabels {
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        [&self.whistler_key_hint, &self.whistler_camp_dismissal]
            .into_iter()
            .map(String::as_str)
    }
}

impl SaveLabels {
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        [
            &self.save_game,
            &self.load_game,
            &self.upload_save,
            &self.download_save,
            &self.discard_progress_warning,
            &self.overwrite_save_warning,
        ]
        .into_iter()
        .map(String::as_str)
    }
}

impl HelpLabels {
    pub fn iter(&self) -> impl Iterator<Item = &str> {
        [
            &self.aim,
            &self.fire,
            &self.menu,
            &self.action,
            &self.reload,
            &self.first_aid,
            &self.return_through_door,
            &self.pause,
            &self.fullscreen,
            &self.pda_map,
            &self.zoom,
        ]
        .into_iter()
        .map(String::as_str)
    }
}

impl Language {
    /// Whether this language's words are the original build's own.
    pub fn is_recovered(&self) -> bool {
        self.text.source == TextSource::Recovered
    }

    /// Whether the shipped pack has to be cut rather than carried.
    pub fn is_generated(&self) -> bool {
        self.text.source == TextSource::Translated
    }

    /// Whether a native speaker has signed this language's words off.
    ///
    /// Offered and reviewed are separate facts and must not collapse into
    /// one: every language in the tree is offered, and a draft translation is
    /// offered while still being a draft. A recovered language ships the
    /// original build's own words rather than a translation of them, so it is
    /// reviewed by provenance.
    pub fn reviewed(&self) -> bool {
        self.is_recovered() || self.text.state == CatalogState::Release
    }

    /// The recovered archive this language's shipped pixels came from.
    pub fn source_archive(&self) -> &str {
        &self.font.archive
    }

    /// The archive whose recovered text table this language's slots come
    /// from, when they come from one.
    pub fn text_archive(&self) -> Option<&str> {
        self.text.archive.as_deref()
    }

    /// The manifest member name of this language in a shipped tree.
    pub fn manifest_member(&self) -> String {
        format!("{LANGUAGES_DIR}/{}/{LANGUAGE_MANIFEST}", self.tag)
    }

    /// The pack member name a language with this tag defaults to.
    pub fn default_pack(tag: &str) -> String {
        format!("{LANGUAGES_DIR}/{tag}/{LANGUAGE_PACK}")
    }
}

// ---------------------------------------------------------------------------
// The manifest file
// ---------------------------------------------------------------------------

#[derive(Debug, Serialize, Deserialize)]
struct LanguageFile {
    code: String,
    order: i64,
    #[serde(default, skip_serializing_if = "is_false")]
    default: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    baseline: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pack: Option<String>,
    settings: SettingsLabels,
    help: HelpLabels,
    saves: SaveLabels,
    inventory: InventoryLabels,
    hud: HudLabels,
    dialogue: DialogueLabels,
    text: LanguageText,
    font: FontFile,
}

#[derive(Debug, Serialize, Deserialize)]
struct FontFile {
    archive: String,
    page: String,
}

fn is_false(value: &bool) -> bool {
    !*value
}

/// Parses one language manifest. `tag` is the directory it was found in, so
/// the file never has to restate its own name; `pages` are the reading tables
/// the same tree ships, which is where the manifest's `font.page` resolves.
pub fn parse_language(
    tag: &str,
    source: &str,
    pages: &CodePages,
) -> Result<Language, LanguageError> {
    let file: LanguageFile =
        toml::from_str(source).map_err(|error| LanguageError::Manifest(tag.to_owned(), error))?;
    let page = pages.get(&file.font.page).cloned().ok_or_else(|| {
        LanguageError::UnknownPage(tag.to_owned(), file.font.page.clone(), pages.names())
    })?;
    if file.text.source == TextSource::Recovered && file.text.archive.is_none() {
        return Err(LanguageError::MissingArchive(tag.to_owned()));
    }
    if file.text.source == TextSource::Translated && file.text.archive.is_some() {
        return Err(LanguageError::TranslatedArchive(tag.to_owned()));
    }
    if file.code.len() != 2 || !file.code.is_ascii() || file.code != file.code.to_ascii_lowercase()
    {
        return Err(LanguageError::Code(tag.to_owned(), file.code));
    }
    if let Some(label) = file
        .settings
        .iter()
        .find(|label| label.trim().is_empty() || label.trim() != *label)
    {
        return Err(LanguageError::SettingsLabel(
            tag.to_owned(),
            label.to_owned(),
        ));
    }
    if let Some(label) = file
        .help
        .iter()
        .find(|label| label.trim().is_empty() || label.trim() != *label)
    {
        return Err(LanguageError::HelpLabel(tag.to_owned(), label.to_owned()));
    }
    if let Some(label) = file
        .saves
        .iter()
        .find(|label| label.trim().is_empty() || label.trim() != *label)
    {
        return Err(LanguageError::SaveLabel(tag.to_owned(), label.to_owned()));
    }
    if let Some(label) = file
        .inventory
        .iter()
        .find(|label| label.trim().is_empty() || label.trim() != *label)
    {
        return Err(LanguageError::InventoryLabel(
            tag.to_owned(),
            label.to_owned(),
        ));
    }
    if let Some(label) = file
        .dialogue
        .iter()
        .find(|label| label.trim().is_empty() || label.trim() != *label)
    {
        return Err(LanguageError::DialogueLabel(
            tag.to_owned(),
            label.to_owned(),
        ));
    }
    if let Some(correction) = file.text.overrides.iter().find(|correction| {
        correction.slot >= crate::N70_TEXT_SLOT_COUNT
            || correction.value.trim().is_empty()
            || correction.value.trim() != correction.value
    }) {
        return Err(LanguageError::TextOverride(
            tag.to_owned(),
            correction.slot,
            correction.value.clone(),
        ));
    }
    Ok(Language {
        tag: tag.to_owned(),
        settings: file.settings,
        help: file.help,
        saves: file.saves,
        inventory: file.inventory,
        hud: file.hud,
        dialogue: file.dialogue,
        code: file.code,
        order: file.order,
        default: file.default,
        baseline: file.baseline,
        pack: file.pack.unwrap_or_else(|| Language::default_pack(tag)),
        text: file.text,
        font: LanguageFont {
            archive: file.font.archive,
            page_name: file.font.page,
            page,
        },
    })
}

/// Writes one language's manifest as a shipped tree carries it: the same
/// schema, without the build-only catalog reference.
pub fn shipped_manifest(language: &Language) -> String {
    let file = LanguageFile {
        code: language.code.clone(),
        order: language.order,
        default: language.default,
        baseline: language.baseline,
        pack: (language.pack != Language::default_pack(&language.tag))
            .then(|| language.pack.clone()),
        settings: language.settings.clone(),
        help: language.help.clone(),
        saves: language.saves.clone(),
        inventory: language.inventory.clone(),
        hud: language.hud.clone(),
        dialogue: language.dialogue.clone(),
        text: LanguageText {
            catalog: None,
            ..language.text.clone()
        },
        font: FontFile {
            archive: language.font.archive.clone(),
            page: language.font.page_name.clone(),
        },
    };
    toml::to_string_pretty(&file).expect("a language manifest serializes")
}

// ---------------------------------------------------------------------------
// The reading tables
// ---------------------------------------------------------------------------

/// The reading tables a tree ships, by the directory name each lives under.
///
/// Which tables exist is a directory listing at both ends: the exporter reads
/// the ones `stalker-formats` recovered and copies them into the shipped tree,
/// and the runtime reads that tree back. Neither end has a list of them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct CodePages {
    pages: BTreeMap<String, CodePage>,
}

impl CodePages {
    pub fn get(&self, name: &str) -> Option<&CodePage> {
        self.pages.get(name)
    }

    pub fn names(&self) -> Vec<String> {
        self.pages.keys().cloned().collect()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &CodePage)> {
        self.pages.iter().map(|(name, page)| (name.as_str(), page))
    }

    pub fn is_empty(&self) -> bool {
        self.pages.is_empty()
    }

    pub fn insert(&mut self, name: String, page: CodePage) {
        self.pages.insert(name, page);
    }

    /// Reads every table in a directory of `<name>/page` files.
    pub fn read(directory: &Path) -> Result<Self, LanguageError> {
        let entries = std::fs::read_dir(directory)
            .map_err(|error| LanguageError::Directory(directory.to_owned(), error.to_string()))?;
        let mut pages = BTreeMap::new();
        for entry in entries {
            let entry = entry.map_err(|error| {
                LanguageError::Directory(directory.to_owned(), error.to_string())
            })?;
            let file = entry.path().join(CODE_PAGE_FILE);
            if !file.is_file() {
                continue;
            }
            let source = std::fs::read_to_string(&file)
                .map_err(|error| LanguageError::Read(file.clone(), error.to_string()))?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let page = CodePage::parse(&source)
                .map_err(|error| LanguageError::Page(name.clone(), error.to_string()))?;
            pages.insert(name, page);
        }
        Ok(Self { pages })
    }

    /// The tables the recovered corpus supplies, as `stalker-formats` ships
    /// them. This is the exporter's input.
    pub fn recovered() -> Result<Self, LanguageError> {
        Self::read(&stalker_formats::text::recovered_pages_dir())
    }

    /// Discovers the tables a member map holds: every `pages/<name>/page`.
    pub fn discover<'a>(
        names: impl Iterator<Item = &'a str>,
        member: &dyn Fn(&str) -> Option<Vec<u8>>,
    ) -> Result<Self, LanguageError> {
        let mut pages = BTreeMap::new();
        for full in names {
            let Some(name) = page_member_name(full) else {
                continue;
            };
            let bytes = member(full).ok_or_else(|| LanguageError::Missing(full.to_owned()))?;
            let source =
                String::from_utf8(bytes).map_err(|_| LanguageError::NotUtf8(full.to_owned()))?;
            let page = CodePage::parse(&source)
                .map_err(|error| LanguageError::Page(name.to_owned(), error.to_string()))?;
            pages.insert(name.to_owned(), page);
        }
        Ok(Self { pages })
    }

    /// The member name one table ships under.
    pub fn member(name: &str) -> String {
        format!("{PAGES_DIR}/{name}/{CODE_PAGE_FILE}")
    }
}

/// The table name a `pages/<name>/page` member belongs to.
pub fn page_member_name(member: &str) -> Option<&str> {
    let rest = member.strip_prefix(PAGES_DIR)?.strip_prefix('/')?;
    let (name, file) = rest.split_once('/')?;
    (file == CODE_PAGE_FILE && !name.is_empty() && !name.contains('/')).then_some(name)
}

// ---------------------------------------------------------------------------
// The set
// ---------------------------------------------------------------------------

/// Every language a tree holds, in the order the selector cycles them.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct LanguageSet {
    languages: Vec<Language>,
}

impl LanguageSet {
    /// Builds a set out of already-parsed languages, sorting and validating
    /// them. An empty tree is a valid empty set: content without languages is
    /// a research archive, not a defect.
    pub fn new(mut languages: Vec<Language>) -> Result<Self, LanguageError> {
        languages.sort_by(|left, right| {
            left.order
                .cmp(&right.order)
                .then_with(|| left.tag.cmp(&right.tag))
        });
        let mut seen = BTreeSet::new();
        for language in &languages {
            if !seen.insert(language.tag.clone()) {
                return Err(LanguageError::DuplicateTag(language.tag.clone()));
            }
        }
        let defaults: Vec<&str> = languages
            .iter()
            .filter(|language| language.default)
            .map(|language| language.tag.as_str())
            .collect();
        if defaults.len() > 1 {
            return Err(LanguageError::Ambiguous(
                "default",
                defaults.iter().map(|tag| (*tag).to_owned()).collect(),
            ));
        }
        let baselines: Vec<&str> = languages
            .iter()
            .filter(|language| language.baseline)
            .map(|language| language.tag.as_str())
            .collect();
        if baselines.len() > 1 {
            return Err(LanguageError::Ambiguous(
                "baseline",
                baselines.iter().map(|tag| (*tag).to_owned()).collect(),
            ));
        }
        Ok(Self { languages })
    }

    /// Discovers the languages a member map holds: every
    /// `languages/<tag>/language.toml` in it, parsed.
    ///
    /// `member` resolves an exact member name; `names` is what the content
    /// actually carries. Content with no such members yields an empty set
    /// rather than an error — that is a raw research archive, which has one
    /// language and no way to say which.
    pub fn discover<'a>(
        names: impl Iterator<Item = &'a str> + Clone,
        member: &dyn Fn(&str) -> Option<Vec<u8>>,
    ) -> Result<Self, LanguageError> {
        let pages = CodePages::discover(names.clone(), member)?;
        let mut languages = Vec::new();
        for name in names {
            let Some(tag) = manifest_tag(name) else {
                continue;
            };
            let bytes = member(name).ok_or_else(|| LanguageError::Missing(name.to_owned()))?;
            let source =
                String::from_utf8(bytes).map_err(|_| LanguageError::NotUtf8(name.to_owned()))?;
            languages.push(parse_language(tag, &source, &pages)?);
        }
        Self::new(languages)
    }

    pub fn len(&self) -> usize {
        self.languages.len()
    }

    pub fn is_empty(&self) -> bool {
        self.languages.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &Language> {
        self.languages.iter()
    }

    /// The language with this tag.
    pub fn get(&self, tag: &str) -> Option<&Language> {
        self.languages.iter().find(|language| language.tag == tag)
    }

    /// The language whose pack ships under this member name.
    pub fn by_pack(&self, member: &str) -> Option<&Language> {
        self.languages
            .iter()
            .find(|language| language.pack == member)
    }

    /// The language the selector moves to after `tag`, wrapping round. The
    /// row cycles rather than opening a list, exactly as the recovered rows
    /// toggle. A tag the tree does not hold lands on the first entry.
    pub fn next_after(&self, tag: &str) -> Option<&Language> {
        if self.languages.is_empty() {
            return None;
        }
        let index = self
            .languages
            .iter()
            .position(|language| language.tag == tag)
            .map_or(0, |index| (index + 1) % self.languages.len());
        self.languages.get(index)
    }

    /// The content baseline: the build the tree was made from.
    pub fn baseline(&self) -> Option<&Language> {
        self.languages.iter().find(|language| language.baseline)
    }

    /// The language a fresh profile opens in.
    ///
    /// The tree names it. A tree that names none falls back to the baseline
    /// and then to the first entry, so removing the default language leaves a
    /// playable tree rather than a panic.
    pub fn default_language(&self) -> Option<&Language> {
        self.languages
            .iter()
            .find(|language| language.default)
            .or_else(|| self.baseline())
            .or(self.languages.first())
    }

    /// Every archive the tree reads pixels or words out of.
    pub fn archives(&self) -> BTreeSet<String> {
        self.languages
            .iter()
            .flat_map(|language| {
                std::iter::once(language.font.archive.clone()).chain(language.text.archive.clone())
            })
            .collect()
    }

    /// The tags in cycle order.
    pub fn tags(&self) -> Vec<String> {
        self.languages
            .iter()
            .map(|language| language.tag.clone())
            .collect()
    }
}

/// The tag of the language a manifest member belongs to.
pub fn manifest_tag(member: &str) -> Option<&str> {
    let rest = member.strip_prefix(LANGUAGES_DIR)?.strip_prefix('/')?;
    let (tag, file) = rest.split_once('/')?;
    (file == LANGUAGE_MANIFEST && !tag.is_empty() && !tag.contains('/')).then_some(tag)
}

// ---------------------------------------------------------------------------
// The authored tree
// ---------------------------------------------------------------------------

/// The authored language tree that ships with this crate: the manifests and
/// the Fluent catalogs the exporter reads.
pub fn authored_languages_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(LANGUAGES_DIR)
}

/// The authored tree: every language's manifest, with the catalog source of
/// the ones that name a catalog.
#[derive(Debug, Clone, Default)]
pub struct AuthoredLanguages {
    set: LanguageSet,
    catalogs: BTreeMap<String, String>,
    pages: CodePages,
}

impl AuthoredLanguages {
    /// Reads a language tree off disk. Every directory holding a
    /// `language.toml` is a language; anything else in the tree is ignored.
    pub fn read(directory: &Path, pages: &CodePages) -> Result<Self, LanguageError> {
        let entries = std::fs::read_dir(directory)
            .map_err(|error| LanguageError::Directory(directory.to_owned(), error.to_string()))?;
        let mut languages = Vec::new();
        let mut catalogs = BTreeMap::new();
        for entry in entries {
            let entry = entry.map_err(|error| {
                LanguageError::Directory(directory.to_owned(), error.to_string())
            })?;
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let manifest = path.join(LANGUAGE_MANIFEST);
            if !manifest.is_file() {
                continue;
            }
            let tag = entry.file_name().to_string_lossy().into_owned();
            let source = std::fs::read_to_string(&manifest)
                .map_err(|error| LanguageError::Read(manifest.clone(), error.to_string()))?;
            let language = parse_language(&tag, &source, pages)?;
            // A catalog is where a translation's words are, so an authored
            // tree has to have one; the shipped tree does not, because by
            // then the words are inside a finished pack.
            if language.is_generated() && language.text.catalog.is_none() {
                return Err(LanguageError::MissingCatalog(tag));
            }
            if let Some(catalog) = &language.text.catalog {
                let catalog_path = path.join(catalog);
                let text = std::fs::read_to_string(&catalog_path)
                    .map_err(|error| LanguageError::Read(catalog_path, error.to_string()))?;
                catalogs.insert(tag.clone(), text);
            }
            languages.push(language);
        }
        Ok(Self {
            set: LanguageSet::new(languages)?,
            catalogs,
            pages: pages.clone(),
        })
    }

    /// The authored tree that ships with this crate, over the reading tables
    /// the recovered corpus supplied.
    pub fn shipped() -> Result<Self, LanguageError> {
        Self::read(&authored_languages_dir(), &CodePages::recovered()?)
    }

    /// The reading tables this tree resolves against.
    pub fn pages(&self) -> &CodePages {
        &self.pages
    }

    pub fn set(&self) -> &LanguageSet {
        &self.set
    }

    pub fn iter(&self) -> impl Iterator<Item = &Language> {
        self.set.iter()
    }

    pub fn get(&self, tag: &str) -> Option<&Language> {
        self.set.get(tag)
    }

    /// The Fluent source of one language's catalog, if it names one.
    pub fn catalog_source(&self, tag: &str) -> Option<&str> {
        self.catalogs.get(tag).map(String::as_str)
    }

    /// One language's parsed catalog.
    pub fn catalog(&self, tag: &str) -> Result<Option<LocaleCatalog>, LocalizationError> {
        let Some(language) = self.set.get(tag) else {
            return Ok(None);
        };
        let Some(source) = self.catalog_source(tag) else {
            return Ok(None);
        };
        LocaleCatalog::parse_ftl(tag, language.text.state, source).map(Some)
    }

    /// Every catalog the tree holds, as one selectable set.
    pub fn catalogs(&self) -> Result<LocalizationSet, LocalizationError> {
        let mut set = LocalizationSet::default();
        for language in self.set.iter() {
            if let Some(catalog) = self.catalog(&language.tag)? {
                set.insert(catalog)?;
            }
        }
        Ok(set)
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum LanguageError {
    Directory(PathBuf, String),
    Read(PathBuf, String),
    Manifest(String, toml::de::Error),
    UnknownPage(String, String, Vec<String>),
    MissingArchive(String),
    TranslatedArchive(String),
    MissingCatalog(String),
    SettingsLabel(String, String),
    HelpLabel(String, String),
    SaveLabel(String, String),
    InventoryLabel(String, String),
    DialogueLabel(String, String),
    TextOverride(String, usize, String),
    Code(String, String),
    DuplicateTag(String),
    Ambiguous(&'static str, Vec<String>),
    Missing(String),
    NotUtf8(String),
    Page(String, String),
}

impl fmt::Display for LanguageError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Directory(path, error) => {
                write!(formatter, "cannot read {}: {error}", path.display())
            }
            Self::Read(path, error) => write!(formatter, "cannot read {}: {error}", path.display()),
            Self::Manifest(tag, error) => write!(formatter, "{tag}: {error}"),
            Self::UnknownPage(tag, page, known) => write!(
                formatter,
                "{tag}: the tree has no reading table called {page:?}; it has {}",
                known.join(", ")
            ),
            Self::MissingArchive(tag) => write!(
                formatter,
                "{tag}: recovered words need the archive they were read from"
            ),
            Self::TranslatedArchive(tag) => write!(
                formatter,
                "{tag}: translated words come from a catalog, not from an archive's text table"
            ),
            Self::MissingCatalog(tag) => {
                write!(formatter, "{tag}: translated words need a catalog")
            }
            Self::SettingsLabel(tag, label) => write!(
                formatter,
                "{tag}: the settings-row label {label:?} must be nonempty with no edge whitespace"
            ),
            Self::HelpLabel(tag, label) => write!(
                formatter,
                "{tag}: the Help description {label:?} must be nonempty with no edge whitespace"
            ),
            Self::SaveLabel(tag, label) => write!(
                formatter,
                "{tag}: the save-row label {label:?} must be nonempty with no edge whitespace"
            ),
            Self::InventoryLabel(tag, label) => write!(
                formatter,
                "{tag}: the inventory-action label {label:?} must be nonempty with no edge whitespace"
            ),
            Self::DialogueLabel(tag, label) => write!(
                formatter,
                "{tag}: the modern dialogue line {label:?} must be nonempty with no edge whitespace"
            ),
            Self::TextOverride(tag, slot, text) => write!(
                formatter,
                "{tag}: text override {slot}={text:?} must name an existing slot and be nonempty with no edge whitespace"
            ),
            Self::Code(tag, code) => write!(
                formatter,
                "{tag}: the row code {code:?} must be two lowercase ASCII letters"
            ),
            Self::DuplicateTag(tag) => write!(formatter, "{tag} appears twice in the tree"),
            Self::Ambiguous(field, tags) => write!(
                formatter,
                "{} languages claim to be the {field}: {}",
                tags.len(),
                tags.join(", ")
            ),
            Self::Missing(member) => write!(formatter, "member {member} is absent"),
            Self::NotUtf8(member) => write!(formatter, "member {member} is not UTF-8"),
            Self::Page(name, error) => write!(formatter, "the {name} reading table: {error}"),
        }
    }
}

impl std::error::Error for LanguageError {}

#[cfg(test)]
mod tests {
    use super::*;

    const RECOVERED: &str = r#"
code = "xx"
order = 10
baseline = true
pack = "d"

[settings]
sound = "sounds xx"
vibration = "vibra xx"
aim_assist = "aim assist xx"
gameplay = "gameplay xx"
auto_reload = "auto reload xx"
recoil = "recoil xx"
auto_pickup = "auto pickup xx"
fullscreen = "fullscreen xx"
language = "language xx"

[help]
aim = "aim xx"
fire = "fire xx"
menu = "menu xx"
action = "action xx"
reload = "reload xx"
first_aid = "first aid xx"
return_through_door = "return xx"
pause = "pause xx"
fullscreen = "fullscreen xx"
pda_map = "pda map xx"
zoom = "zoom xx"

[saves]
save_game = "save game xx"
load_game = "load game xx"
upload_save = "upload save xx"
download_save = "download save xx"
discard_progress_warning = "unsaved progress xx"
overwrite_save_warning = "overwrite save xx"

[inventory]
equipment = "equipment xx"
info = "info xx"
search = "search xx"
trade = "trade xx"
character = "character xx"
parameters = "parameters xx"
weight = "weight xx"
price = "price xx"
use_item = "use xx"

[hud]
paused = "pause xx"
pda = "pda xx"

[dialogue]
whistler_key_hint = "thanks xx"
whistler_camp_dismissal = "leave xx"

[text]
source = "recovered"
archive = "some.jar"

[font]
archive = "some.jar"
page = "one"
"#;

    const TRANSLATED: &str = r#"
code = "yy"
order = 20
default = true

[settings]
sound = "sounds yy"
vibration = "vibra yy"
aim_assist = "aim assist yy"
gameplay = "gameplay yy"
auto_reload = "auto reload yy"
recoil = "recoil yy"
auto_pickup = "auto pickup yy"
fullscreen = "fullscreen yy"
language = "language yy"

[help]
aim = "aim yy"
fire = "fire yy"
menu = "menu yy"
action = "action yy"
reload = "reload yy"
first_aid = "first aid yy"
return_through_door = "return yy"
pause = "pause yy"
fullscreen = "fullscreen yy"
pda_map = "pda map yy"
zoom = "zoom yy"

[saves]
save_game = "save game yy"
load_game = "load game yy"
upload_save = "upload save yy"
download_save = "download save yy"
discard_progress_warning = "unsaved progress yy"
overwrite_save_warning = "overwrite save yy"

[inventory]
equipment = "equipment yy"
info = "info yy"
search = "search yy"
trade = "trade yy"
character = "character yy"
parameters = "parameters yy"
weight = "weight yy"
price = "price yy"
use_item = "use yy"

[hud]
paused = "pause yy"
pda = "pda yy"

[dialogue]
whistler_key_hint = "thanks yy"
whistler_camp_dismissal = "leave yy"

[text]
source = "translated"
catalog = "yy.ftl"
state = "draft"

[font]
archive = "some.jar"
page = "two"
"#;

    /// Two tables that are nothing but tables: the manifest resolves against
    /// whatever the tree holds, so a fixture needs no recovered atlas.
    fn pages() -> CodePages {
        let mut pages = CodePages::default();
        pages.insert("one".to_owned(), CodePage::parse("0\tA\n1\tB\n").unwrap());
        pages.insert("two".to_owned(), CodePage::parse("0\tB\n1\tA\n").unwrap());
        pages
    }

    fn language(tag: &str, source: &str) -> Language {
        parse_language(tag, source, &pages()).unwrap()
    }

    #[test]
    fn a_manifest_carries_provenance_and_defaults_its_pack() {
        let recovered = language("xx", RECOVERED);
        assert!(recovered.is_recovered());
        assert!(recovered.reviewed(), "the build's own words are the words");
        assert_eq!(
            recovered.pack, "d",
            "the baseline names the archive's own d"
        );
        assert_eq!(recovered.text_archive(), Some("some.jar"));
        assert_eq!(recovered.font.page_name, "one");
        assert_eq!(recovered.font.page.character(0), Some('A'));

        let translated = language("yy", TRANSLATED);
        assert!(translated.is_generated());
        assert!(
            !translated.reviewed(),
            "a draft is a draft even when offered"
        );
        assert_eq!(translated.pack, "languages/yy/d");
    }

    #[test]
    fn the_set_orders_by_the_declared_order_and_cycles() {
        let set =
            LanguageSet::new(vec![language("yy", TRANSLATED), language("xx", RECOVERED)]).unwrap();
        assert_eq!(set.tags(), ["xx", "yy"]);
        assert_eq!(set.next_after("xx").unwrap().tag, "yy");
        assert_eq!(set.next_after("yy").unwrap().tag, "xx");
        assert_eq!(
            set.next_after("nothing").unwrap().tag,
            "xx",
            "an unknown tag lands on the first entry rather than wandering off"
        );
        assert_eq!(set.default_language().unwrap().tag, "yy");
        assert_eq!(set.baseline().unwrap().tag, "xx");
    }

    #[test]
    fn an_empty_tree_is_a_set_with_nothing_in_it() {
        let set = LanguageSet::new(Vec::new()).unwrap();
        assert!(set.is_empty());
        assert!(set.next_after("xx").is_none());
        assert!(set.default_language().is_none());
    }

    #[test]
    fn the_default_falls_back_rather_than_failing() {
        let mut only = language("xx", RECOVERED);
        only.default = false;
        let set = LanguageSet::new(vec![only]).unwrap();
        assert_eq!(set.default_language().unwrap().tag, "xx");
    }

    #[test]
    fn two_defaults_are_refused() {
        let mut first = language("xx", RECOVERED);
        first.default = true;
        let error = LanguageSet::new(vec![first, language("yy", TRANSLATED)]).unwrap_err();
        assert!(error.to_string().contains("default"), "{error}");
    }

    #[test]
    fn a_manifest_member_names_its_language() {
        assert_eq!(manifest_tag("languages/xh/language.toml"), Some("xh"));
        assert_eq!(manifest_tag("languages/xh/d"), None);
        assert_eq!(manifest_tag("languages/language.toml"), None);
        assert_eq!(manifest_tag("d"), None);
        assert_eq!(page_member_name("pages/russian/page"), Some("russian"));
        assert_eq!(page_member_name("pages/page"), None);
    }

    #[test]
    fn the_shipped_manifest_round_trips_without_the_build_only_catalog() {
        let authored = language("yy", TRANSLATED);
        let shipped = shipped_manifest(&authored);
        assert!(!shipped.contains("catalog"), "{shipped}");
        let reparsed = parse_language("yy", &shipped, &pages()).unwrap();
        // Everything but the catalog reference, which is a build input and
        // has nothing to point at once the words are inside a finished pack.
        let expected = Language {
            text: LanguageText {
                catalog: None,
                ..authored.text.clone()
            },
            ..authored.clone()
        };
        assert_eq!(reparsed, expected, "the shipped record is the authored one");
        assert!(
            !reparsed.reviewed(),
            "the review state survives the move to the shipped tree"
        );
    }

    /// Discovery is what the tree holds, so a tree with a language in it
    /// offers that language and a tree without one does not.
    #[test]
    fn discovery_follows_the_tree_in_both_directions() {
        let mut members: BTreeMap<String, Vec<u8>> = BTreeMap::new();
        for (name, page) in pages().iter() {
            members.insert(CodePages::member(name), page.write().into_bytes());
        }
        members.insert("languages/xx/language.toml".to_owned(), RECOVERED.into());
        members.insert("languages/yy/language.toml".to_owned(), TRANSLATED.into());
        let discover = |members: &BTreeMap<String, Vec<u8>>| {
            let names: Vec<String> = members.keys().cloned().collect();
            LanguageSet::discover(names.iter().map(String::as_str), &|name| {
                members.get(name).cloned()
            })
        };
        assert_eq!(discover(&members).unwrap().tags(), ["xx", "yy"]);
        members.remove("languages/yy/language.toml");
        let smaller = discover(&members).unwrap();
        assert_eq!(smaller.tags(), ["xx"]);
        assert!(smaller.get("yy").is_none());
        assert_eq!(
            smaller.next_after("xx").unwrap().tag,
            "xx",
            "one language cycles to itself rather than falling off the end"
        );
    }

    #[test]
    fn a_table_the_tree_does_not_hold_is_refused_by_name() {
        let source = RECOVERED.replace("\"one\"", "\"klingon\"");
        let error = parse_language("xx", &source, &pages()).unwrap_err();
        assert!(error.to_string().contains("klingon"), "{error}");
    }
}
