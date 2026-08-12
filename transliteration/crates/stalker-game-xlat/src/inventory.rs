//! Inventory and equipment rules from `GameState`, transliterated.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! Split out of `game_state.rs` only to keep the file readable; these are
//! `GameState` statics in the original.

use stalker_jvm::math::{iadd, imul, isub};
use stalker_jvm::{java_array_mut, java_array_ref, JavaResult};

use crate::game_state::{item_weight_tenths, GameState};
use crate::hud::HudTimingState;
use crate::item_type::ItemType;
use crate::world_state::World;

/// `ItemId` constants used by the inventory rules.
pub mod item_id {
    pub const MAP_UNLOCK: i16 = 100;
    pub const UNRESOLVED_106: i16 = 106;
    pub const LEATHER_JACKET: i16 = 110;
    pub const ECOLOGIST_SSP_99: i16 = 115;
    pub const FORT_12_PISTOL: i16 = 116;
    pub const AK_47: i16 = 117;
    pub const GROZA_OC_14: i16 = 118;
    pub const ENFIELD_L85S: i16 = 119;
    pub const JELLYFISH: i16 = 120;
    pub const QUEST_ITEM_127: i16 = 127;
    pub const QUEST_ITEM_129: i16 = 129;
    pub const ARTIFACT_LAST: i16 = 130;
    pub const RADIO: i16 = 200;
    // Remaining ItemId constants, generated from ItemId.java.
    pub const FIELD_FIRST_AID_KIT: i16 = 101;
    pub const MILITARY_FIRST_AID_KIT: i16 = 102;
    pub const ANTI_RADIATION_COMPLEX: i16 = 103;
    pub const UNRESOLVED_104: i16 = 104;
    pub const UNRESOLVED_105: i16 = 105;
    pub const AKS_74U_MAGAZINE: i16 = 107;
    pub const GROZA_OC_14_MAGAZINE: i16 = 108;
    pub const ENFIELD_L85S_MAGAZINE: i16 = 109;
    pub const CHAIN_ARMOR_JACKET: i16 = 111;
    pub const MERCENARY_OVERALLS: i16 = 112;
    pub const SEVA_FLAK_JACKET: i16 = 113;
    pub const STALKER_OVERALLS: i16 = 114;
    pub const FIREBALL: i16 = 121;
    pub const CRYSTAL: i16 = 122;
    pub const FLASH: i16 = 123;
    pub const MOONLIGHT: i16 = 124;
    pub const BATTERY: i16 = 125;
    pub const HOLLOW: i16 = 126;
    pub const QUEST_ITEM_128: i16 = 128;
    pub const QUEST_ITEM_131: i16 = 131;
    pub const MONEY_100: i16 = 140;
    pub const MONEY_250: i16 = 141;
    pub const MONEY_500: i16 = 142;
    pub const MONEY_1000: i16 = 143;
    pub const MONEY_2000: i16 = 144;
    pub const MONEY_5000: i16 = 145;
    pub const MONEY_25: i16 = 146;
    pub const MONEY_50: i16 = 147;
    pub const MONEY_75: i16 = 148;
    pub const ARTIFACT_FIRST: i16 = 120;
}

/// `EquipmentSlot` constants.
pub mod equipment_slot {
    pub const RIFLE: usize = 0;
    pub const PISTOL: usize = 1;
    pub const ARMOR: usize = 2;
    pub const ARTIFACT_FIRST: usize = 3;
    pub const ARTIFACT_LAST: usize = 6;
    pub const COUNT: usize = 7;
    pub const PANEL_ANCHOR_COUNT: usize = 14;
}

/// `tryApplyItemWeightDelta(short)`.
///
/// The original carries a **second** full weight table here, duplicating
/// `itemWeightTenths`. `TradeRules` documents that duplication and directs the
/// port to keep one table per quantity and derive the delta, which is what this
/// does; the shared table is verified against retail by the `item-rules` oracle
/// scenario.
///
/// A negative ID means "remove", so the sign of the ID is the direction and its
/// magnitude selects the row. The weight is restored and `false` returned when
/// the result would exceed the carry limit.
pub fn try_apply_item_weight_delta(state: &mut GameState, item_id: i16) -> bool {
    let previous_weight = state.fields.current_carry_weight_tenths;
    let direction = crate::platform_util::signum(item_id as i32);
    let magnitude = crate::platform_util::abs_int(item_id as i32);

    if let Some(item_type) = ItemType::from_raw_id(magnitude as i16) {
        let weight = item_weight_tenths(Some(item_type)) as i32;
        state.fields.current_carry_weight_tenths = iadd(
            state.fields.current_carry_weight_tenths as i32,
            imul(weight, direction),
        ) as i16;
    }

    if state.fields.current_carry_weight_tenths <= state.fields.maximum_carry_weight_tenths {
        return true;
    }
    state.fields.current_carry_weight_tenths = previous_weight;
    false
}

/// `hasInventoryItem(int)`.
pub fn has_inventory_item(state: &GameState, item_id: i32) -> bool {
    let mut slot_index = 0i32;
    while slot_index < state.fields.inventory_item_count as i32 {
        if item_id == state.fields.inventory_item_ids[slot_index as usize] as i32 {
            return true;
        }
        slot_index = iadd(slot_index, 1);
    }
    false
}

/// `hasInventoryItem(short)` -- the production overload promotes and delegates
/// to the int-domain search exactly once.
pub fn has_inventory_item_short(state: &GameState, item_id: i16) -> bool {
    has_inventory_item(state, item_id as i32)
}

