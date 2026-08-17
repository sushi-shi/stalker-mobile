//! Corpus gate: a level has exactly one recovered background color.
//!
//! `World.configureSublevelEnvironment` copies the *loaded sublevel's*
//! `SECTION_BACKGROUND_COLOR` into `World.backgroundColor` and installs a
//! `Background` with `setColorClearEnable(false)`; `fillWorldBackground` then
//! paints the whole viewport with that color through LCDUI before the 3D pass.
//! The game therefore always has exactly one background color on screen,
//! because it always has exactly one sublevel loaded.
//!
//! The museum's whole-level scope holds every section at once, so it needs the
//! stronger fact that the *level* has one color rather than the section --
//! otherwise a whole-level frame would have to choose between two recovered
//! answers and would be lying about one of them whichever it picked. This gate
//! is that fact, read from the archive rather than assumed.
//!
//! Without it, `stalker_gpu::scoped_background_color` would have had no
//! recovered ground to stand on and the black-void fallback it replaced would
//! have looked defensible.

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::InspectionSession;
use stalker_present::level_render_bundle;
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

/// Every section background color of one level, in section order.
fn section_backgrounds(content: Arc<ContentDatabase>, level: &str) -> Vec<u32> {
    let level = LevelId::new(level).unwrap();
    let session = InspectionSession::open_level(content, &level).unwrap();
    let bundle = level_render_bundle(&session, LevelRuntimeProfile::M3g).unwrap();
    bundle
        .manifest
        .sections
        .iter()
        .map(|section| section.background_color)
        .collect()
}

#[test]
fn every_level_gives_all_of_its_sections_one_background_color() {
    let Some(bytes) = jar("nokia-n70_ru.jar") else {
        eprintln!("corpus absent; skipping the level background check");
        return;
    };
    let content = Arc::new(ContentDatabase::import_jar(&bytes).unwrap());
    let mut multi_section_levels = 0usize;
    let mut colors = Vec::new();
    for index in 0..=16 {
        let name = format!("levels/l{index}");
        let Ok(id) = LevelId::new(&name) else {
            continue;
        };
        if content.level(&id).is_none() {
            continue;
        }
        let backgrounds = section_backgrounds(Arc::clone(&content), &name);
        assert!(!backgrounds.is_empty(), "{name} recovered no sections");
        if backgrounds.len() > 1 {
            multi_section_levels += 1;
        }
        let first = backgrounds[0];
        assert!(
            backgrounds.iter().all(|color| *color == first),
            "{name} carries more than one recovered background color: {backgrounds:02x?}; \
             whole-level scope can no longer paint one recovered color and \
             `scoped_background_color` needs a reviewed policy for which section wins"
        );
        if !colors.contains(&first) {
            colors.push(first);
        }
    }
    // A one-section level satisfies uniformity for free, so the sweep has to
    // have reached levels where the property could actually have failed.
    assert!(
        multi_section_levels > 1,
        "the sweep reached {multi_section_levels} multi-section levels"
    );
    // ...and the colors must not be trivially all-black, which is what made
    // the whole-level black clear look harmless in the first place.
    assert!(
        colors.iter().any(|color| *color != 0),
        "no level recovered a non-black background: {colors:02x?}"
    );
    // `l0` is the exhibit the black-void regression was reported against: two
    // sections, both sky blue, three sky meshes in the registry.
    let l0 = section_backgrounds(Arc::clone(&content), "levels/l0");
    assert_eq!(l0, vec![0x004a_749f; 2], "l0 is sky blue in both rooms");
}
