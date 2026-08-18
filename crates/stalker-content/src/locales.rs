//! The shipped locale catalogs.
//!
//! The original build ships one language per JAR: text lives in the `d`
//! resource pack as glyph indices into that build's bitmap font, so a
//! "locale" was a whole separate distribution. The modern runtime keeps the
//! same message set but selects between catalogs at run time, so the recovered
//! text and any translation of it live here as Fluent sources keyed by the
//! 395-slot ledger in [`crate::n70_legacy_text_map`].
//!
//! [`CatalogState`] records review state, not completeness: a draft catalog is
//! expected to cover every key with compatible variable signatures, and the
//! completeness gates below hold it to that. Draft simply means no native
//! speaker has signed the text off yet, which is what
//! [`crate::LocalizationSet::reviewed_locales`] reports. Being reviewed and
//! being offered to the player are two separate facts: the settings row
//! cycles every language a face is cut for ([`crate::FONT_LOCALES`]), drafts
//! included, and [`crate::FontLocale::reviewed`] is where a caller asks which
//! of those has been signed off.

use crate::{CatalogState, LocaleCatalog, LocalizationError, LocalizationSet};

/// One shipped catalog: its language tag, review state, and Fluent source.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LocaleSource {
    pub locale: &'static str,
    pub state: CatalogState,
    pub source: &'static str,
}

/// Every catalog compiled into the crate, in language-tag order.
///
/// `ru` is the recovered Russian text of the Nokia N70 build and is therefore
/// the reference the other catalogs translate; `be`, `pl` and `uk` are machine
/// translations of it awaiting review.
pub const LOCALE_SOURCES: [LocaleSource; 4] = [
    LocaleSource {
        locale: "be",
        state: CatalogState::Draft,
        source: include_str!("../locales/be.ftl"),
    },
    LocaleSource {
        locale: "pl",
        state: CatalogState::Draft,
        source: include_str!("../locales/pl.ftl"),
    },
    LocaleSource {
        locale: "ru",
        state: CatalogState::Release,
        source: include_str!("../locales/ru.ftl"),
    },
    LocaleSource {
        locale: "uk",
        state: CatalogState::Draft,
        source: include_str!("../locales/uk.ftl"),
    },
];

/// Parses one shipped catalog.
pub fn locale_catalog(source: &LocaleSource) -> Result<LocaleCatalog, LocalizationError> {
    LocaleCatalog::parse_ftl(source.locale, source.state, source.source)
}

/// Parses every shipped catalog into one selectable set.
pub fn n70_locale_catalogs() -> Result<LocalizationSet, LocalizationError> {
    let mut catalogs = LocalizationSet::default();
    for source in &LOCALE_SOURCES {
        catalogs.insert(locale_catalog(source)?)?;
    }
    Ok(catalogs)
}

// ---------------------------------------------------------------------------
// The languages that survive as recovered text.
// ---------------------------------------------------------------------------

/// One language the original actually shipped, and where the play bundle
/// keeps its recovered text.
///
/// The original had no runtime language switch: a build was one language,
/// because text lives in the `d` pack as glyph indices into that build's own
/// bitmap font. Three languages survive with a complete 395-slot table, and
/// `java/reconstruction/content/localization.toml` records which build each
/// was read from. The modern runtime restores the choice by swapping the
/// text table and font faces of the running `ChromePack` for another
/// recovered pack's, which is why a locale carries its [`GlyphPage`]: the
/// pages disagree cell for cell, so text and font must move together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecoveredLocale {
    /// BCP-47 language tag, matching the catalog in `locales/`.
    pub tag: &'static str,
    /// Archive member holding this locale's `d` pack in the play bundle.
    ///
    /// The bundle is built from the Russian N70 archive, so Russian is the
    /// root `d` the sprite and composite tables also come from; the other two
    /// ride alongside under `locales/`. `stalker-play-export` asserts this.
    pub data_pack: &'static str,
    /// The code page of that pack's font atlas.
    pub page: stalker_formats::text::GlyphPage,
    /// The two-letter code the settings row draws.
    ///
    /// It is deliberately ASCII: the row is painted in whichever font is
    /// currently loaded, and no recovered atlas can spell every endonym. It is
    /// deliberately *lowercase* too, because the recovered rows are: every
    /// recovered atlas draws its lowercase run as small capitals, so an
    /// uppercase code stands a head taller than every other value on the
    /// screen.
    pub code: &'static str,
    /// The archive the pack was read from, for provenance in exporters and
    /// diagnostics.
    pub source_archive: &'static str,
}

