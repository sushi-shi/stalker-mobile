//! Faithful N70 gameplay simulation for a loaded level world.
//!
//! Every rule in this module is derived from the reviewed named Java source
//! (`GameState.java`, `World.java`) with the strict transliteration as the
//! executable reference; the differential gameplay oracle in
//! `transliteration/tools/stalker-gameplay-oracle` compares live traces
//! against the transliterated game frame by frame.
//!
//! Scope notes:
//! - Aim-window geometry uses closed-form `acos`/`atan2` equivalents of the
//!   recovered sine-table trigonometry (the same reviewed equivalence
//!   `stalker-scene::viewpoint_camera_pose` already uses). Integer and RNG
//!   arithmetic is exact; angle values may differ from the original by the
//!   sine table's quantization step, which the oracle compares under a
//!   tolerance while all discrete state must match exactly.
//! - Scene-graph side effects (animation frames, muzzle-flash sprite, target
//!   marker) are presentation and are not simulated here; their *state*
//!   consequences (damage windows, stance releases, death releases) are.

use crate::items::{
    enemy_attack, enemy_weapon_type, first_aid_heal, item_id, item_name, item_raw_id,
    item_weight_tenths, kill_experience, magazine_rule, money_pickup_value, rifle_magazine,
    trigger_code, weapon_fire_accuracy, weapon_slot,
};
use crate::random::JavaRandom;
use crate::{DialogueContext, GameEvent, HostCommand};
use serde::{Deserialize, Serialize};
use stalker_content::ItemId;
use stalker_scene::{LevelMap, LevelMapSection};
use std::collections::BTreeMap;

/// `World.enemyMovementCycleMillis` outside the ending cutscene.
pub const ENEMY_MOVEMENT_CYCLE_MILLIS: i32 = 2000;
/// `GameState.weaponSwitchDurationMillis` / `weaponReloadDurationMillis`.
pub const WEAPON_TRANSITION_DURATION_MILLIS: i32 = 1000;
/// `setTimedWorldMode(DEATH, 3000)`.
pub const DEATH_MODE_MILLIS: i32 = 3000;
/// `angleBetween2dRays`'s zero-length-ray sentinel.
pub const DEGENERATE_ANGLE: f32 = -500.0;
/// `World.MAX_SECTIONS`: the fixed width of the per-location cleared table.
pub const MAX_SECTIONS: usize = 15;
/// `setTimedWorldMode(ENDING, 5000)` after Ghost's final line.
pub const ENDING_MODE_MILLIS: i32 = 5000;

/// The world modes the gameplay world models (`WorldMode`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlayMode {
    /// `LOAD_REQUESTED` (-2): a location load was asked for; the next frame
    /// routes it to `LoadLocation`.
    LoadRequested,
    /// `LOAD_LOCATION` (0): this frame performs the location load.
    LoadLocation,
    Playing,
    SublevelConnection,
    FinalizeSublevelConnection,
    Death,
    /// `WORLD_MAP` (5): the map-travel screen. `updateAndRenderFrame` skips
    /// `World.updateWorld` entirely while it is up, so the simulation clock
    /// freezes; the marker animation runs on the wall clock.
    WorldMap,
    Dialogue,
    /// `ENDING` (11): the timed final screen after Ghost's last line.
    Ending,
}

/// Player combat statics from `GameState` that neither the dialogue context
/// nor the ECS owns. Money, experience, player level, flags, and item counts
/// live in the shared campaign context; this struct owns the rest.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerCombat {
    pub current_health: i32,
    pub maximum_health: i32,
    pub weapon_ammo_by_slot: [i32; weapon_slot::COUNT],
    pub current_weapon_slot: i8,
    pub previous_weapon_slot: i8,
    pub weapon_accuracy_percent: i32,
    pub bullet_defense_percent: i32,
    pub anomaly_defense_percent: i32,
    pub radiation_defense_percent: i32,
    pub maximum_carry_weight_tenths: i32,
    pub attribute_upgrade_counts: [i32; 3],
    pub equipped_item_ids_by_slot: [i16; 7],
    pub anti_radiation_active: bool,
    pub anti_radiation_remaining_millis: i32,
    pub switch_animation_active: bool,
    pub switch_started_at_millis: i32,
    pub reload_animation_active: bool,
    pub reload_started_at_millis: i32,
    pub transition_sound_played: bool,
    pub zoom_active: bool,
    /// `damageAppliedForCurrentEnemyAction`.
    pub damage_latch: bool,
    /// `hostileTargetInCrosshair` — refreshed by the update tail, read by the
    /// *next* frame's fire handling, exactly as in the original frame order.
    pub hostile_target_in_crosshair: bool,
}

impl PlayerCombat {
    /// `resetForNewGame()`'s player half.
    fn new_game() -> Self {
        Self {
            current_health: 100,
            maximum_health: 100,
            weapon_ammo_by_slot: [12, 0, 0, 0],
            current_weapon_slot: 0,
            previous_weapon_slot: 0,
            weapon_accuracy_percent: 50,
            bullet_defense_percent: 0,
            anomaly_defense_percent: 0,
            radiation_defense_percent: 0,
            maximum_carry_weight_tenths: 350,
            attribute_upgrade_counts: [0; 3],
            equipped_item_ids_by_slot: [-1; 7],
            anti_radiation_active: false,
            anti_radiation_remaining_millis: 20_000,
            switch_animation_active: false,
            switch_started_at_millis: 0,
            reload_animation_active: false,
            reload_started_at_millis: 0,
            transition_sound_played: false,
            zoom_active: false,
            damage_latch: false,
            hostile_target_in_crosshair: false,
        }
    }
}

/// Free-aim state (`World.aimYawDegrees` and friends).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AimState {
    pub yaw_degrees: f32,
    pub pitch_degrees: f32,
    pub snap_active: bool,
    pub snap_started_at_millis: i32,
    pub snap_start_yaw_degrees: f32,
    pub snap_start_pitch_degrees: f32,
    pub uses_low_target: bool,
}

impl Default for AimState {
    fn default() -> Self {
        Self {
            yaw_degrees: 0.0,
            pitch_degrees: 0.0,
            snap_active: false,
            snap_started_at_millis: -1,
            snap_start_yaw_degrees: 0.0,
            snap_start_pitch_degrees: 0.0,
            uses_low_target: false,
        }
    }
}

/// Per-section enemy runtime (`World`'s enemy statics for the loaded room).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EncounterState {
    pub count: usize,
    pub active: i8,
    pub dying: i8,
    /// `aimedEnemyIndex`, including Java's exact -100 refusal sentinel.
    pub aimed: i8,
    pub defeated_count: i8,
    pub visible_undefeated: i32,
    pub single_remaining: bool,
    pub visible: Vec<bool>,
    pub inside_aim: Vec<bool>,
    pub direction: Vec<i8>,
    pub cycle_ends_at_millis: Vec<i32>,
    pub death_ends_at_millis: Vec<i32>,
    pub yaw_degrees: Vec<f32>,
    pub min_pitch_degrees: Vec<f32>,
    pub max_pitch_degrees: Vec<f32>,
    pub current_positions: Vec<[f32; 3]>,
    pub motion_start_positions: Vec<[f32; 3]>,
    pub damage_window_active: bool,
    pub movement_cycle_millis: i32,
    pub weapon_types: Vec<i8>,
    pub variants: Vec<i8>,
}

impl EncounterState {
    fn empty() -> Self {
        Self {
            count: 0,
            active: -1,
            dying: -1,
            aimed: -100,
            defeated_count: 0,
            visible_undefeated: 0,
            single_remaining: false,
            visible: Vec::new(),
            inside_aim: Vec::new(),
            direction: Vec::new(),
            cycle_ends_at_millis: Vec::new(),
            death_ends_at_millis: Vec::new(),
            yaw_degrees: Vec::new(),
            min_pitch_degrees: Vec::new(),
            max_pitch_degrees: Vec::new(),
            current_positions: Vec::new(),
            motion_start_positions: Vec::new(),
            damage_window_active: false,
            movement_cycle_millis: ENEMY_MOVEMENT_CYCLE_MILLIS,
            weapon_types: Vec::new(),
            variants: Vec::new(),
        }
    }
}

/// Connection (viewpoint) aim windows for the loaded section.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ConnectionState {
    pub yaw_degrees: Vec<f32>,
    pub min_pitch_degrees: Vec<f32>,
    pub max_pitch_degrees: Vec<f32>,
    pub inside_aim: Vec<bool>,
    pub needs_no_item: Vec<bool>,
    pub nearby_connection: i8,
}

/// Interactive-entity aim windows for the loaded section.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct InteractiveState {
    pub yaw_degrees: Vec<f32>,
    pub min_pitch_degrees: Vec<f32>,
    pub max_pitch_degrees: Vec<f32>,
    pub inside_aim: Vec<bool>,
    pub nearby_trigger: i8,
}

/// An in-flight section transition (`SUBLEVEL_CONNECTION` bookkeeping).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TransitionState {
    pub next_section: i8,
    pub source_viewpoint: i8,
    pub start_viewpoint: i8,
    pub first_leg_duration_millis: i32,
    pub second_leg_duration_millis: i32,
    pub started_at_millis: i32,
}

impl Default for TransitionState {
    fn default() -> Self {
        Self {
            next_section: -1,
            source_viewpoint: -1,
            start_viewpoint: -1,
            first_leg_duration_millis: 0,
            second_leg_duration_millis: 0,
            started_at_millis: 0,
        }
    }
}

/// The map-travel marker animation (`Hud.mapTravel*`). It runs on the host
/// wall clock, exactly as the original's `startMapTravelAnimation` reads
/// `System.currentTimeMillis()` rather than the frozen simulation clock.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct TravelState {
    pub active: bool,
    pub started_at_millis: i64,
    pub start_location: i8,
    /// `Hud.mapTravelCompletePending`: the marker reached the destination on
    /// the previous paint; the next `GameState.update` saves and loads.
    pub complete_pending: bool,
}

/// The ending-cutscene clock state (`World.endingCutscene*`). The camera and
/// player tableau are presentation; the phase boundaries and the Ghost
/// dialogue they open are campaign state.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct EndingState {
    pub cutscene_started_at_millis: i32,
    pub second_phase: bool,
    pub second_phase_started_at_millis: i32,
}

/// The complete faithful gameplay state for one loaded level.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GameplayState {
    pub mode: PlayMode,
    pub timed_mode_deadline_millis: i32,
    pub simulation_time_millis: i64,
    /// `World.lastWallClockMillis`: updated only when `updateClocks` runs, so
    /// time skipped by the load modes' early return is recovered (up to the
    /// 250 ms clamp) on the next simulated frame.
    pub last_wall_clock_millis: i64,
    pub frame_delta_millis: i32,
    pub current_section: usize,
    pub current_connection: i8,
    /// Camera position in world coordinates. Zero until the first
    /// `configureCameraAndAimBounds`, exactly as the Java statics start.
    pub camera_position: [f32; 3],
    pub base_camera_yaw_degrees: i32,
    pub player: PlayerCombat,
    pub aim: AimState,
    pub enemies: EncounterState,
    pub connections: ConnectionState,
    pub interactives: InteractiveState,
    pub transition: TransitionState,
    /// Mutable dialogue-trigger codes per section; consumed codes become 0,
    /// exactly as `setDialogueTriggerCode` writes into the level table.
    pub interactive_trigger_codes: Vec<Vec<i16>>,
    /// Section-clear reward items per section; awarded rewards become 0.
    pub clear_reward_items: Vec<Vec<i16>>,
    /// `World.sublevelClearedByLocation[17][15]`: cleared flags persist per
    /// location across travel even though `enemyDefeatedBySublevel` resets
    /// on every location load — the preserved respawn quirk.
    pub cleared_by_location: Vec<Vec<bool>>,
    pub defeated: Vec<Vec<bool>>,
    pub last_radiation_tick_millis: i32,
    pub radiation_damage_active: bool,
    /// `World.currentLocationId`, moved at travel-confirm time — before the
    /// destination level is loaded, exactly as `handleMapTravelInput` does.
    pub current_location: i32,
    /// `World.selectedMapLocationId`.
    pub selected_location: i32,
    /// The mode the map screen returns to when confirming on the location
    /// the player is standing on (`World.previousWorldMode`).
    pub map_return_mode: PlayMode,
    /// `World.mapTravelOriginSublevelId`.
    pub map_travel_origin_section: i8,
    pub travel: TravelState,
    pub ending: EndingState,
    /// The interactive index that opened the live conversation
    /// (`GameState.dialogueEntityIndex`), for `clearDialogueEntityTrigger`.
    pub active_dialogue_interactive: Option<i8>,
}

/// Commands the faithful input stage consumes in one frame.
#[derive(Debug, Clone, Default)]
pub struct FrameInput {
    pub fire: bool,
    pub aim_yaw_delta: f32,
    pub aim_pitch_delta: f32,
    pub reload: bool,
    pub use_first_aid: bool,
    pub dialogue_choice: Option<usize>,
    /// The right soft key's map arm (`EnterMapTravelScreen`); on the map
    /// screen the same key confirms.
    pub open_map: bool,
    /// Left/up on the map screen: the next available location.
    pub map_next: bool,
    /// Right/down on the map screen: the previous available location.
    pub map_previous: bool,
}

