//! Gates for the hostile-speaker conversion: choosing to kill Manikovskiy
//! turns the scientist into a live enemy the player must actually fight,
//! and his corpse holds exactly one artifact from the authored pool,
//! searched through the ordinary spoils flow. All of it is data — the
//! `[[hostiles]]` definitions row plus the `manikovskiy-shipped` graph —
//! so recovered JAR content never converts anyone.

use std::sync::Arc;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{GameConfig, GameSession, InputCommand, PlayMode};

/// The archive's members with the shipped definitions member on top: our
/// own packaging, the only content that declares the conversion.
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

/// The plain archive import: the recovered game, which declares no
/// conversions.
fn recovered_content() -> Option<Arc<ContentDatabase>> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../_originals/nokia-n70_ru.jar");
    let jar = std::fs::read(path).ok()?;
    Some(Arc::new(ContentDatabase::import_jar(&jar).ok()?))
}

/// Manikovskiy's room: l10 s6, his speaker trigger 17, three fallen guards.
const SITE_SECTION: usize = 6;
const SPEAKER_TRIGGER: i16 = 17;
const ARTIFACT_POOL: [i16; 4] = [120, 121, 122, 124];

/// The recovered game keeps its silent resolution: the same kill choice
/// under JAR content converts nobody — no data row, no enemy record, no
/// snapshot count.
#[test]
fn the_recovered_kill_choice_converts_nobody() {
    let Some(content) = recovered_content() else {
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
    }
    session.restore(save).unwrap();
    session
        .enter_section_for_diagnostic(SITE_SECTION, 0)
        .unwrap();
    session.advance(32, Vec::new()).unwrap();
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
    assert_eq!(session.gameplay().unwrap().mode, PlayMode::Dialogue);
    now += 16;
    session
        .advance(now, vec![InputCommand::DialogueChoice { index: 0 }])
        .unwrap();
    assert!(session
        .campaign()
        .flags
        .contains("chose-to-kill-manikovskiy"));
    let world = session.level_world().unwrap();
    assert_eq!(
        world.map().sections[SITE_SECTION].enemies.len(),
        3,
        "the recovered room keeps its three guards"
    );
    assert!(world.hostile_slots().is_empty());
    assert_eq!(session.snapshot().hostile_conversions, 0);
}

