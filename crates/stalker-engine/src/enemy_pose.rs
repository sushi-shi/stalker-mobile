//! The recovered `Group.animate(int)` clock of an enemy's character model.
//!
//! `pers.m3g` is one 2,800 ms authored clip shared by every character. The
//! recovered runtime never plays it through: `animateEnemyMovement` traverses
//! a 200 ms *stance window* of it, stretched over
//! [`crate::ENEMY_MOVEMENT_CYCLE_MILLIS`], and `animateEnemyDeath` runs a
//! different span of the same clip during the fall. The clip length and the
//! movement cycle are therefore deliberately different numbers and must never
//! be substituted for one another.
//!
//! These are the single owners of that arithmetic. The engine calls them
//! exactly where the original calls `Group.animate`, recording the frame into
//! [`crate::EncounterState::pose_time_ms`]; the museum's standalone character
//! exhibit and the site export call them directly for archival previews.

/// `stanceAnimationWindow(byte)`: the recovered per-stance animation window of
/// the shared `pers.m3g` timeline.
///
/// `EnemyStance.NONE` (`-1`) and any unrecovered value collapse to `(0, 0)`,
/// matching the original's default switch arm over uninitialised locals.
pub fn stance_animation_window(stance: i8) -> (i32, i32) {
    match stance {
        0 => (300, 500),
        1 => (900, 1100),
        2 => (0, 200),
        3 => (1200, 1400),
        4 => (600, 800),
        _ => (0, 0),
    }
}

/// Which of `CharacterRig::target_anchors` the recovered stance reads.
pub const fn stance_target_anchor_index(stance: i8) -> Option<usize> {
    match stance {
        0 | 4 => Some(0),
        1..=3 => Some(1),
        _ => None,
    }
}

/// `animateEnemyMovement`'s pose clock for one stance: the stance window of
/// [`stance_animation_window`] interpolated across a movement cycle.
///
/// `elapsed_ms` is how far into the cycle the enemy is, `cycle_millis` the
/// cycle length the original reads from its own field
/// ([`crate::ENEMY_MOVEMENT_CYCLE_MILLIS`] in the recovered game). The
/// recovered shape is a ramp from the window start to its end over
/// `cycle/2 - 750` ms, **a hold at the window end across the middle 1,500 ms
/// while the enemy fires**, and the mirrored ramp back.
///
/// The hold is three quarters of a 2,000 ms cycle, so this function's firing
/// arm is what an enemy is doing almost whenever the player sees one shoot.
pub fn stance_cycle_pose_time_ms(stance: i8, elapsed_ms: i32, cycle_millis: i32) -> f32 {
    let (start, end) = stance_animation_window(stance);
    let half = cycle_millis / 2;
    if elapsed_ms > half - 750 && elapsed_ms < half + 750 {
        return end as f32;
    }
    let span = half - 750;
    if span <= 0 || elapsed_ms > cycle_millis {
        return start as f32;
    }
    if elapsed_ms <= span {
        return (start + (end - start) * elapsed_ms.max(0) / span) as f32;
    }
    let remaining = cycle_millis - elapsed_ms;
    (start + (end - start) * remaining.max(0) / span) as f32
}

/// The length of the recovered death fall. `animateEnemyDeath` animates only
/// while the elapsed time is within this window and releases the dying slot
/// afterwards.
pub const ENEMY_DEATH_FALL_MILLIS: i32 = 500;

/// The museum stance selector's value for the death fall.
///
/// `EnemyStance` recovers 0-4 plus `NONE` (`-1`), and the fall is a *different
/// clock over the same clip* rather than a sixth stance -- it is entered by
/// dying, not by choosing it, and its window is a function of the stance the
/// enemy was already in. Exposing it one past the recovered range keeps that
/// distinction visible. The site export and the viewer share this constant so
/// the published option value and the viewer's reading of it cannot drift.
pub const DEATH_STANCE_SELECTOR: i8 = 5;

/// The clip frame every corpse holds once its fall is over.
///
/// `updateEnemyRuntime`'s final loop pushes it at every defeated enemy, so a
/// body keeps this frame for as long as the section stays loaded.
pub const ENEMY_CORPSE_POSE_MS: f32 = 2_000.0;

/// `animateEnemyDeath(byte, byte)`: the frames the shared `pers.m3g` timeline
/// interpolates between while an enemy in `stance` drops.
///
/// The recovered switch pairs stances 0 and 4 against 1, 2 and 3, and every
/// arm ends on the same corpse frame. An unrecovered stance collapses to
/// `(0, 0)`, matching the original's uninitialised locals.
pub fn stance_death_window(stance: i8) -> (i32, i32) {
    match stance {
        0 | 4 => (1500, 2000),
        1..=3 => (1700, 2000),
        _ => (0, 0),
    }
}

