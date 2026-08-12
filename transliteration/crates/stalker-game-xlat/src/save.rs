//! Transliterated from `ResourceManager.saveGame` / `loadGame` / `saveSettings`
//! (original `s.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! The RMS records are **unversioned, fixed-order** streams whose array lengths
//! come from the running build, so a decoder has to be build-aware. There is no
//! header, no field count, and no terminator: the layout below *is* the format.
//!
//! Byte-exactness matters here more than anywhere else in the port. A save
//! written by the original must load in the port and vice versa, so the
//! `save-round-trip` oracle scenario compares the emitted record byte for byte
//! against the recovered Java.

use stalker_jvm::math::iadd;
use stalker_jvm::{DataInputStream, DataOutputStream, JavaResult};

/// The 18 persisted speaker phases, in the exact order `saveGame` writes them.
///
/// The order is part of the format and is **not** alphabetical or declaration
/// order, so it is spelled out rather than derived.
pub const DIALOGUE_PHASE_ORDER: [&str; 18] = [
    "parent",
    "rusty",
    "coward",
    "whistler",
    "wonk",
    "fence",
    "galosh",
    "hose",
    "radio",
    "ghost",
    "kainazovskiy",
    "mole",
    "muzzle",
    "cap",
    "manikovskiy",
    "gutalin",
    "belomor",
    "kobold",
];

/// Everything the `qpmrsp` record carries, in serialised order.
///
/// Modelled as one flat struct rather than reaching into `GameState`/`World`
/// so the save format can be tested without standing up the whole game.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SaveRecord {
    pub current_location_id: i32,
    pub location_closed: Vec<bool>,
    pub location_unlocked: Vec<bool>,
    pub location_repeatable: Vec<bool>,
    pub inventory_item_count: i16,
    pub inventory_item_ids: Vec<i16>,
    pub equipped_item_ids_by_slot: Vec<i16>,
    pub current_weapon_slot: i8,
    pub current_health: i16,
    pub current_carry_weight_tenths: i16,
    pub money_balance: i16,
    pub maximum_health: i16,
    pub maximum_carry_weight_tenths: i16,
    pub weapon_accuracy_percent: i8,
    pub bullet_defense_percent: i8,
    pub radiation_defense_percent: i8,
    pub anomaly_defense_percent: i8,
    pub player_level: i16,
    pub experience_points: i16,
    pub attribute_upgrade_counts: Vec<i8>,
    pub weapon_ammo_by_slot: Vec<i16>,
    /// Indexed by [`DIALOGUE_PHASE_ORDER`].
    pub dialogue_phases: Vec<i8>,
    pub gave_first_aid_to_whistler: bool,
    pub chose_to_kill_manikovskiy: bool,
    pub map_travel_start_location: i8,
}

impl Default for SaveRecord {
    fn default() -> Self {
        Self {
            current_location_id: 0,
            location_closed: vec![false; crate::level_limits::MAX_LOCATIONS],
            location_unlocked: vec![false; crate::level_limits::MAX_LOCATIONS],
            location_repeatable: vec![false; crate::level_limits::MAX_LOCATIONS],
            inventory_item_count: 0,
            inventory_item_ids: vec![0; 100],
            equipped_item_ids_by_slot: vec![-1; crate::inventory::equipment_slot::COUNT],
            current_weapon_slot: 0,
            current_health: 100,
            current_carry_weight_tenths: 0,
            money_balance: 0,
            maximum_health: 100,
            maximum_carry_weight_tenths: 350,
            weapon_accuracy_percent: 50,
            bullet_defense_percent: 0,
            radiation_defense_percent: 0,
            anomaly_defense_percent: 0,
            player_level: 0,
            experience_points: 0,
            attribute_upgrade_counts: vec![0; crate::character_attribute::COUNT],
            weapon_ammo_by_slot: vec![0; crate::weapon_slot::COUNT],
            dialogue_phases: vec![0; DIALOGUE_PHASE_ORDER.len()],
            gave_first_aid_to_whistler: false,
            chose_to_kill_manikovskiy: false,
            map_travel_start_location: 0,
        }
    }
}

