//! The recovered inventory (equipment) and character screens.
//!
//! Ported draw-for-draw from the reviewed named Java (`InventoryController`,
//! `EquipmentScreen`, `CharacterScreen`, `ItemCarousel`,
//! `ScrollableTextScreen`) with N70 bytecode as authority and the strict
//! transliteration (`transliteration/crates/stalker-game-xlat/src/
//! inventory_screens.rs`, `item_carousel.rs`, `scrollable_text.rs`) as the
//! behavioral reference. The engine remains the single gameplay owner: the
//! screens read the public snapshot (`inventory_order`, equipped slots,
//! attribute counts) and route the equip toggle and attribute upgrade back
//! through [`crate::screens::ChromeAction`]s.
//!
//! Scope: the pause-menu Equipment (context 3) and Character (context 5)
//! screens, plus the item-transfer (6) and trade (7) exchange screens the
//! world opens on an interaction. The four share one carousel implementation
//! and one description panel, exactly as `initializeSharedWidgets` builds
//! them.
//!
//! Ownership splits with the engine, which is the single gameplay owner:
//! - The equipment screen has no engine state, so its carousel cursor and
//!   item count live here. Opening the screen starts at zero; an in-screen
//!   item mutation relatches the same cursor and clamps it only if the list
//!   shrank past that slot.
//! - The exchange screens are engine modes: `ShopState` owns both cursors,
//!   both counts, the active panel, and every item movement. This side owns
//!   only the pixel scroll offsets the engine deliberately does not model,
//!   and steps them with the recovered arithmetic against the engine's
//!   cursor.
//!
//! Known divergences (documented, not hidden):
//! - Where the original would throw mid-paint (`drawCompositeSprite(-2)` on
//!   an unmapped item sprite, indexing an empty inventory), the port skips
//!   the draw instead. Both cases are unreachable with recovered content:
//!   every grantable item id maps, and slot 0 holds the unremovable pistol.
//! - The equip toggle's carousel re-activation (`activate((byte) 1)`) runs
//!   at the next chrome entry (input or paint) instead of synchronously
//!   inside the key handler; no paint can occur in between, so the pixels
//!   cannot differ.
//! - That post-toggle re-activation preserves the selected occurrence instead
//!   of reproducing the recovered reset to zero. Sorting and equipment
//!   mutations resolve its stable ID to the fresh slot before using the same
//!   shared carousel relatch as exchange mutations. The relatch retains the
//!   pixel viewport wherever it remains valid, independently of list growth
//!   after the visible run, while still keeping the selected item on-screen.
//! - Exchange Up/Down (including browser wheel input) walks counterparty
//!   stock followed by player inventory instead of blindly toggling panels.
//! - Carousel items occupy whole cells in the panel's eight-pixel grid. The
//!   recovered code packed sprites by their raw widths, which made every
//!   non-multiple width push the following item off the artwork's cell lines.
//!   The right anchor includes one terminal grid line, so scrolling uses only
//!   the complete eight-pixel cells before it and cannot change grid phase.
//!   A carousel selection covers the selected item's complete grid-cell span:
//!   a three-cell weapon therefore gets a three-by-two-cell outline. Armor is
//!   quarter-turned in carousel rows and reserves the same three-by-two-cell
//!   footprint, while its equipped-slot portrait stays upright. The recovered
//!   player's two-pixel shift moves the complete carousel rectangle: item
//!   clip and outline retain its full height and one Y origin.
//! - Item-information rows retain localized legacy wording but use Help's
//!   authored-row spacing and hanging continuation indent. Complete numeric
//!   tokens use the highlight face; atlas-cell numbers never stand in for
//!   that classification because some Cyrillic letters share digit cells.

use stalker_engine::items::{
    item_class, item_weight_tenths, weapon_slot, InventorySlotAction, ItemClass, ItemId,
};
use stalker_engine::{items::InventoryItem, GameSnapshot, GameplayState, ShopScreen, ShopState};
use stalker_formats::text::CodePage;

use crate::hud;
use crate::pack::ChromePack;
use crate::sprites::{
    composite_height, composite_id, composite_part_bounds, composite_part_x, composite_part_y,
    composite_width, draw_composite, draw_composite_rotated_90, draw_sprite_run, number_sprite_ids,
    sprite_id, sprite_run_anchor,
};
use crate::surface::Surface;
use crate::text::{
    concat_glyphs, draw_glyph_run, draw_text, glyph_advance, tenths_decimal_glyphs,
    text_glyphs_signed, unsigned_decimal_glyphs, DECIMAL_POINT_GLYPH, NEWLINE_GLYPH, SPACE_GLYPH,
};
use crate::{FAITHFUL_LOGICAL_HEIGHT as HEIGHT_U32, FAITHFUL_LOGICAL_WIDTH as WIDTH_U32};

const WIDTH: i32 = WIDTH_U32 as i32;
const HEIGHT: i32 = HEIGHT_U32 as i32;

type InventoryLabel = for<'a> fn(&'a stalker_content::InventoryLabels) -> &'a str;

fn inventory_label_glyphs(pack: &ChromePack, label: InventoryLabel) -> Option<Vec<i8>> {
    pack.language()
        .and_then(|language| pack.encode(label(&language.inventory)).ok())
}

/// The recovered N70 chrome spells these captions with five-pixel sprite
/// groups, so changing only the text/font language leaves Russian words on
/// screen. A language tree replaces each caption with the active face at one
/// consistent height; a raw research archive with no tree retains its exact
/// recovered composite.
fn draw_inventory_caption(
    surface: &mut Surface,
    pack: &ChromePack,
    recovered_composite: crate::sprites::CompositeId,
    label: InventoryLabel,
    x: i32,
    y: i32,
) {
    if let Some(glyphs) = inventory_label_glyphs(pack, label) {
        draw_glyph_run(surface, pack.font(0), &glyphs, x, y, 0);
    } else {
        draw_composite(surface, pack, recovered_composite, 0, 0);
    }
}

/// `CarouselContext.EQUIPMENT` — the one carousel context the chrome
/// constructs. The static's boot value is 0 (no context), which is what
/// [`crate::screens::PlayChrome`] seeds its owned copy with.
pub const CAROUSEL_CONTEXT_EQUIPMENT: i32 = 1;

/// `graphics.setColor(1106120)` — the unequipped selection outline.
pub const SELECTION_OUTLINE_COLOR: u32 = 1_106_120;

/// `graphics.setColor(15637809)` — the equipped selection outline, the same
/// amber the framed chrome uses.
pub const EQUIPPED_OUTLINE_COLOR: u32 = 15_637_809;

/// `EquipmentSlot.COUNT` and the panel's anchor pair count.
const EQUIPMENT_SLOT_COUNT: usize = 7;
const PANEL_ANCHOR_COUNT: usize = 14;

/// Horizontal pitch painted into both inventory-panel item strips.
const INVENTORY_GRID_CELL_WIDTH: i32 = 8;

/// `itemSpriteId(ItemType)`: item raw id -> composite sprite id. An item
/// with no match (and `UNRESOLVED_105` explicitly) maps to `SpriteId.MISSING`
/// (-2).
pub fn item_sprite_id(raw_item_id: ItemId) -> crate::sprites::CompositeId {
    let ItemId(raw_item_id) = raw_item_id;
    crate::sprites::CompositeId(match raw_item_id {
        101 => 73, // FIELD_FIRST_AID_KIT
        102 => 74, // MILITARY_FIRST_AID_KIT
        103 => 65, // ANTI_RADIATION_COMPLEX
        104 => 58, // FLASHLIGHT
        105 => -2, // UNRESOLVED_105 -> MISSING
        106 => 57, // UNRESOLVED_106
        107 => 54, // AKS_74U_MAGAZINE
        108 => 55, // GROZA_OC_14_MAGAZINE
        109 => 56, // ENFIELD_L85S_MAGAZINE
        110 => 61, // LEATHER_JACKET
        111 => 63, // CHAIN_ARMOR_JACKET
        112 => 64, // MERCENARY_OVERALLS
        113 => 62, // SEVA_FLAK_JACKET
        114 => 59, // STALKER_OVERALLS
        115 => 60, // ECOLOGIST_SSP_99
        116 => 53, // FORT_12_PISTOL
        117 => 50, // AK_47
        118 => 51, // GROZA_OC_14
        119 => 52, // ENFIELD_L85S
        120 => 71, // JELLYFISH
        121 => 67, // FIREBALL
        122 => 70, // CRYSTAL
        123 => 69, // FLASH
        124 => 68, // MOONLIGHT
        125 => 66, // BATTERY
        126 => 72, // HOLLOW
        _ => -2,
    })
}

/// `EquipmentScreen.itemDescriptionTextId(short)`: a bare offset from the
/// first item record (`FIELD_FIRST_AID_SET_311`) with no range check.
pub fn item_description_text_id(raw_item_id: ItemId) -> i32 {
    311 + (i32::from(raw_item_id.0) - 101)
}

/// `ResourceManager.compositeWidth(itemSpriteId(short))` — the width lookup
/// every carousel movement performs, including the recovered 35-pixel
/// fallback for the MISSING sentinel.
pub(crate) fn item_width(pack: &ChromePack, raw_item_id: ItemId) -> i32 {
    let sprite = item_sprite_id(raw_item_id);
    if sprite.0 < 0 {
        return 35;
    }
    composite_width(pack, sprite)
}

/// Width reserved by an item in the panel grid. Wide weapons span several
/// cells; smaller supplies still receive enough complete cells to contain
/// their sprite without shifting every item that follows off-grid.
fn item_span_width(pack: &ChromePack, raw_item_id: ItemId) -> i32 {
    if item_class(raw_item_id) == ItemClass::Armor {
        INVENTORY_GRID_CELL_WIDTH * 3
    } else {
        grid_span_width(item_width(pack, raw_item_id))
    }
}

fn grid_span_width(sprite_width: i32) -> i32 {
    let sprite_width = sprite_width.max(1);
    ((sprite_width + INVENTORY_GRID_CELL_WIDTH - 1) / INVENTORY_GRID_CELL_WIDTH)
        * INVENTORY_GRID_CELL_WIDTH
}

/// Centers a painted extent horizontally inside its grid extent. An odd spare
/// pixel goes on the leading side so a sprite cannot retain the old left bias.
fn centered_item_horizontal_offset(container_extent: i32, item_extent: i32) -> i32 {
    let difference = container_extent - item_extent;
    if difference > 0 {
        (difference + 1) / 2
    } else {
        difference / 2
    }
}

/// Centers vertically on the upper pixel for odd differences. That is the
/// visually balanced integer position for this top-left-origin artwork and
/// keeps both small and oversized sprites one pixel above truncation-to-zero.
fn centered_item_vertical_offset(container_extent: i32, item_extent: i32) -> i32 {
    (container_extent - item_extent).div_euclid(2)
}

fn item_height(pack: &ChromePack, raw_item_id: ItemId) -> i32 {
    let sprite = item_sprite_id(raw_item_id);
    if sprite.0 < 0 {
        // The original's compositeHeight(-2) throws; unreachable with
        // recovered content, measured as zero here.
        return 0;
    }
    composite_height(pack, sprite)
}

/// The one item-placement rule for carousel cells and equipped slots. The
/// caller supplies the relevant artwork bounds; raw item dimensions never
/// create a second top-left placement path.
fn item_origin_in_bounds(
    pack: &ChromePack,
    raw_item_id: ItemId,
    bounds_x: i32,
    bounds_y: i32,
    bounds_width: i32,
    bounds_height: i32,
) -> (i32, i32) {
    (
        bounds_x + centered_item_horizontal_offset(bounds_width, item_width(pack, raw_item_id)),
        bounds_y + centered_item_vertical_offset(bounds_height, item_height(pack, raw_item_id)),
    )
}

fn draw_item_in_bounds(
    surface: &mut Surface,
    pack: &ChromePack,
    raw_item_id: ItemId,
    bounds_x: i32,
    bounds_y: i32,
    bounds_width: i32,
    bounds_height: i32,
) {
    let sprite = item_sprite_id(raw_item_id);
    if sprite.0 < 0 {
        // The original's drawCompositeSprite(-2) throws mid-paint;
        // unreachable with recovered content, skipped here.
        return;
    }
    let (x, y) = item_origin_in_bounds(
        pack,
        raw_item_id,
        bounds_x,
        bounds_y,
        bounds_width,
        bounds_height,
    );
    draw_composite(surface, pack, sprite, x, y);
}

