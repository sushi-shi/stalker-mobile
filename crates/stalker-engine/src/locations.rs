//! The recovered world-map location model.
//!
//! Seventeen locations (`World.MAX_LOCATIONS`), addressed by the serialized
//! IDs `0..=16`. The mission order (`GameState.mapLocationOrder`) projects
//! thirteen of them onto the journal and the mission text block starting at
//! slot 354. Dialogue actions address locations by the canonical names below;
//! locations absent from the mission order keep a `location-<id>` name.
//!
//! Derived from the reviewed named Java (`MapLocation.java`,
//! `GameState.mapLocationOrder`) with the strict transliteration in
//! `transliteration/crates/stalker-game-xlat/src/map_location.rs` as the
//! executable reference.

use stalker_content::ContentDatabase;

/// `World.MAX_LOCATIONS`.
pub const LOCATION_COUNT: usize = 17;

/// The location a fresh campaign opens in.
///
/// `resetForNewGame` leaves the world uninitialized and the LOAD_LOCATION
/// tail routes the first load to location 0 with the opening narrative
/// pending, which is why the campaign gate's first checkpoint reads
/// "fresh game -> l0s0". Every host that offers a new game starts here, so
/// the value has one owner rather than a literal per frontend.
pub const NEW_GAME_LOCATION: i32 = 0;

/// `MapLocation.MISSION_TEXT_BASE`.
pub const MISSION_TEXT_BASE: i32 = 354;

/// `GameState.mapLocationOrder` — the order missions appear on the map.
pub const MAP_LOCATION_ORDER: [i8; 13] = [3, 4, 2, 5, 6, 8, 7, 10, 12, 11, 13, 14, 15];

/// The camps: the three repeatable locations `commitMapTravelSelection`
/// re-marks on every arrival.
pub const CAMP_LOCATIONS: [i32; 3] = [1, 6, 12];

/// `World.thirdPersonTransitionByLocation` (`{0,0,1,1,0,0,0,0,0,0,1,0,0,0,0,
/// 1,0}` in the N70 bytecode): locations whose sublevel transitions walk the
/// visible third-person player model instead of the first-person camera.
pub const THIRD_PERSON_TRANSITION_BY_LOCATION: [bool; LOCATION_COUNT] = [
    false, false, true, true, false, false, false, false, false, false, true, false, false, false,
    false, true, false,
];

const MISSION_NAMES: [(i32, &str); 13] = [
    (2, "find-artifact-bandits-base"),
    (3, "kill-bandits-forest-road"),
    (4, "find-stalker-in-sewerage"),
    (5, "find-commander-bandits-den"),
    (6, "go-to-stalkers-camp"),
    (7, "find-battery"),
    (8, "cope-with-bandits"),
    (10, "liquidate-scientist-manikovskiy"),
    (11, "arrive-to-exit-point"),
    (12, "find-scientist-assistant-kainazovskiy"),
    (13, "cope-belomor-friends"),
    (14, "find-cd-in-sewerage"),
    (15, "go-to-shelter-second"),
];

/// The canonical dialogue-facing name of a location ID.
pub fn location_name(id: i32) -> String {
    MISSION_NAMES
        .iter()
        .find(|(mission_id, _)| *mission_id == id)
        .map(|(_, name)| (*name).to_owned())
        .unwrap_or_else(|| format!("location-{id}"))
}

/// The location ID a dialogue action's name addresses.
pub fn location_id(name: &str) -> Option<i32> {
    if let Some((id, _)) = MISSION_NAMES.iter().find(|(_, mission)| *mission == name) {
        return Some(*id);
    }
    let id: i32 = name.strip_prefix("location-")?.parse().ok()?;
    (0..LOCATION_COUNT as i32).contains(&id).then_some(id)
}

/// `GameState.mapLocationTextIndex(byte)`: -1 for the four locations absent
/// from the mission order (0, 1, 9, 16).
pub fn map_location_text_index(id: i32) -> i32 {
    MAP_LOCATION_ORDER
        .iter()
        .position(|entry| i32::from(*entry) == id)
        .map(|index| index as i32)
        .unwrap_or(-1)
}

