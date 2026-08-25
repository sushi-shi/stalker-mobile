//! Corpus evidence for the play packaging profile.
//!
//! The profile's rule is that the tree carries exactly the members the engine
//! reads to run the game. That is two claims and both need proving: nothing
//! the engine needs is missing (or the site ships a page that cannot start),
//! and nothing else is present (or the site ships the research corpus and the
//! 2007 program under a different name).
//!
//! The second thing proved here is that the languages are content. The tree
//! the exporter reads decides what the game offers; nothing in this file names
//! a language, and the last two gates add one and take one away to show that
//! the offer follows the directory rather than a list in Rust.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use stalker_content::{AuthoredLanguages, CodePages};
use stalker_play_export::{build_tree, build_tree_from, is_runtime_member, PlayTree};

fn authored() -> AuthoredLanguages {
    AuthoredLanguages::shipped().expect("the authored language tree reads")
}

fn originals() -> Option<PathBuf> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals");
    let archive = stalker_play_export::baseline_archive(authored().set())
        .expect("the tree names a baseline")
        .to_owned();
    path.join(archive).is_file().then_some(path)
}

/// The tree runs the game: the browser's own import path, the presentation
/// pack, and a real campaign built on the level the recovered new-game flow
/// opens.
#[test]
fn the_tree_boots_a_campaign_in_l0s0() {
    let Some(originals) = originals() else {
        return; // resources not fetched; see `just bootstrap`
    };
    let built = build_tree(&originals).expect("the tree builds");
    let content = std::sync::Arc::new(
        stalker_content::ContentDatabase::import_members(built.members.clone())
            .expect("the tree imports"),
    );
    assert_eq!(
        content.level_ids().count(),
        23,
        "all seventeen campaign levels and six encounter maps ship"
    );
    stalker_present::pack::ChromePack::from_content(&content).expect("the chrome pack loads");

    let level = stalker_engine::locations::new_game_level();
    assert_eq!(
        level.as_str(),
        "levels/l0",
        "l0s0 is where a campaign opens"
    );
    assert_eq!(built.manifest.new_game_level, level.as_str());
    let mut session = stalker_engine::GameSession::new(
        std::sync::Arc::clone(&content),
        stalker_engine::GameConfig::default(),
    )
    .expect("the session starts");
    session.load_level(&level).expect("l0 loads from the tree");
    let snapshot = session.snapshot();
    assert!(
        snapshot.gameplay.is_some(),
        "a fresh campaign has a live world"
    );
}

/// The English continue row is an authored correction to recovered slot 22.
/// It must be inside the shipped pack, not a browser-only label layered over
/// another locale's ordinary renderer.
#[test]
fn english_continue_row_says_load_save_inside_its_pack() {
    let Some(originals) = originals() else {
        return;
    };
    let authored = authored();
    let english = authored.get("en").expect("English is offered");
    let built = build_tree(&originals).expect("the tree builds");
    let pack = stalker_formats::data_pack::parse(
        built
            .members
            .get(&english.pack)
            .expect("the English pack ships"),
    )
    .expect("the English pack parses");
    let label: String = pack
        .text
        .entry(22)
        .expect("legacy slot 22 exists")
        .iter()
        .map(|&glyph| match glyph {
            stalker_formats::text::SPACE_GLYPH => ' ',
            stalker_formats::text::NEWLINE_GLYPH => '\n',
            _ => english
                .font
                .page
                .character(glyph)
                .expect("the English page reads every label glyph"),
        })
        .collect();
    assert_eq!(label, "Load save");
}