/// One carousel row has one authored vertical origin. Item height is
/// deliberately absent: centering each icon independently made mixed-height
/// carried items drift onto different Y phases even though their tile row was
/// shared.
fn carousel_item_origin(
    bounds_x: i32,
    bounds_y: i32,
    bounds_width: i32,
    painted_width: i32,
) -> (i32, i32) {
    (
        bounds_x + centered_item_horizontal_offset(bounds_width, painted_width),
        bounds_y,
    )
}

/// Carousel rows present armor sideways so its tall portrait becomes a
/// three-cell-wide thumbnail. Equipped-slot art intentionally keeps the
/// authored upright orientation through [`draw_item_in_bounds`].
fn draw_carousel_item_in_bounds(
    surface: &mut Surface,
    pack: &ChromePack,
    raw_item_id: ItemId,
    bounds_x: i32,
    bounds_y: i32,
    bounds_width: i32,
) {
    let sprite = item_sprite_id(raw_item_id);
    if sprite.0 < 0 {
        return;
    }
    if item_class(raw_item_id) == ItemClass::Armor {
        let rotated_width = item_height(pack, raw_item_id);
        let (x, y) = carousel_item_origin(bounds_x, bounds_y, bounds_width, rotated_width);
        draw_composite_rotated_90(surface, pack, sprite, x, y);
    } else {
        let (x, y) = carousel_item_origin(
            bounds_x,
            bounds_y,
            bounds_width,
            item_width(pack, raw_item_id),
        );
        draw_composite(surface, pack, sprite, x, y);
    }
}

/// `GameState.isItemEquipped(short)` over the snapshot's equipped slots.
pub fn is_inventory_slot_equipped(
    gameplay: &GameplayState,
    carried: &[InventoryItem],
    slot: usize,
) -> bool {
    gameplay.is_inventory_slot_equipped(carried, slot)
}

/// The steady-state `GameState.currentCarryWeightTenths`: the sum of the
/// carried slots' recovered weights (quest items and money never stay in the
/// inventory), summed from the campaign's one inventory owner.
pub fn carried_weight_tenths(carried: &[InventoryItem]) -> i32 {
    carried
        .iter()
        .map(|item| item_weight_tenths(item.item_type))
        .sum()
}

const DESCRIPTION_CONTINUATION_INDENT: i32 = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct StyledGlyph {
    glyph: i8,
    highlighted: bool,
}

fn styled_width(pack: &ChromePack, glyphs: &[StyledGlyph]) -> i32 {
    let mut width: i32 = glyphs
        .iter()
        .map(|styled| {
            glyph_advance(
                pack.font(usize::from(!styled.highlighted)),
                i32::from(styled.glyph),
            )
        })
        .sum();
    if let Some(last) = glyphs.last() {
        width -= i32::from(pack.font(usize::from(!last.highlighted)).spacing);
    }
    width
}

fn draw_styled_run(
    surface: &mut Surface,
    pack: &ChromePack,
    glyphs: &[StyledGlyph],
    mut x: i32,
    mut y: i32,
    anchor: i32,
) {
    let width = styled_width(pack, glyphs);
    if anchor & 1 != 0 {
        x -= width / 2;
    } else if anchor & 2 != 0 {
        x -= width;
    }
    let height = pack.font(0).height().max(pack.font(1).height());
    if anchor >> 2 == 1 {
        y -= height / 2;
    } else if anchor >> 2 >= 2 {
        y -= height;
    }
    for styled in glyphs {
        let font = pack.font(usize::from(!styled.highlighted));
        let glyph = i32::from(styled.glyph);
        draw_glyph_run(surface, font, &[glyph as i8], x, y, 0);
        x += glyph_advance(font, glyph);
    }
}

/// Styles a generated numeric value independently of its suffix. The decimal
/// formatter uses the space sentinel as a point; converting it here is safe
/// because only the caller-designated value reaches this function.
fn generated_value(glyphs: &[i8]) -> Vec<StyledGlyph> {
    glyphs
        .iter()
        .map(|&glyph| StyledGlyph {
            glyph: if glyph == DECIMAL_POINT_GLYPH {
                63
            } else {
                glyph
            },
            highlighted: true,
        })
        .collect()
}

fn regular_text(glyphs: &[i8]) -> Vec<StyledGlyph> {
    glyphs
        .iter()
        .map(|&glyph| StyledGlyph {
            glyph,
            highlighted: false,
        })
        .collect()
}

/// Units are part of their generated value, while a trailing separator remains
/// punctuation. All shipped locales encode current/maximum weight's first
/// suffix as text slot 65 (`kg/` or `кг/`).
fn highlighted_value_suffix(glyphs: &[i8], has_trailing_separator: bool) -> Vec<StyledGlyph> {
    let highlighted_len = glyphs
        .len()
        .saturating_sub(usize::from(has_trailing_separator));
    glyphs
        .iter()
        .enumerate()
        .map(|(index, &glyph)| StyledGlyph {
            glyph,
            highlighted: index < highlighted_len,
        })
        .collect()
}

fn append_styled(target: &mut Vec<StyledGlyph>, source: &[StyledGlyph]) {
    target.extend_from_slice(source);
}

/// Finds complete numeric tokens inside a paragraph already reviewed as
/// containing numeric copy. On the English page lowercase `s` and digit `5`
/// share one cell, so sentence punctuation is deliberately not evidence of a
/// number. A sign, a percent or recognized value-unit suffix, a decimal separator, or a
/// stat delimiter can disambiguate a run, and the complete value is styled.
fn numeric_token_mask(page: Option<&CodePage>, glyphs: &[i8]) -> Vec<bool> {
    let Some(page) = page else {
        return vec![false; glyphs.len()];
    };
    let digit_cells: Vec<u8> = ('0'..='9').filter_map(|digit| page.glyph(digit)).collect();
    let punctuation_cells: Vec<u8> = ['.', ',']
        .into_iter()
        .filter_map(|punctuation| page.glyph(punctuation))
        .collect();
    let is_digit = |glyph: i8| glyph >= 0 && digit_cells.contains(&(glyph as u8));
    let is_decimal = |glyph: i8| glyph >= 0 && punctuation_cells.contains(&(glyph as u8));
    let glyph_reads =
        |glyph: i8, character: char| glyph >= 0 && page.glyph(character) == Some(glyph as u8);
    let has_alpha_reading = |glyph: i8| {
        glyph >= 0
            && page
                .readings()
                .any(|(cell, character)| cell == glyph as u8 && character.is_alphabetic())
    };
    let mut highlighted = vec![false; glyphs.len()];
    let mut index = 0;
    while index < glyphs.len() {
        if !is_digit(glyphs[index]) {
            index += 1;
            continue;
        }
        let start = index;
        let mut has_unambiguous_digit = !has_alpha_reading(glyphs[index]);
        index += 1;
        while index < glyphs.len() {
            if is_digit(glyphs[index]) {
                has_unambiguous_digit |= !has_alpha_reading(glyphs[index]);
                index += 1;
                continue;
            }
            if is_decimal(glyphs[index]) && index + 1 < glyphs.len() && is_digit(glyphs[index + 1])
            {
                index += 1;
                continue;
            }
            break;
        }
        let digit_end = index;
        let signed_start = start.checked_sub(1).filter(|&previous| {
            let glyph = glyphs[previous];
            glyph >= 0
                && ['+', '-']
                    .into_iter()
                    .any(|character| page.glyph(character) == Some(glyph as u8))
        });
        let token_start = signed_start.unwrap_or(start);
        let suffix_start = glyphs[digit_end..]
            .iter()
            .position(|&glyph| i32::from(glyph) != SPACE_GLYPH)
            .map(|offset| digit_end + offset)
            .unwrap_or(digit_end);
        let percent_end = glyphs
            .get(suffix_start)
            .copied()
            .is_some_and(|glyph| glyph_reads(glyph, '%'))
            .then_some(suffix_start + 1);
        let value_unit_end = [['k', 'g'], ['к', 'г'], ['m', 'm'], ['м', 'м']]
            .into_iter()
            .find_map(|unit| {
                (glyphs
                    .get(suffix_start)
                    .copied()
                    .is_some_and(|glyph| glyph_reads(glyph, unit[0]))
                    && glyphs
                        .get(suffix_start + 1)
                        .copied()
                        .is_some_and(|glyph| glyph_reads(glyph, unit[1])))
                .then_some(suffix_start + unit.len())
            });
        let token_end = percent_end.or(value_unit_end).unwrap_or(digit_end);
        let touches_alpha = start
            .checked_sub(1)
            .is_some_and(|previous| has_alpha_reading(glyphs[previous]))
            || glyphs
                .get(digit_end)
                .copied()
                .is_some_and(has_alpha_reading);
        let has_multiple_digits = !touches_alpha
            && glyphs[start..digit_end]
                .iter()
                .filter(|&&glyph| is_digit(glyph))
                .count()
                > 1;
        let previous = glyphs[..token_start]
            .iter()
            .rev()
            .copied()
            .find(|&glyph| i32::from(glyph) != SPACE_GLYPH);
        let delimited_as_stat =
            previous.is_some_and(|glyph| glyph >= 0 && page.glyph(':') == Some(glyph as u8));
        if has_unambiguous_digit
            || has_multiple_digits
            || delimited_as_stat
            || signed_start.is_some()
            || percent_end.is_some()
            || value_unit_end.is_some()
            || glyphs[start..digit_end]
                .iter()
                .any(|&glyph| is_decimal(glyph))
        {
            highlighted[token_start..token_end].fill(true);
        }
    }
    highlighted
}

/// Reviewed numeric-copy rows in item descriptions 311..=336. This is an
/// explicit reading of the authored descriptions, not a guess based on atlas
/// cells: prose rows such as Fireball's sentence ending in `anomalies.` are
/// excluded even though that `s` shares digit 5's cell. Model-name rows and
/// actual stat/value rows are classified deliberately. Every reviewed model
/// name (`AKS-74U`, `OC-14`, `L85S`, `SSP-99`, `Fort 12`, and `AK-47`) stays
/// regular copy: its digits identify the item rather than express a value.
fn item_paragraph_has_numbers(text_id: usize, paragraph: usize) -> bool {
    match text_id {
        311 | 312 => matches!(paragraph, 2..=4),
        313 => matches!(paragraph, 2..=3),
        // The PDA's authored description: prose, then its price and weight
        // rows, written into slot 316 the way every recovered one is.
        316 => matches!(paragraph, 1..=2),
        317..=319 => matches!(paragraph, 1..=2),
        320..=324 => matches!(paragraph, 2..=6),
        // SSP-99 paragraph 1 says its poor bullet protection is compensated
        // by "almost 100%" anomaly/radiation protection. That number is prose,
        // not one of the following authored stat rows.
        325 => matches!(paragraph, 2..=6),
        326 => matches!(paragraph, 1..=5),
        327 => matches!(paragraph, 1..=6),
        // Groza paragraph 1 says the rifle is 70 percent unified with the
        // AKM. Like the SSP-99 comparison above, that is descriptive prose;
        // its authored specification rows begin with paragraph 2.
        328 => matches!(paragraph, 2..=7),
        329 => matches!(paragraph, 2..=7),
        330..=333 => matches!(paragraph, 2..=5),
        334 => matches!(paragraph, 2..=6),
        335 => matches!(paragraph, 2..=7),
        336 => matches!(paragraph, 2..=4),
        _ => false,
    }
}

/// The recovered descriptions carry obsolete balance numbers. Keep every
/// locale's prose and labels, but obtain these two live specification values
/// from the same table combat uses. Paragraph positions are stable records in
/// all recovered and translated packs.
fn weapon_description_stat(
    specs: &[(i32, i32); 4],
    text_id: usize,
    paragraph: usize,
) -> Option<i32> {
    let (slot, accuracy_paragraph, damage_paragraph) = match text_id {
        326 => (weapon_slot::PISTOL, 2, 3),
        327 => (weapon_slot::AK_47, 3, 4),
        328 => (weapon_slot::GROZA_OC_14, 4, 5),
        329 => (weapon_slot::ENFIELD_L85S, 4, 5),
        _ => return None,
    };
    let (accuracy, damage) = specs[slot.index()];
    if paragraph == accuracy_paragraph {
        Some(accuracy)
    } else if paragraph == damage_paragraph {
        Some(damage)
    } else {
        None
    }
}

