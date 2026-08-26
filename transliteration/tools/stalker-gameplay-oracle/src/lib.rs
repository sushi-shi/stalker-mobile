//! Differential gameplay-oracle harness between the modern engine and the
//! strict transliteration.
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
//! location tables, dialogue phases, radiation) must match exactly, and aim
//! angles must match exactly too: the engine runs the recovered sine-table
//! trigonometry (`stalker-engine::trig`), so the aim path is bit-for-bit
//! the transliteration's. Every steering helper therefore sends only the
//! recovered per-press step of two degrees.
//!
//! The recovered *held-key* aim model is compared separately, because a
//! steering helper cannot reach it: [`Pair::step`] presses and releases a key
//! inside one frame, so the reference's hold never crosses the 200 ms
//! acceleration threshold and its 8/10-degree arms never run.
//! [`Pair::press_aim_key`], [`Pair::hold_aim_key`] and
//! [`Pair::release_aim_key`] hold a key down across frames instead, after
//! [`Pair::align_paint_frames`] has put one recovered engine paint frame
//! under each reference paint. The engine derives the steps itself from the
//! key edge, so that comparison covers the thresholds, the step constants
//! and both clamps.
//!
//! The harness lives in the crate body so that both the per-subsystem
//! scenarios (`tests/n70_gameplay_oracle.rs`) and the campaign-length
//! acceptance runs (`tests/n70_campaign_oracle.rs`) drive the same live
//! sessions. The modern production crates must never depend on this crate:
//! it exists exactly to link both sides at once.
//!
//! [`menu_audio`] is the sibling oracle for the half this one cannot see:
//! the menu track is triggered by a screen activation, so it is decided
//! host-side rather than by the engine this harness drives.

pub mod menu_audio;

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use stalker_audio::tracks::TrackId;
use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{
    AimKey, GameConfig, GameEvent, GameSession, HostCommand, InputCommand,
    PlayMode as CandidateMode, RECOVERED_PAINT_FRAME_MILLIS,
};
use stalker_game_xlat::inventory as reference_inventory;
use stalker_game_xlat::map_travel as reference_map_travel;
use stalker_game_xlat::screens::ScreenRef;
use stalker_game_xlat::world_mode::WorldMode;
use stalker_linux::input::HostKey;
use stalker_linux::session::{Canvas, Session};
use stalker_platform::AudioEvent;

pub const N70_CANVAS: Canvas = Canvas {
    width: 176,
    height: 208,
};
pub const AIM_TOLERANCE_DEGREES: f32 = 0.0;

pub fn jar_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../_originals/nokia-n70_ru.jar")
}

pub fn scratch(label: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "stalker-gameplay-oracle-{label}-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("scratch directory");
    directory
}

pub struct Cleanup(pub PathBuf);

