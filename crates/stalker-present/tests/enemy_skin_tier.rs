//! Corpus gate: a level's enemies wear a skin their build actually packages.
//!
//! `EnemySkinTier` is unit-tested against a predicate and exercised across
//! both tiers by the site exporter. This is the *runtime* half, driven from a
//! real archive through the production bundle extraction. Binding
//! `pbandit.png` in a build that does not contain it is what rendered a bandit
//! black.

use stalker_content::{ContentDatabase, ContentProfile, LevelId};
use stalker_engine::InspectionSession;
use stalker_present::{level_render_bundle, EnemySkinTier};
use stalker_scene::LevelRuntimeProfile;
use std::{fs, path::PathBuf, sync::Arc};

fn jar(archive: &str) -> Option<Vec<u8>> {
    fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../_originals")
            .join(archive),
    )
    .ok()
}

/// Every distinct body skin one level binds to an enemy, across all sections.
fn enemy_skins(content: Arc<ContentDatabase>, level: &str) -> Vec<String> {
    let level = LevelId::new(level).unwrap();
    let session = InspectionSession::open_level(content, &level).unwrap();
    let bundle = level_render_bundle(&session, LevelRuntimeProfile::M3g).unwrap();
    let mut skins = bundle
        .manifest
        .sections
        .iter()
        .flat_map(|section| &section.enemies)
        .flat_map(|enemy| &enemy.components)
        .filter_map(|component| component.texture_override.as_ref())
        .map(|texture| texture.name.clone())
        .collect::<Vec<_>>();
    skins.sort();
    skins.dedup();
    skins
}

/// Whatever skins a level binds must be in the archive that level came from.
/// This is the property whose absence turned the bandit black.
#[test]
fn every_bound_enemy_skin_is_packaged_by_the_build_that_placed_it() {
    let Some(bytes) = jar("nokia-n70_ru.jar") else {
        eprintln!("corpus absent; skipping the runtime enemy-skin check");
        return;
    };
    let content = Arc::new(ContentDatabase::import_jar(&bytes).unwrap());
    // One level does not necessarily place every faction -- `l0`'s spawns are
    // all bandits -- so the sweep is over the whole recovered map.
    let mut union = Vec::new();
    let mut levels = 0usize;
    for index in 0..=16 {
        let name = format!("levels/l{index}");
        if LevelId::new(&name).is_err() || content.level(&LevelId::new(&name).unwrap()).is_none() {
            continue;
        }
        levels += 1;
        for skin in enemy_skins(Arc::clone(&content), &name) {
            assert!(
                content.asset(&skin).is_some(),
                "{name} binds {skin}, which its build does not package"
            );
            if !union.contains(&skin) {
                union.push(skin);
            }
        }
    }
    assert!(levels > 1, "the sweep reached {levels} levels");
    assert!(!union.is_empty(), "no level bound an enemy skin at all");
    // N70 is a four-faction build, so this must not be trivially green by
    // binding one skin everywhere -- which is exactly what the defect did.
    assert!(
        union.len() > 1,
        "expected the four-faction table across the map: {union:?}"
    );
    assert!(union.contains(&"pbandit.png".to_owned()));
}

/// Why the single-skin tier has no runtime case here, pinned so the gap
/// closes on its own if the importer widens.
///
/// `ContentDatabase::import_jar` admits only [`ContentProfile::FaithfulN70`],
/// and the twelve single-skin builds fail its text-slot check
/// (`nokia-6111_ru.jar` ships 397 slots against the profile's 395). The tier
/// rule is therefore covered at runtime only by construction; its behavioural
/// coverage is the `stalker-present` unit test and the site exporter's level
/// gate, which do reach both tiers.
#[test]
fn the_runtime_importer_cannot_yet_reach_a_single_skin_build() {
    let Some(bytes) = jar("nokia-6111_ru.jar") else {
        eprintln!("corpus absent; skipping the importer-scope check");
        return;
    };
    let Err(error) = ContentDatabase::import_jar(&bytes) else {
        panic!(
            "a single-skin build now imports: give this tier a real runtime \
             case in `every_bound_enemy_skin_is_packaged_by_the_build_that_placed_it` \
             and delete this test"
        );
    };
    assert!(
        error.to_string().contains("text"),
        "unexpected rejection: {error}"
    );
    // The rejection is about the profile, not about the archive being
    // unreadable: the four-faction build of the same game imports through the
    // same call and lands on the one profile the importer admits.
    let Some(four_faction) = jar("nokia-n70_ru.jar") else {
        return;
    };
    let content = ContentDatabase::import_jar(&four_faction).unwrap();
    assert_eq!(content.profile(), ContentProfile::FaithfulN70);
}