fn style_weapon_stat_paragraph(
    specs: &[(i32, i32); 4],
    page: Option<&CodePage>,
    text_id: usize,
    paragraph: usize,
    glyphs: &[i8],
) -> Option<Vec<StyledGlyph>> {
    let value = weapon_description_stat(specs, text_id, paragraph)?;
    let page = page?;
    let colon = page.glyph(':')? as i8;
    let period = page.glyph('.')? as i8;
    let delimiter = glyphs.iter().rposition(|&glyph| glyph == colon)?;
    let mut value_start = delimiter + 1;
    while glyphs.get(value_start).copied() == Some(SPACE_GLYPH as i8) {
        value_start += 1;
    }
    let suffix_start = glyphs[value_start..]
        .iter()
        .rposition(|&glyph| glyph == period)
        .map_or(glyphs.len(), |index| value_start + index);

    let mut styled = regular_text(&glyphs[..value_start]);
    styled.extend(generated_value(&unsigned_decimal_glyphs(value)));
    styled.extend(regular_text(&glyphs[suffix_start..]));
    Some(styled)
}

fn style_item_paragraph(
    pack: &ChromePack,
    text_id: usize,
    paragraph: usize,
    glyphs: &[i8],
) -> Vec<StyledGlyph> {
    if let Some(styled) = style_weapon_stat_paragraph(
        &pack.weapon_specs,
        pack.language().map(|language| &language.font.page),
        text_id,
        paragraph,
        glyphs,
    ) {
        return styled;
    }
    let highlighted = if item_paragraph_has_numbers(text_id, paragraph) {
        numeric_token_mask(pack.language().map(|language| &language.font.page), glyphs)
    } else {
        vec![false; glyphs.len()]
    };
    glyphs
        .iter()
        .zip(highlighted)
        .map(|(&glyph, highlighted)| StyledGlyph { glyph, highlighted })
        .collect()
}

fn wrap_item_paragraph(
    pack: &ChromePack,
    glyphs: &[StyledGlyph],
    first_width: i32,
    continuation_width: i32,
) -> Vec<Vec<StyledGlyph>> {
    let mut lines = Vec::new();
    let mut current = Vec::new();
    for word in glyphs.split(|styled| i32::from(styled.glyph) == SPACE_GLYPH) {
        if word.is_empty() {
            continue;
        }
        let mut candidate = current.clone();
        if !candidate.is_empty() {
            candidate.push(StyledGlyph {
                glyph: SPACE_GLYPH as i8,
                highlighted: false,
            });
        }
        candidate.extend_from_slice(word);
        let available = if lines.is_empty() {
            first_width
        } else {
            continuation_width
        };
        if !current.is_empty() && styled_width(pack, &candidate) > available {
            lines.push(current);
            current = word.to_vec();
        } else {
            current = candidate;
        }
    }
    if !current.is_empty() {
        lines.push(current);
    }
    lines
}

/// The item-information counterpart to the structured keyboard Help rows.
/// Each authored row wraps independently, continuation lines use the same
/// hanging indent as Help, and one empty line separates adjacent rows.
fn draw_item_information(
    surface: &mut Surface,
    pack: &ChromePack,
    text_id: usize,
    x: i32,
    y: i32,
    width: i32,
) -> i32 {
    let glyphs = text_glyphs_signed(&pack.data.text, text_id);
    let font = pack.font(1);
    let mut pen_y = y;
    let paragraphs: Vec<&[i8]> = glyphs
        .split(|&glyph| i32::from(glyph) == NEWLINE_GLYPH)
        .filter(|paragraph| !paragraph.is_empty())
        .collect();
    for (paragraph_index, paragraph) in paragraphs.iter().enumerate() {
        let styled = style_item_paragraph(pack, text_id, paragraph_index, paragraph);
        let lines = wrap_item_paragraph(
            pack,
            &styled,
            width,
            width - DESCRIPTION_CONTINUATION_INDENT,
        );
        for (line_index, line) in lines.iter().enumerate() {
            draw_styled_run(
                surface,
                pack,
                line,
                x + i32::from(line_index > 0) * DESCRIPTION_CONTINUATION_INDENT,
                pen_y,
                0,
            );
            pen_y += font.height();
        }
        if paragraph_index + 1 < paragraphs.len() {
            pen_y += font.height();
        }
    }
    pen_y - y
}

// ---------------------------------------------------------------------------
// `ScrollableTextScreen` — the item-description panel (equipment-reachable
// subset: the header id stays -1 and `attributeValues` is never set on N70,
// so the header and attribute rows contribute nothing).
// ---------------------------------------------------------------------------

/// The description panel's geometry, body selector, and the three
/// `ScrollableTextScreen` class statics (auto-scroll offset and clocks).
///
/// Java has one shared `itemDescriptionScreen` instance and one class-wide
/// scroll clock; the equipment and exchange screens each hold their own here.
/// That is observationally identical: only one of them is ever the active
/// screen, every `activate` re-sets the bounds and body id, and both the
/// activations and every carousel key call `resetAutoScroll`, so no scroll
/// state can survive a screen change to be observed.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DescriptionPanel {
    header_left_x: i32,
    header_right_x: i32,
    header_top_y: i32,
    content_left_x: i32,
    content_top_y: i32,
    content_width: i32,
    content_height: i32,
    content_bottom_y: i32,
    /// `textYOffset` — never assigned on the equipment path.
    text_y_offset: i32,
    /// `wrappedLineCountScratch` — only `renderWrappedBytes` writes it, and
    /// the equipment path never reaches that method.
    wrapped_line_count_scratch: i32,
    line_height: i32,
    body_text_height: i32,
    pub body_text_id: i32,
    scroll_offset_pixels: i32,
    scroll_cycle_started_at_millis: i64,
    last_auto_scroll_elapsed_millis: i32,
}

impl DescriptionPanel {
    /// `initialize()` — clears the content selectors and nothing else.
    fn initialize(&mut self) {
        self.body_text_id = -1;
    }

    /// `setHeaderBounds(int, int, int)`.
    fn set_header_bounds(&mut self, left_x: i32, right_x: i32, top_y: i32) {
        self.header_left_x = left_x;
        self.header_right_x = right_x;
        self.header_top_y = top_y;
    }

    /// `setContentBounds(int, int, int, int)`.
    fn set_content_bounds(&mut self, left_x: i32, top_y: i32, width: i32, height: i32) {
        self.content_left_x = left_x;
        self.content_top_y = top_y;
        self.content_width = width;
        self.content_height = height;
        self.content_bottom_y = height + top_y;
    }

    /// `resetAutoScroll()`.
    fn reset_auto_scroll(&mut self, wall_now: i64) {
        self.scroll_offset_pixels = 0;
        self.scroll_cycle_started_at_millis = wall_now;
        self.last_auto_scroll_elapsed_millis = 0;
    }