impl Drop for Cleanup {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Boots the reference session through the real menu route to a drawable
/// `/l0` world in `PLAYING` mode, exactly as a player reaches it.
pub fn boot_reference(label: &str) -> Option<(Session, Cleanup)> {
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
    // The right soft key answers the first-boot ENABLE_SOUND confirm with
    // "yes", so the reference's AudioManager plays live and the per-frame
    // audio comparison is exercised rather than vacuous.
    session.set_key(HostKey::Escape, true);
    session.set_key(HostKey::Escape, false);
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

pub fn content() -> Arc<ContentDatabase> {
    let bytes = std::fs::read(jar_path()).expect("boot_reference gated on the archive");
    Arc::new(ContentDatabase::import_jar(&bytes).unwrap())
}

/// The candidate configuration every comparison runs under.
///
/// The modern game's shipped inventory policies are deliberate divergences.
/// A use or a sale takes the slot the cursor is on, where the recovered
/// `removeInventoryItem(short)` takes the first copy at or after slot 1; and
/// a transaction retains the carousel selection, where recovered
/// `ItemCarousel.activate` resets both cursors to zero. The shipped pistol
/// also has to be reloaded once its clip empties, where the recovered
/// `fireWeapon` refilled it in the same frame. Nothing in the reference can
/// answer what the divergent game would do, so the oracle drives the
/// recovered halves by clearing those flags.
///
/// The weapon recoil is the one piece no flag can recover: the shipped game
/// replaced the recovered 200 ms up-and-back ramp with a 100 ms rise that
/// settles into the aim, on a per-weapon pattern, so neither its offset nor
/// its window length has a recovered counterpart to compare against. It is
/// therefore absent from [`Trace`] entirely — recorded in
/// `docs/BEHAVIORAL_DIFFERENCES.md` and pinned frame by frame by the
/// engine's own tests rather than compared here. Turning `aim_assist` on
/// below is still required: recoil is its inverse, and clearing recoil
/// restores the recovered *aim window*, which the shipped game narrows to
/// the reticle. Weakening `compare_items`,
/// `compare_shop`, or the ammunition trace to tolerate a difference would
/// trade a fact for a shrug; the modernizations are pinned separately.
pub fn oracle_config() -> GameConfig {
    GameConfig {
        slot_accurate_item_selection: false,
        preserve_shop_selection: false,
        counterparty_first_shop: false,
        safe_transfer_pickups: false,
        // The recovered awardLevelCompletionItems grant: a cleared room's
        // rewards enter the inventory at the kill, not via a corpse search.
        corpse_clear_rewards: false,
        continuous_key_aim: false,
        modern_reload_flow: false,
        // Recoil has no flag of its own: it is the inverse of aim assist.
        // Turning aim assist on is therefore how the oracle restores both
        // halves of the recovered combat model at once — the generous aim
        // box (ten degrees of yaw, five of pitch padding) and the recovered
        // camera, which never settles a kick into the aim — and it is also
        // the recovered 300 ms snap the reference already runs, which is why
        // the two were always the same choice. Enemy toughness needs no flag
        // here: bandits, the only faction these scenarios fight, fall to one
        // shot.
        aim_assist: true,
        // The recovered kill: one landed accuracy roll defeats any enemy,
        // whatever faction it is.
        derived_accuracy_stats: false,
        modern_armor_stats: false,
        // The recovered commit pays mission rewards on every map open.
        single_mission_rewards: false,
        item_notifications: false,
        random_encounters: false,
        ..GameConfig::default()
    }
}

/// Boots the candidate to the same point: `/l0` loaded into the recovered
/// OPENING_NARRATIVE mode, clock initialized, then the narrative-skip frame
/// at the same clamped 250 ms delta the reference's Escape press observes
/// after the 3001 ms splash hold.
pub fn boot_candidate(content: &Arc<ContentDatabase>) -> (GameSession, u64) {
    boot_candidate_with(content, oracle_config())
}

/// [`boot_candidate`] under a chosen configuration, so the divergence test
/// can walk the same opening under the shipped defaults.
pub fn boot_candidate_with(
    content: &Arc<ContentDatabase>,
    config: GameConfig,
) -> (GameSession, u64) {
    let mut game = GameSession::new(Arc::clone(content), config).unwrap();
    game.load_level(&LevelId::new("levels/l0").unwrap())
        .unwrap();
    game.advance(0, []).unwrap();
    let now = stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS as u64 + 1;
    game.advance(now, [InputCommand::DismissNarrative]).unwrap();
    (game, now)
}

/// The eighteen speaker phase fields, in ledger order.
pub const PHASE_NAMES: [&str; 18] = [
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

/// Frame-differential audio state: the reference's deterministic MMAPI
/// backend trace is consumed as per-frame deltas and compared against the
/// exact event list the candidate's `HostCommand`s drive through the same
/// recovered `AudioManager` policy (stop+rewind of the active player, the
/// volume write, the start, and the active-index latch).
pub struct AudioTrace {
    pub cursor: usize,
    pub vibration_cursor: usize,
    /// The candidate-side mirror of `AudioManager.activePlayerIndex`.
    pub active: i32,
    pub sound_enabled: bool,
    pub vibration_enabled: bool,
}

impl AudioTrace {
    pub fn at_boot(reference: &Session) -> Self {
        let audio = &reference.runtime().audio;
        Self {
            cursor: reference.audio_events().len(),
            vibration_cursor: reference.vibration_requests().len(),
            active: audio.active_player_index,
            sound_enabled: audio.sound_enabled,
            vibration_enabled: audio.vibration_enabled,
        }
    }

    /// `AudioManager.stop()`: stop+rewind of the active player, a silent
    /// no-op while the boot -1 sentinel stands.
    pub fn push_stop(&self, expected: &mut Vec<AudioEvent>) {
        if (0..TrackId::ALL.len() as i32).contains(&self.active) {
            expected.push(AudioEvent::Stopped(self.active as u32));
            expected.push(AudioEvent::Rewound(self.active as u32));
        }
    }
}

pub struct Pair {
    pub reference: Session,
    pub candidate: GameSession,
    pub now: u64,
    pub frame: u32,
    pub events: Vec<GameEvent>,
    pub audio: AudioTrace,
}

impl Pair {
    pub fn boot(label: &str, seed: i64) -> Option<(Self, Cleanup)> {
        let (mut reference, cleanup) = boot_reference(label)?;
        let content = content();
        let (mut candidate, now) = boot_candidate(&content);
        reference.seed_game_random(seed);
        candidate.seed_random(seed);
        let audio = AudioTrace::at_boot(&reference);
        let pair = Self {
            reference,
            candidate,
            now,
            frame: 0,
            events: Vec::new(),
            audio,
        };
        pair.compare("boot");
        Some((pair, cleanup))
    }

    /// Boots both sides directly at a chosen location: the reference through
    /// its diagnostic `enter_gameplay_at` (the same `resetForNewGame` +
    /// `loadLocation` the retail route runs, minus the menu), the candidate
    /// through `load_level`.
    pub fn boot_at(label: &str, seed: i64, location: i32) -> Option<(Self, Cleanup)> {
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
        let mut candidate = GameSession::new(Arc::clone(&content), oracle_config()).unwrap();
        candidate.seed_random(seed);
        candidate
            .load_level(&LevelId::new(format!("levels/l{location}")).unwrap())
            .unwrap();
        // The diagnostic reference enters PLAYING directly; the candidate's
        // fresh campaign opens on the recovered narrative mode, so its
        // zero-delta frame carries the dismissal.
        candidate
            .advance(0, [InputCommand::DismissNarrative])
            .unwrap();
        let audio = AudioTrace::at_boot(&reference);
        let pair = Self {
            reference,
            candidate,
            now: 0,
            frame: 0,
            events: Vec::new(),
            audio,
        };
        pair.compare("boot-at");
        Some((pair, cleanup))
    }

    /// One lockstep frame: the same keys and the same clock delta on both
    /// sides, then a full state comparison.
    pub fn step(&mut self, keys: &[HostKey], commands: Vec<InputCommand>, delta_millis: u64) {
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
        self.compare_audio(&format!("frame {}", self.frame), &events.host);
        self.compare(&format!("frame {}", self.frame));
    }

    /// Compares this frame's audio exactly: the reference's new MMAPI
    /// backend events and vibration requests against what the candidate's
    /// host commands produce under the recovered `AudioManager` policy.
    pub fn compare_audio(&mut self, at: &str, host: &[HostCommand]) {
        let mut expected = Vec::new();
        let mut vibrations = Vec::new();
        for command in host {
            match command {
                HostCommand::PlayAudio { asset, volume } => {
                    let track = TrackId::from_engine_asset(asset)
                        .unwrap_or_else(|| panic!("{at}: unmapped audio asset {asset}"))
                        .index() as u32;
                    // `play(int)`: refused entirely with sound disabled;
                    // otherwise stop+rewind the active player, write the
                    // recovered volume, start, and latch the index.
                    if self.audio.sound_enabled {
                        self.audio.push_stop(&mut expected);
                        expected.push(AudioEvent::Volume {
                            player: track,
                            level: (volume * 100.0).round() as i32,
                        });
                        expected.push(AudioEvent::Started(track));
                        self.audio.active = track as i32;
                    }
                }
                HostCommand::StopAudio => self.audio.push_stop(&mut expected),
                // `vibrate(int)`: refused when disabled or zero-length.
                HostCommand::Vibrate { milliseconds }
                    if self.audio.vibration_enabled && *milliseconds != 0 =>
                {
                    vibrations.push(*milliseconds as i32);
                }
                _ => {}
            }
        }
        let events = self.reference.audio_events();
        assert_eq!(
            &events[self.audio.cursor..],
            expected.as_slice(),
            "{at}: audio event traces diverged"
        );
        self.audio.cursor = events.len();
        let requests = self.reference.vibration_requests();
        assert_eq!(
            &requests[self.audio.vibration_cursor..],
            vibrations.as_slice(),
            "{at}: vibration traces diverged"
        );
        self.audio.vibration_cursor = requests.len();
    }

    pub fn idle(&mut self, frames: u32, delta_millis: u64) {
        for _ in 0..frames {
            self.step(&[], Vec::new(), delta_millis);
        }
    }

    /// Closes the candidate's paint-frame phase so that one reference paint
    /// and one recovered engine paint frame become the same frame.
    ///
    /// The reference paints whenever the harness calls `frame()`; the engine
    /// derives its paint cadence from its own clock, and the boot's clamped
    /// 250 ms narrative frame leaves it part-way through a period. Idling
    /// the remainder on both sides lines them up, after which stepping at
    /// [`stalker_engine::RECOVERED_PAINT_FRAME_MILLIS`] gives exactly one
    /// recovered aim step per reference paint.
    pub fn align_paint_frames(&mut self) {
        let phase = self.candidate.paint_frame_phase_millis();
        if phase != 0 {
            self.idle(1, u64::from(RECOVERED_PAINT_FRAME_MILLIS - phase));
        }
        assert_eq!(
            self.candidate.paint_frame_phase_millis(),
            0,
            "the candidate's paint-frame phase is closed"
        );
    }

    /// One lockstep paint frame with a direction key going *down* and
    /// staying down.
    ///
    /// [`Pair::step`] presses and releases inside one frame, so the
    /// reference's hold never reaches the recovered 200 ms threshold and the
    /// accelerated 8/10-degree arms are never compared. This delivers the
    /// press edge once, at the same virtual instant on both sides, and
    /// leaves it held until [`Pair::release_aim_key`].
    pub fn press_aim_key(&mut self, key: HostKey, aim: AimKey) {
        self.reference
            .advance_clock(i64::from(RECOVERED_PAINT_FRAME_MILLIS));
        self.reference.set_key(key, true);
        self.reference.frame();
        self.advance_candidate(vec![InputCommand::AimKey {
            key: aim,
            pressed: true,
        }]);
    }

    /// One lockstep paint frame with the key still held: no edge on either
    /// side, so both recovered hold timers keep running.
    pub fn hold_aim_key(&mut self) {
        self.reference
            .advance_clock(i64::from(RECOVERED_PAINT_FRAME_MILLIS));
        self.reference.frame();
        self.advance_candidate(Vec::new());
    }

    /// One lockstep paint frame with the direction key coming up.
    pub fn release_aim_key(&mut self, key: HostKey, aim: AimKey) {
        self.reference
            .advance_clock(i64::from(RECOVERED_PAINT_FRAME_MILLIS));
        self.reference.set_key(key, false);
        self.reference.frame();
        self.advance_candidate(vec![InputCommand::AimKey {
            key: aim,
            pressed: false,
        }]);
    }

    /// The candidate half of one aligned paint frame, then the full
    /// comparison. The reference half differs per edge, so the callers above
    /// drive it and share this tail.
    fn advance_candidate(&mut self, commands: Vec<InputCommand>) {
        self.now += u64::from(RECOVERED_PAINT_FRAME_MILLIS);
        self.frame += 1;
        let events = self.candidate.advance(self.now, commands).unwrap();
        self.events.extend(events.game);
        self.compare_audio(&format!("frame {}", self.frame), &events.host);
        self.compare(&format!("frame {}", self.frame));
    }

    /// One lockstep frame without the state comparison, for the single frame
    /// where the reference leaves the comparable gameplay window (a timed
    /// DEATH or ENDING expiry returns it to the menu while the candidate
    /// reports its terminal event).
    pub fn step_unchecked(&mut self, delta_millis: u64) {
        self.reference.advance_clock(delta_millis as i64);
        self.reference.frame();
        self.now += delta_millis;
        self.frame += 1;
        let events = self.candidate.advance(self.now, Vec::new()).unwrap();
        self.events.extend(events.game);
        // The reference leaves the comparable gameplay window on this frame
        // (its menu return can restart menu music); skip the audio delta
        // with the state comparison.
        self.audio.cursor = self.reference.audio_events().len();
        self.audio.vibration_cursor = self.reference.vibration_requests().len();
    }

    pub fn reference_trace(&self) -> Trace {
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
            snap_started_at_millis: world.aim_snap_started_at_millis,
            location: world.current_location_id,
            selected: world.selected_map_location_id,
            map_available: fields.map_available,
            travel_active: runtime.hud.timing.map_travel_active,
            radiation: world.radiation_damage_active,
            unlocked: world.location_unlocked.clone(),
            closed: world.location_closed.clone(),
            repeatable: world.location_repeatable.clone(),
            phases,
            bullet_defense: i32::from(fields.bullet_defense_percent),
            radiation_defense: i32::from(fields.radiation_defense_percent),
            anomaly_defense: i32::from(fields.anomaly_defense_percent),
            accuracy: i32::from(fields.weapon_accuracy_percent),
            max_carry: i32::from(fields.maximum_carry_weight_tenths),
            carried_weight: i32::from(fields.current_carry_weight_tenths),
            equipped: fields.equipped_item_ids_by_slot.clone(),
            upgrades: fields
                .attribute_upgrade_counts
                .iter()
                .map(|count| i32::from(*count))
                .collect(),
            radio: fields.radio_available,
            anti_radiation: fields.anti_radiation_protection_active,
        }
    }

    pub fn candidate_trace(&self) -> (Trace, f32, f32) {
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
            weapon_slot: i8::from(gameplay.player.current_weapon_slot),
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
            snap_started_at_millis: gameplay.aim.snap_started_at_millis,
            location: gameplay.current_location,
            selected: gameplay.selected_location,
            map_available: campaign.flags.contains("map-available"),
            travel_active: gameplay.travel.active,
            radiation: gameplay.radiation_damage_active,
            unlocked: location_table(&campaign.unlocked_locations),
            closed: location_table(&campaign.closed_locations),
            repeatable: location_table(&campaign.repeatable_locations),
            phases,
            bullet_defense: gameplay.player.bullet_defense_percent,
            radiation_defense: gameplay.player.radiation_defense_percent,
            anomaly_defense: gameplay.player.anomaly_defense_percent,
            accuracy: gameplay.player.weapon_accuracy_percent,
            max_carry: gameplay.player.maximum_carry_weight_tenths,
            carried_weight: stalker_engine::carried_weight_tenths(campaign),
            equipped: gameplay
                .player
                .equipped_item_instance_ids_by_slot
                .iter()
                .map(|equipped| {
                    equipped
                        .and_then(|id| campaign.inventory.iter().find(|item| item.id == id))
                        .map(|item| item.item_type.0)
                        .unwrap_or(-1)
                })
                .collect(),
            upgrades: gameplay.player.attribute_upgrade_counts.to_vec(),
            radio: campaign.flags.contains("radio-available"),
            anti_radiation: gameplay.player.anti_radiation_active,
        };
        (trace, gameplay.aim.yaw_degrees, gameplay.aim.pitch_degrees)
    }

    pub fn compare(&self, at: &str) {
        let reference = self.reference_trace();
        let (candidate, yaw, pitch) = self.candidate_trace();
        assert_eq!(reference, candidate, "{at}: state traces diverged");
        let world = self.reference.world();
        assert!(
            (world.aim_yaw_degrees - yaw).abs() <= AIM_TOLERANCE_DEGREES,
            "{at}: aim yaw diverged: reference {} candidate {yaw} \
             (mode {} section {} connection {} snap {} active {} \
             ref enemy yaws {:?} cand enemy yaws {:?} \
             ref snap start {} cand snap start {} \
             ref snap at {} cand snap at {} sim {})",
            world.aim_yaw_degrees,
            candidate.mode,
            candidate.section,
            candidate.connection,
            candidate.snap,
            candidate.active,
            &world.enemy_yaw_degrees[..4.min(world.enemy_yaw_degrees.len())],
            &self.candidate.gameplay().unwrap().enemies.yaw_degrees
                [..4.min(self.candidate.gameplay().unwrap().enemies.yaw_degrees.len())],
            world.aim_snap_start_yaw_degrees,
            self.candidate
                .gameplay()
                .unwrap()
                .aim
                .snap_start_yaw_degrees,
            world.aim_snap_started_at_millis,
            self.candidate
                .gameplay()
                .unwrap()
                .aim
                .snap_started_at_millis,
            world.simulation_time_millis,
        );
        assert!(
            (world.aim_pitch_degrees - pitch).abs() <= AIM_TOLERANCE_DEGREES,
            "{at}: aim pitch diverged: reference {} candidate {pitch} \
             (mode {} section {} connection {} snap {})",
            world.aim_pitch_degrees,
            candidate.mode,
            candidate.section,
            candidate.connection,
            candidate.snap,
        );
    }

    /// Item counts from both sides: the reference's live inventory and quest
    /// slots against the candidate's campaign-owned counts.
    pub fn compare_items(&self, at: &str) {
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
        // The candidate's one owner is the pair of ordered lists, so its
        // counts are a scan of exactly what the reference's two arrays hold.
        let campaign = self.candidate.campaign();
        let mut candidate = BTreeMap::<i16, u32>::new();
        for item in &campaign.inventory {
            *candidate.entry(item.item_type.0).or_default() += 1;
        }
        for raw in &campaign.quest_items {
            *candidate.entry(raw.0).or_default() += 1;
        }
        assert_eq!(reference, candidate, "{at}: item counts diverged");
        // Counts alone would let a compaction defect hide, so the carried
        // slots are compared in order too, here and after every exchange.
        let reference_order =
            &state.fields.inventory_item_ids[..state.fields.inventory_item_count as usize];
        let candidate_order: Vec<_> = campaign
            .inventory
            .iter()
            .map(|item| item.item_type.0)
            .collect();
        assert_eq!(
            reference_order, &candidate_order,
            "{at}: carried slot order diverged"
        );
        assert_eq!(
            state
                .fields
                .quest_item_ids
                .iter()
                .copied()
                .filter(|id| *id > 0)
                .collect::<Vec<_>>(),
            campaign
                .quest_items
                .iter()
                .map(|id| id.0)
                .collect::<Vec<_>>(),
            "{at}: quest tail diverged"
        );
    }

    /// The pause menu's journal: `rebuildAvailableMapLocations` on the live
    /// reference statics against the candidate's derived journal rows.
    pub fn compare_journal(&mut self, at: &str) {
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
            stalker_engine::available_map_journal(self.candidate.campaign(), location, false);
        assert_eq!(reference_rows, candidate_rows, "{at}: journal diverged");
    }

    /// Grants one item on both sides through the recovered `addInventoryItem`
    /// path, then compares.
    pub fn give(&mut self, raw: i16) {
        {
            let (state, world, hud) = self.reference.interaction_parts();
            reference_inventory::add_inventory_item(state, hud, world, raw).unwrap();
        }
        self.candidate
            .give_item(stalker_engine::items::ItemId(raw))
            .unwrap();
        self.compare("give");
        self.compare_items("give");
    }

    /// Activates one item on both sides through the recovered
    /// `activateInventoryItem` path, then compares.
    pub fn activate(&mut self, raw: i16) {
        {
            let (state, world, hud) = self.reference.interaction_parts();
            let mut effects = Vec::new();
            reference_inventory::activate_inventory_item(state, hud, world, &mut effects, raw)
                .unwrap();
        }
        self.candidate
            .use_item(stalker_engine::items::ItemId(raw))
            .unwrap();
        self.compare("activate");
        self.compare_items("activate");
    }

    /// The equipment screen's toggle, driven the way the live chrome drives
    /// it: the candidate names the carried slot its cursor is on, and the
    /// reference is handed the ID that slot holds — which is all
    /// `EquipmentScreen.keyPressed` can hand `activateInventoryItem`.
    ///
    /// This is the path [`oracle_config`] exists for. With the modernization
    /// cleared the two sides must agree element for element, including the
    /// compacted slot order; with it set they cannot, because the reference
    /// has no way to spend a chosen slot.
    pub fn activate_slot(&mut self, slot: usize) {
        let raw = self
            .reference
            .runtime()
            .game_state
            .fields
            .inventory_item_ids[slot];
        {
            let (state, world, hud) = self.reference.interaction_parts();
            let mut effects = Vec::new();
            reference_inventory::activate_inventory_item(state, hud, world, &mut effects, raw)
                .unwrap();
        }
        self.candidate.use_item_in_slot(slot).unwrap();
        self.compare("activate slot");
        self.compare_items("activate slot");
    }

    /// Places both sides at an authored section arrival viewpoint through the
    /// production `finishSublevelConnection` tail, then runs the compared
    /// FINALIZE frame that performs the real section load on both sides.
    pub fn enter_section_diagnostic(&mut self, section: i8, viewpoint: i8) {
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
    pub fn steer_yaw_to(&mut self, target_yaw: f32, margin: f32) {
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

    pub fn steer_pitch_to(&mut self, target_pitch: f32, margin: f32) {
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

    pub fn fire(&mut self) {
        self.step(&[HostKey::Enter], vec![InputCommand::Fire], 100);
    }

    /// The right soft key: the map arm in PLAYING, the confirm arm on the
    /// map screen.
    pub fn press_map_key(&mut self) {
        self.step(&[HostKey::Escape], vec![InputCommand::OpenMap], 100);
    }

    /// Left on the map screen: the next available location.
    pub fn press_map_next(&mut self) {
        self.step(&[HostKey::Left], vec![InputCommand::MapNext], 100);
    }

    /// Right on the map screen: the previous available location.
    pub fn press_map_previous(&mut self) {
        self.step(&[HostKey::Right], vec![InputCommand::MapPrevious], 100);
    }

    /// One advancing dialogue press on both sides.
    pub fn press_dialogue(&mut self) {
        self.step(
            &[HostKey::Enter],
            vec![InputCommand::DialogueChoice { index: 0 }],
            100,
        );
    }

    /// UP on an exchange screen: switch the active panel.
    pub fn press_shop_switch(&mut self) {
        self.step(&[HostKey::Up], vec![InputCommand::ShopSwitchPanel], 100);
        self.compare_shop("switch panel");
    }

    /// LEFT on an exchange screen: the previous item of the active carousel.
    pub fn press_shop_previous(&mut self) {
        self.step(&[HostKey::Left], vec![InputCommand::ShopPrevious], 100);
        self.compare_shop("previous item");
    }

    /// RIGHT on an exchange screen: the next item of the active carousel.
    pub fn press_shop_next(&mut self) {
        self.step(&[HostKey::Right], vec![InputCommand::ShopNext], 100);
        self.compare_shop("next item");
    }

    /// FIRE on an exchange screen: buy, sell, take, or give.
    pub fn press_shop_confirm(&mut self) {
        self.step(&[HostKey::Enter], vec![InputCommand::ShopConfirm], 100);
        self.compare_items("shop confirm");
        self.compare_shop("shop confirm");
    }

    /// The right soft key on an exchange screen: leave it.
    pub fn press_shop_close(&mut self) {
        self.step(&[HostKey::Escape], vec![InputCommand::ShopClose], 100);
        self.compare_shop("shop close");
    }

    /// Compares the live exchange-screen state: which screen is up, the
    /// counterparty list, the active panel, and both carousel selections.
    pub fn compare_shop(&self, at: &str) {
        let candidate_shop = self
            .candidate
            .gameplay()
            .expect("a loaded level")
            .shop
            .clone();
        let on_controller = self.reference.active_screen() == Some(ScreenRef::InventoryController);
        assert_eq!(
            on_controller,
            candidate_shop.is_some(),
            "{at}: screen presence diverged"
        );
        let Some(shop) = candidate_shop else {
            return;
        };
        let runtime = self.reference.runtime();
        let fields = &runtime.game_state.fields;
        let reference_items = match shop.screen {
            stalker_engine::ShopScreen::Trade => fields
                .merchant_item_ids
                .as_ref()
                .expect("the trade screen has stock"),
            stalker_engine::ShopScreen::Transfer => fields
                .pickup_item_ids
                .as_ref()
                .expect("the transfer screen has a pickup list"),
        };
        let candidate_items: Vec<i16> = shop.counterparty_items.iter().map(|item| item.0).collect();
        assert_eq!(
            reference_items, &candidate_items,
            "{at}: counterparty items diverged"
        );
        let screen = match shop.screen {
            stalker_engine::ShopScreen::Trade => &runtime.inventory.trade,
            stalker_engine::ShopScreen::Transfer => &runtime.inventory.item_transfer,
        };
        let reference_player_panel = matches!(
            screen.active_panel,
            stalker_game_xlat::inventory_screens::ActivePanel::PlayerCarousel
        );
        assert_eq!(
            reference_player_panel, shop.player_panel_active,
            "{at}: active panel diverged"
        );
        assert_eq!(
            runtime.inventory.carousel.player_selected_index, shop.player_selected,
            "{at}: player selection diverged"
        );
        assert_eq!(
            runtime.inventory.carousel.counterparty_selected_index, shop.counterparty_selected,
            "{at}: counterparty selection diverged"
        );
        // The carried slot order is what the player carousel indexes; it
        // must match the reference's live slot table exactly.
        let order: Vec<_> = self
            .candidate
            .campaign()
            .inventory
            .iter()
            .map(|item| item.item_type.0)
            .collect();
        let reference_order = &fields.inventory_item_ids[..fields.inventory_item_count as usize];
        assert_eq!(reference_order, &order, "{at}: slot order diverged");
    }

    /// Fights until no visible undefeated enemy remains in the current
    /// section and the death animation has released, comparing every frame.
    ///
    /// The aim is steered deep into the active enemy's window rather than
    /// resting near its edge: the reference computes window bounds through
    /// the recovered sine-table interpolation, so an aim parked within the
    /// table's quantization sliver of a window boundary would classify
    /// differently on the two sides.
    pub fn clear_visible_enemies(&mut self) {
        self.clear_visible_enemies_keeping_health(0);
    }

    /// [`Self::clear_visible_enemies`] with first-aid discipline: whenever
    /// health drops below `threshold` and a kit is carried, the live 3-key
    /// heal is pressed between shots. A zero threshold never heals.
    pub fn clear_visible_enemies_keeping_health(&mut self, threshold: i32) {
        for _ in 0..4_000 {
            let (trace, yaw, pitch) = self.candidate_trace();
            if trace.visible_undefeated == 0 && trace.dying == -1 {
                return;
            }
            if trace.health < threshold {
                let state = &self.reference.runtime().game_state;
                if stalker_game_xlat::inventory::has_inventory_item_short(state, 101)
                    || stalker_game_xlat::inventory::has_inventory_item_short(state, 102)
                {
                    self.step(&[HostKey::Digit(3)], vec![InputCommand::UseFirstAid], 100);
                    continue;
                }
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
                    let delta = if target_yaw > yaw { 2.0 } else { -2.0 };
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
                    let delta = if target_pitch > pitch { 2.0 } else { -2.0 };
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
    ///
    /// The recovered connection test is strict on pitch — the aim must rest
    /// inside `[minPitch, maxPitch]` with no margin, and a far door's window
    /// can be under a degree tall — so the pitch is stepped on the recovered
    /// two-degree lattice until it lands inside the window itself.
    pub fn fire_at_connection(&mut self, index: usize) {
        let (target_yaw, min_pitch, max_pitch) = {
            let gameplay = self.candidate.gameplay().unwrap();
            (
                gameplay.connections.yaw_degrees[index],
                gameplay.connections.min_pitch_degrees[index],
                gameplay.connections.max_pitch_degrees[index],
            )
        };
        self.steer_yaw_to(target_yaw, 4.0);
        let target_pitch = (min_pitch + max_pitch) / 2.0;
        for _ in 0..128 {
            let (trace, _, pitch) = self.candidate_trace();
            if (min_pitch..=max_pitch).contains(&pitch) || trace.snap {
                break;
            }
            let (key, delta) = if target_pitch > pitch {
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
        self.fire();
    }

    /// Steers onto an interactive's aim window and presses FIRE.
    pub fn fire_at_interactive(&mut self, index: usize) {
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
    pub fn interactive_with_code(&self, code: i16) -> usize {
        let gameplay = self.candidate.gameplay().unwrap();
        gameplay.interactive_trigger_codes[gameplay.current_section]
            .iter()
            .position(|candidate| *candidate == stalker_engine::items::TriggerCode(code))
            .unwrap_or_else(|| panic!("no interactive carries code {code}"))
    }

    /// Steps compared frames until the transition finishes back into play.
    pub fn wait_for_playing(&mut self) {
        for _ in 0..256 {
            if self.candidate_trace().0.mode == "playing" {
                return;
            }
            self.idle(1, 100);
        }
        panic!("the world never returned to PLAYING");
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Trace {
    pub mode: &'static str,
    pub simulation_time_millis: i64,
    pub random_state: u64,
    pub health: i32,
    pub maximum_health: i32,
    pub ammo: [i32; 4],
    pub weapon_slot: i8,
    pub money: i32,
    pub experience: i32,
    pub player_level: i32,
    pub section: i32,
    pub connection: i32,
    pub active: i8,
    pub dying: i8,
    pub aimed: i8,
    pub hostile: bool,
    pub latch: bool,
    pub damage_window: bool,
    pub defeated: Vec<bool>,
    pub defeated_count: i8,
    pub visible_undefeated: i32,
    pub cleared: bool,
    pub snap: bool,
    pub snap_started_at_millis: i32,
    pub location: i32,
    pub selected: i32,
    pub map_available: bool,
    pub travel_active: bool,
    pub radiation: bool,
    pub unlocked: Vec<bool>,
    pub closed: Vec<bool>,
    pub repeatable: Vec<bool>,
    pub phases: Vec<(&'static str, i32)>,
    pub bullet_defense: i32,
    pub radiation_defense: i32,
    pub anomaly_defense: i32,
    pub accuracy: i32,
    pub max_carry: i32,
    pub carried_weight: i32,
    pub equipped: Vec<i16>,
    pub upgrades: Vec<i32>,
    pub radio: bool,
    pub anti_radiation: bool,
}

pub fn mode_label_reference(mode: WorldMode) -> &'static str {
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
        WorldMode::OpeningNarrative => "opening-narrative",
        _ => "other",
    }
}

pub fn mode_label_candidate(mode: CandidateMode) -> &'static str {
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
        CandidateMode::OpeningNarrative => "opening-narrative",
    }
}

/// Walks both sides from the boot section into the section holding the
/// slice's enemies (the first tier-0 bandit room reachable from spawn),
/// comparing every frame of the transition.
pub fn travel_to_enemy_section(pair: &mut Pair) -> usize {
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

/// Rides both sides through an in-flight map journey until the world is
/// playing again.
pub fn ride_to_arrival(pair: &mut Pair) {
    for _ in 0..900 {
        if pair.candidate_trace().0.mode == "playing" {
            return;
        }
        pair.idle(1, 100);
    }
    panic!("the journey never arrived");
}

#[cfg(test)]
mod tests {
    /// The engine duplicates the recovered sine tables because production
    /// crates must not link the transliteration; this pins the two copies
    /// together bit for bit so they can never drift apart.
    #[test]
    fn the_engine_sine_tables_match_the_transliteration() {
        assert_eq!(
            stalker_engine::trig::SINE_VALUES,
            stalker_game_xlat::platform_util::SINE_VALUES,
        );
        assert_eq!(
            stalker_engine::trig::SINE_ANGLES_DEGREES,
            stalker_game_xlat::platform_util::SINE_ANGLES_DEGREES,
        );
    }
}