/// Host-visible effects the frame pushed.
#[derive(Debug, Default)]
pub struct FrameEffects {
    pub game: Vec<GameEvent>,
    pub host: Vec<HostCommand>,
    /// A speaker-range dialogue trigger fired; the session must start the
    /// bound conversation and enter `Dialogue` mode.
    pub begin_dialogue_speaker: Option<i16>,
    /// `advanceWorldMode`'s `LOAD_LOCATION` arm asked for this location's
    /// level; the session performs the shared `LevelWorld::build` and calls
    /// [`GameplayState::relocate`] in the same frame.
    pub load_location: Option<i32>,
    /// Leaving the map screen onto the world clears `simulationPaused`.
    pub unpause: bool,
}

impl FrameEffects {
    fn sound(&mut self, asset: &str) {
        self.host.push(HostCommand::PlayAudio {
            asset: asset.to_owned(),
            volume: 1.0,
        });
    }
}

fn typed_item(raw: i16) -> ItemId {
    ItemId::new(item_name(raw)).expect("recovered item names are stable IDs")
}

/// Count-based `hasInventoryItem`.
fn has_item(context: &DialogueContext, raw: i16) -> bool {
    context
        .inventory
        .get(&typed_item(raw))
        .copied()
        .unwrap_or(0)
        > 0
}

/// The carry weight derived from the one inventory owner. Quest and money
/// rows weigh zero in the recovered table, so the sum matches the original's
/// incrementally-maintained `currentCarryWeightTenths`.
pub fn carried_weight_tenths(context: &DialogueContext) -> i32 {
    context
        .inventory
        .iter()
        .map(|(id, count)| {
            item_raw_id(id.as_str())
                .map(|raw| item_weight_tenths(raw) * *count as i32)
                .unwrap_or(0)
        })
        .sum()
}

fn add_item_count(context: &mut DialogueContext, raw: i16) {
    *context.inventory.entry(typed_item(raw)).or_default() += 1;
}

fn remove_item_count(context: &mut DialogueContext, raw: i16) {
    let id = typed_item(raw);
    if let Some(count) = context.inventory.get_mut(&id) {
        if *count <= 1 {
            context.inventory.remove(&id);
        } else {
            *count -= 1;
        }
    }
}

fn attribute(context: &DialogueContext, key: &str) -> i32 {
    context.attributes.get(key).copied().unwrap_or(0)
}

fn set_attribute(context: &mut DialogueContext, key: &str, value: i32) {
    context.attributes.insert(key.to_owned(), value);
}

/// `isMapLocationAvailable(int)` over the campaign-owned location tables.
///
/// The current location is always available, whatever the three tables say:
/// the trailing `|| currentLocationId == locationId` overrides a closed
/// entry.
pub fn is_map_location_available(
    context: &DialogueContext,
    current_location: i32,
    location: i32,
) -> bool {
    let name = crate::locations::location_name(location);
    (!context.closed_locations.contains(&name)
        && (context.repeatable_locations.contains(&name)
            || context.unlocked_locations.contains(&name)))
        || current_location == location
}

/// `hasAlternativeMapLocation()` — is there anywhere else to go? Starts at 1,
/// so being at location 0 with nothing unlocked answers no and the selection
/// keys do nothing at all.
pub fn has_alternative_map_location(context: &DialogueContext, current_location: i32) -> bool {
    (1..crate::locations::LOCATION_COUNT as i32).any(|location| {
        location != current_location
            && is_map_location_available(context, current_location, location)
    })
}

/// `rebuildAvailableMapLocations()` as a derived query: the journal rows of
/// `(mission text ID, location)` pairs, in scan order. Starts at location 1,
/// so the crash site never appears, and a location absent from the mission
/// order is skipped because its text index is -1.
pub fn available_map_journal(context: &DialogueContext, current_location: i32) -> Vec<(i32, i8)> {
    let mut rows = Vec::new();
    for location in 1..crate::locations::LOCATION_COUNT as i32 {
        if is_map_location_available(context, current_location, location) {
            let order_index = crate::locations::map_location_text_index(location);
            if order_index != -1 {
                rows.push((
                    order_index + crate::locations::MISSION_TEXT_BASE,
                    location as i8,
                ));
            }
        }
    }
    rows
}

impl GameplayState {
    /// `resetForNewGame` + `loadLocation`'s level-scoped state, then the
    /// first `loadSublevelRuntime` for the initial section and viewpoint.
    pub fn new_game(
        map: &LevelMap,
        location: i32,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        initial_phases: &BTreeMap<String, i32>,
        effects: &mut FrameEffects,
    ) -> Self {
        // resetForNewGame: clear the campaign-owned player values.
        context.inventory.clear();
        context.money = 0;
        set_attribute(context, "experience", 0);
        set_attribute(context, "player-level", 1);
        context.flags.remove("radio-available");
        context.flags.remove("map-available");
        context.flags.remove("ending-cutscene-active");
        context.flags.remove("gave-first-aid-to-whistler");
        context.flags.remove("chose-to-kill-manikovskiy");
        context.ending_triggered = false;
        context.pending_travel_location = None;
        // World.resetForNewGame's three location tables: everything locked
        // and open, with the first camp (`locationRepeatable[1] = true`) the
        // one place a fresh game can already travel back to.
        context.unlocked_locations.clear();
        context.closed_locations.clear();
        context.repeatable_locations.clear();
        context
            .repeatable_locations
            .insert(crate::locations::location_name(1));
        context.dialogue_phases.clear();
        for (dialogue, phase) in initial_phases {
            if *phase != 0 {
                context.dialogue_phases.insert(
                    stalker_content::DialogueId::new(dialogue.clone())
                        .expect("ledger dialogue IDs are stable"),
                    *phase,
                );
            }
        }

        let mut state = Self {
            mode: PlayMode::Playing,
            timed_mode_deadline_millis: 0,
            simulation_time_millis: 0,
            last_wall_clock_millis: 0,
            frame_delta_millis: 0,
            current_section: map.initial_section_index.unwrap_or(0),
            current_connection: map.initial_viewpoint_index.unwrap_or(0) as i8,
            camera_position: [0.0; 3],
            base_camera_yaw_degrees: 0,
            player: PlayerCombat::new_game(),
            aim: AimState::default(),
            enemies: EncounterState::empty(),
            connections: ConnectionState::default(),
            interactives: InteractiveState::default(),
            transition: TransitionState::default(),
            interactive_trigger_codes: map
                .sections
                .iter()
                .map(|section| {
                    section
                        .instances
                        .iter()
                        .filter(|instance| {
                            instance.kind == stalker_scene::LevelInstanceKind::Interactive
                        })
                        .map(|instance| i16::from(instance.state.unwrap_or(0)))
                        .collect()
                })
                .collect(),
            clear_reward_items: map
                .sections
                .iter()
                .map(|section| {
                    section
                        .indices
                        .iter()
                        .map(|reward| i16::from(*reward))
                        .collect()
                })
                .collect(),
            cleared_by_location: vec![vec![false; MAX_SECTIONS]; crate::locations::LOCATION_COUNT],
            defeated: map
                .sections
                .iter()
                .map(|section| vec![false; section.enemies.len()])
                .collect(),
            last_radiation_tick_millis: 0,
            radiation_damage_active: false,
            current_location: location,
            selected_location: location,
            map_return_mode: PlayMode::Playing,
            map_travel_origin_section: 0,
            travel: TravelState::default(),
            ending: EndingState::default(),
            active_dialogue_interactive: None,
        };

        // resetForNewGame's tail: the pistol lands in slot 0 and is activated,
        // so a fresh game starts with a weapon switch in flight.
        state.add_inventory_item(context, item_id::FORT_12_PISTOL, effects);
        state.activate_inventory_item(context, item_id::FORT_12_PISTOL, effects);

        state.load_sublevel_runtime(map, context, random, effects);
        state
    }