/// `assignEquippedItemSlot(short)`.
pub fn assign_equipped_item_slot(state: &mut GameState, item_id: i16) {
    if item_id <= item_id::ENFIELD_L85S {
        // Every armour ID lands in the single armour slot.
        if item_id == item_id::LEATHER_JACKET
            || item_id == item_id::CHAIN_ARMOR_JACKET
            || item_id == item_id::MERCENARY_OVERALLS
            || item_id == item_id::SEVA_FLAK_JACKET
            || item_id == item_id::STALKER_OVERALLS
            || item_id == item_id::ECOLOGIST_SSP_99
        {
            state.fields.equipped_item_ids_by_slot[equipment_slot::ARMOR] = item_id;
        } else if item_id == item_id::FORT_12_PISTOL {
            state.fields.equipped_item_ids_by_slot[equipment_slot::PISTOL] = item_id;
        } else if item_id == item_id::AK_47
            || item_id == item_id::GROZA_OC_14
            || item_id == item_id::ENFIELD_L85S
        {
            state.fields.equipped_item_ids_by_slot[equipment_slot::RIFLE] = item_id;
        }
        return;
    }
    if !(item_id::JELLYFISH..=item_id::ARTIFACT_LAST).contains(&item_id) {
        return;
    }
    // Artifacts fill the first free slot of the four-slot tail.
    let mut scan: i8 = equipment_slot::ARTIFACT_FIRST as i8;
    loop {
        let artifact_slot = scan;
        if artifact_slot as usize >= equipment_slot::COUNT {
            return;
        }
        if state.fields.equipped_item_ids_by_slot[artifact_slot as usize] == -1 {
            state.fields.equipped_item_ids_by_slot[artifact_slot as usize] = item_id;
            return;
        }
        scan = artifact_slot.wrapping_add(1);
    }
}

/// `removeInventoryItem(short)`.
///
/// **Preserved quirk:** the search starts at slot 1, not 0, and bails when the
/// found index is `<= 0`. Slot 0 therefore can never be removed by this path.
/// That is consistent with the pistol occupying slot 0 after a new game, but it
/// applies to whatever happens to be there, not just the pistol.
pub fn remove_inventory_item(state: &mut GameState, item_id: i16) {
    if item_id == item_id::FORT_12_PISTOL {
        return;
    }
    let mut found: i16 = 0;
    let mut slot: i16 = 1;
    while slot < state.fields.inventory_item_count {
        if state.fields.inventory_item_ids[slot as usize] == item_id {
            found = slot;
            break;
        }
        slot = iadd(slot as i32, 1) as i16;
    }
    if found <= 0 {
        return;
    }
    let mut write = found;
    loop {
        if write >= isub(state.fields.inventory_item_count as i32, 1) as i16 {
            state.fields.inventory_item_count =
                isub(state.fields.inventory_item_count as i32, 1) as i16;
            try_apply_item_weight_delta(state, isub(0, item_id as i32) as i16);
            return;
        }
        state.fields.inventory_item_ids[write as usize] =
            state.fields.inventory_item_ids[iadd(write as i32, 1) as usize];
        state.fields.inventory_item_ids[iadd(write as i32, 1) as usize] = -1;
        write = iadd(write as i32, 1) as i16;
    }
}

/// `resetDialoguePhases()`.
///
/// Every phase resets to 0 **except** `kobold`, which resets to 1. That is the
/// recovered value, not a transcription slip.
pub fn reset_dialogue_phases(state: &mut GameState) {
    state.fields.parent_dialogue_phase = 0;
    state.fields.rusty_dialogue_phase = 0;
    state.fields.coward_dialogue_phase = 0;
    state.fields.whistler_dialogue_phase = 0;
    state.fields.wonk_dialogue_phase = 0;
    state.fields.fence_dialogue_phase = 0;
    state.fields.galosh_dialogue_phase = 0;
    state.fields.hose_dialogue_phase = 0;
    state.fields.radio_dialogue_phase = 0;
    state.fields.ghost_dialogue_phase = 0;
    state.fields.kainazovskiy_dialogue_phase = 0;
    state.fields.mole_dialogue_phase = 0;
    state.fields.muzzle_dialogue_phase = 0;
    state.fields.cap_dialogue_phase = 0;
    state.fields.manikovskiy_dialogue_phase = 0;
    state.fields.gutalin_dialogue_phase = 0;
    state.fields.belomor_dialogue_phase = 0;
    state.fields.kobold_dialogue_phase = 1;
}

/// `adjustArmorProtectionStats(short, short, short, int)`.
///
/// Each stat clamps at zero on the way down but has no upper bound.
pub fn adjust_armor_protection_stats(
    state: &mut GameState,
    bullet_delta: i16,
    radiation_delta: i16,
    anomaly_delta: i16,
    direction: i32,
) {
    let fields = &mut state.fields;
    fields.bullet_defense_percent = stalker_jvm::math::imax(
        0,
        iadd(
            fields.bullet_defense_percent as i32,
            imul(bullet_delta as i32, direction),
        ),
    ) as i8;
    fields.radiation_defense_percent = stalker_jvm::math::imax(
        0,
        iadd(
            fields.radiation_defense_percent as i32,
            imul(radiation_delta as i32, direction),
        ),
    ) as i8;
    fields.anomaly_defense_percent = stalker_jvm::math::imax(
        0,
        iadd(
            fields.anomaly_defense_percent as i32,
            imul(anomaly_delta as i32, direction),
        ),
    ) as i8;
}