/// Every recovered language, Russian first.
///
/// Russian leads because it is the canonical baseline the bundle is built
/// from and the pack the bundle's root `d` carries. Which language a fresh
/// profile *opens* in is a separate, presentation-side question that
/// [`crate::DEFAULT_LOCALE`] answers, and which languages the settings row
/// offers is [`crate::FONT_LOCALES`]; neither changes what this ledger is for.
pub const RECOVERED_LOCALES: [RecoveredLocale; 3] = [
    RecoveredLocale {
        tag: "ru",
        data_pack: "d",
        page: stalker_formats::text::GlyphPage::Russian,
        code: "ru",
        source_archive: "nokia-n70_ru.jar",
    },
    RecoveredLocale {
        tag: "en",
        data_pack: "locales/en/d",
        page: stalker_formats::text::GlyphPage::English,
        code: "en",
        source_archive: "nokia-6630_en.jar",
    },
    RecoveredLocale {
        tag: "cz",
        data_pack: "locales/cz/d",
        page: stalker_formats::text::GlyphPage::Czech,
        code: "cz",
        source_archive: "nokia-n70_cz.jar",
    },
];

/// The recovered locale with this tag.
pub fn recovered_locale(tag: &str) -> Option<&'static RecoveredLocale> {
    RECOVERED_LOCALES.iter().find(|locale| locale.tag == tag)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{n70_localization_registry, pseudo_localize};
    use std::collections::BTreeSet;

    /// Undoes the Fluent string literals the catalogs use to carry characters
    /// the pattern syntax would otherwise eat: the escaped dollar sign, a
    /// leading `#`, trimmed edge whitespace, and the empty value of slot 101.
    fn rendered(raw: &str) -> String {
        let mut text = String::with_capacity(raw.len());
        let mut rest = raw;
        while let Some(start) = rest.find("{\"") {
            text.push_str(&rest[..start]);
            let literal = &rest[start + 2..];
            let end = literal.find("\"}").expect("string literals are closed");
            let body = &literal[..end];
            if let Some(hex) = body.strip_prefix("\\u") {
                let code = u32::from_str_radix(hex, 16).expect("valid escape");
                text.push(char::from_u32(code).expect("valid scalar"));
            } else {
                text.push_str(body);
            }
            rest = &literal[end + 2..];
        }
        text.push_str(rest);
        text
    }

    fn catalogs() -> Vec<(LocaleSource, LocaleCatalog)> {
        LOCALE_SOURCES
            .iter()
            .map(|source| {
                let catalog = locale_catalog(source)
                    .unwrap_or_else(|error| panic!("{}: {error}", source.locale));
                (*source, catalog)
            })
            .collect()
    }

    #[test]
    fn every_catalog_covers_the_whole_n70_ledger() {
        let registry = n70_localization_registry();
        for (source, catalog) in catalogs() {
            let report = catalog.validate(&registry);
            assert!(
                report.is_complete(),
                "{}: {} missing, {} stale, {} incompatible",
                source.locale,
                report.missing.len(),
                report.stale.len(),
                report.incompatible.len()
            );
            assert_eq!(report.translated, registry.len());
        }
    }

    #[test]
    fn the_release_catalog_verifies_and_the_drafts_stay_unreviewed() {
        let registry = n70_localization_registry();
        let catalogs = n70_locale_catalogs().unwrap();
        for source in &LOCALE_SOURCES {
            let catalog = catalogs.catalog(source.locale).expect("catalog present");
            assert_eq!(catalog.state, source.state);
            assert!(catalog.verify_release(&registry).unwrap().is_complete());
        }
        assert_eq!(
            catalogs.reviewed_locales(&registry).collect::<Vec<_>>(),
            ["ru"],
            "reviewed releases only; be, pl and uk are drafts"
        );
        // Offering a language to the player and having reviewed its text are
        // separate facts, and the settings row now offers all three drafts.
        // The distinction has to survive that, so it is asserted from both
        // sides rather than left implied.
        for tag in ["be", "pl", "uk"] {
            let locale = crate::font_locale(tag).expect("a face is cut for this language");
            assert!(!locale.reviewed(), "{tag} is an unreviewed draft");
        }
        assert!(crate::font_locale("ru").expect("the baseline").reviewed());
    }

    #[test]
    fn formatting_and_pseudo_localization_work_for_every_message() {
        let registry = n70_localization_registry();
        let arguments = std::collections::BTreeMap::new();
        for (source, catalog) in catalogs() {
            for (key, _) in registry.iter() {
                let formatted = catalog
                    .format(key, &arguments)
                    .unwrap_or_else(|error| panic!("{} {key}: {error}", source.locale));
                assert!(
                    pseudo_localize(&formatted).len() >= formatted.len(),
                    "{} {key} does not survive pseudo-localization",
                    source.locale
                );
            }
        }
    }

    /// Every character a recovered atlas can draw, straight off the code page
    /// `stalker-formats` owns. Space and newline are the two text-table
    /// sentinels rather than atlas cells.
    fn font_characters(page: stalker_formats::text::GlyphPage) -> BTreeSet<char> {
        page.readings()
            .map(|(_, character)| character)
            .chain([' ', '\n'])
            .collect()
    }

    fn characters(
        catalog: &LocaleCatalog,
        registry: &crate::LocalizationRegistry,
    ) -> BTreeSet<char> {
        registry
            .iter()
            .flat_map(|(key, _)| {
                rendered(catalog.message(key).expect("message present"))
                    .chars()
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The glyph-coverage audit for the draft locales.
    ///
    /// This measures the *recovered* pages, which is the problem statement
    /// rather than the answer: the recovered bitmap font was drawn for
    /// Russian, so every draft contains characters it has no cell for. The
    /// answer is [`crate::generate_font_pack`], which cuts a whole new face
    /// per language rather than patching an atlas, and the counts below are
    /// what it has to cover.
    ///
    /// The gaps fall into two classes:
    ///
    ///   * `І` and `і` are missing only as *codepoints*. The atlas already
    ///     carries Latin `I` (glyph 18) and `i` (glyph 44), which are the same
    ///     one-pixel bars at capital and x-height, so a code-page remap covers
    ///     them with no new artwork.
    ///   * `Ў ў Є є Ї ї ґ` have no cell of their own. `Ў`/`ў` are `У`/`у` plus
    ///     the breve the atlas already draws on `Й`/`й`, and `Є`/`є` are `Э`/`э`
    ///     mirrored, so their pixels are recovered even though their cells are
    ///     new. `Ї`/`ї` are the one pair drawn from rules: the recovered `I`
    ///     and `i` are single-pixel bars with nowhere to put two dots, so a
    ///     wider cell is cut with the dots on the recovered diaeresis row.
    ///
    /// Polish is the widest gap and the only one a second recovered atlas
    /// narrows. The Czech build's page draws `ó`/`Ó` - the one accent the two
    /// alphabets share - and nothing else Polish needs: `ą ę` are ogonek
    /// letters, `ł` is a stroked `l`, and `ć ń ś ź` are acute-accented
    /// consonants no recovered atlas carries, while `ż` is a dot above rather
    /// than the Czech caron of `ž`. Eight letters therefore need artwork under
    /// either page, and the Czech page is where the acute and the caron that
    /// place them are recovered from.
    ///
    /// Counts as of this commit: Belarusian needs `і` 767 times, `ў` 330,
    /// `І` 42, `Ў` 2; Ukrainian needs `і` 1045, `є` 129, `ї` 70, `І` 41,
    /// `ґ` 2, `Ї` 1; Polish needs 1,556 accented letters over the 395 slots -
    /// `ł` 347, `ę` 304, `ż` 187, `ó` 182, `ś` 176, `ą` 157, `ć` 139, `ź` 33,
    /// `ń` 13, `Ż` 7, and `Ą Ł Ś` 3 each, `Ó Ź` once each - of which the Czech
    /// page covers the 183 `ó`/`Ó`.
    #[test]
    fn draft_locales_report_the_characters_the_n70_font_cannot_draw() {
        use stalker_formats::text::GlyphPage;
        let registry = n70_localization_registry();
        let catalogs = catalogs();
        let uncovered = |locale: &str, page: GlyphPage| -> Vec<char> {
            let font = font_characters(page);
            let catalog = &catalogs
                .iter()
                .find(|(source, _)| source.locale == locale)
                .expect("catalog")
                .1;
            characters(catalog, &registry)
                .difference(&font)
                .copied()
                .collect()
        };
        assert!(
            uncovered("ru", GlyphPage::Russian).is_empty(),
            "the baseline is what the font draws"
        );
        assert_eq!(uncovered("be", GlyphPage::Russian), ['І', 'Ў', 'і', 'ў']);
        assert_eq!(
            uncovered("uk", GlyphPage::Russian),
            ['І', 'Ї', 'є', 'і', 'ї', 'ґ']
        );
        // Polish is the one draft whose gap a second recovered atlas narrows,
        // and only by one letter in each case: `ó`/`Ó` are the sole accents
        // the Polish and Czech alphabets share.
        assert_eq!(
            uncovered("pl", GlyphPage::Russian),
            [
                'Ó', 'ó', 'Ą', 'ą', 'ć', 'ę', 'Ł', 'ł', 'ń', 'Ś', 'ś', 'Ź', 'ź', 'Ż', 'ż'
            ]
        );
        assert_eq!(
            uncovered("pl", GlyphPage::Czech),
            ['Ą', 'ą', 'ć', 'ę', 'Ł', 'ł', 'ń', 'Ś', 'ś', 'Ź', 'ź', 'Ż', 'ż']
        );
        // English is the one release-shaped language a recovered atlas draws
        // outright, which is why the selector can offer it without artwork.
        assert!(GlyphPage::English.uncovered("Save the game").is_empty());
    }

    /// The reviewed Russian catalog, re-encoded into the shipped glyph runs.
    ///
    /// `ru.ftl` is the decoded reading of the N70 text table, so encoding it
    /// back through `GlyphPage::Russian` has to reproduce the archive's bytes
    /// slot for slot. This is the gate on the *Cyrillic* half of the page:
    /// decoding reports the Latin primary of a shared cell, so nothing else
    /// notices if two homoglyph readings swap places, while this fails the
    /// moment `К` and `М` (or any other pair) address the wrong cell.
    #[test]
    fn the_reviewed_russian_catalog_re_encodes_to_the_shipped_glyphs() {
        use stalker_formats::text::GlyphPage;
        let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../_originals/nokia-n70_ru.jar");
        let Ok(bytes) = std::fs::read(&path) else {
            return; // original archives are intentionally not distributed
        };
        let content = crate::ContentDatabase::import_jar(&bytes).expect("the N70 archive imports");
        let pack = stalker_formats::data_pack::parse(
            content.asset("d").expect("the archive ships `d`").bytes(),
        )
        .expect("the data pack parses");

        let registry = n70_localization_registry();
        let catalog = locale_catalog(
            LOCALE_SOURCES
                .iter()
                .find(|source| source.locale == "ru")
                .expect("the Russian catalog"),
        )
        .expect("the Russian catalog parses");

        let mut checked = 0;
        for (key, _) in registry.iter() {
            let slot = crate::localization::legacy_slot(key).expect("ledger keys carry a slot");
            // `format` is the Fluent path, not the raw source: it resolves the
            // catalog's string literals and applies Fluent's own block-value
            // rules (the leading newline and the common indent of a multi-line
            // message are structure, not text).
            let text = catalog
                .format(key, &std::collections::BTreeMap::new())
                .unwrap_or_else(|error| panic!("slot {slot}: {error}"));
            let encoded = GlyphPage::Russian
                .encode(&text)
                .unwrap_or_else(|character| panic!("slot {slot}: {character:?} has no cell"));
            assert_eq!(
                encoded,
                pack.text.entry(slot).expect("slot present"),
                "slot {slot} ({text:?}) does not re-encode to the shipped run"
            );
            checked += 1;
        }
        assert_eq!(checked, registry.len());
    }
}