    fn section<'map>(&self, map: &'map LevelMap) -> &'map LevelMapSection {
        &map.sections[self.current_section]
    }

    /// The dual-use link byte: -1 when absent, the raw stored byte otherwise
    /// (`sectionLinkTargetOrRadiationClass`).
    fn radiation_class(&self, map: &LevelMap) -> i32 {
        match &self.section(map).link {
            None => -1,
            Some(link) => link
                .section_index
                .map(|index| index as i32 + 1)
                .unwrap_or(0),
        }
    }

    // ------------------------------------------------------------------
    // Inventory (GameState.addInventoryItem / activateInventoryItem /
    // removeInventoryItem), on the shared campaign-owned item counts.
    // ------------------------------------------------------------------

    /// `addInventoryItem(short)`.
    ///
    /// `effects` is threaded for the auto-activation chain; the slice's item
    /// classes have no host effects of their own yet.
    #[allow(clippy::only_used_in_recursion)]
    pub fn add_inventory_item(
        &mut self,
        context: &mut DialogueContext,
        raw: i16,
        effects: &mut FrameEffects,
    ) {
        if raw == 0 || raw == item_id::UNRESOLVED_106 {
            return;
        }
        if raw == item_id::RADIO {
            context.flags.insert("radio-available".to_owned());
            return;
        }
        if (item_id::QUEST_ITEM_127..=item_id::QUEST_ITEM_129).contains(&raw) {
            // Quest items fill the five-slot tail and are silently dropped
            // when it is full.
            let quest_count: i32 = (item_id::QUEST_ITEM_127..=item_id::QUEST_ITEM_129)
                .map(|id| context.inventory.get(&typed_item(id)).copied().unwrap_or(0) as i32)
                .sum();
            if quest_count < 5 {
                add_item_count(context, raw);
            }
            return;
        }
        if carried_weight_tenths(context) + item_weight_tenths(raw)
            > self.player.maximum_carry_weight_tenths
        {
            return;
        }
        if let Some(magazine) = rifle_magazine(raw) {
            self.add_inventory_item(context, magazine, effects);
            self.activate_inventory_item(context, magazine, effects);
        }
        add_item_count(context, raw);
        let is_money = (item_id::MONEY_100..=item_id::MONEY_75).contains(&raw);
        if is_money || raw == item_id::MAP_UNLOCK {
            self.activate_inventory_item(context, raw, effects);
        }
    }

    /// `removeInventoryItem(short)`: the pistol is refused outright; slot 0
    /// itself is unremovable in the original, which in real play is the same
    /// pistol.
    pub fn remove_inventory_item(&mut self, context: &mut DialogueContext, raw: i16) {
        if raw == item_id::FORT_12_PISTOL {
            return;
        }
        remove_item_count(context, raw);
    }

    /// `assignEquippedItemSlot(short)`.
    fn assign_equipped_item_slot(&mut self, raw: i16) {
        if raw <= item_id::ENFIELD_L85S {
            if matches!(raw, 110..=115) {
                self.player.equipped_item_ids_by_slot[2] = raw;
            } else if raw == item_id::FORT_12_PISTOL {
                self.player.equipped_item_ids_by_slot[1] = raw;
            } else if matches!(raw, 117..=119) {
                self.player.equipped_item_ids_by_slot[0] = raw;
            }
            return;
        }
        if !(item_id::JELLYFISH..=item_id::ARTIFACT_LAST).contains(&raw) {
            return;
        }
        for slot in 3..7 {
            if self.player.equipped_item_ids_by_slot[slot] == -1 {
                self.player.equipped_item_ids_by_slot[slot] = raw;
                return;
            }
        }
    }

    /// `activateInventoryItem(short)` for the slice's item classes. Armors
    /// adjust the three defenses; artifact stat effects are deferred to the
    /// equipment migration and recorded as such.
    #[allow(clippy::only_used_in_recursion)]
    pub fn activate_inventory_item(
        &mut self,
        context: &mut DialogueContext,
        raw: i16,
        effects: &mut FrameEffects,
    ) {
        self.assign_equipped_item_slot(raw);
        match raw {
            item_id::MAP_UNLOCK => {
                // In location 10 the map unlock grants the radio instead.
                context.flags.insert("map-available".to_owned());
                self.remove_inventory_item(context, raw);
            }
            item_id::FIELD_FIRST_AID_KIT | item_id::MILITARY_FIRST_AID_KIT => {
                let heal = first_aid_heal(raw).expect("both kits heal");
                self.player.current_health =
                    (self.player.current_health + heal).min(self.player.maximum_health);
                self.remove_inventory_item(context, raw);
            }
            item_id::ANTI_RADIATION_COMPLEX => {
                self.player.anti_radiation_active = true;
                self.remove_inventory_item(context, raw);
            }
            107..=109 => {
                let (slot, rifle, rounds) = magazine_rule(raw).expect("magazine range");
                if has_item(context, rifle) {
                    self.player.weapon_ammo_by_slot[slot] = rounds;
                    self.remove_inventory_item(context, raw);
                }
            }
            110..=115 => self.apply_armor_stats(raw, 1),
            item_id::FORT_12_PISTOL => self.select_weapon_slot((raw - 116) as i8),
            117..=119 => {
                self.select_weapon_slot((raw - 116) as i8);
                let magazine = rifle_magazine(raw).expect("rifle range");
                if has_item(context, magazine) {
                    self.activate_inventory_item(context, magazine, effects);
                }
            }
            140..=148 => {
                let value = money_pickup_value(raw).expect("money range");
                context.money = context.money.wrapping_add(value);
                self.remove_inventory_item(context, raw);
            }
            _ => {}
        }
        self.clamp_player_stats();
    }

    /// `ArmorStats` rows applied through `adjustArmorProtectionStats`.
    fn apply_armor_stats(&mut self, raw: i16, direction: i32) {
        let (bullet, radiation, anomaly) = match raw {
            110 => (10, 0, 10),
            111 => (15, 0, 0),
            112 => (25, 5, 5),
            113 => (45, 20, 30),
            114 => (30, 15, 20),
            115 => (20, 80, 90),
            _ => return,
        };
        self.player.bullet_defense_percent =
            (self.player.bullet_defense_percent + bullet * direction).max(0);
        self.player.radiation_defense_percent =
            (self.player.radiation_defense_percent + radiation * direction).max(0);
        self.player.anomaly_defense_percent =
            (self.player.anomaly_defense_percent + anomaly * direction).max(0);
    }

    /// `selectWeaponSlot(byte)`.
    fn select_weapon_slot(&mut self, slot: i8) {
        if self.player.reload_animation_active {
            return;
        }
        self.player.switch_animation_active = true;
        self.player.switch_started_at_millis = self.simulation_time_millis as i32;
        self.player.previous_weapon_slot = self.player.current_weapon_slot;
        self.player.current_weapon_slot = slot;
        self.player.transition_sound_played = false;
        if self.player.zoom_active {
            self.player.zoom_active = false;
        }
    }

    /// `clampPlayerStats()`: health clamps down to the maximum, percentages
    /// and the carry limit floor at zero, and nothing else has a bound.
    fn clamp_player_stats(&mut self) {
        self.player.current_health = self.player.current_health.min(self.player.maximum_health);
        self.player.weapon_accuracy_percent = self.player.weapon_accuracy_percent.max(0);
        self.player.maximum_carry_weight_tenths = self.player.maximum_carry_weight_tenths.max(0);
        self.player.bullet_defense_percent = self.player.bullet_defense_percent.max(0);
        self.player.anomaly_defense_percent = self.player.anomaly_defense_percent.max(0);
        self.player.radiation_defense_percent = self.player.radiation_defense_percent.max(0);
    }

    // ------------------------------------------------------------------
    // Combat (GameState.fireWeapon / applyDamage / resolveHostileAttack /
    // recordEnemyDefeat), integer-exact.
    // ------------------------------------------------------------------

    /// `applyDamage(int)`.
    fn apply_damage(&mut self, amount: i32, effects: &mut FrameEffects) {
        self.player.damage_latch = true;
        self.player.current_health -= amount;
        if !self.radiation_damage_active {
            effects.sound("rifle-fire");
        }
        effects
            .host
            .push(HostCommand::Vibrate { milliseconds: 100 });
        effects.game.push(GameEvent::PlayerDamaged { amount });
    }

    /// `resolveHostileAttack()`, including its gate on the ending cutscene's
    /// second phase — the camera walk to the player is safe.
    fn resolve_hostile_attack(&mut self, random: &mut JavaRandom, effects: &mut FrameEffects) {
        if !self.enemies.damage_window_active
            || self.enemies.active == -1
            || self.ending.second_phase
            || self.player.damage_latch
        {
            return;
        }
        let weapon = self.enemies.weapon_types[self.enemies.active as usize];
        let Some((damage, threshold)) = enemy_attack(weapon) else {
            return;
        };
        let attack_hits = random.random_int(100) <= threshold;
        if attack_hits {
            let reduced = damage - (damage * self.player.bullet_defense_percent / 100);
            self.apply_damage(reduced, effects);
        }
    }

    /// `fireWeapon(byte)`.
    fn fire_weapon(
        &mut self,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        effects: &mut FrameEffects,
    ) {
        let _ = context;
        if self.player.switch_animation_active || self.player.reload_animation_active {
            return;
        }
        let slot = self.player.current_weapon_slot;
        let index = slot as usize;
        if !(self.player.weapon_ammo_by_slot[index] > 0 || slot == weapon_slot::PISTOL) {
            return;
        }
        let mut gunshot = "rifle-fire";
        if let Some(accuracy) = weapon_fire_accuracy(slot) {
            self.player.weapon_accuracy_percent = accuracy;
            self.player.weapon_ammo_by_slot[index] -= 1;
            if slot == weapon_slot::PISTOL {
                gunshot = "pistol-fire";
                if self.player.weapon_ammo_by_slot[0] < 1 {
                    self.player.weapon_ammo_by_slot[0] = 12;
                }
            }
        }
        effects.sound(gunshot);
        effects.game.push(GameEvent::Fired);
        if !self.player.hostile_target_in_crosshair
            || random.random_int(100) > self.player.weapon_accuracy_percent
        {
            return;
        }
        self.record_enemy_defeat(context, effects);
    }

    /// `recordEnemyDefeat()`.
    fn record_enemy_defeat(&mut self, context: &mut DialogueContext, effects: &mut FrameEffects) {
        let aimed = self.enemies.aimed;
        debug_assert!(
            aimed >= 0,
            "recordEnemyDefeat is only reachable behind hostileTargetInCrosshair"
        );
        let slot = aimed as usize;
        self.defeated[self.current_section][slot] = true;
        self.enemies.defeated_count += 1;
        // beginEnemyDeathAnimation.
        self.enemies.dying = aimed;
        self.enemies.death_ends_at_millis[slot] = self.simulation_time_millis as i32 + 500;
        let variant = self.enemies.variants[slot];
        if let Some(experience) = kill_experience(variant) {
            let total = attribute(context, "experience").wrapping_add(experience);
            set_attribute(context, "experience", total);
        }
        effects.game.push(GameEvent::EnemyDefeated { enemy: slot });
        if self.enemies.count as i32 - self.enemies.defeated_count as i32 == 0 {
            self.award_level_completion_items(context, effects);
        }
    }

    /// `awardLevelCompletionItems()`: each non-zero reward is granted once and
    /// cleared from the table.
    fn award_level_completion_items(
        &mut self,
        context: &mut DialogueContext,
        effects: &mut FrameEffects,
    ) {
        for index in 0..self.clear_reward_items[self.current_section].len() {
            let item = self.clear_reward_items[self.current_section][index];
            if item != 0 {
                self.add_inventory_item(context, item, effects);
                self.clear_reward_items[self.current_section][index] = 0;
            }
        }
    }

    /// `updatePlayerLevelFromExperience()`, including the preserved
    /// `Math.min(10, playerLevel)` defect in the final band.
    fn update_player_level_from_experience(&mut self, context: &mut DialogueContext) {
        let experience = attribute(context, "experience");
        let level = attribute(context, "player-level");
        let updated = match experience {
            150..=209 => level.max(2),
            210..=289 => level.max(3),
            290..=389 => level.max(4),
            390..=529 => level.max(5),
            530..=669 => level.max(6),
            670..=809 => level.max(7),
            810..=1009 => level.max(8),
            1010..=1229 => level.max(9),
            experience if experience >= 1230 => level.min(10),
            _ => return,
        };
        set_attribute(context, "player-level", updated);
    }

    // ------------------------------------------------------------------
    // Enemy runtime (World.updateEnemyRuntime and its helpers).
    // ------------------------------------------------------------------

    /// `isEnemyMovementReady(byte)`.
    fn is_enemy_movement_ready(&self, enemy_index: i8) -> bool {
        if enemy_index == -1 {
            return true;
        }
        let deadline = self.enemies.cycle_ends_at_millis[enemy_index as usize];
        let remaining = self.enemies.count as i32 - self.enemies.defeated_count as i32;
        if remaining == 1 {
            return self.simulation_time_millis >= (deadline + 2000) as i64;
        }
        self.simulation_time_millis >= deadline as i64
    }

    /// `canEnemyAttack(byte)`, preserving the original's use of the *active*
    /// enemy's cooldown rather than the candidate's.
    fn can_enemy_attack(&self, enemy_index: i8) -> bool {
        self.enemies.visible[enemy_index as usize]
            && !self.defeated[self.current_section][enemy_index as usize]
            && self.is_enemy_movement_ready(self.enemies.active)
    }

    /// `updateEnemyVisibility()`'s data half: spawn-connection gating and the
    /// one writer of `visibleUndefeatedEnemyCount`.
    ///
    /// During the ending cutscene the original only re-enables each model's
    /// rendering: the count was already zeroed and the visibility flags stay
    /// stale, so no enemy blocks connections or interactions while the
    /// tableau plays.
    fn update_enemy_visibility(&mut self, map: &LevelMap, ending_cutscene_active: bool) {
        self.enemies.visible_undefeated = 0;
        if ending_cutscene_active {
            return;
        }
        let section = self.section(map);
        for (index, enemy) in section.enemies.iter().enumerate() {
            // Java compares `spawnConnection - 1 == currentConnectionIndex`;
            // a stored zero therefore matches the -1 dead-arrival index.
            let spawn_connection = enemy
                .viewpoint_index
                .map(|index| index as i32)
                .unwrap_or(-1);
            let visible = spawn_connection == i32::from(self.current_connection);
            if visible {
                self.enemies.visible[index] = true;
                if !self.defeated[self.current_section][index] {
                    self.enemies.visible_undefeated += 1;
                }
            } else {
                self.enemies.visible[index] = false;
            }
        }
    }

    /// `updateEnemyRuntime()`'s state half, with the exact roll order:
    /// candidate, one conditional re-roll, then the stance.
    fn update_enemy_runtime(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        effects: &mut FrameEffects,
    ) {
        let enemy_count = self.enemies.count as i32;
        if enemy_count == 0 {
            return;
        }
        let section_index = self.current_section;
        let section = &map.sections[section_index];

        let mut enemy_index = random.random_int(enemy_count) as i8;
        // deltaZ is the ground Y of the *first* draw and is kept through the
        // re-roll and the lone-survivor override.
        let delta_z = section.enemies[enemy_index as usize].position[1];
        if enemy_index == self.enemies.active {
            enemy_index = random.random_int(enemy_count) as i8;
        }
        if enemy_count - self.enemies.defeated_count as i32 == 0 {
            self.aim.snap_active = false;
            if self.enemies.dying != -1 {
                self.animate_enemy_death(self.enemies.dying);
                return;
            }
        }
        let stance = random.random_int(4) as i8;
        self.enemies.single_remaining = enemy_count - self.enemies.defeated_count as i32 == 1;
        if self.enemies.single_remaining {
            for scan in 0..enemy_count as usize {
                if !self.defeated[section_index][scan] {
                    enemy_index = scan as i8;
                    break;
                }
            }
        }

        let record = &section.enemies[enemy_index as usize];
        let stance_enabled = record.direction_flags[stance as usize] != 0;
        if stance_enabled && self.can_enemy_attack(enemy_index) && self.enemies.dying == -1 {
            let (delta_x, ground_y) = match stance {
                0 | 1 => (
                    record.alternate_positions[0][0],
                    record.alternate_positions[0][2],
                ),
                2 => (record.position[0], record.position[2]),
                3 | 4 => (
                    record.alternate_positions[1][0],
                    record.alternate_positions[1][2],
                ),
                _ => (0.0, 0.0),
            };
            self.player.damage_latch = false;
            self.enemies.direction[enemy_index as usize] = stance;
            self.compute_enemy_aim_bounds(map, enemy_index, stance);
            self.enemies.active = enemy_index;
            self.set_enemy_position(enemy_index, delta_x, delta_z, ground_y);
            let spawn = record.position;
            self.enemies.motion_start_positions[enemy_index as usize] =
                [spawn[0], spawn[1], spawn[2]];
            self.enemies.cycle_ends_at_millis[enemy_index as usize] =
                self.simulation_time_millis as i32 + self.enemies.movement_cycle_millis;
        }

        if self.enemies.active != -1 && !self.defeated[section_index][self.enemies.active as usize]
        {
            let active = self.enemies.active;
            let stance = self.enemies.direction[active as usize];
            self.animate_enemy_movement(map, active, stance);
        }

        if self.enemies.dying != -1 && self.enemies.active != -1 {
            self.animate_enemy_death(self.enemies.dying);
            return;
        }
        let _ = (context, effects);
    }

    /// `setEnemyPosition(byte, float, float, float)`'s data half.
    fn set_enemy_position(&mut self, enemy_index: i8, x: f32, y: f32, z: f32) {
        self.enemies.current_positions[enemy_index as usize] = [x, y, z];
    }

    /// `animateEnemyMovement(byte, byte)`'s state half: the damage window,
    /// the walk interpolation, and the past-cycle stance release.
    fn animate_enemy_movement(&mut self, map: &LevelMap, enemy_index: i8, _stance: i8) {
        let slot = enemy_index as usize;
        let cycle = self.enemies.movement_cycle_millis;
        let elapsed =
            cycle - (self.enemies.cycle_ends_at_millis[slot] - self.simulation_time_millis as i32);
        let half = cycle / 2;
        if elapsed > half - 750 && elapsed < half + 750 {
            self.enemies.damage_window_active = true;
            return;
        }
        self.enemies.damage_window_active = false;
        if elapsed > cycle {
            self.enemies.direction[slot] = -1;
            return;
        }
        let travelled_x =
            self.enemies.current_positions[slot][0] - self.enemies.motion_start_positions[slot][0];
        let travelled_z =
            self.enemies.current_positions[slot][2] - self.enemies.motion_start_positions[slot][2];
        let ground_y = map.sections[self.current_section].enemies[slot].position[1];
        let span = half - 750;
        if elapsed <= span {
            let progress = self.enemies.motion_start_positions[slot][0]
                + ((travelled_x * elapsed as f32) / span as f32);
            let step = self.enemies.motion_start_positions[slot][2]
                + ((travelled_z * elapsed as f32) / span as f32);
            self.enemies.current_positions[slot] = [progress, ground_y, step];
        }
        if elapsed >= half + 750 {
            let remaining = cycle - elapsed;
            let progress = self.enemies.motion_start_positions[slot][0]
                + ((travelled_x * remaining as f32) / span as f32);
            let step = self.enemies.motion_start_positions[slot][2]
                + ((travelled_z * remaining as f32) / span as f32);
            self.enemies.current_positions[slot] = [progress, ground_y, step];
        }
    }

    /// `animateEnemyDeath(byte, byte)`'s state half: the 500 ms window and
    /// the only per-frame release of `dyingEnemyIndex`.
    fn animate_enemy_death(&mut self, enemy_index: i8) {
        let slot = enemy_index as usize;
        let elapsed =
            500 - (self.enemies.death_ends_at_millis[slot] - self.simulation_time_millis as i32);
        if elapsed > 500 {
            self.enemies.dying = -1;
        }
    }

    /// `acquireEnemyAim()`: the crosshair query that also drives the 300 ms
    /// aim snap.
    fn acquire_enemy_aim(&mut self, ending_cutscene_active: bool) -> bool {
        let scan = self.enemies.active;
        self.enemies.aimed = -100;
        if scan < 0 {
            return false;
        }
        let index = scan as usize;
        if !self.enemies.inside_aim[index]
            || self.defeated[self.current_section][index]
            || !self.enemies.visible[index]
            || self.cleared_by_location[self.current_location as usize][self.current_section]
        {
            self.aim.snap_active = false;
            return false;
        }
        self.enemies.aimed = scan;
        if !ending_cutscene_active {
            if self.aim.snap_started_at_millis == -1 {
                self.aim.snap_started_at_millis = self.simulation_time_millis as i32;
                self.aim.snap_start_yaw_degrees = self.aim.yaw_degrees;
                self.aim.snap_start_pitch_degrees = self.aim.pitch_degrees;
            }
            let elapsed = self.simulation_time_millis - self.aim.snap_started_at_millis as i64;
            if elapsed < 300 {
                self.aim.yaw_degrees = self.aim.snap_start_yaw_degrees
                    + (((self.enemies.yaw_degrees[index] - self.aim.snap_start_yaw_degrees)
                        * elapsed as f32)
                        / 300.0);
                let divisor = if self.aim.uses_low_target { 4 } else { 2 };
                let target_pitch = self.enemies.max_pitch_degrees[index]
                    - ((self.enemies.max_pitch_degrees[index]
                        - self.enemies.min_pitch_degrees[index])
                        / divisor as f32);
                self.aim.pitch_degrees = self.aim.snap_start_pitch_degrees
                    + (((target_pitch - self.aim.snap_start_pitch_degrees) * elapsed as f32)
                        / 300.0);
            } else {
                self.aim.snap_started_at_millis = -1;
            }
        }
        self.aim.snap_active = true;
        true
    }

    /// `updateActiveEnemyAimBounds()`.
    fn update_active_enemy_aim_bounds(&mut self) {
        let active = self.enemies.active;
        if active < 0 {
            return;
        }
        let index = active as usize;
        if self.aim.yaw_degrees <= self.enemies.yaw_degrees[index] - 10.0
            || self.aim.yaw_degrees >= self.enemies.yaw_degrees[index] + 10.0
            || self.aim.pitch_degrees < self.enemies.min_pitch_degrees[index] - 5.0
            || self.aim.pitch_degrees > self.enemies.max_pitch_degrees[index] + 5.0
        {
            self.enemies.inside_aim[index] = false;
        } else {
            self.enemies.inside_aim[index] = self.enemies.direction[index] != -1;
        }
    }

    /// `updateSublevelCleared()`, redundant first write included.
    fn update_sublevel_cleared(&mut self, map: &LevelMap) {
        let enemy_count = self.section(map).enemies.len();
        if enemy_count == 0 {
            self.cleared_by_location[self.current_location as usize][self.current_section] = true;
        }
        let defeated = self.defeated[self.current_section]
            .iter()
            .filter(|defeated| **defeated)
            .count();
        self.cleared_by_location[self.current_location as usize][self.current_section] =
            defeated == enemy_count;
    }

    /// `updateNearbyConnections()`: +/-10 degree yaw window against an `int`
    /// truncation of the stored yaw, gated on the mid-combat lock.
    fn update_nearby_connections(&mut self, map: &LevelMap) {
        if !self.cleared_by_location[self.current_location as usize][self.current_section]
            && self.enemies.visible_undefeated != 0
        {
            return;
        }
        let count = self.section(map).viewpoints.len();
        for index in 0..count {
            let yaw = self.connections.yaw_degrees[index] as i32;
            let inside = !(self.aim.yaw_degrees <= (yaw - 10) as f32
                || self.aim.yaw_degrees >= (yaw + 10) as f32
                || self.aim.pitch_degrees < self.connections.min_pitch_degrees[index]
                || self.aim.pitch_degrees > self.connections.max_pitch_degrees[index]);
            self.connections.inside_aim[index] = inside;
        }
    }

    /// `updateNearbyInteractives()`: +/-5.0 degree float window.
    fn update_nearby_interactives(&mut self, map: &LevelMap) {
        if !self.cleared_by_location[self.current_location as usize][self.current_section]
            && self.enemies.visible_undefeated != 0
        {
            return;
        }
        let count = self.interactive_trigger_codes[self.current_section].len();
        for index in 0..count {
            let yaw = self.interactives.yaw_degrees[index];
            self.interactives.inside_aim[index] = !(self.aim.yaw_degrees <= yaw - 5.0
                || self.aim.yaw_degrees >= yaw + 5.0
                || self.aim.pitch_degrees < self.interactives.min_pitch_degrees[index]
                || self.aim.pitch_degrees > self.interactives.max_pitch_degrees[index]);
        }
        let _ = map;
    }

    /// `findNearbyUsableSublevelConnection()`: a query that records its
    /// answer.
    ///
    /// `connectionNeedsNoItem` short-circuits before the quest-item search,
    /// so a free connection never consults the quest slots; a gated one is
    /// unlocked *for you* exactly when its recovered required item ID sits
    /// among the carried quest items.
    fn find_nearby_usable_sublevel_connection(
        &mut self,
        map: &LevelMap,
        context: &DialogueContext,
    ) -> bool {
        let section = self.section(map);
        for (index, viewpoint) in section.viewpoints.iter().enumerate() {
            if index as i8 != self.current_connection
                && self.connections.inside_aim[index]
                && (self.connections.needs_no_item[index]
                    || viewpoint
                        .transition_index
                        .is_some_and(|required| has_item(context, i16::from(required))))
            {
                self.connections.nearby_connection = index as i8;
                return true;
            }
        }
        false
    }

    /// `findNearbyDialogueTrigger()`.
    fn find_nearby_dialogue_trigger(&mut self) -> bool {
        let codes = &self.interactive_trigger_codes[self.current_section];
        for (index, code) in codes.iter().enumerate() {
            if self.interactives.inside_aim[index] && *code != trigger_code::NONE {
                self.interactives.nearby_trigger = index as i8;
                return true;
            }
        }
        false
    }

    /// `dispatchWorldEntityInteraction`'s slice arms: speaker dialogues and
    /// direct item grants. Merchant and pickup screens are deferred with the
    /// inventory-UI migration.
    fn dispatch_world_entity_interaction(
        &mut self,
        context: &mut DialogueContext,
        entity_index: i8,
        effects: &mut FrameEffects,
    ) {
        let trigger = self.interactive_trigger_codes[self.current_section][entity_index as usize];
        if trigger == trigger_code::NONE {
            return;
        }
        if trigger <= trigger_code::SPEAKER_RANGE_LAST {
            if (trigger_code::SPEAKER_FIRST..=trigger_code::SPEAKER_LAST).contains(&trigger) {
                // `beginDialogue` enters DIALOGUE mode synchronously inside
                // `GameState.update`, freezing this frame's world clock; an
                // exhausted phase (-1) opens nothing.
                let phase = stalker_content::n70_dialogue_bindings()
                    .iter()
                    .find(|binding| binding.speaker_id == trigger)
                    .map(|binding| {
                        stalker_content::DialogueId::new(binding.id.clone())
                            .ok()
                            .and_then(|id| context.dialogue_phases.get(&id).copied())
                            .unwrap_or(binding.initial_phase)
                    });
                if let Some(phase) = phase {
                    if phase >= 0 {
                        self.mode = PlayMode::Dialogue;
                        self.active_dialogue_interactive = Some(entity_index);
                        effects.begin_dialogue_speaker = Some(trigger);
                    }
                }
            }
            return;
        }
        if trigger > trigger_code::DIRECT_ITEM_GRANT_ABOVE || trigger == item_id::MAP_UNLOCK {
            self.add_inventory_item(context, trigger, effects);
            self.interactive_trigger_codes[self.current_section][entity_index as usize] =
                trigger_code::NONE;
        }
    }

    // ------------------------------------------------------------------
    // Section transitions (World.tryEnterSublevelConnection and the
    // SUBLEVEL_CONNECTION / FINALIZE_SUBLEVEL_CONNECTION mode arms).
    // ------------------------------------------------------------------

    /// `tryEnterAdjacentLevel(byte)`: the death-animation guard plus the
    /// world's own transition test.
    fn try_enter_adjacent_level(&mut self, map: &LevelMap, connection_index: i8) {
        if self.enemies.dying != -1 {
            return;
        }
        self.try_enter_sublevel_connection(map, connection_index);
    }

    /// `tryEnterSublevelConnection(byte)`, including the dead-connection
    /// quirk that records `transitionStartViewpointIndex` before bailing.
    fn try_enter_sublevel_connection(&mut self, map: &LevelMap, connection_index: i8) {
        if !(self.cleared_by_location[self.current_location as usize][self.current_section]
            || self.enemies.visible_undefeated == 0)
        {
            return;
        }
        self.transition.start_viewpoint = self.current_connection;
        let section = self.section(map);
        let destination = &section.viewpoints[connection_index as usize];
        self.transition.next_section = destination
            .destination_section_index
            .map(|index| index as i8)
            .unwrap_or(-1);
        if self.transition.next_section < 0 {
            return;
        }
        self.current_connection = destination
            .destination_viewpoint_index
            .map(|index| index as i8)
            .unwrap_or(-1);
        self.transition.source_viewpoint = connection_index;
        self.enter_sublevel_connection_mode(map);
    }

    /// `setWorldMode(SUBLEVEL_CONNECTION)`'s transition-path bookkeeping.
    fn enter_sublevel_connection_mode(&mut self, map: &LevelMap) {
        self.mode = PlayMode::SublevelConnection;
        if self.transition.source_viewpoint != self.transition.start_viewpoint {
            let section = &map.sections[self.current_section];
            let start_code = self.transition.start_viewpoint as i32 + 1;
            for path in &section.transition_paths {
                // `(byte)(float - byte)` on the combined endpoint column.
                let endpoint = path.combined_endpoint_code as i32 - start_code;
                if endpoint == self.transition.source_viewpoint as i32 + 1 {
                    let (first, second) = if endpoint - 1 > self.transition.start_viewpoint as i32 {
                        (path.duration_codes[0], path.duration_codes[1])
                    } else {
                        (path.duration_codes[1], path.duration_codes[0])
                    };
                    self.transition.first_leg_duration_millis = (first as i32 * 1000) / 3;
                    self.transition.second_leg_duration_millis = (second as i32 * 1000) / 3;
                    break;
                }
            }
            self.transition.started_at_millis = self.simulation_time_millis as i32;
        }
    }

    /// `animateSublevelConnection`'s completion test plus
    /// `finishSublevelConnection()` and `resetActiveSublevelState()`.
    fn advance_sublevel_connection(&mut self, map: &LevelMap, effects: &mut FrameEffects) {
        let elapsed = self.simulation_time_millis as i32 - self.transition.started_at_millis;
        if elapsed <= 500 {
            return;
        }
        let leg_elapsed = elapsed - 500;
        if leg_elapsed
            < self.transition.first_leg_duration_millis + self.transition.second_leg_duration_millis
        {
            return;
        }
        // finishSublevelConnection.
        self.current_section = self.transition.next_section.max(0) as usize;
        self.reset_active_sublevel_state(map);
        self.mode = PlayMode::FinalizeSublevelConnection;
        let _ = effects;
    }

    /// `resetActiveSublevelState()`'s data half.
    fn reset_active_sublevel_state(&mut self, map: &LevelMap) {
        for inside in self.connections.inside_aim.iter_mut() {
            *inside = false;
        }
        for inside in self.enemies.inside_aim.iter_mut() {
            *inside = false;
        }
        self.aim.yaw_degrees = 0.0;
        self.aim.pitch_degrees = 0.0;
        self.last_radiation_tick_millis = self.simulation_time_millis as i32;
        self.aim.snap_active = false;
        let section = self.section(map);
        self.connections.needs_no_item = section
            .viewpoints
            .iter()
            .map(|viewpoint| viewpoint.transition_kind == 0)
            .collect();
        self.connections.inside_aim = vec![false; section.viewpoints.len().max(5)];
        self.interactives.inside_aim = vec![
            false;
            self.interactive_trigger_codes[self.current_section]
                .len()
                .max(10)
        ];
        self.enemies.inside_aim = vec![false; 10];
        self.enemies.dying = -1;
    }

    /// `loadSublevelRuntime`'s state half: enemy runtime initialization (with
    /// its tail roll into `updateEnemyRuntime`) followed by
    /// `configureCameraAndAimBounds`.
    fn load_sublevel_runtime(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        effects: &mut FrameEffects,
    ) {
        let section_index = self.current_section;
        let section = &map.sections[section_index];
        let count = section.enemies.len();
        // `World.enemyMovementCycleMillis` is a static: 2000 from
        // `resetForNewGame`, 500 from `beginEndingCutscene`, and never reset
        // by a section or location load. `enemyDamageWindowActive` is another
        // untouched static: `initializeEnemyRuntime` never clears it, so a
        // window left open by the previous section's fight stays open into
        // the next room until its own enemy walk rewrites it.
        let movement_cycle_millis = self.enemies.movement_cycle_millis;
        let damage_window_active = self.enemies.damage_window_active;
        self.enemies = EncounterState {
            count,
            visible: vec![false; count.max(10)],
            inside_aim: vec![false; count.max(10)],
            direction: vec![2; count.max(10)],
            cycle_ends_at_millis: vec![
                self.simulation_time_millis as i32 + movement_cycle_millis;
                count.max(10)
            ],
            movement_cycle_millis,
            damage_window_active,
            death_ends_at_millis: vec![self.simulation_time_millis as i32 + 500; count.max(10)],
            yaw_degrees: vec![0.0; count.max(10)],
            min_pitch_degrees: vec![0.0; count.max(10)],
            max_pitch_degrees: vec![0.0; count.max(10)],
            current_positions: section
                .enemies
                .iter()
                .map(|enemy| enemy.position)
                .chain(std::iter::repeat([0.0; 3]))
                .take(count.max(10))
                .collect(),
            motion_start_positions: vec![[0.0; 3]; count.max(10)],
            weapon_types: section
                .enemies
                .iter()
                .map(|enemy| enemy_weapon_type(enemy.archetype).unwrap_or(0))
                .chain(std::iter::repeat(0))
                .take(count.max(10))
                .collect(),
            variants: section
                .enemies
                .iter()
                .map(|enemy| enemy.archetype)
                .chain(std::iter::repeat(0))
                .take(count.max(10))
                .collect(),
            ..EncounterState::empty()
        };
        self.connections.needs_no_item = section
            .viewpoints
            .iter()
            .map(|viewpoint| viewpoint.transition_kind == 0)
            .collect();
        self.connections.inside_aim = vec![false; section.viewpoints.len().max(5)];
        self.connections.yaw_degrees = vec![0.0; section.viewpoints.len().max(5)];
        self.connections.min_pitch_degrees = vec![0.0; section.viewpoints.len().max(5)];
        self.connections.max_pitch_degrees = vec![0.0; section.viewpoints.len().max(5)];
        let interactive_count = self.interactive_trigger_codes[section_index].len();
        self.interactives.inside_aim = vec![false; interactive_count.max(10)];
        self.interactives.yaw_degrees = vec![0.0; interactive_count.max(10)];
        self.interactives.min_pitch_degrees = vec![0.0; interactive_count.max(10)];
        self.interactives.max_pitch_degrees = vec![0.0; interactive_count.max(10)];

        if count == 0 {
            self.award_level_completion_items(context, effects);
        }
        // initializeEnemyRuntime tail-calls updateEnemyVisibility, whose last
        // line is the first updateEnemyRuntime roll — before the camera and
        // aim bounds are configured, exactly as in the original.
        let ending = context.flags.contains("ending-cutscene-active");
        self.update_enemy_visibility(map, ending);
        self.update_enemy_runtime(map, context, random, effects);

        self.configure_camera_and_aim_bounds(map);
    }

    /// `advanceWorldMode` `FINALIZE_SUBLEVEL_CONNECTION` arm, including the
    /// recovered ending trigger: arriving at the last location's section 6
    /// through arrival viewpoint 0 begins the ending cutscene.
    fn finalize_sublevel_connection(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        effects: &mut FrameEffects,
    ) {
        self.load_sublevel_runtime(map, context, random, effects);
        self.mode = PlayMode::Playing;
        effects.game.push(GameEvent::SectionEntered {
            section: self.current_section,
        });
        if self.current_location == crate::locations::LOCATION_COUNT as i32 - 1
            && self.current_section == 6
            && self.current_connection == 0
        {
            self.begin_ending_cutscene(context, effects);
        }
    }

    /// `World.beginEndingCutscene()`'s state half: Kobold's phase moves to 2,
    /// his finale conversation opens synchronously, the enemy movement cycle
    /// accelerates to 500 ms, and the cutscene clock starts. The third-person
    /// tableau setup is presentation.
    fn begin_ending_cutscene(&mut self, context: &mut DialogueContext, effects: &mut FrameEffects) {
        context.dialogue_phases.insert(
            stalker_content::DialogueId::new("kobold").expect("ledger dialogue IDs are stable"),
            2,
        );
        // `beginDialogue(KOBOLD, 0)`: entity index 0 is recorded for the
        // trigger clear even though section 6 has no interactives.
        self.mode = PlayMode::Dialogue;
        self.active_dialogue_interactive = Some(0);
        effects.begin_dialogue_speaker = Some(19);
        self.enemies.movement_cycle_millis = 500;
        self.ending.cutscene_started_at_millis = self.simulation_time_millis as i32;
    }

    /// `updateCameraAndEndingCutscene()`'s campaign-state half for ordinary
    /// play frames: the two timed cutscene phases and the Ghost handoff. The
    /// camera/tableau motion is presentation and lives with the renderer.
    fn update_ending_cutscene(
        &mut self,
        context: &mut DialogueContext,
        effects: &mut FrameEffects,
    ) {
        let cutscene_active = context.flags.contains("ending-cutscene-active");
        if cutscene_active && !self.ending.second_phase {
            let elapsed =
                self.simulation_time_millis as i32 - self.ending.cutscene_started_at_millis;
            if elapsed > 6_000 {
                self.ending.second_phase_started_at_millis = self.simulation_time_millis as i32;
                self.ending.second_phase = true;
            }
            return;
        }
        if !self.ending.second_phase {
            return;
        }
        let elapsed =
            self.simulation_time_millis as i32 - self.ending.second_phase_started_at_millis;
        if elapsed > 3_750 {
            context.flags.remove("ending-cutscene-active");
            // `beginDialogue(GHOST, 0)`.
            self.mode = PlayMode::Dialogue;
            self.active_dialogue_interactive = Some(0);
            effects.begin_dialogue_speaker = Some(20);
            self.ending.second_phase = false;
        }
    }

    // ------------------------------------------------------------------
    // Map travel (GameState.isMapLocationAvailable / enterMapTravelScreen /
    // commitMapTravelSelection / handleMapTravelInput and the WORLD_MAP
    // mode's marker animation).
    // ------------------------------------------------------------------

    /// `enterMapTravelScreen()`.
    pub(crate) fn enter_map_travel_screen(&mut self, context: &mut DialogueContext) {
        self.map_return_mode = self.mode;
        self.mode = PlayMode::WorldMap;
        self.commit_map_travel_selection(context);
    }

    /// `commitMapTravelSelection()`.
    ///
    /// Runs on *arrival*, not on departure: it fires the moment the map
    /// opens, with `currentLocationId` already moved to wherever the last
    /// journey ended, so the mission rewards below are paid for the location
    /// the player has just reached — and are paid **again on every map open**
    /// while standing there with the map available, the preserved farmable
    /// quirk. The whole reward and closing half is gated on `mapAvailable`.
    fn commit_map_travel_selection(&mut self, context: &mut DialogueContext) {
        self.selected_location = self.current_location;
        if !context.flags.contains("map-available") {
            return;
        }
        let current = self.current_location;
        let name = crate::locations::location_name(current);
        let repeatable = crate::locations::CAMP_LOCATIONS.contains(&current);
        if repeatable {
            context.repeatable_locations.insert(name.clone());
            context.closed_locations.remove(&name);
        } else {
            context.repeatable_locations.remove(&name);
            context.closed_locations.insert(name);
        }
        let mut phase = |dialogue: &str, value: i32| {
            context.dialogue_phases.insert(
                stalker_content::DialogueId::new(dialogue).expect("ledger dialogue IDs are stable"),
                value,
            );
        };
        let order = crate::locations::MAP_LOCATION_ORDER;
        let mut experience = 0i32;
        if current == i32::from(order[0]) {
            phase("rusty", 3);
            experience = 20;
        }
        if current == i32::from(order[1]) {
            phase("rusty", 5);
            experience = 90;
        }
        if current == i32::from(order[2]) {
            phase("galosh", 1);
            experience = 40;
        }
        if current == i32::from(order[3]) {
            experience = 110;
        }
        if current == i32::from(order[5]) {
            phase("muzzle", 2);
            experience = 25;
        }
        if current == i32::from(order[6]) {
            phase("parent", 2);
            experience = 155;
        }
        if current == i32::from(order[7]) {
            experience = 250;
        }
        if current == i32::from(order[9]) {
            phase("parent", 4);
            experience = 32;
        }
        if current == i32::from(order[10]) {
            phase("belomor", 2);
            experience = 135;
        }
        if current == i32::from(order[11]) {
            phase("hose", 2);
            experience = 330;
        }
        if current == i32::from(order[12]) {
            experience = 375;
        }
        if experience != 0 {
            let total = attribute(context, "experience").wrapping_add(experience);
            set_attribute(context, "experience", total);
        }
    }

    /// `handleMapTravelInput()`'s three arms, in the recovered order.
    fn handle_map_travel_input(
        &mut self,
        context: &mut DialogueContext,
        input: &FrameInput,
        now_milliseconds: i64,
        effects: &mut FrameEffects,
    ) {
        // Confirm: right soft key, fire, or digit 5 — ignored entirely while
        // the marker is moving.
        if input.fire || input.open_map {
            if self.travel.active {
                return;
            }
            if self.selected_location == self.current_location {
                // A world is always loaded in the engine's flows; the
                // post-`unloadWorld` fall-through belongs to the load-game
                // route, which is out of this scope.
                self.mode = self.map_return_mode;
                effects.unpause = true;
                return;
            }
            if !is_map_location_available(context, self.current_location, self.selected_location) {
                return;
            }
            // startMapTravelAnimation: the wall clock, not the frozen
            // simulation clock.
            self.travel.started_at_millis = now_milliseconds;
            self.travel.start_location = self.current_location as i8;
            self.travel.active = true;
            self.map_travel_origin_section = self.current_section as i8;
            self.current_location = self.selected_location;
            return;
        }

        if input.map_next {
            // The next available location, wrapping past 16 to 1; the inner
            // arm resets to 0 at 16 so the scan can reach location 0 from
            // the top even though the forward wrap never starts there.
            if has_alternative_map_location(context, self.current_location) {
                loop {
                    self.selected_location += 1;
                    if self.selected_location > crate::locations::LOCATION_COUNT as i32 - 1 {
                        self.selected_location = 1;
                    }
                    if is_map_location_available(
                        context,
                        self.current_location,
                        self.selected_location,
                    ) {
                        break;
                    } else if self.selected_location == crate::locations::LOCATION_COUNT as i32 - 1
                    {
                        self.selected_location = 0;
                    }
                }
            }
        }

        if input.map_previous {
            // The previous available location. Its floor is 0 only when the
            // player stands at the crash site, and the scan then breaks on
            // reaching 0 whether or not it is available.
            let at_start_location = self.current_location == 0;
            if has_alternative_map_location(context, self.current_location) {
                loop {
                    self.selected_location -= 1;
                    if self.selected_location < if at_start_location { 0 } else { 1 } {
                        self.selected_location = crate::locations::LOCATION_COUNT as i32 - 1;
                    }
                    if at_start_location && self.selected_location == 0 {
                        break;
                    }
                    if is_map_location_available(
                        context,
                        self.current_location,
                        self.selected_location,
                    ) {
                        break;
                    }
                }
            }
        }
    }

    /// `Hud.drawMapTravelMarker`'s completion half: the map paint at the end
    /// of a WORLD_MAP frame detects the marker's arrival on the wall clock.
    /// The duration is `1000 * pixelDistance / 30`, and the *current*
    /// selection supplies the endpoint — moving the selection mid-journey
    /// changes the remaining duration, exactly as the original recomputes it
    /// every paint.
    fn detect_travel_completion(
        &mut self,
        now_milliseconds: i64,
        map_positions: Option<&[[i32; 2]; crate::locations::LOCATION_COUNT]>,
    ) {
        if self.mode != PlayMode::WorldMap || !self.travel.active {
            return;
        }
        let elapsed = now_milliseconds.wrapping_sub(self.travel.started_at_millis) as i32;
        let duration = map_positions
            .map(|positions| {
                let start = positions[self.travel.start_location.max(0) as usize];
                let end = positions[self.selected_location.max(0) as usize];
                let dx = end[0] - start[0];
                let dy = end[1] - start[1];
                let distance = ((dx * dx + dy * dy) as f64).sqrt() as i32;
                1000 * distance / 30
            })
            .unwrap_or(0);
        if elapsed > duration || duration <= 0 {
            self.travel.active = false;
            self.travel.complete_pending = true;
            self.travel.start_location = -1;
        }
    }

    /// `loadLocation`'s campaign-state half over the freshly built shared
    /// level construction, mid-campaign (no `resetForNewGame`).
    ///
    /// `resetLocationRuntimeState` is the recovered surprise: every location
    /// load drops the map (`mapAvailable = false`), wipes the five quest
    /// slots, and resets the defeated table — while the per-location cleared
    /// table persists.
    pub(crate) fn relocate(
        &mut self,
        map: &LevelMap,
        location: i32,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        effects: &mut FrameEffects,
    ) {
        self.current_location = location;
        // resetLocationRuntimeState.
        context.flags.remove("map-available");
        for raw in item_id::QUEST_ITEM_127..=item_id::QUEST_ITEM_129 {
            context.inventory.remove(&typed_item(raw));
        }
        self.defeated = map
            .sections
            .iter()
            .map(|section| vec![false; section.enemies.len()])
            .collect();
        // parseLevel rebuilds the interactive trigger and reward tables and
        // republishes the level's own arrival section and viewpoint.
        self.interactive_trigger_codes = map
            .sections
            .iter()
            .map(|section| {
                section
                    .instances
                    .iter()
                    .filter(|instance| {
                        instance.kind == stalker_scene::LevelInstanceKind::Interactive
                    })
                    .map(|instance| i16::from(instance.state.unwrap_or(0)))
                    .collect()
            })
            .collect();
        self.clear_reward_items = map
            .sections
            .iter()
            .map(|section| {
                section
                    .indices
                    .iter()
                    .map(|reward| i16::from(*reward))
                    .collect()
            })
            .collect();
        self.current_section = map.initial_section_index.unwrap_or(0);
        self.current_connection = map.initial_viewpoint_index.unwrap_or(0) as i8;
        // resetActiveSublevelState's aim and radiation baselines.
        self.aim = AimState::default();
        self.last_radiation_tick_millis = self.simulation_time_millis as i32;
        self.transition = TransitionState::default();
        self.active_dialogue_interactive = None;
        self.load_sublevel_runtime(map, context, random, effects);
        self.mode = PlayMode::Playing;
        effects.game.push(GameEvent::SectionEntered {
            section: self.current_section,
        });
    }

    /// `finishSublevelConnection`'s exact tail for the placement diagnostic:
    /// publish the destination section and arrival viewpoint, reset the
    /// active-sublevel state, and leave the world finalizing so the next
    /// ordinary frame runs the production loader.
    pub(crate) fn enter_section_diagnostic(
        &mut self,
        map: &LevelMap,
        section: usize,
        viewpoint: usize,
    ) {
        self.transition.next_section = section as i8;
        self.current_connection = viewpoint as i8;
        self.current_section = section;
        self.reset_active_sublevel_state(map);
        self.mode = PlayMode::FinalizeSublevelConnection;
    }

    /// The kobold finale jump: `travel_to_location` without the map screen.
    /// The closed/repeatable bookkeeping for the target runs at departure,
    /// exactly as the recovered KOBOLD phase-1 arm computes it inline, and
    /// the world is left asking to load (`LOAD_REQUESTED`); no save is
    /// written on this path.
    pub(crate) fn travel_directly_to(&mut self, context: &mut DialogueContext, location: i32) {
        self.map_travel_origin_section = self.current_section as i8;
        self.current_location = location;
        let name = crate::locations::location_name(location);
        let repeatable = crate::locations::CAMP_LOCATIONS.contains(&location);
        if repeatable {
            context.repeatable_locations.insert(name.clone());
            context.closed_locations.remove(&name);
        } else {
            context.repeatable_locations.remove(&name);
            context.closed_locations.insert(name);
        }
        self.mode = PlayMode::LoadRequested;
    }

    // ------------------------------------------------------------------
    // Aim geometry: closed-form equivalents of the recovered trigonometry.
    // ------------------------------------------------------------------

    /// `configureCameraAndAimBounds(byte, byte)`'s data half.
    fn configure_camera_and_aim_bounds(&mut self, map: &LevelMap) {
        let section = &map.sections[self.current_section];
        let connection = self.current_connection.max(0) as usize;
        let Some(viewpoint) = section.viewpoints.get(connection) else {
            return;
        };
        self.camera_position = viewpoint.position;
        let camera = self.camera_position;
        let anchor = section.anchor;
        // The probe ray points ten units toward negative Z from the camera,
        // so its difference vector is exactly [0, -10].
        let sign = orientation_sign([0.0, -10.0], [anchor[0] - camera[0], anchor[2] - camera[2]]);
        let facing = section_facing_yaw(camera, anchor);
        self.base_camera_yaw_degrees = sign as i32 * (facing as i32);

        for index in 0..section.viewpoints.len() {
            self.compute_connection_aim_bounds(map, index);
        }
        for index in 0..section.enemies.len() {
            let stance = self.enemies.direction[index];
            self.compute_enemy_aim_bounds(map, index as i8, stance);
        }
        self.compute_interactive_aim_bounds(map);
    }

    /// `computeEnemyAimBounds(byte, byte, byte)`.
    fn compute_enemy_aim_bounds(&mut self, map: &LevelMap, enemy_index: i8, stance: i8) {
        let section = &map.sections[self.current_section];
        let record = &section.enemies[enemy_index as usize];
        let camera = self.camera_position;
        let anchor = section.anchor;
        let eye_height = camera[1] - 1.6;
        self.aim.uses_low_target = stance == 0 || stance == 4;
        let ground = record.position[1];
        let high_target_y = ground
            + if self.aim.uses_low_target {
                1.099_999_9
            } else {
                1.8
            };
        let low_target_y = if self.aim.uses_low_target {
            ground
        } else {
            ground + 0.9
        };
        let (spawn_x, spawn_z) = match stance {
            0 | 1 => (
                record.alternate_positions[0][0],
                record.alternate_positions[0][2],
            ),
            2 => (record.position[0], record.position[2]),
            3 | 4 => (
                record.alternate_positions[1][0],
                record.alternate_positions[1][2],
            ),
            _ => (0.0, 0.0),
        };
        let index = enemy_index as usize;
        let yaw =
            angle_between_2d_rays(camera[0], camera[2], spawn_x, spawn_z, anchor[0], anchor[2]);
        let sign = orientation_sign(
            [anchor[0] - camera[0], anchor[2] - camera[2]],
            [spawn_x - camera[0], spawn_z - camera[2]],
        );
        self.enemies.yaw_degrees[index] = yaw * sign as f32;
        let (max_pitch, min_pitch) = pitch_window(
            camera,
            eye_height,
            [spawn_x, high_target_y, spawn_z],
            [spawn_x, low_target_y, spawn_z],
            high_target_y <= camera[1],
        );
        self.enemies.max_pitch_degrees[index] = max_pitch;
        self.enemies.min_pitch_degrees[index] = min_pitch;
    }

    /// `computeConnectionAimBounds(byte, byte)`.
    fn compute_connection_aim_bounds(&mut self, map: &LevelMap, connection_index: usize) {
        let section = &map.sections[self.current_section];
        let viewpoint = &section.viewpoints[connection_index];
        let camera = self.camera_position;
        let anchor = section.anchor;
        let eye_height = camera[1] - 1.6;
        let high_target_y = viewpoint.position[1] + 0.4;
        let low_target_y = high_target_y - 2.0;
        let yaw = angle_between_2d_rays(
            camera[0],
            camera[2],
            viewpoint.position[0],
            viewpoint.position[2],
            anchor[0],
            anchor[2],
        );
        let sign = orientation_sign(
            [anchor[0] - camera[0], anchor[2] - camera[2]],
            [
                viewpoint.position[0] - camera[0],
                viewpoint.position[2] - camera[2],
            ],
        );
        self.connections.yaw_degrees[connection_index] = yaw * sign as f32;
        if viewpoint.destination_section_index.is_none() {
            self.connections.yaw_degrees[connection_index] = DEGENERATE_ANGLE;
        }
        let (max_pitch, min_pitch) = pitch_window(
            camera,
            eye_height,
            [viewpoint.position[0], high_target_y, viewpoint.position[2]],
            [viewpoint.position[0], low_target_y, viewpoint.position[2]],
            high_target_y <= camera[1],
        );
        self.connections.max_pitch_degrees[connection_index] = max_pitch;
        self.connections.min_pitch_degrees[connection_index] = min_pitch;
    }

    /// `computeInteractiveAimBounds(byte, byte)` for every interactive of the
    /// current section. Note the negation sense is the *opposite* of the
    /// connection variant: it negates when the camera is at or below the high
    /// target.
    fn compute_interactive_aim_bounds(&mut self, map: &LevelMap) {
        let section = &map.sections[self.current_section];
        let camera = self.camera_position;
        let anchor = section.anchor;
        let eye_height = camera[1] - 1.6;
        let interactives = section
            .instances
            .iter()
            .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive);
        for (index, instance) in interactives.enumerate() {
            let high_target_y = instance.position[1] + 1.5;
            let low_target_y = high_target_y - 1.5;
            let yaw = angle_between_2d_rays(
                camera[0],
                camera[2],
                instance.position[0],
                instance.position[2],
                anchor[0],
                anchor[2],
            );
            let sign = orientation_sign(
                [anchor[0] - camera[0], anchor[2] - camera[2]],
                [
                    instance.position[0] - camera[0],
                    instance.position[2] - camera[2],
                ],
            );
            self.interactives.yaw_degrees[index] = yaw * sign as f32;
            let (max_pitch, min_pitch) = pitch_window(
                camera,
                eye_height,
                [instance.position[0], high_target_y, instance.position[2]],
                [instance.position[0], low_target_y, instance.position[2]],
                camera[1] <= high_target_y,
            );
            self.interactives.max_pitch_degrees[index] = max_pitch;
            self.interactives.min_pitch_degrees[index] = min_pitch;
        }
    }

    // ------------------------------------------------------------------
    // Radiation (World.updateRadiationDamage).
    // ------------------------------------------------------------------

    fn radiation_tick_due(&mut self) -> bool {
        if (self.simulation_time_millis as i32 - self.last_radiation_tick_millis) < 1000 {
            return false;
        }
        self.last_radiation_tick_millis = self.simulation_time_millis as i32;
        true
    }

    fn update_radiation_damage(&mut self, map: &LevelMap, effects: &mut FrameEffects) {
        if self.player.anti_radiation_active {
            self.player.anti_radiation_remaining_millis -= self.frame_delta_millis;
            if self.player.anti_radiation_remaining_millis <= 0 {
                self.player.anti_radiation_active = false;
                self.player.anti_radiation_remaining_millis = 20_000;
            }
        }
        let class = self.radiation_class(map);
        if class == -1 {
            self.radiation_damage_active = false;
        } else if self.radiation_tick_due() {
            if !self.player.anti_radiation_active {
                let raw_damage = if class > 0 { 7 } else { 4 };
                self.radiation_damage_active = true;
                let average = (self.player.anomaly_defense_percent
                    + self.player.radiation_defense_percent)
                    / 2;
                let mitigated = raw_damage * average / 100;
                self.apply_damage(raw_damage - mitigated, effects);
            }
        } else if self.simulation_time_millis - self.last_radiation_tick_millis as i64 >= 500 {
            self.radiation_damage_active = false;
        }
    }

    // ------------------------------------------------------------------
    // The per-frame pipeline, in GameplayScreen.updateAndRenderFrame order.
    // ------------------------------------------------------------------

    /// One faithful frame at wall-clock time `now_milliseconds`. Dialogue
    /// mode input is handled by the session (the dialogue machine lives
    /// there); `updateAndRenderFrame` skips `World.updateWorld` entirely for
    /// the DIALOGUE and WORLD_MAP screens, so the world clock freezes during
    /// both exactly as the original's mode list does.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        input: &FrameInput,
        now_milliseconds: i64,
        paused: bool,
        map_positions: Option<&[[i32; 2]; crate::locations::LOCATION_COUNT]>,
        effects: &mut FrameEffects,
    ) {
        // GameState.update: handleGameplayInput first, unconditionally.
        self.handle_gameplay_input(
            map,
            context,
            random,
            input,
            now_milliseconds,
            paused,
            effects,
        );

        // `if (Hud.mapTravelCompletePending)`: the marker reached the
        // destination on the previous paint. The save is written and the
        // world is asked to load `currentLocationId`, which the confirm arm
        // has already moved to the chosen location.
        if self.travel.complete_pending {
            self.travel.complete_pending = false;
            effects.host.push(HostCommand::PersistSave);
            self.mode = PlayMode::LoadRequested;
        }

        // Weapon-transition midpoint sounds, both gated on one latch.
        let elapsed_since_reload =
            self.simulation_time_millis - self.player.reload_started_at_millis as i64;
        if self.player.reload_animation_active
            && elapsed_since_reload >= (WEAPON_TRANSITION_DURATION_MILLIS / 2) as i64
            && !self.player.transition_sound_played
        {
            effects.sound("weapon-reload");
            self.player.transition_sound_played = true;
        }
        let elapsed_since_switch =
            self.simulation_time_millis - self.player.switch_started_at_millis as i64;
        if self.player.switch_animation_active
            && elapsed_since_switch >= (WEAPON_TRANSITION_DURATION_MILLIS / 2) as i64
            && !self.player.transition_sound_played
        {
            effects.sound("weapon-switch");
            self.player.transition_sound_played = true;
        }

        // The update tail requires PLAYING.
        if self.mode == PlayMode::Playing {
            self.update_player_level_from_experience(context);
            let ending = context.flags.contains("ending-cutscene-active");
            self.player.hostile_target_in_crosshair = self.acquire_enemy_aim(ending);
            self.resolve_hostile_attack(random, effects);
        }

        // World.updateWorld for the mode selected *before* the update. The
        // three load modes take the early return: `advanceWorldMode` only,
        // no clock update and no timed-mode expiry. WORLD_MAP and DIALOGUE
        // never reach `updateWorld` at all.
        let frame_mode = self.mode;
        match frame_mode {
            PlayMode::LoadRequested
            | PlayMode::LoadLocation
            | PlayMode::FinalizeSublevelConnection => {
                self.advance_world_mode(map, context, random, effects);
            }
            PlayMode::Playing
            | PlayMode::SublevelConnection
            | PlayMode::Death
            | PlayMode::Ending => {
                // updateClocks.
                self.frame_delta_millis = 250
                    .min(now_milliseconds.wrapping_sub(self.last_wall_clock_millis) as i32)
                    .max(0);
                self.last_wall_clock_millis = now_milliseconds;
                if !paused {
                    self.simulation_time_millis += i64::from(self.frame_delta_millis);
                }
                self.advance_world_mode(map, context, random, effects);
                self.expire_timed_world_mode(effects);
            }
            PlayMode::WorldMap | PlayMode::Dialogue => {}
        }

        // Hud.drawWeaponAndMuzzleFlash's animation releases.
        if self.player.reload_animation_active
            && self.simulation_time_millis as i32 - self.player.reload_started_at_millis
                > WEAPON_TRANSITION_DURATION_MILLIS
        {
            self.player.reload_animation_active = false;
        }
        if self.player.switch_animation_active
            && self.simulation_time_millis as i32 - self.player.switch_started_at_millis
                > WEAPON_TRANSITION_DURATION_MILLIS
        {
            self.player.switch_animation_active = false;
        }

        // The map screen's own paint (drawMapTravelScreen) closes the frame;
        // its marker-arrival test is the completion latch the next frame's
        // update consumes.
        self.detect_travel_completion(now_milliseconds, map_positions);
    }

    /// `handleGameplayInput()`'s recovered arms.
    #[allow(clippy::too_many_arguments)]
    fn handle_gameplay_input(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        input: &FrameInput,
        now_milliseconds: i64,
        paused: bool,
        effects: &mut FrameEffects,
    ) {
        if matches!(
            self.mode,
            PlayMode::SublevelConnection
                | PlayMode::Death
                | PlayMode::Ending
                | PlayMode::FinalizeSublevelConnection
                | PlayMode::LoadLocation
                | PlayMode::LoadRequested
        ) || context.flags.contains("ending-cutscene-active")
        {
            return;
        }
        if self.mode != PlayMode::Playing {
            // `case WORLD_MAP:` -> handleMapTravelInput(). Dialogue-mode
            // choices are handled by the session.
            if self.mode == PlayMode::WorldMap {
                self.handle_map_travel_input(context, input, now_milliseconds, effects);
            }
            return;
        }
        if paused {
            return;
        }
        if input.fire {
            if self.find_nearby_usable_sublevel_connection(map, context) {
                let connection = self.connections.nearby_connection;
                self.try_enter_adjacent_level(map, connection);
            } else if self.find_nearby_dialogue_trigger() {
                let entity = self.interactives.nearby_trigger;
                self.dispatch_world_entity_interaction(context, entity, effects);
            } else {
                self.fire_weapon(context, random, effects);
            }
        }
        // The right soft key's recovered arm order: radio first, then the
        // map, then the weapon toggle. The radio broadcast and the toggle
        // are deferred with their subsystems; the map arm is live.
        if input.open_map {
            if self.player.zoom_active {
                self.player.zoom_active = false;
            }
            if !context.flags.contains("radio-available") && context.flags.contains("map-available")
            {
                self.enter_map_travel_screen(context);
            }
        }
        if input.aim_yaw_delta != 0.0 && !self.aim.snap_active {
            self.aim.yaw_degrees =
                self.clamp_aim_yaw(map, self.aim.yaw_degrees + input.aim_yaw_delta);
        }
        if input.aim_pitch_delta != 0.0 && !self.aim.snap_active {
            self.aim.pitch_degrees =
                (self.aim.pitch_degrees + input.aim_pitch_delta).clamp(-50.0, 50.0);
        }
        if input.reload {
            self.reload_weapon(context, effects);
        }
        if input.use_first_aid {
            if has_item(context, item_id::FIELD_FIRST_AID_KIT) {
                self.activate_inventory_item(context, item_id::FIELD_FIRST_AID_KIT, effects);
            } else if has_item(context, item_id::MILITARY_FIRST_AID_KIT) {
                self.activate_inventory_item(context, item_id::MILITARY_FIRST_AID_KIT, effects);
            }
        }
    }

    /// `clampAimYaw(float)`: the window is `[-maxYaw, minYaw]` from the
    /// current connection's stored bound columns.
    fn clamp_aim_yaw(&self, map: &LevelMap, yaw: f32) -> f32 {
        let section = self.section(map);
        let Some(viewpoint) = section
            .viewpoints
            .get(self.current_connection.max(0) as usize)
        else {
            return yaw;
        };
        let min_yaw = f32::from(viewpoint.yaw_limits_degrees[0]);
        let max_yaw = f32::from(viewpoint.yaw_limits_degrees[1]);
        if yaw <= -max_yaw {
            return -max_yaw;
        }
        if yaw >= min_yaw {
            return min_yaw;
        }
        yaw
    }

    /// `reloadWeapon(byte)`: the pistol refuses, a rifle needs its magazine,
    /// and a failed reload has already dropped the zoom.
    fn reload_weapon(&mut self, context: &mut DialogueContext, effects: &mut FrameEffects) {
        let slot = self.player.current_weapon_slot;
        if slot == weapon_slot::PISTOL || self.player.switch_animation_active {
            return;
        }
        self.player.zoom_active = false;
        let magazine = match slot {
            weapon_slot::AK_47 => item_id::AKS_74U_MAGAZINE,
            weapon_slot::GROZA_OC_14 => item_id::GROZA_OC_14_MAGAZINE,
            weapon_slot::ENFIELD_L85S => item_id::ENFIELD_L85S_MAGAZINE,
            _ => return,
        };
        if !has_item(context, magazine) {
            return;
        }
        self.activate_inventory_item(context, magazine, effects);
        self.player.transition_sound_played = false;
        self.player.reload_animation_active = true;
        self.player.reload_started_at_millis = self.simulation_time_millis as i32;
    }

    /// `advanceWorldMode()`'s recovered arms.
    fn advance_world_mode(
        &mut self,
        map: &LevelMap,
        context: &mut DialogueContext,
        random: &mut JavaRandom,
        effects: &mut FrameEffects,
    ) {
        match self.mode {
            // LOAD_REQUESTED routes to LOAD_LOCATION; the next frame loads.
            PlayMode::LoadRequested => {
                self.mode = PlayMode::LoadLocation;
            }
            // The session performs the shared `LevelWorld::build` and calls
            // `relocate` before this frame returns to the caller.
            PlayMode::LoadLocation => {
                effects.load_location = Some(self.current_location);
            }
            PlayMode::Playing => {
                self.update_sublevel_cleared(map);
                let ending = context.flags.contains("ending-cutscene-active");
                self.update_enemy_visibility(map, ending);
                self.update_enemy_runtime(map, context, random, effects);
                self.update_active_enemy_aim_bounds();
                self.update_nearby_connections(map);
                self.update_nearby_interactives(map);
                self.update_radiation_damage(map, effects);
                if self.player.current_health <= 0 {
                    self.timed_mode_deadline_millis =
                        (self.simulation_time_millis as i32).wrapping_add(DEATH_MODE_MILLIS);
                    self.mode = PlayMode::Death;
                    effects.game.push(GameEvent::PlayerDied);
                }
                // The camera update runs last — after the death check —
                // and carries the ending cutscene's timed state machine.
                self.update_ending_cutscene(context, effects);
            }
            PlayMode::SublevelConnection => {
                self.advance_sublevel_connection(map, effects);
            }
            PlayMode::FinalizeSublevelConnection => {
                self.finalize_sublevel_connection(map, context, random, effects);
            }
            // Cases 4 (DEATH) and 5 (WORLD_MAP) are bare returns in the
            // bytecode; DIALOGUE and ENDING fall outside the tableswitch.
            PlayMode::Death | PlayMode::WorldMap | PlayMode::Dialogue | PlayMode::Ending => {}
        }
    }

    /// `expireTimedWorldMode()`: the deadline is compared every frame with no
    /// armed flag. Only DEATH and ENDING have cases; both return the game to
    /// the menu, which the session reports as its terminal events.
    fn expire_timed_world_mode(&mut self, effects: &mut FrameEffects) {
        if self.simulation_time_millis as i32 >= self.timed_mode_deadline_millis {
            match self.mode {
                PlayMode::Death => effects.game.push(GameEvent::GameOver),
                PlayMode::Ending => effects.game.push(GameEvent::CampaignCompleted),
                _ => {}
            }
        }
    }
}

