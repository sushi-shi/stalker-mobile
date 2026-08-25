//! Per-subsystem live-path differential scenarios for the gameplay world.
//!
//! **Retired comparisons.** Two of the four retired campaign/inventory scenarios
//! live in this file (the other two in `n70_campaign_oracle.rs`); all are
//! `#[ignore]`d: the shipped game deliberately no longer reproduces the
//! recovered inventory, equipment and armour rules, so holding it to the
//! transliteration frame-for-frame in those areas compares two intended
//! behaviours and fails by design. The recovered rules themselves remain
//! documented in `docs/BEHAVIORAL_DIFFERENCES.md` and executable in the
//! transliteration; the divergences are:
//!
//!   * removing a carried item also clears its equipped slot, where the
//!     recovered `removeInventoryItem` leaves the slot naming the item that
//!     is no longer carried; and
//!   * equipping a suit replaces the previous suit's protection, where the
//!     recovered `assignEquippedItemSlot` only overwrites the slot ID and
//!     never subtracts the old contribution, so recovered protection stacks
//!     with every armour ever worn.
//!
//! Everything else in this file still runs and still compares exactly.
//!
//! The shared reference/candidate harness — the lockstep `Pair`, the state
//! `Trace`, the audio trace, and the steering helpers — lives in the crate
//! body (`src/lib.rs`) so the campaign-length acceptance runs share it; see
//! the crate documentation for the comparison contract.

use std::sync::Arc;

use stalker_content::LevelId;
use stalker_engine::items::MerchantTier;
use stalker_engine::{AimKey, GameConfig, GameEvent, GameSession, InputCommand};
use stalker_game_xlat::inventory as reference_inventory;
use stalker_game_xlat::screens::ScreenRef;
use stalker_game_xlat::world_mode::WorldMode;
use stalker_gameplay_oracle::{
    content, jar_path, oracle_config, ride_to_arrival, scratch, travel_to_enemy_section,
    AudioTrace, Cleanup, Pair, N70_CANVAS,
};
use stalker_linux::input::HostKey;
use stalker_linux::session::Session;
use stalker_platform::AudioEvent;

#[test]
fn a_new_game_matches_the_reference_baseline() {
    let Some((pair, _cleanup)) = Pair::boot("new-game", 0x5EED_0001) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    pair.compare_items("new game");
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.health, 100);
    assert_eq!(trace.ammo, [12, 0, 0, 0]);
    assert_eq!(trace.player_level, 1);
    assert_eq!(trace.location, 0);
    assert!(!trace.map_available);
    assert_eq!(
        trace.repeatable,
        (0..17).map(|id| id == 1).collect::<Vec<bool>>(),
        "only the first camp is repeatable on a fresh game"
    );
}

#[test]
fn the_bandit_encounter_matches_frame_for_frame() {
    let Some((mut pair, _cleanup)) = Pair::boot("encounter", 0x5EED_0002) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    travel_to_enemy_section(&mut pair);
    let enemy_count = pair.candidate.gameplay().unwrap().enemies.count;
    assert!(enemy_count > 0, "the destination section has enemies");

    let mut kills = 0usize;
    for _ in 0..1_500 {
        let (trace, _, _) = pair.candidate_trace();
        if trace.cleared && trace.dying == -1 {
            break;
        }
        if trace.hostile {
            pair.fire();
            continue;
        }
        if trace.active >= 0 && trace.visible_undefeated > 0 {
            let target =
                pair.candidate.gameplay().unwrap().enemies.yaw_degrees[trace.active as usize];
            let (_, yaw, _) = pair.candidate_trace();
            if (target - yaw).abs() > 6.0 && !trace.snap {
                let (key, delta) = if target > yaw {
                    (HostKey::Left, 2.0)
                } else {
                    (HostKey::Right, -2.0)
                };
                pair.step(
                    &[key],
                    vec![InputCommand::Aim {
                        yaw_delta: delta,
                        pitch_delta: 0.0,
                    }],
                    100,
                );
                continue;
            }
        }
        pair.idle(1, 100);
    }
    let (trace, _, _) = pair.candidate_trace();
    assert!(trace.cleared, "the encounter section was cleared");
    kills += trace.defeated.iter().filter(|defeated| **defeated).count();
    assert_eq!(kills, enemy_count, "every enemy was defeated");
    assert!(
        trace.experience > 0,
        "kill experience was awarded on both sides (they matched every frame)"
    );
    pair.compare_items("after the clear rewards");
    assert!(
        pair.events
            .iter()
            .any(|event| matches!(event, GameEvent::EnemyDefeated { .. })),
        "the candidate reported the defeats"
    );
    // The per-frame audio comparison was live, not vacuous: the walk into
    // the section played footsteps and the pistol fired, all matched
    // event-for-event above.
    let audio = pair.reference.audio_events();
    assert!(
        audio.contains(&AudioEvent::Started(5)),
        "the section walk played footsteps"
    );
    assert!(
        audio.contains(&AudioEvent::Started(4)),
        "the pistol fire cue played"
    );

    // The cleared section persists across a save round-trip. The restoring
    // session is configured the way this one is, so the two states are
    // comparable field for field.
    let save = pair.candidate.save().to_bytes().unwrap();
    let mut restored = GameSession::new(content(), oracle_config()).unwrap();
    restored
        .restore(stalker_engine::SaveGame::from_bytes(&save).unwrap())
        .unwrap();
    assert_eq!(
        restored.snapshot().gameplay,
        pair.candidate.snapshot().gameplay
    );

    // A record carries campaign state, never a rule: restoring the same
    // bytes into a session that ships the modernization gets the
    // modernization, not the cleared flag the save was written under.
    let mut modern = GameSession::new(content(), GameConfig::default()).unwrap();
    modern
        .restore(stalker_engine::SaveGame::from_bytes(&save).unwrap())
        .unwrap();
    let modern_gameplay = modern
        .snapshot()
        .gameplay
        .expect("the record carries a world");
    assert!(
        modern_gameplay.slot_accurate_item_selection,
        "the restoring session's policy won over the record's"
    );
    assert!(
        !pair
            .candidate
            .snapshot()
            .gameplay
            .expect("a loaded world")
            .slot_accurate_item_selection,
        "the oracle candidate itself still runs the recovered removal"
    );

    let candidate_gameplay = pair.candidate.snapshot().gameplay.expect("a loaded world");
    assert_eq!(
        (
            modern_gameplay.defeated,
            modern_gameplay.cleared_by_location,
            modern_gameplay.enemies,
        ),
        (
            candidate_gameplay.defeated,
            candidate_gameplay.cleared_by_location,
            candidate_gameplay.enemies,
        ),
        "installing the policy moved no campaign state"
    );
}

#[test]
fn hostile_fire_kills_the_player_into_the_timed_death_mode() {
    let Some((mut pair, _cleanup)) = Pair::boot("death", 0x5EED_0003) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    travel_to_enemy_section(&mut pair);

    // Stand still and let the bandits work. Every frame is compared, so the
    // damage rolls, the defense arithmetic, and the latch behave identically
    // on both sides all the way down.
    let mut died = false;
    for _ in 0..4_000 {
        let (trace, _, _) = pair.candidate_trace();
        if trace.mode == "death" {
            died = true;
            break;
        }
        pair.idle(1, 100);
    }
    assert!(died, "the bandits eventually killed an unarmored player");
    assert!(pair.candidate_trace().0.health <= 0);
    // Every hit played the shared RIFLE_FIRE cue ducked to level 50 under
    // the open damage window, with the recovered 100 ms vibration — all
    // matched frame-for-frame above.
    let audio = pair.reference.audio_events();
    assert!(
        audio.contains(&AudioEvent::Volume {
            player: 1,
            level: 50
        }),
        "the hit cue ducked under the damage window"
    );
    assert!(
        pair.reference.vibration_requests().contains(&100),
        "applyDamage vibrated for the recovered 100 ms"
    );
    assert!(
        pair.events
            .iter()
            .any(|event| matches!(event, GameEvent::PlayerDied)),
        "the candidate reported the death"
    );

    // The DEATH mode holds for its 3000 ms deadline on both sides. Step
    // compared frames up to just before the deadline, then take the expiry
    // frame uncompared: the reference returns to the menu — the end of the
    // comparable window — while the candidate reports game over.
    let deadline = pair
        .candidate
        .gameplay()
        .unwrap()
        .timed_mode_deadline_millis;
    loop {
        let trace = pair.candidate_trace().0;
        assert_eq!(trace.mode, "death");
        if trace.simulation_time_millis + 100 >= i64::from(deadline) {
            break;
        }
        pair.idle(1, 100);
    }
    pair.step_unchecked(100);
    assert_ne!(
        pair.reference.active_screen(),
        Some(ScreenRef::Gameplay),
        "the reference's DEATH deadline returned it to the menu"
    );
    assert!(
        pair.events
            .iter()
            .any(|event| matches!(event, GameEvent::GameOver)),
        "the candidate reported game over at the deadline"
    );
}

