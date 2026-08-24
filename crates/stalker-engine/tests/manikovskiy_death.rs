//! Gates for Manikovskiy's death: the kill choice shoots him where he sits
//! — the same death Whistler's refusal deals, with the shot heard — and
//! his corpse carries exactly one of the four artifacts, drawn with the
//! seeded session randomness onto one of the authored body triggers 31-34.
//! All of it is data; recovered JAR content keeps the silent resolution.

use std::sync::Arc;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{GameConfig, GameSession, HostCommand, InputCommand, PlayMode};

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

fn recovered_content() -> Option<Arc<ContentDatabase>> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../_originals/nokia-n70_ru.jar");
    let jar = std::fs::read(path).ok()?;
    Some(Arc::new(ContentDatabase::import_jar(&jar).ok()?))
}

const SITE_SECTION: usize = 6;
const SPEAKER_TRIGGER: i16 = 17;
const ARTIFACT_POOL: [(i16, i16); 4] = [(31, 120), (32, 121), (33, 122), (34, 124)];

/// Boots l10 with the guard fight already resolved and walks to the kill
/// choice press, returning that press's frame events.
fn kill_choice(session: &mut GameSession, now: &mut u64) -> stalker_engine::FrameEvents {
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
    let manikovskiy = {
        let gameplay = session.gameplay().unwrap();
        gameplay.interactive_trigger_codes[SITE_SECTION]
            .iter()
            .position(|code| *code == stalker_engine::items::TriggerCode(SPEAKER_TRIGGER))
            .expect("l10s6 places Manikovskiy")
    };
    *now = 48;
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
        *now += 16;
        session.advance(*now, vec![command]).unwrap();
    }
    assert_eq!(session.gameplay().unwrap().mode, PlayMode::Dialogue);
    *now += 16;
    session
        .advance(*now, vec![InputCommand::DialogueChoice { index: 0 }])
        .unwrap()
}

#[test]
fn the_kill_choice_shoots_him_and_stages_his_body() {
    let Some(content) = shipped_content() else {
        return; // original archives are intentionally not distributed
    };
    let mut session = GameSession::new(content, GameConfig::default()).unwrap();
    let mut now = 0;
    let events = kill_choice(&mut session, &mut now);

    // The shot is heard on the choice press itself.
    assert!(
        events.host.iter().any(|command| matches!(
            command,
            HostCommand::PlayAudio { asset, .. } if asset == "pistol-fire"
        )),
        "the kill choice fires the shot sound, got {:?}",
        events.host
    );
    assert!(session
        .campaign()
        .flags
        .contains("chose-to-kill-manikovskiy"));
    assert!(session.campaign().flags.contains("radio-available"));

    // His corpse takes exactly one of the four authored body triggers.
    let manikovskiy = {
        let gameplay = session.gameplay().unwrap();
        gameplay.interactive_trigger_codes[SITE_SECTION]
            .iter()
            .position(|code| {
                ARTIFACT_POOL
                    .iter()
                    .any(|(body, _)| *code == stalker_engine::items::TriggerCode(*body))
            })
            .expect("his corpse carries an authored body trigger")
    };
    let body_code =
        session.gameplay().unwrap().interactive_trigger_codes[SITE_SECTION][manikovskiy];
    let (_, artifact) = ARTIFACT_POOL
        .iter()
        .find(|(body, _)| stalker_engine::items::TriggerCode(*body) == body_code)
        .copied()
        .unwrap();
    assert_eq!(
        session
            .gameplay()
            .unwrap()
            .interactives
            .yaw_half_width_degrees[manikovskiy],
        10.0,
        "the search window is the corpse shape at the corpse spot"
    );

    // Search him like every other body: the transfer offers that one
    // artifact, taking it lands it, and closing spends the trigger.
    for _ in 0..300 {
        let gameplay = session.gameplay().unwrap();
        if gameplay.shop.is_some() {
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
            vec![stalker_engine::items::ItemId(artifact)],
            "the body offers the rolled artifact"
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
            .any(|item| item.item_type.0 == artifact),
        "the artifact is looted off his corpse"
    );
    now += 16;
    session.advance(now, vec![InputCommand::ShopClose]).unwrap();
    assert_eq!(
        session.gameplay().unwrap().interactive_trigger_codes[SITE_SECTION][manikovskiy],
        stalker_engine::items::trigger_code::NONE,
        "one search spends the body"
    );
}

#[test]
fn the_recovered_kill_choice_stays_silent() {
    let Some(content) = recovered_content() else {
        return; // original archives are intentionally not distributed
    };
    let mut session = GameSession::new(content, GameConfig::default()).unwrap();
    let mut now = 0;
    let events = kill_choice(&mut session, &mut now);
    assert!(
        !events.host.iter().any(|command| matches!(
            command,
            HostCommand::PlayAudio { asset, .. } if asset == "pistol-fire"
        )),
        "the recovered choice fires nothing"
    );
    let gameplay = session.gameplay().unwrap();
    assert!(
        gameplay.interactive_trigger_codes[SITE_SECTION]
            .iter()
            .all(|code| !ARTIFACT_POOL
                .iter()
                .any(|(body, _)| *code == stalker_engine::items::TriggerCode(*body))),
        "no body trigger is staged without the definitions rows"
    );
}
