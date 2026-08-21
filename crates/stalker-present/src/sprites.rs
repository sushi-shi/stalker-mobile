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
    draw_sprite_with_extra_rot90(surface, pack, sprite_id, x, y, anchor, false);
}

/// Draws one sprite-table entry after one additional clockwise quarter-turn.
///
/// The extra turn is composed with the entry's authored MIDP transform. This
/// is used by the recovered inventory's horizontal armor thumbnails; callers
/// that need the authored orientation continue through [`draw_sprite`].
pub fn draw_sprite_rotated_90(
    surface: &mut Surface,
    pack: &ChromePack,
    sprite_id: i32,
    x: i32,
    y: i32,
    anchor: i32,
) {
    draw_sprite_with_extra_rot90(surface, pack, sprite_id, x, y, anchor, true);
}

fn draw_sprite_with_extra_rot90(
    surface: &mut Surface,
    pack: &ChromePack,
    sprite_id: i32,
    x: i32,
    y: i32,
    anchor: i32,
    extra_rot90: bool,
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
    let transform = if extra_rot90 {
        // `Sprite.TRANS_ROT90` applied after the stored transform. The table
        // is the complete eight-element MIDP transform group.
        [5, 4, 7, 6, 2, 3, 0, 1]
            .get(transform as usize)
            .copied()
            .unwrap_or(5)
    } else {
        transform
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

/// Draws a composite after one clockwise quarter-turn around its recovered
/// first-sprite extent. Inventory item composites in the N70 authority pack
/// are single zero-offset parts, but the recursion and part placement remain
/// correct for nested/multipart records as well.
pub fn draw_composite_rotated_90(
    surface: &mut Surface,
    pack: &ChromePack,
    composite_id: i32,
    x: i32,
    y: i32,
) {
    draw_composite_rotated_90_with_height(
        surface,
        pack,
        composite_id,
        x,
        y,
        composite_rendered_height(pack, composite_id),
    );
}

fn draw_composite_rotated_90_with_height(
    surface: &mut Surface,
    pack: &ChromePack,
    composite_id: i32,
    x: i32,
    y: i32,
    composite_height: i32,
) {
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
        let dx = i32::from(dx);
        let dy = i32::from(dy);
        if reference < 0 {
            let nested = i32::from(reference) & 0x7fff;
            let nested_height = composite_rendered_height(pack, nested);
            draw_composite_rotated_90_with_height(
                surface,
                pack,
                nested,
                x + composite_height - dy - nested_height,
                y + dx,
                nested_height,
            );
        } else {
            let sprite = i32::from(reference);
            let rendered_height = sprite_rendered_size(pack, sprite).1;
            draw_sprite_rotated_90(
                surface,
                pack,
                sprite,
                x + composite_height - dy - rendered_height,
                y + dx,
                0,
            );
        }
    }
}

fn sprite_rendered_size(pack: &ChromePack, sprite_id: i32) -> (i32, i32) {
    let sprites = &pack.data.sprites;
    let index = sprite_id.max(0) as usize;
    let width = sprites
        .width
        .get(index)
        .copied()
        .map(i32::from)
        .unwrap_or(0);
    let height = sprites
        .height
        .get(index)
        .copied()
        .map(i32::from)
        .unwrap_or(0);
    match sprites.transforms.get(index).copied().unwrap_or(0) {
        4..=7 => (height, width),
        _ => (width, height),
    }
}

fn composite_rendered_height(pack: &ChromePack, composite_id: i32) -> i32 {
    composite_first_sprite(pack, composite_id)
        .map(|sprite| sprite_rendered_size(pack, sprite).1)
        .unwrap_or(0)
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
    composite_first_sprite_from_data(&pack.data, composite_id)
        .and_then(|sprite| pack.data.sprites.height.get(sprite.max(0) as usize))
        .map(|height| i32::from(*height))
        .unwrap_or(0)
}

fn composite_first_sprite(pack: &ChromePack, composite_id: i32) -> Option<i32> {
    composite_first_sprite_from_data(&pack.data, composite_id)
}

/// The first sprite referenced by a composite, usable by format exhibits that
/// have the original `d` pack but do not need to decode the complete chrome
/// asset set.
pub fn composite_first_sprite_from_data(
    data: &stalker_formats::data_pack::DataPack,
    composite_id: i32,
) -> Option<i32> {
    let sprites = &data.sprites;
    let start = *sprites.group_offsets.get(composite_id.max(0) as usize)?;
    let reference = *sprites.composition_sprite.get(start.max(0) as usize)?;
    Some(i32::from(reference))
}

/// `ResourceManager.compositeHeight` from a parsed `d` pack alone.
pub fn composite_height_from_data(
    data: &stalker_formats::data_pack::DataPack,
    composite_id: i32,
) -> i32 {
    composite_first_sprite_from_data(data, composite_id)
        .and_then(|sprite| data.sprites.height.get(sprite.max(0) as usize))
        .map_or(0, |height| i32::from(*height))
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
    /// The strip outline the carousel selection box is height-clamped
    /// against (`drawSelectionOutline`).
    pub const ITEM_SELECTION_OUTLINE: i32 = 32;
    pub const DIALOGUE_SPEAKER_AREA: i32 = 34;
    pub const EQUIPMENT_BACKGROUND: i32 = 37;
    /// The equipment screen's slot-anchor panel: parts 0..13 are the seven
    /// equipped-item anchors (even = position, odd = opposite corner),
    /// 15..18 the description bounds, 19/20/21 the readout anchors.
    pub const EQUIPMENT_SLOT_PANEL: i32 = 38;
    pub const WORLD_MAP: i32 = 39;
    pub const MAP_LOCATION_MARKERS: i32 = 40;
    /// The character screen's background panel; part 5 nests the
    /// experience-bar composite whose parts 8..10 size the fill.
    pub const CHARACTER_PANEL: i32 = 41;
    /// The character screen's row anchors: 0 level, 2..7 the attribute
    /// label/value pairs, 12 points, 13 weight, 14..18 the stat runs.
    pub const CHARACTER_STAT_ROWS: i32 = 42;
    pub const CONTENT_FRAME: i32 = 43;
    pub const LIST_FRAME: i32 = 44;
    /// `ItemTransferScreen`'s background panel.
    pub const TRANSFER_PANEL: i32 = 45;
    /// The transfer screen's anchor panel: parts 2..5 the description
    /// bounds, 6 the weight label, 7 the item weight, 10 the carried weight.
    pub const TRANSFER_COUNTERPARTY: i32 = 46;
    /// `TradeScreen`'s background panel.
    pub const TRADE_PANEL: i32 = 47;
    /// The shared inventory panel whose parts 14/15 bound the player item
    /// strip and 0/1 the counterparty's (`initializeSharedWidgets`); it also
    /// carries the trade screen's description bounds and readout anchors.
    pub const INVENTORY_PANEL: i32 = 48;
    pub const DIALOG_FRAME: i32 = 49;
    /// The recovered `ИНФО` caption both exchange screens stamp over their
    /// panel. Localized play replaces it with active-language bitmap text.
    pub const TRANSFER_WEIGHT_READOUT: i32 = 81;
    /// The recovered `ОБЫСК` caption. Localized play replaces it.
    pub const TRANSFER_ACTION_ROW: i32 = 90;
    /// The recovered `ТОРГОВЛЯ` caption. Localized play replaces it.
    pub const TRADE_PRICE_READOUT: i32 = 95;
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
    /// The amber digit set `numberSpriteIds` selects for non-negative
    /// values (sprites 94..=103) and its sign glyph 145.
    pub const POSITIVE_DIGIT_FIRST: i32 = 94;
    pub const POSITIVE_SIGN: i32 = 145;
    /// The second digit set for negative values (146..=155) and its sign
    /// glyph 158.
    pub const NEGATIVE_DIGIT_FIRST: i32 = 146;
    pub const NEGATIVE_SIGN: i32 = 158;
    /// The money-unit glyph every money run overwrites its trailing slot
    /// with (the literal `105` in the equipment and trade bodies).
    pub const MONEY_UNIT_GLYPH: i32 = 105;
    /// The percent-style unit glyphs of the character stat runs.
    pub const STAT_POSITIVE_GLYPH: i32 = 104;
    pub const STAT_NEGATIVE_GLYPH: i32 = 156;
}

/// `BitmapFont.numberSpriteIds(int, boolean)`: digits as amber sprite ids.
/// A negative value selects the second ten-sprite set outright, so the sign
/// is carried by the digit artwork. The run is one slot longer than its
/// digits (two with `use_alternate_set`, whose extra leading slot holds the
/// sign sprite); the trailing slot is left zero for the caller to overwrite
/// with its unit marker, which every call site does.
pub fn number_sprite_ids(value: i32, use_alternate_set: bool) -> Vec<i16> {
    let (digit_first, sign) = if value < 0 {
        (
            sprite_id::NEGATIVE_DIGIT_FIRST as i16,
            sprite_id::NEGATIVE_SIGN as i16,
        )
    } else {
        (
            sprite_id::POSITIVE_DIGIT_FIRST as i16,
            sprite_id::POSITIVE_SIGN as i16,
        )
    };
    let mut digits = Vec::new();
    let mut remaining = value.unsigned_abs();
    loop {
        digits.push(digit_first + (remaining % 10) as i16);
        remaining /= 10;
        if remaining == 0 {
            break;
        }
    }
    digits.reverse();
    let lead = usize::from(use_alternate_set);
    let mut run = vec![0i16; digits.len() + lead + 1];
    run[lead..lead + digits.len()].copy_from_slice(&digits);
    if use_alternate_set {
        run[0] = sign;
    }
    run
}

/// `SpriteRunAnchor` — the three anchors `drawSpriteRun` switches on. The
/// anchor is also passed through to every `drawSprite`, so it positions each
/// sprite as well as selecting the run's direction.
pub mod sprite_run_anchor {
    /// Centre the run horizontally on the supplied x.
    pub const HORIZONTAL_CENTER: i32 = 3;
    /// Lay the run out rightwards from the supplied x.
    pub const LEFT: i32 = 6;
    /// Lay the run out leftwards, ending at the supplied x.
    pub const RIGHT: i32 = 10;
}

/// `BitmapFont.drawSpriteRun(short[], int, int, int)`: three physically
/// separate loops, one per anchor, all laying sprites edge to edge with one
/// pixel between them. An empty run draws nothing (Java indexes slot 0 and
/// throws; unreachable — `number_sprite_ids` always returns at least two).
pub fn draw_sprite_run(
    surface: &mut Surface,
    pack: &ChromePack,
    sprite_ids: &[i16],
    x: i32,
    y: i32,
    anchor: i32,
) {
    let Some((&first, _)) = sprite_ids.split_first() else {
        return;
    };
    match anchor {
        sprite_run_anchor::HORIZONTAL_CENTER => {
            let total_width: i32 = sprite_ids
                .iter()
                .map(|&sprite| sprite_width(pack, i32::from(sprite)))
                .sum();
            let mut pen_x = x - total_width / 2;
            draw_sprite(surface, pack, i32::from(first), pen_x, y, anchor);
            for slot in 1..sprite_ids.len() {
                pen_x += sprite_width(pack, i32::from(sprite_ids[slot - 1])) + 1;
                draw_sprite(surface, pack, i32::from(sprite_ids[slot]), pen_x, y, anchor);
            }
        }
        sprite_run_anchor::LEFT => {
            let mut pen_x = x;
            draw_sprite(surface, pack, i32::from(first), pen_x, y, anchor);
            for slot in 1..sprite_ids.len() {
                pen_x += sprite_width(pack, i32::from(sprite_ids[slot - 1])) + 1;
                draw_sprite(surface, pack, i32::from(sprite_ids[slot]), pen_x, y, anchor);
            }
        }
        sprite_run_anchor::RIGHT => {
            let mut pen_x = x;
            draw_sprite(
                surface,
                pack,
                i32::from(sprite_ids[sprite_ids.len() - 1]),
                pen_x,
                y,
                anchor,
            );
            for slot in (0..sprite_ids.len().saturating_sub(1)).rev() {
                pen_x -= sprite_width(pack, i32::from(sprite_ids[slot + 1])) + 1;
                draw_sprite(surface, pack, i32::from(sprite_ids[slot]), pen_x, y, anchor);
            }
        }
        _ => {}
    }
}
