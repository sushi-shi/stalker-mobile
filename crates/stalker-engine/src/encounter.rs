//! Random encounters on the road between locations.
//!
//! **Accepted port addition.** The recovered campaign travels from location to
//! location with nothing in between: the map screen commits, the destination
//! loads, and the Zone is exactly as safe as the level list says. These are
//! the ambushes that road deserves — a room the player has already fought
//! through once, copied into its own one-section map and restocked with
//! somebody who wants them dead, standing between them and where they were
//! going.
//!
//! Everything here is data. Each map is a one-section copy of a recovered room
//! (`l0s1`, `l3s0`, `l8s0`, `l10s7`, `l7s9`, or `l13s0`), the enemies are
//! recovered archetypes, and the reward is a recovered item; what this module
//! decides is
//! which of each, how often, and where along the confirmed route it interrupts
//! the world-map marker.
//! Cleared with [`crate::GameConfig::random_encounters`], and the roll comes
//! from the campaign's own seeded generator so a replayed seed replays the
//! ambush.

use serde::{Deserialize, Serialize};

use crate::items::EnemyArchetype;
use crate::random::JavaRandom;

/// One dedicated encounter map and the campaign location its copied geometry
/// belongs to. The location keeps the PDA/world-map position meaningful after
/// an ambush; the loaded level itself is always the independent one-section
/// map.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncounterMap {
    /// Repository-owned standalone level number (`l17` through `l21`).
    pub level: i32,
    /// Campaign map marker belonging to the copied source room.
    pub map_location: i32,
}

/// What a location's ambush is stocked with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncounterRoster {
    /// The archetype every enemy starts as: the most experienced of its band,
    /// because an ambush is not where the campaign's weakest wait.
    pub base: crate::items::EnemyArchetype,
    /// What some of them turn out to be instead, and how often.
    pub promoted: Option<crate::items::EnemyArchetype>,
    /// Whether clearing it can leave a reward.
    pub rewards: bool,
}

/// The most enemies any recovered room places, which is how many archetypes a
/// rolled roster carries. A room with fewer simply uses fewer of them.
pub const MAX_ENCOUNTER_ENEMIES: usize = 10;

/// The point at which a planned ambush interrupts one world-map journey.
/// The live map derives its pixel from this fraction; this route remains the
/// sole owner of that position after combat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct EncounterRoute {
    pub origin_location: i32,
    pub destination_location: i32,
    /// A value in `1..=999`: the travelled fraction in thousandths.
    pub fraction_per_mille: u16,
}

impl EncounterRoute {
    /// The exact world-map pixel at which this route is interrupted.
    ///
    /// The route, not the resident copied room or mutable travel animation,
    /// owns this point. Recomputing it when combat ends makes old saves and a
    /// level reload land on the same pixel that initiated the encounter.
    pub fn map_position(
        self,
        positions: &[[i32; 2]; crate::locations::LOCATION_COUNT],
    ) -> Option<[i32; 2]> {
        let origin = *positions.get(usize::try_from(self.origin_location).ok()?)?;
        let destination = *positions.get(usize::try_from(self.destination_location).ok()?)?;
        let fraction = i32::from(self.fraction_per_mille.min(1_000));
        Some([
            origin[0] + ((destination[0] - origin[0]) * fraction) / 1_000,
            origin[1] + ((destination[1] - origin[1]) * fraction) / 1_000,
        ])
    }
}

fn active_encounter_default() -> bool {
    // Saves written before route planning only serialized encounters which
    // were already resident, so a missing field means active, not planned.
    true
}

/// **Legacy save wire only.** The session-owned half of an ambush before the
/// whole plan moved onto the campaign state as [`PlannedAmbush`]. Restore
/// grafts a resident one into the plan; nothing writes this shape anymore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Encounter {
    /// The dedicated one-section map it wears.
    pub map: EncounterMap,
    /// The archetype of each enemy the room places, in placement order.
    pub archetypes: Vec<EnemyArchetype>,
    /// The item clearing it leaves, if any.
    pub reward: Option<crate::items::ItemId>,
    /// Where this encounter lies on the interrupted route. Old saves and
    /// direct encounter fixtures have no route and retain their old meaning.
    #[serde(default)]
    pub route: Option<EncounterRoute>,
    /// False while the map marker is still travelling toward the rolled
    /// fraction; true from the moment the encounter level begins loading.
    #[serde(default = "active_encounter_default")]
    pub active: bool,
}