    /// `render(Graphics)`: header first (its height is the content top; -1
    /// on this path), no attribute rows (never set on N70), the wrapped body
    /// left-aligned inside the content clip, then the auto-scroll step that
    /// belongs to the *next* paint — 3 s delay, one quarter line every
    /// 200 ms, reset once the body has scrolled past half the panel.
    fn render(&mut self, surface: &mut Surface, pack: &ChromePack, wall_now: i64) {
        self.content_top_y = self.header_top_y;
        self.content_height = self.content_bottom_y - self.content_top_y;
        let attribute_height = 0;
        if self.body_text_id == -1 {
            self.body_text_height = 0;
        } else {
            let font1 = pack.font(1);
            self.line_height = font1.height();
            surface.set_clip(
                self.content_left_x,
                self.content_top_y,
                self.content_width,
                self.content_height,
            );
            self.body_text_height = draw_item_information(
                surface,
                pack,
                self.body_text_id.max(0) as usize,
                self.content_left_x,
                (self.content_top_y + attribute_height)
                    + (self.wrapped_line_count_scratch * self.line_height)
                    + self.text_y_offset
                    - self.scroll_offset_pixels,
                self.content_width,
            );
        }
        if self.body_text_height >= self.content_height {
            let elapsed = (wall_now - self.scroll_cycle_started_at_millis) as i32;
            if elapsed >= 3_000 && elapsed - self.last_auto_scroll_elapsed_millis >= 200 {
                self.last_auto_scroll_elapsed_millis = elapsed;
                self.scroll_offset_pixels += self.line_height / 4;
                if (attribute_height - self.scroll_offset_pixels) + self.body_text_height
                    < attribute_height + self.content_height / 2
                {
                    self.reset_auto_scroll(wall_now);
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// `ItemCarousel` — the equipment strip.
// ---------------------------------------------------------------------------

/// One authored strip grid: where the artwork a carousel paints over
/// actually draws its eight-pixel cells.
///
/// The recovered `initializeSharedWidgets` measures every strip from the
/// shared `INVENTORY_PANEL` part anchors, but each screen composites its own
/// panel art, and the art decides where the grid really is. The equipment
/// background paints its strip two pixels below the shared anchors — the
/// recovered constructor's `+2`, which belongs to that art alone. Both
/// exchange panels paint theirs exactly on the anchors; the recovered code
/// shifted those too, which left every player-strip icon two pixels below
/// the trade grid and spilling over its bottom line. Each screen states its
/// art displacement here, once, and the strip-alignment gate measures the
/// shipped panels to keep these numbers honest.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct StripGrid {
    /// `INVENTORY_PANEL` part index of the strip's top-left anchor.
    top_part: i32,
    /// Part index of the opposite anchor the extents measure to.
    bottom_part: i32,
    /// Vertical displacement of the painted grid from the anchors in the
    /// artwork this strip draws over.
    art_offset_y: i32,
}

/// The equipment background's strip, authored two pixels below the anchors.
pub(crate) const EQUIPMENT_STRIP: StripGrid = StripGrid {
    top_part: 14,
    bottom_part: 15,
    art_offset_y: 2,
};

/// The trade/transfer panels' player strip, authored exactly on the anchors.
pub(crate) const EXCHANGE_PLAYER_STRIP: StripGrid = StripGrid {
    top_part: 14,
    bottom_part: 15,
    art_offset_y: 0,
};

/// The trade/transfer panels' counterparty strip.
pub(crate) const EXCHANGE_COUNTERPARTY_STRIP: StripGrid = StripGrid {
    top_part: 0,
    bottom_part: 1,
    art_offset_y: 0,
};

/// The strip's presentation-only geometry and viewport state. It deliberately
/// has no cursor or count: its owning screen supplies those logical values.
///
/// This is the one geometry owner for everything on the strip: the item run,
/// the selection outline, and the viewport clip all derive from the same
/// [`StripGrid`]-built bounds, so they cannot sit on different grids.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemCarouselChrome {
    bounds_x: i32,
    bounds_y: i32,
    visible_width: i32,
    visible_height: i32,
    scroll_offset_x: i32,
    content_width: i32,
    equipment_slot_x: [i32; PANEL_ANCHOR_COUNT],
    equipment_slot_y: [i32; PANEL_ANCHOR_COUNT],
}

/// A carousel arrow direction (`ScreenAction.LEFT` / `RIGHT` forwarded as
/// the literals 2 and 5 by the recovered equipment handler).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarouselDirection {
    Left,
    Right,
}

fn viewport_extent(start: i32, end: i32) -> i32 {
    (end - start).max(0)
}

/// The panel anchors include the terminal grid line at the right edge. Item
/// layout must stop before that line: using the complete anchor distance as
/// the scroll viewport leaves a one-pixel remainder and shifts every item off
/// the eight-pixel grid as soon as the carousel scrolls toward its tail.
fn grid_viewport_width(start: i32, end: i32) -> i32 {
    let extent = viewport_extent(start, end);
    extent - extent.rem_euclid(INVENTORY_GRID_CELL_WIDTH)
}

/// `Graphics.drawRect` includes both endpoints, so an outline covering an
/// `extent`-pixel tile passes `extent - 1` to MIDP's width/height arguments.
fn outline_extent(extent: i32) -> i32 {
    extent.saturating_sub(1).max(0)
}

impl ItemCarouselChrome {
    /// The complete authored tile row used by items and selection together.
    fn set_viewport_clip(&self, surface: &mut Surface) {
        surface.set_clip(
            self.bounds_x,
            self.bounds_y,
            self.visible_width,
            self.visible_height,
        );
    }

    /// Keeps a carousel cursor valid when its item source is relatched. This
    /// is the one selection rule used by the viewport and equipment owner:
    /// retain the slot while it exists, otherwise land on the new tail.
    fn clamp_selection(selected: i32, count: i32) -> i32 {
        selected.clamp(0, count.saturating_sub(1).max(0))
    }

    /// The strip `initializeSharedWidgets` measures from `INVENTORY_PANEL`,
    /// placed on the authored grid of the screen's own panel art. The whole
    /// rectangle shifts with the art; its extents remain the anchor
    /// distances, so every strip keeps the same two-row cell height.
    fn on_grid(pack: &ChromePack, grid: StripGrid) -> Self {
        let x = composite_part_x(pack, composite_id::INVENTORY_PANEL, grid.top_part);
        let y = composite_part_y(pack, composite_id::INVENTORY_PANEL, grid.top_part);
        Self {
            bounds_x: x,
            bounds_y: y + grid.art_offset_y,
            visible_width: grid_viewport_width(
                x,
                composite_part_x(pack, composite_id::INVENTORY_PANEL, grid.bottom_part),
            ),
            visible_height: viewport_extent(
                y,
                composite_part_y(pack, composite_id::INVENTORY_PANEL, grid.bottom_part),
            ),
            ..Self::default()
        }
    }

    /// `ItemCarousel.activate(byte)`'s viewport half: scroll resets and
    /// `contentWidth` is re-accumulated over the whole list. Selection is not
    /// stored here: exchange selection belongs to the engine's `ShopState`,
    /// and equipment selection belongs directly to [`EquipmentChrome`].
    fn activate_offsets(&mut self, pack: &ChromePack, items: &[ItemId]) {
        self.scroll_offset_x = 0;
        self.content_width = items.iter().map(|&raw| item_span_width(pack, raw)).sum();
    }

    /// The selected item's horizontal position in the unscrolled content.
    /// This used to be mutable state alongside the logical cursor, which let
    /// a relatch reset the pixels without resetting the engine selection.
    /// It is purely derived from the one cursor now.
    fn item_offset(pack: &ChromePack, items: &[ItemId], selected: i32) -> i32 {
        items
            .iter()
            .take(selected.max(0) as usize)
            .map(|&raw| item_span_width(pack, raw))
            .sum()
    }

    /// The selected item's complete grid footprint. The outline follows the
    /// same span used to place and advance the item, so both geometry owners
    /// agree whether this is a two-cell jacket or a three-cell weapon. It is
    /// never vertically inset with the player's sprite art.
    fn selection_bounds(&self, pack: &ChromePack, items: &[ItemId], selected: i32) -> [i32; 4] {
        let selection_width = usize::try_from(selected)
            .ok()
            .and_then(|slot| items.get(slot))
            .map(|&raw| item_span_width(pack, raw))
            .unwrap_or(INVENTORY_GRID_CELL_WIDTH * 2);
        [
            (self.bounds_x + Self::item_offset(pack, items, selected)) + self.scroll_offset_x,
            self.bounds_y,
            outline_extent(selection_width),
            outline_extent(self.visible_height),
        ]
    }

    /// Rebuilds a newly activated viewport around its owning logical cursor.
    /// No cursor is copied into chrome state: replaying the recovered RIGHT
    /// scroll arithmetic derives only the viewport offset.
    fn activate_offsets_at(&mut self, pack: &ChromePack, items: &[ItemId], selected: i32) {
        self.activate_offsets(pack, items);
        let count = items.len() as i32;
        let selected = Self::clamp_selection(selected, count);
        for cursor in 0..selected {
            self.step_offsets(CarouselDirection::Right, cursor, count, items, pack);
        }
    }

    /// Relatches changed content without treating it as a newly opened
    /// carousel. Content appended beyond the visible run must not move that
    /// run; shrinking content clamps an origin that no longer exists, and a
    /// changed selected slot moves the viewport only when needed to keep the
    /// selection visible.
    fn relatch_offsets(&mut self, pack: &ChromePack, items: &[ItemId], selected: i32) {
        self.content_width = items.iter().map(|&raw| item_span_width(pack, raw)).sum();
        let selected = Self::clamp_selection(selected, items.len() as i32);
        let selected_offset = Self::item_offset(pack, items, selected);
        let selected_width = items
            .get(selected as usize)
            .map(|&raw| item_span_width(pack, raw))
            .unwrap_or(0);
        self.relatch_metrics(selected_offset, selected_width);
    }

    fn relatch_metrics(&mut self, selected_offset: i32, selected_width: i32) {
        let minimum_offset = (self.visible_width - self.content_width).min(0);
        self.scroll_offset_x = self.scroll_offset_x.clamp(minimum_offset, 0);
        let selected_left = selected_offset + self.scroll_offset_x;
        if selected_left < 0 {
            self.scroll_offset_x = -selected_offset;
        } else if selected_left + selected_width > self.visible_width {
            self.scroll_offset_x = self.visible_width - selected_offset - selected_width;
        }
        self.scroll_offset_x = self.scroll_offset_x.clamp(minimum_offset, 0);
    }

    /// `ItemCarousel.keyPressed(int)`'s LEFT/RIGHT offset arithmetic for a
    /// cursor the engine owns. `cursor` is the pre-move selection and
    /// `count` the latched item count, exactly the two locals the original
    /// reads (under their swapped names); the engine applies the identical
    /// wrap to the cursor itself, so the offsets stay in step with it.
    fn step_offsets(
        &mut self,
        direction: CarouselDirection,
        cursor: i32,
        count: i32,
        items: &[ItemId],
        pack: &ChromePack,
    ) -> i32 {
        let width_of = |index: i32| -> i32 {
            items
                .get(index.max(0) as usize)
                .map(|&raw| item_span_width(pack, raw))
                .unwrap_or(0)
        };
        match direction {
            CarouselDirection::Left => {
                let moved = cursor - 1;
                if moved >= 0 {
                    let moved_offset = Self::item_offset(pack, items, moved);
                    if -self.scroll_offset_x > moved_offset {
                        self.scroll_offset_x = -moved_offset;
                    }
                    moved
                } else {
                    // Only when there is more than one item: a single-item
                    // strip keeps its stale scroll position.
                    if count - 1 > 0 {
                        self.scroll_offset_x = if self.content_width < self.visible_width {
                            0
                        } else {
                            self.visible_width - self.content_width
                        };
                    }
                    count - 1
                }
            }
            CarouselDirection::Right => {
                let moved = cursor + 1;
                if moved >= count {
                    self.scroll_offset_x = 0;
                    0
                } else {
                    let moved_offset = Self::item_offset(pack, items, moved);
                    if moved < items.len() as i32
                        && (-self.scroll_offset_x + self.visible_width)
                            < moved_offset + width_of(moved)
                    {
                        self.scroll_offset_x =
                            (-moved_offset - width_of(moved)) + self.visible_width;
                    }
                    moved
                }
            }
        }
    }

    /// The one item-row renderer used by equipment, pickup, and merchant
    /// carousels. Context changes the source and cursor, never grid geometry
    /// or clipping.
    fn render_run(&self, surface: &mut Surface, pack: &ChromePack, items: &[ItemId], count: i32) {
        self.set_viewport_clip(surface);
        if items.is_empty() {
            return;
        }
        let mut item_index = 0usize;
        let mut horizontal_offset = 0i32;
        loop {
            let raw = items[item_index];
            let cell_x = (self.bounds_x + horizontal_offset) + self.scroll_offset_x;
            draw_carousel_item_in_bounds(
                surface,
                pack,
                raw,
                cell_x,
                self.bounds_y,
                item_span_width(pack, raw),
            );
            horizontal_offset += item_span_width(pack, raw);
            item_index += 1;
            if !(item_index < count.max(0) as usize
                && horizontal_offset + self.scroll_offset_x < self.visible_width)
                || item_index >= items.len()
            {
                return;
            }
        }
    }

    /// The one selected-tile outline used by equipment, pickup, and merchant
    /// carousels. The caller supplies only the semantic colour.
    fn draw_outline(
        &self,
        surface: &mut Surface,
        pack: &ChromePack,
        items: &[ItemId],
        selected: i32,
        color: u32,
    ) {
        surface.set_color(color);
        let [x, y, width, height] = self.selection_bounds(pack, items, selected);
        self.set_viewport_clip(surface);
        surface.draw_rect(x, y, width, height);
    }
}

// ---------------------------------------------------------------------------
// `EquipmentScreen` (pause-menu Inventory row, controller context 3).
// ---------------------------------------------------------------------------

/// What one equipment key press asks the flow to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EquipmentOutcome {
    None,
    /// `showScreen(listMenuScreen, PAUSE_MENU)`.
    BackToPauseMenu,
    /// `GameState.activateInventoryItem(inventoryItemIds[selected])` — the
    /// host applies it to the engine, then the carousel re-activates.
    ///
    /// The screen names the **slot** its cursor is on rather than the item
    /// ID the recovered call takes, because the ID alone cannot say which of
    /// two identical copies the player is looking at. The engine decides
    /// what to do with that; see
    /// `GameplayState::slot_accurate_item_selection`.
    ActivateItem {
        slot: usize,
    },
    /// `GameState.deactivateInventoryItem(inventoryItemIds[selected])`.
    DeactivateItem {
        slot: usize,
    },
    /// **Accepted port addition.** Using the PDA opens its map. The engine
    /// never hears about it: the map is drawn from the campaign's own visited
    /// rooms and the exported pictures, so nothing about the world changes by
    /// reading it.
    OpenPdaMap,
    /// Modern keyboard convenience: stable-sort the carried owner by the
    /// requested gameplay categories, retaining equipped occurrences first.
    SortItems,
}

/// The recovered equipment screen: the strip, the description panel, and the
/// slot-anchor panel drawing.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct EquipmentChrome {
    pub carousel: ItemCarouselChrome,
    pub description: DescriptionPanel,
    /// The equipment screen is not an engine mode, so it owns its one logical
    /// `ItemCarousel.playerSelectedIndex` here.
    selected_index: i32,
    /// `ItemCarousel.playerItemCount`, latched with the equipment cursor.
    item_count: i32,
    /// The selected occurrence retained across an engine mutation. Its new
    /// slot is resolved at the next chrome entry from the fresh inventory.
    pending_selected_item: Option<stalker_engine::items::InventoryItemId>,
}

impl EquipmentChrome {
    /// `EquipmentScreen.activate(byte)` over `initializeSharedWidgets`'s
    /// strip bounds, on the equipment background's own grid.
    pub fn open(pack: &ChromePack, carried: &[InventoryItem], wall_now: i64) -> Self {
        let item_types: Vec<_> = carried.iter().map(|item| item.item_type).collect();
        let mut chrome = Self {
            carousel: ItemCarouselChrome::on_grid(pack, EQUIPMENT_STRIP),
            description: DescriptionPanel::default(),
            selected_index: 0,
            item_count: 0,
            pending_selected_item: None,
        };
        chrome.activate(pack, &item_types, wall_now);
        chrome
    }

    /// `EquipmentScreen.activate(byte)` + `ItemCarousel.activate(EQUIPMENT)`.
    fn activate(&mut self, pack: &ChromePack, carried: &[ItemId], wall_now: i64) {
        self.description.initialize();
        let panel = composite_id::EQUIPMENT_SLOT_PANEL;
        let header_left = composite_part_x(pack, panel, 15);
        let header_right = composite_part_x(pack, panel, 16);
        let header_top = composite_part_y(pack, panel, 15);
        let content_bottom = composite_part_y(pack, panel, 18);
        self.description
            .set_header_bounds(header_left, header_right, header_top);
        let content_left = composite_part_x(pack, panel, 17);
        self.description.set_content_bounds(
            content_left,
            header_top,
            composite_part_x(pack, panel, 18) - content_left,
            content_bottom - header_top,
        );
        // `ItemCarousel.activate((byte) 1)`.
        self.description.reset_auto_scroll(wall_now);
        for anchor in 0..PANEL_ANCHOR_COUNT {
            self.carousel.equipment_slot_x[anchor] = composite_part_x(pack, panel, anchor as i32);
            self.carousel.equipment_slot_y[anchor] = composite_part_y(pack, panel, anchor as i32);
        }
        self.selected_index = 0;
        self.item_count = carried.len() as i32;
        self.carousel
            .activate_offsets_at(pack, carried, self.selected_index);
    }

