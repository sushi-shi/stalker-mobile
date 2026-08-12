//! Transliterated from `java/src/main/java/defpackage/GameState.java`
//! (original `g.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! The 184 static fields and their initialisers are generated into
//! [`crate::game_state_fields`] rather than transcribed by hand; the handful the
//! generator cannot express, and every method, live here.
//!
//! `GameState` has **zero `javax` imports** in the recovered tree, so it is the
//! largest directly portable unit in the game.

use crate::game_state_fields::GameStateFields;
use crate::item_type::ItemType;
use stalker_jvm::{java_array_ref, JavaResult};

/// `GameState.ArmorStats` -- the reviewed replacement for each original
/// four-short armour stat table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArmorStats {
    bullet_defense_percent: i16,
    radiation_defense_percent: i16,
    anomaly_defense_percent: i16,
    price: i16,
}

impl ArmorStats {
    /// `private ArmorStats(int, int, int, int)` -- the four arguments are `int`
    /// and each is narrowed to `short` on the way into the record.
    pub const fn new(bullet: i16, radiation: i16, anomaly: i16, price: i16) -> Self {
        Self {
            bullet_defense_percent: bullet,
            radiation_defense_percent: radiation,
            anomaly_defense_percent: anomaly,
            price,
        }
    }

    pub const fn bullet_defense_percent(&self) -> i16 {
        self.bullet_defense_percent
    }

    pub const fn radiation_defense_percent(&self) -> i16 {
        self.radiation_defense_percent
    }

    pub const fn anomaly_defense_percent(&self) -> i16 {
        self.anomaly_defense_percent
    }

    pub const fn price(&self) -> i16 {
        self.price
    }
}

/// The six `static final ArmorStats` owners, verbatim from
/// `GameState.java:194..216`.
pub const LEATHER_JACKET_STATS: ArmorStats = ArmorStats::new(10, 0, 10, 200);
pub const CHAIN_ARMOR_JACKET_STATS: ArmorStats = ArmorStats::new(15, 0, 0, 400);
pub const MERCENARY_OVERALLS_STATS: ArmorStats = ArmorStats::new(25, 5, 5, 850);
pub const SEVA_FLAK_JACKET_STATS: ArmorStats = ArmorStats::new(45, 20, 30, 3000);
pub const STALKER_OVERALLS_STATS: ArmorStats = ArmorStats::new(30, 15, 20, 1200);
pub const ECOLOGIST_SSP_99_STATS: ArmorStats = ArmorStats::new(20, 80, 90, 4000);

/// `mapLocationOrder` -- the order missions appear on the world map. The
/// recovered source names each entry through `MapLocation`; the values are the
/// serialized location IDs.
pub const MAP_LOCATION_ORDER: [i8; crate::map_location::COUNT] = [
    crate::map_location::KILL_BANDITS_FOREST_ROAD_3,
    crate::map_location::FIND_STALKER_IN_SEWERAGE_4,
    crate::map_location::FIND_ARTIFACT_BANDITS_BASE_2,
    crate::map_location::FIND_COMMANDER_BANDITS_DEN_5,
    crate::map_location::GO_TO_STALKERS_CAMP_6,
    crate::map_location::COPE_WITH_BANDITS_8,
    crate::map_location::FIND_BATTERY_7,
    crate::map_location::LIQUIDATE_SCIENTIST_MANIKOVSKIY_10,
    crate::map_location::FIND_SCIENTIST_ASSISTANT_KAINAZOVSKIY_12,
    crate::map_location::ARRIVE_TO_EXIT_POINT_11,
    crate::map_location::COPE_BELOMOR_FRIENDS_13,
    crate::map_location::FIND_CD_IN_SEWERAGE_14,
    crate::map_location::GO_TO_SHELTER_SECOND_15,
];

/// `GameState`'s statics, plus the members the field generator cannot express.
#[derive(Debug, Clone, PartialEq)]
pub struct GameState {
    pub fields: GameStateFields,
    /// `currentHealth = maximumHealth` -- initialised from another field, so it
    /// cannot be a literal in the generated block.
    pub current_health: i16,
    pub map_location_order: [i8; crate::map_location::COUNT],
}