/// `applyItemStatEffects(short, int)`.
///
/// `direction` is +1 when equipping and -1 when removing, so every effect is
/// its own inverse. Note the carry-weight deltas are written as
/// `n * direction * 10`, i.e. tens of tenths -- a kilogram.
pub fn apply_item_stat_effects(state: &mut GameState, item_id: i16, direction: i32) {
    // The six immutable module constants are the single Rust owners of Java's
    // six `static final ArmorStats` fields; do not copy them onto `GameState`.
    match item_id {
        item_id::LEATHER_JACKET => {
            apply_armor_stats(state, crate::game_state::LEATHER_JACKET_STATS, direction)
        }
        item_id::CHAIN_ARMOR_JACKET => apply_armor_stats(
            state,
            crate::game_state::CHAIN_ARMOR_JACKET_STATS,
            direction,
        ),
        item_id::MERCENARY_OVERALLS => apply_armor_stats(
            state,
            crate::game_state::MERCENARY_OVERALLS_STATS,
            direction,
        ),
        item_id::SEVA_FLAK_JACKET => {
            apply_armor_stats(state, crate::game_state::SEVA_FLAK_JACKET_STATS, direction)
        }
        item_id::STALKER_OVERALLS => {
            apply_armor_stats(state, crate::game_state::STALKER_OVERALLS_STATS, direction)
        }
        item_id::ECOLOGIST_SSP_99 => {
            apply_armor_stats(state, crate::game_state::ECOLOGIST_SSP_99_STATS, direction)
        }
        item_id::JELLYFISH => adjust_armor_protection_stats(state, 5, -10, 0, direction),
        item_id::FIREBALL => {
            adjust_armor_protection_stats(state, 10, 0, 0, direction);
            state.fields.maximum_carry_weight_tenths = isub(
                state.fields.maximum_carry_weight_tenths as i32,
                imul(imul(10, direction), 10),
            ) as i16;
        }
        item_id::CRYSTAL => {
            adjust_armor_protection_stats(state, -5, 0, 0, direction);
            state.fields.maximum_carry_weight_tenths = iadd(
                state.fields.maximum_carry_weight_tenths as i32,
                imul(imul(15, direction), 10),
            ) as i16;
        }
        item_id::FLASH => {
            state.fields.maximum_health =
                iadd(state.fields.maximum_health as i32, imul(50, direction)) as i16;
            state.fields.weapon_accuracy_percent = isub(
                state.fields.weapon_accuracy_percent as i32,
                imul(10, direction),
            ) as i8;
        }
        item_id::MOONLIGHT => {
            state.fields.weapon_accuracy_percent = iadd(
                state.fields.weapon_accuracy_percent as i32,
                imul(6, direction),
            ) as i8;
            state.fields.maximum_carry_weight_tenths = isub(
                state.fields.maximum_carry_weight_tenths as i32,
                imul(imul(15, direction), 10),
            ) as i16;
            adjust_armor_protection_stats(state, 0, -5, 0, direction);
        }
        item_id::BATTERY => {
            adjust_armor_protection_stats(state, 0, 10, -60, direction);
            state.fields.maximum_carry_weight_tenths = iadd(
                state.fields.maximum_carry_weight_tenths as i32,
                imul(imul(10, direction), 10),
            ) as i16;
            state.fields.maximum_health =
                iadd(state.fields.maximum_health as i32, imul(20, direction)) as i16;
        }
        item_id::HOLLOW => adjust_armor_protection_stats(state, 0, 0, 15, direction),
        _ => {}
    }
}

/// `applyArmorStats(ArmorStats, int)`.
fn apply_armor_stats(state: &mut GameState, stats: crate::game_state::ArmorStats, direction: i32) {
    adjust_armor_protection_stats(
        state,
        stats.bullet_defense_percent(),
        stats.radiation_defense_percent(),
        stats.anomaly_defense_percent(),
        direction,
    );
}

/// `simulation_time_millis` is `World.simulationTimeMillis`, which
/// `GameState.java:743` narrows to an `int` and stores as the switch
/// animation's start. **Omitting it was a live defect**: without the write the
/// start stayed at whatever the previous switch left, so `drawWeaponAndMuzzleFlash`
/// measured an elapsed time far past the 1,000 ms budget and every mid-game
/// weapon change completed on the frame it was requested instead of animating.
/// The narrowing is `l2i`, so `as i32` is the faithful conversion.
pub fn select_weapon_slot(
    state: &mut GameState,
    world: &mut World,
    weapon_slot: i8,
) -> JavaResult<()> {
    if state.fields.weapon_reload_animation_active {
        return Ok(());
    }
    state.fields.weapon_switch_animation_active = true;
    state.fields.weapon_switch_started_at_world_millis = world.simulation_time_millis as i32;
    state.fields.previous_weapon_slot = state.fields.current_weapon_slot;
    state.fields.current_weapon_slot = weapon_slot;
    state.fields.weapon_transition_sound_played = false;
    if state.fields.weapon_zoom_active {
        state.fields.weapon_zoom_active = false;
        crate::world_camera::set_active_camera_perspective(world, 50.0)?;
    }
    Ok(())
}

/// `addInventoryItem(short)`.
///
/// Quest items 127..=129 bypass the inventory entirely and fill the first free
/// quest slot. A weapon implicitly adds and activates its magazine *before* the
/// weapon itself lands in the inventory.
pub fn add_inventory_item(
    state: &mut GameState,
    hud: &mut HudTimingState,
    world: &mut World,
    item_id: i16,
) -> JavaResult<()> {
    add_inventory_item_at_location(state, hud, world, item_id)
}

/// `addInventoryItem(short)` with the one shared `World` owner.
pub fn add_inventory_item_at_location(
    state: &mut GameState,
    hud: &mut HudTimingState,
    world: &mut World,
    item_id: i16,
) -> JavaResult<()> {
    if item_id == 0 || item_id == item_id::UNRESOLVED_106 {
        return Ok(());
    }
    if item_id == item_id::RADIO {
        state.fields.radio_available = true;
        return Ok(());
    }
    if !(item_id::QUEST_ITEM_127..=item_id::QUEST_ITEM_129).contains(&item_id) {
        if !try_apply_item_weight_delta(state, item_id) {
            return Ok(());
        }
        if (item_id::AK_47..=item_id::ENFIELD_L85S).contains(&item_id) {
            match item_id {
                item_id::AK_47 => {
                    add_inventory_item_at_location(state, hud, world, item_id::AKS_74U_MAGAZINE)?;
                    let mut effects = Vec::new();
                    activate_inventory_item_at_location(
                        state,
                        hud,
                        world,
                        &mut effects,
                        item_id::AKS_74U_MAGAZINE,
                    )?;
                    debug_assert!(effects.is_empty());
                }
                item_id::GROZA_OC_14 => {
                    add_inventory_item_at_location(
                        state,
                        hud,
                        world,
                        item_id::GROZA_OC_14_MAGAZINE,
                    )?;
                    let mut effects = Vec::new();
                    activate_inventory_item_at_location(
                        state,
                        hud,
                        world,
                        &mut effects,
                        item_id::GROZA_OC_14_MAGAZINE,
                    )?;
                    debug_assert!(effects.is_empty());
                }
                item_id::ENFIELD_L85S => {
                    add_inventory_item_at_location(
                        state,
                        hud,
                        world,
                        item_id::ENFIELD_L85S_MAGAZINE,
                    )?;
                    let mut effects = Vec::new();
                    activate_inventory_item_at_location(
                        state,
                        hud,
                        world,
                        &mut effects,
                        item_id::ENFIELD_L85S_MAGAZINE,
                    )?;
                    debug_assert!(effects.is_empty());
                }
                _ => {}
            }
        }
        // Java indexes with the signed short count. A full or corrupted
        // inventory throws ArrayIndexOutOfBoundsException here, before the
        // count increment and before any pickup auto-activation.
        *java_array_mut(
            &mut state.fields.inventory_item_ids,
            state.fields.inventory_item_count as i32,
        )? = item_id;
        state.fields.inventory_item_count =
            iadd(state.fields.inventory_item_count as i32, 1) as i16;

        // Money and the map unlock activate themselves on pickup.
        let is_money = (item_id::MONEY_100..=item_id::MONEY_75).contains(&item_id);
        if !is_money && item_id != item_id::MAP_UNLOCK {
            return Ok(());
        }
        let mut effects = Vec::new();
        activate_inventory_item_at_location(state, hud, world, &mut effects, item_id)?;
        debug_assert!(effects.is_empty());
        return Ok(());
    }
    for slot in 0..state.fields.quest_item_ids.len() {
        if state.fields.quest_item_ids[slot] == -1 {
            state.fields.quest_item_ids[slot] = item_id;
            return Ok(());
        }
    }
    Ok(())
}

