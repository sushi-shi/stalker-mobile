//! Cutting a complete font resource for one language.
//!
//! The recovered 9-pixel atlas was drawn for one alphabet at a time, and a
//! translated language needs letters no recovered atlas has a cell for. The
//! answer this crate ships is a *whole new face per language* rather than a
//! recovered atlas with patches bolted on: `stalker_formats::font_build` cuts
//! every cell either verbatim out of a recovered atlas or out of recovered
//! pixels by a reviewed recipe, and the result is an ordinary `d` pack.
//!
//! Which languages exist is not decided here — [`crate::languages`] discovers
//! that from the tree. This module only knows how to build the pack for one
//! of them, and two rules decide what each face holds.
//!
//! *A face carries its own language and no other.* The character set comes
//! from that language's own text — its Fluent catalog, or the recovered slots
//! of its own build — never from the union of what an atlas happens to hold.
//! Only the basic page is kept whole, so the interface always has Latin
//! capitals and digits to draw with.
//!
//! *Recovered provenance stays explicit.* A recovered language uses its own
//! build's table and face. Modern corrections are enumerated as slot
//! overrides in its manifest and folded into that ordinary pack at export;
//! runtime rendering never branches on locale.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use stalker_formats::data_pack::{self, DataPack, TextTable};
use stalker_formats::font_build::{Donors, FontError, GeneratedFont, GlyphDonor};
use stalker_formats::text::{CodePage, NEWLINE_GLYPH, SPACE_GLYPH};

use crate::languages::{CodePages, Language, LanguageSet};
use crate::localization::{LocaleCatalog, LocalizationError};
use crate::{n70_legacy_text_map, LegacyTextClass, N70_TEXT_SLOT_COUNT};

/// The archive whose page donates the acute, the caron and `Ó`/`ó`.
///
/// This is a derivation rule rather than a language: those marks have to be
/// recovered from somewhere, and the Czech build's atlas is the only place in
/// the corpus that draws them. Every cut face reads it, whatever alphabet the
/// face is for.
pub const ACCENT_DONOR_ARCHIVE: &str = "nokia-n70_cz.jar";

/// The reading table that archive's atlas is read through while donating
/// them. Same rule, other half: a donor is an archive plus the table its
/// cells are read as, and the marks are recovered from that pairing.
pub const ACCENT_DONOR_PAGE: &str = "czech";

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
    Font(String, FontError),
    /// A catalog would not format.
    Localization(String, LocalizationError),
    /// This language has neither recovered text nor a catalog.
    NoText(String),
    /// A slot the ledger calls intentionally blank holds drawn glyphs in the
    /// donor pack, so it cannot be carried into a translated table unchanged.
    BlankSlotDrawn { tag: String, slot: usize },
    /// A donor pack does not hold the whole 395-slot table.
    SlotCount { archive: String, slots: usize },
    /// An authored correction names a slot the recovered table does not hold.
    OverrideSlot { tag: String, slot: usize },
    /// An authored correction contains a character absent from the face.
    OverrideCharacter {
        tag: String,
        slot: usize,
        character: char,
    },
    /// Applying corrections made the signed-short text table too large.
    OverrideTableTooLarge { tag: String },
    /// The tree does not carry a reading table the derivation needs.
    MissingPage(&'static str),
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
            Self::OverrideSlot { tag, slot } => {
                write!(formatter, "{tag}: text override names absent slot {slot}")
            }
            Self::OverrideCharacter {
                tag,
                slot,
                character,
            } => write!(
                formatter,
                "{tag}: text override for slot {slot} cannot draw {character:?}"
            ),
            Self::OverrideTableTooLarge { tag } => write!(
                formatter,
                "{tag}: text overrides exceed the legacy signed-short text-table limit"
            ),
            Self::MissingPage(name) => write!(
                formatter,
                "the derivation reads the {name} table and the tree has none"
            ),
        }
    }
}

impl std::error::Error for FontPackError {}