    /// Refreshes the shared carousel after its item source changes while
    /// retaining the semantic slot the screen owns. The shared widget derives
    /// the current viewport wherever it is still valid.
    fn relatch_carousel(&mut self, pack: &ChromePack, carried: &[ItemId], wall_now: i64) {
        self.description.reset_auto_scroll(wall_now);
        self.item_count = carried.len() as i32;
        self.selected_index =
            ItemCarouselChrome::clamp_selection(self.selected_index, self.item_count);
        self.carousel
            .relatch_offsets(pack, carried, self.selected_index);
    }

    /// Runs the latched post-toggle re-activation against the fresh
    /// snapshot. Call at every chrome entry (input and paint) before
    /// reading the carousel.
    fn ensure_activation(&mut self, pack: &ChromePack, carried: &[InventoryItem], wall_now: i64) {
        if self.resolve_pending_selection(carried) {
            let item_types: Vec<_> = carried.iter().map(|item| item.item_type).collect();
            self.relatch_carousel(pack, &item_types, wall_now);
        }
    }

    fn resolve_pending_selection(&mut self, carried: &[InventoryItem]) -> bool {
        let Some(selected_id) = self.pending_selected_item.take() else {
            return false;
        };
        if let Some(slot) = carried.iter().position(|item| item.id == selected_id) {
            self.selected_index = slot as i32;
        }
        true
    }

    /// `GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex]`. The
    /// original indexes the fixed 100-slot array unchecked; the engine's
    /// live list is exactly the populated prefix, so an out-of-range read is
    /// unreachable and answers 0 (no item) instead of throwing.
    pub fn selected_item(&self, carried: &[InventoryItem]) -> ItemId {
        carried
            .get(self.selected_slot())
            .map(|item| item.item_type)
            .unwrap_or(ItemId(0))
    }

    /// `ItemCarousel.playerSelectedIndex` as a carried-slot index.
    pub fn selected_slot(&self) -> usize {
        self.selected_index.max(0) as usize
    }

    /// `EquipmentScreen.keyPressed(int)`. `carousel_context` is the
    /// flow-owned `ItemCarousel.context` static: a key arriving before the
    /// first paint finds it at a non-equipment value and stores nothing,
    /// exactly as the recovered static behaves.
    pub fn key_pressed(
        &mut self,
        input: crate::screens::ChromeInput,
        gameplay: &GameplayState,
        carried: &[InventoryItem],
        pack: &ChromePack,
        wall_now: i64,
        carousel_context: i32,
    ) -> EquipmentOutcome {
        use crate::screens::ChromeInput;
        let item_types: Vec<_> = carried.iter().map(|item| item.item_type).collect();
        self.ensure_activation(pack, carried, wall_now);
        match input {
            ChromeInput::Left => {
                self.carousel_key(
                    CarouselDirection::Left,
                    &item_types,
                    pack,
                    wall_now,
                    carousel_context,
                );
                EquipmentOutcome::None
            }
            ChromeInput::Right => {
                self.carousel_key(
                    CarouselDirection::Right,
                    &item_types,
                    pack,
                    wall_now,
                    carousel_context,
                );
                EquipmentOutcome::None
            }
            ChromeInput::SoftRight => EquipmentOutcome::BackToPauseMenu,
            ChromeInput::SoftLeft | ChromeInput::Fire => {
                let slot = self.selected_slot();
                match gameplay.inventory_slot_action(carried, slot) {
                    InventorySlotAction::Deactivate => {
                        self.pending_selected_item = carried.get(slot).map(|item| item.id);
                        EquipmentOutcome::DeactivateItem { slot }
                    }
                    InventorySlotAction::Activate | InventorySlotAction::Use => {
                        self.pending_selected_item = carried.get(slot).map(|item| item.id);
                        if carried.get(slot).map(|item| item.item_type)
                            == Some(stalker_engine::items::PDA)
                        {
                            return EquipmentOutcome::OpenPdaMap;
                        }
                        EquipmentOutcome::ActivateItem { slot }
                    }
                    InventorySlotAction::Disabled => EquipmentOutcome::None,
                }
            }
            ChromeInput::Sort => {
                self.pending_selected_item = carried.get(self.selected_slot()).map(|item| item.id);
                EquipmentOutcome::SortItems
            }
            _ => EquipmentOutcome::None,
        }
    }

    /// `ItemCarousel.keyPressed(int)`, LEFT/RIGHT arms of the player pair.
    /// The original's locals are named backwards (`itemCount` holds the
    /// cursor); named here for what they hold. The write-back is gated on
    /// the context static, preserving the stale-context quirk.
    fn carousel_key(
        &mut self,
        direction: CarouselDirection,
        carried: &[ItemId],
        pack: &ChromePack,
        wall_now: i64,
        carousel_context: i32,
    ) {
        self.description.reset_auto_scroll(wall_now);
        // Contexts 1/3/5 bind the player pair; the chrome constructs only
        // the equipment context, and the boot value 0 takes the default
        // branch (cursor and count both zero, no write-back).
        let player_pair = matches!(carousel_context, 1 | 3 | 5);
        let (mut cursor, count) = if player_pair {
            (self.selected_index, self.item_count)
        } else {
            (0, 0)
        };
        cursor = self
            .carousel
            .step_offsets(direction, cursor, count, carried, pack);
        if player_pair {
            self.selected_index = cursor;
            self.item_count = count;
        }
    }

    /// `InventoryController.render` (the black clear) +
    /// `EquipmentScreen.render(Graphics)`, draw for draw.
    pub fn render(
        &mut self,
        surface: &mut Surface,
        pack: &ChromePack,
        snapshot: &GameSnapshot,
        wall_now: i64,
        carousel_context: &mut i32,
    ) {
        surface.reset_clip();
        surface.set_color(0);
        surface.fill_rect(0, 0, WIDTH, HEIGHT);
        let Some(gameplay) = snapshot.gameplay.as_ref() else {
            return;
        };
        let carried = &snapshot.inventory;
        self.ensure_activation(pack, carried, wall_now);
        draw_composite(surface, pack, composite_id::EQUIPMENT_BACKGROUND, 0, 0);
        surface.set_clip(0, 0, WIDTH, HEIGHT);
        hud::draw_soft_keys(surface, pack, gameplay, 0, 1, 6, true);
        draw_inventory_caption(
            surface,
            pack,
            crate::sprites::CompositeId(77),
            |labels| &labels.equipment,
            17,
            3,
        );
        draw_inventory_caption(
            surface,
            pack,
            crate::sprites::CompositeId(79),
            |labels| &labels.info,
            108,
            21,
        );

        let panel = composite_id::EQUIPMENT_SLOT_PANEL;
        let table = &pack.data.text;
        // Carried / maximum weight: "current<65>max<64>" with the recovered
        // decimal-point run, highlighted values, and regular separators.
        let mut weight_glyphs =
            generated_value(&tenths_decimal_glyphs(carried_weight_tenths(carried)));
        append_styled(
            &mut weight_glyphs,
            &highlighted_value_suffix(&text_glyphs_signed(table, 65), true),
        );
        append_styled(
            &mut weight_glyphs,
            &generated_value(&unsigned_decimal_glyphs(
                gameplay.player.maximum_carry_weight_tenths / 10,
            )),
        );
        append_styled(
            &mut weight_glyphs,
            &highlighted_value_suffix(&text_glyphs_signed(table, 64), false),
        );
        draw_styled_run(
            surface,
            pack,
            &weight_glyphs,
            composite_part_x(pack, panel, 20),
            composite_part_y(pack, panel, 20),
            5,
        );
        // The selected item's own weight.
        let selected = self.selected_item(carried);
        let mut item_weight_glyphs =
            generated_value(&tenths_decimal_glyphs(item_weight_tenths(selected)));
        append_styled(
            &mut item_weight_glyphs,
            &highlighted_value_suffix(&text_glyphs_signed(table, 64), false),
        );
        draw_styled_run(
            surface,
            pack,
            &item_weight_glyphs,
            composite_part_x(pack, panel, 19),
            composite_part_y(pack, panel, 19),
            5,
        );
        // Money as the amber sprite run, unit glyph in the trailing slot.
        let mut money = number_sprite_ids(snapshot.money, false);
        let last = money.len() - 1;
        money[last] = sprite_id::MONEY_UNIT_GLYPH.0 as i16;
        draw_sprite_run(
            surface,
            pack,
            &money,
            composite_part_x(pack, panel, 21),
            composite_part_y(pack, panel, 21),
            sprite_run_anchor::HORIZONTAL_CENTER,
        );

        hud::draw_equipment_health_bar(surface, pack, gameplay);

        let action = gameplay.inventory_slot_action(carried, self.selected_slot());
        let (prompt, enabled) = match action {
            InventorySlotAction::Deactivate if selected != ItemId(116) => {
                (text_glyphs_signed(&pack.data.text, 374), true)
            }
            InventorySlotAction::Use => {
                let glyphs = inventory_label_glyphs(pack, |labels| &labels.use_item)
                    .unwrap_or_else(|| text_glyphs_signed(&pack.data.text, 373));
                (glyphs, true)
            }
            InventorySlotAction::Disabled => (text_glyphs_signed(&pack.data.text, 373), false),
            InventorySlotAction::Activate | InventorySlotAction::Deactivate => {
                (text_glyphs_signed(&pack.data.text, 373), true)
            }
        };
        hud::draw_left_soft_key_label(surface, pack, gameplay, &prompt, true, enabled);

        self.description.body_text_id = item_description_text_id(selected);
        self.description.render(surface, pack, wall_now);

        // `ItemCarousel.context = CarouselContext.EQUIPMENT`, then the strip
        // and its selection outline.
        *carousel_context = CAROUSEL_CONTEXT_EQUIPMENT;
        self.render_carousel(surface, pack, gameplay, carried);
        self.draw_selection_outline(surface, pack, gameplay, carried);
        surface.reset_clip();
    }

    /// `ItemCarousel.render(Graphics)` + `drawItems` (EQUIPMENT arm) +
    /// `drawEquippedItems`.
    fn render_carousel(
        &self,
        surface: &mut Surface,
        pack: &ChromePack,
        gameplay: &GameplayState,
        carried: &[InventoryItem],
    ) {
        let carousel = &self.carousel;
        // drawEquippedItems: even anchors are positions; odd anchors are the
        // opposite corner the outline measures against.
        surface.set_clip(0, 0, WIDTH, HEIGHT);
        for slot in 0..EQUIPMENT_SLOT_COUNT {
            let equipped = gameplay.player.equipped_item_instance_ids_by_slot[slot];
            if let Some(equipped) =
                equipped.and_then(|id| carried.iter().find(|item| item.id == id))
            {
                let slot_left = carousel.equipment_slot_x[slot * 2];
                let slot_top = carousel.equipment_slot_y[slot * 2];
                draw_item_in_bounds(
                    surface,
                    pack,
                    equipped.item_type,
                    slot_left,
                    slot_top,
                    carousel.equipment_slot_x[slot * 2 + 1] - slot_left,
                    carousel.equipment_slot_y[slot * 2 + 1] - slot_top,
                );
            }
        }
        // The item run uses exactly the same placement and clip as both
        // exchange strips.
        carousel.render_run(
            surface,
            pack,
            &carried
                .iter()
                .map(|item| item.item_type)
                .collect::<Vec<_>>(),
            self.item_count,
        );
    }