/// Nothing is packed. Every member is a file the page can fetch on its own,
/// and the manifest is the listing that tells it what is there.
///
/// This is the whole point of the profile's shape: the game is not shipped as
/// a renamed archive that something has to unpack in memory before the first
/// frame.
#[test]
fn the_tree_is_loose_files_and_a_listing() {
    let Some(originals) = originals() else {
        return;
    };
    let built = build_tree(&originals).expect("the tree builds");
    assert_eq!(built.manifest.members.len(), built.members.len());
    for member in &built.manifest.members {
        let bytes = built
            .members
            .get(&member.path)
            .unwrap_or_else(|| panic!("the listing names {} and the tree has it", member.path));
        assert_eq!(bytes.len(), member.bytes, "{} size", member.path);
        assert_eq!(
            stalker_play_export::digest(bytes),
            member.sha256,
            "{} digest",
            member.path
        );
        assert!(
            !member.path.starts_with('/') && !member.path.contains(".."),
            "{} is not a safe relative path",
            member.path
        );
    }
    for name in built.members.keys() {
        assert!(
            !name.ends_with(".zip") && !name.ends_with(".jar"),
            "{name} is an archive, and the tree is meant to be unpacked"
        );
    }
    // The fingerprint the listing carries is the engine's own, so a page that
    // checked it would be checking the same thing the engine does.
    let content = stalker_content::ContentDatabase::import_members(built.members.clone())
        .expect("the tree imports");
    assert_eq!(
        content.fingerprint().to_string(),
        built.manifest.content_sha256
    );
}

/// The Sony archive is a tightly scoped artwork donor: only four bodies,
/// three matching weapon figures, their two action tables, and two lossless
/// browser-ready atlases enter the play tree.
#[test]
fn the_tree_carries_only_the_sony_character_port() {
    let Some(originals) = originals() else {
        return;
    };
    let built = build_tree(&originals).expect("the tree builds");
    let actual: Vec<&str> = built
        .members
        .keys()
        .filter(|name| name.starts_with(stalker_play_export::SONY_CHARACTER_ROOT))
        .map(String::as_str)
        .collect();
    let mut expected = stalker_play_export::SONY_CHARACTER_MEMBERS.to_vec();
    expected.sort_unstable();
    assert_eq!(actual, expected);
    assert!(actual.iter().all(|name| {
        !name.ends_with(".class") && !name.ends_with(".jar") && !name.ends_with(".bmp")
    }));
}

/// Normal packaged play replaces character artwork, while retaining the M3G
/// level profile and exact placement/component machinery.
#[test]
fn packaged_m3g_levels_select_the_sony_character_art() {
    let Some(originals) = originals() else {
        return;
    };
    let built = build_tree(&originals).expect("the tree builds");
    let content = std::sync::Arc::new(
        stalker_content::ContentDatabase::import_members(built.members).expect("the tree imports"),
    );
    let level = stalker_content::LevelId::new("levels/l0".to_owned()).unwrap();
    let session = stalker_engine::InspectionSession::open_level(content, &level)
        .expect("l0 inspection opens");
    let bundle = stalker_present::level::level_render_bundle(
        &session,
        stalker_scene::LevelRuntimeProfile::M3g,
    )
    .expect("the l0 render bundle builds");

    let character_assets: Vec<_> = bundle
        .assets
        .iter()
        .filter(|asset| {
            asset
                .model
                .starts_with(stalker_play_export::SONY_CHARACTER_ROOT)
        })
        .collect();
    assert!(!character_assets.is_empty());
    assert!(character_assets.iter().all(|asset| {
        asset.format == "mascot-character"
            && asset
                .animation
                .as_deref()
                .is_some_and(|name| name.ends_with(".mtra"))
            && asset.material_textures.iter().flatten().all(|name| {
                name.starts_with(stalker_play_export::SONY_CHARACTER_ROOT) && name.ends_with(".png")
            })
    }));
    assert!(bundle
        .manifest
        .sections
        .iter()
        .flat_map(|section| &section.enemies)
        .flat_map(|enemy| &enemy.components)
        .all(|component| component
            .model
            .name
            .starts_with(stalker_play_export::SONY_CHARACTER_ROOT)));
    assert!(bundle.manifest.sections.iter().all(|section| {
        section.player.as_ref().is_none_or(|player| {
            player.components.len() == 1
                && player.components[0].model.name == "ported/sony-k750/pers_stalker.mbac"
        })
    }));
}

