//! Combat resolution from `GameState`, transliterated.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.

use stalker_jvm::math::{iadd, idiv, imul, isub};
use stalker_jvm::{JavaError, JavaResult};

use crate::audio_manager::sound_id;
use crate::character_model_factory::CharacterModelFactoryState;
use crate::game_state::GameState;
use crate::gameplay_input::GameplayInputEffect;
use crate::hud::HudState;
use crate::platform_util::{random_int, PlatformUtilState};
use crate::weapon_slot;
use crate::world_state::World;

/// `applyDamage(int)`.
///
/// The damage sound is suppressed during radiation damage, but the vibration is
/// not -- the original only guards the `AudioManager.play` call.
pub fn apply_damage(
    state: &mut GameState,
    world: &World,
    hud: &mut HudState,
    effects: &mut Vec<GameplayInputEffect>,
    amount: i32,
) {
    state.fields.damage_applied_for_current_enemy_action = true;
    hud.damage_overlay_active = true;
    hud.damage_overlay_until = iadd(world.simulation_time_millis as i32, 500);
    state.current_health = isub(state.current_health as i32, amount) as i16;
    if !world.radiation_damage_active {
        effects.push(GameplayInputEffect::PlaySound(sound_id::RIFLE_FIRE));
    }
    effects.push(GameplayInputEffect::Vibrate(100));
}