/// `saveGame()` -- serialises the `qpmrsp` record.
///
/// Only the first `inventoryItemCount` inventory entries are written, so the
/// record length varies with how much the player is carrying. Nothing records
/// the count of anything else: every other array length is compiled in.
pub fn write_save_record(record: &SaveRecord) -> Vec<u8> {
    let mut output = DataOutputStream::new();

    output.write_int(record.current_location_id);
    for closed in &record.location_closed {
        output.write_boolean(*closed);
    }
    for unlocked in &record.location_unlocked {
        output.write_boolean(*unlocked);
    }
    for repeatable in &record.location_repeatable {
        output.write_boolean(*repeatable);
    }

    output.write_short(record.inventory_item_count as i32);
    let mut inventory_index = 0i32;
    while inventory_index < record.inventory_item_count as i32 {
        output.write_short(record.inventory_item_ids[inventory_index as usize] as i32);
        inventory_index = iadd(inventory_index, 1);
    }
    for slot in &record.equipped_item_ids_by_slot {
        output.write_short(*slot as i32);
    }

    output.write_byte(record.current_weapon_slot as i32);
    output.write_short(record.current_health as i32);
    output.write_short(record.current_carry_weight_tenths as i32);
    output.write_short(record.money_balance as i32);
    output.write_short(record.maximum_health as i32);
    output.write_short(record.maximum_carry_weight_tenths as i32);
    output.write_byte(record.weapon_accuracy_percent as i32);
    output.write_byte(record.bullet_defense_percent as i32);
    output.write_byte(record.radiation_defense_percent as i32);
    output.write_byte(record.anomaly_defense_percent as i32);
    output.write_short(record.player_level as i32);
    output.write_short(record.experience_points as i32);

    for count in &record.attribute_upgrade_counts {
        output.write_byte(*count as i32);
    }
    for ammo in &record.weapon_ammo_by_slot {
        output.write_short(*ammo as i32);
    }
    for phase in &record.dialogue_phases {
        output.write_byte(*phase as i32);
    }

    output.write_boolean(record.gave_first_aid_to_whistler);
    output.write_boolean(record.chose_to_kill_manikovskiy);
    output.write_byte(record.map_travel_start_location as i32);

    // `ByteArrayOutputStream.toByteArray()` is the consuming extraction below;
    // its following `ByteArrayOutputStream.close()` is state-free for an
    // in-memory byte buffer.
    output.into_bytes()
}

/// `loadGame()` -- the exact inverse of [`write_save_record`].
///
/// Deliberately fills a defaulted record field by field in serialised order,
/// mirroring the original's sequence of reads, rather than building a struct
/// literal: the order is the format, and keeping it visible is the point.
#[allow(clippy::field_reassign_with_default)]
pub fn read_save_record(data: &[u8]) -> JavaResult<SaveRecord> {
    let mut input = DataInputStream::new(data);
    let mut record = SaveRecord::default();

    record.current_location_id = input.read_int()?;
    for slot in record.location_closed.iter_mut() {
        *slot = input.read_boolean()?;
    }
    for slot in record.location_unlocked.iter_mut() {
        *slot = input.read_boolean()?;
    }
    for slot in record.location_repeatable.iter_mut() {
        *slot = input.read_boolean()?;
    }

    record.inventory_item_count = input.read_short()?;
    let mut inventory_index = 0i32;
    while inventory_index < record.inventory_item_count as i32 {
        record.inventory_item_ids[inventory_index as usize] = input.read_short()?;
        inventory_index = iadd(inventory_index, 1);
    }
    for slot in record.equipped_item_ids_by_slot.iter_mut() {
        *slot = input.read_short()?;
    }

    record.current_weapon_slot = input.read_byte()?;
    record.current_health = input.read_short()?;
    record.current_carry_weight_tenths = input.read_short()?;
    record.money_balance = input.read_short()?;
    record.maximum_health = input.read_short()?;
    record.maximum_carry_weight_tenths = input.read_short()?;
    record.weapon_accuracy_percent = input.read_byte()?;
    record.bullet_defense_percent = input.read_byte()?;
    record.radiation_defense_percent = input.read_byte()?;
    record.anomaly_defense_percent = input.read_byte()?;
    record.player_level = input.read_short()?;
    record.experience_points = input.read_short()?;

    for slot in record.attribute_upgrade_counts.iter_mut() {
        *slot = input.read_byte()?;
    }
    for slot in record.weapon_ammo_by_slot.iter_mut() {
        *slot = input.read_short()?;
    }
    for slot in record.dialogue_phases.iter_mut() {
        *slot = input.read_byte()?;
    }

    record.gave_first_aid_to_whistler = input.read_boolean()?;
    record.chose_to_kill_manikovskiy = input.read_boolean()?;
    record.map_travel_start_location = input.read_byte()?;

    Ok(record)
}