/// The tier rule itself, driven by the archives' real contents rather than by
/// a hand-written predicate: the two tiers must disagree about a bandit.
#[test]
fn the_two_corpus_tiers_disagree_about_what_a_bandit_wears() {
    let (Some(single), Some(four_faction)) = (jar("nokia-6111_ru.jar"), jar("nokia-n70_ru.jar"))
    else {
        eprintln!("corpus absent; skipping the tier comparison");
        return;
    };
    // Which skins each archive contains, read from the raw bytes: ZIP stores
    // entry names uncompressed in both the local headers and the central
    // directory, so a byte search answers "is this file in the archive"
    // without a zip reader or an importer that would reject one of the two
    // builds outright.
    let tier = |bytes: &[u8]| {
        EnemySkinTier::of_build(|texture| {
            bytes
                .windows(texture.len())
                .any(|window| window == texture.as_bytes())
        })
    };
    let single_tier = tier(&single);
    let four_faction_tier = tier(&four_faction);

    assert_eq!(single_tier.label(), "single");
    assert_eq!(four_faction_tier.label(), "four-faction");
    assert_eq!(single_tier.single_skin(), Some("pstalker.png"));

    let bandit = 1;
    assert_eq!(
        single_tier.body_texture_name(bandit),
        Some("pstalker.png"),
        "a bandit in a single-skin build wears the skin the build ships"
    );
    assert_eq!(
        four_faction_tier.body_texture_name(bandit),
        Some("pbandit.png")
    );
}

/// Every entry name a build's archive actually contains.
fn archive_entries(bytes: &[u8]) -> Vec<String> {
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(bytes)).expect("corpus jar is a zip");
    (0..archive.len())
        .filter_map(|index| {
            archive
                .by_index(index)
                .ok()
                .map(|file| file.name().to_owned())
        })
        .collect()
}

fn archive_file(bytes: &[u8], name: &str) -> Option<Vec<u8>> {
    use std::io::Read;
    let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).ok()?;
    let mut entry = archive.by_name(name).ok()?;
    let mut data = Vec::new();
    entry.read_to_end(&mut data).ok()?;
    Some(data)
}

/// Every character a single-skin build's level draws wears `pstalker.png`, and
/// that skin is in the archive.
///
/// The tier closed the *enemy* half. Type-4 interactive characters escaped it:
/// they take their skin from the level object registry, which is byte-identical
/// across the whole lineage (`sha256:a827b319...`) and names `pbandit.png`,
/// `pkiller.png` and `psoldier.png` for six of its objects -- none of which a
/// single-skin build packages. The build did not honour those names either:
/// `nokia-6230i_cz.jar`'s `applyInteractiveCharacterTexture` binds the literal
/// `"pstalker.png"`, and its `loadInteractiveCharacterModel` no longer passes
/// an object id at all, the same rewrite that flattened
/// `applyEnemyBodyTexture`'s variant table into one constant.
///
/// This runs on the archive rather than through `ContentDatabase::import_jar`,
/// which still rejects every single-skin build (see the test above).
#[test]
fn every_character_a_single_skin_build_draws_wears_the_skin_it_packages() {
    let Some(bytes) = jar("nokia-6230i_cz.jar") else {
        eprintln!("corpus absent; skipping the single-skin level character check");
        return;
    };
    let entries = archive_entries(&bytes);
    let packaged = |name: &str| entries.iter().any(|entry| entry == name);
    let tier = EnemySkinTier::of_build(packaged);
    assert_eq!(tier.label(), "single");
    // Exactly one `p*.png`, and it is the one the tier reports.
    let faction_skins = entries
        .iter()
        .filter(|entry| entry.starts_with('p') && entry.ends_with(".png"))
        .collect::<Vec<_>>();
    assert_eq!(faction_skins, ["pstalker.png"], "{faction_skins:?}");

    // Every enemy variant.
    for archetype in 0..stalker_present::ENEMY_ARCHETYPE_COUNT {
        let skin = tier
            .body_texture_name(archetype)
            .unwrap_or_else(|| panic!("variant {archetype} binds no skin"));
        assert_eq!(skin, "pstalker.png", "variant {archetype}");
        assert!(packaged(skin), "variant {archetype} binds an absent {skin}");
    }

    // Every type-4 interactive character in that build's own registry.
    let registry = archive_file(&bytes, "objects").expect("the build packages its object registry");
    let table = stalker_formats::objects::parse(&registry).expect("parse the object registry");
    let characters = table
        .objects
        .iter()
        .filter(|definition| definition.object_type == 4)
        .collect::<Vec<_>>();
    assert!(
        characters.len() >= 6,
        "the registry places {} type-4 characters",
        characters.len()
    );
    let mut substituted = 0usize;
    for definition in &characters {
        let bound = tier.character_texture_name(&definition.texture);
        assert_eq!(bound, "pstalker.png", "object names {}", definition.texture);
        assert!(
            packaged(bound),
            "an interactive character binds absent {bound}"
        );
        if definition.texture != bound {
            substituted += 1;
        }
    }
    // The substitution must be doing real work: the registry genuinely names
    // skins this build does not ship, which is what drew them untextured.
    assert!(
        substituted > 0,
        "the registry named no unpackaged skin, so this gate proves nothing"
    );
    assert!(characters
        .iter()
        .any(|definition| !packaged(&definition.texture)));
}
