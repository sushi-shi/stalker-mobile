//! The PDA map: the level as the museum sees it, with the rooms the player
//! has not stood in left out.
//!
//! **Accepted port addition.** The recovered game has no map of a location at
//! all — the world map screen travels between locations, and inside one there
//! is nothing but the room you are in. Players get lost in the underground
//! mazes, where one corridor is the next; this is the answer to that, and it
//! is deliberately not a minimap that is always on screen. It is a thing you
//! carry, open, and read.
//!
//! Nothing here draws geometry. The picture and the room each pixel belongs to
//! are rendered once at export time from one camera
//! (`stalker-play-export`'s PDA map pass), so this file only composites: it
//! keeps a pixel when its room has been visited, and puts the player where the
//! same camera's projection says they stand.

use std::collections::BTreeMap;

use serde::Deserialize;
use stalker_content::ContentDatabase;

use crate::surface::{ChromeImage, Surface};

/// The pixels of one level's map, as exported.
#[derive(Debug, Clone)]
pub struct PdaMap {
    /// The rendered picture.
    pub picture: ChromeImage,
    /// The room owning each pixel, one byte per pixel, [`PdaMap::NO_ROOM`]
    /// where no room does.
    pub rooms: Vec<u8>,
    /// The camera that rendered both, column-major.
    pub view_projection: [f32; 16],
}

/// What one level's export recorded about its camera.
#[derive(Debug, Clone, Deserialize)]
struct PdaMapCamera {
    width: u32,
    height: u32,
    view_projection: [f32; 16],
}

impl PdaMap {
    /// The room byte for a pixel no room owns.
    pub const NO_ROOM: u8 = u8::MAX;

    /// Where the player stands on this map, in its own pixels.
    ///
    /// `None` when the position is behind the export camera, which for an
    /// overview framing means it is not on the picture.
    pub fn locate(&self, world: [f32; 3]) -> Option<(f32, f32)> {
        stalker_scene::project_to_image(
            &self.view_projection,
            self.picture.width,
            self.picture.height,
            world,
        )
    }

    /// How far past its own edges the map may be pushed, as a fraction of the
    /// window: the far edge can travel to the middle of the screen and stops
    /// there, so the corners of a level are reachable without the picture
    /// being able to wander off into the empty field.
    const OVERSCROLL_DIVISOR: i32 = 2;

    /// The lowest and highest top-left corner the window may take, in map
    /// pixels — the range every pan is clamped to.
    ///
    /// A window larger than the map on an axis still has a range: the map
    /// centres at rest and the overscroll is measured from there, which keeps
    /// a small map draggable instead of pinned.
    pub fn origin_bounds(&self, window: (u32, u32)) -> ((i32, i32), (i32, i32)) {
        let axis = |map: u32, window: u32| -> (i32, i32) {
            let slack = window as i32 / Self::OVERSCROLL_DIVISOR;
            if map <= window {
                let centred = (map as i32 - window as i32) / 2;
                (centred - slack, centred + slack)
            } else {
                (-slack, (map - window) as i32 + slack)
            }
        };
        let (low_x, high_x) = axis(self.picture.width, window.0);
        let (low_y, high_y) = axis(self.picture.height, window.1);
        ((low_x, low_y), (high_x, high_y))
    }

    /// The window's top-left corner, kept within [`PdaMap::origin_bounds`].
    pub fn clamp_origin(&self, origin: (i32, i32), window: (u32, u32)) -> (i32, i32) {
        let ((low_x, low_y), (high_x, high_y)) = self.origin_bounds(window);
        (origin.0.clamp(low_x, high_x), origin.1.clamp(low_y, high_y))
    }

    /// How much the player knows about the room owning a pixel.
    fn knowledge(&self, index: usize, rooms: &[RoomKnowledge]) -> RoomKnowledge {
        match self.rooms.get(index).copied() {
            Some(Self::NO_ROOM) | None => RoomKnowledge::Unknown,
            Some(room) => rooms
                .get(usize::from(room))
                .copied()
                .unwrap_or(RoomKnowledge::Unknown),
        }
    }
}

