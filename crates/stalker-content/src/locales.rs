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
//! speaker has signed the text off yet, which is why
//! [`crate::LocalizationSet::player_locales`] hides it from the player-facing
//! selector.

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
/// the reference the other catalogs translate; `be` and `uk` are machine
/// translations of it awaiting review.
pub const LOCALE_SOURCES: [LocaleSource; 3] = [
    LocaleSource {
        locale: "be",
        state: CatalogState::Draft,
        source: include_str!("../locales/be.ftl"),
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
    fn the_release_catalog_verifies_and_drafts_stay_out_of_the_selector() {
        let registry = n70_localization_registry();
        let catalogs = n70_locale_catalogs().unwrap();
        for source in &LOCALE_SOURCES {
            let catalog = catalogs.catalog(source.locale).expect("catalog present");
            assert_eq!(catalog.state, source.state);
            assert!(catalog.verify_release(&registry).unwrap().is_complete());
        }
        assert_eq!(
            catalogs.player_locales(&registry).collect::<Vec<_>>(),
            ["ru"],
            "reviewed releases only; be and uk are drafts"
        );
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

    /// Glyphs 78-117 of the recovered N70 atlas, in index order: the Cyrillic
    /// letters with no Latin-shaped homoglyph in the shared basic page. The
    /// asymmetry is real - uppercase `П` needs its own glyph while lowercase
    /// `п` reuses Latin `n`, and lowercase `т` needs its own while uppercase
    /// `Т` reuses Latin `T`.
    const N70_CYRILLIC_PAGE: &str = "БГДЁЖЗИЙЛПФЦЧЩЪЫЬЭЮЯбгдёжзийлтфцчщъыьэюя";

    /// The Cyrillic readings of the Latin-shaped glyphs in the basic page: the
    /// Russian build spells these letters with the very same atlas cells the
    /// English build uses for Latin, which is why the two builds ship a
    /// byte-identical font.
    const N70_CYRILLIC_HOMOGLYPHS: &str = "АВЕКМНОРСТУХШавекмнопрсухш";

    /// Every character the recovered Russian atlas can draw.
    ///
    /// Glyphs 0-77 come from the shared basic page owned by `stalker-formats`;
    /// digits `0` and `5` have no cells of their own and borrow the `o` and `s`
    /// shapes, which is why they are added here rather than living in that
    /// table.
    fn n70_font_characters() -> BTreeSet<char> {
        stalker_formats::text::BASIC_GLYPHS
            .iter()
            .map(|byte| char::from(*byte))
            .chain(N70_CYRILLIC_PAGE.chars())
            .chain(N70_CYRILLIC_HOMOGLYPHS.chars())
            .chain(['0', '5', ' ', '\n'])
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
    /// The recovered bitmap font was drawn for Russian, so both drafts contain
    /// characters it has no cell for. They fall into two classes:
    ///
    ///   * `І` and `і` are missing only as *codepoints*. The atlas already
    ///     carries Latin `I` (glyph 18) and `i` (glyph 44), which are the same
    ///     one-pixel bars at capital and x-height, so a code-page remap covers
    ///     them with no new artwork.
    ///   * `Ў ў Є є Ї ї ґ` have no reusable shape. `Ў`/`ў` would be `У`/`у`
    ///     plus the breve the atlas already draws on `Й`/`й`, and `Ї`/`ї` would
    ///     be the `i` bar plus the diaeresis it already draws on `Ё`/`ё`, but
    ///     both are composites the format cannot express - the atlas stores flat
    ///     rectangles. `Є`/`є` and `Ґ`/`ґ` are new shapes outright.
    ///
    /// Neither draft renders today with the original font. Counts as of this
    /// commit: Belarusian needs `і` 767 times, `ў` 330, `І` 42, `Ў` 2;
    /// Ukrainian needs `і` 1045, `є` 129, `ї` 70, `І` 41, `ґ` 2, `Ї` 1.
    /// The Czech atlas is Latin-only and adds nothing usable here; it carries
    /// the same `i`/`I` bars the Russian one already has.
    #[test]
    fn draft_locales_report_the_characters_the_n70_font_cannot_draw() {
        let registry = n70_localization_registry();
        let font = n70_font_characters();
        let catalogs = catalogs();
        let uncovered = |locale: &str| -> Vec<char> {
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
            uncovered("ru").is_empty(),
            "the baseline is what the font draws"
        );
        assert_eq!(uncovered("be"), ['І', 'Ў', 'і', 'ў']);
        assert_eq!(uncovered("uk"), ['І', 'Ї', 'є', 'і', 'ї', 'ґ']);
    }
}