/// `activateInventoryItem(short)`.
///
/// The map unlock behaves differently in location 10, where it grants the radio
/// instead. Weapon slots are derived as `itemId - 116`, so the pistol is slot 0
/// and the three rifles are 1..3.
pub fn activate_inventory_item(
    state: &mut GameState,
    hud: &mut HudTimingState,
    world: &mut World,
    effects: &mut Vec<crate::gameplay_input::GameplayInputEffect>,
    item_id: i16,
) -> JavaResult<()> {
    activate_inventory_item_at_location(state, hud, world, effects, item_id)
}

/// `activateInventoryItem(short)` with its cross-class `World` statics read
/// directly from their one translated owner.
#[allow(clippy::collapsible_match)]
pub fn activate_inventory_item_at_location(
    state: &mut GameState,
    hud: &mut HudTimingState,
    world: &mut World,
    effects: &mut Vec<crate::gameplay_input::GameplayInputEffect>,
    item_id: i16,
) -> JavaResult<()> {
    assign_equipped_item_slot(state, item_id);
    match item_id {
        item_id::MAP_UNLOCK => {
            if world.current_location_id != 10 {
                state.fields.map_available = true;
                remove_inventory_item(state, item_id);
            } else {
                state.fields.radio_available = true;
                remove_inventory_item(state, item_id);
            }
        }
        item_id::FIELD_FIRST_AID_KIT => {
            state.current_health = stalker_jvm::math::imin(
                iadd(state.current_health as i32, 25),
                state.fields.maximum_health as i32,
            ) as i16;
            remove_inventory_item(state, item_id);
        }
        item_id::MILITARY_FIRST_AID_KIT => {
            state.current_health = stalker_jvm::math::imin(
                iadd(state.current_health as i32, 75),
                state.fields.maximum_health as i32,
            ) as i16;
            remove_inventory_item(state, item_id);
        }
        item_id::ANTI_RADIATION_COMPLEX => {
            state.fields.anti_radiation_protection_active = true;
            remove_inventory_item(state, item_id);
        }
        item_id::AKS_74U_MAGAZINE => {
            if has_inventory_item_short(state, item_id::AK_47) {
                state.fields.weapon_ammo_by_slot[1] = 30;
                remove_inventory_item(state, item_id);
            }
        }
        item_id::GROZA_OC_14_MAGAZINE => {
            if has_inventory_item_short(state, item_id::GROZA_OC_14) {
                state.fields.weapon_ammo_by_slot[2] = 20;
                remove_inventory_item(state, item_id);
            }
        }
        item_id::ENFIELD_L85S_MAGAZINE => {
            if has_inventory_item_short(state, item_id::ENFIELD_L85S) {
                state.fields.weapon_ammo_by_slot[3] = 25;
                remove_inventory_item(state, item_id);
            }
        }
        item_id::LEATHER_JACKET..=item_id::ECOLOGIST_SSP_99 => {
            apply_item_stat_effects(state, item_id, 1)
        }
        item_id::FORT_12_PISTOL => {
            select_weapon_slot(state, world, isub(item_id as i32, 116) as i8)?;
        }
        item_id::AK_47 => {
            select_weapon_slot(state, world, isub(item_id as i32, 116) as i8)?;
            if has_inventory_item_short(state, item_id::AKS_74U_MAGAZINE) {
                activate_inventory_item(state, hud, world, effects, item_id::AKS_74U_MAGAZINE)?;
            }
        }
        item_id::GROZA_OC_14 => {
            select_weapon_slot(state, world, isub(item_id as i32, 116) as i8)?;
            if has_inventory_item_short(state, item_id::GROZA_OC_14_MAGAZINE) {
                activate_inventory_item(state, hud, world, effects, item_id::GROZA_OC_14_MAGAZINE)?;
            }
        }
        item_id::ENFIELD_L85S => {
            select_weapon_slot(state, world, isub(item_id as i32, 116) as i8)?;
            if has_inventory_item_short(state, item_id::ENFIELD_L85S_MAGAZINE) {
                activate_inventory_item(
                    state,
                    hud,
                    world,
                    effects,
                    item_id::ENFIELD_L85S_MAGAZINE,
                )?;
            }
        }
        item_id::JELLYFISH..=item_id::HOLLOW => apply_item_stat_effects(state, item_id, 1),
        item_id::MONEY_100 => {
            state.fields.money_balance = iadd(
                state.fields.money_balance as i32,
                crate::quest_reward::PICKUP_MONEY_100 as i32,
            ) as i16;
            state.fields.money_notification_amount = crate::quest_reward::PICKUP_MONEY_100 as i32;
            crate::hud::start_money_notification(hud);
            remove_inventory_item(state, item_id);
        }
        item_id::MONEY_250 => {
            state.fields.money_notification_amount = crate::quest_reward::PICKUP_MONEY_250 as i32;
            state.fields.money_balance = iadd(
                state.fields.money_balance as i32,
                crate::quest_reward::PICKUP_MONEY_250 as i32,
            ) as i16;
            crate::hud::start_money_notification(hud);
            remove_inventory_item(state, item_id);
        }
        item_id::MONEY_500 => {
            state.fields.money_notification_amount = crate::quest_reward::PICKUP_MONEY_500 as i32;
            state.fields.money_balance = iadd(
                state.fields.money_balance as i32,
                crate::quest_reward::PICKUP_MONEY_500 as i32,
            ) as i16;
            crate::hud::start_money_notification(hud);
            remove_inventory_item(state, item_id);
        }
        item_id::MONEY_1000 => {
            state.fields.money_balance = iadd(
                state.fields.money_balance as i32,
                crate::quest_reward::PICKUP_MONEY_1000 as i32,
            ) as i16;
            state.fields.money_notification_amount = crate::quest_reward::PICKUP_MONEY_1000 as i32;
            crate::hud::start_money_notification(hud);
            remove_inventory_item(state, item_id);
        }
        item_id::MONEY_2000 => {
            state.fields.money_balance = iadd(
                state.fields.money_balance as i32,
                crate::quest_reward::PICKUP_MONEY_2000 as i32,
            ) as i16;
            state.fields.money_notification_amount = crate::quest_reward::PICKUP_MONEY_2000 as i32;
            crate::hud::start_money_notification(hud);
            remove_inventory_item(state, item_id);
        }
        item_id::MONEY_5000 => {
            state.fields.money_balance = iadd(
                state.fields.money_balance as i32,
                crate::quest_reward::PICKUP_MONEY_5000 as i32,
            ) as i16;
            state.fields.money_notification_amount = crate::quest_reward::PICKUP_MONEY_5000 as i32;
            crate::hud::start_money_notification(hud);
            remove_inventory_item(state, item_id);
        }
        item_id::MONEY_25 => {
            state.fields.money_balance = iadd(
                state.fields.money_balance as i32,
                crate::quest_reward::PICKUP_MONEY_25 as i32,
            ) as i16;
            state.fields.money_notification_amount = crate::quest_reward::PICKUP_MONEY_25 as i32;
            crate::hud::start_money_notification(hud);
            remove_inventory_item(state, item_id);
        }
        item_id::MONEY_50 => {
            state.fields.money_balance = iadd(
                state.fields.money_balance as i32,
                crate::quest_reward::PICKUP_MONEY_50 as i32,
            ) as i16;
            state.fields.money_notification_amount = crate::quest_reward::PICKUP_MONEY_50 as i32;
            crate::hud::start_money_notification(hud);
            remove_inventory_item(state, item_id);
        }
        item_id::MONEY_75 => {
            state.fields.money_balance = iadd(
                state.fields.money_balance as i32,
                crate::quest_reward::PICKUP_MONEY_75 as i32,
            ) as i16;
            state.fields.money_notification_amount = crate::quest_reward::PICKUP_MONEY_75 as i32;
            crate::hud::start_money_notification(hud);
            remove_inventory_item(state, item_id);
        }
        item_id::RADIO => {
            if state.fields.radio_available {
                crate::dialogue::begin_dialogue(state, world, effects, 21, 0);
            }
        }
        _ => {}
    }
    clamp_player_stats(state);
    Ok(())
}