/// The whole life of one rolled ambush, decided at the moment the journey is
/// confirmed and owned by the campaign state from then on: the room, who
/// waits in it, what clearing it leaves, the exact route point it interrupts,
/// and whether the player is actually standing in it yet.
///
/// One value, one owner. Everything downstream reads it: the marker
/// interruption fires at `route.fraction_per_mille`, the load that follows
/// loads `map.level`, and the clear check runs only while `resident` — the
/// flag flips inside the load itself, so no phase of the ambush can ever be
/// judged against a level that is not the ambush room.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlannedAmbush {
    /// The dedicated one-section map it wears.
    pub map: EncounterMap,
    /// The archetype of each enemy the room places, in placement order.
    pub archetypes: Vec<EnemyArchetype>,
    /// The item clearing it leaves, if any.
    pub reward: Option<crate::items::ItemId>,
    /// The confirmed journey this ambush interrupts, fraction included.
    pub route: EncounterRoute,
    /// False while the marker still rides toward the rolled fraction; true
    /// once the ambush room is the loaded level and its clear check is live.
    pub resident: bool,
}

/// One reward draw from a pool at a percentage. An empty pool short-circuits
/// without touching the generator, so a table that carries no such pool rolls
/// identically to one authored before the pool existed.
fn pick(
    pool: &[crate::items::ItemId],
    percent: i32,
    random: &mut JavaRandom,
) -> Option<crate::items::ItemId> {
    if pool.is_empty() || random.random_int(100) >= percent {
        return None;
    }
    Some(pool[(random.random_int(pool.len() as i32).max(0) as usize).min(pool.len() - 1)])
}

/// Rolls the road from `origin` to `destination`, fraction included.
///
/// Every draw comes from the campaign's own generator, in a fixed order —
/// chance, room, archetypes, then the reward (a rare artifact draw that
/// supersedes the ordinary pool), then fraction — so the ambush is a
/// function of the seed and the journey rather than of when the frame
/// happened to land.
///
/// The map draw excludes any pool room copied from the origin's own level
/// *or from the previously visited one*: walking out of a location — even
/// with one camp hop in between — straight into a copy of a room the
/// player was just in reads as the same level again, not as an ambush on
/// the road. Older déjà vu stays possible; back-to-back never is.
/// (Destinations need no such filter — the three ambushed roads end at
/// locations 1, 6, and 12, and no pool room is copied from any of them.)
pub fn plan(
    data: &crate::data::EncounterData,
    origin: i32,
    previous: i32,
    destination: i32,
    enemy_count: usize,
    random: &mut JavaRandom,
) -> Option<PlannedAmbush> {
    let roster = data.roster_for(destination)?;
    if random.random_int(100) >= data.chance_percent {
        return None;
    }
    let maps: Vec<EncounterMap> = data
        .maps
        .iter()
        .copied()
        .filter(|map| map.map_location != origin && map.map_location != previous)
        .collect();
    let map = maps[(random.random_int(maps.len() as i32).max(0) as usize).min(maps.len() - 1)];
    let archetypes = (0..enemy_count)
        .map(|_| match roster.promoted {
            Some(promoted) if random.random_int(100) < data.promotion_percent => promoted,
            _ => roster.base,
        })
        .collect();
    // The road reward, only where the roster grants loot. A rare artifact is
    // drawn first and supersedes the ordinary pool; the two draws are
    // independent, so the artifact chance is flat. An empty pool draws
    // nothing and consumes no roll, so a table without artifacts rolls
    // exactly as it did before the pool existed.
    let reward = roster
        .rewards
        .then(|| {
            pick(&data.artifact_rewards, data.artifact_percent, random)
                .or_else(|| pick(&data.rewards, data.reward_percent, random))
        })
        .flatten();
    Some(PlannedAmbush {
        map,
        archetypes,
        reward,
        route: EncounterRoute {
            origin_location: origin,
            destination_location: destination,
            fraction_per_mille: random.random_int(999) as u16 + 1,
        },
        resident: false,
    })
}

#[cfg(test)]
mod tests {
    use super::EncounterRoute;