/// The tree is game data. The 2007 Java program and the MIDlet manifest stay
/// in the research corpus, and that is most of what the profile drops.
#[test]
fn the_tree_leaves_the_original_program_behind() {
    let Some(originals) = originals() else {
        return;
    };
    let built = build_tree(&originals).expect("the tree builds");
    assert!(
        !built
            .members
            .keys()
            .any(|name| name.ends_with(".class") || name.to_uppercase().starts_with("META-INF/")),
        "the tree must not ship the original program"
    );
    assert!(
        built
            .dropped
            .iter()
            .filter(|name| name.ends_with(".class"))
            .count()
            >= 30,
        "the baseline archive's classes must be among the dropped members: {:?}",
        built.dropped
    );
    // Every dropped member is one the allowlist refuses, not an accident.
    for name in &built.dropped {
        assert!(
            !is_runtime_member(name),
            "{name} was dropped but is allowed"
        );
    }
    // And every member that shipped is one the allowlist admits, one of the
    // two documented browser-ready menu renders, or one the language tree
    // accounts for: a language's pack, a language's manifest, or a reading
    // table those manifests resolve against.
    let authored = authored();
    let mut expected: Vec<String> = Vec::new();
    // The authored data set the shipped game runs on.
    expected.push(stalker_content::DEFINITIONS_MEMBER.to_owned());
    for language in authored.set().iter() {
        expected.push(language.pack.clone());
        expected.push(language.manifest_member());
    }
    for name in &built.manifest.pages {
        expected.push(CodePages::member(name));
    }
    for language in &built.manifest.languages {
        assert!(
            built.manifest.pages.contains(&language.page),
            "{} names an unshipped reading table {}",
            language.tag,
            language.page
        );
    }
    for name in built.members.keys() {
        assert!(
            is_runtime_member(name)
                || stalker_play_export::is_preprocessed_audio_member(name)
                || stalker_play_export::is_pda_map_member(name)
                || expected.contains(name),
            "{name} shipped but is neither a runtime member, derived menu track, PDA map, nor part of the language tree"
        );
    }
    for name in &expected {
        assert!(built.members.contains_key(name), "{name} did not ship");
    }
}

/// The browser receives only compact Ogg derivatives. Menu variants remain
/// distinct, and every effect/special track follows the same boot pipeline.
#[test]
fn the_tree_carries_one_preprocessed_browser_audio_set() {
    let Some(originals) = originals() else {
        return;
    };
    let built = build_tree(&originals).expect("the tree builds");
    let n70 = built
        .members
        .get(stalker_play_export::MENU_AUDIO_MEMBERS[0])
        .expect("the N70 menu render ships");
    let sony = built
        .members
        .get(stalker_play_export::MENU_AUDIO_MEMBERS[1])
        .expect("the Sony Ericsson menu render ships");
    assert_ne!(n70, sony, "the recovered menu compositions differ");
    for name in stalker_play_export::MENU_AUDIO_MEMBERS {
        let member = built
            .manifest
            .members
            .iter()
            .find(|member| member.path == name)
            .expect("derived menu member is listed");
        assert!(member.boot, "{name} must reach the interactive menu");
        assert!(
            member.bytes > 80_000,
            "{name} regressed to a low-rate derivative that damages the synthesized timbre"
        );
        assert!(
            built.members[name].starts_with(b"OggS"),
            "{name} is an Ogg stream"
        );
    }
    let excerpt = built
        .manifest
        .members
        .iter()
        .find(|member| member.path == stalker_play_export::EASTER_EGG_AUDIO_MEMBER)
        .expect("the preprocessed hidden excerpt ships");
    assert!(excerpt.boot);
    assert!(built.members[&excerpt.path].starts_with(b"OggS"));
    assert!(
        excerpt.bytes > 75_000,
        "the full-band hidden recording must not regress to the damaged low-rate derivative"
    );
    for name in stalker_audio::browser::EFFECT_AUDIO_MEMBERS
        .into_iter()
        .chain(stalker_audio::browser::HAZARD_AUDIO_MEMBERS)
        .chain([stalker_audio::browser::DEATH_MUSIC_AUDIO_MEMBER])
    {
        let member = built
            .manifest
            .members
            .iter()
            .find(|member| member.path == name)
            .unwrap_or_else(|| panic!("{name} ships"));
        assert_eq!(
            member.boot,
            name != stalker_audio::browser::DEATH_MUSIC_AUDIO_MEMBER,
            "only the seven-minute ending track may follow the menu"
        );
        assert!(built.members[name].starts_with(b"OggS"), "{name} is Ogg");
    }
    for original in ["1.amr", "2.amr", "3.amr", "4.amr", "5.amr"] {
        assert!(!built.members.contains_key(original));
    }
}