/// `TradeRules` -- the two margins and their divisor.
pub mod trade_rules {
    /// Selling returns half an item's price.
    pub const SELL_PERCENT: i16 = 50;
    /// Buying charges the full price; the sign makes it a debit.
    pub const BUY_PERCENT: i16 = -100;
    /// Divisor applied after scaling a price by one of the percentages above.
    pub const PERCENT_SCALE: i32 = 100;
}

/// `tryApplyTradeMoneyDelta(short)`.
///
/// A signed item ID: positive is the player selling, negative the player
/// buying. The original carries a **second** full price table here; as
/// `TradeRules` directs, the port derives the delta from the one
/// [`crate::game_state::item_price`] holds -- the two tables are entry for
/// entry the same, armour rows included, and both read the `ArmorStats`
/// records for those.
///
/// An ID no `ItemType` matches has no case at all, so the balance is untouched
/// and the guard below still answers `true`.
pub fn try_apply_trade_money_delta(state: &mut GameState, item_id: i16) -> bool {
    let previous_balance = state.fields.money_balance;
    let margin_percent = if crate::platform_util::signum(item_id as i32) > 0 {
        trade_rules::SELL_PERCENT
    } else {
        trade_rules::BUY_PERCENT
    };
    let magnitude = crate::platform_util::abs_int(item_id as i32);
    if let Some(item_type) = ItemType::from_raw_id(magnitude as i16) {
        let price = crate::game_state::item_price(Some(item_type)) as i32;
        state.fields.money_balance = iadd(
            state.fields.money_balance as i32,
            stalker_jvm::math::idiv(
                imul(price, margin_percent as i32),
                trade_rules::PERCENT_SCALE,
            )
            .expect("constant divisor"),
        ) as i16;
    }
    if margin_percent >= 0 || state.fields.money_balance >= 0 {
        return true;
    }
    state.fields.money_balance = previous_balance;
    false
}

/// `buyItem(short)` -- the item is only added if the debit went through.
pub fn buy_item(
    state: &mut GameState,
    hud: &mut HudTimingState,
    world: &mut World,
    item_id: i16,
) -> JavaResult<()> {
    if try_apply_trade_money_delta(state, isub(0, item_id as i32) as i16) {
        add_inventory_item(state, hud, world, item_id)?;
    }
    Ok(())
}

/// `sellItem(short)`.
///
/// **The credit is unconditional**: the return value is discarded, and the item
/// is unequipped and removed whatever it was worth.
pub fn sell_item(
    state: &mut GameState,
    hud: &mut HudTimingState,
    world: &mut World,
    item_id: i16,
) -> JavaResult<()> {
    try_apply_trade_money_delta(state, item_id);
    if is_item_equipped(state, item_id) {
        deactivate_inventory_item(state, hud, world, item_id)?;
    }
    remove_inventory_item(state, item_id);
    Ok(())
}