#[ignore = "retired: the modern game deliberately diverges from the recovered inventory/equipment/armor rules; see docs/BEHAVIORAL_DIFFERENCES.md"]
#[test]
fn inventory_operations_match_the_live_reference() {
    let Some((mut pair, _cleanup)) = Pair::boot("inventory", 0x5EED_0004) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    let remove = |pair: &mut Pair, raw: i16| {
        {
            let (state, _world, _hud) = pair.reference.interaction_parts();
            reference_inventory::remove_inventory_item(state, raw);
        }
        pair.candidate
            .remove_item(stalker_engine::items::ItemId(raw))
            .unwrap();
        pair.compare("remove");
        pair.compare_items("remove");
    };

    // An AK-47 implies its magazine — but the implicit magazine activates
    // *before* the rifle lands in the inventory, so it cannot load and the
    // magazine item stays held. Preserved quirk on both sides.
    pair.give(117);
    assert_eq!(pair.candidate_trace().0.ammo[1], 0);
    assert!(
        pair.candidate
            .campaign()
            .inventory
            .iter()
            .any(|item| item.item_type == stalker_engine::items::ItemId(107)),
        "the implicit magazine stays held"
    );
    // Activating the rifle switches to it and loads the held magazine.
    pair.activate(117);
    assert_eq!(pair.candidate_trace().0.ammo[1], 30);
    // Money pickups self-activate into the balance.
    pair.give(140);
    assert_eq!(pair.candidate_trace().0.money, 100);
    // First-aid kits at full health still consume themselves.
    pair.give(101);
    pair.activate(101);
    // Armor raises the bullet defense both sides read in combat.
    pair.give(110);
    pair.activate(110);
    // The pistol can never be removed; a rifle can.
    remove(&mut pair, 116);
    remove(&mut pair, 117);
    // Quest items cap at the five recovered slots.
    for _ in 0..6 {
        pair.give(127);
    }
    // Frames after the edits stay in lockstep.
    pair.idle(5, 100);
    pair.compare_items("after inventory frames");
}

#[test]
fn a_speaker_trigger_opens_the_ledger_bound_dialogue_in_the_live_world() {
    // The stalker camp (`/l1`) holds Wonk, Fence, Rusty, and Galosh in its
    // spawn section.
    let Some((mut pair, _cleanup)) = Pair::boot_at("speaker", 0x5EED_0005, 1) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    // Find a speaker-range interactive in the spawn section from the shared
    // level data.
    let (index, code) = {
        let gameplay = pair.candidate.gameplay().unwrap();
        gameplay.interactive_trigger_codes[gameplay.current_section]
            .iter()
            .enumerate()
            .find(|(_, code)| (4..=21).contains(&code.0))
            .map(|(index, code)| (index, *code))
            .expect("the spawn section has a speaker interactive")
    };
    pair.fire_at_interactive(index);

    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "dialogue", "both sides entered dialogue mode");
    let expected = stalker_content::n70_dialogue_bindings()
        .iter()
        .find(|binding| binding.speaker_id == code.0)
        .expect("the ledger binds every speaker code")
        .id
        .clone();
    assert!(
        pair.events.iter().any(|event| matches!(
            event,
            GameEvent::DialogueStarted { dialogue } if dialogue.as_str() == expected
        )),
        "the candidate opened {expected} for speaker code {code:?}"
    );
    let view = pair
        .candidate
        .dialogue_view()
        .unwrap()
        .expect("a live conversation is open");
    assert_eq!(view.dialogue.as_str(), expected);
}

/// Radiation on the recovered radioactive marsh section of `/l5`: the
/// once-per-second tick, the 7-damage hot class, the truncating defense
/// average, the anti-radiation drain and refill, and the 500 ms overlay
/// release — all compared frame for frame on the live path.
#[test]
fn radiation_ticks_protection_and_mitigation_match_frame_for_frame() {
    let Some((mut pair, _cleanup)) = Pair::boot_at("radiation", 0x5EED_0006, 5) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    // `/l5` section 2 carries radiation class 1 and no enemies.
    pair.enter_section_diagnostic(2, 0);
    pair.compare_items("after the radioactive section load");

    // Unprotected: 7 damage per 1000 ms tick, overlay flashing 500 of every
    // 1000 ms. Both the tick cadence and the flag are in the frame trace.
    let start_health = pair.candidate_trace().0.health;
    let mut saw_radiation_flag = false;
    for _ in 0..46 {
        pair.idle(1, 100);
        if pair.candidate_trace().0.radiation {
            saw_radiation_flag = true;
        }
    }
    let after_unprotected = pair.candidate_trace().0.health;
    assert!(saw_radiation_flag, "the radiation overlay flag toggled");
    assert!(
        after_unprotected < start_health,
        "unprotected radiation damaged the player"
    );
    assert_eq!((start_health - after_unprotected) % 7, 0, "7 per hot tick");

    // The ecologist suit's 80/90 defenses average to a truncated 85%, so a
    // hot tick drops to 7 - (7 * 85) / 100 = 2.
    pair.give(115);
    pair.activate(115);
    let before_suit = pair.candidate_trace().0.health;
    for _ in 0..30 {
        pair.idle(1, 100);
    }
    let after_suit = pair.candidate_trace().0.health;
    assert_eq!((before_suit - after_suit) % 2, 0, "2 per mitigated tick");
    assert!(
        before_suit - after_suit <= 8,
        "the suit mitigated the ticks"
    );

    // The anti-radiation complex blocks ticks entirely while its 20 000 ms
    // charge drains by the frame delta.
    pair.give(103);
    pair.activate(103);
    let protected_health = pair.candidate_trace().0.health;
    for _ in 0..30 {
        pair.idle(1, 100);
    }
    assert_eq!(
        pair.candidate_trace().0.health,
        protected_health,
        "no radiation damage while the complex is active"
    );
    // A first-aid kit through the live 3-key input path heals mid-field.
    pair.give(101);
    pair.step(&[HostKey::Digit(3)], vec![InputCommand::UseFirstAid], 100);
    pair.compare_items("after the field heal");
    // Drain the remaining charge; ticks resume afterwards.
    for _ in 0..170 {
        pair.idle(1, 100);
    }
    let resumed_from = pair.candidate_trace().0.health;
    for _ in 0..25 {
        pair.idle(1, 100);
    }
    assert!(
        pair.candidate_trace().0.health < resumed_from,
        "radiation resumed after the complex expired"
    );
}

/// The complete recovered map-travel flow on `/l14`: the map unlock, the
/// arrival commit with its mission reward and phase writes — including the
/// farmable every-open quirk — the journal, the selection scans, the
/// wall-clock marker journey, the save on completion, and the arrival load
/// of the stalker camp with its quest-slot and map wipe.
#[test]
fn map_travel_between_locations_matches_the_reference() {
    let Some((mut pair, _cleanup)) = Pair::boot_at("map-travel", 0x5EED_0007, 14) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    // The engine's recovered `/d` marker positions must agree with the live
    // Hud table the reference journey animation runs on.
    {
        let reference_positions = pair
            .reference
            .runtime()
            .hud
            .state
            .map_location_positions
            .clone()
            .expect("loadLocation initialized the map positions");
        let candidate_positions =
            stalker_engine::locations::map_location_positions(pair.candidate.content())
                .expect("the /d composite table yields every marker");
        let reference_pairs: Vec<[i32; 2]> = reference_positions.to_vec();
        assert_eq!(reference_pairs, candidate_positions.to_vec());
    }

    // Find the map unlock, open the map: `commitMapTravelSelection` pays the
    // sewerage-CD mission (330 XP, Hose to phase 2) and closes location 14.
    pair.give(100);
    assert!(pair.candidate_trace().0.map_available);
    pair.press_map_key();
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "world-map");
    assert_eq!(trace.experience, 330);
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "hose"),
        Some(&("hose", 2))
    );
    assert!(trace.closed[14], "a non-camp location is spent on arrival");
    pair.compare_journal("first map open");

    // Confirming on the location you stand on returns to play; opening again
    // pays the arrival reward a second time — the preserved farmable quirk —
    // and 660 XP crosses the level-6 band on the next Playing frames.
    pair.press_map_key();
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    pair.idle(2, 100);
    pair.press_map_key();
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.experience, 660);
    pair.press_map_key();
    pair.idle(2, 100);
    assert_eq!(pair.candidate_trace().0.player_level, 6);
    pair.press_map_key();

    // The selection scans: with only the first camp available, LEFT wraps the
    // whole table onto location 1, and RIGHT walks back down onto the spent
    // location 14 itself — closed, but always available to the player
    // standing on it.
    pair.press_map_next();
    assert_eq!(pair.candidate_trace().0.selected, 1);
    pair.press_map_previous();
    assert_eq!(
        pair.candidate_trace().0.selected,
        14,
        "the current location overrides its own closed entry"
    );
    pair.press_map_next();
    assert_eq!(pair.candidate_trace().0.selected, 1);

    // Confirm: the journey starts on the wall clock and the current location
    // moves immediately; the marker only catches up later.
    pair.press_map_key();
    let trace = pair.candidate_trace().0;
    assert!(trace.travel_active);
    assert_eq!(trace.location, 1);
    assert_eq!(trace.mode, "world-map");

    // A second confirm during the journey is consumed without restarting.
    pair.press_map_key();
    assert!(pair.candidate_trace().0.travel_active);

    // Ride the marker to arrival: completion latches on a paint, the next
    // update saves and asks to load, and the two load frames land in the
    // stalker camp with the map and quest slots wiped.
    for _ in 0..600 {
        if pair.candidate_trace().0.mode == "playing" {
            break;
        }
        pair.idle(1, 100);
    }
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing", "the journey arrived");
    assert_eq!(trace.location, 1);
    assert_eq!(trace.section, 0, "the camp's arrival section");
    // `loadLocation` drops the map on every location load — but the camp's
    // empty spawn section awards its clear-reward table the moment it loads,
    // and that table holds exactly the map unlock (item 100), which
    // self-activates. The map therefore survives arrival at the camp, and
    // both sides agreed on every frame of that chain.
    assert!(
        trace.map_available,
        "the camp's spawn clear reward re-grants the map"
    );
    // Three map opens on the mission location paid the 330-XP arrival
    // reward three times (the third open was the one that selected the
    // destination), and the total rode the journey into the camp.
    assert_eq!(
        trace.experience, 990,
        "the campaign XP survived the journey"
    );
    assert!(
        pair.events
            .iter()
            .any(|event| matches!(event, GameEvent::LocationLoaded { location: 1 })),
        "the candidate reported the arrival"
    );
    assert!(
        pair.reference.has_save(),
        "the reference wrote the travel save"
    );
    pair.compare_items("after the arrival load");

    // The camp is fully live after arrival: its spawn speakers respond.
    let speaker = pair.candidate.gameplay().unwrap().interactive_trigger_codes[0]
        .iter()
        .position(|code| (4..=21).contains(&code.0))
        .expect("the camp spawn section has speakers");
    pair.fire_at_interactive(speaker);
    assert_eq!(pair.candidate_trace().0.mode, "dialogue");
}

