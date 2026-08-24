//! The presenter's half of the hostile-speaker conversion: once the kill
//! choice turns Manikovskiy into an enemy, the render bundle stops drawing
//! his seated character (the enemy record supplies his fighting body), the
//! bundle records the conversion count, and a resident scene uploaded
//! before the choice reports itself stale so the host rebuilds in place.
//! The engine's half lives in `stalker-engine/tests/manikovskiy_hostility.rs`.

use std::sync::Arc;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{GameConfig, GameSession, InputCommand, PlayMode};

fn shipped_content() -> Option<Arc<ContentDatabase>> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../_originals/nokia-n70_ru.jar");
    let jar = std::fs::read(path).ok()?;
    let mut members = ContentDatabase::jar_members(&jar).ok()?;
    members.insert(
        stalker_content::DEFINITIONS_MEMBER.to_owned(),
        stalker_content::SHIPPED_DEFINITIONS_SOURCE
            .as_bytes()
            .to_vec(),
    );
    Some(Arc::new(ContentDatabase::import_members(members).ok()?))
}

const SITE_SECTION: usize = 6;
const SPEAKER_TRIGGER: i16 = 17;

#[test]
fn the_kill_choice_restages_the_scene() {
    let Some(content) = shipped_content() else {
        return; // original archives are intentionally not distributed
    };
    let mut session = GameSession::new(content, GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l10").unwrap())
        .unwrap();
    session
        .advance(16, vec![InputCommand::DismissNarrative])
        .unwrap();
    let mut save = session.save();
    {
        let gameplay = save.snapshot.gameplay.as_mut().expect("gameplay is live");
        gameplay.defeated[SITE_SECTION] = vec![true, true, true];
        gameplay.cleared_by_location[10][SITE_SECTION] = true;
        gameplay.clear_reward_items[SITE_SECTION] = Vec::new();
    }
    session.restore(save).unwrap();
    session
        .enter_section_for_diagnostic(SITE_SECTION, 0)
        .unwrap();
    session.advance(32, Vec::new()).unwrap();

    // The scene of the room as the conversation finds it: the seated
    // scientist draws, no conversions staged.
    let manikovskiy_instance_index = {
        let world = session.level_world().unwrap();
        world.map().sections[SITE_SECTION]
            .instances
            .iter()
            .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive)
            .position(|instance| instance.state == Some(SPEAKER_TRIGGER as u8))
            .expect("l10s6 places the seated scientist")
    };
    let before = stalker_present::session_render_bundle(&session, false)
        .expect("the pre-choice bundle assembles");
    assert_eq!(before.hostile_conversions, 0);
    let section = before
        .manifest
        .sections
        .iter()
        .find(|section| section.index == SITE_SECTION)
        .expect("l10s6 is in the bundle");
    let seated = section
        .instances
        .iter()
        .find(|instance| instance.interactive_index == Some(manikovskiy_instance_index))
        .expect("the seated scientist draws before the choice");
    // He holds the same weapon before and after the aggression: the staging
    // arms the seated body with his archetype's mesh (stalker-enfield's
    // user id 24).
    assert_eq!(
        seated.character_components.len(),
        2,
        "the seated body carries a weapon component"
    );
    assert_eq!(
        seated.character_components[1].source_user_ids,
        vec![stalker_present::enemy_weapon_user_id(9).unwrap()],
        "the seated weapon is the archetype's own"
    );
    let resident = stalker_present::driver::ResidentLevel::of_bundle(&before);
    assert_eq!(resident.stale_against(&session.snapshot()), None);

    // Walk the kill choice.
    let manikovskiy = {
        let gameplay = session.gameplay().unwrap();
        gameplay.interactive_trigger_codes[SITE_SECTION]
            .iter()
            .position(|code| *code == stalker_engine::items::TriggerCode(SPEAKER_TRIGGER))
            .expect("l10s6 places Manikovskiy")
    };
    let mut now = 48;
    for _ in 0..300 {
        let gameplay = session.gameplay().unwrap();
        if gameplay.mode == PlayMode::Dialogue {
            break;
        }
        let command = if gameplay
            .interactives
            .inside_aim
            .get(manikovskiy)
            .copied()
            .unwrap_or(false)
        {
            InputCommand::Fire
        } else {
            InputCommand::Aim {
                yaw_delta: gameplay.interactives.yaw_degrees[manikovskiy]
                    - gameplay.aim.yaw_degrees,
                pitch_delta: (gameplay.interactives.min_pitch_degrees[manikovskiy]
                    + gameplay.interactives.max_pitch_degrees[manikovskiy])
                    / 2.0
                    - gameplay.aim.pitch_degrees,
            }
        };
        now += 16;
        session.advance(now, vec![command]).unwrap();
    }
    now += 16;
    session
        .advance(now, vec![InputCommand::DialogueChoice { index: 0 }])
        .unwrap();

    // The staged bundle: his seated character is gone, the enemy record is
    // present, the count names the conversion, and the pre-choice resident
    // scene must rebuild.
    let after = stalker_present::session_render_bundle(&session, false)
        .expect("the post-choice bundle assembles");
    assert_eq!(after.hostile_conversions, 1);
    let section = after
        .manifest
        .sections
        .iter()
        .find(|section| section.index == SITE_SECTION)
        .expect("l10s6 is in the bundle");
    assert!(
        !section
            .instances
            .iter()
            .any(|instance| instance.interactive_index == Some(manikovskiy_instance_index)),
        "the seated scientist stops drawing once he fights"
    );
    assert_eq!(
        session.level_world().unwrap().map().sections[SITE_SECTION]
            .enemies
            .len(),
        4,
        "his fighting body comes from the map's enemy records"
    );
    assert_eq!(
        resident.stale_against(&session.snapshot()),
        Some(LevelId::new("levels/l10").unwrap()),
        "a pre-choice resident scene must reload"
    );
    let staged = stalker_present::driver::ResidentLevel::of_bundle(&after);
    assert_eq!(
        staged.stale_against(&session.snapshot()),
        None,
        "the staged scene is current"
    );
}