/// `upgradeAttribute(byte)`.
///
/// Refuses once the three counts have consumed the level. Accuracy grows by a
/// **tenth of itself**, so it compounds; health and carry weight grow by flat
/// steps. An index outside 0..=2 spends a point on nothing and then indexes the
/// count array, which throws for anything past 2.
pub fn upgrade_attribute(state: &mut GameState, attribute_index: i8) -> JavaResult<()> {
    let accuracy_upgrades = *java_array_ref(&state.fields.attribute_upgrade_counts, 0)? as i32;
    let health_upgrades = *java_array_ref(&state.fields.attribute_upgrade_counts, 1)? as i32;
    let endurance_upgrades = *java_array_ref(&state.fields.attribute_upgrade_counts, 2)? as i32;
    if iadd(iadd(accuracy_upgrades, health_upgrades), endurance_upgrades)
        >= state.fields.player_level as i32
    {
        return Ok(());
    }
    match attribute_index {
        crate::character_attribute::ACCURACY => {
            state.fields.weapon_accuracy_percent = iadd(
                state.fields.weapon_accuracy_percent as i32,
                stalker_jvm::math::idiv(imul(state.fields.weapon_accuracy_percent as i32, 10), 100)
                    .expect("constant divisor"),
            ) as i8;
        }
        crate::character_attribute::HEALTH => {
            state.fields.maximum_health = iadd(state.fields.maximum_health as i32, 10) as i16;
        }
        crate::character_attribute::ENDURANCE => {
            state.fields.maximum_carry_weight_tenths =
                iadd(state.fields.maximum_carry_weight_tenths as i32, 50) as i16;
        }
        _ => {}
    }
    let upgrade_counts = &mut state.fields.attribute_upgrade_counts;
    let previous = *java_array_ref(upgrade_counts, attribute_index as i32)?;
    *java_array_mut(upgrade_counts, attribute_index as i32)? = iadd(previous as i32, 1) as i8;
    Ok(())
}

/// `resetForNewGame()`.
pub fn reset_for_new_game(
    state: &mut GameState,
    hud: &mut HudTimingState,
    world: &mut World,
) -> JavaResult<()> {
    let mut value2: i16 = 0;
    loop {
        let value3 = value2;
        if value3 >= 100 {
            break;
        }
        *java_array_mut(&mut state.fields.inventory_item_ids, value3 as i32)? = -1;
        if (value3 as i32) < state.fields.equipped_item_ids_by_slot.len() as i32 {
            *java_array_mut(&mut state.fields.equipped_item_ids_by_slot, value3 as i32)? = -1;
        }
        value2 = iadd(value3 as i32, 1) as i16;
    }
    reset_dialogue_phases(state);

    *java_array_mut(&mut state.fields.weapon_ammo_by_slot, 0)? = 12;
    let mut scan2: i8 = 1;
    loop {
        let index3 = scan2;
        if index3 as i32 >= state.fields.weapon_ammo_by_slot.len() as i32 {
            state.fields.radio_available = false;
            state.fields.player_level = 1;
            state.fields.experience_points = 0;
            state.fields.attribute_upgrade_counts = vec![0; crate::character_attribute::COUNT];
            state.fields.maximum_health = 100;
            state.current_health = state.fields.maximum_health;
            state.fields.maximum_carry_weight_tenths = 350;
            state.fields.current_carry_weight_tenths = 0;
            state.fields.money_balance = 0;
            state.fields.weapon_accuracy_percent = 50;
            state.fields.anomaly_defense_percent = 0;
            state.fields.radiation_defense_percent = 0;
            state.fields.bullet_defense_percent = 0;
            state.fields.gave_first_aid_to_whistler = false;
            state.fields.chose_to_kill_manikovskiy = false;
            // The original assigns maximumCarryWeightTenths twice.
            state.fields.maximum_carry_weight_tenths = 350;
            state.fields.inventory_item_ids = vec![0; 100];
            state.fields.equipped_item_ids_by_slot = vec![-1, -1, -1, -1, -1, -1, -1];
            state.fields.quest_item_ids = vec![-1, -1, -1, -1, -1];
            state.fields.inventory_item_count = 0;
            add_inventory_item(state, hud, world, item_id::FORT_12_PISTOL)?;
            let mut effects = Vec::new();
            activate_inventory_item(state, hud, world, &mut effects, item_id::FORT_12_PISTOL)?;
            return Ok(());
        }
        *java_array_mut(&mut state.fields.weapon_ammo_by_slot, index3 as i32)? = 0;
        scan2 = iadd(index3 as i32, 1) as i8;
    }
}

/// `clampPlayerStats()`.
///
/// Health is clamped **down** to the maximum; every defence and the carry limit
/// is floored at zero. Nothing has an upper bound but health, so a stacked
/// artefact set can push a defence above 100.
pub fn clamp_player_stats(state: &mut GameState) {
    state.current_health = state.current_health.min(state.fields.maximum_health);
    state.fields.weapon_accuracy_percent = state.fields.weapon_accuracy_percent.max(0);
    state.fields.maximum_carry_weight_tenths = state.fields.maximum_carry_weight_tenths.max(0);
    state.fields.bullet_defense_percent = state.fields.bullet_defense_percent.max(0);
    state.fields.anomaly_defense_percent = state.fields.anomaly_defense_percent.max(0);
    state.fields.radiation_defense_percent = state.fields.radiation_defense_percent.max(0);
}

/// `World.containsItemId(int, short[])`.
pub fn contains_item_id(item_id: i32, item_ids: &[i16]) -> bool {
    item_ids
        .iter()
        .any(|candidate| item_id == *candidate as i32)
}

/// `GameState.isItemEquipped(short)`.
pub fn is_item_equipped(state: &GameState, item_id: i16) -> bool {
    contains_item_id(item_id as i32, &state.fields.equipped_item_ids_by_slot)
}

/// `clearEquippedItemSlot(short)`.
///
/// Clears **every** slot holding the item, not just the first, so an item that
/// somehow occupied two slots is removed from both.
pub fn clear_equipped_item_slot(state: &mut GameState, item_id: i16) {
    let mut slot: i8 = 0;
    while (slot as usize) < equipment_slot::COUNT {
        if state.fields.equipped_item_ids_by_slot[slot as usize] == item_id {
            state.fields.equipped_item_ids_by_slot[slot as usize] = -1;
        }
        slot = slot.wrapping_add(1);
    }
}

