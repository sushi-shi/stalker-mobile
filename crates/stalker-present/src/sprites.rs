//! `ResourceManager`'s sprite and composite drawing over the shared surface.
//!
//! The `d` pack stores a flat sprite table (atlas image slot, source
//! rectangle, MIDP transform) and a composite table grouping sprites into
//! laid-out panels. Part references with the sign bit set nest another
//! composite; the recovered bounds helper masks only seven bits — a preserved
//! defect distinct from the drawing recursion's `& 0x7fff`.

use crate::pack::ChromePack;
use crate::surface::Surface;

/// `SpriteId.MISSING`.
pub const MISSING_SPRITE: i32 = -2;

/// `ResourceManager.spriteWidth`.
pub fn sprite_width(pack: &ChromePack, sprite_id: i32) -> i32 {
    if sprite_id == MISSING_SPRITE {
        return 0;
    }
    pack.data
        .sprites
        .width
        .get(sprite_id.max(0) as usize)
        .copied()
        .map(i32::from)
        .unwrap_or(0)
}

/// `ResourceManager.spriteHeight`.
pub fn sprite_height(pack: &ChromePack, sprite_id: i32) -> i32 {
    if sprite_id == MISSING_SPRITE {
        return 0;
    }
    pack.data
        .sprites
        .height
        .get(sprite_id.max(0) as usize)
        .copied()
        .map(i32::from)
        .unwrap_or(0)
}

/// `ResourceManager.drawSprite`: one sprite-table entry through its atlas
/// image, source rectangle, and stored transform.
pub fn draw_sprite(
    surface: &mut Surface,
    pack: &ChromePack,
    sprite_id: i32,
    x: i32,
    y: i32,
    anchor: i32,
) {
    if sprite_id == MISSING_SPRITE || sprite_id < 0 {
        return;
    }
    let sprites = &pack.data.sprites;
    let index = sprite_id as usize;
    let (Some(&image_slot), Some(&sx), Some(&sy), Some(&width), Some(&height), Some(&transform)) = (
        sprites.image_indices.get(index),
        sprites.source_x.get(index),
        sprites.source_y.get(index),
        sprites.width.get(index),
        sprites.height.get(index),
        sprites.transforms.get(index),
    ) else {
        return;
    };
    let Some(image) = pack.image(image_slot.max(0) as usize) else {
        return;
    };
    surface.draw_region(
        image,
        i32::from(sx),
        i32::from(sy),
        i32::from(width),
        i32::from(height),
        transform,
        x,
        y,
        anchor,
    );
}

/// `ResourceManager.drawCompositeSprite`: draws every part of a composite,
/// recursing into nested composites through `reference & 0x7fff`.
pub fn draw_composite(surface: &mut Surface, pack: &ChromePack, composite_id: i32, x: i32, y: i32) {
    let sprites = &pack.data.sprites;
    let Some(&start) = sprites.group_offsets.get(composite_id.max(0) as usize) else {
        return;
    };
    let Some(&end) = sprites.group_offsets.get(composite_id.max(0) as usize + 1) else {
        return;
    };
    for part_slot in start..end {
        let slot = part_slot.max(0) as usize;
        let (Some(&reference), Some(&dx), Some(&dy)) = (
            sprites.composition_sprite.get(slot),
            sprites.composition_x.get(slot),
            sprites.composition_y.get(slot),
        ) else {
            continue;
        };
        if reference < 0 {
            draw_composite(
                surface,
                pack,
                i32::from(reference) & 0x7fff,
                x + i32::from(dx),
                y + i32::from(dy),
            );
        } else {
            draw_sprite(
                surface,
                pack,
                i32::from(reference),
                x + i32::from(dx),
                y + i32::from(dy),
                0,
            );
        }
    }
}

/// `ResourceManager.compositeWidth`, including the original's 35-pixel
/// fallback when the lookup chain throws.
pub fn composite_width(pack: &ChromePack, composite_id: i32) -> i32 {
    composite_first_sprite(pack, composite_id)
        .map(|sprite| sprite_width(pack, sprite))
        .unwrap_or(35)
}

/// `ResourceManager.compositeHeight`. The original has no fallback here; a
/// missing record measures zero instead of throwing.
pub fn composite_height(pack: &ChromePack, composite_id: i32) -> i32 {
    composite_first_sprite(pack, composite_id)
        .map(|sprite| sprite_height(pack, sprite))
        .unwrap_or(0)
}

