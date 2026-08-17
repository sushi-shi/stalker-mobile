//! Differential coverage for what the recovered runtime does to enemy
//! *character models*: which ones it draws, and which frame of the shared
//! `pers.m3g` clip it poses each one at.
//!
//! The state oracle in `n70_gameplay_oracle.rs` compares the gameplay slice
//! only. Neither `Group.animate(int)`'s argument nor the character group's
//! rendering flag appears in its `Trace`, so both sides could disagree about
//! every enemy on screen, every frame, without failing anything. That is how a
//! playtester came to report bandits playing the wrong animation while they
//! shot: the engine drew every spawn-connection-visible enemy, where the
//! original draws the active one plus corpses, and posed the extras off their
//! own stale stance clocks.
//!
//! Both are now recorded state (`EncounterState::rendering_enabled` and
//! `EncounterState::pose_time_ms`), written where the original calls
//! `setRenderingEnable` and `animate`, so this file can compare them directly
//! against the transliteration's scene nodes.

use stalker_engine::{GameEvent, InputCommand};
use stalker_gameplay_oracle::{travel_to_enemy_section, Cleanup, Pair};
use stalker_linux::input::HostKey;
use stalker_present::Presentation;

/// What the reference's scene graph holds for each enemy's character group:
/// the last `Group.animate(int)` argument pushed at it, and its rendering
/// flag. A node keeps both until something writes them again, which is the
/// semantics the candidate has to reproduce.
fn reference_models(pair: &Pair) -> (Vec<i32>, Vec<bool>) {
    let world = pair.reference.world();
    let section = world.current_sublevel_id as usize;
    let count = world.enemy_count_by_sublevel[section] as usize;
    let mut poses = Vec::with_capacity(count);
    let mut drawn = Vec::with_capacity(count);
    for index in 0..count {
        let node = world.enemy_model_groups[index];
        poses.push(node.map_or(0, |node| world.scene.get(node).animate_time));
        drawn.push(node.is_some_and(|node| world.scene.get(node).rendering_enabled));
    }
    (poses, drawn)
}

/// The same two facts as the candidate's renderer receives them -- through the
/// live presentation path, not re-derived here.
fn candidate_models(pair: &mut Pair) -> (Vec<i32>, Vec<bool>) {
    let snapshot = pair.candidate.snapshot();
    let frame = Presentation::extract_game_frame(&snapshot).expect("a level is loaded");
    (
        frame
            .enemies
            .iter()
            .map(|enemy| enemy.pose_time_ms as i32)
            .collect(),
        frame.enemies.iter().map(|enemy| enemy.visible).collect(),
    )
}

fn compare_models(pair: &mut Pair, at: &str) {
    let (reference_pose, reference_drawn) = reference_models(pair);
    let (candidate_pose, candidate_drawn) = candidate_models(pair);
    let world = pair.reference.world();
    let context = format!(
        "sim {} active {} dying {} stances {:?} cycle ends {:?} cycle {}",
        world.simulation_time_millis,
        world.active_enemy_index,
        world.dying_enemy_index,
        &world.enemy_movement_direction[..reference_pose.len()],
        &world.enemy_movement_cycle_ends_at_millis[..reference_pose.len()],
        world.enemy_movement_cycle_millis,
    );
    assert_eq!(
        reference_drawn, candidate_drawn,
        "{at}: the drawn enemies diverged ({context})"
    );
    assert_eq!(
        reference_pose, candidate_pose,
        "{at}: the enemy clip frames diverged ({context})"
    );
}

/// Both bandits of `l0s1`, every frame, through a whole fight: the same
/// enemies are drawn and each is posed at the same frame of `pers.m3g`.
///
/// The firing hold is the bulk of what this covers. A movement cycle spends
/// its middle 1,500 ms standing at the stance window's *end* frame shooting
/// and only its two 250 ms edges walking, so three quarters of every cycle is
/// the pose an enemy is seen in while it fires.
#[test]
fn the_bandit_encounter_draws_and_poses_every_character_as_the_original_does() {
    let Some((mut pair, _cleanup)): Option<(Pair, Cleanup)> = Pair::boot("enemy-pose", 0x5EED_0002)
    else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    travel_to_enemy_section(&mut pair);
    let enemy_count = pair.candidate.gameplay().unwrap().enemies.count;
    assert!(enemy_count > 1, "the destination section has both bandits");
    compare_models(&mut pair, "on arrival");

    // Watch the bandits attack for a while before engaging, so the run covers
    // whole movement cycles -- every stance, both walk ramps, the firing hold,
    // and the gap after a cycle expires -- and not just the kills.
    let mut damage_window_frames = 0usize;
    let mut stances = std::collections::BTreeSet::new();
    for step in 0..600 {
        pair.idle(1, 100);
        compare_models(&mut pair, &format!("frame {step} while the bandits attack"));
        let (trace, _, _) = pair.candidate_trace();
        if trace.damage_window {
            damage_window_frames += 1;
        }
        if trace.active >= 0 {
            stances.insert(
                pair.candidate.gameplay().unwrap().enemies.direction[trace.active as usize],
            );
        }
    }
    assert!(
        damage_window_frames > 100,
        "the run covered the firing hold, not just the walk ramps: {damage_window_frames} frames"
    );
    assert!(
        stances.len() > 1,
        "the run covered more than one stance window: {stances:?}"
    );

    // Now clear the room, which exercises the death fall and the corpse hold.
    let mut fired = false;
    for step in 0..1_500 {
        let (trace, _, _) = pair.candidate_trace();
        if trace.cleared && trace.dying == -1 {
            break;
        }
        if trace.hostile {
            pair.fire();
            fired = true;
        } else if trace.active >= 0 && trace.visible_undefeated > 0 && {
            let target =
                pair.candidate.gameplay().unwrap().enemies.yaw_degrees[trace.active as usize];
            (target - pair.candidate_trace().1).abs() > 6.0 && !trace.snap
        } {
            let target =
                pair.candidate.gameplay().unwrap().enemies.yaw_degrees[trace.active as usize];
            let (key, delta) = if target > pair.candidate_trace().1 {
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
        } else {
            pair.idle(1, 100);
        }
        compare_models(&mut pair, &format!("frame {step} while clearing the room"));
    }

    assert!(fired, "the player engaged the bandits");
    let (trace, _, _) = pair.candidate_trace();
    assert!(trace.cleared, "the encounter section was cleared");
    assert!(
        pair.events
            .iter()
            .any(|event| matches!(event, GameEvent::EnemyDefeated { .. })),
        "the candidate reported the defeats, so the death fall was exercised"
    );
    // Corpses stay drawn and hold the one corpse frame.
    let (poses, drawn) = reference_models(&pair);
    assert!(drawn.iter().all(|drawn| *drawn), "every body stays drawn");
    assert!(
        poses
            .iter()
            .all(|pose| *pose == stalker_present::ENEMY_CORPSE_POSE_MS as i32),
        "every body holds the corpse frame: {poses:?}"
    );
    compare_models(&mut pair, "after the clear");
}

/// The engine's stance-window table and the transliteration's are duplicates,
/// because production crates must not link the transliteration. Pin them
/// together the way the sine tables already are; nothing else stops them
/// drifting apart, and the window bounds are the whole animation selection.
#[test]
fn the_stance_windows_match_the_transliteration() {
    for stance in -2i8..=6 {
        assert_eq!(
            stalker_present::stance_animation_window(stance),
            stalker_game_xlat::world_updates::stance_animation_window(stance),
            "stance {stance} movement window",
        );
    }
}