/// `deactivateInventoryItem(short)`.
///
/// **Item 116 returns immediately** -- before even clearing its slot -- so it
/// can never be taken off once equipped. Every armour and artefact reverses its
/// stat effects with direction -1; unequipping a rifle **re-equips the pistol**
/// rather than leaving the player unarmed.
pub fn deactivate_inventory_item(
    state: &mut GameState,
    hud: &mut HudTimingState,
    world: &mut World,
    item_id: i16,
) -> JavaResult<()> {
    if item_id == item_id::FORT_12_PISTOL {
        return Ok(());
    }
    clear_equipped_item_slot(state, item_id);
    match item_id {
        item_id::ANTI_RADIATION_COMPLEX => {
            state.fields.anti_radiation_protection_active = false;
        }
        item_id::LEATHER_JACKET => apply_item_stat_effects(state, item_id, -1),
        item_id::CHAIN_ARMOR_JACKET => apply_item_stat_effects(state, item_id, -1),
        item_id::MERCENARY_OVERALLS => apply_item_stat_effects(state, item_id, -1),
        item_id::SEVA_FLAK_JACKET => apply_item_stat_effects(state, item_id, -1),
        item_id::STALKER_OVERALLS => apply_item_stat_effects(state, item_id, -1),
        item_id::ECOLOGIST_SSP_99 => apply_item_stat_effects(state, item_id, -1),
        item_id::AK_47 | item_id::GROZA_OC_14 | item_id::ENFIELD_L85S => {
            let mut effects = Vec::new();
            activate_inventory_item(state, hud, world, &mut effects, item_id::FORT_12_PISTOL)?;
            debug_assert!(effects.is_empty());
        }
        item_id::JELLYFISH => apply_item_stat_effects(state, item_id, -1),
        item_id::FIREBALL => apply_item_stat_effects(state, item_id, -1),
        item_id::CRYSTAL => apply_item_stat_effects(state, item_id, -1),
        item_id::FLASH => apply_item_stat_effects(state, item_id, -1),
        item_id::MOONLIGHT => apply_item_stat_effects(state, item_id, -1),
        item_id::BATTERY => apply_item_stat_effects(state, item_id, -1),
        item_id::HOLLOW => apply_item_stat_effects(state, item_id, -1),
        _ => {}
    }
    clamp_player_stats(state);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kobold_resets_to_one_not_zero() {
        let mut state = GameState::new();
        reset_dialogue_phases(&mut state);
        assert_eq!(state.fields.kobold_dialogue_phase, 1);
        assert_eq!(state.fields.parent_dialogue_phase, 0);
    }

    #[test]
    fn weight_delta_reverts_when_over_capacity() {
        let mut state = GameState::new();
        state.fields.maximum_carry_weight_tenths = 20;
        state.fields.current_carry_weight_tenths = 0;

        // A field first-aid kit weighs 5 tenths and fits.
        assert!(try_apply_item_weight_delta(&mut state, 101));
        assert_eq!(state.fields.current_carry_weight_tenths, 5);

        // Stalker overalls weigh 110 and do not.
        assert!(!try_apply_item_weight_delta(&mut state, 114));
        assert_eq!(state.fields.current_carry_weight_tenths, 5, "must revert");

        // A negative ID removes.
        assert!(try_apply_item_weight_delta(&mut state, -101));
        assert_eq!(state.fields.current_carry_weight_tenths, 0);
    }

    #[test]
    fn slot_zero_is_never_removed() {
        let mut state = GameState::new();
        state.fields.inventory_item_count = 3;
        state.fields.inventory_item_ids[0] = 120;
        state.fields.inventory_item_ids[1] = 121;
        state.fields.inventory_item_ids[2] = 122;

        // 120 sits in slot 0, and the search starts at slot 1.
        remove_inventory_item(&mut state, 120);
        assert_eq!(state.fields.inventory_item_count, 3);
        assert_eq!(state.fields.inventory_item_ids[0], 120);

        remove_inventory_item(&mut state, 121);
        assert_eq!(state.fields.inventory_item_count, 2);
        assert_eq!(state.fields.inventory_item_ids[1], 122);
    }

    #[test]
    fn artifacts_fill_the_first_free_tail_slot() {
        let mut state = GameState::new();
        state.fields.equipped_item_ids_by_slot = vec![-1; equipment_slot::COUNT];

        assign_equipped_item_slot(&mut state, 120);
        assert_eq!(
            state.fields.equipped_item_ids_by_slot[equipment_slot::ARTIFACT_FIRST],
            120
        );
        assign_equipped_item_slot(&mut state, 121);
        assert_eq!(
            state.fields.equipped_item_ids_by_slot[equipment_slot::ARTIFACT_FIRST + 1],
            121
        );
    }

    #[test]
    fn weapons_and_armour_take_their_named_slots() {
        let mut state = GameState::new();
        state.fields.equipped_item_ids_by_slot = vec![-1; equipment_slot::COUNT];

        assign_equipped_item_slot(&mut state, item_id::FORT_12_PISTOL);
        assign_equipped_item_slot(&mut state, item_id::AK_47);
        assign_equipped_item_slot(&mut state, 113);

        assert_eq!(
            state.fields.equipped_item_ids_by_slot[equipment_slot::PISTOL],
            item_id::FORT_12_PISTOL
        );
        assert_eq!(
            state.fields.equipped_item_ids_by_slot[equipment_slot::RIFLE],
            item_id::AK_47
        );
        assert_eq!(
            state.fields.equipped_item_ids_by_slot[equipment_slot::ARMOR],
            113
        );
    }

    /// The map pickup's one cross-class read comes from World at the call,
    /// rather than from a persistent GameState copy of currentLocationId.
    #[test]
    fn location_ten_turns_the_map_pickup_into_the_radio() {
        let mut outside = GameState::new();
        let mut outside_hud = HudTimingState::default();
        let mut outside_world = World {
            current_location_id: 9,
            ..World::default()
        };
        add_inventory_item_at_location(
            &mut outside,
            &mut outside_hud,
            &mut outside_world,
            item_id::MAP_UNLOCK,
        )
        .unwrap();
        assert!(outside.fields.map_available);
        assert!(!outside.fields.radio_available);

        let mut inside = GameState::new();
        let mut inside_hud = HudTimingState::default();
        let mut inside_world = World {
            current_location_id: 10,
            ..World::default()
        };
        add_inventory_item_at_location(
            &mut inside,
            &mut inside_hud,
            &mut inside_world,
            item_id::MAP_UNLOCK,
        )
        .unwrap();
        assert!(!inside.fields.map_available);
        assert!(inside.fields.radio_available);
    }

    /// A money pickup lands on the field the HUD reads, and starts the
    /// notification on the two `Hud` statics that own its timing.
    ///
    /// The three were once modelled twice -- an `int` on `GameState` that the
    /// HUD read and an unused `i16` beside it that the pickup wrote, plus two
    /// `Hud` statics duplicated onto `GameState`. Everything balanced and the
    /// readout stayed at zero. The HUD now reads the canonical field directly,
    /// so the assertion does too; there is no frame-local readout mirror left
    /// to agree with the wrong owner.
    #[test]
    fn a_money_pickup_reaches_the_readout_the_hud_reads() {
        for (item_id, amount) in [
            (item_id::MONEY_100, crate::quest_reward::PICKUP_MONEY_100),
            (item_id::MONEY_250, crate::quest_reward::PICKUP_MONEY_250),
            (item_id::MONEY_500, crate::quest_reward::PICKUP_MONEY_500),
            (item_id::MONEY_1000, crate::quest_reward::PICKUP_MONEY_1000),
            (item_id::MONEY_2000, crate::quest_reward::PICKUP_MONEY_2000),
            (item_id::MONEY_5000, crate::quest_reward::PICKUP_MONEY_5000),
            (item_id::MONEY_25, crate::quest_reward::PICKUP_MONEY_25),
            (item_id::MONEY_50, crate::quest_reward::PICKUP_MONEY_50),
            (item_id::MONEY_75, crate::quest_reward::PICKUP_MONEY_75),
        ] {
            let mut state = GameState::new();
            let mut hud = HudTimingState::default();
            let mut world = World::default();
            reset_for_new_game(&mut state, &mut hud, &mut world).unwrap();
            hud.money_notification_frame = 7;
            let before = state.fields.money_balance;

            add_inventory_item(&mut state, &mut hud, &mut world, item_id).unwrap();

            assert_eq!(
                state.fields.money_notification_amount, amount as i32,
                "item {item_id} did not reach the HUD readout"
            );
            assert_eq!(
                isub(state.fields.money_balance as i32, before as i32),
                amount as i32,
                "item {item_id} paid the wrong amount"
            );
            assert!(hud.money_notification_active, "item {item_id}");
            assert_eq!(hud.money_notification_frame, 0, "item {item_id}");
            // Money activates itself on pickup, so it does not stay in the
            // inventory.
            assert!(!has_inventory_item(&state, item_id as i32));
        }
    }

    /// And a non-money pickup leaves all three alone.
    #[test]
    fn an_ordinary_pickup_starts_no_notification() {
        let mut state = GameState::new();
        let mut hud = HudTimingState::default();
        let mut world = World::default();
        reset_for_new_game(&mut state, &mut hud, &mut world).unwrap();
        hud.money_notification_frame = 7;
        state.fields.money_notification_amount = -1;

        add_inventory_item(&mut state, &mut hud, &mut world, item_id::LEATHER_JACKET).unwrap();
        assert_eq!(state.fields.money_notification_amount, -1);
        assert!(!hud.money_notification_active);
        assert_eq!(hud.money_notification_frame, 7);
    }

    #[test]
    fn unmapped_ids_are_ignored() {
        let _ = (
            item_id::MAP_UNLOCK,
            item_id::UNRESOLVED_106,
            item_id::QUEST_ITEM_127,
            item_id::QUEST_ITEM_129,
            item_id::RADIO,
        );
        let state = GameState::new();
        assert!(!has_inventory_item(&state, 999));
    }
}