// ----------------------------------------------------------------------
// Closed-form angle helpers (reviewed equivalents of the recovered
// sine-table trigonometry; see the module note).
// ----------------------------------------------------------------------

fn distance_2d(ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let dx = bx - ax;
    let dy = by - ay;
    (dx * dx + dy * dy).sqrt()
}

fn distance_3d(ax: f32, ay: f32, az: f32, bx: f32, by: f32, bz: f32) -> f32 {
    let dx = bx - ax;
    let dy = by - ay;
    let dz = bz - az;
    (dx * dx + dy * dy + dz * dz).sqrt()
}

fn acos_degrees(cosine: f32) -> f32 {
    cosine.clamp(-1.0, 1.0).acos().to_degrees()
}

/// `orientationSign(float[], float[])`: zero counts as negative.
fn orientation_sign(first: [f32; 2], second: [f32; 2]) -> i8 {
    if (first[1] * second[0]) - (first[0] * second[1]) > 0.0 {
        1
    } else {
        -1
    }
}

/// `angleBetween2dRays(...)` with the zero-length sentinel.
fn angle_between_2d_rays(
    origin_x: f32,
    origin_y: f32,
    first_x: f32,
    first_y: f32,
    second_x: f32,
    second_y: f32,
) -> f32 {
    let to_first = distance_2d(origin_x, origin_y, first_x, first_y);
    let to_second = distance_2d(origin_x, origin_y, second_x, second_y);
    let between = distance_2d(first_x, first_y, second_x, second_y);
    if to_first == 0.0 || to_second == 0.0 {
        return DEGENERATE_ANGLE;
    }
    acos_degrees(
        ((to_first * to_first) + (to_second * to_second) - (between * between))
            / ((2.0 * to_first) * to_second),
    )
}

