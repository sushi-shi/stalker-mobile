//! A complete generated font resource for every shipped language.
//!
//! The recovered 9-pixel atlas was drawn for Russian. Belarusian, Ukrainian
//! and Polish each need letters it has no cell for, and the answer this crate
//! ships is a *whole new face per language* rather than a recovered atlas with
//! patches bolted on: `stalker_formats::font_build` cuts every cell either
//! verbatim out of a recovered atlas or out of recovered pixels by a reviewed
//! recipe, and the result is an ordinary `d` pack.
//!
//! Two rules decide what each face holds.
//!
//! *A face carries its own language and no other.* The character set comes
//! from that language's own text — its Fluent catalog, or the recovered slots
//! of its own build — never from the union of what an atlas happens to hold.
//! Belarusian uses `Ў` and never `Є Ї ґ`; Ukrainian uses `Є Ї ґ` and never `Ў`;
//! the Polish catalog has `Ą Ł Ś Ź Ż Ó` but no uppercase `Ć Ę Ń`. Only the
//! basic page is kept whole, so the interface always has Latin capitals and
//! digits to draw with.
//!
//! *The recovered languages are untouched.* Russian, English and Czech get a
//! generated face too, cut by exactly the same code from exactly the same
//! pixels, and the gate beside this module proves each one renders every
//! recovered text slot pixel for pixel like the recovered face it replaces.
//! That is the whole safety property of "new resources", so it is proved
//! rather than asserted.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use stalker_formats::data_pack::{self, DataPack, TextTable};
use stalker_formats::font_build::{Donors, FontError, GeneratedFont, GlyphDonor};
use stalker_formats::text::{GlyphPage, NEWLINE_GLYPH, SPACE_GLYPH};

use crate::localization::{CatalogState, LocaleCatalog, LocalizationError};
use crate::{
    locale_catalog, n70_legacy_text_map, LegacyTextClass, LOCALE_SOURCES, N70_TEXT_SLOT_COUNT,
    RECOVERED_LOCALES,
};

/// Where a generated face's 395 text slots come from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SlotText {
    /// The recovered text table of this language's own build, remapped cell
    /// for cell into the generated indices.
    Recovered,
    /// This language's Fluent catalog, formatted slot by slot. The slots the
    /// ledger calls intentionally blank still come from the donor's recovered
    /// table, because they hold layout sentinels rather than words.
    Catalog,
}

/// One language the project cuts a font face for, and which the play bundle
/// therefore carries a `d` pack for.
///
/// This is the runtime's view of a language: [`crate::RecoveredLocale`] is the
/// narrower provenance record of the three the original actually shipped, and
/// stays that, while this table is what `ChromePack` loads through.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FontLocale {
    /// BCP-47 tag, matching the catalog in `locales/` where there is one.
    pub tag: &'static str,
    /// The two-letter code the settings row draws.
    ///
    /// It is deliberately ASCII: the row is painted in whichever face is
    /// loaded, and the basic page is the only span every face is guaranteed to
    /// share. It is deliberately lowercase, because every recovered atlas
    /// draws its lowercase run as small capitals and the recovered rows beside
    /// it are spelled that way; an uppercase code reaches for the full-height
    /// capital cells and stands visibly taller than the rest of the screen.
    pub code: &'static str,
    /// The recovered archive whose `d` pack supplies the base cells, the
    /// metrics and the two palettes.
    pub source_archive: &'static str,
    /// How that pack's cells are read. Polish is cut from the Russian build's
    /// atlas but read through the English page: the two builds ship identical
    /// pixels, and Polish has no use for the Cyrillic readings.
    pub page: GlyphPage,
    /// Where the shipped text comes from.
    pub slots: SlotText,
    /// The play-bundle member this language's `d` pack ships as.
    pub data_pack: &'static str,
    /// Whether the bundle writes the *generated* pack to [`Self::data_pack`].
    ///
    /// Russian, English and Czech are `false`: the bundle carries their
    /// recovered packs verbatim, and their generated faces exist as the
    /// control that proves the cutter faithful. The other three have no
    /// recovered pack to carry, so the generated one is what ships.
    pub generated: bool,
}