impl Default for GameState {
    fn default() -> Self {
        let fields = GameStateFields::default();
        Self {
            current_health: fields.maximum_health,
            fields,
            map_location_order: MAP_LOCATION_ORDER,
        }
    }
}

impl GameState {
    pub fn new() -> Self {
        Self::default()
    }
}

/// `clearInteractionIndicator()`.
///
/// The Java method owns this write even though the field itself belongs to
/// `Hud`.  Keep the method as a real production call-graph node instead of
/// inlining the assignment into its sole caller.
pub fn clear_interaction_indicator(interaction_lock_visible: &mut bool) {
    *interaction_lock_visible = false;
}

/// `itemWeightTenths(ItemType)`, in tenths of a kilogram.
///
/// `null` -- an ID outside the reviewed 101..=126 range -- weighs nothing, and
/// so does `MOONLIGHT`, which the original lists explicitly rather than letting
/// it fall through to the default.
pub fn item_weight_tenths(item_type: Option<ItemType>) -> i16 {
    let Some(item_type) = item_type else {
        return 0;
    };
    match item_type {
        ItemType::FieldFirstAidKit => 5,
        ItemType::MilitaryFirstAidKit => 10,
        ItemType::AntiRadiationComplex => 3,
        ItemType::Unresolved104 => 4,
        ItemType::Unresolved105 => 12,
        ItemType::Unresolved106 => 3,
        ItemType::Aks74uMagazine => 3,
        ItemType::GrozaOc14Magazine => 4,
        ItemType::EnfieldL85sMagazine => 3,
        ItemType::LeatherJacket => 30,
        ItemType::ChainArmorJacket => 45,
        ItemType::MercenaryOveralls => 70,
        ItemType::SevaFlakJacket => 50,
        ItemType::StalkerOveralls => 110,
        ItemType::EcologistSsp99 => 80,
        ItemType::Fort12Pistol => 10,
        ItemType::Ak47 => 36,
        ItemType::GrozaOc14 => 25,
        ItemType::EnfieldL85s => 50,
        ItemType::Jellyfish
        | ItemType::Fireball
        | ItemType::Crystal
        | ItemType::Flash
        | ItemType::Battery
        | ItemType::Hollow => 5,
        ItemType::Moonlight => 0,
    }
}

/// `itemWeightTenths(short)` -- the raw serialized-ID boundary retained for
/// save-format compatibility.
pub fn item_weight_tenths_raw(raw_item_type: i16) -> i16 {
    item_weight_tenths(ItemType::from_raw_id(raw_item_type))
}

/// `itemPrice(ItemType)`.
///
/// Armour prices delegate to the `ArmorStats` records rather than repeating the
/// numbers, which is how the reviewed reconstruction removed one of the two
/// duplicate price tables the original carries.
pub fn item_price(item_type: Option<ItemType>) -> i16 {
    let Some(item_type) = item_type else {
        return 0;
    };
    match item_type {
        ItemType::FieldFirstAidKit => 100,
        ItemType::MilitaryFirstAidKit => 250,
        ItemType::AntiRadiationComplex => 250,
        ItemType::Unresolved104 => 50,
        ItemType::Unresolved105 => 350,
        ItemType::Unresolved106 => 0,
        ItemType::Aks74uMagazine => 60,
        ItemType::GrozaOc14Magazine => 50,
        ItemType::EnfieldL85sMagazine => 140,
        ItemType::LeatherJacket => LEATHER_JACKET_STATS.price(),
        ItemType::ChainArmorJacket => CHAIN_ARMOR_JACKET_STATS.price(),
        ItemType::MercenaryOveralls => MERCENARY_OVERALLS_STATS.price(),
        ItemType::SevaFlakJacket => SEVA_FLAK_JACKET_STATS.price(),
        ItemType::StalkerOveralls => STALKER_OVERALLS_STATS.price(),
        ItemType::EcologistSsp99 => ECOLOGIST_SSP_99_STATS.price(),
        ItemType::Fort12Pistol => 0,
        ItemType::Ak47 => 1500,
        ItemType::GrozaOc14 => 1000,
        ItemType::EnfieldL85s => 2000,
        ItemType::Jellyfish => 400,
        ItemType::Fireball => 500,
        ItemType::Crystal => 750,
        ItemType::Flash => 450,
        ItemType::Moonlight => 600,
        ItemType::Battery => 800,
        ItemType::Hollow => 500,
    }
}