/// `angleBetween3dRays(...)`, degenerate rays yielding NaN as the original's
/// unguarded division does.
#[allow(clippy::too_many_arguments)]
fn angle_between_3d_rays(
    origin_x: f32,
    origin_y: f32,
    origin_z: f32,
    first_x: f32,
    first_y: f32,
    first_z: f32,
    second_x: f32,
    second_y: f32,
    second_z: f32,
) -> f32 {
    let to_first = distance_3d(origin_x, origin_y, origin_z, first_x, first_y, first_z);
    let to_second = distance_3d(origin_x, origin_y, origin_z, second_x, second_y, second_z);
    let between = distance_3d(first_x, first_y, first_z, second_x, second_y, second_z);
    let cosine = ((to_first * to_first) + (to_second * to_second) - (between * between))
        / ((2.0 * to_first) * to_second);
    if cosine.is_nan() {
        return f32::NAN;
    }
    acos_degrees(cosine)
}

/// The shared pitch-window measurement of the three `compute*AimBounds`
/// methods: two 3D ray angles against the eye ray, negated per `negate`.
fn pitch_window(
    camera: [f32; 3],
    eye_height: f32,
    high_target: [f32; 3],
    low_target: [f32; 3],
    negate: bool,
) -> (f32, f32) {
    let high = angle_between_3d_rays(
        camera[0],
        camera[1],
        camera[2],
        high_target[0],
        high_target[1],
        high_target[2],
        camera[0],
        eye_height,
        camera[2],
    );
    let low = angle_between_3d_rays(
        camera[0],
        camera[1],
        camera[2],
        low_target[0],
        low_target[1],
        low_target[2],
        camera[0],
        eye_height,
        camera[2],
    );
    if negate {
        (-(90.0 - high), -(90.0 - low))
    } else {
        (high - 90.0, low - 90.0)
    }
}