    /// `drawSelectionOutline(Graphics)` (equipment context) +
    /// `drawEquippedItemOutline`.
    fn draw_selection_outline(
        &self,
        surface: &mut Surface,
        pack: &ChromePack,
        gameplay: &GameplayState,
        carried: &[InventoryItem],
    ) {
        let carousel = &self.carousel;
        let mut outline_color = SELECTION_OUTLINE_COLOR;
        if is_inventory_slot_equipped(gameplay, carried, self.selected_slot()) {
            outline_color = EQUIPPED_OUTLINE_COLOR;
            // drawEquippedItemOutline: every slot holding the selected item.
            surface.set_clip(0, 0, WIDTH, HEIGHT);
            surface.set_color(EQUIPPED_OUTLINE_COLOR);
            for slot in 0..EQUIPMENT_SLOT_COUNT {
                if carried.get(self.selected_slot()).is_some_and(|selected| {
                    gameplay.player.equipped_item_instance_ids_by_slot[slot] == Some(selected.id)
                }) {
                    let slot_left = carousel.equipment_slot_x[slot * 2];
                    let slot_top = carousel.equipment_slot_y[slot * 2];
                    surface.draw_rect(
                        slot_left,
                        slot_top,
                        outline_extent(carousel.equipment_slot_x[slot * 2 + 1] - slot_left),
                        outline_extent(carousel.equipment_slot_y[slot * 2 + 1] - slot_top),
                    );
                }
            }
        }
        carousel.draw_outline(
            surface,
            pack,
            &carried
                .iter()
                .map(|item| item.item_type)
                .collect::<Vec<_>>(),
            self.selected_index,
            outline_color,
        );
    }
}

// ---------------------------------------------------------------------------
// `ItemTransferScreen` / `TradeScreen` (controller contexts 6 and 7).
// ---------------------------------------------------------------------------

/// What one exchange key press asks the flow to do. Every arm is an engine
/// command: the engine's `ShopState` owns both selections, both counts, the
/// active panel, and every item movement, so this screen is pure chrome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExchangeOutcome {
    None,
    /// Preserved `switchActiveCarousel()` command for strict recovered input.
    SwitchPanel,
    /// The active carousel's LEFT step.
    Previous,
    /// The active carousel's RIGHT step.
    Next,
    /// Modern combined-list step through counterparty then player stock.
    BrowseNext,
    /// Reverse of [`Self::BrowseNext`].
    BrowsePrevious,
    /// `SOFT_LEFT`/`FIRE`: take, give, buy, or sell the selection.
    Confirm,
    /// `SOFT_RIGHT`: leave. The transfer screen additionally spends the
    /// interaction's dialogue trigger, which the engine's close arm does.
    Close,
}

/// The recovered exchange screens: the two strips, the shared description
/// panel, and the readouts. `ItemTransferScreen` and `TradeScreen` differ
/// only in their panel composites, their soft-key prompts, and the trade
/// screen's extra price readout — which halves the price while the player's
/// own strip has focus, the only place the sell margin shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExchangeChrome {
    pub screen: ShopScreen,
    player: ItemCarouselChrome,
    counterparty: ItemCarouselChrome,
    description: DescriptionPanel,
}

impl ExchangeChrome {
    /// `ItemTransferScreen.activate(byte)` / `TradeScreen.activate(byte)`.
    pub fn open(
        pack: &ChromePack,
        screen: ShopScreen,
        shop: &ShopState,
        gameplay: &GameplayState,
        carried: &[InventoryItem],
        wall_now: i64,
    ) -> Self {
        let mut chrome = Self {
            screen,
            player: ItemCarouselChrome::on_grid(pack, EXCHANGE_PLAYER_STRIP),
            counterparty: ItemCarouselChrome::on_grid(pack, EXCHANGE_COUNTERPARTY_STRIP),
            description: DescriptionPanel::default(),
        };
        let player_items = gameplay.shop_player_inventory(screen, carried);
        chrome.activate(pack, shop, &player_items, wall_now);
        chrome
    }

    /// The composite whose parts 2..5 carry the description bounds and whose
    /// 6/7/10..13 carry the readout anchors: the transfer screen reads
    /// `TRANSFER_COUNTERPARTY`, the trade screen `INVENTORY_PANEL`.
    fn anchor_panel(&self) -> crate::sprites::CompositeId {
        match self.screen {
            ShopScreen::Transfer => composite_id::TRANSFER_COUNTERPARTY,
            ShopScreen::Trade => composite_id::INVENTORY_PANEL,
        }
    }

    fn activate(
        &mut self,
        pack: &ChromePack,
        shop: &ShopState,
        player_items: &[ItemId],
        wall_now: i64,
    ) {
        self.description.initialize();
        let panel = self.anchor_panel();
        let header_left = composite_part_x(pack, panel, 2);
        let header_right = composite_part_x(pack, panel, 3);
        let header_top = composite_part_y(pack, panel, 2);
        let content_bottom = composite_part_y(pack, panel, 5);
        self.description
            .set_header_bounds(header_left, header_right, header_top);
        let content_left = composite_part_x(pack, panel, 4);
        self.description.set_content_bounds(
            content_left,
            header_top,
            composite_part_x(pack, panel, 5) - content_left,
            content_bottom - header_top,
        );
        self.description.reset_auto_scroll(wall_now);
        self.player
            .activate_offsets_at(pack, player_items, shop.player_selected);
        self.counterparty.activate_offsets_at(
            pack,
            &shop.counterparty_items,
            shop.counterparty_selected,
        );
    }

    /// Relatches both viewports against the engine's current cursors. The
    /// exchange chrome has no second logical selection or change-detection
    /// mirror; the same carousel primitive retains the viewport used by the
    /// equipment screen and moves it only to keep an engine-owned cursor
    /// visible.
    fn sync(&mut self, pack: &ChromePack, shop: &ShopState, player_items: &[ItemId]) {
        self.player
            .relatch_offsets(pack, player_items, shop.player_selected);
        self.counterparty.relatch_offsets(
            pack,
            &shop.counterparty_items,
            shop.counterparty_selected,
        );
    }

    /// The list and cursor the focused panel selects.
    fn focused<'a>(&self, shop: &'a ShopState, player_items: &'a [ItemId]) -> (&'a [ItemId], i32) {
        if shop.player_panel_active {
            (player_items, shop.player_selected)
        } else {
            (&shop.counterparty_items, shop.counterparty_selected)
        }
    }

    /// `ItemTransferScreen.keyPressed(int)` / `TradeScreen.keyPressed(int)`.
    /// The engine owns every consequence; this side moves only the scroll
    /// offsets the engine does not model, then names the command.
    pub fn key_pressed(
        &mut self,
        input: crate::screens::ChromeInput,
        shop: &ShopState,
        gameplay: &GameplayState,
        carried: &[InventoryItem],
        pack: &ChromePack,
        wall_now: i64,
    ) -> ExchangeOutcome {
        use crate::screens::ChromeInput;
        let player_items = gameplay.shop_player_inventory(self.screen, carried);
        self.sync(pack, shop, &player_items);
        match input {
            ChromeInput::Up | ChromeInput::Down | ChromeInput::Sort => {
                self.description.reset_auto_scroll(wall_now);
                ExchangeOutcome::SwitchPanel
            }
            ChromeInput::ScrollPrevious => {
                self.description.reset_auto_scroll(wall_now);
                ExchangeOutcome::BrowsePrevious
            }
            ChromeInput::ScrollNext => {
                self.description.reset_auto_scroll(wall_now);
                ExchangeOutcome::BrowseNext
            }
            ChromeInput::Left | ChromeInput::Right => {
                self.description.reset_auto_scroll(wall_now);
                if input == ChromeInput::Left {
                    ExchangeOutcome::Previous
                } else {
                    ExchangeOutcome::Next
                }
            }
            ChromeInput::SoftLeft | ChromeInput::Fire => ExchangeOutcome::Confirm,
            ChromeInput::SoftRight => ExchangeOutcome::Close,
            ChromeInput::OpenPda => ExchangeOutcome::None,
        }
    }

    /// `InventoryController.render`'s black clear plus
    /// `ItemTransferScreen.render(Graphics)` / `TradeScreen.render(Graphics)`,
    /// draw for draw.
    pub fn render(
        &mut self,
        surface: &mut Surface,
        pack: &ChromePack,
        snapshot: &GameSnapshot,
        shop: &ShopState,
        wall_now: i64,
    ) {
        surface.reset_clip();
        surface.set_color(0);
        surface.fill_rect(0, 0, WIDTH, HEIGHT);
        let Some(gameplay) = snapshot.gameplay.as_ref() else {
            return;
        };
        let carried = snapshot.inventory.as_slice();
        let player_items = gameplay.shop_player_inventory(self.screen, carried);
        self.sync(pack, shop, &player_items);
        let table = &pack.data.text;
        let font1 = pack.font(1);
        let panel = self.anchor_panel();
        let (items, index) = self.focused(shop, &player_items);
        // The original indexes unchecked; an exhausted transfer list closes
        // the screen before it can be read, so the fallback is unreachable.
        let selected = items
            .get(index.max(0) as usize)
            .copied()
            .unwrap_or(ItemId(-1));

        let background = match self.screen {
            ShopScreen::Transfer => composite_id::TRANSFER_PANEL,
            ShopScreen::Trade => composite_id::TRADE_PANEL,
        };
        draw_composite(surface, pack, background, 0, 0);
        surface.set_clip(0, 0, WIDTH, HEIGHT);
        // The active panel is always a carousel, so the description always
        // takes the selected item's record.
        self.description.body_text_id = item_description_text_id(selected);
        self.description.render(surface, pack, wall_now);
        surface.set_clip(0, 0, WIDTH, HEIGHT);
        let (title_composite, title_label) = match self.screen {
            ShopScreen::Transfer => (
                composite_id::TRANSFER_ACTION_ROW,
                (|labels: &stalker_content::InventoryLabels| labels.search.as_str())
                    as InventoryLabel,
            ),
            ShopScreen::Trade => (
                composite_id::TRADE_PRICE_READOUT,
                (|labels: &stalker_content::InventoryLabels| labels.trade.as_str())
                    as InventoryLabel,
            ),
        };
        draw_inventory_caption(surface, pack, title_composite, title_label, 26, 3);
        draw_inventory_caption(
            surface,
            pack,
            composite_id::TRANSFER_WEIGHT_READOUT,
            |labels| &labels.info,
            26,
            45,
        );
        let prompt = match (self.screen, shop.player_panel_active) {
            (ShopScreen::Transfer, true) => 372,
            (ShopScreen::Transfer, false) => 10,
            (ShopScreen::Trade, true) => 375,
            (ShopScreen::Trade, false) => 376,
        };
        hud::draw_soft_keys(surface, pack, gameplay, 1, 0, prompt, true);
        hud::draw_soft_keys(surface, pack, gameplay, 0, 1, 6, true);

        // The surviving N70 Russian table left these two labels in English;
        // draw the language tree's wording through the same active bitmap
        // face as every other localized row.
        let weight_label = inventory_label_glyphs(pack, |labels| &labels.weight)
            .unwrap_or_else(|| text_glyphs_signed(table, 309));
        draw_glyph_run(
            surface,
            font1,
            &weight_label,
            composite_part_x(pack, panel, 6),
            composite_part_y(pack, panel, 6),
            5,
        );
        if self.screen == ShopScreen::Trade {
            let price_label = inventory_label_glyphs(pack, |labels| &labels.price)
                .unwrap_or_else(|| text_glyphs_signed(table, 310));
            draw_glyph_run(
                surface,
                font1,
                &price_label,
                composite_part_x(pack, panel, 10),
                composite_part_y(pack, panel, 10),
                5,
            );
        }

        // Carried / maximum weight, then the selected item's own weight.
        let mut weight_glyphs =
            generated_value(&tenths_decimal_glyphs(carried_weight_tenths(carried)));
        append_styled(
            &mut weight_glyphs,
            &highlighted_value_suffix(&text_glyphs_signed(table, 65), true),
        );
        append_styled(
            &mut weight_glyphs,
            &generated_value(&unsigned_decimal_glyphs(
                gameplay.player.maximum_carry_weight_tenths / 10,
            )),
        );
        append_styled(
            &mut weight_glyphs,
            &highlighted_value_suffix(&text_glyphs_signed(table, 64), false),
        );
        let carried_part = if self.screen == ShopScreen::Trade {
            12
        } else {
            10
        };
        draw_styled_run(
            surface,
            pack,
            &weight_glyphs,
            composite_part_x(pack, panel, carried_part),
            composite_part_y(pack, panel, carried_part),
            5,
        );
        let mut item_weight = generated_value(&tenths_decimal_glyphs(item_weight_tenths(selected)));
        append_styled(
            &mut item_weight,
            &highlighted_value_suffix(&text_glyphs_signed(table, 64), false),
        );
        draw_styled_run(
            surface,
            pack,
            &item_weight,
            composite_part_x(pack, panel, 7),
            composite_part_y(pack, panel, 7),
            5,
        );

        if self.screen == ShopScreen::Trade {
            // The sell margin: the player's own strip shows half price.
            // One price owner for both the transaction and its readout. The
            // recovered table remains available under strict policy; shipped
            // play shows the same AK/PDA overrides it actually debits.
            let price = stalker_engine::items::balanced_item_price(
                selected,
                gameplay.modern_weapon_balance,
            );
            let shown = if !shop.player_panel_active && shop.counterparty_items_free {
                0
            } else if shop.player_panel_active {
                price / 2
            } else {
                price
            };
            let mut price_glyphs = generated_value(&unsigned_decimal_glyphs(shown));
            append_styled(
                &mut price_glyphs,
                &highlighted_value_suffix(&text_glyphs_signed(table, 66), false),
            );
            draw_styled_run(
                surface,
                pack,
                &price_glyphs,
                composite_part_x(pack, panel, 11),
                composite_part_y(pack, panel, 11),
                5,
            );
            let mut money = number_sprite_ids(snapshot.money, false);
            let last = money.len() - 1;
            money[last] = sprite_id::MONEY_UNIT_GLYPH.0 as i16;
            draw_sprite_run(
                surface,
                pack,
                &money,
                composite_part_x(pack, panel, 13),
                composite_part_y(pack, panel, 13),
                sprite_run_anchor::HORIZONTAL_CENTER,
            );
        }

        // Both strips draw; only the focused one is outlined.
        self.player
            .render_run(surface, pack, &player_items, shop.player_count);
        if shop.player_panel_active {
            self.player.draw_outline(
                surface,
                pack,
                &player_items,
                shop.player_selected,
                EQUIPPED_OUTLINE_COLOR,
            );
        }
        self.counterparty.render_run(
            surface,
            pack,
            &shop.counterparty_items,
            shop.counterparty_count,
        );
        if !shop.player_panel_active {
            self.counterparty.draw_outline(
                surface,
                pack,
                &shop.counterparty_items,
                shop.counterparty_selected,
                EQUIPPED_OUTLINE_COLOR,
            );
        }
        surface.reset_clip();
    }
}