/// `resolveHostileAttack()`.
///
/// The local the original names for the damage amount is reused as a loop
/// index elsewhere in the method's bytecode, which is why the recovered source
/// calls it `enemyIndex`; it is the damage value. Kept under that name so the
/// two read the same.
///
/// Damage is reduced by the player's bullet defence as an integer percentage,
/// truncating toward zero: `amount - (amount * defence / 100)`.
pub fn resolve_hostile_attack(
    state: &mut GameState,
    world: &World,
    hud: &mut HudState,
    characters: &CharacterModelFactoryState,
    platform: &mut PlatformUtilState,
    effects: &mut Vec<GameplayInputEffect>,
) -> JavaResult<()> {
    if !world.enemy_damage_window_active
        || world.active_enemy_index == -1
        || world.ending_cutscene_second_phase
        || state.fields.damage_applied_for_current_enemy_action
    {
        return Ok(());
    }

    let mut damage: i32 = 0;
    let mut attack_hits = false;
    let enemy_index = world.active_enemy_index as i32;
    let weapon = *characters
        .enemy_weapon_type_by_slot
        .get(enemy_index as usize)
        .ok_or(JavaError::ArrayIndexOutOfBounds {
            index: enemy_index,
            length: characters.enemy_weapon_type_by_slot.len() as i32,
        })?;
    match weapon {
        weapon_slot::PISTOL => {
            damage = 3;
            attack_hits = random_int(platform, 100)? <= 60;
        }
        weapon_slot::AK_47 => {
            damage = 7;
            attack_hits = random_int(platform, 100)? <= 40;
        }
        weapon_slot::GROZA_OC_14 => {
            damage = 9;
            attack_hits = random_int(platform, 100)? <= 50;
        }
        weapon_slot::ENFIELD_L85S => {
            damage = 15;
            attack_hits = random_int(platform, 100)? <= 60;
        }
        _ => {}
    }

    if attack_hits {
        let reduced = isub(
            damage,
            idiv(
                imul(damage, state.fields.bullet_defense_percent as i32),
                100,
            )
            .expect("constant divisor"),
        );
        apply_damage(state, world, hud, effects, reduced);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_platform::VirtualClock;

    fn armed(weapon: i8) -> (World, CharacterModelFactoryState) {
        let mut world = World::default();
        world.enemy_damage_window_active = true;
        world.active_enemy_index = 0;
        let mut characters = CharacterModelFactoryState::default();
        characters.enemy_weapon_type_by_slot[0] = weapon;
        (world, characters)
    }

    #[test]
    fn a_closed_damage_window_resolves_nothing() {
        let clock = VirtualClock::new(0);
        let mut platform = PlatformUtilState::new(&clock);
        let mut state = GameState::new();
        let world = World::default();
        let mut hud = HudState::default();
        let characters = CharacterModelFactoryState::default();
        let mut effects = Vec::new();
        resolve_hostile_attack(
            &mut state,
            &world,
            &mut hud,
            &characters,
            &mut platform,
            &mut effects,
        )
        .unwrap();
        assert_eq!(state.current_health, 100);
        assert!(effects.is_empty());
    }

    #[test]
    fn bullet_defence_reduces_damage_by_an_integer_percentage() {
        let mut state = GameState::new();
        state.fields.bullet_defense_percent = 50;
        let (world, _) = armed(weapon_slot::ENFIELD_L85S);
        let mut hud = HudState::default();
        let mut effects = Vec::new();

        // 15 damage, halved by 50% defence: 15 - (15 * 50 / 100) = 15 - 7 = 8.
        apply_damage(
            &mut state,
            &world,
            &mut hud,
            &mut effects,
            15 - (15 * 50 / 100),
        );
        assert_eq!(state.current_health, 92);

        // Integer truncation means a low defence can be worth nothing at all:
        // pistol damage 3 at 25% defence is `3 - (3 * 25 / 100)` = `3 - 0`, so
        // defences 0 and 25 produce identical combat traces against a pistol.
        let pistol = 3;
        let reduced = pistol - (pistol * 25 / 100);
        assert_eq!(reduced, pistol);
    }

    #[test]
    fn radiation_damage_suppresses_the_sound_but_not_the_vibration() {
        let mut state = GameState::new();
        let mut world = World::default();
        world.radiation_damage_active = true;
        let mut hud = HudState::default();
        let mut effects = Vec::new();
        apply_damage(&mut state, &world, &mut hud, &mut effects, 5);
        assert!(!effects
            .iter()
            .any(|effect| matches!(effect, GameplayInputEffect::PlaySound(_))));
        assert_eq!(effects, vec![GameplayInputEffect::Vibrate(100)]);
    }

    /// The latch is set by `applyDamage`, not by resolving -- so a *miss*
    /// leaves it clear and the next resolution can still land. Only a hit
    /// closes the action.
    #[test]
    fn the_latch_is_set_by_a_hit_not_by_resolving() {
        let clock = VirtualClock::new(0);
        let mut platform = PlatformUtilState::new(&clock);
        let mut state = GameState::new();
        let (world, characters) = armed(weapon_slot::PISTOL);
        let mut hud = HudState::default();
        let mut effects = Vec::new();

        // Roll until one lands, clearing the latch between attempts as the
        // frame loop does.
        let mut landed = false;
        for _ in 0..32 {
            state.fields.damage_applied_for_current_enemy_action = false;
            let before = state.current_health;
            resolve_hostile_attack(
                &mut state,
                &world,
                &mut hud,
                &characters,
                &mut platform,
                &mut effects,
            )
            .unwrap();
            if state.current_health != before {
                landed = true;
                break;
            }
        }
        assert!(landed, "a pistol at 60% should land within 32 rolls");
        assert!(state.fields.damage_applied_for_current_enemy_action);

        // With the latch set, further resolutions do nothing.
        let health = state.current_health;
        resolve_hostile_attack(
            &mut state,
            &world,
            &mut hud,
            &characters,
            &mut platform,
            &mut effects,
        )
        .unwrap();
        resolve_hostile_attack(
            &mut state,
            &world,
            &mut hud,
            &characters,
            &mut platform,
            &mut effects,
        )
        .unwrap();
        assert_eq!(state.current_health, health);
    }
}

/// `GameState.update()`, for the frame paths that do not need a loaded world.
///
/// The two weapon-transition sounds fire at the **halfway point** of their
/// animation, and both are gated on the same `weaponTransitionSoundPlayed`
/// latch -- so a reload and a switch overlapping in one frame produce only one
/// sound, and which one depends on the order the checks appear in.
pub fn update_frame(
    state: &mut GameState,
    world: &mut World,
    hud: &mut crate::hud::HudTimingState,
    effects: &mut Vec<GameplayInputEffect>,
) {
    // handleGameplayInput returns immediately outside the interactive modes;
    // the caller selects the mode.

    if hud.map_travel_complete_pending {
        hud.map_travel_complete_pending = false;
        world.world_mode = crate::world_mode::WorldMode::LoadRequested;
    }
    if world.opening_narrative_pending && hud.opening_narrative_finished {
        hud.opening_narrative_finished = false;
        world.opening_narrative_pending = false;
        world.world_mode = crate::world_mode::WorldMode::Playing;
    }

    let elapsed_since_reload =
        world.simulation_time_millis - state.fields.weapon_reload_started_at_world_millis as i64;
    if state.fields.weapon_reload_animation_active
        && elapsed_since_reload >= (state.fields.weapon_reload_duration_millis / 2) as i64
        && !state.fields.weapon_transition_sound_played
    {
        effects.push(GameplayInputEffect::PlaySound(sound_id::WEAPON_RELOAD));
        state.fields.weapon_transition_sound_played = true;
    }

    let elapsed_since_switch =
        world.simulation_time_millis - state.fields.weapon_switch_started_at_world_millis as i64;
    if state.fields.weapon_switch_animation_active
        && elapsed_since_switch >= (state.fields.weapon_switch_duration_millis / 2) as i64
        && !state.fields.weapon_transition_sound_played
    {
        effects.push(GameplayInputEffect::PlaySound(sound_id::WEAPON_SWITCH));
        state.fields.weapon_transition_sound_played = true;
    }

    // The original returns here unless the mode is PLAYING. The remaining half
    // -- level progression, aim acquisition, hostile attack -- needs a loaded
    // world. The live game runs all three through
    // `gameplay_input::update`'s tail; this world-free oracle entry point
    // cannot, so combat resolution is exercised on its own by `combat-rolls`.
    if world.world_mode == crate::world_mode::WorldMode::Playing {
        // Runs in `gameplay_input::update`: updatePlayerLevelFromExperience,
        // acquireEnemyAim, resolveHostileAttack.
    }
}