/// `Hud.initializeMapLocationPositions`'s pixel positions of the seventeen
/// map markers, recovered from the `/d` composite table exactly as the
/// original reads them (`compositePartBounds(MAP_LOCATION_MARKERS, part, 0)`).
///
/// `None` when the archive's composite tables cannot supply every marker; the
/// N70 corpus always can.
pub fn map_location_positions(content: &ContentDatabase) -> Option<[[i32; 2]; LOCATION_COUNT]> {
    /// `SpriteId.MAP_LOCATION_MARKERS`.
    const MAP_LOCATION_MARKERS: i32 = 40;
    /// The part index each location reads; index 16 repeats 19.
    const PART_BY_LOCATION: [i32; LOCATION_COUNT] =
        [4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 19];

    let pack = content.asset("d")?;
    let parsed = stalker_formats::data_pack::parse(pack.bytes()).ok()?;
    let sprites = &parsed.sprites;
    let mut positions = [[0i32; 2]; LOCATION_COUNT];
    for (location, part) in PART_BY_LOCATION.iter().enumerate() {
        let bounds = composite_part_bounds(sprites, MAP_LOCATION_MARKERS, *part, 0)?;
        positions[location] = [bounds[0], bounds[1]];
    }
    Some(positions)
}

/// `ResourceManager.compositePartBounds(int, int, int)`, over the imported
/// sprite tables. The recursive branch masks the part reference with `0x7f`,
/// exactly as the original does (see docs/FORMATS.md on the preserved
/// `0x7f`/`0x7fff` discrepancy).
fn composite_part_bounds(
    sprites: &stalker_formats::data_pack::SpriteTable,
    composite_id: i32,
    part_index: i32,
    depth: i32,
) -> Option<[i32; 4]> {
    let start = *sprites
        .group_offsets
        .get(usize::try_from(composite_id).ok()?)?;
    let part_slot = usize::try_from(i32::from(start).checked_add(part_index)?).ok()?;
    let mut nested = [0i32; 4];
    let mut bounds = [
        i32::from(*sprites.composition_x.get(part_slot)?),
        i32::from(*sprites.composition_y.get(part_slot)?),
        0,
        0,
    ];
    let part_end = *sprites.composition_sprite.get(part_slot)?;
    if part_end < 0 {
        nested = composite_part_bounds(sprites, i32::from(part_end) & 127, depth, 0)?;
    } else {
        bounds[2] = i32::from(*sprites.width.get(usize::try_from(part_end).ok()?)?);
        bounds[3] = i32::from(*sprites.height.get(usize::try_from(part_end).ok()?)?);
    }
    bounds[0] = bounds[0].wrapping_add(nested[0]);
    bounds[1] = bounds[1].wrapping_add(nested[1]);
    bounds[2] = bounds[2].wrapping_add(nested[2]);
    bounds[3] = bounds[3].wrapping_add(nested[3]);
    Some(bounds)
}

/// The numeric location a `levels/l<n>` level ID plays.
pub fn location_of_level(level_id: &stalker_content::LevelId) -> i32 {
    level_id
        .as_str()
        .strip_prefix("levels/l")
        .and_then(|digits| digits.parse::<i32>().ok())
        .unwrap_or(0)
}

/// The level ID a fresh campaign opens ([`NEW_GAME_LOCATION`]).
pub fn new_game_level() -> stalker_content::LevelId {
    level_of_location(NEW_GAME_LOCATION).expect("location 0 is a stable level ID")
}

/// The `levels/l<n>` level ID of a numeric location.
pub fn level_of_location(
    id: i32,
) -> Result<stalker_content::LevelId, stalker_content::StableIdError> {
    stalker_content::LevelId::new(format!("levels/l{id}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_for_all_seventeen_locations() {
        for id in 0..LOCATION_COUNT as i32 {
            assert_eq!(location_id(&location_name(id)), Some(id), "location {id}");
        }
        assert_eq!(location_id("kill-bandits-forest-road"), Some(3));
        assert_eq!(location_id("location-16"), Some(16));
        assert_eq!(location_id("location-17"), None);
        assert_eq!(location_id("nowhere"), None);
    }

    /// Four locations are absent from the order table (see the
    /// transliteration's `four_locations_have_no_label_index`).
    #[test]
    fn four_locations_have_no_mission_text_index() {
        let missing: Vec<i32> = (0..LOCATION_COUNT as i32)
            .filter(|id| map_location_text_index(*id) == -1)
            .collect();
        assert_eq!(missing, vec![0, 1, 9, 16]);
        assert_eq!(map_location_text_index(3), 0);
        assert_eq!(map_location_text_index(15), 12);
    }
}