/// Every exported level map, loaded from the content the game is running.
///
/// The maps are keyed by the level member name (`l7`), which is how the
/// exported manifest names them and how a [`stalker_content::LevelId`] ends.
#[derive(Debug, Clone, Default)]
pub struct PdaMaps {
    maps: BTreeMap<String, PdaMap>,
}

impl PdaMaps {
    /// Reads whichever maps the content ships. Content without the export —
    /// a raw archive, or a tree built before the maps existed — simply has no
    /// map for any level, and the PDA stays inert.
    pub fn from_content(content: &ContentDatabase) -> Self {
        Self::from_assets(&|name| content.asset(name).map(|asset| asset.bytes().to_vec()))
    }

    /// The same, resolving members through the caller's own asset lookup —
    /// the one [`crate::pack::ChromePack::load`] is given.
    pub fn from_assets(asset: &dyn Fn(&str) -> Option<Vec<u8>>) -> Self {
        let Some(manifest) = asset("pda-maps.json") else {
            return Self::default();
        };
        let Ok(cameras) = serde_json::from_slice::<BTreeMap<String, PdaMapCamera>>(&manifest)
        else {
            return Self::default();
        };
        let mut maps = BTreeMap::new();
        for (level, camera) in cameras {
            let picture = asset(&format!("pda-map-{level}.png"))
                .and_then(|bytes| ChromeImage::decode_png(&bytes).ok());
            let rooms = asset(&format!("pda-rooms-{level}.png"))
                .and_then(|bytes| ChromeImage::decode_png(&bytes).ok());
            let (Some(picture), Some(rooms)) = (picture, rooms) else {
                continue;
            };
            // The room map is a grey image: every channel carries the index.
            let rooms: Vec<u8> = rooms.rgba.chunks_exact(4).map(|pixel| pixel[0]).collect();
            if picture.width != camera.width
                || picture.height != camera.height
                || rooms.len() != (camera.width * camera.height) as usize
            {
                continue;
            }
            maps.insert(
                level,
                PdaMap {
                    picture,
                    rooms,
                    view_projection: camera.view_projection,
                },
            );
        }
        Self { maps }
    }

    /// The map of one level, if the export covers it. The open-air locations
    /// deliberately have none: they are read from their skyline.
    pub fn level(&self, level: &stalker_content::LevelId) -> Option<&PdaMap> {
        self.maps.get(level.as_str().rsplit('/').next()?)
    }

    pub fn is_empty(&self) -> bool {
        self.maps.is_empty()
    }
}

/// How much a room is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RoomKnowledge {
    /// Never stood in, and no door the player has reached leads there.
    Unknown,
    /// A door the player has stood beside leads here, and that is all they
    /// know: something is through there, but not what.
    Sensed,
    /// Walked.
    Walked,
}

/// Everything one PDA screen draws.
#[derive(Debug, Clone, Copy)]
pub struct PdaFrame<'a> {
    /// How much of each room of this level the player knows.
    pub rooms: &'a [RoomKnowledge],
    /// Where the player is standing, in level coordinates.
    pub camera: [f32; 3],
    /// The window onto the map, in map pixels: its top-left corner.
    pub origin: (i32, i32),
    /// The window's size, in map pixels.
    pub window: (u32, u32),
}

/// The colour an unvisited room leaves behind: the recovered chrome's own
/// ground, so unknown space reads as nothing rather than as a fog.
const EMPTY: u32 = 0xff_00_00_00;

/// The player mark.
const PLAYER: u32 = 0xff_e0_20_20;

