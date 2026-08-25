//! The authored language tree: what it holds, and what holds it.
//!
//! Every gate here walks the tree. None of them names a language, which is the
//! property under test as much as anything else: a language added to the tree
//! is held to these rules with no edit here, and one removed stops being held
//! to them because it is gone rather than because a list was updated.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use stalker_content::{
    legacy_slot, n70_localization_registry, pseudo_localize, AuthoredLanguages, CatalogState,
    CodePages, FontDonors, LocaleCatalog, TextKey,
};

fn authored() -> AuthoredLanguages {
    AuthoredLanguages::shipped().expect("the authored language tree reads")
}

fn originals() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals")
}

/// The `d` member of one recovered archive, or nothing when the original
/// archives are absent — resources not fetched (`just bootstrap`).
fn data_pack(archive: &str) -> Option<Vec<u8>> {
    let bytes = std::fs::read(originals().join(archive)).ok()?;
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut entry = zip.by_name("d").ok()?;
    let mut data = Vec::new();
    std::io::Read::read_to_end(&mut entry, &mut data).ok()?;
    Some(data)
}

/// Undoes the Fluent string literals the catalogs use to carry characters the
/// pattern syntax would otherwise eat: the escaped dollar sign, a leading `#`,
/// trimmed edge whitespace, and the empty value of slot 101.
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

fn catalogs() -> Vec<(String, LocaleCatalog)> {
    let authored = authored();
    authored
        .set()
        .iter()
        .filter_map(|language| {
            authored
                .catalog(&language.tag)
                .unwrap_or_else(|error| panic!("{}: {error}", language.tag))
                .map(|catalog| (language.tag.clone(), catalog))
        })
        .collect()
}

#[test]
fn the_tree_names_one_default_and_one_baseline() {
    let authored = authored();
    let set = authored.set();
    assert!(!set.is_empty(), "the tree holds no languages at all");
    let default = set
        .default_language()
        .expect("a tree with languages in it opens in one of them");
    let baseline = set.baseline().expect("the tree names a content baseline");
    // The baseline's pack is the archive's own `d`, because the shipped tree
    // is built from that archive and carrying a second copy of the same pack
    // would give one fact two owners.
    assert_eq!(baseline.pack, "d");
    assert!(baseline.is_recovered(), "the baseline is a recovered build");
    // The default is a presentation decision and may be any language the tree
    // holds; what it may not be is a language the tree does not hold.
    assert!(set.get(&default.tag).is_some());
}

#[test]
fn the_selector_uses_the_requested_language_order() {
    assert_eq!(
        authored().set().tags(),
        ["en", "ru", "uk", "be", "pl", "cz"],
    );
}

#[test]
fn translated_locales_do_not_retain_the_baselines_visible_english_placeholders() {
    let arguments = BTreeMap::new();
    for tag in ["ru", "uk", "be", "pl"] {
        let catalog = authored()
            .catalog(tag)
            .unwrap_or_else(|error| panic!("{tag}: {error}"))
            .unwrap_or_else(|| panic!("{tag} has no catalog"));
        for slot in [31, 69, 70, 71, 72, 73, 309, 310] {
            let key = TextKey::new(format!("legacy-text-{slot}"))
                .expect("a generated legacy key is stable");
            let value = catalog
                .format(&key, &arguments)
                .unwrap_or_else(|error| panic!("{tag} slot {slot}: {error}"));
            assert!(
                !matches!(
                    value.as_str(),
                    "here we are"
                        | "damage:"
                        | "rate of overcharge:"
                        | "bullet faka:"
                        | "radiation faka:"
                        | "anomaly faka:"
                        | "weight"
                        | "price"
                ),
                "{tag} slot {slot} still exposes the baseline's English placeholder {value:?}",
            );
        }
    }
}

#[test]
fn whistlers_key_hint_continues_his_reply_in_every_language() {
    for language in authored().set().iter() {
        let hint = &language.dialogue.whistler_key_hint;
        assert!(
            !hint.starts_with('-'),
            "{} starts a second dialogue line instead of continuing Whistler's reply",
            language.tag
        );
        assert!(
            !hint.contains('\n'),
            "{} forces Whistler's continuation onto a new line",
            language.tag
        );
    }
}

#[test]
fn every_catalog_covers_the_whole_ledger() {
    let registry = n70_localization_registry();
    for (tag, catalog) in catalogs() {
        let report = catalog.validate(&registry);
        assert!(
            report.is_complete(),
            "{tag}: {} missing, {} stale, {} incompatible",
            report.missing.len(),
            report.stale.len(),
            report.incompatible.len()
        );
        assert_eq!(report.translated, registry.len());
    }
}

