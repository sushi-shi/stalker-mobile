//! Differential coverage for what the recovered runtime does to enemy
//! *character models* and to the combat sprite that rides them: which models
//! it draws, which frame of the shared `pers.m3g` clip it poses each one at,
//! where each one stands, and when and where it strobes the muzzle flash.
//!
//! The state oracle in `n70_gameplay_oracle.rs` compares the gameplay slice
//! only. None of these appear in its `Trace`, so both sides could disagree
//! about every enemy on screen, every frame, without failing anything. That
//! is how a playtester came to report bandits playing the wrong animation
//! while they shot: the engine drew every spawn-connection-visible enemy,
//! where the original draws the active one plus corpses, and posed the extras
//! off their own stale stance clocks.
//!
//! Everything compared here is recorded state on `EncounterState`
//! (`rendering_enabled`, `pose_time_ms`, `node_translations`, `muzzle_flash`),
//! written where the original calls `setRenderingEnable`, `animate`,
//! `setTranslation` and the flash sprite's own two setters, so this file
//! compares them directly against the transliteration's scene nodes rather
//! than against a bespoke reference of its own.
//!
//! The two facts this file added after the drawn-set and pose work:
//!
//! * **Where an enemy stands.** `enemyCurrentPositions` is the *destination*
//!   a rolled stance walks toward; the character `Group`'s translation is
//!   where the body actually is. One array serving both makes
//!   `animateEnemyMovement`'s `travelled` shrink every frame and the walk
//!   collapse onto the spawn point.
//! * **The muzzle flash.** `World.muzzleFlashSprite` is a `Sprite3D`, not a
//!   light: `MUZZLE_FLASH_LIGHT` (user id 50) is duplicated into every group
//!   with rendering *disabled* and read only for its world transform, which
//!   the runtime uses to place the sprite while `elapsed % 300 <= 150` holds
//!   inside the firing window.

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

/// Where the reference's character `Group` nodes stand -- the value
/// `Group.setTranslation` last wrote at each, which is what the device draws.
fn reference_positions(pair: &Pair) -> Vec<[f32; 3]> {
    let world = pair.reference.world();
    let section = world.current_sublevel_id as usize;
    let count = world.enemy_count_by_sublevel[section] as usize;
    (0..count)
        .map(|index| {
            world.enemy_model_groups[index]
                .map_or([0.0; 3], |node| world.scene.get(node).translation)
        })
        .collect()
}

/// The reference's muzzle-flash sprite: its rendering flag and its
/// translation, straight off the scene node.
fn reference_flash(pair: &Pair) -> (bool, [f32; 3]) {
    let world = pair.reference.world();
    match world.muzzle_flash_sprite {
        Some(node) => {
            let node = world.scene.get(node);
            (node.rendering_enabled, node.translation)
        }
        None => (false, [0.0; 3]),
    }
}

/// World positions are compared **bit-exactly**, tolerance zero.
///
/// That is not optimism: the port composes the same JSR-184 product from the
/// same decoded `pers.m3g` floats in the same association order the reference
/// `Transform` uses, down to accumulating each matrix row into a zero before
/// the group's own translation term is added last. The two decoders are
/// separate implementations of the same file format and they agree on every
/// float they hand over. If a future change to either one re-associates the
/// product, this is where it will be caught rather than absorbed.
fn positions_agree(left: [f32; 3], right: [f32; 3]) -> bool {
    left == right
}

/// The same two facts as the candidate's renderer receives them -- through the
/// live presentation path, not re-derived here.
fn candidate_frame(pair: &mut Pair) -> stalker_present::GameFrame {
    let snapshot = pair.candidate.snapshot();
    Presentation::extract_game_frame(&snapshot).expect("a level is loaded")
}

fn candidate_models(pair: &mut Pair) -> (Vec<i32>, Vec<bool>) {
    let frame = candidate_frame(pair);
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
    let reference_position = reference_positions(pair);
    let (reference_lit, reference_flash_at) = reference_flash(pair);
    let (candidate_pose, candidate_drawn) = candidate_models(pair);
    let frame = candidate_frame(pair);
    let candidate_position: Vec<[f32; 3]> =
        frame.enemies.iter().map(|enemy| enemy.position).collect();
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
    assert_eq!(
        reference_position.len(),
        candidate_position.len(),
        "{at}: the enemy count diverged ({context})"
    );
    for (index, (expected, actual)) in reference_position
        .iter()
        .zip(candidate_position.iter())
        .enumerate()
    {
        assert!(
            positions_agree(*expected, *actual),
            "{at}: enemy {index} stands at {actual:?}, the original at {expected:?} ({context})"
        );
    }
    assert_eq!(
        reference_lit,
        frame.muzzle_flash.visible,
        "{at}: the muzzle flash is {} in the original and {} here ({context})",
        if reference_lit { "lit" } else { "dark" },
        if frame.muzzle_flash.visible {
            "lit"
        } else {
            "dark"
        },
    );
    // The sprite's translation is only written on the lit half of the strobe;
    // while it is dark the node keeps wherever the last shot put it, and that
    // held value is not something a renderer can see.
    if reference_lit {
        assert!(
            positions_agree(reference_flash_at, frame.muzzle_flash.position),
            "{at}: the flash burns at {:?}, the original at {reference_flash_at:?} ({context})",
            frame.muzzle_flash.position
        );
    }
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
    let mut lit_frames = 0usize;
    let mut dark_frames = 0usize;
    let mut walked = 0.0f32;
    let mut stances = std::collections::BTreeSet::new();
    for step in 0..600 {
        let before = reference_positions(&pair);
        pair.idle(1, 100);
        compare_models(&mut pair, &format!("frame {step} while the bandits attack"));
        for (index, after) in reference_positions(&pair).iter().enumerate() {
            let from = before.get(index).copied().unwrap_or(*after);
            let moved = (0..3)
                .map(|axis| (after[axis] - from[axis]).abs())
                .fold(0.0f32, f32::max);
            walked = walked.max(moved);
        }
        if reference_flash(&pair).0 {
            lit_frames += 1;
        } else {
            dark_frames += 1;
        }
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
    // Non-vacuity for the two facts this file added. A gate that only ever
    // saw a dark flash, or a bandit that never left its spawn point, would
    // agree with anything.
    assert!(
        lit_frames > 10 && dark_frames > 10,
        "the run watched the flash strobe rather than sit in one state: \
         {lit_frames} lit, {dark_frames} dark"
    );
    assert!(
        walked > 0.1,
        "the run watched a bandit walk rather than stand still: {walked} units in one frame"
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