/// The kobold finale jump, the quest-item-gated connections of `/l16`, the
/// kainazovskiy handoff, and the complete ending state machine down to the
/// timed ENDING expiry and the continue-profile erasure.
#[ignore = "retired: the modern game deliberately diverges from the recovered inventory/equipment/armor rules; see docs/BEHAVIORAL_DIFFERENCES.md"]
#[test]
fn the_kobold_finale_quest_gates_and_ending_match_the_reference() {
    let Some((mut pair, _cleanup)) = Pair::boot_at("ending", 0x5EED_0008, 15) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    // Stack the three recovered armors to a full 100% bullet defense
    // (45 + 30 + 25) so the shelter's bandits cannot end the run early; the
    // stacking arithmetic itself is compared on both sides.
    for armor in [113, 114, 112] {
        pair.give(armor);
        pair.activate(armor);
    }

    // Kobold waits in `/l15` section 8 behind three bandits.
    pair.enter_section_diagnostic(8, 0);
    pair.clear_visible_enemies();
    let kobold = pair.interactive_with_code(19);
    pair.fire_at_interactive(kobold);
    assert_eq!(pair.candidate_trace().0.mode, "dialogue");

    // Phase 1 runs four single-choice presses; the fourth is the finale
    // jump: kobold to phase 0, location 16 closed at departure, and the
    // world asking to load with no save written.
    pair.press_dialogue();
    pair.press_dialogue();
    pair.press_dialogue();
    pair.press_dialogue();
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "load-location", "the jump asked to load");
    assert_eq!(trace.location, 16);
    assert!(trace.closed[16]);
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "kobold"),
        Some(&("kobold", 0))
    );
    pair.idle(1, 100);
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing");
    assert_eq!(trace.section, 0, "the shelter's arrival section");
    assert!(!pair.reference.has_save(), "the finale jump writes no save");

    // The way onward is gated on quest item 127, which Kobold's phase-0
    // conversation hands over. Firing at the gate without the item shoots
    // the pistol instead of travelling.
    let gate_yaw = pair.candidate.gameplay().unwrap().connections.yaw_degrees[1];
    let ammo_before = pair.candidate_trace().0.ammo[0];
    pair.steer_yaw_to(gate_yaw, 4.0);
    let gate_pitch = {
        let gameplay = pair.candidate.gameplay().unwrap();
        (gameplay.connections.min_pitch_degrees[1] + gameplay.connections.max_pitch_degrees[1])
            / 2.0
    };
    pair.steer_pitch_to(gate_pitch, 4.0);
    pair.fire();
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing", "the locked gate refused the travel");
    assert!(
        trace.ammo[0] != ammo_before || trace.ammo[0] == 12,
        "the press fired the weapon instead"
    );

    // Kobold phase 0: two presses hand over quest item 127 and advance
    // Kainazovskiy to phase 2; the spent trigger stays spent.
    let kobold = pair.interactive_with_code(19);
    pair.fire_at_interactive(kobold);
    assert_eq!(pair.candidate_trace().0.mode, "dialogue");
    pair.press_dialogue();
    pair.press_dialogue();
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing", "the phase-0 exit is immediate");
    assert_eq!(
        trace
            .phases
            .iter()
            .find(|(name, _)| *name == "kainazovskiy"),
        Some(&("kainazovskiy", 2))
    );
    pair.compare_items("after the quest-item handover");
    // A press at the spent speaker fires the weapon on both sides.
    pair.fire();
    assert_eq!(pair.candidate_trace().0.mode, "playing");

    // The gate now recognizes the carried quest item.
    pair.fire_at_connection(1);
    assert_eq!(
        pair.candidate_trace().0.mode,
        "sublevel-connection",
        "the quest item unlocked the gated connection"
    );
    pair.wait_for_playing();
    assert_eq!(pair.candidate_trace().0.section, 1);

    // Kainazovskiy waits in section 10 behind the shelter's guards; the
    // second quest gate (item 128) sits beside him.
    pair.enter_section_diagnostic(10, 0);
    pair.clear_visible_enemies();
    let kainazovskiy = pair.interactive_with_code(14);
    pair.fire_at_interactive(kainazovskiy);
    assert_eq!(pair.candidate_trace().0.mode, "dialogue");
    pair.press_dialogue();
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing", "the phase-2 exit is immediate");
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "kobold"),
        Some(&("kobold", 2))
    );
    pair.compare_items("after the second quest item");

    // Through the second gate into section 6 arrival viewpoint 0 — the
    // recovered ending trigger. The FINALIZE frame loads the room, begins
    // the ending cutscene, and opens Kobold's finale line.
    pair.fire_at_connection(1);
    assert_eq!(pair.candidate_trace().0.mode, "sublevel-connection");
    for _ in 0..256 {
        if pair.candidate_trace().0.mode == "dialogue" {
            break;
        }
        pair.idle(1, 100);
    }
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "dialogue", "the arrival began the ending");
    assert_eq!(trace.section, 6);
    assert!(
        pair.events.iter().any(|event| matches!(
            event,
            GameEvent::DialogueStarted { dialogue } if dialogue.as_str() == "kobold"
        )),
        "the candidate opened the finale conversation"
    );

    // Dismissing the single finale line raises the cutscene flag; the two
    // timed phases (6000 then 3750 simulated ms) hand off to Ghost.
    pair.press_dialogue();
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    for _ in 0..256 {
        if pair.candidate_trace().0.mode == "dialogue" {
            break;
        }
        pair.idle(1, 100);
    }
    assert_eq!(
        pair.candidate_trace().0.mode,
        "dialogue",
        "the cutscene handed off to Ghost"
    );
    assert!(
        pair.events.iter().any(|event| matches!(
            event,
            GameEvent::DialogueStarted { dialogue } if dialogue.as_str() == "ghost"
        )),
        "the candidate opened Ghost's conversation"
    );

    // Ghost's five presses end in `trigger_ending`: the timed ENDING mode
    // with the continue profile erased.
    for _ in 0..4 {
        pair.press_dialogue();
    }
    pair.press_dialogue();
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "ending");
    assert!(pair.candidate.campaign().ending_triggered);
    assert!(
        pair.events
            .iter()
            .any(|event| matches!(event, GameEvent::EndingTriggered)),
        "the candidate reported the ending trigger"
    );
    assert_eq!(
        pair.reference.runtime().app.player_count,
        0,
        "the reference erased the continue profile"
    );

    // The ENDING mode holds for its 5000 ms deadline on both sides, then the
    // reference returns to the menu — the end of the comparable window —
    // while the candidate reports the campaign completion. No save was
    // written along the whole finale.
    let deadline = pair
        .candidate
        .gameplay()
        .unwrap()
        .timed_mode_deadline_millis;
    loop {
        let trace = pair.candidate_trace().0;
        assert_eq!(trace.mode, "ending");
        if trace.simulation_time_millis + 100 >= i64::from(deadline) {
            break;
        }
        pair.idle(1, 100);
    }
    pair.step_unchecked(100);
    assert_ne!(
        pair.reference.active_screen(),
        Some(ScreenRef::Gameplay),
        "the reference's ENDING deadline returned it to the menu"
    );
    assert!(
        pair.events
            .iter()
            .any(|event| matches!(event, GameEvent::CampaignCompleted)),
        "the candidate reported the campaign completion"
    );
    assert!(!pair.reference.has_save(), "the ending writes no save");
}