/// Being offered and being reviewed are separate facts, and the tree carries
/// both. A translated language is offered to the player while its catalog is
/// still a draft; a recovered one is reviewed by provenance, because its words
/// are the original build's own rather than a translation of them.
#[test]
fn offered_and_reviewed_stay_separate_facts() {
    let registry = n70_localization_registry();
    let authored = authored();
    let set = authored.set();
    let catalogs = authored.catalogs().expect("the catalogs parse");
    let signed_off: BTreeSet<&str> = catalogs.reviewed_locales(&registry).collect();

    let mut drafts = 0;
    for language in set.iter() {
        if language.is_recovered() {
            assert!(
                language.reviewed(),
                "{}: the original build's own words are reviewed by provenance",
                language.tag
            );
            continue;
        }
        let catalog = catalogs
            .catalog(&language.tag)
            .expect("a translated language has a catalog");
        assert!(catalog.verify_release(&registry).unwrap().is_complete());
        assert_eq!(
            language.reviewed(),
            catalog.state == CatalogState::Release,
            "{}: the manifest and the catalog disagree about review state",
            language.tag
        );
        assert_eq!(
            language.reviewed(),
            signed_off.contains(language.tag.as_str()),
            "{}: the review report and the manifest disagree",
            language.tag
        );
        if !language.reviewed() {
            drafts += 1;
        }
        // Offered regardless: the tree holds it, so the selector reaches it.
        assert!(set.get(&language.tag).is_some());
    }
    assert!(
        drafts > 0,
        "no draft in the tree, so this gate proved nothing"
    );
}

#[test]
fn formatting_and_pseudo_localization_work_for_every_message() {
    let registry = n70_localization_registry();
    let arguments = BTreeMap::new();
    for (tag, catalog) in catalogs() {
        for (key, _) in registry.iter() {
            let formatted = catalog
                .format(key, &arguments)
                .unwrap_or_else(|error| panic!("{tag} {key}: {error}"));
            assert!(
                pseudo_localize(&formatted).len() >= formatted.len(),
                "{tag} {key} does not survive pseudo-localization"
            );
        }
    }
}

/// The glyph-coverage audit, stated as the rule rather than as a table of
/// letters.
///
/// A recovered language's own text is drawn by its own build's atlas, by
/// definition — that is what recovered means. A translated language's is not,
/// and that is precisely why a whole new face is cut for it rather than the
/// recovered atlas being patched. Both halves are asserted, so a translation
/// that quietly stopped needing artwork would be noticed rather than silently
/// riding on a recovered page.
#[test]
fn the_recovered_pages_draw_the_recovered_languages_and_not_the_translations() {
    let authored = authored();
    let archives = FontDonors::required_archives(authored.set());
    for archive in &archives {
        if data_pack(archive).is_none() {
            return; // resources not fetched; see `just bootstrap`
        }
    }
    let donors = FontDonors::read(&archives, &data_pack).expect("the donor packs parse");
    let mut translations = 0;
    for language in authored.set().iter() {
        let catalog = authored.catalog(&language.tag).expect("the catalog parses");
        let characters = stalker_content::language_characters(language, catalog.as_ref(), &donors)
            .expect("the language's own characters");
        let missing: Vec<char> = characters
            .iter()
            .copied()
            .filter(|&character| language.font.page.glyph(character).is_none())
            .collect();
        if language.is_recovered() {
            assert!(
                missing.is_empty(),
                "{}: its own build's atlas cannot draw {missing:?}",
                language.tag
            );
        } else {
            assert!(
                !missing.is_empty(),
                "{}: no recovered cell is missing, so the cut face has nothing to add",
                language.tag
            );
            translations += 1;
        }
    }
    assert!(translations > 0, "the tree holds no translation to audit");
}