/// Applies the corrections recorded by a language manifest to its recovered
/// table. The result is an ordinary data pack, so hosts and presentation code
/// do not need a locale-specific override path.
pub fn apply_text_overrides(
    language: &Language,
    pack: &DataPack,
) -> Result<DataPack, FontPackError> {
    if language.text.overrides.is_empty() {
        return Ok(pack.clone());
    }

    let mut entries: Vec<Vec<u8>> = (0..pack.text.entry_count())
        .map(|slot| pack.text.entry(slot).unwrap_or(&[]).to_vec())
        .collect();
    for correction in &language.text.overrides {
        let slot = correction.slot;
        let entry = entries
            .get_mut(slot)
            .ok_or_else(|| FontPackError::OverrideSlot {
                tag: language.tag.clone(),
                slot,
            })?;
        *entry = language
            .font
            .page
            .encode(&correction.value)
            .map_err(|character| FontPackError::OverrideCharacter {
                tag: language.tag.clone(),
                slot,
                character,
            })?;
    }

    let mut offsets = Vec::with_capacity(entries.len() + 1);
    let mut glyph_indices = Vec::new();
    offsets.push(0);
    for entry in entries {
        glyph_indices.extend_from_slice(&entry);
        offsets.push(i16::try_from(glyph_indices.len()).map_err(|_| {
            FontPackError::OverrideTableTooLarge {
                tag: language.tag.clone(),
            }
        })?);
    }
    let mut corrected = pack.clone();
    corrected.text = TextTable {
        offsets,
        glyph_indices,
    };
    Ok(corrected)
}

// ---------------------------------------------------------------------------
// Donors
// ---------------------------------------------------------------------------

/// The recovered packs every generated face is cut from.
pub struct FontDonors {
    packs: BTreeMap<String, DataPack>,
}

