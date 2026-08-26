//! Gates for the conditional campaign camp addition and shipped weapon rules.
//!
//! The campaign half: once Whistler was rescued and Parent's coffee quest is
//! complete, the campaign construction seats him at the l1s0 fire as an
//! *appended* interactive, and only then. The weapon half: the pistol's
//! emptying clip, the player's auto-reload setting, and the recovered recoil
//! ramp.

use std::sync::Arc;

use stalker_content::{ContentDatabase, DialogueId, LevelId};
use stalker_engine::{AudibleHazard, DialogueContext, GameConfig, GameSession, LevelWorld};
use stalker_scene::LevelInstanceKind;

fn content() -> Option<Arc<ContentDatabase>> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../_originals/nokia-n70_ru.jar");
    let jar = std::fs::read(path).ok()?;
    Some(Arc::new(ContentDatabase::import_jar(&jar).ok()?))
}

/// The archive's members with the shipped definitions member on top: our
/// own packaging, for tests that assert the shipped game. A plain
/// [`content`] import is the recovered game.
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

/// Admission is data, and the content decides it: the same engine under the
/// same default config refuses item 106 from the archive — the recovered
/// game never let anyone hold it — and carries it as the PDA from our own
/// packaging. No flag is involved on either side.
#[test]
fn the_content_decides_whether_the_pda_exists() {
    let (Some(recovered), Some(shipped)) = (content(), shipped_content()) else {
        return; // resources not fetched; see `just bootstrap`
    };
    for (content, carried) in [(recovered, false), (shipped, true)] {
        let mut session =
            GameSession::new(content, GameConfig::default()).expect("the session builds");
        session
            .load_level(&LevelId::new("levels/l0").unwrap())
            .unwrap();
        session
            .advance(16, vec![stalker_engine::InputCommand::DismissNarrative])
            .unwrap();
        session.give_item(stalker_engine::items::PDA).unwrap();
        assert_eq!(
            session
                .snapshot()
                .inventory
                .iter()
                .any(|item| item.item_type == stalker_engine::items::PDA),
            carried,
            "the content, not a flag, admits the PDA"
        );
    }
}