// ---------------------------------------------------------------------------
// `CharacterScreen` (pause-menu Character row, controller context 5).
// ---------------------------------------------------------------------------

/// What one character key press asks the flow to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CharacterOutcome {
    None,
    /// `showScreen(listMenuScreen, PAUSE_MENU)`.
    BackToPauseMenu,
    /// `GameState.upgradeAttribute(selected)` — the host applies it.
    UpgradeAttribute(i8),
}

/// The recovered stats screen. The cursor is the one piece of state Java
/// keeps on the screen instance across activations (`activate` is
/// `return true;`), so [`crate::screens::PlayChrome`] owns this across
/// opens.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CharacterChrome {
    /// Three upgradable attributes, indices 0..=2.
    pub selected_attribute_index: i8,
}

impl CharacterChrome {
    /// `CharacterScreen.keyPressed(int)`. The wraps are asymmetric in the
    /// original: up tests `== -1`, down tests `> 2`.
    pub fn key_pressed(&mut self, input: crate::screens::ChromeInput) -> CharacterOutcome {
        use crate::screens::ChromeInput;
        match input {
            ChromeInput::Up => {
                self.selected_attribute_index = self.selected_attribute_index.wrapping_sub(1);
                if self.selected_attribute_index == -1 {
                    self.selected_attribute_index = 2;
                }
                CharacterOutcome::None
            }
            ChromeInput::Down => {
                self.selected_attribute_index = self.selected_attribute_index.wrapping_add(1);
                if self.selected_attribute_index > 2 {
                    self.selected_attribute_index = 0;
                }
                CharacterOutcome::None
            }
            ChromeInput::SoftRight => CharacterOutcome::BackToPauseMenu,
            ChromeInput::SoftLeft | ChromeInput::Right => {
                CharacterOutcome::UpgradeAttribute(self.selected_attribute_index)
            }
            _ => CharacterOutcome::None,
        }
    }

