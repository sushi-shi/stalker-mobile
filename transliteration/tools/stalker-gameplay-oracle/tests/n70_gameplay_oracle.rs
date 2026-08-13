//! Live-path differential oracle for the gameplay vertical slice.
//!
//! Reference: the strict transliteration driven through `stalker-linux`'s
//! headless `Session` — the real boot, menu, LoadingScreen, `/l0` load and
//! per-frame `GameState.update` / `World.updateWorld` path, on a virtual
//! clock with the retail-compatible RNG pinned at a frame boundary.
//!
//! Candidate: the modern `stalker-engine` `GameSession` — `import_jar`,
//! `load_level`, and `advance` with normalized input commands, its own
//! `java.util.Random` port pinned to the same seed.
//!
//! Both sides receive the same per-frame inputs and clock deltas; after every
//! frame the full combat/inventory/transition state is compared field for
//! field. Discrete state (modes, indices, health, ammo, money, experience,
//! RNG state, defeat flags, windows, latches) must match exactly; aim angles
//! are compared under a small tolerance because the candidate uses reviewed
//! closed-form equivalents of the recovered sine-table trigonometry.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{GameConfig, GameEvent, GameSession, InputCommand, PlayMode as CandidateMode};
use stalker_game_xlat::screens::ScreenRef;
use stalker_game_xlat::world_mode::WorldMode;
use stalker_linux::input::HostKey;
use stalker_linux::session::{Canvas, Session};

const N70_CANVAS: Canvas = Canvas {
    width: 176,
    height: 208,
};
const AIM_TOLERANCE_DEGREES: f32 = 2.5;

fn jar_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../_originals/Stalker_ru_nokn70.jar")
}

fn scratch(label: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "stalker-gameplay-oracle-{label}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("scratch directory");
    directory
}