/// The crash-site spawn's authored pickups: an ordinary item code opening
/// the one-item transfer screen (with the trigger spent on exhaustion), two
/// synchronous money records, and the scripted 26 award — all through the
/// live aim/FIRE path from the real menu boot.
#[test]
fn spawn_pickups_and_scripted_awards_match_the_reference() {
    let Some((mut pair, _cleanup)) = Pair::boot("pickups", 0x5EED_0009) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    // The field first-aid kit (101) opens the concrete one-item transfer
    // screen.
    let kit = pair.interactive_with_code(101);
    pair.fire_at_interactive(kit);
    pair.compare_shop("transfer open");
    assert!(
        pair.events.iter().any(
            |event| matches!(event, GameEvent::TransferOpened { items } if items == &vec![stalker_engine::items::ItemId(101)])
        ),
        "the candidate reported the transfer screen"
    );
    // The screen opens on the player panel; switch to the pickup panel and
    // take the kit. The exhausted list closes the screen and spends the
    // trigger.
    pair.press_shop_switch();
    pair.press_shop_confirm();
    let trace = pair.candidate_trace().0;
    assert_eq!(
        trace.mode, "playing",
        "the exhausted list closed the screen"
    );
    assert_eq!(trace.carried_weight, 15, "pistol 10 plus kit 5");
    // The spent trigger: the same aim now fires the pistol instead.
    pair.fire();
    assert_eq!(pair.candidate_trace().0.ammo[0], 11);

    // The two money records apply synchronously — no screen.
    let fifty = pair.interactive_with_code(147);
    pair.fire_at_interactive(fifty);
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    assert_eq!(pair.candidate_trace().0.money, 50);
    pair.compare_items("after the 50 pickup");
    let twenty_five = pair.interactive_with_code(146);
    pair.fire_at_interactive(twenty_five);
    assert_eq!(pair.candidate_trace().0.money, 75);

    // Scripted code 26: quest item 127 plus money record 140, synchronously.
    let award = pair.interactive_with_code(26);
    pair.fire_at_interactive(award);
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing");
    assert_eq!(trace.money, 175);
    pair.compare_items("after the scripted award");
    assert_eq!(
        pair.candidate.campaign().quest_items,
        vec![stalker_engine::items::ItemId(127)],
        "the quest award lands in the quest tail, not the carried slots"
    );

    // With neither radio nor map, the right soft key is the pistol/long-gun
    // toggle. The crash site never has the map, so the toggle is live here.
    pair.give(117);
    pair.activate(117);
    assert_eq!(pair.candidate_trace().0.weapon_slot, 1);
    pair.press_map_key();
    assert_eq!(pair.candidate_trace().0.weapon_slot, 0, "toggled to pistol");
    pair.press_map_key();
    assert_eq!(pair.candidate_trace().0.weapon_slot, 1, "toggled back");
    pair.idle(5, 100);
}

/// The basic merchant at the stalker-camp spawn: stock tier 1, the carousel
/// selection wraps, an unaffordable buy refused and rolled back, affordable
/// buys, the half-price sell that strips an equipped armor, the reusable
/// trigger across a close-and-reopen — plus one attribute upgrade.
#[test]
fn merchant_trade_matches_the_reference() {
    let Some((mut pair, _cleanup)) = Pair::boot_at("merchant", 0x5EED_000A, 1) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    // A rifle for the strip order (the camp spawn's clear reward has
    // already self-granted the map, so the right soft key is the map here).
    pair.give(117);
    pair.activate(117);
    assert_eq!(pair.candidate_trace().0.weapon_slot, 1);

    // One upgrade point: level 1 allows exactly one.
    {
        let (state, _world, _hud) = pair.reference.interaction_parts();
        reference_inventory::upgrade_attribute(state, 0).unwrap();
    }
    pair.candidate.upgrade_attribute(0).unwrap();
    pair.compare("first upgrade");
    assert_eq!(pair.candidate_trace().0.accuracy, 55, "50 plus its tenth");
    {
        let (state, _world, _hud) = pair.reference.interaction_parts();
        reference_inventory::upgrade_attribute(state, 1).unwrap();
    }
    pair.candidate.upgrade_attribute(1).unwrap();
    pair.compare("refused second upgrade");
    assert_eq!(pair.candidate_trace().0.maximum_health, 100);

    // Money for the trades, then the merchant.
    pair.give(143);
    assert_eq!(pair.candidate_trace().0.money, 1000);
    let merchant = pair.interactive_with_code(1);
    pair.fire_at_interactive(merchant);
    pair.compare_shop("trade open");
    assert!(
        pair.events
            .iter()
            .any(|event| matches!(event, GameEvent::MerchantOpened { .. })),
        "the candidate reported the merchant"
    );

    // Onto the merchant panel; LEFT wraps from 0 onto the last line.
    pair.press_shop_switch();
    pair.press_shop_previous();
    assert_eq!(
        pair.candidate
            .gameplay()
            .unwrap()
            .shop
            .as_ref()
            .unwrap()
            .counterparty_selected,
        5
    );
    // Buy the chain armor jacket (400); the selections relatch to zero.
    pair.press_shop_confirm();
    assert_eq!(pair.candidate_trace().0.money, 600);
    // An unaffordable AK-47 (1500) is refused and rolled back.
    pair.press_shop_next();
    pair.press_shop_next();
    pair.press_shop_next();
    pair.press_shop_confirm();
    assert_eq!(pair.candidate_trace().0.money, 600, "the buy was refused");

    // Equip the jacket through the live activation path, then sell it from
    // the player panel: half of 400 back and the stats stripped.
    pair.activate(111);
    assert_eq!(pair.candidate_trace().0.bullet_defense, 15);
    pair.press_shop_switch();
    // Player strip: pistol, AK-47, jacket — RIGHT twice selects the jacket.
    pair.press_shop_next();
    pair.press_shop_next();
    pair.press_shop_confirm();
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.money, 800);
    assert_eq!(trace.bullet_defense, 0, "the equipped stats left with it");

    // The exit leaves the merchant's trigger armed; a second visit reopens.
    pair.press_shop_close();
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    let merchant = pair.interactive_with_code(1);
    pair.fire_at_interactive(merchant);
    pair.compare_shop("trade reopened");
    pair.press_shop_close();
    pair.idle(5, 100);
    pair.compare_items("after the trading session");
}

/// The full recovered artifact-economy loop: the Flash pickup and its stat
/// effects, an abandoned pickup spending its trigger, Coward's camp unlock,
/// three commit-paying travels, the scripted map-and-Battery pickup behind
/// bandits, the equipped Battery — and Parent's phase-2 handover, which
/// deactivates the equipped artifact before taking it (the ledger's
/// equip-deferred quirk, now live on both sides).
#[test]
fn artifact_equipment_and_the_battery_handover_match_the_reference() {
    let Some((mut pair, _cleanup)) = Pair::boot_at("battery", 0x5EED_000B, 5) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    // The bandits' den section 10 holds the Flash pickup (123), a money
    // record (140), a field kit pickup (101), and Coward (speaker 15).
    pair.enter_section_diagnostic(10, 0);

    let flash = pair.interactive_with_code(123);
    pair.fire_at_interactive(flash);
    pair.compare_shop("flash pickup open");
    pair.press_shop_switch();
    pair.press_shop_confirm();
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    // Equipping the Flash: +50 maximum health, -10 accuracy.
    pair.activate(123);
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.maximum_health, 150);
    assert_eq!(trace.accuracy, 40);

    let money = pair.interactive_with_code(140);
    pair.fire_at_interactive(money);
    assert_eq!(pair.candidate_trace().0.money, 100);

    // Opening the kit pickup and walking away still spends the trigger.
    let kit = pair.interactive_with_code(101);
    pair.fire_at_interactive(kit);
    pair.compare_shop("abandoned pickup open");
    pair.press_shop_close();
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    pair.compare_items("after the abandoned pickup");

    // Coward unlocks the stalkers' camp and raises the map.
    let coward = pair.interactive_with_code(15);
    pair.fire_at_interactive(coward);
    assert_eq!(pair.candidate_trace().0.mode, "dialogue");
    pair.press_dialogue();
    pair.press_dialogue();
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing");
    assert!(trace.map_available);
    assert!(trace.unlocked[6], "the camp is unlocked");

    // Travel to the camp: the map open pays the den's 110-XP commit.
    pair.press_map_key();
    assert_eq!(pair.candidate_trace().0.experience, 110);
    pair.press_map_next();
    assert_eq!(pair.candidate_trace().0.selected, 6);
    pair.press_map_key();
    ride_to_arrival(&mut pair);
    assert_eq!(pair.candidate_trace().0.location, 6);
    pair.compare_items("at the camp");

    // Parent phase 0: the battery quest unlocks location 7 and re-raises
    // the wiped map.
    let parent = pair.interactive_with_code(9);
    pair.fire_at_interactive(parent);
    assert_eq!(pair.candidate_trace().0.mode, "dialogue");
    pair.press_dialogue();
    pair.press_dialogue();
    pair.press_dialogue();
    pair.press_dialogue();
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing");
    assert!(trace.unlocked[7]);
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "parent"),
        Some(&("parent", 1))
    );

    // To location 7; the camp's commit only re-marks it repeatable.
    pair.press_map_key();
    pair.press_map_next();
    assert_eq!(pair.candidate_trace().0.selected, 7);
    pair.press_map_key();
    ride_to_arrival(&mut pair);
    assert_eq!(pair.candidate_trace().0.location, 7);

    // The scripted 56 interactive waits in section 8 behind three bandits:
    // it raises the map and offers the Battery with a military kit.
    pair.enter_section_diagnostic(8, 0);
    pair.clear_visible_enemies();
    let cache = pair.interactive_with_code(56);
    pair.fire_at_interactive(cache);
    pair.compare_shop("battery cache open");
    assert!(pair.candidate_trace().0.map_available);
    pair.press_shop_switch();
    pair.press_shop_confirm();
    pair.press_shop_confirm();
    assert_eq!(
        pair.candidate_trace().0.mode,
        "playing",
        "the emptied cache closed the screen"
    );
    pair.compare_items("after the cache");

    // Equip the Battery: +10 radiation, the -60 anomaly clamps at zero,
    // +10 kg carry, +20 maximum health.
    pair.activate(125);
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.radiation_defense, 10);
    assert_eq!(trace.anomaly_defense, 0);
    assert_eq!(trace.max_carry, 450);
    assert_eq!(trace.maximum_health, 170);
    assert!(trace.equipped.contains(&125));

    // The map open at location 7 pays the find-battery commit: Parent to
    // phase 2 and 155 XP on top of the den's 110 and the three bandit
    // kills.
    pair.press_map_key();
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.experience, 268);
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "parent"),
        Some(&("parent", 2))
    );
    pair.press_map_previous();
    assert_eq!(pair.candidate_trace().0.selected, 6);
    pair.press_map_key();
    ride_to_arrival(&mut pair);
    assert_eq!(pair.candidate_trace().0.location, 6);

    // The handover: Parent's phase-2 battery choice deactivates the
    // equipped artifact before removing it, so every Battery stat reverses.
    let parent = pair.interactive_with_code(9);
    pair.fire_at_interactive(parent);
    assert_eq!(pair.candidate_trace().0.mode, "dialogue");
    pair.press_dialogue();
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing", "the settled route exits immediately");
    assert_eq!(trace.radiation_defense, 0);
    // The equip clamped the Battery's -60 anomaly penalty at zero, so the
    // reversal *adds* 60 the equip never subtracted — the recovered
    // asymmetric-clamp quirk, identical on both sides.
    assert_eq!(trace.anomaly_defense, 60);
    assert_eq!(trace.max_carry, 350);
    assert_eq!(trace.maximum_health, 150, "the Flash's +50 remains");
    assert!(!trace.equipped.contains(&125));
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "parent"),
        Some(&("parent", 3))
    );
    pair.compare_items("after the handover");
    pair.idle(5, 100);
}