/// A recovered language rides along as its build's `d` pack, with only its
/// reviewed text corrections applied.
///
/// "Recovered" is a fact in the manifest rather than a property of a tag, so
/// this walks the tree and holds every language that claims it.
#[test]
fn the_tree_carries_every_recovered_language_with_reviewed_corrections() {
    let Some(originals) = originals() else {
        return;
    };
    let built = build_tree(&originals).expect("the tree builds");
    let mut checked = 0;
    for language in &built.manifest.languages {
        if language.generated {
            continue;
        }
        let bytes = built
            .members
            .get(&language.pack)
            .unwrap_or_else(|| panic!("the tree carries {}", language.pack));
        assert_eq!(bytes.len(), language.bytes, "{} size", language.tag);
        assert_eq!(
            stalker_play_export::digest(bytes),
            language.sha256,
            "{} digest",
            language.tag
        );
        // Reproduce the export policy from the source archive: packs without
        // corrections stay byte-exact, while reviewed corrections are folded
        // into the ordinary legacy text table.
        let source = std::fs::read(originals.join(&language.source_archive)).unwrap();
        let mut source_zip = zip::ZipArchive::new(std::io::Cursor::new(source)).unwrap();
        let mut original = Vec::new();
        std::io::Read::read_to_end(&mut source_zip.by_name("d").unwrap(), &mut original).unwrap();
        let parsed = stalker_formats::data_pack::parse(&original).unwrap();
        let authored_language = stalker_content::AuthoredLanguages::shipped()
            .unwrap()
            .set()
            .get(&language.tag)
            .unwrap()
            .clone();
        let corrected = stalker_content::apply_text_overrides(&authored_language, &parsed).unwrap();
        let expected = stalker_formats::data_pack::write(&corrected);
        assert_eq!(
            bytes, &expected,
            "{} must ship only its reviewed `d` corrections",
            language.tag
        );
        assert!(
            language.reviewed,
            "{}: the original build's own words are reviewed by provenance",
            language.tag
        );
        checked += 1;
    }
    assert!(checked > 0, "the tree carries no recovered language");
}

/// The definitions member is the one discriminator between the two games.
///
/// The tree carries `definitions.toml` byte-for-byte from the authored
/// shipped source and a session over it runs the shipped balance; the raw
/// JAR carries none and runs the recovered set; stripping the member from
/// the tree falls back to exactly the recovered data — no flag anywhere. A
/// malformed member refuses to import instead of falling back.
#[test]
fn the_definitions_member_selects_the_shipped_game_and_its_absence_the_recovered() {
    let Some(originals) = originals() else {
        return;
    };
    let built = build_tree(&originals).expect("the tree builds");
    assert_eq!(
        built.members[stalker_content::DEFINITIONS_MEMBER],
        stalker_content::SHIPPED_DEFINITIONS_SOURCE.as_bytes(),
        "the member is the authored shipped source, verbatim"
    );

    use stalker_engine::items::{weapon_slot, EnemyArchetype};
    let content = stalker_content::ContentDatabase::import_members(built.members.clone())
        .expect("the tree imports");
    let shipped = stalker_engine::data::GameData::from_definitions(content.definitions())
        .expect("the shipped set converts");
    assert_eq!(shipped.weapon_accuracy(weapon_slot::AK_47), 35);
    assert_eq!(shipped.weapon_damage(weapon_slot::AK_47), 3);
    assert!(shipped.kill_experience(EnemyArchetype::BanditGroza) > 0);

    let jar = std::fs::read(originals.join("nokia-n70_ru.jar")).expect("baseline archive");
    let jar_content = stalker_content::ContentDatabase::import_jar(&jar).expect("the JAR imports");
    let recovered = stalker_engine::data::GameData::from_definitions(jar_content.definitions())
        .expect("the recovered set converts");
    assert_eq!(recovered.weapon_accuracy(weapon_slot::AK_47), 40);
    assert_eq!(recovered.weapon_damage(weapon_slot::AK_47), 1);
    assert_eq!(
        recovered.enemy_hit_points(EnemyArchetype::MilitaryEnfield),
        1
    );
    assert_eq!(recovered.kill_experience(EnemyArchetype::BanditGroza), 0);

    let mut stripped = built.members.clone();
    stripped.remove(stalker_content::DEFINITIONS_MEMBER);
    let fallback = stalker_content::ContentDatabase::import_members(stripped)
        .expect("a tree without the member still imports");
    let fallback = stalker_engine::data::GameData::from_definitions(fallback.definitions())
        .expect("the fallback set converts");
    assert_eq!(
        fallback, recovered,
        "absence of the member means exactly the recovered data"
    );

    let mut malformed = built.members.clone();
    malformed.insert(
        stalker_content::DEFINITIONS_MEMBER.to_owned(),
        b"format = 1\n[[combat.weapons]]\nslot = \"bfg\"\naccuracy_percent = 99\ndamage = 9"
            .to_vec(),
    );
    assert!(
        stalker_content::ContentDatabase::import_members(malformed).is_err(),
        "a malformed member refuses to import instead of falling back"
    );
}