struct Cleanup(PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Boots the reference session through the real menu route to a drawable
/// `/l0` world in `PLAYING` mode, exactly as a player reaches it.
fn boot_reference(label: &str) -> Option<(Session, Cleanup)> {
    let path = jar_path();
    if !path.exists() {
        return None;
    }
    let directory = scratch(label);
    let cleanup = Cleanup(directory.clone());
    let mut session =
        Session::open_with_storage(&path, N70_CANVAS, &directory).expect("the archive opens");
    session.use_virtual_clock(0);
    session.frame();
    session.frame();
    session.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
    session.frame();
    assert_eq!(session.active_screen(), Some(ScreenRef::ConfirmationDialog));
    session.set_key(HostKey::Backspace, true);
    session.set_key(HostKey::Backspace, false);
    assert_eq!(session.active_screen(), Some(ScreenRef::MainMenu));

    session.set_key(HostKey::Enter, true);
    session.set_key(HostKey::Enter, false);
    assert_eq!(session.active_screen(), Some(ScreenRef::Loading));
    session.frame();
    assert_eq!(session.active_screen(), Some(ScreenRef::Gameplay));
    session.frame();
    session.frame();
    assert_eq!(session.world().world_mode, WorldMode::OpeningNarrative);
    session.set_key(HostKey::Escape, true);
    session.frame();
    session.set_key(HostKey::Escape, false);
    assert_eq!(session.world().world_mode, WorldMode::Playing);
    Some((session, cleanup))
}

fn content() -> Arc<ContentDatabase> {
    let bytes = std::fs::read(jar_path()).expect("boot_reference gated on the archive");
    Arc::new(ContentDatabase::import_jar(&bytes).unwrap())
}

/// Boots the candidate to the same point: `/l0` loaded, clock initialized,
/// and one world frame run at the same clamped 250 ms delta the reference's
/// narrative-skip frame observes after the 3001 ms splash hold.
fn boot_candidate(content: &Arc<ContentDatabase>) -> (GameSession, u64) {
    let mut game = GameSession::new(Arc::clone(content), GameConfig::default()).unwrap();
    game.load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    game.advance(0, []).unwrap();
    let now = stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS as u64 + 1;
    game.advance(now, []).unwrap();
    (game, now)
}

struct Pair {
    reference: Session,
    candidate: GameSession,
    now: u64,
    frame: u32,
    events: Vec<GameEvent>,
}

impl Pair {
    fn boot(label: &str, seed: i64) -> Option<(Self, Cleanup)> {
        let (mut reference, cleanup) = boot_reference(label)?;
        let content = content();
        let (mut candidate, now) = boot_candidate(&content);
        reference.seed_game_random(seed);
        candidate.seed_random(seed);
        let pair = Self {
            reference,
            candidate,
            now,
            frame: 0,
            events: Vec::new(),
        };
        pair.compare("boot");
        Some((pair, cleanup))
    }

    /// Boots both sides directly at a chosen location: the reference through
    /// its diagnostic `enter_gameplay_at` (the same `resetForNewGame` +
    /// `loadLocation` the retail route runs, minus the menu), the candidate
    /// through `load_level`.
    fn boot_at(label: &str, seed: i64, location: i32) -> Option<(Self, Cleanup)> {
        let path = jar_path();
        if !path.exists() {
            return None;
        }
        let directory = scratch(label);
        let cleanup = Cleanup(directory.clone());
        let mut reference =
            Session::open_with_storage(&path, N70_CANVAS, &directory).expect("the archive opens");
        reference.use_virtual_clock(0);
        reference.enter_gameplay_at(location);
        assert_eq!(reference.world().world_mode, WorldMode::Playing);
        // One zero-delta frame so the first Playing update (aim acquisition's
        // -100 sentinel, the cleared recomputation) has run on both sides.
        reference.frame();
        let content = content();
        let mut candidate = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
        candidate
            .load_level(&LevelId::new(format!("levels/l{location}")).unwrap())
            .unwrap();
        candidate.advance(0, []).unwrap();
        reference.seed_game_random(seed);
        candidate.seed_random(seed);
        let pair = Self {
            reference,
            candidate,
            now: 0,
            frame: 0,
            events: Vec::new(),
        };
        pair.compare("boot-at");
        Some((pair, cleanup))
    }

    /// One lockstep frame: the same keys and the same clock delta on both
    /// sides, then a full state comparison.
    fn step(&mut self, keys: &[HostKey], commands: Vec<InputCommand>, delta_millis: u64) {
        for key in keys {
            self.reference.set_key(*key, true);
        }
        self.reference.advance_clock(delta_millis as i64);
        self.reference.frame();
        for key in keys {
            self.reference.set_key(*key, false);
        }
        self.now += delta_millis;
        self.frame += 1;
        let events = self.candidate.advance(self.now, commands).unwrap();
        self.events.extend(events.game);
        self.compare(&format!("frame {}", self.frame));
    }

    fn idle(&mut self, frames: u32, delta_millis: u64) {
        for _ in 0..frames {
            self.step(&[], Vec::new(), delta_millis);
        }
    }

    /// One lockstep frame without the state comparison, for the single frame
    /// where the reference leaves the comparable gameplay window (its DEATH
    /// expiry returns to the menu while the candidate reports game over).
    fn step_unchecked(&mut self, delta_millis: u64) {
        self.reference.advance_clock(delta_millis as i64);
        self.reference.frame();
        self.now += delta_millis;
        self.frame += 1;
        let events = self.candidate.advance(self.now, Vec::new()).unwrap();
        self.events.extend(events.game);
    }

    fn reference_trace(&self) -> Trace {
        let world = self.reference.world();
        let state = &self.reference.runtime().game_state;
        let section = world.current_sublevel_id as usize;
        let count = world.enemy_count_by_sublevel[section] as usize;
        Trace {
            mode: mode_label_reference(world.world_mode),
            simulation_time_millis: world.simulation_time_millis,
            random_state: self.reference.game_random_state() as u64,
            health: i32::from(state.current_health),
            maximum_health: i32::from(state.fields.maximum_health),
            ammo: [
                i32::from(state.fields.weapon_ammo_by_slot[0]),
                i32::from(state.fields.weapon_ammo_by_slot[1]),
                i32::from(state.fields.weapon_ammo_by_slot[2]),
                i32::from(state.fields.weapon_ammo_by_slot[3]),
            ],
            weapon_slot: state.fields.current_weapon_slot,
            money: i32::from(state.fields.money_balance),
            experience: i32::from(state.fields.experience_points),
            player_level: i32::from(state.fields.player_level),
            section: section as i32,
            connection: i32::from(world.current_connection_index),
            active: world.active_enemy_index,
            dying: world.dying_enemy_index,
            aimed: world.aimed_enemy_index,
            hostile: state.fields.hostile_target_in_crosshair,
            latch: state.fields.damage_applied_for_current_enemy_action,
            damage_window: world.enemy_damage_window_active,
            defeated: world.enemy_defeated_by_sublevel[section][..count].to_vec(),
            defeated_count: world.defeated_enemy_count,
            visible_undefeated: i32::from(world.visible_undefeated_enemy_count),
            cleared: world.sublevel_cleared_by_location[world.current_location_id as usize]
                [section],
            snap: world.aim_snap_active,
        }
    }

    fn candidate_trace(&self) -> (Trace, f32, f32) {
        let gameplay = self
            .candidate
            .gameplay()
            .expect("the candidate has a loaded level");
        let attributes = |key: &str| {
            self.candidate
                .campaign()
                .attributes
                .get(key)
                .copied()
                .unwrap_or(0)
        };
        let trace = Trace {
            mode: mode_label_candidate(gameplay.mode),
            simulation_time_millis: gameplay.simulation_time_millis,
            random_state: self.candidate.random_state(),
            health: gameplay.player.current_health,
            maximum_health: gameplay.player.maximum_health,
            ammo: gameplay.player.weapon_ammo_by_slot,
            weapon_slot: gameplay.player.current_weapon_slot,
            money: self.candidate.campaign().money,
            experience: attributes("experience"),
            player_level: attributes("player-level"),
            section: gameplay.current_section as i32,
            connection: i32::from(gameplay.current_connection),
            active: gameplay.enemies.active,
            dying: gameplay.enemies.dying,
            aimed: gameplay.enemies.aimed,
            hostile: gameplay.player.hostile_target_in_crosshair,
            latch: gameplay.player.damage_latch,
            damage_window: gameplay.enemies.damage_window_active,
            defeated: gameplay.defeated[gameplay.current_section].clone(),
            defeated_count: gameplay.enemies.defeated_count,
            visible_undefeated: gameplay.enemies.visible_undefeated,
            cleared: gameplay.cleared_sections[gameplay.current_section],
            snap: gameplay.aim.snap_active,
        };
        (trace, gameplay.aim.yaw_degrees, gameplay.aim.pitch_degrees)
    }

    fn compare(&self, at: &str) {
        let reference = self.reference_trace();
        let (candidate, yaw, pitch) = self.candidate_trace();
        assert_eq!(reference, candidate, "{at}: state traces diverged");
        let world = self.reference.world();
        assert!(
            (world.aim_yaw_degrees - yaw).abs() <= AIM_TOLERANCE_DEGREES,
            "{at}: aim yaw diverged: reference {} candidate {yaw}",
            world.aim_yaw_degrees
        );
        assert!(
            (world.aim_pitch_degrees - pitch).abs() <= AIM_TOLERANCE_DEGREES,
            "{at}: aim pitch diverged: reference {} candidate {pitch}",
            world.aim_pitch_degrees
        );
    }

    /// Item counts from both sides: the reference's live inventory and quest
    /// slots against the candidate's campaign-owned counts.
    fn compare_items(&self, at: &str) {
        let state = &self.reference.runtime().game_state;
        let mut reference = BTreeMap::<i16, u32>::new();
        for slot in 0..state.fields.inventory_item_count as usize {
            let id = state.fields.inventory_item_ids[slot];
            if id > 0 {
                *reference.entry(id).or_default() += 1;
            }
        }
        for id in &state.fields.quest_item_ids {
            if *id > 0 {
                *reference.entry(*id).or_default() += 1;
            }
        }
        let mut candidate = BTreeMap::<i16, u32>::new();
        for (name, count) in &self.candidate.campaign().inventory {
            let raw = stalker_engine::items::item_raw_id(name.as_str())
                .unwrap_or_else(|| panic!("{at}: unmapped candidate item {name}"));
            *candidate.entry(raw).or_default() += count;
        }
        assert_eq!(reference, candidate, "{at}: item counts diverged");
    }

    /// Turns the aim by whole 2-degree key steps until it rests within
    /// `margin` of `target_yaw`, driving both sides with identical inputs.
    fn steer_yaw_to(&mut self, target_yaw: f32, margin: f32) {
        for _ in 0..256 {
            let (_, yaw, _) = self.candidate_trace();
            let difference = target_yaw - yaw;
            if difference.abs() <= margin {
                return;
            }
            if self.candidate_trace().0.snap {
                return;
            }
            let (key, delta) = if difference > 0.0 {
                (HostKey::Left, 2.0)
            } else {
                (HostKey::Right, -2.0)
            };
            self.step(
                &[key],
                vec![InputCommand::Aim {
                    yaw_delta: delta,
                    pitch_delta: 0.0,
                }],
                100,
            );
        }
        panic!("steering never reached yaw {target_yaw}");
    }

    fn steer_pitch_to(&mut self, target_pitch: f32, margin: f32) {
        for _ in 0..128 {
            let (_, _, pitch) = self.candidate_trace();
            let difference = target_pitch - pitch;
            if difference.abs() <= margin {
                return;
            }
            if self.candidate_trace().0.snap {
                return;
            }
            let (key, delta) = if difference > 0.0 {
                (HostKey::Up, 2.0)
            } else {
                (HostKey::Down, -2.0)
            };
            self.step(
                &[key],
                vec![InputCommand::Aim {
                    yaw_delta: 0.0,
                    pitch_delta: delta,
                }],
                100,
            );
        }
        panic!("steering never reached pitch {target_pitch}");
    }

    fn fire(&mut self) {
        self.step(&[HostKey::Enter], vec![InputCommand::Fire], 100);
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Trace {
    mode: &'static str,
    simulation_time_millis: i64,
    random_state: u64,
    health: i32,
    maximum_health: i32,
    ammo: [i32; 4],
    weapon_slot: i8,
    money: i32,
    experience: i32,
    player_level: i32,
    section: i32,
    connection: i32,
    active: i8,
    dying: i8,
    aimed: i8,
    hostile: bool,
    latch: bool,
    damage_window: bool,
    defeated: Vec<bool>,
    defeated_count: i8,
    visible_undefeated: i32,
    cleared: bool,
    snap: bool,
}

fn mode_label_reference(mode: WorldMode) -> &'static str {
    match mode {
        WorldMode::Playing => "playing",
        WorldMode::SublevelConnection => "sublevel-connection",
        WorldMode::FinalizeSublevelConnection => "finalize-sublevel-connection",
        WorldMode::Death => "death",
        WorldMode::Dialogue => "dialogue",
        _ => "other",
    }
}

fn mode_label_candidate(mode: CandidateMode) -> &'static str {
    match mode {
        CandidateMode::Playing => "playing",
        CandidateMode::SublevelConnection => "sublevel-connection",
        CandidateMode::FinalizeSublevelConnection => "finalize-sublevel-connection",
        CandidateMode::Death => "death",
        CandidateMode::Dialogue => "dialogue",
    }
}

/// Walks both sides from the boot section into the section holding the
/// slice's enemies (the first tier-0 bandit room reachable from spawn),
/// comparing every frame of the transition.
fn travel_to_enemy_section(pair: &mut Pair) -> usize {
    // Find, from the shared level data, the spawn-section connection whose
    // destination section holds enemies.
    let (target_connection, destination) = {
        let gameplay = pair.candidate.gameplay().unwrap();
        let level = pair.candidate.level_world().unwrap();
        let section = &level.map().sections[gameplay.current_section];
        section
            .viewpoints
            .iter()
            .enumerate()
            .find_map(|(index, viewpoint)| {
                let destination = viewpoint.destination_section_index?;
                (!level.map().sections[destination].enemies.is_empty())
                    .then_some((index, destination))
            })
            .expect("a spawn connection leads to an enemy section")
    };
    let target_yaw = pair.candidate.gameplay().unwrap().connections.yaw_degrees[target_connection];
    let target_pitch = {
        let gameplay = pair.candidate.gameplay().unwrap();
        (gameplay.connections.min_pitch_degrees[target_connection]
            + gameplay.connections.max_pitch_degrees[target_connection])
            / 2.0
    };
    pair.steer_yaw_to(target_yaw, 4.0);
    pair.steer_pitch_to(target_pitch, 4.0);
    pair.fire();
    assert_eq!(
        pair.candidate_trace().0.mode,
        "sublevel-connection",
        "the fire press entered the section transition"
    );
    for _ in 0..256 {
        if pair.candidate_trace().0.mode == "playing" {
            break;
        }
        pair.idle(1, 100);
    }
    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "playing", "the transition completed");
    assert_eq!(trace.section, destination as i32);
    destination
}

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

    // The cleared section persists across a save round-trip.
    let save = pair.candidate.save().to_bytes().unwrap();
    let mut restored = GameSession::new(content(), GameConfig::default()).unwrap();
    restored
        .restore(stalker_engine::SaveGame::from_bytes(&save).unwrap())
        .unwrap();
    assert_eq!(
        restored.snapshot().gameplay,
        pair.candidate.snapshot().gameplay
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

#[test]
fn inventory_operations_match_the_live_reference() {
    let Some((mut pair, _cleanup)) = Pair::boot("inventory", 0x5EED_0004) else {
        eprintln!("corpus absent; skipping the gameplay oracle");
        return;
    };
    use stalker_game_xlat::inventory as reference_inventory;

    let give = |pair: &mut Pair, raw: i16| {
        {
            let session = &mut pair.reference;
            let (state, world, hud) = session.interaction_parts();
            reference_inventory::add_inventory_item(state, hud, world, raw).unwrap();
        }
        pair.candidate.give_item(raw).unwrap();
        pair.compare("give");
        pair.compare_items("give");
    };
    let activate = |pair: &mut Pair, raw: i16| {
        {
            let session = &mut pair.reference;
            let (state, world, hud) = session.interaction_parts();
            let mut effects = Vec::new();
            reference_inventory::activate_inventory_item(state, hud, world, &mut effects, raw)
                .unwrap();
        }
        pair.candidate.use_item(raw).unwrap();
        pair.compare("activate");
        pair.compare_items("activate");
    };
    let remove = |pair: &mut Pair, raw: i16| {
        {
            let session = &mut pair.reference;
            let (state, _world, _hud) = session.interaction_parts();
            reference_inventory::remove_inventory_item(state, raw);
        }
        pair.candidate.remove_item(raw).unwrap();
        pair.compare("remove");
        pair.compare_items("remove");
    };

    // An AK-47 implies its magazine — but the implicit magazine activates
    // *before* the rifle lands in the inventory, so it cannot load and the
    // magazine item stays held. Preserved quirk on both sides.
    give(&mut pair, 117);
    assert_eq!(pair.candidate_trace().0.ammo[1], 0);
    assert_eq!(
        pair.candidate.campaign().inventory
            [&stalker_content::ItemId::new("aks-74u-magazine").unwrap()],
        1
    );
    // Activating the rifle switches to it and loads the held magazine.
    activate(&mut pair, 117);
    assert_eq!(pair.candidate_trace().0.ammo[1], 30);
    // Money pickups self-activate into the balance.
    give(&mut pair, 140);
    assert_eq!(pair.candidate_trace().0.money, 100);
    // First-aid kits at full health still consume themselves.
    give(&mut pair, 101);
    activate(&mut pair, 101);
    // Armor raises the bullet defense both sides read in combat.
    give(&mut pair, 110);
    activate(&mut pair, 110);
    // The pistol can never be removed; a rifle can.
    remove(&mut pair, 116);
    remove(&mut pair, 117);
    // Quest items cap at the five recovered slots.
    for _ in 0..6 {
        give(&mut pair, 127);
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
            .find(|(_, code)| (4..=21).contains(*code))
            .map(|(index, code)| (index, *code))
            .expect("the spawn section has a speaker interactive")
    };
    let target_yaw = pair.candidate.gameplay().unwrap().interactives.yaw_degrees[index];
    let target_pitch = {
        let gameplay = pair.candidate.gameplay().unwrap();
        (gameplay.interactives.min_pitch_degrees[index]
            + gameplay.interactives.max_pitch_degrees[index])
            / 2.0
    };
    pair.steer_yaw_to(target_yaw, 3.0);
    pair.steer_pitch_to(target_pitch, 1.5);
    pair.fire();

    let trace = pair.candidate_trace().0;
    assert_eq!(trace.mode, "dialogue", "both sides entered dialogue mode");
    let expected = stalker_content::n70_dialogue_bindings()
        .iter()
        .find(|binding| binding.speaker_id == code)
        .expect("the ledger binds every speaker code")
        .id
        .clone();
    assert!(
        pair.events.iter().any(|event| matches!(
            event,
            GameEvent::DialogueStarted { dialogue } if dialogue.as_str() == expected
        )),
        "the candidate opened {expected} for speaker code {code}"
    );
    let view = pair
        .candidate
        .dialogue_view()
        .unwrap()
        .expect("a live conversation is open");
    assert_eq!(view.dialogue.as_str(), expected);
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