/// The radio subsystem in location 10: the map unlock grants the radio
/// instead of the map, the right soft key's radio arm opens the broadcast,
/// the phase-0 broadcast unlocks the den mission and consumes the radio,
/// and the next right-soft press falls through to the now-available map —
/// whose commit pays the location's own mission.
#[test]
fn the_radio_broadcast_matches_the_reference() {
    let Some((mut pair, _cleanup)) = Pair::boot_at("radio", 0x5EED_000C, 10) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    pair.give(100);
    let trace = pair.candidate_trace().0;
    assert!(trace.radio, "location 10 grants the radio instead");
    assert!(!trace.map_available);

    // The right soft key: the radio outranks everything.
    pair.press_map_key();
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "dialogue");
    assert!(
        pair.events.iter().any(|event| matches!(
            event,
            GameEvent::DialogueStarted { dialogue } if dialogue.as_str() == "radio"
        )),
        "the candidate opened the broadcast"
    );

    // The phase-0 broadcast: one advancing press, one dismissal.
    pair.press_dialogue();
    let trace = pair.candidate_trace().0;
    assert!(trace.unlocked[5], "the den mission is unlocked");
    assert!(trace.map_available);
    assert!(!trace.radio, "the broadcast consumed the radio");
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "radio"),
        Some(&("radio", 1))
    );
    pair.press_dialogue();
    assert_eq!(pair.candidate_trace().0.mode, "playing");

    // The same key now opens the map; the commit pays this location's
    // mission and closes it.
    pair.press_map_key();
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "world-map");
    assert_eq!(trace.experience, 250);
    assert!(trace.closed[10]);
    pair.compare_journal("radio map open");
    pair.press_map_next();
    pair.press_map_previous();
    pair.idle(3, 100);

    // Confirming on the location you stand on returns to play; a second
    // map-unlock grant re-raises the radio for the phase-1 broadcast.
    pair.press_map_key();
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    pair.give(100);
    assert!(pair.candidate_trace().0.radio, "the radio is granted again");
    pair.press_map_key();
    assert_eq!(pair.candidate_trace().0.mode, "dialogue");

    // The phase-1 broadcast: two advancing presses, then the terminal line
    // unlocks the exit point and consumes the radio without moving the
    // phase again.
    pair.press_dialogue();
    pair.press_dialogue();
    let trace = pair.candidate_trace().0;
    assert!(trace.unlocked[11], "the exit point is unlocked");
    assert!(!trace.radio, "the second broadcast consumed the radio");
    assert_eq!(
        trace.phases.iter().find(|(name, _)| *name == "radio"),
        Some(&("radio", 1)),
        "the phase-1 terminal keeps the phase"
    );
    pair.press_dialogue();
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    pair.compare_journal("after the second broadcast");
    pair.idle(3, 100);
}

/// The retail save/continue route: a live travel writes the record and the
/// destroyed application persists the profile; a second boot walks the real
/// menu to the LOADING entry, restores the record onto boot statics, and
/// opens the world map over an unloaded world — where confirming the
/// current location reloads the whole location (the confirm-reloads-level
/// quirk), writing a fresh save on the way.
#[test]
fn the_retail_continue_route_reloads_the_saved_location() {
    let path = jar_path();
    if !path.exists() {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    }
    let directory = scratch("continue");
    let _cleanup = Cleanup(directory.clone());
    let content = content();

    // --- Session A: reach the camp through a live travel. ---
    let mut reference =
        Session::open_with_storage(&path, N70_CANVAS, &directory).expect("the archive opens");
    reference.use_virtual_clock(0);
    reference.seed_game_random(0x5EED_000D);
    reference.enter_gameplay_at(14);
    reference.frame();
    let mut candidate = GameSession::new(Arc::clone(&content), oracle_config()).unwrap();
    candidate.seed_random(0x5EED_000D);
    candidate
        .load_level(&LevelId::new("levels/l14").unwrap())
        .unwrap();
    candidate
        .advance(0, [InputCommand::DismissNarrative])
        .unwrap();
    let audio = AudioTrace::at_boot(&reference);
    let mut pair = Pair {
        reference,
        candidate,
        now: 0,
        frame: 0,
        events: Vec::new(),
        audio,
    };
    pair.compare("continue session A boot");

    // A quest item that only the live quest slots hold: the record never
    // stores it, so the continue must drop it on both sides.
    pair.give(127);
    pair.give(100);
    pair.press_map_key();
    assert_eq!(pair.candidate_trace().0.experience, 330);
    pair.press_map_next();
    assert_eq!(pair.candidate_trace().0.selected, 1);
    pair.press_map_key();
    assert!(pair.candidate_trace().0.travel_active);

    // Ride to the completion save: the first frame that leaves the map is
    // the frame the reference writes its record, and the candidate's
    // campaign state at that frame is the record's exact content.
    let mut save = None;
    for _ in 0..900 {
        pair.idle(1, 100);
        let mode = pair.candidate_trace().0.mode;
        if save.is_none() && mode != "world-map" {
            save = Some(pair.candidate.save());
        }
        if mode == "playing" {
            break;
        }
    }
    let save = save.expect("the journey completed");
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    assert_eq!(pair.candidate_trace().0.location, 1);
    assert!(pair.reference.has_save(), "the travel wrote the record");
    // Exiting the application persists the player profile the continue
    // menu checks.
    pair.reference.destroy_application();
    drop(pair);

    // --- Session B: the retail continue boot through the real menu. ---
    let mut reference =
        Session::open_with_storage(&path, N70_CANVAS, &directory).expect("the archive reopens");
    reference.use_virtual_clock(0);
    reference.frame();
    reference.frame();
    reference.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
    reference.frame();
    assert_eq!(
        reference.active_screen(),
        Some(ScreenRef::ConfirmationDialog)
    );
    // The right soft key answers ENABLE_SOUND with "yes", as the fresh boot
    // does, so session B's audio trace stays live too.
    reference.set_key(HostKey::Escape, true);
    reference.set_key(HostKey::Escape, false);
    assert_eq!(reference.active_screen(), Some(ScreenRef::MainMenu));
    // With a profile the menu carries the LOADING entry one step right of
    // NEW GAME.
    reference.set_key(HostKey::Right, true);
    reference.set_key(HostKey::Right, false);
    reference.set_key(HostKey::Enter, true);
    reference.set_key(HostKey::Enter, false);
    assert_eq!(reference.active_screen(), Some(ScreenRef::Loading));
    reference.frame();
    assert_eq!(reference.active_screen(), Some(ScreenRef::Gameplay));
    assert_eq!(reference.world().world_mode, WorldMode::WorldMap);
    reference.seed_game_random(0x5EED_100D);

    let mut candidate = GameSession::new(Arc::clone(&content), oracle_config()).unwrap();
    candidate.seed_random(0x5EED_100D);
    candidate.open_continue_map(&save).unwrap();
    let now = stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS as u64 + 1;
    let opened = candidate.advance(now, []).unwrap();
    assert!(
        opened
            .game
            .iter()
            .any(|event| matches!(event, GameEvent::ContinueOpened { location: 1 })),
        "the candidate reported the continue map"
    );
    let audio = AudioTrace::at_boot(&reference);
    let mut pair = Pair {
        reference,
        candidate,
        now,
        frame: 0,
        events: Vec::new(),
        audio,
    };
    pair.compare("continue map open");
    pair.compare_items("continue map open");
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "world-map");
    assert_eq!(trace.location, 1);
    assert_eq!(trace.experience, 330, "the record carried the XP");
    assert_eq!(trace.player_level, 1, "the level catch-up waits for play");
    assert!(!trace.map_available, "the map flag is not in the record");

    // Nothing else is available, so the selection keys are inert.
    pair.press_map_next();
    assert_eq!(pair.candidate_trace().0.selected, 1);

    // Confirming the location you saved at reloads it: the unloaded world
    // falls through to a zero-length journey, saves, and loads.
    pair.press_map_key();
    for _ in 0..16 {
        if pair.candidate_trace().0.mode == "playing" {
            break;
        }
        pair.idle(1, 100);
    }
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing", "the confirm reloaded the level");
    assert_eq!(trace.location, 1);
    assert_eq!(trace.section, 0);
    assert!(
        trace.map_available,
        "the camp spawn's clear reward re-granted the map"
    );
    // The level catch-up runs on the next PLAYING frame's update.
    pair.idle(2, 100);
    assert_eq!(
        pair.candidate_trace().0.player_level,
        4,
        "330 XP catches up in play"
    );
    assert!(pair.reference.has_save(), "the reload wrote a fresh save");
    assert!(
        pair.events
            .iter()
            .any(|event| matches!(event, GameEvent::LocationLoaded { location: 1 })),
        "the candidate reported the reload"
    );
    pair.compare_items("after the continue reload");
    pair.idle(5, 100);
}