/// `animateEnemyDeath`'s pose clock: the death window of
/// [`stance_death_window`] interpolated across the fall.
///
/// `elapsed_ms` is how far into the fall the enemy is. The original animates
/// only inside the window and releases the slot past it, so values outside are
/// clamped to the frames the body actually holds.
pub fn stance_death_pose_time_ms(stance: i8, elapsed_ms: i32) -> f32 {
    let (start, end) = stance_death_window(stance);
    let elapsed = elapsed_ms.clamp(0, ENEMY_DEATH_FALL_MILLIS);
    (start + (end - start) * elapsed / ENEMY_DEATH_FALL_MILLIS) as f32
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ENEMY_MOVEMENT_CYCLE_MILLIS;

    #[test]
    fn stance_cycle_ramps_to_the_window_end_holds_and_returns() {
        let cycle = ENEMY_MOVEMENT_CYCLE_MILLIS;
        for stance in 0..5_i8 {
            let (start, end) = stance_animation_window(stance);
            // Every recovered window is a 200 ms slice of the 2,800 ms clip,
            // which is why the cycle and the clip are different numbers.
            assert_eq!(end - start, 200, "stance {stance}");
            assert_eq!(
                stance_cycle_pose_time_ms(stance, 0, cycle),
                start as f32,
                "stance {stance} enters at the window start"
            );
            // The ramp is `cycle / 2 - 750` long, so the hold begins at 250 ms
            // and runs to 1,750 ms of a 2,000 ms cycle.
            assert_eq!(stance_cycle_pose_time_ms(stance, 250, cycle), end as f32);
            assert_eq!(stance_cycle_pose_time_ms(stance, 1_000, cycle), end as f32);
            assert_eq!(stance_cycle_pose_time_ms(stance, 1_749, cycle), end as f32);
            assert_eq!(
                stance_cycle_pose_time_ms(stance, 1_750, cycle),
                (start + 200) as f32
            );
            assert_eq!(
                stance_cycle_pose_time_ms(stance, cycle, cycle),
                start as f32
            );
            // Mid-ramp is strictly inside the window, never outside it.
            let midpoint = stance_cycle_pose_time_ms(stance, 125, cycle);
            assert!(
                midpoint > start as f32 && midpoint < end as f32,
                "stance {stance}"
            );
        }
        // `EnemyStance.NONE` has no window of its own: the original's default
        // switch arm leaves both locals zero. Reaching this arm never poses a
        // model in the recovered runtime, because `animateEnemyMovement`
        // releases the stance and returns *without* animating -- the group
        // keeps the frame it already held, which the engine records rather
        // than recomputing.
        assert_eq!(stance_animation_window(-1), (0, 0));
        assert_eq!(stance_cycle_pose_time_ms(-1, 500, cycle), 0.0);
    }

    #[test]
    fn the_death_fall_runs_each_stance_window_to_the_one_corpse_frame() {
        for stance in 0..5_i8 {
            let (start, end) = stance_death_window(stance);
            // The recovered switch pairs 0 with 4 and 1 through 3, and every
            // arm lands on the frame the corpse then holds.
            assert_eq!(start, if matches!(stance, 0 | 4) { 1500 } else { 1700 });
            assert_eq!(end as f32, ENEMY_CORPSE_POSE_MS);

            assert_eq!(stance_death_pose_time_ms(stance, 0), start as f32);
            assert_eq!(
                stance_death_pose_time_ms(stance, ENEMY_DEATH_FALL_MILLIS),
                end as f32
            );
            // Halfway through the fall is strictly inside the window.
            let midpoint = stance_death_pose_time_ms(stance, ENEMY_DEATH_FALL_MILLIS / 2);
            assert!(
                midpoint > start as f32 && midpoint < end as f32,
                "stance {stance}"
            );
            // The original stops animating past the window, so the body holds
            // the corpse frame however long it is asked for.
            assert_eq!(
                stance_death_pose_time_ms(stance, ENEMY_DEATH_FALL_MILLIS * 4),
                ENEMY_CORPSE_POSE_MS
            );
            assert_eq!(stance_death_pose_time_ms(stance, -1_000), start as f32);
            // The fall is a different span of the clip from the stance cycle,
            // so the two clocks can never be confused for one another.
            let (cycle_start, cycle_end) = stance_animation_window(stance);
            assert!(cycle_start < start && cycle_end < start, "stance {stance}");
        }
        // An unrecovered stance keeps the original's uninitialised locals.
        assert_eq!(stance_death_window(-1), (0, 0));
        assert_eq!(stance_death_pose_time_ms(-1, 250), 0.0);
    }
}
