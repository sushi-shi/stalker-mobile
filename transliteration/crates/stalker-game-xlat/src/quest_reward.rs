//! `QuestReward` constants from the recovered N70 baseline.
//!
//! Java owns each balance value once on `QuestReward`.  Keep the same single
//! owner here: dialogue, travel, combat, and inventory must reference these
//! declarations instead of copying their numeric values into local tables.

pub const FENCE_RADIO_DEAL_XP: i16 = 70;
pub const HOSE_CD_DELIVERY_MONEY: i16 = 2000;
pub const MANIKOVSKIY_ASSIGNMENT_XP: i16 = 400;

pub const MISSION_FOREST_ROAD_XP: i16 = 20;
pub const MISSION_SEWERAGE_STALKER_XP: i16 = 90;
pub const MISSION_BANDIT_BASE_XP: i16 = 40;
pub const MISSION_BANDIT_DEN_XP: i16 = 110;
pub const MISSION_COPE_BANDITS_XP: i16 = 25;
pub const MISSION_BATTERY_XP: i16 = 155;
pub const MISSION_LIQUIDATE_MANIKOVSKIY_XP: i16 = 250;
pub const MISSION_EXIT_POINT_XP: i16 = 32;
pub const MISSION_BELOMOR_FRIENDS_XP: i16 = 135;
pub const MISSION_SEWERAGE_CD_XP: i16 = 330;
pub const MISSION_SECOND_GROUP_SHELTER_XP: i16 = 375;

pub const KILL_BANDIT_TIER_0_XP: i16 = 1;
pub const KILL_BANDIT_TIER_1_XP: i16 = 3;
pub const KILL_KILLER_TIER_1_XP: i16 = 5;
pub const KILL_KILLER_TIER_2_XP: i16 = 7;
pub const KILL_TIER_10_XP: i16 = 10;
pub const KILL_STALKER_TIER_1_XP: i16 = 8;
pub const KILL_STALKER_TIER_3_XP: i16 = 12;
pub const KILL_SOLDIER_TIER_2_XP: i16 = 14;
pub const KILL_SOLDIER_TIER_3_XP: i16 = 16;
pub const KILL_NO_REWARD_XP: i16 = 0;

pub const PICKUP_MONEY_25: i16 = 25;
pub const PICKUP_MONEY_50: i16 = 50;
pub const PICKUP_MONEY_75: i16 = 75;
pub const PICKUP_MONEY_100: i16 = 100;
pub const PICKUP_MONEY_250: i16 = 250;
pub const PICKUP_MONEY_500: i16 = 500;
pub const PICKUP_MONEY_1000: i16 = 1000;
pub const PICKUP_MONEY_2000: i16 = 2000;
pub const PICKUP_MONEY_5000: i16 = 5000;