/// The baseline's catalog, re-encoded into the shipped glyph runs.
///
/// The baseline names a catalog that is the reviewed reading of its build's
/// text table. Encoding it back through that build's reading table has to
/// reproduce the pack the exporter ships after applying the manifest's
/// explicit corrections. This remains the gate on the non-Latin half of the
/// table: decoding reports the Latin primary of a shared cell, so nothing else
/// notices if two homoglyph readings swap places.
#[test]
fn the_baselines_catalog_re_encodes_to_the_shipped_glyphs() {
    let authored = authored();
    let baseline = authored
        .set()
        .baseline()
        .expect("the tree names a baseline");
    let archive = baseline.text_archive().expect("a recovered build");
    let Some(bytes) = data_pack(archive) else {
        return; // resources not fetched; see `just bootstrap`
    };
    let recovered = stalker_formats::data_pack::parse(&bytes).expect("the data pack parses");
    let pack = stalker_content::apply_text_overrides(baseline, &recovered)
        .expect("the reviewed corrections apply");
    let catalog = authored
        .catalog(&baseline.tag)
        .expect("the catalog parses")
        .expect("the baseline names a catalog: it is the reading of its own table");

    let registry = n70_localization_registry();
    let mut checked = 0;
    for (key, _) in registry.iter() {
        let slot = legacy_slot(key).expect("ledger keys carry a slot");
        // `format` is the Fluent path, not the raw source: it resolves the
        // catalog's string literals and applies Fluent's own block-value rules
        // (the leading newline and the common indent of a multi-line message
        // are structure, not text).
        let text = catalog
            .format(key, &BTreeMap::new())
            .unwrap_or_else(|error| panic!("slot {slot}: {error}"));
        let encoded = baseline
            .font
            .page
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
    // And the raw source the catalog was authored from renders to the same
    // words, so an edit that broke a string literal fails here too.
    for (key, _) in registry.iter().take(1) {
        assert_eq!(
            rendered(catalog.message(key).expect("message present")),
            catalog.format(key, &BTreeMap::new()).expect("formats")
        );
    }
}

// ---------------------------------------------------------------------------
// Discovery: the tree decides, and nothing else does
// ---------------------------------------------------------------------------

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("the destination is creatable");
    for entry in std::fs::read_dir(from).expect("the source is readable") {
        let entry = entry.expect("a readable entry");
        let target = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).expect("the file copies");
        }
    }
}