/// Every language a face is cut for, in the order the packs are built and the
/// order the settings row cycles them.
///
/// The first three are the recovered languages; the drafts follow. The row
/// offers all six: the player asked for Belarusian, Polish and Ukrainian to be
/// selectable, and the bundle already carries a complete generated pack for
/// each. Offered is not reviewed — see [`FontLocale::reviewed`].
pub const FONT_LOCALES: [FontLocale; 6] = [
    FontLocale {
        tag: "ru",
        code: "ru",
        source_archive: "nokia-n70_ru.jar",
        page: GlyphPage::Russian,
        slots: SlotText::Recovered,
        data_pack: "d",
        generated: false,
    },
    FontLocale {
        tag: "en",
        code: "en",
        source_archive: "nokia-6630_en.jar",
        page: GlyphPage::English,
        slots: SlotText::Recovered,
        data_pack: "locales/en/d",
        generated: false,
    },
    FontLocale {
        tag: "cz",
        code: "cz",
        source_archive: "nokia-n70_cz.jar",
        page: GlyphPage::Czech,
        slots: SlotText::Recovered,
        data_pack: "locales/cz/d",
        generated: false,
    },
    FontLocale {
        tag: "be",
        code: "be",
        source_archive: "nokia-n70_ru.jar",
        page: GlyphPage::Russian,
        slots: SlotText::Catalog,
        data_pack: "locales/be/d",
        generated: true,
    },
    FontLocale {
        tag: "pl",
        code: "pl",
        source_archive: "nokia-n70_ru.jar",
        page: GlyphPage::English,
        slots: SlotText::Catalog,
        data_pack: "locales/pl/d",
        generated: true,
    },
    FontLocale {
        tag: "uk",
        code: "uk",
        source_archive: "nokia-n70_ru.jar",
        page: GlyphPage::Russian,
        slots: SlotText::Catalog,
        data_pack: "locales/uk/d",
        generated: true,
    },
];

/// The archives the cutter reads: the Russian baseline, the English build the
/// English face is cut from, and the Czech build that donates the acute, the
/// caron and `Ó`/`ó`.
pub const FONT_DONOR_ARCHIVES: [&str; 3] =
    ["nokia-n70_ru.jar", "nokia-6630_en.jar", "nokia-n70_cz.jar"];

/// The archive whose page donates the acute, the caron and `Ó`/`ó`.
pub const ACCENT_DONOR_ARCHIVE: &str = "nokia-n70_cz.jar";

impl FontLocale {
    /// Whether a native speaker has signed this language's text off.
    ///
    /// Two facts live side by side here and must not collapse into one.
    /// *Offered* is [`FONT_LOCALES`]: every language the runtime can load and
    /// the settings row can reach. *Reviewed* is this, and it reads the
    /// catalogs' own [`CatalogState`] — the same state
    /// `LocalizationSet::reviewed_locales` reports — so a draft that is offered
    /// to the player is still recorded as a draft. A recovered language ships
    /// the original build's own words rather than a translation of them, so it
    /// is reviewed by provenance and has no catalog state to consult.
    pub fn reviewed(&self) -> bool {
        match self.slots {
            SlotText::Recovered => true,
            SlotText::Catalog => LOCALE_SOURCES
                .iter()
                .find(|source| source.locale == self.tag)
                .is_some_and(|source| source.state == CatalogState::Release),
        }
    }
}

/// The language a fresh profile opens in.
///
/// English, because that is the language the most players can read and the one
/// the player asked to land on. This is a presentation default and nothing
/// more: the Russian N70 build remains the code and content baseline the whole
/// project is recovered from, the play bundle is still built from it, and its
/// pack is still the root `d`. A persisted choice always wins over this, and a
/// bundle that cannot supply this language falls back to the pack it did load
/// rather than showing one language's code over another language's pixels.
pub const DEFAULT_LOCALE: &str = "en";

/// The language with this tag, if a face is cut for it.
pub fn font_locale(tag: &str) -> Option<&'static FontLocale> {
    FONT_LOCALES.iter().find(|locale| locale.tag == tag)
}