    #[test]
    fn the_route_owns_the_encounter_map_pixel() {
        let mut positions = [[0, 0]; crate::locations::LOCATION_COUNT];
        positions[3] = [20, 100];
        positions[6] = [220, 40];

        assert_eq!(
            EncounterRoute {
                origin_location: 3,
                destination_location: 6,
                fraction_per_mille: 375,
            }
            .map_position(&positions),
            Some([95, 78]),
        );
        assert_eq!(
            EncounterRoute {
                origin_location: -1,
                destination_location: 6,
                fraction_per_mille: 375,
            }
            .map_position(&positions),
            None,
        );
    }

    /// The back-to-back exclusion: a journey may never be ambushed in a
    /// copy of the origin's level or of the previously visited one, while
    /// older rooms stay in the pool. l18 copies location 3.
    #[test]
    fn the_draw_never_deals_a_back_to_back_room() {
        use super::plan;
        use crate::JavaRandom;
        let data = crate::data::GameData::shipped();
        let encounters = data.encounters().expect("the shipped set has ambushes");
        let mut fresh_draws = 0;
        for seed in 0..20_000i64 {
            let mut random = JavaRandom::new(seed);
            if let Some(ambush) = plan(encounters, 1, 3, 6, 3, &mut random) {
                assert_ne!(
                    ambush.map.level, 18,
                    "the previous location's copy must be excluded"
                );
                assert_eq!(ambush.route.origin_location, 1);
                assert_eq!(ambush.route.destination_location, 6);
                assert!((1..=999).contains(&ambush.route.fraction_per_mille));
                assert!(!ambush.resident, "a fresh plan is still riding");
            }
            let mut random = JavaRandom::new(seed);
            if let Some(ambush) = plan(encounters, 1, -1, 6, 3, &mut random) {
                if ambush.map.level == 18 {
                    fresh_draws += 1;
                }
            }
        }
        assert!(
            fresh_draws > 0,
            "with no previous location the l3 copy stays in the pool"
        );
    }

    /// A rewarding road can leave a rare artifact instead of a pool item.
    /// Every reward comes from one of the two authored pools, the artifact
    /// is drawn from the artifact pool, and it is genuinely rare (the flat
    /// 1% is far below the pool reward's share).
    #[test]
    fn a_rewarding_road_can_leave_a_rare_artifact() {
        use super::plan;
        use crate::JavaRandom;
        let data = crate::data::GameData::shipped();
        let encounters = data.encounters().expect("the shipped set has ambushes");
        let artifact_pool: Vec<_> = encounters.artifact_rewards.clone();
        let item_pool: Vec<_> = encounters.rewards.clone();
        assert!(
            !artifact_pool.is_empty() && encounters.artifact_percent > 0,
            "the shipped set carries an artifact pool and chance"
        );

        let mut ambushes = 0;
        let mut artifacts = 0;
        let mut pool_rewards = 0;
        for seed in 0..40_000i64 {
            let mut random = JavaRandom::new(seed);
            // Destination 6 rewards; origin 3 keeps its own copy out of the pool.
            let Some(ambush) = plan(encounters, 3, -1, 6, 3, &mut random) else {
                continue;
            };
            ambushes += 1;
            let Some(reward) = ambush.reward else {
                continue;
            };
            if artifact_pool.contains(&reward) {
                artifacts += 1;
            } else {
                assert!(
                    item_pool.contains(&reward),
                    "reward {reward:?} belongs to neither authored pool"
                );
                pool_rewards += 1;
            }
        }
        assert!(ambushes > 0, "the road was ambushed at least once");
        assert!(artifacts > 0, "a rare artifact dropped over the sweep");
        assert!(
            artifacts * 5 < pool_rewards,
            "the artifact ({artifacts}) is far rarer than the pool reward ({pool_rewards})"
        );
    }

    /// The gauntlet grants nothing — not even the rare artifact — because its
    /// roster carries no rewards flag; both draws are gated on it.
    #[test]
    fn the_gauntlet_never_leaves_an_artifact() {
        use super::plan;
        use crate::JavaRandom;
        let data = crate::data::GameData::shipped();
        let encounters = data.encounters().expect("the shipped set has ambushes");
        for seed in 0..40_000i64 {
            let mut random = JavaRandom::new(seed);
            if let Some(ambush) = plan(encounters, 10, -1, 12, 3, &mut random) {
                assert_eq!(ambush.reward, None, "the gauntlet leaves nothing");
            }
        }
    }
}