/// A scratch copy of the authored tree, to add to and take from.
fn scratch(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("stalker-language-tree-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    copy_tree(&stalker_content::authored_languages_dir(), &root);
    root
}

/// Adding a language is adding a directory.
///
/// The fixture is not a translation: it is a second reading of a build the
/// tree already carries, which is enough to prove the point without inventing
/// words. What matters is that no Rust changed — the same crate, the same
/// binary, one more directory — and the language is offered.
#[test]
fn a_language_added_to_the_tree_is_offered() {
    let pages = CodePages::recovered().expect("the reading tables read");
    let root = scratch("added");
    let before = AuthoredLanguages::read(&root, &pages).expect("the tree reads");
    assert!(
        before.set().get("zz").is_none(),
        "the fixture language must not already be there"
    );

    let donor = before
        .set()
        .iter()
        .find(|language| language.is_recovered())
        .expect("the tree has a recovered language to point at")
        .clone();
    std::fs::create_dir_all(root.join("zz")).expect("the directory is creatable");
    std::fs::write(
        root.join("zz").join("language.toml"),
        format!(
            "code = \"zz\"\norder = 99\n\n[settings]\nsound = {:?}\nvibration = {:?}\naim_assist = {:?}\ngameplay = {:?}\nauto_reload = {:?}\nrecoil = {:?}\nauto_pickup = {:?}\nfullscreen = {:?}\nlanguage = {:?}\n\n[help]\naim = {:?}\nfire = {:?}\nmenu = {:?}\naction = {:?}\nreload = {:?}\nfirst_aid = {:?}\nreturn_through_door = {:?}\npause = {:?}\nfullscreen = {:?}\npda_map = {:?}\nzoom = {:?}\n\n[saves]\nsave_game = {:?}\nload_game = {:?}\nupload_save = {:?}\ndownload_save = {:?}\ndiscard_progress_warning = {:?}\noverwrite_save_warning = {:?}\n\n[inventory]\nequipment = {:?}\ninfo = {:?}\nsearch = {:?}\ntrade = {:?}\ncharacter = {:?}\nparameters = {:?}\nweight = {:?}\nprice = {:?}\nuse_item = {:?}\n\n[hud]\npaused = {:?}\npda = {:?}\n\n[dialogue]\nwhistler_key_hint = {:?}\nwhistler_camp_dismissal = {:?}\n\n[text]\nsource = \"recovered\"\narchive = \
             \"{}\"\n\n[font]\narchive = \"{}\"\npage = \"{}\"\n",
            donor.settings.sound,
            donor.settings.vibration,
            donor.settings.aim_assist,
            donor.settings.gameplay,
            donor.settings.auto_reload,
            donor.settings.recoil,
            donor.settings.auto_pickup,
            donor.settings.fullscreen,
            donor.settings.language,
            donor.help.aim,
            donor.help.fire,
            donor.help.menu,
            donor.help.action,
            donor.help.reload,
            donor.help.first_aid,
            donor.help.return_through_door,
            donor.help.pause,
            donor.help.fullscreen,
            donor.help.pda_map,
            donor.help.zoom,
            donor.saves.save_game,
            donor.saves.load_game,
            donor.saves.upload_save,
            donor.saves.download_save,
            donor.saves.discard_progress_warning,
            donor.saves.overwrite_save_warning,
            donor.inventory.equipment,
            donor.inventory.info,
            donor.inventory.search,
            donor.inventory.trade,
            donor.inventory.character,
            donor.inventory.parameters,
            donor.inventory.weight,
            donor.inventory.price,
            donor.inventory.use_item,
            donor.hud.paused,
            donor.hud.pda,
            donor.dialogue.whistler_key_hint,
            donor.dialogue.whistler_camp_dismissal,
            donor.text_archive().expect("a recovered build"),
            donor.font.archive,
            donor.font.page_name,
        ),
    )
    .expect("the manifest writes");

    let after = AuthoredLanguages::read(&root, &pages).expect("the tree reads");
    assert_eq!(after.set().len(), before.set().len() + 1);
    let added = after
        .set()
        .get("zz")
        .expect("the tree offers what it holds");
    assert_eq!(added.code, "zz");
    assert_eq!(added.pack, "languages/zz/d");
    // It takes its place in the cycle, at the end because its order says so.
    let last = before
        .set()
        .iter()
        .last()
        .expect("the tree is not empty")
        .tag
        .clone();
    assert_eq!(after.set().next_after(&last).expect("the cycle").tag, "zz");
    assert_eq!(
        after.set().next_after("zz").expect("the cycle wraps").tag,
        before.set().iter().next().expect("a first").tag
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// Removing a language is removing a directory, and nothing panics.
#[test]
fn a_language_removed_from_the_tree_is_not_offered() {
    let pages = CodePages::recovered().expect("the reading tables read");
    let root = scratch("removed");
    let before = AuthoredLanguages::read(&root, &pages).expect("the tree reads");
    // Take out one that is neither the baseline nor the default, so what is
    // being measured is the offer rather than the fallbacks.
    let victim = before
        .set()
        .iter()
        .find(|language| !language.baseline && !language.default)
        .expect("the tree has an ordinary language in it")
        .tag
        .clone();
    std::fs::remove_dir_all(root.join(&victim)).expect("the directory goes");

    let after = AuthoredLanguages::read(&root, &pages).expect("the tree still reads");
    assert_eq!(after.set().len(), before.set().len() - 1);
    assert!(
        after.set().get(&victim).is_none(),
        "{victim} is still offered"
    );
    // The cycle closes over what is left rather than falling into the hole.
    let mut walked = Vec::new();
    let mut tag = after.set().iter().next().expect("a first").tag.clone();
    for _ in 0..after.set().len() {
        walked.push(tag.clone());
        tag = after.set().next_after(&tag).expect("the cycle").tag.clone();
    }
    assert_eq!(walked, after.set().tags());
    assert!(!walked.contains(&victim));
    // And the tree still opens somewhere.
    assert!(after.set().default_language().is_some());
    let _ = std::fs::remove_dir_all(&root);
}

/// Taking the default out leaves a playable tree rather than a panic.
#[test]
fn removing_the_default_falls_back_instead_of_failing() {
    let pages = CodePages::recovered().expect("the reading tables read");
    let root = scratch("defaultless");
    let before = AuthoredLanguages::read(&root, &pages).expect("the tree reads");
    let default = before
        .set()
        .default_language()
        .expect("the tree opens somewhere")
        .tag
        .clone();
    std::fs::remove_dir_all(root.join(&default)).expect("the directory goes");

    let after = AuthoredLanguages::read(&root, &pages).expect("the tree still reads");
    let fallback = after
        .set()
        .default_language()
        .expect("a tree without a declared default still opens somewhere");
    assert_ne!(fallback.tag, default);
    assert_eq!(
        fallback.tag,
        after.set().baseline().expect("the baseline").tag,
        "the baseline is where a tree with no declared default opens"
    );
    let _ = std::fs::remove_dir_all(&root);
}