/// The language the settings row moves to after `tag`, wrapping round. The row
/// cycles rather than opening a list, exactly as the recovered rows toggle.
///
/// Every language a face is cut for is offered, drafts included; a tag no face
/// is cut for lands on the first entry.
pub fn next_player_locale(tag: &str) -> &'static FontLocale {
    let index = FONT_LOCALES
        .iter()
        .position(|locale| locale.tag == tag)
        .unwrap_or(0);
    &FONT_LOCALES[(index + 1) % FONT_LOCALES.len()]
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FontPackError {
    /// A donor archive's `d` pack was not supplied.
    MissingDonor(String),
    /// A donor `d` pack does not parse.
    Format(String, stalker_formats::Error),
    /// The cutter refused.
    Font(&'static str, FontError),
    /// A catalog would not parse or format.
    Localization(&'static str, LocalizationError),
    /// This language has neither recovered text nor a catalog.
    NoText(&'static str),
    /// A slot the ledger calls intentionally blank holds drawn glyphs in the
    /// donor pack, so it cannot be carried into a translated table unchanged.
    BlankSlotDrawn { tag: &'static str, slot: usize },
    /// A donor pack does not hold the whole 395-slot table.
    SlotCount { archive: String, slots: usize },
}

impl fmt::Display for FontPackError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingDonor(archive) => {
                write!(formatter, "the `d` pack of {archive} was not supplied")
            }
            Self::Format(archive, error) => write!(formatter, "{archive}: {error}"),
            Self::Font(tag, error) => write!(formatter, "the {tag} face: {error}"),
            Self::Localization(tag, error) => write!(formatter, "the {tag} catalog: {error}"),
            Self::NoText(tag) => write!(
                formatter,
                "{tag} has neither a recovered text table nor a catalog"
            ),
            Self::BlankSlotDrawn { tag, slot } => write!(
                formatter,
                "{tag} slot {slot} is an intentional blank but the donor draws glyphs in it"
            ),
            Self::SlotCount { archive, slots } => write!(
                formatter,
                "{archive} holds {slots} text slots, not {N70_TEXT_SLOT_COUNT}"
            ),
        }
    }
}

impl std::error::Error for FontPackError {}

// ---------------------------------------------------------------------------
// Donors
// ---------------------------------------------------------------------------

/// The recovered packs every generated face is cut from.
pub struct FontDonors {
    packs: BTreeMap<String, DataPack>,
}

impl FontDonors {
    /// Parses the donor packs. `data_pack` resolves an archive name from
    /// [`FONT_DONOR_ARCHIVES`] to that archive's `d` member.
    pub fn read(data_pack: &dyn Fn(&str) -> Option<Vec<u8>>) -> Result<Self, FontPackError> {
        let mut packs = BTreeMap::new();
        for archive in FONT_DONOR_ARCHIVES {
            let bytes = data_pack(archive)
                .ok_or_else(|| FontPackError::MissingDonor(archive.to_owned()))?;
            let pack = data_pack::parse(&bytes)
                .map_err(|error| FontPackError::Format(archive.to_owned(), error))?;
            if pack.text.entry_count() != N70_TEXT_SLOT_COUNT {
                return Err(FontPackError::SlotCount {
                    archive: archive.to_owned(),
                    slots: pack.text.entry_count(),
                });
            }
            packs.insert(archive.to_owned(), pack);
        }
        Ok(Self { packs })
    }

    /// The parsed pack of one donor archive.
    pub fn pack(&self, archive: &str) -> Result<&DataPack, FontPackError> {
        self.packs
            .get(archive)
            .ok_or_else(|| FontPackError::MissingDonor(archive.to_owned()))
    }

    fn donor(&self, archive: &str, page: GlyphPage) -> Result<GlyphDonor, FontPackError> {
        GlyphDonor::new(self.pack(archive)?, page)
            .map_err(|error| FontPackError::Font("donor", error))
    }
}

// ---------------------------------------------------------------------------
// Character sets
// ---------------------------------------------------------------------------

/// This language's own text, slot by slot: `None` where the ledger calls the
/// slot an intentional blank.
fn catalog_slots(tag: &'static str) -> Result<Option<Vec<Option<String>>>, FontPackError> {
    let Some(source) = LOCALE_SOURCES.iter().find(|source| source.locale == tag) else {
        return Ok(None);
    };
    let catalog: LocaleCatalog =
        locale_catalog(source).map_err(|error| FontPackError::Localization(tag, error))?;
    let arguments = BTreeMap::new();
    let mut slots = Vec::with_capacity(N70_TEXT_SLOT_COUNT);
    for entry in n70_legacy_text_map().entries {
        slots.push(match &entry.class {
            LegacyTextClass::Mapped { key } => Some(
                catalog
                    .format(key, &arguments)
                    .map_err(|error| FontPackError::Localization(tag, error))?,
            ),
            // Blank and unused slots hold layout sentinels rather than words,
            // so they come from the donor's own run.
            LegacyTextClass::IntentionalBlank | LegacyTextClass::Unused { .. } => None,
        });
    }
    Ok(Some(slots))
}

/// The recovered text of one build, decoded through its own page.
fn recovered_slots(pack: &DataPack, page: GlyphPage) -> Result<Vec<String>, FontError> {
    (0..pack.text.entry_count())
        .map(|slot| {
            pack.text
                .entry(slot)
                .unwrap_or(&[])
                .iter()
                .map(|&glyph| match glyph {
                    SPACE_GLYPH => Ok(' '),
                    NEWLINE_GLYPH => Ok('\n'),
                    _ => page
                        .character(glyph)
                        .ok_or(FontError::UnreadableGlyph(glyph)),
                })
                .collect()
        })
        .collect()
}

/// Every character this language's own text needs.
///
/// Russian contributes both its catalog and its recovered table: the catalog
/// is the reviewed reading of that very table, so the two agree, and asking
/// for both means a drift between them fails here rather than on screen.
fn language_characters(
    locale: &FontLocale,
    donors: &FontDonors,
) -> Result<BTreeSet<char>, FontPackError> {
    let mut characters = BTreeSet::new();
    let mut found = false;
    if RECOVERED_LOCALES
        .iter()
        .any(|recovered| recovered.tag == locale.tag)
    {
        let pack = donors.pack(locale.source_archive)?;
        let slots = recovered_slots(pack, locale.page)
            .map_err(|error| FontPackError::Font(locale.tag, error))?;
        characters.extend(slots.iter().flat_map(|slot| slot.chars()));
        found = true;
    }
    if let Some(slots) = catalog_slots(locale.tag)? {
        characters.extend(slots.iter().flatten().flat_map(|slot| slot.chars()));
        found = true;
    }
    if !found {
        return Err(FontPackError::NoText(locale.tag));
    }
    // The two text-table sentinels are not atlas cells.
    characters.remove(&' ');
    characters.remove(&'\n');
    Ok(characters)
}

// ---------------------------------------------------------------------------
// Cutting a face
// ---------------------------------------------------------------------------

/// One language's finished font resource.
pub struct GeneratedFontPack {
    pub locale: &'static FontLocale,
    /// The cut face: its cells, its code page and where every cell came from.
    pub font: GeneratedFont,
    /// The `d` pack that carries it.
    pub pack: DataPack,
    /// The encoded pack, ready to be written into the bundle.
    pub bytes: Vec<u8>,
}

/// Cuts the face for one language and wraps it in a `d` pack.
pub fn generate_font_pack(
    locale: &'static FontLocale,
    donors: &FontDonors,
) -> Result<GeneratedFontPack, FontPackError> {
    let layout = donors.pack(locale.source_archive)?;
    let base = donors.donor(locale.source_archive, locale.page)?;
    let czech = donors.donor(ACCENT_DONOR_ARCHIVE, GlyphPage::Czech)?;
    let characters = language_characters(locale, donors)?;
    let font = GeneratedFont::cut(
        &Donors {
            base: &base,
            czech: &czech,
        },
        &characters,
    )
    .map_err(|error| FontPackError::Font(locale.tag, error))?;

    let text = match locale.slots {
        SlotText::Recovered => font
            .remap(&layout.text, locale.page)
            .map_err(|error| FontPackError::Font(locale.tag, error))?,
        SlotText::Catalog => {
            let slots = catalog_slots(locale.tag)?.ok_or(FontPackError::NoText(locale.tag))?;
            translated_table(locale, &font, &layout.text, &slots)?
        }
    };
    let pack = font
        .pack(text)
        .map_err(|error| FontPackError::Font(locale.tag, error))?;
    let bytes = data_pack::write(&pack);
    Ok(GeneratedFontPack {
        locale,
        font,
        pack,
        bytes,
    })
}

/// The translated table: catalog text where the ledger names a message, and
/// the donor's own run where it calls the slot an intentional blank.
///
/// A blank slot is layout — the wrap reads slot 63's first glyph as its word
/// break — so it is carried over rather than translated. Carrying it is only
/// safe while it holds nothing but the space and newline sentinels, which is
/// checked rather than assumed.
fn translated_table(
    locale: &FontLocale,
    font: &GeneratedFont,
    donor: &TextTable,
    slots: &[Option<String>],
) -> Result<TextTable, FontPackError> {
    let mut lines = Vec::with_capacity(slots.len());
    for (slot, text) in slots.iter().enumerate() {
        match text {
            Some(text) => lines.push(text.clone()),
            None => {
                let entry = donor.entry(slot).unwrap_or(&[]);
                if entry
                    .iter()
                    .any(|&glyph| glyph != SPACE_GLYPH && glyph != NEWLINE_GLYPH)
                {
                    return Err(FontPackError::BlankSlotDrawn {
                        tag: locale.tag,
                        slot,
                    });
                }
                lines.push(
                    entry
                        .iter()
                        .map(|&glyph| if glyph == SPACE_GLYPH { ' ' } else { '\n' })
                        .collect(),
                );
            }
        }
    }
    font.text_table(&lines)
        .map_err(|error| FontPackError::Font(locale.tag, error))
}

/// Cuts every language's face, in [`FONT_LOCALES`] order.
pub fn generate_font_packs(donors: &FontDonors) -> Result<Vec<GeneratedFontPack>, FontPackError> {
    FONT_LOCALES
        .iter()
        .map(|locale| generate_font_pack(locale, donors))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The runtime table and the provenance record must not drift apart.
    ///
    /// [`RECOVERED_LOCALES`] is the narrower ledger of the three languages the
    /// original actually shipped, and the play bundle's byte-exactness gate
    /// reads it; [`FONT_LOCALES`] is what the runtime loads through. They
    /// describe the same three languages first and in the same order, so the
    /// fields they share are checked here rather than left to a reviewer.
    #[test]
    fn the_recovered_languages_come_first_and_agree() {
        for (recovered, font) in RECOVERED_LOCALES.iter().zip(&FONT_LOCALES) {
            assert_eq!(recovered.tag, font.tag);
            assert_eq!(recovered.code, font.code);
            assert_eq!(recovered.page, font.page);
            assert_eq!(recovered.data_pack, font.data_pack);
            assert_eq!(recovered.source_archive, font.source_archive);
            assert_eq!(font.slots, SlotText::Recovered);
            assert!(
                !font.generated,
                "{}: the bundle carries the recovered pack verbatim",
                font.tag
            );
        }
        for locale in FONT_LOCALES.iter().skip(RECOVERED_LOCALES.len()) {
            assert!(
                locale.generated,
                "{}: no recovered pack exists to carry",
                locale.tag
            );
            assert_eq!(locale.slots, SlotText::Catalog);
            assert_eq!(locale.data_pack, format!("locales/{}/d", locale.tag));
            assert!(
                LOCALE_SOURCES
                    .iter()
                    .any(|source| source.locale == locale.tag),
                "{}: a generated language needs a catalog to spell",
                locale.tag
            );
        }
    }

    /// Every code the row can draw is lowercase ASCII, because the row is
    /// painted in whichever face happens to be loaded and sits beside
    /// recovered rows that are spelled in the atlas's small-capital run.
    #[test]
    fn every_language_code_is_drawable_by_every_face() {
        for locale in &FONT_LOCALES {
            assert!(locale.code.is_ascii(), "{}", locale.tag);
            assert_eq!(locale.code.len(), 2, "{}", locale.tag);
            assert_eq!(
                locale.code,
                locale.code.to_ascii_lowercase(),
                "{}: an uppercase code draws a head taller than the rows \
                 beside it",
                locale.tag
            );
            assert!(font_locale(locale.tag).is_some());
        }
    }

    /// The row offers every language a face is cut for, and the cycle is a
    /// cycle: it visits each one once and comes home.
    #[test]
    fn the_row_cycles_every_offered_language_once() {
        let start = DEFAULT_LOCALE;
        let mut seen = vec![start];
        let mut tag = start;
        for _ in 0..FONT_LOCALES.len() {
            tag = next_player_locale(tag).tag;
            seen.push(tag);
        }
        assert_eq!(seen.first(), seen.last(), "the cycle comes home");
        let mut visited: Vec<&str> = seen[..FONT_LOCALES.len()].to_vec();
        visited.sort_unstable();
        let mut offered: Vec<&str> = FONT_LOCALES.iter().map(|locale| locale.tag).collect();
        offered.sort_unstable();
        assert_eq!(visited, offered, "every offered language is reachable");
        // A tag no face is cut for lands on the first entry rather than
        // wandering off the table.
        assert_eq!(next_player_locale("de").tag, FONT_LOCALES[1].tag);
    }

    /// The player-facing default is English, and it names a language the
    /// runtime can actually load.
    ///
    /// The value is pinned rather than merely checked for consistency: it is
    /// a decision the player made, and a gate that read the constant back to
    /// itself would let the decision be reversed silently. What it opens on
    /// in *pixels* is a separate claim, gated beside the settings row in
    /// `stalker-present`'s `locale_switch`.
    #[test]
    fn the_default_language_is_english_and_the_bundle_carries_it() {
        assert_eq!(DEFAULT_LOCALE, "en");
        let locale = font_locale(DEFAULT_LOCALE).expect("a face is cut for the default");
        assert_eq!(locale.tag, DEFAULT_LOCALE);
        // And the provenance baseline is untouched by it: the bundle is still
        // built from the Russian archive and its pack is still the root `d`.
        assert_eq!(
            (RECOVERED_LOCALES[0].tag, RECOVERED_LOCALES[0].data_pack),
            ("ru", "d"),
            "the presentation default must not move the content baseline"
        );
    }
}