/// `saveGame()` against the live `World`, `GameState` and `Hud`.
///
/// The original writes the fields straight out of the statics; the port
/// collects them into a [`SaveRecord`] first and hands that to
/// [`write_save_record`], which is the same ordered stream and is what the
/// `save-round-trip` oracle compares byte for byte.
///
/// `Application.instance.playerCount = 1` is the method's **first** statement
/// and is not part of the record; the caller performs it, because the MIDlet
/// instance is the host's.
pub fn save_game(
    world: &crate::world_state::World,
    state: &crate::game_state::GameState,
    hud: &crate::hud::HudTimingState,
) -> Vec<u8> {
    let fields = &state.fields;
    write_save_record(&SaveRecord {
        current_location_id: world.current_location_id,
        location_closed: world.location_closed.clone(),
        location_unlocked: world.location_unlocked.clone(),
        location_repeatable: world.location_repeatable.clone(),
        inventory_item_count: fields.inventory_item_count,
        inventory_item_ids: fields.inventory_item_ids.clone(),
        equipped_item_ids_by_slot: fields.equipped_item_ids_by_slot.clone(),
        current_weapon_slot: fields.current_weapon_slot,
        current_health: state.current_health,
        current_carry_weight_tenths: fields.current_carry_weight_tenths,
        money_balance: fields.money_balance,
        maximum_health: fields.maximum_health,
        maximum_carry_weight_tenths: fields.maximum_carry_weight_tenths,
        weapon_accuracy_percent: fields.weapon_accuracy_percent,
        bullet_defense_percent: fields.bullet_defense_percent,
        radiation_defense_percent: fields.radiation_defense_percent,
        anomaly_defense_percent: fields.anomaly_defense_percent,
        player_level: fields.player_level,
        experience_points: fields.experience_points,
        attribute_upgrade_counts: fields.attribute_upgrade_counts.clone(),
        weapon_ammo_by_slot: fields.weapon_ammo_by_slot.clone(),
        dialogue_phases: dialogue_phases_of(state),
        gave_first_aid_to_whistler: fields.gave_first_aid_to_whistler,
        chose_to_kill_manikovskiy: fields.chose_to_kill_manikovskiy,
        map_travel_start_location: hud.map_travel_start_location,
    })
}

/// The eighteen speaker phases in the exact order `saveGame` writes them.
fn dialogue_phases_of(state: &crate::game_state::GameState) -> Vec<i8> {
    let fields = &state.fields;
    Vec::from([
        fields.parent_dialogue_phase,
        fields.rusty_dialogue_phase,
        fields.coward_dialogue_phase,
        fields.whistler_dialogue_phase,
        fields.wonk_dialogue_phase,
        fields.fence_dialogue_phase,
        fields.galosh_dialogue_phase,
        fields.hose_dialogue_phase,
        fields.radio_dialogue_phase,
        fields.ghost_dialogue_phase,
        fields.kainazovskiy_dialogue_phase,
        fields.mole_dialogue_phase,
        fields.muzzle_dialogue_phase,
        fields.cap_dialogue_phase,
        fields.manikovskiy_dialogue_phase,
        fields.gutalin_dialogue_phase,
        fields.belomor_dialogue_phase,
        fields.kobold_dialogue_phase,
    ])
}