/// `itemPrice(short)` -- the raw serialized-ID boundary.
pub fn item_price_raw(raw_item_type: i16) -> i16 {
    item_price(ItemType::from_raw_id(raw_item_type))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_ids_weigh_and_cost_nothing() {
        assert_eq!(item_weight_tenths_raw(0), 0);
        assert_eq!(item_weight_tenths_raw(100), 0);
        assert_eq!(item_price_raw(127), 0);
    }

    #[test]
    fn armour_prices_come_from_the_stat_records() {
        assert_eq!(item_price(Some(ItemType::SevaFlakJacket)), 3000);
        assert_eq!(item_price(Some(ItemType::EcologistSsp99)), 4000);
        assert_eq!(
            item_price(Some(ItemType::LeatherJacket)),
            LEATHER_JACKET_STATS.price()
        );
    }

    #[test]
    fn health_starts_at_the_maximum() {
        let state = GameState::new();
        assert_eq!(state.current_health, state.fields.maximum_health);
        assert_eq!(state.fields.maximum_health, 100);
    }

    #[test]
    fn map_location_order_is_the_recovered_mission_sequence() {
        assert_eq!(MAP_LOCATION_ORDER.len(), 13);
        assert_eq!(MAP_LOCATION_ORDER[0], 3);
        assert_eq!(MAP_LOCATION_ORDER[12], 15);
    }
}

/// `updatePlayerLevelFromExperience()`.
///
/// **Preserved defect.** Every band raises the level with `Math.max`, except
/// the last: at 1230 or more experience the original applies
/// `Math.min(10, playerLevel)`, which *lowers* the level toward 10 instead of
/// raising it. A player who reaches 1230 at level 9 stays at level 9, so level
/// 10 is unreachable through this path.
///
/// Below 150 experience no band matches at all, so the level is left untouched
/// rather than reset to 1.
pub fn update_player_level_from_experience(state: &mut GameState) {
    if state.fields.experience_points as i32 >= 150 && (state.fields.experience_points as i32) < 210
    {
        state.fields.player_level =
            stalker_jvm::math::imax(2, state.fields.player_level as i32) as i16;
        return;
    }
    if state.fields.experience_points as i32 >= 210 && (state.fields.experience_points as i32) < 290
    {
        state.fields.player_level =
            stalker_jvm::math::imax(3, state.fields.player_level as i32) as i16;
        return;
    }
    if state.fields.experience_points as i32 >= 290 && (state.fields.experience_points as i32) < 390
    {
        state.fields.player_level =
            stalker_jvm::math::imax(4, state.fields.player_level as i32) as i16;
        return;
    }
    if state.fields.experience_points as i32 >= 390 && (state.fields.experience_points as i32) < 530
    {
        state.fields.player_level =
            stalker_jvm::math::imax(5, state.fields.player_level as i32) as i16;
        return;
    }
    if state.fields.experience_points as i32 >= 530 && (state.fields.experience_points as i32) < 670
    {
        state.fields.player_level =
            stalker_jvm::math::imax(6, state.fields.player_level as i32) as i16;
        return;
    }
    if state.fields.experience_points as i32 >= 670 && (state.fields.experience_points as i32) < 810
    {
        state.fields.player_level =
            stalker_jvm::math::imax(7, state.fields.player_level as i32) as i16;
        return;
    }
    if state.fields.experience_points as i32 >= 810
        && (state.fields.experience_points as i32) < 1010
    {
        state.fields.player_level =
            stalker_jvm::math::imax(8, state.fields.player_level as i32) as i16;
        return;
    }
    if state.fields.experience_points as i32 >= 1010
        && (state.fields.experience_points as i32) < 1230
    {
        state.fields.player_level =
            stalker_jvm::math::imax(9, state.fields.player_level as i32) as i16;
    } else if state.fields.experience_points as i32 >= 1230 {
        state.fields.player_level =
            stalker_jvm::math::imin(10, state.fields.player_level as i32) as i16;
    }
}