/// The description prose and the definitions agree on every number.
///
/// The four weapon descriptions and the PDA description carry their
/// accuracy/damage/price digits as authored text now — no draw-time
/// substitution remains — so `shipped.toml` stays the single owner only if
/// this holds: change a balance number there and every language's authored
/// slot must be re-authored before the bake goes green.
#[test]
fn every_language_describes_the_shipped_numbers() {
    let Some(originals) = originals() else {
        return;
    };
    let built = build_tree(&originals).expect("the tree builds");
    let content = stalker_content::ContentDatabase::import_members(built.members.clone())
        .expect("the tree imports");
    let shipped =
        stalker_content::DefinitionSet::from_toml(stalker_content::SHIPPED_DEFINITIONS_SOURCE)
            .expect("the shipped definitions parse");
    let weapon = |slot_name: &str| {
        let row = shipped
            .combat
            .weapons
            .iter()
            .find(|row| row.slot == slot_name)
            .expect("the slot is authored");
        (row.accuracy_percent, row.damage)
    };
    let pda_price = shipped
        .items
        .iter()
        .find(|row| row.id == 106)
        .expect("the PDA is authored")
        .price;
    // (text slot, paragraph, expected number) — the recovered layout.
    let mut expectations = vec![(316usize, 1usize, pda_price)];
    for (text_slot, accuracy_paragraph, slot_name) in [
        (326usize, 2usize, "pistol"),
        (327, 3, "ak-47"),
        (328, 4, "groza-oc-14"),
        (329, 4, "enfield-l85s"),
    ] {
        let (accuracy, damage) = weapon(slot_name);
        expectations.push((text_slot, accuracy_paragraph, accuracy));
        expectations.push((text_slot, accuracy_paragraph + 1, damage));
    }
    let mut checked = 0;
    for language in &built.manifest.languages {
        let page = &content
            .languages()
            .get(&language.tag)
            .expect("the language imports")
            .font
            .page;
        let pack = stalker_formats::data_pack::parse(&built.members[&language.pack]).unwrap();
        let colon = page.glyph(':').expect("every page draws a colon");
        for &(slot, paragraph, number) in &expectations {
            let entry = pack.text.entry(slot).unwrap_or(&[]);
            let paragraphs: Vec<&[u8]> = entry
                .split(|&glyph| glyph == stalker_formats::text::NEWLINE_GLYPH)
                .collect();
            let run = paragraphs.get(paragraph).unwrap_or_else(|| {
                panic!("{} slot {slot} has no paragraph {paragraph}", language.tag)
            });
            let after = run
                .iter()
                .rposition(|&glyph| glyph == colon)
                .map(|index| &run[index + 1..])
                .unwrap_or_else(|| {
                    panic!(
                        "{} slot {slot} paragraph {paragraph} has no colon",
                        language.tag
                    )
                });
            let digits = page
                .encode(&number.to_string())
                .expect("every page draws digits");
            let value: Vec<u8> = after
                .iter()
                .copied()
                .skip_while(|&glyph| glyph == stalker_formats::text::SPACE_GLYPH)
                .take(digits.len())
                .collect();
            assert_eq!(
                value, digits,
                "{} slot {slot} paragraph {paragraph} states {number}",
                language.tag
            );
            checked += 1;
        }
    }
    assert!(checked > 0);
}