/// Draws the map into a surface, top-left aligned at `(x, y)`.
///
/// Only rooms in `frame.visited` are painted, so what a player sees is the
/// shape of what they have walked. The mark goes on last, whatever it lands
/// on: it is the one thing that must never be hidden by the picture.
pub fn draw_map(surface: &mut Surface, map: &PdaMap, x: i32, y: i32, frame: PdaFrame<'_>) {
    let (window_width, window_height) = frame.window;
    let (origin_x, origin_y) = map.clamp_origin(frame.origin, frame.window);
    for row in 0..window_height {
        for column in 0..window_width {
            let map_x = origin_x + column as i32;
            let map_y = origin_y + row as i32;
            let colour = if map_x < 0
                || map_y < 0
                || map_x >= map.picture.width as i32
                || map_y >= map.picture.height as i32
            {
                EMPTY
            } else {
                let index = (map_y as u32 * map.picture.width + map_x as u32) as usize;
                let offset = index * 4;
                let pixel = &map.picture.rgba[offset..offset + 4];
                let percent = match map.knowledge(index, frame.rooms) {
                    RoomKnowledge::Walked => MAP_BRIGHTNESS,
                    // A shape without its detail: enough to see the level
                    // continues through that door, not enough to read it.
                    RoomKnowledge::Sensed => SENSED_BRIGHTNESS,
                    RoomKnowledge::Unknown => 0,
                };
                if percent == 0 {
                    EMPTY
                } else {
                    0xff00_0000
                        | (u32::from(lift(pixel[0], percent)) << 16)
                        | (u32::from(lift(pixel[1], percent)) << 8)
                        | u32::from(lift(pixel[2], percent))
                }
            };
            surface.set_color(colour);
            surface.fill_rect(x + column as i32, y + row as i32, 1, 1);
        }
    }
    if let Some((mark_x, mark_y)) = map.locate(frame.camera) {
        let (mark_x, mark_y) = (mark_x as i32 - origin_x, mark_y as i32 - origin_y);
        if (0..window_width as i32).contains(&mark_x) && (0..window_height as i32).contains(&mark_y)
        {
            draw_player_mark(surface, x + mark_x, y + mark_y);
        }
    }
}

/// Brightens one channel of the render for reading.
///
/// The underground levels are lit as the game lights them, which is to say
/// barely: dropped straight onto the black field of an unvisited map they are
/// a smudge. This is a viewing adjustment, not a recovered colour — the museum
/// exhibits and the game itself still show the rooms as they are lit.
fn lift(channel: u8, percent: u32) -> u8 {
    ((u32::from(channel) * percent) / 100).min(255) as u8
}

/// How much brighter a walked room is drawn than the render, as a percentage.
const MAP_BRIGHTNESS: u32 = 150;

/// And a sensed one: dark enough to read as a glow rather than as a room,
/// bright enough to say there is something there.
const SENSED_BRIGHTNESS: u32 = 22;

/// A cross with two-pixel arms, which reads at 176x208 where a single pixel
/// does not and a filled square swallows the corridor under it.
fn draw_player_mark(surface: &mut Surface, x: i32, y: i32) {
    surface.set_color(PLAYER);
    for (dx, dy) in [
        (0, 0),
        (-1, 0),
        (1, 0),
        (0, -1),
        (0, 1),
        (-2, 0),
        (2, 0),
        (0, -2),
        (0, 2),
        (-1, -1),
        (1, -1),
        (-1, 1),
        (1, 1),
    ] {
        surface.fill_rect(x + dx, y + dy, 1, 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(width: u32, height: u32) -> PdaMap {
        PdaMap {
            picture: ChromeImage {
                width,
                height,
                rgba: vec![0; (width * height * 4) as usize],
            },
            rooms: vec![PdaMap::NO_ROOM; (width * height) as usize],
            view_projection: [0.0; 16],
        }
    }

    #[test]
    fn the_window_may_be_pushed_half_a_screen_past_the_map() {
        let map = map(300, 300);
        let window = (150, 150);
        let ((low_x, low_y), (high_x, high_y)) = map.origin_bounds(window);
        assert_eq!((low_x, low_y), (-75, -75));
        assert_eq!((high_x, high_y), (225, 225));
        // Which is exactly what the clamp answers, so a pan that walks past
        // the edge stops at a corner the draw can honour rather than
        // accumulating an offset nothing shows.
        assert_eq!(map.clamp_origin((1_000, -1_000), window), (225, -75));
    }

    #[test]
    fn a_map_smaller_than_the_window_still_pans_from_its_centre() {
        let map = map(100, 100);
        let window = (150, 150);
        assert_eq!(map.clamp_origin((0, 0), window), (0, 0));
        assert_eq!(map.origin_bounds(window), ((-100, -100), (50, 50)));
        assert_eq!(map.clamp_origin((500, 500), window), (50, 50));
    }
}