/// The continue map's other arm: a record carrying an unlocked location lets
/// the second boot travel somewhere *else* from the continue map. Session A
/// accepts Rusty's first job at the camp (unlocking the forest road) and
/// travels there so the completion save carries location 3 plus the unlock;
/// session B continues, selects the repeatable camp on the continue map, and
/// rides a real journey to a different location than the one it saved at.
#[test]
fn the_continue_map_travels_to_a_different_location() {
    let path = jar_path();
    if !path.exists() {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    }
    let directory = scratch("continue-away");
    let _cleanup = Cleanup(directory.clone());
    let content = content();

    // --- Session A: camp 1, Rusty's first job, travel to the forest road. ---
    let mut reference =
        Session::open_with_storage(&path, N70_CANVAS, &directory).expect("the archive opens");
    reference.use_virtual_clock(0);
    reference.seed_game_random(0x5EED_000E);
    reference.enter_gameplay_at(1);
    reference.frame();
    let mut candidate = GameSession::new(Arc::clone(&content), oracle_config()).unwrap();
    candidate.seed_random(0x5EED_000E);
    candidate
        .load_level(&LevelId::new("levels/l1").unwrap())
        .unwrap();
    candidate
        .advance(0, [InputCommand::DismissNarrative])
        .unwrap();
    let audio = AudioTrace::at_boot(&reference);
    let mut pair = Pair {
        reference,
        candidate,
        now: 0,
        frame: 0,
        events: Vec::new(),
        audio,
    };
    pair.compare("continue-away session A boot");

    // Rusty (speaker 6): the accept path is choice 0 four times; the
    // immediate-exit arm unlocks the forest road (location 3).
    let rusty = pair.interactive_with_code(6);
    pair.fire_at_interactive(rusty);
    assert_eq!(pair.candidate_trace().0.mode, "dialogue");
    for _ in 0..4 {
        pair.press_dialogue();
    }
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing", "the accept arm exits immediately");
    assert!(trace.unlocked[3], "Rusty unlocked the forest road");

    // Open the map and select the unlocked location 3, then confirm.
    pair.press_map_key();
    assert_eq!(pair.candidate_trace().0.mode, "world-map");
    for _ in 0..8 {
        if pair.candidate_trace().0.selected == 3 {
            break;
        }
        pair.press_map_next();
    }
    assert_eq!(pair.candidate_trace().0.selected, 3);
    pair.press_map_key();
    assert!(pair.candidate_trace().0.travel_active);

    // Ride to the completion save: the first frame that leaves the map is
    // the frame the reference writes its record.
    let mut save = None;
    for _ in 0..900 {
        pair.idle(1, 100);
        let mode = pair.candidate_trace().0.mode;
        if save.is_none() && mode != "world-map" {
            save = Some(pair.candidate.save());
        }
        if mode == "playing" {
            break;
        }
    }
    let save = save.expect("the journey to the forest road completed");
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    assert_eq!(pair.candidate_trace().0.location, 3);
    assert!(pair.reference.has_save(), "the travel wrote the record");
    pair.reference.destroy_application();
    drop(pair);

    // --- Session B: continue, then travel to the camp instead. ---
    let mut reference =
        Session::open_with_storage(&path, N70_CANVAS, &directory).expect("the archive reopens");
    reference.use_virtual_clock(0);
    reference.frame();
    reference.frame();
    reference.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
    reference.frame();
    assert_eq!(
        reference.active_screen(),
        Some(ScreenRef::ConfirmationDialog)
    );
    reference.set_key(HostKey::Escape, true);
    reference.set_key(HostKey::Escape, false);
    assert_eq!(reference.active_screen(), Some(ScreenRef::MainMenu));
    reference.set_key(HostKey::Right, true);
    reference.set_key(HostKey::Right, false);
    reference.set_key(HostKey::Enter, true);
    reference.set_key(HostKey::Enter, false);
    assert_eq!(reference.active_screen(), Some(ScreenRef::Loading));
    reference.frame();
    assert_eq!(reference.active_screen(), Some(ScreenRef::Gameplay));
    assert_eq!(reference.world().world_mode, WorldMode::WorldMap);
    reference.seed_game_random(0x5EED_100E);

    let mut candidate = GameSession::new(Arc::clone(&content), oracle_config()).unwrap();
    candidate.seed_random(0x5EED_100E);
    candidate.open_continue_map(&save).unwrap();
    let now = stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS as u64 + 1;
    candidate.advance(now, []).unwrap();
    let audio = AudioTrace::at_boot(&reference);
    let mut pair = Pair {
        reference,
        candidate,
        now,
        frame: 0,
        events: Vec::new(),
        audio,
    };
    pair.compare("continue-away map open");
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "world-map");
    assert_eq!(trace.location, 3, "the record carried the forest road");

    // Select the repeatable camp and confirm: a real journey from the
    // continue map to a different location than the record's.
    for _ in 0..8 {
        if pair.candidate_trace().0.selected == 1 {
            break;
        }
        pair.press_map_next();
    }
    assert_eq!(pair.candidate_trace().0.selected, 1);
    pair.press_map_key();
    for _ in 0..900 {
        if pair.candidate_trace().0.mode == "playing" {
            break;
        }
        pair.idle(1, 100);
    }
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing", "the journey to the camp completed");
    assert_eq!(trace.location, 1, "the continue map travelled elsewhere");
    assert!(
        pair.events
            .iter()
            .any(|event| matches!(event, GameEvent::LocationLoaded { location: 1 })),
        "the candidate reported the camp load"
    );
    pair.compare_items("after the continue-away arrival");
    pair.idle(5, 100);
}

/// The two upper merchant tiers, live: the stalkers-camp merchant (code 2,
/// location 6) sells the recovered STANDARD list and the shelter merchant
/// (code 3, location 12) the FULL list. A tier-2 buy deep in the stock tail
/// (the Groza) sells back at the unconditional +50%, and the tier-3 screen
/// refuses an over-balance buy before an affordable one lands.
#[test]
fn merchant_tiers_two_and_three_match_the_reference() {
    // --- Tier 2. ---
    let Some((mut pair, _cleanup)) = Pair::boot_at("merchant-tier2", 0x5EED_0011, 6) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    pair.give(145);
    assert_eq!(pair.candidate_trace().0.money, 5_000);
    let merchant = pair.interactive_with_code(2);
    pair.fire_at_interactive(merchant);
    pair.compare_shop("tier-2 open");
    assert!(
        pair.events.iter().any(|event| matches!(
            event,
            GameEvent::MerchantOpened { stock }
                if stock.as_slice()
                    == stalker_engine::data::GameData::recovered()
                        .merchant_stock(MerchantTier::Standard)
        )),
        "the tier-2 stock is the recovered STANDARD list"
    );
    // Buy the Groza (118, 1000) from the stock tail; the selection relatches
    // to zero after the trade.
    pair.press_shop_switch();
    for _ in 0..8 {
        pair.press_shop_next();
    }
    pair.press_shop_confirm();
    assert_eq!(pair.candidate_trace().0.money, 4_000);
    pair.compare_items("after the tier-2 buy");
    // Sell it back from the player panel: the unconditional +50% credit.
    // The camp spawn's clear rewards sit in the carousel too, so walk the
    // selection onto the Groza rather than assuming its slot.
    pair.press_shop_switch();
    for _ in 0..16 {
        let selected = pair
            .candidate
            .gameplay()
            .unwrap()
            .shop
            .as_ref()
            .unwrap()
            .player_selected as usize;
        if pair
            .candidate
            .campaign()
            .inventory
            .get(selected)
            .is_some_and(|item| item.item_type == stalker_engine::items::ItemId(118))
        {
            break;
        }
        pair.press_shop_next();
    }
    pair.press_shop_confirm();
    // The recovered sell credit is half the price: 1000 -> +500.
    assert_eq!(pair.candidate_trace().0.money, 4_500);
    pair.compare_items("after the tier-2 sell");
    pair.press_shop_close();
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    pair.idle(3, 100);
    drop(pair);

    // --- Tier 3. ---
    let Some((mut pair, _cleanup)) = Pair::boot_at("merchant-tier3", 0x5EED_0012, 12) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    pair.give(140);
    assert_eq!(pair.candidate_trace().0.money, 100);
    let merchant = pair.interactive_with_code(3);
    pair.fire_at_interactive(merchant);
    pair.compare_shop("tier-3 open");
    assert!(
        pair.events.iter().any(|event| matches!(
            event,
            GameEvent::MerchantOpened { stock }
                if stock.as_slice()
                    == stalker_engine::data::GameData::recovered()
                        .merchant_stock(MerchantTier::Full)
        )),
        "the tier-3 stock is the recovered FULL list"
    );
    // LEFT wraps onto the last row (109, 140): over the 100 balance, so the
    // buy is refused and rolled back.
    pair.press_shop_switch();
    pair.press_shop_previous();
    pair.press_shop_confirm();
    assert_eq!(pair.candidate_trace().0.money, 100, "the buy was refused");
    // Walk back to the field first-aid kit (101, 100) and buy it.
    for _ in 0..16 {
        if pair
            .candidate
            .gameplay()
            .unwrap()
            .shop
            .as_ref()
            .unwrap()
            .counterparty_selected
            == 0
        {
            break;
        }
        pair.press_shop_next();
    }
    pair.press_shop_confirm();
    assert_eq!(pair.candidate_trace().0.money, 0);
    pair.compare_items("after the tier-3 buy");
    pair.press_shop_close();
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    pair.idle(3, 100);
}