/// Every authored text override survives into every language's shipped pack.
///
/// The override list in `languages/<tag>/language.toml` is the single owner
/// of authored slot text (the PDA description in blank slot 316 above all).
/// A pack that ships without its overrides silently reverts to the donor's
/// slot — for a blank slot, to nothing at all — so this decodes each
/// authored slot back out of the tree through the language's own shipped
/// reading table and holds it to the authored value, generated and carried
/// languages alike.
#[test]
fn every_language_ships_its_authored_text_overrides() {
    let Some(originals) = originals() else {
        return;
    };
    let built = build_tree(&originals).expect("the tree builds");
    let content = stalker_content::ContentDatabase::import_members(built.members.clone())
        .expect("the tree imports");
    let authored = AuthoredLanguages::shipped().unwrap();
    let mut checked = 0;
    for language in &built.manifest.languages {
        let authored_language = authored
            .set()
            .get(&language.tag)
            .unwrap_or_else(|| panic!("{} is authored", language.tag));
        let shipped = content
            .languages()
            .get(&language.tag)
            .unwrap_or_else(|| panic!("{} imports", language.tag));
        let pack = stalker_formats::data_pack::parse(&built.members[&language.pack]).unwrap();
        for correction in &authored_language.text.overrides {
            let entry = pack.text.entry(correction.slot).unwrap_or(&[]);
            // Encoding is the canonical direction: atlas cells are shared
            // (the en face reads `0` and `o` from one cell), so a decode
            // round trip is not bijective, while the authored value encoded
            // through the language's own shipped page must equal the glyph
            // run the pack carries.
            let expected = shipped
                .font
                .page
                .encode(&correction.value)
                .unwrap_or_else(|error| {
                    panic!(
                        "{} slot {}: the shipped page encodes the authored text ({error:?})",
                        language.tag, correction.slot
                    )
                });
            assert_eq!(
                entry,
                expected.as_slice(),
                "{} slot {} ships its authored text",
                language.tag,
                correction.slot
            );
            checked += 1;
        }
    }
    assert!(checked > 0, "no language authors an override");
}

/// A translated language rides along as a generated font resource, and every
/// one of them loads out of the finished tree.
///
/// No recovered atlas has a cell for the letters a translation needs, so the
/// pack is cut at build time rather than copied. What this holds is the part a
/// member list cannot see: the bytes that shipped are the bytes the cutter
/// produced, they parse, and `ChromePack` loads them through the same path a
/// recovered pack goes through.
#[test]
fn the_tree_carries_a_generated_font_for_every_translated_language() {
    let Some(originals) = originals() else {
        return;
    };
    let built = build_tree(&originals).expect("the tree builds");
    let content = stalker_content::ContentDatabase::import_members(built.members.clone())
        .expect("the tree imports");
    let mut chrome =
        stalker_present::pack::ChromePack::from_content(&content).expect("the chrome pack loads");
    let mut checked = 0;
    for language in &built.manifest.languages {
        if !language.generated {
            continue;
        }
        let bytes = built
            .members
            .get(&language.pack)
            .unwrap_or_else(|| panic!("the tree carries {}", language.pack));
        assert_eq!(bytes.len(), language.bytes, "{} size", language.tag);
        assert_eq!(
            stalker_play_export::digest(bytes),
            language.sha256,
            "{} digest",
            language.tag
        );
        // A generated face is new artwork over recovered pixels, so both
        // counts have to be real: cells that draw something, and among them
        // the letters no recovered atlas has.
        let glyphs = language.glyphs.expect("a cut face reports its cells");
        let new_artwork = language
            .new_artwork
            .expect("a cut face reports its artwork");
        assert!(glyphs > 78, "{} has only {glyphs} cells", language.tag);
        assert!(
            new_artwork > 0 && new_artwork < glyphs,
            "{}: {new_artwork} of {glyphs} cells are new artwork",
            language.tag
        );
        chrome
            .set_locale_from_content(&content, &language.tag)
            .unwrap_or_else(|error| panic!("{} does not load: {error}", language.tag));
        assert_eq!(chrome.locale_tag(), language.tag);
        assert_eq!(
            chrome.data.text.entry_count(),
            stalker_content::N70_TEXT_SLOT_COUNT
        );
        checked += 1;
    }
    assert!(checked > 0, "the tree carries no translated language");
}