/// Dismissing a conversation mid-graph spends nothing: the speaker answers
/// again on the next press. The recovered stale-spend rule can clear a
/// placed body the moment its dialogue opens (Kobold's l15 farewell reaches
/// into his l16 placement), so without the re-arm an abandoned conversation
/// would leave l16 s0 with no exit key — a hard softlock.
#[test]
fn an_abandoned_conversation_leaves_the_speaker_usable() {
    let Some(content) = shipped_content() else {
        return; // resources not fetched; see `just bootstrap`
    };
    let mut session = GameSession::new(content, GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l1").unwrap())
        .unwrap();
    session
        .advance(16, vec![stalker_engine::InputCommand::DismissNarrative])
        .unwrap();
    session.advance(32, Vec::new()).unwrap();

    // Aim at Wonk (speaker 4), open him with FIRE, abandon mid-graph, and
    // expect his placed trigger to stand.
    let wonk = {
        let gameplay = session.gameplay().unwrap();
        gameplay.interactive_trigger_codes[0]
            .iter()
            .position(|code| *code == stalker_engine::items::TriggerCode(4))
            .expect("l1s0 places Wonk")
    };
    let mut now = 32;
    for _ in 0..300 {
        let gameplay = session.gameplay().unwrap();
        if gameplay.mode == stalker_engine::PlayMode::Dialogue {
            break;
        }
        let command = if gameplay
            .interactives
            .inside_aim
            .get(wonk)
            .copied()
            .unwrap_or(false)
        {
            stalker_engine::InputCommand::Fire
        } else {
            stalker_engine::InputCommand::Aim {
                yaw_delta: gameplay.interactives.yaw_degrees[wonk] - gameplay.aim.yaw_degrees,
                pitch_delta: (gameplay.interactives.min_pitch_degrees[wonk]
                    + gameplay.interactives.max_pitch_degrees[wonk])
                    / 2.0
                    - gameplay.aim.pitch_degrees,
            }
        };
        now += 16;
        session.advance(now, vec![command]).unwrap();
    }
    assert_eq!(
        session.gameplay().unwrap().mode,
        stalker_engine::PlayMode::Dialogue,
        "the conversation opened"
    );
    now += 16;
    session
        .advance(now, vec![stalker_engine::InputCommand::DismissDialogue])
        .unwrap();
    let gameplay = session.gameplay().unwrap();
    assert_eq!(
        gameplay.interactive_trigger_codes[0][wonk],
        stalker_engine::items::TriggerCode(4),
        "an abandoned conversation spends nothing"
    );
    assert_eq!(gameplay.mode, stalker_engine::PlayMode::Playing);

    // The stale-spend shape: a save whose Wonk entity trigger already reads
    // `none` (the way Kobold's l15 farewell precedes his l16 placement).
    // Opening him clears the placed body immediately by the recovered rule;
    // abandoning the conversation must hand the authored code back, or the
    // body would be dead with its business undone.
    let mut save = session.save();
    save.snapshot
        .entity_triggers
        .insert("wonk".to_owned(), "none".to_owned());
    session.restore(save).unwrap();
    let mut now = 10_000;
    for _ in 0..300 {
        let gameplay = session.gameplay().unwrap();
        if gameplay.mode == stalker_engine::PlayMode::Dialogue {
            break;
        }
        let command = if gameplay
            .interactives
            .inside_aim
            .get(wonk)
            .copied()
            .unwrap_or(false)
        {
            stalker_engine::InputCommand::Fire
        } else {
            stalker_engine::InputCommand::Aim {
                yaw_delta: gameplay.interactives.yaw_degrees[wonk] - gameplay.aim.yaw_degrees,
                pitch_delta: (gameplay.interactives.min_pitch_degrees[wonk]
                    + gameplay.interactives.max_pitch_degrees[wonk])
                    / 2.0
                    - gameplay.aim.pitch_degrees,
            }
        };
        now += 16;
        session.advance(now, vec![command]).unwrap();
    }
    assert_eq!(
        session.gameplay().unwrap().mode,
        stalker_engine::PlayMode::Dialogue
    );
    // One choice press mid-graph: the recovered stale-spend rule clears the
    // placed body on the consume that follows it.
    now += 16;
    session
        .advance(
            now,
            vec![stalker_engine::InputCommand::DialogueChoice { index: 0 }],
        )
        .unwrap();
    let gameplay = session.gameplay().unwrap();
    assert_eq!(gameplay.mode, stalker_engine::PlayMode::Dialogue);
    assert_eq!(
        gameplay.interactive_trigger_codes[0][wonk],
        stalker_engine::items::trigger_code::NONE,
        "the recovered stale-spend rule cleared the body mid-conversation"
    );
    now += 16;
    session
        .advance(now, vec![stalker_engine::InputCommand::DismissDialogue])
        .unwrap();
    assert_eq!(
        session.gameplay().unwrap().interactive_trigger_codes[0][wonk],
        stalker_engine::items::TriggerCode(4),
        "abandoning after a stale spend re-arms the authored code"
    );
}

/// Refusing Whistler kills him: the campaign predicate flips, and the
/// refusal path never raises the rescue flag while both give branches do.
#[test]
fn refusing_whistler_marks_him_dead() {
    let Some(content) = shipped_content() else {
        return; // resources not fetched; see `just bootstrap`
    };
    let mut session = GameSession::new(content, GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l4").unwrap())
        .unwrap();
    session
        .advance(16, vec![stalker_engine::InputCommand::DismissNarrative])
        .unwrap();
    session
        .enter_section_for_diagnostic(stalker_engine::WHISTLER_SITE.1, 0)
        .unwrap();
    session.advance(32, Vec::new()).unwrap();
    assert!(!stalker_engine::whistler_refused_dead(session.campaign()));

    let whistler = {
        let gameplay = session.gameplay().unwrap();
        gameplay.interactive_trigger_codes[stalker_engine::WHISTLER_SITE.1]
            .iter()
            .position(|code| *code == stalker_engine::items::TriggerCode(16))
            .expect("l4s8 places Whistler")
    };
    let mut now = 48;
    for _ in 0..300 {
        let gameplay = session.gameplay().unwrap();
        if gameplay.mode == stalker_engine::PlayMode::Dialogue {
            break;
        }
        let command = if gameplay
            .interactives
            .inside_aim
            .get(whistler)
            .copied()
            .unwrap_or(false)
        {
            stalker_engine::InputCommand::Fire
        } else {
            stalker_engine::InputCommand::Aim {
                yaw_delta: gameplay.interactives.yaw_degrees[whistler] - gameplay.aim.yaw_degrees,
                pitch_delta: (gameplay.interactives.min_pitch_degrees[whistler]
                    + gameplay.interactives.max_pitch_degrees[whistler])
                    / 2.0
                    - gameplay.aim.pitch_degrees,
            }
        };
        now += 16;
        session.advance(now, vec![command]).unwrap();
    }
    assert_eq!(
        session.gameplay().unwrap().mode,
        stalker_engine::PlayMode::Dialogue
    );

    // Carrying no medkit, the give rows are hidden: the visible list is the
    // pleading self-loop then the refusal. n0 -> n1, refuse, closing line.
    let money_before = session.campaign().money;
    for index in [0usize, 1, 0] {
        now += 16;
        session
            .advance(
                now,
                vec![stalker_engine::InputCommand::DialogueChoice { index }],
            )
            .unwrap();
    }
    assert!(
        stalker_engine::whistler_refused_dead(session.campaign()),
        "the refusal leaves Whistler dead"
    );
    // Money never waits on a body: the 250 lands at the refusal itself.
    // The artifact is what the shipped graph no longer speaks; his corpse
    // takes the authored body trigger instead.
    assert_eq!(
        session.campaign().money,
        money_before + 250,
        "the money grant stays immediate"
    );
    assert!(
        !session
            .campaign()
            .inventory
            .iter()
            .any(|item| item.item_type == stalker_engine::items::item_id::MOONLIGHT),
        "the shipped refusal grants no artifact in dialogue"
    );
    assert_eq!(
        session.gameplay().unwrap().interactive_trigger_codes[stalker_engine::WHISTLER_SITE.1]
            [whistler],
        stalker_engine::items::trigger_code::WHISTLER_BODY,
        "his corpse takes the authored body trigger"
    );
    // The aim window followed the model: the staged body re-targets to the
    // corpse spot with the generous spoils shape, on the same frame.
    assert_eq!(
        session
            .gameplay()
            .unwrap()
            .interactives
            .yaw_half_width_degrees[whistler],
        10.0,
        "the search window is the corpse shape at the corpse spot"
    );

    // The corpse *presentation* — the scene variant, the corpse frame, and
    // the resident-scene reload — is asserted in
    // `stalker-present/tests/whistler_death_staging.rs`; the engine crate
    // cannot depend on the presenter.

    // Searching him is the same corpse flow as every other body: the
    // transfer screen offers only the Moonlight, and closing spends the
    // trigger.
    let money_at_search = session.campaign().money;
    for _ in 0..300 {
        let gameplay = session.gameplay().unwrap();
        if gameplay.shop.is_some() {
            break;
        }
        let command = if gameplay
            .interactives
            .inside_aim
            .get(whistler)
            .copied()
            .unwrap_or(false)
        {
            stalker_engine::InputCommand::Fire
        } else {
            stalker_engine::InputCommand::Aim {
                yaw_delta: gameplay.interactives.yaw_degrees[whistler] - gameplay.aim.yaw_degrees,
                pitch_delta: (gameplay.interactives.min_pitch_degrees[whistler]
                    + gameplay.interactives.max_pitch_degrees[whistler])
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
            .expect("using the body opens its search screen");
        assert_eq!(shop.screen, stalker_engine::ShopScreen::Transfer);
        assert_eq!(
            shop.counterparty_items,
            vec![stalker_engine::items::item_id::MOONLIGHT],
            "the body offers only the artifact the refusal no longer speaks"
        );
    }
    now += 16;
    session
        .advance(now, vec![stalker_engine::InputCommand::ShopConfirm])
        .unwrap();
    now += 16;
    session.advance(now, Vec::new()).unwrap();
    assert_eq!(
        session.campaign().money,
        money_at_search,
        "the search moves no money"
    );
    assert!(
        session
            .campaign()
            .inventory
            .iter()
            .any(|item| item.item_type == stalker_engine::items::item_id::MOONLIGHT),
        "the Moonlight is looted off the body"
    );
    now += 16;
    session
        .advance(now, vec![stalker_engine::InputCommand::ShopClose])
        .unwrap();
    assert_eq!(
        session.gameplay().unwrap().interactive_trigger_codes[stalker_engine::WHISTLER_SITE.1]
            [whistler],
        stalker_engine::items::trigger_code::NONE,
        "one search spends the body, like every other corpse"
    );
}

fn retired_context() -> DialogueContext {
    let mut context = DialogueContext::default();
    context
        .flags
        .insert("gave-first-aid-to-whistler".to_owned());
    context
        .dialogue_phases
        .insert(DialogueId::new("parent").unwrap(), 3);
    context
}

fn interactive_codes(world: &LevelWorld, section: usize) -> Vec<i16> {
    world.map().sections[section]
        .instances
        .iter()
        .filter(|instance| instance.kind == LevelInstanceKind::Interactive)
        .map(|instance| i16::from(instance.state.unwrap_or(0)))
        .collect()
}

#[test]
fn authored_rooms_distinguish_anomaly_hiss_from_radiation_clicks() {
    let Some(content) = content() else {
        return;
    };
    let mut session = GameSession::new(content, GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l5").unwrap())
        .unwrap();
    session.enter_section_for_diagnostic(0, 0).unwrap();
    assert_eq!(session.audible_hazard(), None);
    session.enter_section_for_diagnostic(2, 0).unwrap();
    assert_eq!(session.audible_hazard(), Some(AudibleHazard::Anomaly));
    session.enter_section_for_diagnostic(5, 0).unwrap();
    assert_eq!(
        session.audible_hazard(),
        Some(AudibleHazard::Radiation { class: 1 })
    );
}

#[test]
fn the_camp_stays_authored_until_both_quests_complete() {
    let Some(content) = content() else {
        return; // resources not fetched; see `just bootstrap`
    };
    let l1 = LevelId::new("levels/l1").unwrap();
    let authored = LevelWorld::build(&content, &l1).unwrap();
    let authored_codes = interactive_codes(&authored, 0);

    // Neither quest, one quest, the other quest: all keep the authored room.
    let mut rescued_only = DialogueContext::default();
    rescued_only
        .flags
        .insert("gave-first-aid-to-whistler".to_owned());
    let mut coffee_only = DialogueContext::default();
    coffee_only
        .dialogue_phases
        .insert(DialogueId::new("parent").unwrap(), 3);
    for context in [DialogueContext::default(), rescued_only, coffee_only] {
        let world = LevelWorld::build_for_campaign(&content, &l1, &context).unwrap();
        assert_eq!(interactive_codes(&world, 0), authored_codes);
    }

    // Both: Whistler joins the fire, appended, with his recovered speaker
    // trigger; every recovered interactive keeps its index.
    let camp = LevelWorld::build_for_campaign(&content, &l1, &retired_context()).unwrap();
    let camp_codes = interactive_codes(&camp, 0);
    assert_eq!(camp_codes.len(), authored_codes.len() + 1);
    assert_eq!(&camp_codes[..authored_codes.len()], &authored_codes[..]);
    assert_eq!(*camp_codes.last().unwrap(), 16);

    // His recovered l4 home is never changed.
    let l4 = LevelId::new("levels/l4").unwrap();
    let l4_authored = LevelWorld::build(&content, &l4).unwrap();
    let l4_campaign = LevelWorld::build_for_campaign(&content, &l4, &retired_context()).unwrap();
    for section in 0..l4_authored.map().sections.len() {
        assert_eq!(
            interactive_codes(&l4_campaign, section),
            interactive_codes(&l4_authored, section),
        );
    }
}

#[test]
fn the_camp_dialogue_ships_with_every_import() {
    let Some(content) = content() else {
        return; // resources not fetched; see `just bootstrap`
    };
    let camp = DialogueId::new("whistler-camp").unwrap();
    let graph = content.dialogue(&camp).expect("the camp dialogue installs");
    assert_eq!(graph.id.as_str(), "whistler-camp");

    // The one line opens and immediately finishes: no choices, phase 0.
    let mut session = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l1").unwrap())
        .unwrap();
    session.start_dialogue(&camp, 0).unwrap();
    let snapshot = session.snapshot();
    let view = snapshot.active_dialogue.expect("the camp dialogue opened");
    assert!(view.finished, "one line, nothing to choose");
    assert!(view.choices.is_empty());
    assert_eq!(
        view.speech.last().unwrap().text.as_str(),
        stalker_content::WHISTLER_CAMP_DISMISSAL_KEY,
    );
    assert_eq!(view.speech.last().unwrap().speaker.as_str(), "whistler");
}

/// Parent's first phase is one of the recovered game's destructive
/// same-press fallthroughs: accepting the l7 Battery job with 500 on hand
/// immediately executes the phase-1 payment arm too. Production selects a
/// content variant which repairs only that choice; the oracle flag retains
/// the original graph and result.
#[test]
fn the_shipped_parent_job_opens_l7_without_spending_the_players_money() {
    let Some(content) = content() else {
        return;
    };

    let shipped = match shipped_content() {
        Some(shipped) => shipped,
        None => return,
    };
    let accept_job = |shipped_packaging: bool| {
        let content = if shipped_packaging {
            Arc::clone(&shipped)
        } else {
            Arc::clone(&content)
        };
        let mut session = GameSession::new(content, GameConfig::default()).unwrap();
        session
            .load_level(&LevelId::new("levels/l6").unwrap())
            .unwrap();
        session
            .advance(100, [stalker_engine::InputCommand::DismissNarrative])
            .unwrap();
        session.advance(200, []).unwrap();
        session.enter_section_for_diagnostic(0, 0).unwrap();
        session.advance(300, []).unwrap();
        session
            .give_item(stalker_engine::items::ItemId(142))
            .unwrap(); // recovered MONEY_500 pickup
        let money_before = session.campaign().money;

        let (target_yaw, target_pitch, aim_yaw, aim_pitch) = {
            let gameplay = session.gameplay().unwrap();
            let parent = gameplay.interactive_trigger_codes[0]
                .iter()
                .position(|code| *code == stalker_engine::items::TriggerCode(9))
                .expect("l6s0 carries Parent's recovered trigger");
            (
                gameplay.interactives.yaw_degrees[parent],
                (gameplay.interactives.min_pitch_degrees[parent]
                    + gameplay.interactives.max_pitch_degrees[parent])
                    / 2.0,
                gameplay.aim.yaw_degrees,
                gameplay.aim.pitch_degrees,
            )
        };
        session
            .advance(
                400,
                [stalker_engine::InputCommand::Aim {
                    yaw_delta: target_yaw - aim_yaw,
                    pitch_delta: target_pitch - aim_pitch,
                }],
            )
            .unwrap();
        session
            .advance(500, [stalker_engine::InputCommand::Fire])
            .unwrap();
        assert_eq!(
            session
                .dialogue_view()
                .unwrap()
                .expect("Parent opens")
                .dialogue
                .as_str(),
            if shipped_packaging {
                "parent-shipped"
            } else {
                "parent"
            },
        );

        // "I'm looking for my friend" -> "Where?" -> "Tell me where the
        // Battery is". The third choice is the repaired decision point.
        for (now, index) in [(600, 0), (700, 0), (800, 0)] {
            session
                .advance(
                    now,
                    [stalker_engine::InputCommand::DialogueChoice { index }],
                )
                .unwrap();
        }
        (session, money_before)
    };

    let (mut shipped, money_before) = accept_job(true);
    assert_eq!(shipped.campaign().money, money_before);
    assert!(shipped
        .campaign()
        .unlocked_locations
        .contains("find-battery"));
    assert!(!shipped.campaign().closed_locations.contains("find-battery"));
    assert!(!shipped.campaign().unlocked_locations.contains("location-9"));
    assert_eq!(
        shipped
            .campaign()
            .dialogue_phases
            .get(&DialogueId::new("parent").unwrap()),
        Some(&1),
        "the shipped graph writes the recovered phase owner"
    );

    // Dismiss the terminal location line and speak again: selecting the
    // shipped graph must still read phase 1 from `parent`, not restart phase
    // 0 under its variant ID.
    shipped
        .advance(
            900,
            [stalker_engine::InputCommand::DialogueChoice { index: 0 }],
        )
        .unwrap();
    shipped
        .advance(1_000, [stalker_engine::InputCommand::Fire])
        .unwrap();
    let reopened = shipped.dialogue_view().unwrap().expect("Parent reopens");
    assert_eq!(reopened.dialogue.as_str(), "parent-shipped");
    assert_eq!(reopened.phase, "1");

    let (recovered, money_before) = accept_job(false);
    assert_eq!(recovered.campaign().money, money_before - 500);
    assert!(recovered
        .campaign()
        .closed_locations
        .contains("find-battery"));
    assert!(recovered
        .campaign()
        .unlocked_locations
        .contains("location-9"));
    assert_eq!(
        recovered
            .campaign()
            .dialogue_phases
            .get(&DialogueId::new("parent").unwrap()),
        Some(&3),
        "clearing the shipped flag retains the recovered same-press defect"
    );
}

/// The shipped pistol empties and must be worked; its ammunition stays
/// infinite, so the reload needs no magazine and always succeeds. The
/// player's auto-reload setting decides whether the trigger itself works the
/// action. Clearing the shipped policy restores the recovered same-frame
/// refill the oracle compares against.
#[test]
fn the_pistol_empties_and_reloads_only_under_the_shipped_policy() {
    let Some(content) = content() else {
        return; // resources not fetched; see `just bootstrap`
    };
    let level = LevelId::new("levels/l0").unwrap();
    let ammo = |snapshot: &stalker_engine::GameSnapshot| {
        snapshot
            .gameplay
            .as_ref()
            .unwrap()
            .player
            .weapon_ammo_by_slot[0]
    };

    let fire_until_empty = |config: GameConfig| {
        // Recoil off: this gate is about the clip, and a settling kick would
        // walk the aim off the ground and back into a connection window,
        // where FIRE stops reaching the weapon at all. Recoil has no switch
        // of its own — aim assist is its off switch.
        let config = GameConfig {
            aim_assist: true,
            ..config
        };
        let mut session = GameSession::new(Arc::clone(&content), config).unwrap();
        session.load_level(&level).unwrap();
        session
            .advance(16, vec![stalker_engine::InputCommand::DismissNarrative])
            .unwrap();
        // Aim at the ground: FIRE walks a connection or opens a dialogue
        // whenever one is in the aim window, and l0s0 opens facing both.
        let mut now = 32;
        session
            .advance(
                now,
                vec![stalker_engine::InputCommand::Aim {
                    yaw_delta: 0.0,
                    pitch_delta: -50.0,
                }],
            )
            .unwrap();
        // Bounded well above the twelve rounds it holds: the opening frames
        // swallow shots while the recovered weapon-switch animation runs.
        for _ in 0..40 {
            now += 1_200; // clear of the recovered transition window
            session
                .advance(now, vec![stalker_engine::InputCommand::Fire])
                .unwrap();
            if ammo(&session.snapshot()) == 0 {
                break;
            }
        }
        (session, now)
    };

    let (mut shipped, mut now) = fire_until_empty(GameConfig::default());
    assert_eq!(ammo(&shipped.snapshot()), 0, "the shipped clip empties");
    let carried = shipped.snapshot().inventory.len();

    // Auto reload is off by default: the trigger pull on an empty clip does
    // nothing at all until the player turns it on.
    now += 1_200;
    shipped
        .advance(now, vec![stalker_engine::InputCommand::Fire])
        .unwrap();
    assert_eq!(
        ammo(&shipped.snapshot()),
        0,
        "without the setting an empty trigger pull is inert"
    );

    // With it on, the trigger works the action instead: the clip comes back
    // full without any explicit Reload command, and without spending a round
    // (a fired shot would leave eleven). The refill lands as the reload
    // starts, exactly as the recovered rifle reload fills from its magazine
    // item before the animation plays.
    now += 1_200;
    shipped.set_auto_reload(true);
    shipped
        .advance(now, vec![stalker_engine::InputCommand::Fire])
        .unwrap();
    let auto = shipped.snapshot();
    assert_eq!(ammo(&auto), 12, "firing an empty magazine reloads it");
    assert!(
        auto.gameplay
            .as_ref()
            .unwrap()
            .player
            .reload_animation_active,
        "the trigger pull started the reload animation"
    );

    // The explicit reload key still works the same way. Auto reload goes
    // back off first, or the trigger would keep refilling the clip.
    shipped.set_auto_reload(false);
    now += 4_000;
    for _ in 0..40 {
        now += 1_200;
        shipped
            .advance(now, vec![stalker_engine::InputCommand::Fire])
            .unwrap();
        if ammo(&shipped.snapshot()) == 0 {
            break;
        }
    }
    now += 1_200;
    shipped
        .advance(now, vec![stalker_engine::InputCommand::Reload])
        .unwrap();
    let reloaded = shipped.snapshot();
    assert_eq!(ammo(&reloaded), 12, "the reload always succeeds");
    assert_eq!(
        reloaded.inventory.len(),
        carried,
        "infinite ammunition: the reload consumes no magazine item"
    );

    // Recovered: the clip refills in the frame it empties, so it never
    // reaches zero and the pistol never reloads.
    let (mut recovered, _) = fire_until_empty(GameConfig {
        modern_reload_flow: false,
        ..GameConfig::default()
    });
    assert_eq!(
        ammo(&recovered.snapshot()),
        12,
        "the recovered pistol refills in the same frame"
    );
}

/// The gameplay rules a player tunes live behind Settings > Gameplay. Recoil
/// has no switch of its own: it is on unless aim assist is, and both ship
/// off/on respectively. The two aids start off.
#[test]
fn the_gameplay_settings_have_the_shipped_defaults() {
    let config = GameConfig::default();
    assert!(
        !config.auto_reload,
        "auto reload is an aid the player turns on"
    );
    assert!(
        !config.aim_assist,
        "aim assist ships off, so recoil — its inverse — ships on"
    );
    assert!(
        config.modern_reload_flow,
        "the emptied pistol clip is shipped behavior, not a setting"
    );
}

/// Each weapon has its own recoil pattern, and a burst walks the aim along
/// it. The kick still rises over 100 ms and settles *into* the aim rather
/// than rolling back, so the gun stays where the shot put it; what differs
/// per weapon is the shape of the walk. The sequence is deterministic, which
/// is what makes it learnable.
#[test]
fn each_weapon_walks_the_aim_along_its_own_recoil_pattern() {
    use stalker_engine::items::weapon_slot;

    // The patterns are distinct, non-empty, and all climb (positive pitch),
    // which is what the player pulls against.
    let data = stalker_engine::data::GameData::shipped();
    let pistol = data.weapon_recoil(weapon_slot::PISTOL);
    let ak = data.weapon_recoil(weapon_slot::AK_47);
    let groza = data.weapon_recoil(weapon_slot::GROZA_OC_14);
    let l85 = data.weapon_recoil(weapon_slot::ENFIELD_L85S);
    for pattern in [pistol, ak, groza, l85] {
        assert!(!pattern.is_empty());
        assert!(
            pattern.iter().all(|(pitch, _)| *pitch > 0.0),
            "every step climbs"
        );
    }
    assert_ne!(pistol, ak, "each weapon has its own hand");
    assert_ne!(ak, groza);
    assert_ne!(groza, l85);
    // The AK is the heaviest climber and the pistol the lightest.
    let peak = |pattern: &[(f32, f32)]| pattern.iter().fold(0.0f32, |top, (p, _)| top.max(*p));
    assert!(peak(ak) > peak(groza) && peak(groza) > peak(pistol));
    // Only the AK sweeps across the centre; the Groza leans one way.
    assert!(
        ak.iter().any(|(_, yaw)| *yaw < 0.0) && ak.iter().any(|(_, yaw)| *yaw > 0.0),
        "the AK walks left then back right"
    );
    assert!(
        groza.iter().all(|(_, yaw)| *yaw >= 0.0),
        "the Groza drifts one way"
    );

    let Some(content) = shipped_content() else {
        return; // resources not fetched; see `just bootstrap`
    };
    let mut session = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    session
        .advance(16, vec![stalker_engine::InputCommand::DismissNarrative])
        .unwrap();
    // Aim at the ground so FIRE reaches the weapon rather than a connection,
    // and so the walk has room to climb before the clamp.
    session
        .advance(
            32,
            vec![stalker_engine::InputCommand::Aim {
                yaw_delta: 0.0,
                pitch_delta: -45.0,
            }],
        )
        .unwrap();

    let aim = |session: &GameSession| {
        let gameplay = session.gameplay().expect("a loaded world");
        (gameplay.aim.yaw_degrees, gameplay.aim.pitch_degrees)
    };
    let resting = aim(&session);

    // Fire a burst one host frame at a time and let each kick settle.
    const FRAME_MS: u64 = 16;
    let mut now = 48;
    let mut shots = 0;
    for _ in 0..400 {
        now += FRAME_MS;
        let firing = shots < 3;
        let commands = if firing {
            vec![stalker_engine::InputCommand::Fire]
        } else {
            Vec::new()
        };
        session.advance(now, commands).unwrap();
        let gameplay = session.gameplay().expect("a loaded world");
        if gameplay.weapon_recoil_shot as usize > shots {
            shots = gameplay.weapon_recoil_shot as usize;
        }
        if shots >= 3 && !gameplay.weapon_recoil_active {
            break;
        }
    }
    assert!(shots >= 1, "the burst landed at least one shot");

    // The burst walked the aim up, and it stayed there.
    let (walked_yaw, walked_pitch) = aim(&session);
    let data = stalker_engine::data::GameData::shipped();
    let pattern = data.weapon_recoil(weapon_slot::PISTOL);
    let expected_pitch: f32 = pattern.iter().take(shots).map(|(pitch, _)| pitch).sum();
    let expected_yaw: f32 = pattern.iter().take(shots).map(|(_, yaw)| yaw).sum();
    assert!(
        (walked_pitch - (resting.1 + expected_pitch)).abs() < 0.2,
        "{shots} shots climb the pistol pattern: {} -> {walked_pitch}",
        resting.1
    );
    assert!(
        (walked_yaw - (resting.0 + expected_yaw)).abs() < 0.2,
        "and drift with it: {} -> {walked_yaw}",
        resting.0
    );

    // Aim assist is recoil's off switch: turn it on and nothing moves at all.
    session.set_aim_assist(true);
    let before = aim(&session);
    for _ in 0..40 {
        now += FRAME_MS;
        session
            .advance(now, vec![stalker_engine::InputCommand::Fire])
            .unwrap();
        assert_eq!(aim(&session), before, "the setting suppresses the walk");
    }
}

/// Changing weapons mid-reload takes the old one out of the player's hands.
///
/// The recovered `selectWeaponSlot` drops the request while a reload runs,
/// which leaves the equipment screen and the hands disagreeing: the screen has
/// already emptied the slot, and its frozen clock means the reload cannot
/// expire while the player is in there, so the unequipped weapon stays in hand
/// indefinitely. The shipped flow cancels the reload instead; the oracle's
/// cleared `modern_reload_flow` keeps the recovered refusal.
#[test]
fn changing_weapons_mid_reload_follows_the_equipment_screen() {
    use stalker_engine::items::{item_id, weapon_slot};

    let Some(content) = content() else {
        return;
    };
    let armed = |modern_reload_flow: bool| {
        let mut session = GameSession::new(
            Arc::clone(&content),
            GameConfig {
                modern_reload_flow,
                ..GameConfig::default()
            },
        )
        .unwrap();
        session
            .load_level(&LevelId::new("levels/l0").unwrap())
            .unwrap();
        session.give_item(item_id::AK_47).unwrap();
        session.give_item(item_id::AKS_74U_MAGAZINE).unwrap();
        let mut now = 100;
        session
            .advance(now, [stalker_engine::InputCommand::DismissNarrative])
            .unwrap();
        for _ in 0..20 {
            now += 100;
            session.advance(now, []).unwrap();
        }
        let rifle = |session: &GameSession| {
            session
                .campaign()
                .inventory
                .iter()
                .position(|item| item.item_type == item_id::AK_47)
                .unwrap()
        };
        session.use_item_in_slot(rifle(&session)).unwrap();
        for _ in 0..20 {
            now += 100;
            session.advance(now, []).unwrap();
        }
        // A rifle equips with its implicit magazine already loaded, and the
        // shipped flow refuses to reload a full clip, so spend a round first.
        // Aimed at the ground: FIRE walks a connection or opens a dialogue
        // whenever one is in the aim window, and l0s0 opens facing both.
        now += 100;
        session
            .advance(
                now,
                [stalker_engine::InputCommand::Aim {
                    yaw_delta: 0.0,
                    pitch_delta: -50.0,
                }],
            )
            .unwrap();
        now += 1_200;
        session
            .advance(now, [stalker_engine::InputCommand::Fire])
            .unwrap();
        now += 100;
        session
            .advance(now, [stalker_engine::InputCommand::Reload])
            .unwrap();
        assert!(
            session.gameplay().unwrap().player.reload_animation_active,
            "the rifle is mid-reload",
        );
        session.deactivate_item_in_slot(rifle(&session)).unwrap();
        session
    };

    let shipped = armed(true);
    let player = &shipped.gameplay().unwrap().player;
    assert_eq!(
        player.current_weapon_slot,
        weapon_slot::PISTOL,
        "the unequipped rifle leaves the player's hands",
    );
    assert!(player.equipped_item_instance_ids_by_slot[0].is_none());
    assert!(!player.reload_animation_active, "the reload is cancelled");
    // The magazine and the rounds it loaded are spent either way: the
    // recovered reload commits both when it starts.
    assert_eq!(player.weapon_ammo_by_slot[weapon_slot::AK_47 as usize], 30);

    let recovered = armed(false);
    assert_eq!(
        recovered.gameplay().unwrap().player.current_weapon_slot,
        weapon_slot::AK_47,
        "the recovered guard refuses the switch while a reload runs",
    );
}

/// Enemy hit points distinguish every recovered weapon subgroup within its
/// faction. The recovered game had no enemy health at all — one accuracy roll
/// killed anything — so this is an accepted change.
#[test]
fn each_enemy_archetype_carries_its_own_hit_points() {
    let data = stalker_engine::data::GameData::shipped();
    for (archetype, expected) in stalker_engine::items::EnemyArchetype::ALL
        .into_iter()
        .zip([1, 2, 2, 3, 3, 4, 4, 2, 3, 3, 4, 5, 6])
    {
        assert_eq!(data.enemy_hit_points(archetype), expected);
    }
    // Out-of-table bytes are rejected at the wire, not defaulted here.
    assert!(stalker_engine::items::EnemyArchetype::from_raw(-1).is_none());
    assert!(stalker_engine::items::EnemyArchetype::from_raw(13).is_none());
}

/// Each weapon is worth carrying for a different reason. The pistol remains
/// the infinite-ammo fallback; the AK-47 kills the most per hit and misses the
/// most; the L85 is the surest shot in the game and needs two on anything
/// tough.
#[test]
fn every_weapon_trades_accuracy_against_damage() {
    use stalker_engine::items::weapon_slot;

    let shipped = stalker_engine::data::GameData::shipped();
    let recovered = stalker_engine::data::GameData::recovered();
    let accuracy = |slot: stalker_engine::items::WeaponSlot| shipped.weapon_accuracy(slot);
    assert_eq!(accuracy(weapon_slot::PISTOL), 45);
    assert!(accuracy(weapon_slot::PISTOL) < recovered.weapon_accuracy(weapon_slot::PISTOL));
    assert!(accuracy(weapon_slot::AK_47) < recovered.weapon_accuracy(weapon_slot::AK_47));
    assert!(accuracy(weapon_slot::AK_47) < accuracy(weapon_slot::GROZA_OC_14));
    assert!(accuracy(weapon_slot::GROZA_OC_14) < accuracy(weapon_slot::ENFIELD_L85S));

    let weapon_damage = |slot: stalker_engine::items::WeaponSlot| shipped.weapon_damage(slot);
    assert_eq!(weapon_damage(weapon_slot::PISTOL), 1);
    assert_eq!(weapon_damage(weapon_slot::AK_47), 3);
    assert_eq!(weapon_damage(weapon_slot::GROZA_OC_14), 2);
    assert_eq!(weapon_damage(weapon_slot::ENFIELD_L85S), 2);

    // What the numbers mean at the table: shots to drop a representative
    // member of each faction.
    let shots = |slot: stalker_engine::items::WeaponSlot,
                 archetype: stalker_engine::items::EnemyArchetype| {
        (shipped.enemy_hit_points(archetype) + weapon_damage(slot) - 1) / weapon_damage(slot)
    };
    // Bandit, stalker, mercenary, military.
    for (slot, expected) in [
        (weapon_slot::PISTOL, [1, 2, 3, 4]),
        (weapon_slot::AK_47, [1, 1, 1, 2]),
        (weapon_slot::GROZA_OC_14, [1, 1, 2, 2]),
        (weapon_slot::ENFIELD_L85S, [1, 1, 2, 2]),
    ] {
        let measured = [
            stalker_engine::items::EnemyArchetype::PistolBandit,
            stalker_engine::items::EnemyArchetype::StalkerAk47,
            stalker_engine::items::EnemyArchetype::MercenaryAk47,
            stalker_engine::items::EnemyArchetype::MilitaryAk47,
        ]
        .map(|archetype| shots(slot, archetype));
        assert_eq!(
            measured, expected,
            "shots to drop each faction with {slot:?}"
        );
    }
}

/// The PDA map draws the rooms the player has stood in, so the engine records
/// them. Cleared is not a substitute: a room can be walked through without a
/// fight, and one can be cleared from its doorway.
#[test]
fn arriving_in_a_room_records_it_as_visited() {
    let Some(content) = content() else {
        return;
    };
    let mut session = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    let visited = |session: &GameSession| {
        let gameplay = session.gameplay().unwrap();
        gameplay.visited_by_location[gameplay.current_location.max(0) as usize].clone()
    };

    // The opening room, and only it.
    let opening = visited(&session);
    assert!(opening[0], "the room the campaign opens in");
    assert!(
        opening[1..].iter().all(|room| !room),
        "no room the player has not stood in",
    );

    // The record survives a save round trip, and an older save without one
    // restores into the recovered shape rather than a short table.
    let mut save = session.save();
    save.snapshot
        .gameplay
        .as_mut()
        .unwrap()
        .visited_by_location
        .clear();
    let mut restored = GameSession::new(content, GameConfig::default()).unwrap();
    restored.restore(save).unwrap();
    let table = &restored.gameplay().unwrap().visited_by_location;
    assert_eq!(table.len(), stalker_engine::locations::LOCATION_COUNT);
    assert!(table
        .iter()
        .all(|location| location.len() == stalker_engine::MAX_SECTIONS));
}

/// Two shipped rules about what the player is armed with: the l5 Coward quest
/// hands over an AK while retaining its recovered camp unlock/map/trigger
/// completion, and a full clip refuses a reload instead of spending a
/// magazine on nothing. Both clear with the oracle's flags.
#[test]
fn the_l5_coward_quest_arms_the_player_and_a_full_clip_refuses_a_reload() {
    use stalker_engine::items::{item_id, weapon_slot};

    let Some(content) = content() else {
        return;
    };
    let carries = |session: &GameSession, raw: stalker_engine::items::ItemId| {
        session
            .campaign()
            .inventory
            .iter()
            .any(|item| item.item_type == raw)
    };
    let shipped_tree = match shipped_content() {
        Some(shipped) => shipped,
        None => return,
    };
    let finish_coward = |shipped: bool| {
        let content = if shipped {
            Arc::clone(&shipped_tree)
        } else {
            Arc::clone(&content)
        };
        let mut session = GameSession::new(content, GameConfig::default()).unwrap();
        session
            .load_level(&LevelId::new("levels/l5").unwrap())
            .unwrap();
        // Out of the opening narrative first: a conversation mounts over the
        // playing world, not over the scroll.
        session
            .advance(100, [stalker_engine::InputCommand::DismissNarrative])
            .unwrap();
        session.advance(200, []).unwrap();
        session.enter_section_for_diagnostic(10, 0).unwrap();
        session.advance(300, []).unwrap();
        let (coward, target_yaw, target_pitch, aim_yaw, aim_pitch) = {
            let gameplay = session.gameplay().unwrap();
            let coward = gameplay.interactive_trigger_codes[10]
                .iter()
                .position(|code| *code == stalker_engine::items::TriggerCode(15))
                .expect("l5s10 carries Coward's recovered trigger");
            (
                coward,
                gameplay.interactives.yaw_degrees[coward],
                (gameplay.interactives.min_pitch_degrees[coward]
                    + gameplay.interactives.max_pitch_degrees[coward])
                    / 2.0,
                gameplay.aim.yaw_degrees,
                gameplay.aim.pitch_degrees,
            )
        };
        session
            .advance(
                400,
                [stalker_engine::InputCommand::Aim {
                    yaw_delta: target_yaw - aim_yaw,
                    pitch_delta: target_pitch - aim_pitch,
                }],
            )
            .unwrap();
        session
            .advance(500, [stalker_engine::InputCommand::Fire])
            .unwrap();
        assert_eq!(
            session
                .dialogue_view()
                .unwrap()
                .expect("Coward opens")
                .dialogue
                .as_str(),
            if shipped { "coward-shipped" } else { "coward" },
        );
        // Walk the two recovered choice presses to the shared completion.
        session
            .advance(
                600,
                [stalker_engine::InputCommand::DialogueChoice { index: 0 }],
            )
            .unwrap();
        session
            .advance(
                700,
                [stalker_engine::InputCommand::DialogueChoice { index: 0 }],
            )
            .unwrap();
        assert!(session.campaign().flags.contains("map-available"));
        assert!(session
            .campaign()
            .unlocked_locations
            .contains("go-to-stalkers-camp"));
        assert_eq!(
            session.gameplay().unwrap().interactive_trigger_codes[10][coward],
            stalker_engine::items::TriggerCode(0),
            "the l5 speaker is spent by the original quest completion"
        );
        assert_eq!(
            session.gameplay().unwrap().mode,
            stalker_engine::PlayMode::Playing,
        );
        session
    };
    assert!(
        carries(&finish_coward(true), item_id::AK_47),
        "the shipped l5 quest hands over a rifle",
    );
    assert!(
        !carries(&finish_coward(false), item_id::AK_47),
        "the recovered l5 quest hands over nothing",
    );

    // A rifle equips loaded, so a reload has nothing to do and must not spend
    // the spare magazine the player is carrying.
    let mut session = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    session.give_item(item_id::AK_47).unwrap();
    session.give_item(item_id::AKS_74U_MAGAZINE).unwrap();
    let rifle = session
        .campaign()
        .inventory
        .iter()
        .position(|item| item.item_type == item_id::AK_47)
        .unwrap();
    session.use_item_in_slot(rifle).unwrap();
    let mut now = 100;
    session
        .advance(now, [stalker_engine::InputCommand::DismissNarrative])
        .unwrap();
    for _ in 0..20 {
        now += 100;
        session.advance(now, []).unwrap();
    }
    let magazines = |session: &GameSession| {
        session
            .campaign()
            .inventory
            .iter()
            .filter(|item| item.item_type == item_id::AKS_74U_MAGAZINE)
            .count()
    };
    let before = magazines(&session);
    let loaded =
        session.gameplay().unwrap().player.weapon_ammo_by_slot[weapon_slot::AK_47 as usize];
    now += 100;
    session
        .advance(now, [stalker_engine::InputCommand::Reload])
        .unwrap();
    assert_eq!(
        magazines(&session),
        before,
        "a full clip spends no magazine"
    );
    assert_eq!(
        session.gameplay().unwrap().player.weapon_ammo_by_slot[weapon_slot::AK_47 as usize],
        loaded,
    );
    assert!(!session.gameplay().unwrap().player.reload_animation_active);
}

/// The road to the three camps can end in one of five independent one-section
/// encounter maps. The roll is the campaign's own seeded generator, so a seed
/// replays the ambush; the oracle's cleared flag restores the recovered
/// straight line.
#[test]
fn the_road_to_a_camp_can_be_ambushed() {
    use stalker_engine::encounter::{plan, MAX_ENCOUNTER_ENEMIES};

    // The tables are shipped data; the recovered set has none at all.
    let shipped = stalker_engine::data::GameData::shipped();
    let table = shipped.encounters().expect("the shipped set ambushes");
    assert!(
        stalker_engine::data::GameData::recovered()
            .encounters()
            .is_none(),
        "the recovered game has no ambush data"
    );
    // The rosters escalate, and only the gauntlet pays nothing.
    let bandits = table.roster_for(1).expect("the road to the stalkers' camp");
    let mercenaries = table.roster_for(6).expect("the road to the second camp");
    let gauntlet = table.roster_for(12).expect("the last road");
    use stalker_engine::items::EnemyArchetype::*;
    assert_eq!(
        (bandits.base, bandits.promoted),
        (BanditAk47, Some(MercenaryEnfield))
    );
    assert_eq!(
        (mercenaries.base, mercenaries.promoted),
        (MercenaryEnfield, Some(StalkerEnfield))
    );
    assert_eq!((gauntlet.base, gauntlet.promoted), (MilitaryEnfield, None));
    assert!(bandits.rewards && mercenaries.rewards && !gauntlet.rewards);
    assert_eq!(
        table
            .maps
            .iter()
            .map(|map| (map.level, map.map_location))
            .collect::<Vec<_>>(),
        vec![(17, 0), (18, 3), (19, 8), (20, 10), (21, 7), (22, 13)],
        "l17-l22 are the standalone l0s1/l3s0/l8s0/l10s7/l7s9/l13s0 copies",
    );
    // Every base is the most experienced of its band, which is the claim the
    // roster makes about itself.
    for (roster, band) in [(bandits, 0..=3), (mercenaries, 4..=6), (gauntlet, 10..=12)] {
        let best = band
            .clone()
            .filter_map(stalker_engine::items::EnemyArchetype::from_raw)
            .max_by_key(|archetype| {
                stalker_engine::data::GameData::recovered().kill_experience(*archetype)
            })
            .unwrap();
        assert_eq!(roster.base, best, "band {band:?} names its best");
    }
    // Nowhere else is ambushed.
    for location in 0..stalker_engine::locations::LOCATION_COUNT as i32 {
        if ![1, 6, 12].contains(&location) {
            assert!(table.roster_for(location).is_none(), "location {location}");
        }
    }

    // The roll: about three journeys in ten, in one of the three rooms, and
    // stocked from the destination's roster.
    // The classic first road, l0 to the stalkers' camp. Its origin sources
    // the l17 copy, so that one room must never ambush it: walking out of
    // l0 into a copy of l0s1 reads as two of the same level.
    let mut random = stalker_engine::JavaRandom::new(20_260_823);
    let mut ambushed = 0;
    let mut maps = std::collections::BTreeSet::new();
    let mut archetypes = std::collections::BTreeSet::new();
    let journeys = 400;
    for _ in 0..journeys {
        if let Some(encounter) = plan(table, 0, -1, 1, MAX_ENCOUNTER_ENEMIES, &mut random) {
            ambushed += 1;
            maps.insert(encounter.map.level);
            archetypes.extend(encounter.archetypes.iter().copied());
            assert!(table.maps.contains(&encounter.map));
            assert_ne!(
                encounter.map.map_location, 0,
                "no ambush wears a room copied from the level just left"
            );
        }
    }
    let rate = 100 * ambushed / journeys;
    assert!(
        (table.chance_percent - 8..=table.chance_percent + 8).contains(&rate),
        "about {}% of journeys are ambushed, measured {rate}%",
        table.chance_percent,
    );
    assert_eq!(
        maps.len(),
        table.maps.len() - 1,
        "every map except the origin's own copy gets used"
    );
    assert_eq!(
        archetypes,
        [
            stalker_engine::items::EnemyArchetype::BanditAk47,
            stalker_engine::items::EnemyArchetype::MercenaryEnfield,
        ]
        .into_iter()
        .collect(),
        "bandits, and the mercenaries that stand with them",
    );

    // A road whose origin sources no pool room draws from the whole pool.
    let mut random = stalker_engine::JavaRandom::new(20_260_824);
    let mut maps = std::collections::BTreeSet::new();
    for _ in 0..400 {
        if let Some(encounter) = plan(table, 1, -1, 6, MAX_ENCOUNTER_ENEMIES, &mut random) {
            maps.insert(encounter.map.level);
        }
    }
    assert_eq!(
        maps.len(),
        table.maps.len(),
        "a neutral origin uses the whole pool"
    );

    // The gauntlet is military all the way down, and leaves nothing. Its
    // origin here sources the l20 copy, which therefore never appears.
    let mut random = stalker_engine::JavaRandom::new(7);
    for _ in 0..200 {
        if let Some(encounter) = plan(table, 10, -1, 12, MAX_ENCOUNTER_ENEMIES, &mut random) {
            assert!(encounter
                .archetypes
                .iter()
                .all(|archetype| *archetype
                    == stalker_engine::items::EnemyArchetype::MilitaryEnfield));
            assert_eq!(encounter.reward, None);
            assert_ne!(encounter.map.map_location, 10);
        }
    }
}

/// The PDA is reachable two ways, and the second is the merchants: the first
/// two tiers stock it at 200, ahead of their supplies, so a player who walked
/// past the body in the opening room is not locked out of the map. The AK-47
/// costs 1000 so a starting player can afford the rifle the shipped
/// balance makes a *choice* rather than an upgrade. The body itself is in the
/// compiled level source; `stalker-play-export`'s source tests cover it.
#[test]
fn the_pda_and_the_starting_rifle_are_priced_to_be_reachable() {
    use stalker_engine::items::{item_id, MerchantTier, PDA};

    let shipped = stalker_engine::data::GameData::shipped();
    let recovered = stalker_engine::data::GameData::recovered();
    // The recovered set is untouched; the shipped one differs in two rows
    // and in admitting the PDA at all.
    assert_eq!(recovered.item_price(item_id::AK_47), 1_500);
    assert_eq!(recovered.item_price(PDA), 0);
    assert!(!recovered.carryable(PDA));
    assert_eq!(shipped.item_price(item_id::AK_47), 1_000);
    assert_eq!(shipped.item_price(PDA), 200);
    assert!(shipped.carryable(PDA));
    for other in [
        item_id::GROZA_OC_14,
        item_id::ENFIELD_L85S,
        item_id::FIELD_FIRST_AID_KIT,
        item_id::SEVA_FLAK_JACKET,
        item_id::LEATHER_JACKET,
        item_id::ANTI_RADIATION_COMPLEX,
    ] {
        assert_eq!(shipped.item_price(other), recovered.item_price(other));
    }

    // The first two tiers lead with it; the rest of each list is recovered.
    for tier in [MerchantTier::Basic, MerchantTier::Standard] {
        let stocked = shipped.merchant_stock(tier);
        let recovered_stock = recovered.merchant_stock(tier);
        assert_eq!(
            stocked.first().copied(),
            Some(PDA),
            "{tier:?} leads with it"
        );
        assert_eq!(
            &stocked[1..],
            recovered_stock,
            "{tier:?} otherwise unchanged"
        );
    }
    // The full merchant is exactly the recovered list. The Jellyfish keeps
    // its single missable l2 body by design: some things the Zone only
    // offers once.
    assert_eq!(
        shipped.merchant_stock(MerchantTier::Full),
        recovered.merchant_stock(MerchantTier::Full)
    );
    // The inert flashlight and the unresolved 105 have no shipped price:
    // nothing in the campaign can hold them, so a price would be dead data.
    // The recovered rows keep their evidence values.
    for (raw, recovered_price) in [(104, 50), (105, 350)] {
        assert_eq!(shipped.item_price(stalker_engine::items::ItemId(raw)), 0);
        assert_eq!(
            recovered.item_price(stalker_engine::items::ItemId(raw)),
            recovered_price
        );
    }
}
