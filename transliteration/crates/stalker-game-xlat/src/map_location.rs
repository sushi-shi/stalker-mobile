//! Canonical `MapLocation` constants from the reviewed Java reconstruction.
//!
//! Keeping these in one module prevents the mission order, text projection and
//! travel code from carrying independent numeric copies of the same IDs.

pub const MISSION_TEXT_BASE: i32 = 354;

pub const KILL_BANDITS_FOREST_ROAD_3: i8 = 3;
pub const FIND_STALKER_IN_SEWERAGE_4: i8 = 4;
pub const FIND_ARTIFACT_BANDITS_BASE_2: i8 = 2;
pub const FIND_COMMANDER_BANDITS_DEN_5: i8 = 5;
pub const GO_TO_STALKERS_CAMP_6: i8 = 6;
pub const COPE_WITH_BANDITS_8: i8 = 8;
pub const FIND_BATTERY_7: i8 = 7;
pub const LIQUIDATE_SCIENTIST_MANIKOVSKIY_10: i8 = 10;
pub const FIND_SCIENTIST_ASSISTANT_KAINAZOVSKIY_12: i8 = 12;
pub const ARRIVE_TO_EXIT_POINT_11: i8 = 11;
pub const COPE_BELOMOR_FRIENDS_13: i8 = 13;
pub const FIND_CD_IN_SEWERAGE_14: i8 = 14;
pub const GO_TO_SHELTER_SECOND_15: i8 = 15;

pub const COUNT: usize = 13;

/// `MapLocation.missionTextId(int)`.
pub fn mission_text_id(order_index: i32) -> i16 {
    stalker_jvm::math::iadd(MISSION_TEXT_BASE, order_index) as i16
}
