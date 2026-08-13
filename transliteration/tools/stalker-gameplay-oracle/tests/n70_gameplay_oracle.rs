//! Live-path differential oracle for the gameplay world.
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
//! frame the full combat/inventory/travel/transition state is compared field
//! for field. Discrete state (modes, indices, health, ammo, money,
//! experience, RNG state, defeat flags, windows, latches, the world-map
//! location tables, dialogue phases, radiation) must match exactly; aim
//! angles are compared under a small tolerance because the candidate uses
//! reviewed closed-form equivalents of the recovered sine-table trigonometry.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{GameConfig, GameEvent, GameSession, InputCommand, PlayMode as CandidateMode};
use stalker_game_xlat::inventory as reference_inventory;
use stalker_game_xlat::map_travel as reference_map_travel;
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

/// The eighteen speaker phase fields, in ledger order.
const PHASE_NAMES: [&str; 18] = [
    "wonk",
    "fence",
    "rusty",
    "galosh",
    "mole",
    "parent",
    "muzzle",
    "gutalin",
    "hose",
    "belomor",
    "kainazovskiy",
    "coward",
    "whistler",
    "manikovskiy",
    "cap",
    "kobold",
    "ghost",
    "radio",
];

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
        // Seed before the load: `loadSublevelRuntime`'s enemy initialization
        // rolls the shared generator, so a spawn section with enemies must
        // see identical draws on both sides.
        reference.seed_game_random(seed);
        reference.enter_gameplay_at(location);
        assert_eq!(reference.world().world_mode, WorldMode::Playing);
        // One zero-delta frame so the first Playing update (aim acquisition's
        // -100 sentinel, the cleared recomputation) has run on both sides.
        reference.frame();
        let content = content();
        let mut candidate = GameSession::new(Arc::clone(&content), GameConfig::default()).unwrap();
        candidate.seed_random(seed);
        candidate
            .load_level(&LevelId::new(format!("levels/l{location}")).unwrap())
            .unwrap();
        candidate.advance(0, []).unwrap();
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
    /// where the reference leaves the comparable gameplay window (a timed
    /// DEATH or ENDING expiry returns it to the menu while the candidate
    /// reports its terminal event).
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
        let runtime = self.reference.runtime();
        let state = &runtime.game_state;
        let fields = &state.fields;
        let section = world.current_sublevel_id as usize;
        let count = world.enemy_count_by_sublevel[section] as usize;
        let phases = vec![
            ("wonk", i32::from(fields.wonk_dialogue_phase)),
            ("fence", i32::from(fields.fence_dialogue_phase)),
            ("rusty", i32::from(fields.rusty_dialogue_phase)),
            ("galosh", i32::from(fields.galosh_dialogue_phase)),
            ("mole", i32::from(fields.mole_dialogue_phase)),
            ("parent", i32::from(fields.parent_dialogue_phase)),
            ("muzzle", i32::from(fields.muzzle_dialogue_phase)),
            ("gutalin", i32::from(fields.gutalin_dialogue_phase)),
            ("hose", i32::from(fields.hose_dialogue_phase)),
            ("belomor", i32::from(fields.belomor_dialogue_phase)),
            (
                "kainazovskiy",
                i32::from(fields.kainazovskiy_dialogue_phase),
            ),
            ("coward", i32::from(fields.coward_dialogue_phase)),
            ("whistler", i32::from(fields.whistler_dialogue_phase)),
            ("manikovskiy", i32::from(fields.manikovskiy_dialogue_phase)),
            ("cap", i32::from(fields.cap_dialogue_phase)),
            ("kobold", i32::from(fields.kobold_dialogue_phase)),
            ("ghost", i32::from(fields.ghost_dialogue_phase)),
            ("radio", i32::from(fields.radio_dialogue_phase)),
        ];
        Trace {
            mode: mode_label_reference(world.world_mode),
            simulation_time_millis: world.simulation_time_millis,
            random_state: self.reference.game_random_state() as u64,
            health: i32::from(state.current_health),
            maximum_health: i32::from(fields.maximum_health),
            ammo: [
                i32::from(fields.weapon_ammo_by_slot[0]),
                i32::from(fields.weapon_ammo_by_slot[1]),
                i32::from(fields.weapon_ammo_by_slot[2]),
                i32::from(fields.weapon_ammo_by_slot[3]),
            ],
            weapon_slot: fields.current_weapon_slot,
            money: i32::from(fields.money_balance),
            experience: i32::from(fields.experience_points),
            player_level: i32::from(fields.player_level),
            section: section as i32,
            connection: i32::from(world.current_connection_index),
            active: world.active_enemy_index,
            dying: world.dying_enemy_index,
            aimed: world.aimed_enemy_index,
            hostile: fields.hostile_target_in_crosshair,
            latch: fields.damage_applied_for_current_enemy_action,
            damage_window: world.enemy_damage_window_active,
            defeated: world.enemy_defeated_by_sublevel[section][..count].to_vec(),
            defeated_count: world.defeated_enemy_count,
            visible_undefeated: i32::from(world.visible_undefeated_enemy_count),
            cleared: world.sublevel_cleared_by_location[world.current_location_id as usize]
                [section],
            snap: world.aim_snap_active,
            location: world.current_location_id,
            selected: world.selected_map_location_id,
            map_available: fields.map_available,
            travel_active: runtime.hud.timing.map_travel_active,
            radiation: world.radiation_damage_active,
            unlocked: world.location_unlocked.clone(),
            closed: world.location_closed.clone(),
            repeatable: world.location_repeatable.clone(),
            phases,
        }
    }

    fn candidate_trace(&self) -> (Trace, f32, f32) {
        let gameplay = self
            .candidate
            .gameplay()
            .expect("the candidate has a loaded level");
        let campaign = self.candidate.campaign();
        let attributes = |key: &str| campaign.attributes.get(key).copied().unwrap_or(0);
        let location_table = |set: &std::collections::BTreeSet<String>| {
            (0..stalker_engine::locations::LOCATION_COUNT as i32)
                .map(|id| set.contains(&stalker_engine::locations::location_name(id)))
                .collect::<Vec<bool>>()
        };
        let phases = PHASE_NAMES
            .iter()
            .map(|name| {
                let id = stalker_content::DialogueId::new(*name).expect("ledger IDs are stable");
                (
                    *name,
                    campaign.dialogue_phases.get(&id).copied().unwrap_or(0),
                )
            })
            .collect();
        let trace = Trace {
            mode: mode_label_candidate(gameplay.mode),
            simulation_time_millis: gameplay.simulation_time_millis,
            random_state: self.candidate.random_state(),
            health: gameplay.player.current_health,
            maximum_health: gameplay.player.maximum_health,
            ammo: gameplay.player.weapon_ammo_by_slot,
            weapon_slot: gameplay.player.current_weapon_slot,
            money: campaign.money,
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
            cleared: gameplay.cleared_by_location[gameplay.current_location as usize]
                [gameplay.current_section],
            snap: gameplay.aim.snap_active,
            location: gameplay.current_location,
            selected: gameplay.selected_location,
            map_available: campaign.flags.contains("map-available"),
            travel_active: gameplay.travel.active,
            radiation: gameplay.radiation_damage_active,
            unlocked: location_table(&campaign.unlocked_locations),
            closed: location_table(&campaign.closed_locations),
            repeatable: location_table(&campaign.repeatable_locations),
            phases,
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

    /// The pause menu's journal: `rebuildAvailableMapLocations` on the live
    /// reference statics against the candidate's derived journal rows.
    fn compare_journal(&mut self, at: &str) {
        {
            let (state, world, _) = self.reference.interaction_parts();
            reference_map_travel::rebuild_available_map_locations(state, world).unwrap();
        }
        let fields = &self.reference.runtime().game_state.fields;
        let count = fields.available_map_location_count as usize;
        let text_ids = fields
            .available_map_location_text_ids
            .as_ref()
            .expect("rebuild allocated the journal");
        let ids = fields
            .available_map_location_ids
            .as_ref()
            .expect("rebuild allocated the journal");
        let reference_rows: Vec<(i32, i8)> =
            (0..count).map(|slot| (text_ids[slot], ids[slot])).collect();
        let location = self.candidate.gameplay().unwrap().current_location;
        let candidate_rows =
            stalker_engine::available_map_journal(self.candidate.campaign(), location);
        assert_eq!(reference_rows, candidate_rows, "{at}: journal diverged");
    }

    /// Grants one item on both sides through the recovered `addInventoryItem`
    /// path, then compares.
    fn give(&mut self, raw: i16) {
        {
            let (state, world, hud) = self.reference.interaction_parts();
            reference_inventory::add_inventory_item(state, hud, world, raw).unwrap();
        }
        self.candidate.give_item(raw).unwrap();
        self.compare("give");
        self.compare_items("give");
    }

    /// Activates one item on both sides through the recovered
    /// `activateInventoryItem` path, then compares.
    fn activate(&mut self, raw: i16) {
        {
            let (state, world, hud) = self.reference.interaction_parts();
            let mut effects = Vec::new();
            reference_inventory::activate_inventory_item(state, hud, world, &mut effects, raw)
                .unwrap();
        }
        self.candidate.use_item(raw).unwrap();
        self.compare("activate");
        self.compare_items("activate");
    }

    /// Places both sides at an authored section arrival viewpoint through the
    /// production `finishSublevelConnection` tail, then runs the compared
    /// FINALIZE frame that performs the real section load on both sides.
    fn enter_section_diagnostic(&mut self, section: i8, viewpoint: i8) {
        self.reference
            .enter_sublevel_viewpoint_for_diagnostic(section, viewpoint)
            .unwrap();
        self.candidate
            .enter_section_for_diagnostic(section as usize, viewpoint as usize)
            .unwrap();
        self.compare("diagnostic placement");
        self.idle(1, 100);
        assert_eq!(
            self.candidate_trace().0.mode,
            "playing",
            "the FINALIZE frame loaded the section"
        );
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

    /// The right soft key: the map arm in PLAYING, the confirm arm on the
    /// map screen.
    fn press_map_key(&mut self) {
        self.step(&[HostKey::Escape], vec![InputCommand::OpenMap], 100);
    }

    /// Left on the map screen: the next available location.
    fn press_map_next(&mut self) {
        self.step(&[HostKey::Left], vec![InputCommand::MapNext], 100);
    }

    /// Right on the map screen: the previous available location.
    fn press_map_previous(&mut self) {
        self.step(&[HostKey::Right], vec![InputCommand::MapPrevious], 100);
    }

    /// One advancing dialogue press on both sides.
    fn press_dialogue(&mut self) {
        self.step(
            &[HostKey::Enter],
            vec![InputCommand::DialogueChoice { index: 0 }],
            100,
        );
    }

    /// Fights until no visible undefeated enemy remains in the current
    /// section and the death animation has released, comparing every frame.
    ///
    /// The aim is steered deep into the active enemy's window rather than
    /// resting near its edge: the reference computes window bounds through
    /// the recovered sine-table interpolation, so an aim parked within the
    /// table's quantization sliver of a window boundary would classify
    /// differently on the two sides.
    fn clear_visible_enemies(&mut self) {
        for _ in 0..4_000 {
            let (trace, yaw, pitch) = self.candidate_trace();
            if trace.visible_undefeated == 0 && trace.dying == -1 {
                return;
            }
            if trace.hostile {
                self.fire();
                continue;
            }
            if trace.active >= 0 && trace.visible_undefeated > 0 && !trace.snap {
                let (target_yaw, target_pitch) = {
                    let enemies = &self.candidate.gameplay().unwrap().enemies;
                    let index = trace.active as usize;
                    (
                        enemies.yaw_degrees[index],
                        (enemies.min_pitch_degrees[index] + enemies.max_pitch_degrees[index]) / 2.0,
                    )
                };
                if (target_yaw - yaw).abs() > 1.0 {
                    let key = if target_yaw > yaw {
                        HostKey::Left
                    } else {
                        HostKey::Right
                    };
                    let delta = steer_step(
                        yaw,
                        target_yaw > yaw,
                        &[target_yaw - 10.0, target_yaw + 10.0],
                    );
                    self.step(
                        &[key],
                        vec![InputCommand::Aim {
                            yaw_delta: delta,
                            pitch_delta: 0.0,
                        }],
                        100,
                    );
                    continue;
                }
                if (target_pitch - pitch).abs() > 1.5 {
                    let key = if target_pitch > pitch {
                        HostKey::Up
                    } else {
                        HostKey::Down
                    };
                    let (min_pitch, max_pitch) = {
                        let enemies = &self.candidate.gameplay().unwrap().enemies;
                        let index = trace.active as usize;
                        (
                            enemies.min_pitch_degrees[index],
                            enemies.max_pitch_degrees[index],
                        )
                    };
                    let delta = steer_step(
                        pitch,
                        target_pitch > pitch,
                        &[min_pitch - 5.0, max_pitch + 5.0],
                    );
                    self.step(
                        &[key],
                        vec![InputCommand::Aim {
                            yaw_delta: 0.0,
                            pitch_delta: delta,
                        }],
                        100,
                    );
                    continue;
                }
            }
            self.idle(1, 100);
        }
        panic!("the visible enemies were never cleared");
    }

    /// Steers onto a connection's aim window and presses FIRE.
    fn fire_at_connection(&mut self, index: usize) {
        let target_yaw = self.candidate.gameplay().unwrap().connections.yaw_degrees[index];
        let target_pitch = {
            let gameplay = self.candidate.gameplay().unwrap();
            (gameplay.connections.min_pitch_degrees[index]
                + gameplay.connections.max_pitch_degrees[index])
                / 2.0
        };
        self.steer_yaw_to(target_yaw, 4.0);
        self.steer_pitch_to(target_pitch, 4.0);
        self.fire();
    }

    /// Steers onto an interactive's aim window and presses FIRE.
    fn fire_at_interactive(&mut self, index: usize) {
        let target_yaw = self.candidate.gameplay().unwrap().interactives.yaw_degrees[index];
        let target_pitch = {
            let gameplay = self.candidate.gameplay().unwrap();
            (gameplay.interactives.min_pitch_degrees[index]
                + gameplay.interactives.max_pitch_degrees[index])
                / 2.0
        };
        self.steer_yaw_to(target_yaw, 3.0);
        self.steer_pitch_to(target_pitch, 1.5);
        self.fire();
    }

    /// The interactive index carrying a dialogue-trigger code in the current
    /// section.
    fn interactive_with_code(&self, code: i16) -> usize {
        let gameplay = self.candidate.gameplay().unwrap();
        gameplay.interactive_trigger_codes[gameplay.current_section]
            .iter()
            .position(|candidate| *candidate == code)
            .unwrap_or_else(|| panic!("no interactive carries code {code}"))
    }

    /// Steps compared frames until the transition finishes back into play.
    fn wait_for_playing(&mut self) {
        for _ in 0..256 {
            if self.candidate_trace().0.mode == "playing" {
                return;
            }
            self.idle(1, 100);
        }
        panic!("the world never returned to PLAYING");
    }
}

/// One aim-key step toward a target that never lands within half a degree
/// of a window boundary. The reference computes its window edges through the
/// recovered sine-table interpolation while the candidate uses closed-form
/// trigonometry, so the two sides' edges sit a fraction of a degree apart; a
/// step landing inside that sliver would classify inside/outside differently
/// even though both simulations are exact. Both sides always receive the
/// identical chosen delta.
fn steer_step(current: f32, positive: bool, edges: &[f32]) -> f32 {
    for magnitude in [2.0f32, 1.0, 1.5, 0.5] {
        let delta = if positive { magnitude } else { -magnitude };
        let landing = current + delta;
        if edges.iter().all(|edge| (landing - edge).abs() >= 0.5) {
            return delta;
        }
    }
    if positive {
        0.25
    } else {
        -0.25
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
    location: i32,
    selected: i32,
    map_available: bool,
    travel_active: bool,
    radiation: bool,
    unlocked: Vec<bool>,
    closed: Vec<bool>,
    repeatable: Vec<bool>,
    phases: Vec<(&'static str, i32)>,
}

fn mode_label_reference(mode: WorldMode) -> &'static str {
    match mode {
        WorldMode::Playing => "playing",
        WorldMode::SublevelConnection => "sublevel-connection",
        WorldMode::FinalizeSublevelConnection => "finalize-sublevel-connection",
        WorldMode::Death => "death",
        WorldMode::Dialogue => "dialogue",
        WorldMode::WorldMap => "world-map",
        WorldMode::LoadRequested => "load-requested",
        WorldMode::LoadLocation => "load-location",
        WorldMode::Ending => "ending",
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
        CandidateMode::WorldMap => "world-map",
        CandidateMode::LoadRequested => "load-requested",
        CandidateMode::LoadLocation => "load-location",
        CandidateMode::Ending => "ending",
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
    pair.fire_at_connection(target_connection);
    assert_eq!(
        pair.candidate_trace().0.mode,
        "sublevel-connection",
        "the fire press entered the section transition"
    );
    pair.wait_for_playing();
    let trace = pair.candidate_trace().0;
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
    let remove = |pair: &mut Pair, raw: i16| {
        {
            let (state, _world, _hud) = pair.reference.interaction_parts();
            reference_inventory::remove_inventory_item(state, raw);
        }
        pair.candidate.remove_item(raw).unwrap();
        pair.compare("remove");
        pair.compare_items("remove");
    };

    // An AK-47 implies its magazine — but the implicit magazine activates
    // *before* the rifle lands in the inventory, so it cannot load and the
    // magazine item stays held. Preserved quirk on both sides.
    pair.give(117);
    assert_eq!(pair.candidate_trace().0.ammo[1], 0);
    assert_eq!(
        pair.candidate.campaign().inventory
            [&stalker_content::ItemId::new("aks-74u-magazine").unwrap()],
        1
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
            .find(|(_, code)| (4..=21).contains(*code))
            .map(|(index, code)| (index, *code))
            .expect("the spawn section has a speaker interactive")
    };
    pair.fire_at_interactive(index);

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
        .position(|code| (4..=21).contains(code))
        .expect("the camp spawn section has speakers");
    pair.fire_at_interactive(speaker);
    assert_eq!(pair.candidate_trace().0.mode, "dialogue");
}

/// The kobold finale jump, the quest-item-gated connections of `/l16`, the
/// kainazovskiy handoff, and the complete ending state machine down to the
/// timed ENDING expiry and the continue-profile erasure.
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
    for name in [
        "levels/l15",
        "levels/l16",
        "levels/l5",
        "levels/l9",
        "levels/l4",
        "levels/l1",
        "levels/l14",
    ] {
        let level = content.level(&LevelId::new(name).unwrap()).unwrap();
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