#[test]
fn the_kill_choice_turns_manikovskiy_into_a_fightable_enemy() {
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

    // The recovered room stages three mercenary guards; this gate is about
    // the conversation, so the fight that precedes it is granted by save
    // surgery rather than replayed.
    let mut save = session.save();
    {
        let gameplay = save.snapshot.gameplay.as_mut().expect("gameplay is live");
        gameplay.defeated[SITE_SECTION] = vec![true, true, true];
        gameplay.cleared_by_location[10][SITE_SECTION] = true;
        // The real fight would also have claimed the room's own recovered
        // clear award; leave the table as a finished fight leaves it, so
        // the corpse later carries only the conversion's drop.
        gameplay.clear_reward_items[SITE_SECTION] = Vec::new();
    }
    session.restore(save).unwrap();
    session
        .enter_section_for_diagnostic(SITE_SECTION, 0)
        .unwrap();
    session.advance(32, Vec::new()).unwrap();
    assert_eq!(
        session.level_world().unwrap().map().sections[SITE_SECTION]
            .enemies
            .len(),
        3,
        "the authored room has exactly the three guards"
    );

    // Open the scientist and choose to kill him.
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
    assert_eq!(session.gameplay().unwrap().mode, PlayMode::Dialogue);
    now += 16;
    session
        .advance(now, vec![InputCommand::DialogueChoice { index: 0 }])
        .unwrap();

    // The choice converts him on the spot: the map clone carries his enemy
    // record, the live runtime covers it, his trigger answers no press, and
    // the campaign remembers everything it needs to restage him.
    assert!(session
        .campaign()
        .flags
        .contains("chose-to-kill-manikovskiy"));
    assert!(session.campaign().flags.contains("radio-available"));
    let world = session.level_world().unwrap();
    assert_eq!(
        world.map().sections[SITE_SECTION].enemies.len(),
        4,
        "his enemy record joined the room"
    );
    assert_eq!(world.hostile_slots().len(), 1);
    assert_eq!(world.hostile_slots()[0].section, SITE_SECTION);
    assert_eq!(world.hostile_slots()[0].slot, 3);
    {
        let gameplay = session.gameplay().unwrap();
        assert_eq!(gameplay.enemies.count, 4, "the live runtime covers him");
        assert_eq!(
            gameplay.defeated[SITE_SECTION],
            vec![true, true, true, false],
            "the guards stay down and the scientist spawns live"
        );
        assert_eq!(
            gameplay.interactive_trigger_codes[SITE_SECTION][manikovskiy],
            stalker_engine::items::trigger_code::NONE,
            "the man shooting at you answers no dialogue press"
        );
    }
    assert_eq!(session.snapshot().hostile_conversions, 1);

    // The conversion survives the save wire: a restore rebuilds the world
    // from the recorded flag and the definitions row.
    let save = session.save();
    session.restore(save).unwrap();
    let world = session.level_world().unwrap();
    assert_eq!(world.map().sections[SITE_SECTION].enemies.len(), 4);
    assert_eq!(world.hostile_slots().len(), 1);
    assert_eq!(
        session.gameplay().unwrap().defeated[SITE_SECTION],
        vec![true, true, true, false]
    );

    // Fight him like any other enemy until he goes down.
    let slot = 3usize;
    let mut killed = false;
    for _ in 0..4000 {
        let gameplay = session.gameplay().unwrap();
        if gameplay.defeated[SITE_SECTION][slot] {
            killed = true;
            break;
        }
        if gameplay.mode != PlayMode::Playing {
            now += 16;
            session.advance(now, Vec::new()).unwrap();
            continue;
        }
        let command = if gameplay.player.weapon_ammo_by_slot
            [gameplay.player.current_weapon_slot as usize]
            == 0
        {
            InputCommand::Reload
        } else if gameplay
            .enemies
            .inside_aim
            .get(slot)
            .copied()
            .unwrap_or(false)
        {
            InputCommand::Fire
        } else {
            InputCommand::Aim {
                yaw_delta: gameplay.enemies.yaw_degrees[slot] - gameplay.aim.yaw_degrees,
                pitch_delta: (gameplay.enemies.min_pitch_degrees[slot]
                    + gameplay.enemies.max_pitch_degrees[slot])
                    / 2.0
                    - gameplay.aim.pitch_degrees,
            }
        };
        now += 16;
        session.advance(now, vec![command]).unwrap();
    }
    assert!(killed, "the converted scientist can be fought and defeated");

    // His corpse holds exactly one artifact from the authored pool, claimed
    // once per campaign, waiting in the ordinary spoils search.
    assert!(session
        .campaign()
        .flags
        .contains("manikovskiy-drop-claimed"));
    let staged: Vec<i16> = session.gameplay().unwrap().clear_reward_items[SITE_SECTION]
        .iter()
        .filter(|item| item.0 != 0)
        .map(|item| item.0)
        .collect();
    assert_eq!(
        staged.len(),
        1,
        "exactly one artifact drops, got {staged:?}"
    );
    assert!(
        ARTIFACT_POOL.contains(&staged[0]),
        "{} is not in the authored pool",
        staged[0]
    );
    {
        let gameplay = session.gameplay().unwrap();
        assert_eq!(
            gameplay.loot_body_by_section[SITE_SECTION],
            Some(slot),
            "his own body is the loot body"
        );
        assert!(
            gameplay.interactive_trigger_codes[SITE_SECTION]
                .contains(&stalker_engine::items::trigger_code::SEARCH_SECTION_SPOILS),
            "his corpse is searchable through the spoils flow"
        );
    }

    // Search the body and take the artifact.
    let spoils = session.gameplay().unwrap().interactive_trigger_codes[SITE_SECTION]
        .iter()
        .position(|code| *code == stalker_engine::items::trigger_code::SEARCH_SECTION_SPOILS)
        .expect("the spoils row is live");
    for _ in 0..300 {
        let gameplay = session.gameplay().unwrap();
        if gameplay.shop.is_some() {
            break;
        }
        let command = if gameplay
            .interactives
            .inside_aim
            .get(spoils)
            .copied()
            .unwrap_or(false)
        {
            InputCommand::Fire
        } else {
            InputCommand::Aim {
                yaw_delta: gameplay.interactives.yaw_degrees[spoils] - gameplay.aim.yaw_degrees,
                pitch_delta: (gameplay.interactives.min_pitch_degrees[spoils]
                    + gameplay.interactives.max_pitch_degrees[spoils])
                    / 2.0
                    - gameplay.aim.pitch_degrees,
            }
        };
        now += 16;
        session.advance(now, vec![command]).unwrap();
    }
    {
        let shop = session
            .gameplay()
            .unwrap()
            .shop
            .as_ref()
            .expect("searching the body opens the transfer screen");
        assert_eq!(shop.screen, stalker_engine::ShopScreen::Transfer);
        assert_eq!(
            shop.counterparty_items,
            vec![stalker_engine::items::ItemId(staged[0])],
            "the body offers the dropped artifact"
        );
    }
    now += 16;
    session
        .advance(now, vec![InputCommand::ShopConfirm])
        .unwrap();
    now += 16;
    session.advance(now, Vec::new()).unwrap();
    assert!(
        session
            .campaign()
            .inventory
            .iter()
            .any(|item| item.item_type.0 == staged[0]),
        "the artifact is looted off his corpse"
    );
}