/// `loadGame()` -- `ResourceManager.java:171`.
///
/// **Deliberately not [`read_save_record`] followed by a copy.** The recovered
/// body calls `GameState.selectWeaponSlot(GameState.currentWeaponSlot)`
/// *mid-stream* (`ResourceManager.java:195`), immediately after reading the
/// weapon slot and before the six stat shorts. That call arms the weapon-switch
/// animation, stamps it with `World.simulationTimeMillis`, records the previous
/// slot and clears `weaponTransitionSoundPlayed` -- so a load that decodes into
/// a struct and assigns afterwards is a different program, and the decoder
/// cannot be reused for it. Every field below is therefore written to the live
/// state at the point the original writes it.
///
/// The array bounds are the **live** arrays', as in the original: nothing in the
/// record says how long they are. The inventory loop likewise fills only the
/// first `inventoryItemCount` slots and leaves the rest of the array alone,
/// which is why a load over a longer previous game keeps that game's tail.
///
/// An `IOException` part-way through is swallowed by the original's inner catch
/// after `printStackTrace()`, leaving everything already read applied; this
/// returns the error so the caller can log it and do exactly that.
pub fn load_game(
    data: &[u8],
    world: &mut crate::world_state::World,
    state: &mut crate::game_state::GameState,
    hud: &mut crate::hud::HudTimingState,
) -> JavaResult<()> {
    let mut input = DataInputStream::new(data);

    world.current_location_id = input.read_int()?;
    for index in 0..world.location_closed.len() {
        world.location_closed[index] = input.read_boolean()?;
    }
    for index in 0..world.location_unlocked.len() {
        world.location_unlocked[index] = input.read_boolean()?;
    }
    for index in 0..world.location_repeatable.len() {
        world.location_repeatable[index] = input.read_boolean()?;
    }

    state.fields.inventory_item_count = input.read_short()?;
    let mut inventory_index = 0i32;
    while inventory_index < state.fields.inventory_item_count as i32 {
        state.fields.inventory_item_ids[inventory_index as usize] = input.read_short()?;
        inventory_index = iadd(inventory_index, 1);
    }
    for index in 0..state.fields.equipped_item_ids_by_slot.len() {
        state.fields.equipped_item_ids_by_slot[index] = input.read_short()?;
    }

    state.fields.current_weapon_slot = input.read_byte()?;
    // The mid-stream side effect. It reads the slot it was just handed, so it
    // has to run here and not after the remaining reads.
    crate::inventory::select_weapon_slot(state, world, state.fields.current_weapon_slot)?;
    state.current_health = input.read_short()?;
    state.fields.current_carry_weight_tenths = input.read_short()?;
    state.fields.money_balance = input.read_short()?;
    state.fields.maximum_health = input.read_short()?;
    state.fields.maximum_carry_weight_tenths = input.read_short()?;
    state.fields.weapon_accuracy_percent = input.read_byte()?;
    state.fields.bullet_defense_percent = input.read_byte()?;
    state.fields.radiation_defense_percent = input.read_byte()?;
    state.fields.anomaly_defense_percent = input.read_byte()?;
    state.fields.player_level = input.read_short()?;
    state.fields.experience_points = input.read_short()?;

    for index in 0..state.fields.attribute_upgrade_counts.len() {
        state.fields.attribute_upgrade_counts[index] = input.read_byte()?;
    }
    // `WeaponSlot.COUNT`, not `weaponAmmoBySlot.length`; the original uses the
    // constant here and the array length everywhere else.
    for index in 0..crate::weapon_slot::COUNT {
        state.fields.weapon_ammo_by_slot[index] = input.read_short()?;
    }

    state.fields.parent_dialogue_phase = input.read_byte()?;
    state.fields.rusty_dialogue_phase = input.read_byte()?;
    state.fields.coward_dialogue_phase = input.read_byte()?;
    state.fields.whistler_dialogue_phase = input.read_byte()?;
    state.fields.wonk_dialogue_phase = input.read_byte()?;
    state.fields.fence_dialogue_phase = input.read_byte()?;
    state.fields.galosh_dialogue_phase = input.read_byte()?;
    state.fields.hose_dialogue_phase = input.read_byte()?;
    state.fields.radio_dialogue_phase = input.read_byte()?;
    state.fields.ghost_dialogue_phase = input.read_byte()?;
    state.fields.kainazovskiy_dialogue_phase = input.read_byte()?;
    state.fields.mole_dialogue_phase = input.read_byte()?;
    state.fields.muzzle_dialogue_phase = input.read_byte()?;
    state.fields.cap_dialogue_phase = input.read_byte()?;
    state.fields.manikovskiy_dialogue_phase = input.read_byte()?;
    state.fields.gutalin_dialogue_phase = input.read_byte()?;
    state.fields.belomor_dialogue_phase = input.read_byte()?;
    state.fields.kobold_dialogue_phase = input.read_byte()?;
    state.fields.gave_first_aid_to_whistler = input.read_boolean()?;
    state.fields.chose_to_kill_manikovskiy = input.read_boolean()?;
    hud.map_travel_start_location = input.read_byte()?;
    // `DataInputStream.close()` only closes the in-memory
    // ByteArrayInputStream; the slice-backed reader owns no external handle.
    Ok(())
}