#[cfg(test)]
mod progression_tests {
    use super::*;

    #[test]
    fn levels_rise_with_experience_bands() {
        let mut state = GameState::new();
        for (experience, expected) in [
            (0i16, 1i16),
            (149, 1),
            (150, 2),
            (209, 2),
            (210, 3),
            (390, 5),
            (809, 7),
            (810, 8),
            (1009, 8),
            (1010, 9),
        ] {
            state.fields.player_level = 1;
            state.fields.experience_points = experience;
            update_player_level_from_experience(&mut state);
            assert_eq!(
                state.fields.player_level, expected,
                "experience {experience}"
            );
        }
    }

    /// The top band caps *downward*, so crossing 1230 does not promote anyone.
    #[test]
    fn level_ten_is_unreachable_through_experience() {
        let mut state = GameState::new();
        state.fields.player_level = 9;
        state.fields.experience_points = 5000;
        update_player_level_from_experience(&mut state);
        assert_eq!(state.fields.player_level, 9, "min() cannot raise a level");

        // And a level above ten would be pulled down to ten.
        state.fields.player_level = 12;
        update_player_level_from_experience(&mut state);
        assert_eq!(state.fields.player_level, 10);
    }

    /// Below the first band nothing matches, so the level is left alone rather
    /// than reset.
    #[test]
    fn a_low_experience_total_leaves_the_level_untouched() {
        let mut state = GameState::new();
        state.fields.player_level = 7;
        state.fields.experience_points = 10;
        update_player_level_from_experience(&mut state);
        assert_eq!(state.fields.player_level, 7);
    }
}

/// `World.indexOfByte(byte, byte[])`.
///
/// A linear scan returning -1 when absent. The counter is a `byte`: after
/// index 127 it wraps to -128, the length test remains false, and Java throws
/// on the negative array access. Every retail caller supplies a much shorter
/// table, but the helper preserves that failure rather than treating -128 as
/// an out-of-range unsigned sentinel.
pub fn index_of_byte(value: i8, values: &[i8]) -> JavaResult<i8> {
    let mut scan: i8 = 0;
    loop {
        let index = scan;
        if index as i32 >= values.len() as i32 {
            return Ok(-1);
        }
        if value == *java_array_ref(values, index as i32)? {
            return Ok(index);
        }
        scan = index.wrapping_add(1);
    }
}

/// `GameState.mapLocationTextIndex(byte)`.
///
/// The label text id is this index plus 354. Locations absent from
/// `mapLocationOrder` return -1, and `Hud.drawMapLocationLabel` then draws
/// nothing at all unless the location is 0 or a camp.
pub fn map_location_text_index(state: &GameState, location_id: i8) -> i8 {
    index_of_byte(location_id, &state.map_location_order)
        .expect("mapLocationOrder has Java's fixed 13 entries")
}

#[cfg(test)]
mod map_index_tests {
    use super::*;

    #[test]
    fn an_absent_value_yields_minus_one() {
        assert_eq!(index_of_byte(9, &[1, 2, 3]).unwrap(), -1);
        assert_eq!(index_of_byte(2, &[1, 2, 3]).unwrap(), 1);
        assert_eq!(index_of_byte(1, &[]).unwrap(), -1);
    }

    /// Four locations are absent from the order table. Location 0 draws its
    /// own label and location 1 is a camp, so only 9 and 16 end up drawing
    /// nothing at all in `Hud.drawMapLocationLabel`.
    #[test]
    fn four_locations_have_no_label_index() {
        let state = GameState::new();
        let missing: Vec<i8> = (0..17i8)
            .filter(|location| map_location_text_index(&state, *location) == -1)
            .collect();
        assert_eq!(missing, vec![0, 1, 9, 16]);
    }
}