/// Steers and fires until the current section is cleared (the bandit-loop
/// pattern), so a scripted interactive behind live enemies becomes usable.
fn clear_current_section(pair: &mut Pair) {
    for _ in 0..2_000 {
        let (trace, _, _) = pair.candidate_trace();
        if trace.cleared && trace.dying == -1 {
            return;
        }
        if trace.hostile {
            pair.fire();
            continue;
        }
        if trace.active >= 0 && trace.visible_undefeated > 0 {
            let target =
                pair.candidate.gameplay().unwrap().enemies.yaw_degrees[trace.active as usize];
            let (_, yaw, _) = pair.candidate_trace();
            if (target - yaw).abs() > 6.0 && !trace.snap {
                let (key, delta) = if target > yaw {
                    (HostKey::Left, 2.0)
                } else {
                    (HostKey::Right, -2.0)
                };
                pair.step(
                    &[key],
                    vec![InputCommand::Aim {
                        yaw_delta: delta,
                        pitch_delta: 0.0,
                    }],
                    100,
                );
                continue;
            }
        }
        pair.idle(1, 100);
    }
    panic!("the section fight never cleared");
}

/// The remote scripted arms, live at their recovered placements through the
/// production section-placement diagnostic: 51 (synchronous money + quest
/// item 128) and 25 (the hollow/magazine transfer with a give-panel discard)
/// on l5, 54 (the Groza pickup) on l9, 57 (the AK-47 pickup) on l7, and 58
/// (the pure map unlock, behind a live fight) on l14. Arm 50 has no
/// placement in any recovered level, and arms 52/53/55/56 sit behind
/// multi-enemy rooms exercised by the same dispatch — left to unit coverage.
#[test]
fn remote_scripted_arms_match_the_reference() {
    // --- l5: arm 51, then arm 25 with the give-panel discard. ---
    let Some((mut pair, _cleanup)) = Pair::boot_at("arms-l5", 0x5EED_0013, 5) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    pair.enter_section_diagnostic(2, 0);
    let award = pair.interactive_with_code(51);
    pair.fire_at_interactive(award);
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing", "arm 51 applies synchronously");
    assert_eq!(trace.money, 100);
    pair.compare_items("after arm 51");
    assert_eq!(
        pair.candidate.campaign().quest_items,
        vec![stalker_engine::items::ItemId(128)],
        "arm 51's quest item lands in the quest tail"
    );

    pair.give(101);
    pair.enter_section_diagnostic(11, 0);
    let cache = pair.interactive_with_code(25);
    pair.fire_at_interactive(cache);
    pair.compare_shop("arm 25 open");
    assert!(
        pair.events.iter().any(
            |event| matches!(event, GameEvent::TransferOpened { items } if items == &vec![stalker_engine::items::ItemId(126), stalker_engine::items::ItemId(107)])
        ),
        "arm 25 offers the hollow and the AKS-74U magazine"
    );
    // The give-panel discard: the screen opens on the player panel; giving
    // the first-aid kit destroys it outright.
    for _ in 0..16 {
        let selected = pair
            .candidate
            .gameplay()
            .unwrap()
            .shop
            .as_ref()
            .unwrap()
            .player_selected as usize;
        if pair
            .candidate
            .campaign()
            .inventory
            .get(selected)
            .is_some_and(|item| item.item_type == stalker_engine::items::ItemId(101))
        {
            break;
        }
        pair.press_shop_next();
    }
    pair.press_shop_confirm();
    pair.compare_items("after the give-panel discard");
    assert!(
        !pair
            .candidate
            .campaign()
            .inventory
            .iter()
            .any(|item| item.item_type == stalker_engine::items::ItemId(101)),
        "the given kit is destroyed, not transferred"
    );
    // Take both offered items; the exhausted list closes and spends the
    // trigger.
    pair.press_shop_switch();
    pair.press_shop_confirm();
    pair.press_shop_confirm();
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    pair.compare_items("after taking the cache");
    pair.idle(3, 100);
    drop(pair);

    // --- l9: arm 54, the Groza pickup. ---
    let Some((mut pair, _cleanup)) = Pair::boot_at("arms-l9", 0x5EED_0014, 9) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    pair.enter_section_diagnostic(9, 0);
    let groza = pair.interactive_with_code(54);
    pair.fire_at_interactive(groza);
    pair.compare_shop("arm 54 open");
    pair.press_shop_switch();
    pair.press_shop_confirm();
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    pair.compare_items("after the Groza pickup");
    pair.idle(3, 100);
    drop(pair);

    // --- l7: arm 57, the AK-47 pickup. ---
    let Some((mut pair, _cleanup)) = Pair::boot_at("arms-l7", 0x5EED_0015, 7) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    pair.enter_section_diagnostic(7, 0);
    let rifle = pair.interactive_with_code(57);
    pair.fire_at_interactive(rifle);
    pair.compare_shop("arm 57 open");
    pair.press_shop_switch();
    pair.press_shop_confirm();
    assert_eq!(pair.candidate_trace().0.mode, "playing");
    pair.compare_items("after the AK-47 pickup");
    pair.idle(3, 100);
    drop(pair);

    // --- l14: arm 58, the pure map unlock behind a live fight. ---
    let Some((mut pair, _cleanup)) = Pair::boot_at("arms-l14", 0x5EED_0016, 14) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    pair.enter_section_diagnostic(7, 0);
    if pair.candidate_trace().0.visible_undefeated > 0 {
        clear_current_section(&mut pair);
    }
    assert!(!pair.candidate_trace().0.map_available);
    let unlock = pair.interactive_with_code(58);
    pair.fire_at_interactive(unlock);
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing", "arm 58 opens no screen");
    assert!(trace.map_available, "arm 58 unlocked the map");
    pair.compare_items("after the map unlock");
    pair.idle(3, 100);
}

/// Data reconnaissance for the scripts above; run with `--ignored` to print
/// the recovered `/l0` topology.
#[test]
#[ignore]
fn dump_l0_topology() {
    let path = jar_path();
    if !path.exists() {
        return;
    }
    let content = content();
    let level = content.level(&LevelId::new("levels/l0").unwrap()).unwrap();
    for section in &level.map.sections {
        eprintln!(
            "section {} anchor {:?} enemies {} interactives {:?} rewards {:?}",
            section.index,
            section.anchor,
            section.enemies.len(),
            section
                .instances
                .iter()
                .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive)
                .map(|instance| instance.state)
                .collect::<Vec<_>>(),
            section.indices,
        );
        for (index, viewpoint) in section.viewpoints.iter().enumerate() {
            eprintln!(
                "  viewpoint {index} pos {:?} dest section {:?} viewpoint {:?} yaw limits {:?} kind {}",
                viewpoint.position,
                viewpoint.destination_section_index,
                viewpoint.destination_viewpoint_index,
                viewpoint.yaw_limits_degrees,
                viewpoint.transition_kind,
            );
        }
        for (index, enemy) in section.enemies.iter().enumerate() {
            eprintln!(
                "  enemy {index} pos {:?} connection {:?} flags {:?} archetype {}",
                enemy.position, enemy.viewpoint_index, enemy.direction_flags, enemy.archetype,
            );
        }
    }
}

/// Data reconnaissance: every interactive trigger code per level/section,
/// for scenario targeting (merchant tiers, scripted arms, transfers).
#[test]
#[ignore]
fn dump_interactive_codes() {
    let path = jar_path();
    if !path.exists() {
        return;
    }
    let content = content();
    for level_id in content.level_ids() {
        let level = content.level(level_id).unwrap();
        for section in &level.map.sections {
            let codes: Vec<_> = section
                .instances
                .iter()
                .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive)
                .map(|instance| instance.state)
                .collect();
            if !codes.is_empty() {
                eprintln!(
                    "{level_id} section {} codes {:?} enemies {} viewpoints {}",
                    section.index,
                    codes,
                    section.enemies.len(),
                    section.viewpoints.len()
                );
            }
        }
    }
}

/// Data reconnaissance: radiation classes, quest-gated connections, and the
/// travel-relevant topology of every recovered level.
#[test]
#[ignore]
fn dump_world_flow_topology() {
    let path = jar_path();
    if !path.exists() {
        return;
    }
    let content = content();
    for level_id in content.level_ids() {
        let level = content.level(level_id).unwrap();
        eprintln!(
            "{} initial section {:?} viewpoint {:?}",
            level_id, level.map.initial_section_index, level.map.initial_viewpoint_index
        );
        for section in &level.map.sections {
            let radiation = match &section.link {
                None => -1i32,
                Some(link) => link
                    .section_index
                    .map(|index| index as i32 + 1)
                    .unwrap_or(0),
            };
            if radiation != -1 {
                eprintln!(
                    "  section {} radiation class {radiation} enemies {}",
                    section.index,
                    section.enemies.len()
                );
            }
            for (index, viewpoint) in section.viewpoints.iter().enumerate() {
                if viewpoint.transition_kind != 0 {
                    eprintln!(
                        "  section {} viewpoint {index} QUEST-GATED item {:?} dest {:?}/{:?}",
                        section.index,
                        viewpoint.transition_index,
                        viewpoint.destination_section_index,
                        viewpoint.destination_viewpoint_index,
                    );
                }
            }
        }
    }
    for name in content.level_ids() {
        let level = content.level(name).unwrap();
        eprintln!("== {name} full topology ==");
        for section in &level.map.sections {
            eprintln!(
                "section {} enemies {} interactives {:?} rewards {:?}",
                section.index,
                section.enemies.len(),
                section
                    .instances
                    .iter()
                    .filter(
                        |instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive
                    )
                    .map(|instance| instance.state)
                    .collect::<Vec<_>>(),
                section.indices,
            );
            for (index, viewpoint) in section.viewpoints.iter().enumerate() {
                eprintln!(
                    "  viewpoint {index} dest {:?}/{:?} kind {} item {:?}",
                    viewpoint.destination_section_index,
                    viewpoint.destination_viewpoint_index,
                    viewpoint.transition_kind,
                    viewpoint.transition_index,
                );
            }
        }
    }
}