/// `computeSectionFacingYaw(int)`: the law-of-cosines path against a north
/// probe point, preserving the `-1.0` case's radians defect.
fn section_facing_yaw(camera: [f32; 3], anchor: [f32; 3]) -> f32 {
    let north_z = camera[2] - 1.0;
    let to_anchor = distance_2d(camera[0], camera[2], anchor[0], anchor[2]);
    let to_north = distance_2d(camera[0], camera[2], camera[0], north_z);
    let across = distance_2d(anchor[0], anchor[2], camera[0], north_z);
    let cosine = ((to_anchor * to_anchor) + (to_north * to_north) - (across * across))
        / ((2.0 * to_anchor) * to_north);
    if cosine == -1.0 {
        return std::f32::consts::PI;
    }
    acos_degrees(cosine)
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_scene::{Bounds, LevelMapSection};

    fn synthetic_map() -> LevelMap {
        LevelMap {
            source_format: "test".into(),
            version: 1,
            initial_section_index: Some(0),
            initial_viewpoint_index: Some(0),
            object_registry: None,
            sections: vec![LevelMapSection {
                index: 0,
                anchor: [0.0, 0.0, -5.0],
                heading_degrees: 0.0,
                tag: 0,
                ambient_light_color: 0,
                ambient_light_intensity: 1.0,
                background_color: 0,
                viewpoints: vec![stalker_scene::LevelViewpoint {
                    position: [0.0, 1.6, 5.0],
                    destination_section_index: None,
                    destination_viewpoint_index: None,
                    yaw_limits_degrees: [54, 65],
                    transition_kind: 0,
                    transition_index: None,
                }],
                transition_paths: Vec::new(),
                instances: Vec::new(),
                enemies: Vec::new(),
                indices: Vec::new(),
                link: None,
            }],
            bounds: Bounds {
                minimum: [-1.0; 3],
                maximum: [1.0; 3],
                center: [0.0; 3],
                radius: 1.0,
            },
        }
    }

    fn fresh() -> (GameplayState, DialogueContext, JavaRandom) {
        let map = synthetic_map();
        let mut context = DialogueContext::default();
        let mut random = JavaRandom::new(1);
        let mut effects = FrameEffects::default();
        let state = GameplayState::new_game(
            &map,
            0,
            &mut context,
            &mut random,
            &BTreeMap::from([("kobold".to_owned(), 1)]),
            &mut effects,
        );
        (state, context, random)
    }

    #[test]
    fn a_new_game_carries_the_recovered_baseline() {
        let (state, context, _) = fresh();
        assert_eq!(state.player.current_health, 100);
        assert_eq!(state.player.weapon_ammo_by_slot, [12, 0, 0, 0]);
        assert!(state.player.switch_animation_active);
        assert_eq!(context.money, 0);
        assert_eq!(
            context.inventory[&ItemId::new("fort-12-pistol").unwrap()],
            1
        );
        assert_eq!(context.attributes["player-level"], 1);
        assert_eq!(
            context
                .dialogue_phases
                .get(&stalker_content::DialogueId::new("kobold").unwrap()),
            Some(&1)
        );
    }

    /// Every band raises the level with `max`, except the last: at 1230 or
    /// more experience the original applies `Math.min(10, playerLevel)`,
    /// which lowers toward 10, so level 10 is unreachable through this path.
    #[test]
    fn experience_bands_preserve_the_level_ten_defect() {
        let (mut state, mut context, _) = fresh();
        for (experience, expected) in [
            (0, 1),
            (149, 1),
            (150, 2),
            (390, 5),
            (1009, 8),
            (1010, 9),
            (1229, 9),
        ] {
            context.attributes.insert("player-level".into(), 1);
            context.attributes.insert("experience".into(), experience);
            state.update_player_level_from_experience(&mut context);
            assert_eq!(
                context.attributes["player-level"], expected,
                "experience {experience}"
            );
        }
        // The defective final band: min(10, level) leaves a level-1 player at
        // 1 and a level-9 player at 9; only a level above 10 would drop.
        for (level, expected) in [(1, 1), (9, 9), (12, 10)] {
            context.attributes.insert("player-level".into(), level);
            context.attributes.insert("experience".into(), 2000);
            state.update_player_level_from_experience(&mut context);
            assert_eq!(
                context.attributes["player-level"], expected,
                "level {level}"
            );
        }
    }

    #[test]
    fn quest_items_cap_at_five_slots_and_the_pistol_cannot_be_removed() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        for _ in 0..7 {
            state.add_inventory_item(&mut context, item_id::QUEST_ITEM_127, &mut effects);
        }
        assert_eq!(
            context.inventory[&ItemId::new("quest-item-127").unwrap()],
            5,
            "the sixth and seventh quest items are silently dropped"
        );
        state.remove_inventory_item(&mut context, item_id::FORT_12_PISTOL);
        assert_eq!(
            context.inventory[&ItemId::new("fort-12-pistol").unwrap()],
            1
        );
    }

    #[test]
    fn the_carry_weight_gate_rejects_and_money_self_activates() {
        let (mut state, mut context, _) = fresh();
        let mut effects = FrameEffects::default();
        // 350 tenths limit; the pistol already weighs 10.
        state.player.maximum_carry_weight_tenths = 12;
        state.add_inventory_item(&mut context, item_id::AK_47, &mut effects);
        assert!(
            !context
                .inventory
                .contains_key(&ItemId::new("ak-47").unwrap()),
            "an over-limit rifle is refused"
        );
        state.player.maximum_carry_weight_tenths = 350;
        state.add_inventory_item(&mut context, item_id::MONEY_100, &mut effects);
        assert_eq!(context.money, 100);
        assert!(
            !context
                .inventory
                .contains_key(&ItemId::new("item-140").unwrap()),
            "money pickups consume themselves"
        );
    }

    /// A fresh game after `resetForNewGame`: only location 1 is repeatable
    /// and location 0 is where the player stands, so exactly those two are
    /// available — and the crash site never appears in the journal.
    #[test]
    fn a_fresh_game_offers_exactly_one_destination_and_an_empty_journal() {
        let (_, context, _) = fresh();
        let available: Vec<i32> = (0..17)
            .filter(|id| is_map_location_available(&context, 0, *id))
            .collect();
        assert_eq!(available, vec![0, 1], "the crash site and the first camp");
        assert!(has_alternative_map_location(&context, 0));
        // Location 1 is repeatable but absent from `mapLocationOrder`, so the
        // journal is empty on a fresh game.
        assert!(available_map_journal(&context, 0).is_empty());
    }

    /// A closed location is unavailable — unless you are standing on it.
    #[test]
    fn the_current_location_overrides_a_closed_entry() {
        let mut context = DialogueContext::default();
        let name = crate::locations::location_name(5);
        context.unlocked_locations.insert(name.clone());
        context.closed_locations.insert(name);
        assert!(!is_map_location_available(&context, 0, 5));
        assert!(is_map_location_available(&context, 5, 5));
    }

    /// Confirming while the marker is moving is ignored; confirming on the
    /// location you are standing on returns to the previous mode instead of
    /// travelling; and confirming a reachable destination moves
    /// `currentLocationId` immediately while the marker only catches up
    /// later.
    #[test]
    fn map_confirm_arms_follow_the_recovered_branches() {
        let (mut state, mut context, _) = fresh();
        context.flags.insert("map-available".to_owned());
        state.enter_map_travel_screen(&mut context);
        assert_eq!(state.mode, PlayMode::WorldMap);
        assert_eq!(state.selected_location, 0);

        // Mid-journey confirms are consumed without restarting the journey.
        state.travel.active = true;
        state.current_location = 3;
        state.selected_location = 5;
        let confirm = FrameInput {
            fire: true,
            ..FrameInput::default()
        };
        let mut effects = FrameEffects::default();
        state.handle_map_travel_input(&mut context, &confirm, 7_000, &mut effects);
        assert_eq!(state.current_location, 3, "the journey did not restart");

        // Confirming where you stand returns to the previous mode.
        state.travel.active = false;
        state.selected_location = 3;
        state.handle_map_travel_input(&mut context, &confirm, 7_000, &mut effects);
        assert_eq!(state.mode, PlayMode::Playing);
        assert!(effects.unpause);

        // Confirming a reachable destination starts the wall-clock journey.
        state.enter_map_travel_screen(&mut context);
        state.current_location = 0;
        state.selected_location = 1;
        state.current_section = 2;
        let mut effects = FrameEffects::default();
        state.handle_map_travel_input(&mut context, &confirm, 9_000, &mut effects);
        assert!(state.travel.active);
        assert_eq!(state.travel.started_at_millis, 9_000);
        assert_eq!(state.travel.start_location, 0);
        assert_eq!(state.map_travel_origin_section, 2);
        assert_eq!(state.current_location, 1);
    }

    /// `commitMapTravelSelection` pays the arrival reward only once the map
    /// is available, and closes a non-camp location behind the player.
    #[test]
    fn arriving_pays_the_mission_reward_and_closes_the_location() {
        let (mut state, mut context, _) = fresh();
        // Location 3 is `mapLocationOrder[0]`, worth 20 experience.
        state.current_location = 3;
        state.commit_map_travel_selection(&mut context);
        assert_eq!(
            attribute(&context, "experience"),
            0,
            "nothing is paid before the map is unlocked"
        );

        context.flags.insert("map-available".to_owned());
        state.commit_map_travel_selection(&mut context);
        assert_eq!(attribute(&context, "experience"), 20);
        assert_eq!(
            context
                .dialogue_phases
                .get(&stalker_content::DialogueId::new("rusty").unwrap()),
            Some(&3)
        );
        let name = crate::locations::location_name(3);
        assert!(context.closed_locations.contains(&name));
        assert!(!context.repeatable_locations.contains(&name));

        // Location 6 is a camp: repeatable, never closed.
        state.current_location = 6;
        state.commit_map_travel_selection(&mut context);
        let camp = crate::locations::location_name(6);
        assert!(context.repeatable_locations.contains(&camp));
        assert!(!context.closed_locations.contains(&camp));
    }

    /// The forward scan wraps past 16 to 1 and can only reach location 0
    /// through the inner reset at 16; the backward scan's floor depends on
    /// standing at the crash site.
    #[test]
    fn map_selection_wraps_follow_the_recovered_scans() {
        let (mut state, mut context, _) = fresh();
        state.mode = PlayMode::WorldMap;
        // Fresh game at location 0: available locations are 0 and 1.
        state.current_location = 0;
        state.selected_location = 0;
        let next = FrameInput {
            map_next: true,
            ..FrameInput::default()
        };
        let previous = FrameInput {
            map_previous: true,
            ..FrameInput::default()
        };
        let mut effects = FrameEffects::default();
        state.handle_map_travel_input(&mut context, &next, 0, &mut effects);
        assert_eq!(state.selected_location, 1);
        // Forward again: the scan passes 2..16 (all unavailable), resets to 0
        // at 16 — a transient the loop immediately increments past — and
        // comes to rest back on 1. The forward scan can never rest on 0.
        state.handle_map_travel_input(&mut context, &next, 0, &mut effects);
        assert_eq!(state.selected_location, 1);
        // Backward at the crash site: from 1 the floor breaks at 0 whether
        // or not it is available; from 0 the scan wraps to 16 and walks down
        // to available 1.
        state.handle_map_travel_input(&mut context, &previous, 0, &mut effects);
        assert_eq!(
            state.selected_location, 0,
            "the crash-site floor breaks at 0"
        );
        state.handle_map_travel_input(&mut context, &previous, 0, &mut effects);
        assert_eq!(state.selected_location, 1);

        // Away from the crash site the backward floor is 1.
        state.current_location = 6;
        context
            .repeatable_locations
            .insert(crate::locations::location_name(6));
        state.selected_location = 6;
        state.handle_map_travel_input(&mut context, &previous, 0, &mut effects);
        assert_eq!(state.selected_location, 1);
    }

    /// The kobold finale jump: departure-time bookkeeping and the load
    /// request, with no save on this path.
    #[test]
    fn the_direct_travel_jump_closes_the_target_and_requests_the_load() {
        let (mut state, mut context, _) = fresh();
        state.current_location = 15;
        state.current_section = 8;
        state.travel_directly_to(&mut context, 16);
        assert_eq!(state.current_location, 16);
        assert_eq!(state.map_travel_origin_section, 8);
        assert_eq!(state.mode, PlayMode::LoadRequested);
        let name = crate::locations::location_name(16);
        assert!(context.closed_locations.contains(&name));
        assert!(!context.repeatable_locations.contains(&name));
    }
}