impl FontDonors {
    /// Parses the donor packs `archives` names. `data_pack` resolves an
    /// archive name to that archive's `d` member.
    ///
    /// The set of archives comes from the language tree — every archive some
    /// language reads its pixels or its words out of — plus the accent donor
    /// every cut face needs, so growing the tree grows this without an edit.
    pub fn read(
        archives: &BTreeSet<String>,
        data_pack: &dyn Fn(&str) -> Option<Vec<u8>>,
    ) -> Result<Self, FontPackError> {
        let mut packs = BTreeMap::new();
        for archive in archives
            .iter()
            .map(String::as_str)
            .chain(std::iter::once(ACCENT_DONOR_ARCHIVE))
        {
            if packs.contains_key(archive) {
                continue;
            }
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

    /// The archives a language tree needs read, accent donor included.
    pub fn required_archives(set: &LanguageSet) -> BTreeSet<String> {
        let mut archives = set.archives();
        archives.insert(ACCENT_DONOR_ARCHIVE.to_owned());
        archives
    }

    /// The parsed pack of one donor archive.
    pub fn pack(&self, archive: &str) -> Result<&DataPack, FontPackError> {
        self.packs
            .get(archive)
            .ok_or_else(|| FontPackError::MissingDonor(archive.to_owned()))
    }

    fn donor(&self, archive: &str, page: &CodePage) -> Result<GlyphDonor, FontPackError> {
        GlyphDonor::new(self.pack(archive)?, page)
            .map_err(|error| FontPackError::Font("donor".to_owned(), error))
    }
}

// ---------------------------------------------------------------------------
// Character sets
// ---------------------------------------------------------------------------

/// This language's catalog text, slot by slot: `None` where the ledger calls
/// the slot an intentional blank.
fn catalog_slots(
    language: &Language,
    catalog: &LocaleCatalog,
) -> Result<Vec<Option<String>>, FontPackError> {
    let arguments = BTreeMap::new();
    let mut slots = Vec::with_capacity(N70_TEXT_SLOT_COUNT);
    for entry in n70_legacy_text_map().entries {
        slots.push(match &entry.class {
            LegacyTextClass::Mapped { key } => Some(
                catalog
                    .format(key, &arguments)
                    .map_err(|error| FontPackError::Localization(language.tag.clone(), error))?,
            ),
            // Blank and unused slots hold layout sentinels rather than words,
            // so they come from the donor's own run.
            LegacyTextClass::IntentionalBlank | LegacyTextClass::Unused { .. } => None,
        });
    }
    Ok(slots)
}

/// The recovered text of one build, decoded through its own page.
fn recovered_slots(pack: &DataPack, page: &CodePage) -> Result<Vec<String>, FontError> {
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
/// This is the whole character set the face is cut for, so it is also the
/// complement a gate needs: a face that draws anything outside it plus the
/// basic run is carrying another language's letters.
///
/// A language that has both a recovered table and a catalog contributes both:
/// the catalog is the reviewed reading of that very table, so the two agree,
/// and asking for both means a drift between them fails here rather than on
/// screen.
pub fn language_characters(
    language: &Language,
    catalog: Option<&LocaleCatalog>,
    donors: &FontDonors,
) -> Result<BTreeSet<char>, FontPackError> {
    let mut characters = BTreeSet::new();
    // Runtime-authored chrome copy has no text-table slots. Include it in the
    // face just like catalog text, so generated languages do not become a
    // special rendering path.
    characters.extend(language.settings.iter().flat_map(str::chars));
    characters.extend(language.help.iter().flat_map(str::chars));
    characters.extend(language.saves.iter().flat_map(str::chars));
    characters.extend(language.inventory.iter().flat_map(str::chars));
    characters.extend(language.dialogue.iter().flat_map(str::chars));
    // Authored slot corrections are text the face must draw too. A blank
    // slot's override (the PDA description) appears in no catalog message,
    // so its letters reach the face only through this line.
    characters.extend(
        language
            .text
            .overrides
            .iter()
            .flat_map(|correction| correction.value.chars()),
    );
    let mut found = false;
    if let Some(archive) = language.text_archive() {
        let pack = donors.pack(archive)?;
        let slots = recovered_slots(pack, &language.font.page)
            .map_err(|error| FontPackError::Font(language.tag.clone(), error))?;
        characters.extend(slots.iter().flat_map(|slot| slot.chars()));
        found = true;
    }
    if let Some(catalog) = catalog {
        let slots = catalog_slots(language, catalog)?;
        characters.extend(slots.iter().flatten().flat_map(|slot| slot.chars()));
        found = true;
    }
    if !found {
        return Err(FontPackError::NoText(language.tag.clone()));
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
    pub tag: String,
    /// The cut face: its cells, its code page and where every cell came from.
    pub font: GeneratedFont,
    /// The `d` pack that carries it.
    pub pack: DataPack,
    /// The encoded pack, ready to be written into the tree.
    pub bytes: Vec<u8>,
}

/// A generated pack's runtime language record, with the finished face's own
/// reading table replacing the donor table used while cutting it.
pub fn with_generated_font_page(language: &Language, font: &GeneratedFont) -> Language {
    let mut shipped = language.clone();
    shipped.font.page_name = format!("generated-{}", language.tag);
    shipped.font.page = font.code_page();
    shipped
}

/// Cuts the face for one language and wraps it in a `d` pack.
///
/// `catalog` is that language's parsed Fluent catalog when it names one. A
/// translated language needs it — its words are in there — while a recovered
/// one only gains the coverage cross-check.
pub fn generate_font_pack(
    language: &Language,
    catalog: Option<&LocaleCatalog>,
    donors: &FontDonors,
    pages: &CodePages,
) -> Result<GeneratedFontPack, FontPackError> {
    let layout = donors.pack(&language.font.archive)?;
    let base = donors.donor(&language.font.archive, &language.font.page)?;
    let accents = pages
        .get(ACCENT_DONOR_PAGE)
        .ok_or(FontPackError::MissingPage(ACCENT_DONOR_PAGE))?;
    let czech = donors.donor(ACCENT_DONOR_ARCHIVE, accents)?;
    let characters = language_characters(language, catalog, donors)?;
    let font = GeneratedFont::cut(
        &Donors {
            base: &base,
            czech: &czech,
        },
        &characters,
    )
    .map_err(|error| FontPackError::Font(language.tag.clone(), error))?;

    let text = if language.is_recovered() {
        let archive = language
            .text_archive()
            .ok_or_else(|| FontPackError::NoText(language.tag.clone()))?;
        let recovered = donors.pack(archive)?;
        font.remap(&recovered.text, &language.font.page)
            .map_err(|error| FontPackError::Font(language.tag.clone(), error))?
    } else {
        let catalog = catalog.ok_or_else(|| FontPackError::NoText(language.tag.clone()))?;
        let slots = catalog_slots(language, catalog)?;
        translated_table(language, &font, &layout.text, &slots)?
    };
    let pack = font
        .pack(text)
        .map_err(|error| FontPackError::Font(language.tag.clone(), error))?;
    // Authored slot corrections apply to a generated pack exactly as they do
    // to a carried one, encoded through the face just cut — without this the
    // overrides of a generated language silently revert to the donor slot.
    let pack = apply_text_overrides(&with_generated_font_page(language, &font), &pack)?;
    let bytes = data_pack::write(&pack);
    Ok(GeneratedFontPack {
        tag: language.tag.clone(),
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
    language: &Language,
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
                        tag: language.tag.clone(),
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
        .map_err(|error| FontPackError::Font(language.tag.clone(), error))
}
