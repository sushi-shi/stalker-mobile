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

/// One rolled ambush: where it happens and who is waiting.
///
/// Its route records the interrupted destination but never resumes it by
/// itself: clearing the room restores the map at the fractional route point,
/// and the player confirms the protected continuation.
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

/// Rolls the road from `origin` to `destination`.
///
/// Every draw comes from the campaign's own generator, in a fixed order, so
/// the ambush is a function of the seed and the journey rather than of when
/// the frame happened to land.
///
/// The map draw excludes any pool room copied from the origin's own level
/// *or from the previously visited one*: walking out of a location — even
/// with one camp hop in between — straight into a copy of a room the
/// player was just in reads as the same level again, not as an ambush on
/// the road. Older déjà vu stays possible; back-to-back never is.
/// (Destinations need no such filter — the three ambushed roads end at
/// locations 1, 6, and 12, and no pool room is copied from any of them.)
pub fn roll(
    data: &crate::data::EncounterData,
    origin: i32,
    previous: i32,
    destination: i32,
    enemy_count: usize,
    random: &mut JavaRandom,
) -> Option<Encounter> {
    let roster = data.roster_for(destination)?;
    if random.random_int(100) >= data.chance_percent {
        return None;
    }
    Some(populate(
        data,
        origin,
        previous,
        roster,
        enemy_count,
        random,
    ))
}

fn populate(
    data: &crate::data::EncounterData,
    origin: i32,
    previous: i32,
    roster: EncounterRoster,
    enemy_count: usize,
    random: &mut JavaRandom,
) -> Encounter {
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
    let reward = (roster.rewards && random.random_int(100) < data.reward_percent).then(|| {
        data.rewards[(random.random_int(data.rewards.len() as i32).max(0) as usize)
            .min(data.rewards.len() - 1)]
    });
    Encounter {
        map,
        archetypes,
        reward,
        route: None,
        active: false,
    }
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
        use super::roll;
        use crate::JavaRandom;
        let data = crate::data::GameData::shipped();
        let encounters = data.encounters().expect("the shipped set has ambushes");
        let mut fresh_draws = 0;
        for seed in 0..20_000i64 {
            let mut random = JavaRandom::new(seed);
            if let Some(encounter) = roll(encounters, 1, 3, 6, 3, &mut random) {
                assert_ne!(
                    encounter.map.level, 18,
                    "the previous location's copy must be excluded"
                );
            }
            let mut random = JavaRandom::new(seed);
            if let Some(encounter) = roll(encounters, 1, -1, 6, 3, &mut random) {
                if encounter.map.level == 18 {
                    fresh_draws += 1;
                }
            }
        }
        assert!(
            fresh_draws > 0,
            "with no previous location the l3 copy stays in the pool"
        );
    }
}