#[cfg(test)]
mod trade_tests {
    use super::*;

    fn fresh() -> (GameState, HudTimingState, World) {
        let mut state = GameState::new();
        let mut hud = HudTimingState::default();
        let mut world = World::default();
        reset_for_new_game(&mut state, &mut hud, &mut world).unwrap();
        (state, hud, world)
    }

    /// Buying debits the full price and selling credits half of it, so a
    /// round trip through the merchant costs the player half the item.
    #[test]
    fn selling_returns_half_of_what_buying_charged() {
        let (mut state, mut hud, mut world) = fresh();
        state.fields.money_balance = 5000;
        buy_item(&mut state, &mut hud, &mut world, item_id::AK_47).unwrap();
        assert_eq!(state.fields.money_balance, 3500, "1500 debited");
        assert!(has_inventory_item(&state, item_id::AK_47 as i32));

        sell_item(&mut state, &mut hud, &mut world, item_id::AK_47).unwrap();
        assert_eq!(state.fields.money_balance, 4250, "750 credited");
        assert!(!has_inventory_item(&state, item_id::AK_47 as i32));
    }

    /// The debit is refused rather than allowed to go negative, and the item
    /// never lands.
    #[test]
    fn an_unaffordable_purchase_is_refused_outright() {
        let (mut state, mut hud, mut world) = fresh();
        state.fields.money_balance = 100;
        buy_item(&mut state, &mut hud, &mut world, item_id::AK_47).unwrap();
        assert_eq!(state.fields.money_balance, 100, "balance restored");
        assert!(!has_inventory_item(&state, item_id::AK_47 as i32));
    }

    /// An item outside the reviewed 101..=126 range has no case in the switch,
    /// so the balance is untouched -- and the buy still succeeds.
    #[test]
    fn an_unpriced_item_costs_nothing() {
        let (mut state, mut hud, mut world) = fresh();
        state.fields.money_balance = 7;
        buy_item(&mut state, &mut hud, &mut world, item_id::QUEST_ITEM_127).unwrap();
        assert_eq!(state.fields.money_balance, 7);
    }

    /// Accuracy compounds by a tenth of itself; the other two rows step flat.
    /// The guard stops every row once the counts have consumed the level, so
    /// five presses at level one spend exactly one point.
    #[test]
    fn upgrades_stop_once_the_level_is_spent() {
        let (mut state, _hud, _world) = fresh();
        state.fields.player_level = 1;
        for _ in 0..5 {
            upgrade_attribute(&mut state, crate::character_attribute::ACCURACY).unwrap();
        }
        assert_eq!(state.fields.weapon_accuracy_percent, 55, "50 + 50/10, once");
        assert_eq!(state.fields.attribute_upgrade_counts, vec![1, 0, 0]);

        let (mut state, _hud, _world) = fresh();
        state.fields.player_level = 3;
        upgrade_attribute(&mut state, crate::character_attribute::HEALTH).unwrap();
        upgrade_attribute(&mut state, crate::character_attribute::ENDURANCE).unwrap();
        upgrade_attribute(&mut state, crate::character_attribute::ENDURANCE).unwrap();
        upgrade_attribute(&mut state, crate::character_attribute::ENDURANCE).unwrap();
        assert_eq!(state.fields.maximum_health, 110);
        assert_eq!(
            state.fields.maximum_carry_weight_tenths, 450,
            "two of three"
        );
        assert_eq!(state.fields.attribute_upgrade_counts, vec![0, 1, 2]);
    }
}