/// Data reconnaissance: every interactive trigger code by level and section —
/// the merchant tiers (1-3), the scripted pickup band (25/26, 50-58), the
/// ordinary item codes that open the one-item transfer screen, and the money
/// records that apply synchronously.
#[test]
#[ignore]
fn dump_interaction_codes() {
    let path = jar_path();
    if !path.exists() {
        return;
    }
    let content = content();
    for level_id in content.level_ids() {
        let level = content.level(level_id).unwrap();
        for section in &level.map.sections {
            let codes: Vec<_> = section
                .instances
                .iter()
                .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive)
                .map(|instance| instance.state.unwrap_or(0))
                .collect();
            let interesting = codes
                .iter()
                .any(|code| !(4..=21).contains(code) && *code != 0);
            if interesting {
                eprintln!(
                    "{} section {} (initial {:?}) codes {:?} enemies {}",
                    level_id,
                    section.index,
                    level.map.initial_section_index,
                    codes,
                    section.enemies.len(),
                );
            }
        }
    }
}

/// Data reconnaissance: where the speaker-range interactives live.
#[test]
#[ignore]
fn dump_speaker_locations() {
    let path = jar_path();
    if !path.exists() {
        return;
    }
    let content = content();
    for level_id in content.level_ids() {
        let level = content.level(level_id).unwrap();
        for section in &level.map.sections {
            let speakers: Vec<_> = section
                .instances
                .iter()
                .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive)
                .filter_map(|instance| instance.state)
                .filter(|code| (4..=21).contains(code))
                .collect();
            if !speakers.is_empty() {
                eprintln!(
                    "{} section {} (initial {:?}) speakers {:?} enemies {}",
                    level_id,
                    section.index,
                    level.map.initial_section_index,
                    speakers,
                    section.enemies.len(),
                );
            }
        }
    }
}

/// The recovered held-key aim model, frame for frame against the
/// transliteration.
///
/// The engine no longer takes degrees from its host: the host reports the
/// press and release edges and the engine replays `handleGameplayInput`'s
/// aim arm once per recovered paint frame — the 200 ms hold threshold, the
/// 2/8-degree yaw steps, `rotateAimDown`'s asymmetric 10, and both clamps.
/// Every one of those is compared here against the live transliteration,
/// which derives them itself from a key that is genuinely held down.
///
/// `Pair::step` cannot reach this: it presses and releases inside one frame,
/// so the reference's hold is always one frame delta and the accelerated
/// arms never run on either side.
#[test]
fn a_held_direction_key_turns_exactly_like_the_reference() {
    let Some((mut pair, _cleanup)) = Pair::boot("held-aim", 0x5EED_0011) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    pair.align_paint_frames();

    let start_yaw = pair.candidate_trace().1;
    pair.press_aim_key(HostKey::Left, AimKey::Left);
    let after_first = pair.candidate_trace().1;
    assert_eq!(
        after_first - start_yaw,
        2.0,
        "the press frame is inside the 200 ms threshold, so it is the slow step"
    );
    // Frames 2..=12: the hold crosses 200 ms on the third, and the reference
    // starts stepping 8 degrees there of its own accord.
    for _ in 0..11 {
        pair.hold_aim_key();
    }
    let held_yaw = pair.candidate_trace().1;
    assert!(
        held_yaw - start_yaw >= 20.0,
        "a held key accelerates; turned {} degrees",
        held_yaw - start_yaw
    );
    pair.release_aim_key(HostKey::Left, AimKey::Left);
    let released_yaw = pair.candidate_trace().1;
    for _ in 0..5 {
        pair.hold_aim_key();
    }
    assert_eq!(
        pair.candidate_trace().1,
        released_yaw,
        "a released key stops turning on both sides"
    );

    // `rotateAimDown` is the asymmetric arm: 10 degrees accelerated, not 8.
    let start_pitch = pair.candidate_trace().2;
    pair.press_aim_key(HostKey::Down, AimKey::Down);
    assert_eq!(
        pair.candidate_trace().2 - start_pitch,
        -2.0,
        "the press frame is still the slow step"
    );
    for _ in 0..3 {
        pair.hold_aim_key();
    }
    let accelerated_pitch = pair.candidate_trace().2;
    assert!(
        accelerated_pitch < start_pitch - 20.0,
        "the accelerated down step is 10 degrees; pitch reached {accelerated_pitch}"
    );
    // Far enough to reach the recovered -50 clamp on both sides.
    for _ in 0..8 {
        pair.hold_aim_key();
    }
    assert_eq!(
        pair.candidate_trace().2,
        -50.0,
        "the recovered pitch clamp holds"
    );
    pair.release_aim_key(HostKey::Down, AimKey::Down);
}

/// The one **deliberate divergence** in the inventory, stated against the
/// reference rather than against itself.
///
/// `docs/MODERN_ENGINE_PLAN.md`, "Deliberate divergences": a use or a sale
/// takes the slot the player is pointing at. The recovered
/// `removeInventoryItem(short)` takes an item ID and compacts the first
/// match at or after slot 1, so with two copies of one item the copy the
/// cursor is *not* on is the one that disappears and the survivor slides
/// left under the cursor.
///
/// The recovered half is proved the only way it can be: in lockstep with the
/// reference, which is why [`stalker_gameplay_oracle::oracle_config`] clears
/// the flag for every scenario in this file, this one included. The modern
/// half has nothing to compare against — the reference cannot spend a chosen
/// slot — so it is pinned as a difference from that verified recovered
/// sequence: the same items, one different order, and the copy that left is
/// the one the cursor was on.
#[test]
fn the_modernization_takes_the_selected_slot_and_nothing_else() {
    let Some((mut pair, _cleanup)) = Pair::boot("slot-selection", 0x5EED_0031) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    // Two first-aid kits with an artifact between them: carried slots
    // [pistol, kit, jellyfish, kit]. Every grant is compared frame for
    // frame, so the fixture itself is the reference's.
    pair.give(101);
    pair.give(120);
    pair.give(101);
    let seeded = pair.candidate.campaign().inventory.clone();
    assert_eq!(
        seeded,
        vec![
            stalker_engine::items::ItemId(116),
            stalker_engine::items::ItemId(101),
            stalker_engine::items::ItemId(120),
            stalker_engine::items::ItemId(101)
        ]
    );

    // The player is on slot 3 and uses it. The candidate names that slot —
    // the live path the equipment screen now drives — and the reference is
    // handed the ID that slot holds, which is all its screen could pass.
    // With the modernization cleared the two agree on which copy leaves,
    // slot for slot.
    pair.activate_slot(3);
    let recovered = pair.candidate.campaign().inventory.clone();
    assert_eq!(
        recovered,
        vec![
            stalker_engine::items::ItemId(116),
            stalker_engine::items::ItemId(120),
            stalker_engine::items::ItemId(101)
        ],
        "the recovered scan spends slot 1, not the slot under the cursor"
    );

    // The same opening under the shipped defaults, driven through the
    // slot-naming entry point the equipment screen now uses.
    let content = content();
    let (mut modern, _now) = stalker_gameplay_oracle::boot_candidate_with(
        &content,
        GameConfig {
            slot_accurate_item_selection: true,
            ..GameConfig::default()
        },
    );
    for raw in [101, 120, 101] {
        modern
            .give_item(stalker_engine::items::ItemId(raw))
            .unwrap();
    }
    assert_eq!(
        modern.campaign().inventory,
        seeded,
        "the modern candidate starts from the same carried slots"
    );
    modern.use_item_in_slot(3).unwrap();
    let modernized = modern.campaign().inventory.clone();

    assert_eq!(
        modernized,
        vec![
            stalker_engine::items::ItemId(116),
            stalker_engine::items::ItemId(101),
            stalker_engine::items::ItemId(120)
        ],
        "the modernization spends the selected slot and moves nothing before it"
    );
    // The documented difference, and only it: the same items in both runs,
    // and the copy that left is the one the cursor was on.
    let mut recovered_sorted: Vec<_> = recovered.iter().map(|item| item.item_type).collect();
    recovered_sorted.sort_unstable();
    let mut modernized_sorted: Vec<_> = modernized.iter().map(|item| item.item_type).collect();
    modernized_sorted.sort_unstable();
    assert_eq!(
        recovered_sorted, modernized_sorted,
        "the modernization changed which copy left, not what is carried"
    );
    assert_ne!(
        recovered, modernized,
        "the modernization is observable in the slot order"
    );
    assert_eq!(
        &modernized[..],
        &seeded[..3],
        "every slot before the selected one is untouched"
    );
}