/// `saveSettings()` -- the three-byte `qpset` record.
pub fn write_settings_record(
    sound_setting: i8,
    vibration_setting: i8,
    player_count: i8,
) -> Vec<i8> {
    Vec::from([sound_setting, vibration_setting, player_count])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::field_reassign_with_default)]
    fn populated() -> SaveRecord {
        let mut record = SaveRecord::default();
        record.current_location_id = 5;
        record.location_closed[3] = true;
        record.location_unlocked[0] = true;
        record.location_unlocked[9] = true;
        record.location_repeatable[16] = true;
        record.inventory_item_count = 4;
        record.inventory_item_ids[0] = 101;
        record.inventory_item_ids[1] = 117;
        record.inventory_item_ids[2] = 126;
        record.inventory_item_ids[3] = -1;
        record.equipped_item_ids_by_slot = vec![117, 116, 113, -1, 120, -1, -1];
        record.current_weapon_slot = 2;
        record.current_health = 73;
        record.current_carry_weight_tenths = 212;
        record.money_balance = 1234;
        record.maximum_health = 120;
        record.maximum_carry_weight_tenths = 400;
        record.weapon_accuracy_percent = 65;
        record.bullet_defense_percent = 45;
        record.radiation_defense_percent = 20;
        record.anomaly_defense_percent = 30;
        record.player_level = 7;
        record.experience_points = 890;
        record.attribute_upgrade_counts = vec![2, 1, 4];
        record.weapon_ammo_by_slot = vec![30, 12, 0, 7];
        record.dialogue_phases = (0..18).map(|phase| phase as i8).collect();
        record.gave_first_aid_to_whistler = true;
        record.chose_to_kill_manikovskiy = false;
        record.map_travel_start_location = 6;
        record
    }

    #[test]
    fn round_trips_byte_for_byte() {
        let record = populated();
        let bytes = write_save_record(&record);
        let decoded = read_save_record(&bytes).expect("decode");

        // Only the first `inventoryItemCount` entries are persisted, so the
        // tail of the inventory array is not part of the record's identity.
        let mut expected = record.clone();
        for index in expected.inventory_item_count as usize..expected.inventory_item_ids.len() {
            expected.inventory_item_ids[index] = 0;
        }
        assert_eq!(decoded, expected);

        // save(load(save(x))) must be byte-identical.
        assert_eq!(write_save_record(&decoded), bytes);
    }

    #[test]
    fn record_length_tracks_the_inventory_count() {
        let short_record = write_save_record(&SaveRecord {
            inventory_item_count: 0,
            ..Default::default()
        });
        let long_record = write_save_record(&SaveRecord {
            inventory_item_count: 10,
            ..Default::default()
        });

        // Ten extra shorts.
        assert_eq!(long_record.len(), short_record.len() + 20);
    }

    #[test]
    fn the_eighteen_dialogue_phases_are_ordered() {
        assert_eq!(DIALOGUE_PHASE_ORDER.len(), 18);
        assert_eq!(DIALOGUE_PHASE_ORDER[0], "parent");
        assert_eq!(DIALOGUE_PHASE_ORDER[17], "kobold");
    }

    #[test]
    fn settings_record_is_three_bytes() {
        assert_eq!(write_settings_record(1, 0, 3), vec![1, 0, 3]);
    }
}