/// The build is reproducible: two runs produce the same members.
#[test]
fn the_tree_is_reproducible() {
    let Some(originals) = originals() else {
        return;
    };
    let first = build_tree(&originals).expect("the tree builds");
    let second = build_tree(&originals).expect("the tree builds");
    assert_eq!(first.members, second.members);
    assert_eq!(
        first.manifest.content_sha256,
        second.manifest.content_sha256
    );
}

// ---------------------------------------------------------------------------
// The languages are content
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

fn scratch(name: &str) -> PathBuf {
    let root = std::env::temp_dir().join(format!("stalker-play-languages-{name}"));
    let _ = std::fs::remove_dir_all(&root);
    copy_tree(&stalker_content::authored_languages_dir(), &root);
    root
}

/// Every language the tree offers, loaded out of the finished members through
/// the very path the settings row uses.
fn offered(built: &PlayTree) -> Vec<String> {
    let content = stalker_content::ContentDatabase::import_members(built.members.clone())
        .expect("the tree imports");
    let mut chrome =
        stalker_present::pack::ChromePack::from_content(&content).expect("the chrome pack loads");
    let tags = content.languages().tags();
    for tag in &tags {
        chrome
            .set_locale_from_content(&content, tag)
            .unwrap_or_else(|error| panic!("{tag} does not load: {error}"));
        assert_eq!(chrome.locale_tag(), tag);
    }
    tags
}

/// A language added to the authored tree reaches the player, with no code
/// change anywhere.
///
/// The fixture is a second reading of a build the tree already carries rather
/// than a real translation: inventing words would prove nothing this gate is
/// about. What it proves is that the same binary, over a tree with one more
/// directory in it, ships one more language, the engine discovers it, and the
/// selector loads it.
#[test]
fn a_language_added_to_the_tree_reaches_the_player() {
    let Some(originals) = originals() else {
        return;
    };
    let pages = CodePages::recovered().expect("the reading tables read");
    let root = scratch("added");
    let before = AuthoredLanguages::read(&root, &pages).expect("the tree reads");
    let donor = before
        .set()
        .iter()
        .find(|language| language.is_recovered())
        .expect("the tree has a recovered language to point at")
        .clone();

    let built = build_tree_from(&originals, &before).expect("the tree builds");
    let was = offered(&built);
    assert!(!was.contains(&"zz".to_owned()));

    std::fs::create_dir_all(root.join("zz")).expect("the directory is creatable");
    // The donor's text overrides come along too: the shipped pack is the
    // archive's `d` with overrides applied, and the fixture asserts byte
    // equality with the donor's pack below.
    let donor_overrides: String = donor
        .text
        .overrides
        .iter()
        .map(|correction| {
            format!(
                "\n[[text.overrides]]\nslot = {}\nvalue = {:?}\n",
                correction.slot, correction.value
            )
        })
        .collect();
    std::fs::write(
        root.join("zz").join("language.toml"),
        format!(
            "code = \"zz\"\norder = 99\n\n[settings]\nsound = {:?}\nvibration = {:?}\naim_assist = {:?}\ngameplay = {:?}\nauto_reload = {:?}\nrecoil = {:?}\nauto_pickup = {:?}\nfullscreen = {:?}\nlanguage = {:?}\n\n[help]\naim = {:?}\nfire = {:?}\nmenu = {:?}\naction = {:?}\nreload = {:?}\nfirst_aid = {:?}\nreturn_through_door = {:?}\npause = {:?}\nfullscreen = {:?}\npda_map = {:?}\nzoom = {:?}\n\n[saves]\nsave_game = {:?}\nload_game = {:?}\nupload_save = {:?}\ndownload_save = {:?}\ndiscard_progress_warning = {:?}\noverwrite_save_warning = {:?}\n\n[inventory]\nequipment = {:?}\ninfo = {:?}\nsearch = {:?}\ntrade = {:?}\ncharacter = {:?}\nparameters = {:?}\nweight = {:?}\nprice = {:?}\nuse_item = {:?}\n\n[hud]\npaused = {:?}\npda = {:?}\n\n[dialogue]\nwhistler_key_hint = {:?}\nwhistler_camp_dismissal = {:?}\n\n[text]\nsource = \"recovered\"\narchive = \
             \"{}\"\n{}\n[font]\narchive = \"{}\"\npage = \"{}\"\n",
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
            donor_overrides,
            donor.font.archive,
            donor.font.page_name,
        ),
    )
    .expect("the manifest writes");

    let after = AuthoredLanguages::read(&root, &pages).expect("the tree reads");
    let rebuilt = build_tree_from(&originals, &after).expect("the tree builds");
    let now = offered(&rebuilt);
    assert_eq!(now.len(), was.len() + 1);
    assert!(
        now.contains(&"zz".to_owned()),
        "the added language is offered"
    );
    assert!(rebuilt.members.contains_key("languages/zz/d"));
    assert!(rebuilt.members.contains_key("languages/zz/language.toml"));
    // It carries the donor build's own pack, so it draws real text rather
    // than an empty face.
    assert_eq!(
        rebuilt.members.get("languages/zz/d"),
        rebuilt.members.get(&donor.pack),
        "the fixture reads the same build's pack"
    );
    let _ = std::fs::remove_dir_all(&root);
}