fn composite_first_sprite(pack: &ChromePack, composite_id: i32) -> Option<i32> {
    let sprites = &pack.data.sprites;
    let start = *sprites.group_offsets.get(composite_id.max(0) as usize)?;
    let reference = *sprites.composition_sprite.get(start.max(0) as usize)?;
    Some(i32::from(reference))
}

/// `ResourceManager.compositePartBounds`: `[x, y, width, height]` of one part.
/// Nested references mask only seven bits, exactly as the original bounds
/// helper does (unlike the drawing recursion's `& 0x7fff`).
pub fn composite_part_bounds(
    pack: &ChromePack,
    composite_id: i32,
    part_index: i32,
    depth: i32,
) -> [i32; 4] {
    let sprites = &pack.data.sprites;
    let Some(&start) = sprites.group_offsets.get(composite_id.max(0) as usize) else {
        return [0; 4];
    };
    let slot = (i32::from(start) + part_index).max(0) as usize;
    let (Some(&dx), Some(&dy), Some(&reference)) = (
        sprites.composition_x.get(slot),
        sprites.composition_y.get(slot),
        sprites.composition_sprite.get(slot),
    ) else {
        return [0; 4];
    };
    let mut nested = [0; 4];
    let mut bounds = [i32::from(dx), i32::from(dy), 0, 0];
    if reference < 0 {
        nested = composite_part_bounds(pack, i32::from(reference) & 127, depth, 0);
    } else {
        bounds[2] = sprite_width(pack, i32::from(reference));
        bounds[3] = sprite_height(pack, i32::from(reference));
    }
    for axis in 0..4 {
        bounds[axis] += nested[axis];
    }
    bounds
}

/// `ResourceManager.compositePartX`.
pub fn composite_part_x(pack: &ChromePack, composite_id: i32, part_index: i32) -> i32 {
    let sprites = &pack.data.sprites;
    sprites
        .group_offsets
        .get(composite_id.max(0) as usize)
        .and_then(|&start| {
            sprites
                .composition_x
                .get((i32::from(start) + part_index).max(0) as usize)
        })
        .copied()
        .map(i32::from)
        .unwrap_or(0)
}

/// `ResourceManager.compositePartY`.
pub fn composite_part_y(pack: &ChromePack, composite_id: i32, part_index: i32) -> i32 {
    let sprites = &pack.data.sprites;
    sprites
        .group_offsets
        .get(composite_id.max(0) as usize)
        .and_then(|&start| {
            sprites
                .composition_y
                .get((i32::from(start) + part_index).max(0) as usize)
        })
        .copied()
        .map(i32::from)
        .unwrap_or(0)
}

/// The composite ids the recovered presentation draws (`SpriteId`).
pub mod composite_id {
    pub const DIALOGUE_PANEL: i32 = 1;
    pub const SOFT_KEY_BAR: i32 = 7;
    pub const WEAPON_READOUT: i32 = 8;
    pub const HEALTH_OVERLAY: i32 = 10;
    pub const RADIATION_BAR: i32 = 11;
    pub const BOTTOM_HUD: i32 = 12;
    pub const DIALOGUE_SPEAKER_AREA: i32 = 34;
    pub const EQUIPMENT_BACKGROUND: i32 = 37;
    pub const WORLD_MAP: i32 = 39;
    pub const MAP_LOCATION_MARKERS: i32 = 40;
    pub const CONTENT_FRAME: i32 = 43;
    pub const LIST_FRAME: i32 = 44;
    pub const DIALOG_FRAME: i32 = 49;
}

/// The flat sprite ids the recovered presentation draws (`SpriteId`).
pub mod sprite_id {
    pub const MAP_MARKER_UNVISITED: i32 = 57;
    pub const MAP_MARKER_CURRENT: i32 = 58;
    pub const MAP_TRAVEL_MARKER: i32 = 60;
    /// The strip `FramedScreen.render` stamps at (2, 187) for the settings
    /// and save-slot screens.
    pub const SETTINGS_ROW_MARKER: i32 = 22;
    /// The animated list cursor frames 131..=137 (`renderSelectionCursor`).
    pub const LIST_CURSOR_FIRST: i32 = 131;
    pub const LIST_CURSOR_LAST: i32 = 137;
}