    /// `InventoryController.render` (the black clear) +
    /// `CharacterScreen.render(Graphics)`, draw for draw.
    pub fn render(&self, surface: &mut Surface, pack: &ChromePack, snapshot: &GameSnapshot) {
        surface.reset_clip();
        surface.set_color(0);
        surface.fill_rect(0, 0, WIDTH, HEIGHT);
        let Some(gameplay) = snapshot.gameplay.as_ref() else {
            return;
        };
        let table = &pack.data.text;
        let rows = composite_id::CHARACTER_STAT_ROWS;
        draw_composite(surface, pack, composite_id::CHARACTER_PANEL, 0, 0);
        surface.set_clip(0, 0, WIDTH, HEIGHT);
        draw_inventory_caption(
            surface,
            pack,
            crate::sprites::CompositeId(86),
            |labels| &labels.character,
            18,
            3,
        );
        draw_inventory_caption(
            surface,
            pack,
            crate::sprites::CompositeId(85),
            |labels| &labels.parameters,
            119,
            48,
        );

        let level = snapshot
            .attributes
            .get("player-level")
            .copied()
            .unwrap_or(0);
        let level_glyphs = concat_glyphs(
            &text_glyphs_signed(table, 39),
            &unsigned_decimal_glyphs(level),
        );
        draw_glyph_run(
            surface,
            pack.font(0),
            &level_glyphs,
            composite_part_x(pack, rows, 0),
            composite_part_y(pack, rows, 0),
            4,
        );

        // `attributeAllocationSummary()` / `characterStatValues()`.
        let counts = gameplay.player.attribute_upgrade_counts;
        let spent = counts[0] + counts[1] + counts[2];
        let stats = [
            gameplay.displayed_weapon_accuracy(),
            gameplay.player.maximum_health,
            gameplay.player.bullet_defense_percent,
            gameplay.player.radiation_defense_percent,
            gameplay.player.anomaly_defense_percent,
        ];

        // Three rows, each written out in full in the original; the label's
        // font index is 0 when the row is selected and 1 otherwise, and only
        // the selected row draws the `+` marker.
        for (row, (label_text_id, label_part, value_part)) in
            [(68usize, 2, 3), (74, 4, 5), (75, 6, 7)]
                .into_iter()
                .enumerate()
        {
            let font_index = usize::from(self.selected_attribute_index != row as i8);
            draw_text(
                surface,
                table,
                pack.font(font_index),
                label_text_id,
                composite_part_x(pack, rows, label_part),
                composite_part_y(pack, rows, label_part),
                4,
            );
            let value_x = composite_part_x(pack, rows, value_part);
            let value_y = composite_part_y(pack, rows, value_part);
            let value_glyphs = unsigned_decimal_glyphs(counts[row]);
            draw_glyph_run(
                surface,
                pack.font(font_index),
                &value_glyphs,
                value_x,
                value_y,
                6,
            );
            if self.selected_attribute_index == row as i8 {
                draw_text(
                    surface,
                    table,
                    pack.font(font_index),
                    67,
                    value_x + 10,
                    value_y,
                    5,
                );
            }
        }

        // Five derived statistics, each an amber run whose last slot is a
        // sign glyph — except the second, maximum health, which is given
        // `SpriteId.MISSING` and so draws no unit at all.
        for (stat, part) in [(0usize, 14), (1, 15), (2, 16), (3, 17), (4, 18)] {
            let mut run = number_sprite_ids(stats[stat], true);
            let last = run.len() - 1;
            run[last] = if stat == 1 {
                -2
            } else if stats[stat] < 0 {
                sprite_id::STAT_NEGATIVE_GLYPH.0 as i16
            } else {
                sprite_id::STAT_POSITIVE_GLYPH.0 as i16
            };
            draw_sprite_run(
                surface,
                pack,
                &run,
                composite_part_x(pack, rows, part),
                composite_part_y(pack, rows, part),
                sprite_run_anchor::RIGHT,
            );
        }

        // Unspent points and the carry-capacity readout.
        let mut points_glyphs = regular_text(&text_glyphs_signed(table, 77));
        append_styled(
            &mut points_glyphs,
            &generated_value(&unsigned_decimal_glyphs(level - spent)),
        );
        draw_styled_run(
            surface,
            pack,
            &points_glyphs,
            composite_part_x(pack, rows, 12),
            composite_part_y(pack, rows, 12),
            4,
        );
        let mut weight_glyphs = generated_value(&unsigned_decimal_glyphs(
            gameplay.player.maximum_carry_weight_tenths / 10,
        ));
        append_styled(
            &mut weight_glyphs,
            &highlighted_value_suffix(&text_glyphs_signed(table, 64), false),
        );
        draw_styled_run(
            surface,
            pack,
            &weight_glyphs,
            composite_part_x(pack, rows, 13),
            composite_part_y(pack, rows, 13),
            5,
        );

        // The experience bar: three stacked fills whose width is the level
        // out of ten, over the combined width of CHARACTER_PANEL's nested
        // parts 8..10 (part 5 nests the bar composite; part 8 supplies the
        // origin and height).
        let panel = composite_id::CHARACTER_PANEL;
        let bar_width = composite_part_bounds(pack, panel, 5, 8)[2]
            + composite_part_bounds(pack, panel, 5, 9)[2]
            + composite_part_bounds(pack, panel, 5, 10)[2];
        let row_height = (composite_part_bounds(pack, panel, 5, 8)[3] / 3) - 1;
        let bar_x = composite_part_bounds(pack, panel, 5, 8)[0];
        let bar_y = (composite_part_bounds(pack, panel, 5, 8)[1] + row_height) + 1;
        let filled = (bar_width * level) / 10;
        let third = row_height / 3;
        surface.set_color(1_594_115);
        surface.fill_rect(bar_x, bar_y, filled, third);
        surface.set_color(2_670_136);
        surface.fill_rect(bar_x, bar_y + third, filled, third);
        surface.set_color(1_594_115);
        surface.fill_rect(bar_x, bar_y + (2 * row_height) / 3, filled, third);

        hud::draw_soft_keys(surface, pack, gameplay, 1, 0, 391, true);
        hud::draw_soft_keys(surface, pack, gameplay, 0, 1, 6, true);
        surface.reset_clip();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shipped_specs() -> [(i32, i32); 4] {
        ChromePack::default_weapon_specs()
    }

    fn shared_digit_page() -> CodePage {
        CodePage::new(
            vec![
                'о', '1', '2', '3', '4', 's', '6', '7', '8', '9', ':', '.', ',', '%', 'а', 'ч',
                'к', 'в', '+', '-', 'г', 'k', 'g', 'м', 'm',
            ],
            vec![(0, '0'), (5, '5')],
        )
    }

    #[test]
    fn numeric_tokens_do_not_turn_shared_letter_cells_yellow() {
        let page = shared_digit_page();
        // `очков`: both Cyrillic о letters share digit zero's atlas cell.
        assert_eq!(
            numeric_token_mask(Some(&page), &[0, 15, 16, 0, 17]),
            vec![false; 5]
        );
        assert_eq!(numeric_token_mask(Some(&page), &[0]), vec![false]);
        assert_eq!(
            numeric_token_mask(Some(&page), &[5, 11]),
            vec![false, false],
            "sentence-final English s is not digit 5"
        );

        // Definite multi-digit and decimal values still include the shared
        // zero/five cells once the complete token establishes their meaning.
        assert_eq!(
            numeric_token_mask(Some(&page), &[2, 5, -1, 1, 0, 0, -1, 0, 12, 5]),
            vec![true, true, false, true, true, true, false, true, true, true]
        );
        assert_eq!(
            numeric_token_mask(Some(&page), &[5, 0]),
            vec![true, true],
            "Flash's 50 is numeric even though both cells also read as letters"
        );
        assert_eq!(
            numeric_token_mask(Some(&page), &[14, 5, 5, 10]),
            vec![false; 4],
            "two shared letter cells inside a word are still prose"
        );
        // A single shared-cell zero is numeric after a stat delimiter, while
        // the sentence-ending point remains regular text.
        assert_eq!(
            numeric_token_mask(Some(&page), &[10, -1, 0, 11]),
            vec![false, false, true, false]
        );
        assert_eq!(
            numeric_token_mask(Some(&page), &[18, 6, 0, 13]),
            vec![true; 4],
            "the whole +60% token uses the highlight face"
        );
        assert_eq!(
            numeric_token_mask(Some(&page), &[1, 0, 0, -1, 13]),
            vec![true; 5],
            "a separated percent suffix remains part of the value"
        );
        assert_eq!(
            numeric_token_mask(Some(&page), &[18, 6, 0, -1, 16, 20]),
            vec![true; 6],
            "the Cyrillic kg suffix is highlighted with its value"
        );
        assert_eq!(
            numeric_token_mask(Some(&page), &[19, 1, 0, -1, 21, 22]),
            vec![true; 6],
            "the Latin kg suffix is highlighted with its value"
        );
        assert_eq!(
            numeric_token_mask(Some(&page), &[9, 23, 23]),
            vec![true; 3],
            "the authored Cyrillic 9mm quantity is one highlighted value"
        );
        assert!(highlighted_value_suffix(&[21, 22], false)
            .iter()
            .all(|glyph| glyph.highlighted));
        assert_eq!(
            highlighted_value_suffix(&[21, 22, 10], true)
                .iter()
                .map(|glyph| glyph.highlighted)
                .collect::<Vec<_>>(),
            vec![true, true, false],
            "the carry-weight slash stays regular"
        );
    }

    #[test]
    fn numeric_item_paragraphs_are_the_reviewed_authored_rows() {
        for text_id in [317, 318, 319, 325, 326, 327, 328, 329] {
            assert!(
                !item_paragraph_has_numbers(text_id, 0),
                "model-name paragraph {text_id} must remain regular"
            );
        }
        assert!(item_paragraph_has_numbers(317, 1));
        assert!(item_paragraph_has_numbers(319, 2));
        assert!(
            !item_paragraph_has_numbers(325, 1),
            "SSP-99's almost-100% sentence is ordinary description prose"
        );
        assert!(item_paragraph_has_numbers(325, 2));
        assert!(item_paragraph_has_numbers(326, 1));
        assert!(item_paragraph_has_numbers(327, 1));
        assert!(
            !item_paragraph_has_numbers(328, 1),
            "Groza's 70-percent-unified sentence is ordinary description prose"
        );
        assert!(item_paragraph_has_numbers(328, 2));
        assert!(item_paragraph_has_numbers(328, 7));
        assert!(item_paragraph_has_numbers(329, 7));
        assert!(!item_paragraph_has_numbers(330, 1));
        assert!(item_paragraph_has_numbers(330, 2));
        assert!(!item_paragraph_has_numbers(335, 1));
        assert!(item_paragraph_has_numbers(335, 5));
        assert!(!item_paragraph_has_numbers(329, 0));
        assert!(item_paragraph_has_numbers(329, 2));
        assert!(!item_paragraph_has_numbers(329, 1));
        assert!(!item_paragraph_has_numbers(314, 0));
    }

    #[test]
    fn weapon_descriptions_take_accuracy_and_damage_from_live_balance() {
        for (text_id, accuracy_paragraph, damage_paragraph, accuracy, damage) in [
            (326, 2, 3, 45, 1),
            (327, 3, 4, 35, 3),
            (328, 4, 5, 60, 2),
            (329, 4, 5, 85, 2),
        ] {
            let specs = shipped_specs();
            assert_eq!(
                weapon_description_stat(&specs, text_id, accuracy_paragraph),
                Some(accuracy)
            );
            assert_eq!(
                weapon_description_stat(&specs, text_id, damage_paragraph),
                Some(damage)
            );
            assert_eq!(weapon_description_stat(&specs, text_id, 0), None);
        }

        let page = shared_digit_page();
        let styled = style_weapon_stat_paragraph(
            &shipped_specs(),
            Some(&page),
            326,
            2,
            &[14, 10, SPACE_GLYPH as i8, 7, 5, 11],
        )
        .expect("Fort accuracy is a live stat row");
        assert_eq!(
            styled,
            vec![
                StyledGlyph {
                    glyph: 14,
                    highlighted: false,
                },
                StyledGlyph {
                    glyph: 10,
                    highlighted: false,
                },
                StyledGlyph {
                    glyph: SPACE_GLYPH as i8,
                    highlighted: false,
                },
                StyledGlyph {
                    glyph: 4,
                    highlighted: true,
                },
                StyledGlyph {
                    glyph: 5,
                    highlighted: true,
                },
                StyledGlyph {
                    glyph: 11,
                    highlighted: false,
                },
            ]
        );
    }

    #[test]
    fn item_bounds_center_on_the_upper_pixel() {
        assert_eq!(grid_span_width(21), 24);
        assert_eq!(centered_item_horizontal_offset(24, 21), 2);
        assert_eq!(centered_item_vertical_offset(16, 15), 0);
        assert_eq!(centered_item_vertical_offset(16, 14), 1);
        assert_eq!(centered_item_vertical_offset(16, 19), -2);
        assert_eq!(centered_item_vertical_offset(16, 20), -2);
    }

    #[test]
    fn every_carousel_item_shares_the_authored_row_origin() {
        assert_eq!(carousel_item_origin(17, 166, 24, 21), (19, 166));
        assert_eq!(carousel_item_origin(41, 166, 24, 13), (47, 166));
        assert_eq!(carousel_item_origin(65, 166, 8, 8), (65, 166));
    }

    #[test]
    fn shared_carousel_relatching_retains_and_clamps_one_cursor() {
        assert_eq!(ItemCarouselChrome::clamp_selection(4, 8), 4);
        assert_eq!(
            ItemCarouselChrome::clamp_selection(4, 4),
            3,
            "removing the selected tail lands on the new tail"
        );
        assert_eq!(ItemCarouselChrome::clamp_selection(4, 0), 0);
    }

    #[test]
    fn equipment_mutations_follow_the_selected_occurrence_to_its_new_slot() {
        let mut chrome = EquipmentChrome {
            selected_index: 3,
            pending_selected_item: Some(stalker_engine::items::InventoryItemId(4)),
            ..EquipmentChrome::default()
        };
        let reordered = [
            InventoryItem {
                id: stalker_engine::items::InventoryItemId(1),
                item_type: ItemId(116),
            },
            InventoryItem {
                id: stalker_engine::items::InventoryItemId(4),
                item_type: ItemId(125),
            },
            InventoryItem {
                id: stalker_engine::items::InventoryItemId(2),
                item_type: ItemId(101),
            },
            InventoryItem {
                id: stalker_engine::items::InventoryItemId(3),
                item_type: ItemId(103),
            },
        ];

        assert!(chrome.resolve_pending_selection(&reordered));
        assert_eq!(chrome.selected_slot(), 1);
        assert_eq!(chrome.selected_item(&reordered), ItemId(125));
        assert!(!chrome.resolve_pending_selection(&reordered));
    }

    #[test]
    fn carousel_relatch_preserves_a_valid_pixel_viewport() {
        let mut carousel = ItemCarouselChrome {
            visible_width: 6,
            content_width: 10,
            scroll_offset_x: -2,
            ..ItemCarouselChrome::default()
        };

        // One item appeared beyond the right edge. The selection is still
        // visible at x=3, so neither its index nor the strip origin moves.
        carousel.content_width = 11;
        carousel.relatch_metrics(5, 1);
        assert_eq!(carousel.scroll_offset_x, -2);

        // A tail removal can invalidate the old origin; only then is it
        // clamped back to the end of the shorter content.
        carousel.content_width = 7;
        carousel.relatch_metrics(5, 1);
        assert_eq!(carousel.scroll_offset_x, -1);
    }

    #[test]
    fn scrolled_carousels_retain_the_panel_grid_phase() {
        let mut carousel = ItemCarouselChrome {
            // The recovered panel anchors are 145 pixels apart because the
            // latter includes the terminal grid line. Layout owns the 144
            // complete pixels before it.
            visible_width: grid_viewport_width(17, 162),
            content_width: 176,
            ..ItemCarouselChrome::default()
        };

        carousel.relatch_metrics(160, 16);
        assert_eq!(carousel.visible_width, 144);
        assert_eq!(carousel.scroll_offset_x, -32);
        assert_eq!(
            carousel
                .scroll_offset_x
                .rem_euclid(INVENTORY_GRID_CELL_WIDTH),
            0
        );
    }

    #[test]
    fn inventory_items_occupy_complete_grid_cells() {
        assert_eq!(grid_span_width(1), 8);
        assert_eq!(grid_span_width(8), 8);
        assert_eq!(grid_span_width(9), 16);
        assert_eq!(grid_span_width(21), 24);
        assert_eq!(grid_span_width(46), 48);
    }

    #[test]
    fn selection_tiles_use_grid_spans_and_one_complete_row_rectangle() {
        assert_eq!(viewport_extent(100, 140), 40);
        assert_eq!(viewport_extent(102, 140), 38);
        assert_eq!(grid_viewport_width(17, 162), 144);
        assert_eq!(grid_viewport_width(17, 161), 144);
        assert_eq!(outline_extent(grid_span_width(21)), 23);
        assert_eq!(outline_extent(grid_span_width(15)), 15);
        assert_eq!(outline_extent(8), 7);
        assert_eq!(outline_extent(1), 0);

        let carousel = ItemCarouselChrome {
            bounds_x: 2,
            bounds_y: 5,
            visible_width: 4,
            visible_height: 5,
            ..ItemCarouselChrome::default()
        };
        let mut surface = Surface::new(10, 10);
        carousel.set_viewport_clip(&mut surface);
        surface.set_color(0x12_34_56);
        surface.fill_rect(0, 0, 10, 10);
        assert_eq!(surface.pixel(2, 4), [0; 4]);
        assert_eq!(surface.pixel(2, 5), [0x12, 0x34, 0x56, 0xff]);
        assert_eq!(surface.pixel(5, 9), [0x12, 0x34, 0x56, 0xff]);
        assert_eq!(surface.pixel(6, 9), [0; 4]);

        // There is deliberately no equipment-specific clip: every carousel
        // enters through the one viewport checked above.
    }

    #[test]
    fn item_sprites_map_the_recovered_table() {
        assert_eq!(item_sprite_id(ItemId(116)).0, 53, "the Fort-12 pistol");
        assert_eq!(item_sprite_id(ItemId(110)).0, 61, "the leather jacket");
        assert_eq!(
            item_sprite_id(ItemId(105)).0,
            -2,
            "UNRESOLVED_105 is MISSING"
        );
        assert_eq!(item_sprite_id(ItemId(0)).0, -2);
        assert_eq!(item_sprite_id(ItemId(-1)).0, -2);
    }

    #[test]
    fn the_description_text_is_an_offset_from_the_first_item() {
        assert_eq!(item_description_text_id(ItemId(101)), 311);
        assert_eq!(item_description_text_id(ItemId(126)), 336);
        // No range check: an ID below the first item addresses an earlier
        // record rather than falling back.
        assert_eq!(item_description_text_id(ItemId(100)), 310);
    }

    #[test]
    fn the_attribute_cursor_wraps_through_three() {
        let mut screen = CharacterChrome::default();
        let mut seen = Vec::new();
        for _ in 0..7 {
            screen.key_pressed(crate::screens::ChromeInput::Down);
            seen.push(screen.selected_attribute_index);
        }
        assert_eq!(seen, vec![1, 2, 0, 1, 2, 0, 1]);
        let mut up = CharacterChrome::default();
        let mut seen = Vec::new();
        for _ in 0..7 {
            up.key_pressed(crate::screens::ChromeInput::Up);
            seen.push(up.selected_attribute_index);
        }
        assert_eq!(seen, vec![2, 1, 0, 2, 1, 0, 2]);
    }

    #[test]
    fn the_left_soft_key_and_right_direction_request_the_selected_upgrade() {
        let mut screen = CharacterChrome::default();
        assert_eq!(
            screen.key_pressed(crate::screens::ChromeInput::SoftLeft),
            CharacterOutcome::UpgradeAttribute(0)
        );
        screen.key_pressed(crate::screens::ChromeInput::Down);
        assert_eq!(
            screen.key_pressed(crate::screens::ChromeInput::SoftLeft),
            CharacterOutcome::UpgradeAttribute(1)
        );
        assert_eq!(
            screen.key_pressed(crate::screens::ChromeInput::Right),
            CharacterOutcome::UpgradeAttribute(1)
        );
        assert_eq!(
            screen.key_pressed(crate::screens::ChromeInput::SoftRight),
            CharacterOutcome::BackToPauseMenu
        );
    }
}