/// A language taken out of the authored tree stops being offered, and nothing
/// panics on the way.
#[test]
fn a_language_removed_from_the_tree_stops_reaching_the_player() {
    let Some(originals) = originals() else {
        return;
    };
    let pages = CodePages::recovered().expect("the reading tables read");
    let root = scratch("removed");
    let before = AuthoredLanguages::read(&root, &pages).expect("the tree reads");
    let victim = before
        .set()
        .iter()
        .find(|language| !language.baseline && !language.default)
        .expect("the tree has an ordinary language in it")
        .clone();
    let built = build_tree_from(&originals, &before).expect("the tree builds");
    assert!(offered(&built).contains(&victim.tag));

    std::fs::remove_dir_all(root.join(&victim.tag)).expect("the directory goes");
    let after = AuthoredLanguages::read(&root, &pages).expect("the tree still reads");
    let rebuilt = build_tree_from(&originals, &after).expect("the tree still builds");
    let now = offered(&rebuilt);
    assert!(
        !now.contains(&victim.tag),
        "{} is still offered after its directory went",
        victim.tag
    );
    assert!(!rebuilt.members.contains_key(&victim.manifest_member()));
    if victim.pack != "d" {
        assert!(!rebuilt.members.contains_key(&victim.pack));
    }
    // Asking for it is refused rather than fatal.
    let content = stalker_content::ContentDatabase::import_members(rebuilt.members.clone())
        .expect("the tree imports");
    let mut chrome =
        stalker_present::pack::ChromePack::from_content(&content).expect("the chrome pack loads");
    let error = chrome
        .set_locale_from_content(&content, &victim.tag)
        .expect_err("a language the tree does not hold cannot be loaded");
    assert!(error.to_string().contains(&victim.tag), "{error}");
    let _ = std::fs::remove_dir_all(&root);
}

/// The tree, written to disk, is the tree in memory.
#[test]
fn the_written_tree_is_the_built_tree() {
    let Some(originals) = originals() else {
        return;
    };
    let built = build_tree(&originals).expect("the tree builds");
    let output = std::env::temp_dir().join("stalker-play-written");
    let _ = std::fs::remove_dir_all(&output);
    stalker_play_export::write_tree(&built, &output).expect("the tree writes");

    let mut read = BTreeMap::new();
    let root = output.join(stalker_play_export::CONTENT_DIR);
    let mut stack = vec![root.clone()];
    while let Some(directory) = stack.pop() {
        for entry in std::fs::read_dir(&directory).expect("readable") {
            let entry = entry.expect("a readable entry");
            if entry.path().is_dir() {
                stack.push(entry.path());
                continue;
            }
            let name = entry
                .path()
                .strip_prefix(&root)
                .expect("inside the tree")
                .to_string_lossy()
                .into_owned();
            read.insert(name, std::fs::read(entry.path()).expect("readable"));
        }
    }
    assert_eq!(read, built.members);
    // And it imports off the disk exactly as it does in memory.
    let content = stalker_content::ContentDatabase::import_members(read).expect("the tree imports");
    assert_eq!(
        content.fingerprint().to_string(),
        built.manifest.content_sha256
    );
    let _ = std::fs::remove_dir_all(&output);
}
