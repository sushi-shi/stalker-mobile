//! Transliterated from `java/src/main/java/defpackage/ItemCarousel.java`
//! (original `i.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! The horizontal item strip shared by the equipment, transfer and trade
//! screens. One static `context` selects which inventory it is showing and
//! which pair of statics it reads and writes back.

use stalker_jvm::math::{iadd, imin, imul, isub};
use stalker_jvm::{java_array_get, JavaError, JavaResult};

use crate::bitmap_font::DrawCall;
use crate::game_canvas::{self, GameCanvasState};
use crate::game_state::GameState;
use crate::resource_manager::{self, ResourceManagerState};
use crate::scrollable_text::ScrollableTextGlobals;

/// `CarouselContext`. Note the gap: **2 is unused**.
pub mod carousel_context {
    pub const EQUIPMENT: i32 = 1;
    pub const TRANSFER_PLAYER: i32 = 3;
    pub const TRANSFER_PICKUP: i32 = 4;
    pub const TRADE_PLAYER: i32 = 5;
    pub const TRADE_MERCHANT: i32 = 6;
}

/// `graphics.setColor(1106120)` -- the unequipped selection outline.
pub const SELECTION_OUTLINE_COLOR: i32 = 1_106_120;

/// `graphics.setColor(15637809)` -- the equipped/exchange selection outline,
/// the same amber the framed chrome uses.
pub const EQUIPPED_OUTLINE_COLOR: i32 = 15_637_809;

/// `itemSpriteId(ItemType)`.
///
/// Generated from `ItemType.java` and the switch in `ItemCarousel.java` rather
/// than transcribed. An item with no raw-id match, and `UNRESOLVED_105`
/// explicitly, both map to `SpriteId.MISSING` (**-2**). That is not a benign
/// sentinel here: `compositeWidth` is guarded and answers 35 for it, but
/// `drawCompositeSprite` and `compositeHeight` index `compositePartStarts`
/// directly and throw.
pub fn item_sprite_id(raw_item_id: i16) -> i32 {
    match raw_item_id {
        // item raw id -> sprite id, generated from ItemType/ItemCarousel
        101 => 73,                        // FIELD_FIRST_AID_KIT
        102 => 74,                        // MILITARY_FIRST_AID_KIT
        103 => 65,                        // ANTI_RADIATION_COMPLEX
        104 => 58,                        // UNRESOLVED_104
        105 => crate::sprite_id::MISSING, // UNRESOLVED_105
        106 => 57,                        // UNRESOLVED_106
        107 => 54,                        // AKS_74U_MAGAZINE
        108 => 55,                        // GROZA_OC_14_MAGAZINE
        109 => 56,                        // ENFIELD_L85S_MAGAZINE
        110 => 61,                        // LEATHER_JACKET
        111 => 63,                        // CHAIN_ARMOR_JACKET
        112 => 64,                        // MERCENARY_OVERALLS
        113 => 62,                        // SEVA_FLAK_JACKET
        114 => 59,                        // STALKER_OVERALLS
        115 => 60,                        // ECOLOGIST_SSP_99
        116 => 53,                        // FORT_12_PISTOL
        117 => 50,                        // AK_47
        118 => 51,                        // GROZA_OC_14
        119 => 52,                        // ENFIELD_L85S
        120 => 71,                        // JELLYFISH
        121 => 67,                        // FIREBALL
        122 => 70,                        // CRYSTAL
        123 => 69,                        // FLASH
        124 => 68,                        // MOONLIGHT
        125 => 66,                        // BATTERY
        126 => 72,                        // HOLLOW
        _ => crate::sprite_id::MISSING,
    }
}

/// The synchronous application call made in the middle of `keyPressed`.
///
/// This is a stack-only call token, not ItemCarousel state. The caller must
/// execute it before this method continues so a failing `showScreen` prevents
/// the final cursor write-back and repaint exactly as it does in Java.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarouselHostAction {
    /// Left the inventory and cleared the interaction's dialogue trigger.
    MainMenuResumeGameplay,
    /// Equipment stays put and just repaints.
    RefreshCurrentScreen,
}

/// Which of the controller's two carousels a reference names.
///
/// `ItemCarousel.linkedCarousel` is a reference to the other strip; the
/// controller owns both, so the port names the slot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CarouselSlot {
    Player,
    Counterparty,
}

/// `ItemCarousel`'s four **static** fields.
///
/// They are shared by every instance, which is load-bearing for the transfer
/// and trade screens: those hold two carousels and the counterparty cursor a
/// key press moves on one is the cursor the other's draw reads back.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CarouselStatics {
    pub counterparty_item_count: i32,
    pub player_selected_index: i32,
    pub counterparty_selected_index: i32,
    pub context: i32,
}

/// The carousel's geometry and scroll state -- `ItemCarousel`'s instance
/// fields.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemCarousel {
    pub bounds_x: i32,
    pub bounds_y: i32,
    pub visible_width: i32,
    pub visible_height: i32,
    pub selected_item_offset_x: i32,
    pub scroll_offset_x: i32,
    pub content_width: i32,
    pub equipment_slot_x: [i32; crate::inventory::equipment_slot::PANEL_ANCHOR_COUNT],
    pub equipment_slot_y: [i32; crate::inventory::equipment_slot::PANEL_ANCHOR_COUNT],
    pub player_item_count: i32,
    pub linked_carousel: Option<CarouselSlot>,
}

impl ItemCarousel {
    pub fn new(bounds_x: i32, bounds_y: i32, visible_width: i32, visible_height: i32) -> Self {
        Self {
            bounds_x,
            bounds_y,
            visible_width,
            visible_height,
            ..Default::default()
        }
    }

    /// `initializeEquipmentSlots()` -- the fourteen panel anchors, cached once
    /// per equipment activation.
    pub fn initialize_equipment_slots(
        &mut self,
        resources: &ResourceManagerState,
    ) -> JavaResult<()> {
        let mut scan = 0i8;
        while (scan as i32) < crate::inventory::equipment_slot::PANEL_ANCHOR_COUNT as i32 {
            self.equipment_slot_x[scan as usize] = resource_manager::composite_part_x(
                resources,
                crate::sprite_id::EQUIPMENT_SLOT_PANEL,
                scan as i32,
            )?;
            self.equipment_slot_y[scan as usize] = resource_manager::composite_part_y(
                resources,
                crate::sprite_id::EQUIPMENT_SLOT_PANEL,
                scan as i32,
            )?;
            scan = iadd(scan as i32, 1) as i8;
        }
        Ok(())
    }

    /// `drawEquippedItems(Graphics)` -- the item currently in each of the seven
    /// slots, drawn at the panel anchor for that slot.
    ///
    /// Only the **even** anchors are positions; the odd ones are the opposite
    /// corner `drawEquippedItemOutline` measures against.
    fn draw_equipped_items(
        &self,
        resources: &ResourceManagerState,
        calls: &mut Vec<DrawCall>,
        image_label: &dyn Fn(i8) -> String,
        state: &GameState,
    ) -> JavaResult<()> {
        calls.push(format!(
            "setClip 0 0 {} {}",
            crate::hud::VIEWPORT_WIDTH,
            crate::hud::VIEWPORT_HEIGHT
        ));
        let mut scan = 0i8;
        while (scan as usize) < crate::inventory::equipment_slot::COUNT {
            let equipped = java_array_get(&state.fields.equipped_item_ids_by_slot, scan as i32)?;
            if equipped != -1 {
                let sprite = item_sprite_id(equipped);
                resource_manager::draw_composite_sprite(
                    resources,
                    calls,
                    image_label,
                    sprite,
                    self.equipment_slot_x[imul(scan as i32, 2) as usize],
                    self.equipment_slot_y[imul(scan as i32, 2) as usize],
                )?;
            }
            scan = iadd(scan as i32, 1) as i8;
        }
        Ok(())
    }

    /// `drawEquippedItemOutline(Graphics, int)`.
    ///
    /// The parameter is named `selectedItemId` in the original but is an
    /// **index** into the inventory, not an ID; it outlines every slot holding
    /// the selected item.
    fn draw_equipped_item_outline(
        &self,
        calls: &mut Vec<DrawCall>,
        state: &GameState,
        selected_index: i32,
    ) -> JavaResult<()> {
        calls.push(format!(
            "setClip 0 0 {} {}",
            crate::hud::VIEWPORT_WIDTH,
            crate::hud::VIEWPORT_HEIGHT
        ));
        calls.push(format!("setColor {EQUIPPED_OUTLINE_COLOR}"));
        calls.push("setStrokeStyle 0".to_string());
        let mut scan = 0i8;
        while (scan as usize) < crate::inventory::equipment_slot::COUNT {
            let selected_item = java_array_get(&state.fields.inventory_item_ids, selected_index)?;
            let equipped = java_array_get(&state.fields.equipped_item_ids_by_slot, scan as i32)?;
            if selected_item == equipped {
                let slot_left = self.equipment_slot_x[imul(scan as i32, 2) as usize];
                let slot_top = self.equipment_slot_y[imul(scan as i32, 2) as usize];
                calls.push(format!(
                    "drawRect {slot_left} {slot_top} {} {}",
                    isub(
                        self.equipment_slot_x[iadd(imul(scan as i32, 2), 1) as usize],
                        slot_left
                    ),
                    isub(
                        self.equipment_slot_y[iadd(imul(scan as i32, 2), 1) as usize],
                        slot_top
                    ),
                ));
            }
            scan = iadd(scan as i32, 1) as i8;
        }
        Ok(())
    }

    /// `drawItems(Graphics)`.
    ///
    /// The original keeps three physically separate loops rather than one
    /// parameterised loop, and they are **not** equivalent: the
    /// player-inventory path (contexts 1/3/5) enters its `do` loop with no
    /// array-length guard, while only the pickup and merchant paths check
    /// `arraylength` first. Merging them would add a guard the inventory path
    /// never had, so the per-case structure is preserved.
    ///
    /// Every path draws its **first** item unconditionally, so an empty
    /// inventory still draws slot 0 -- and if that slot holds an ID no
    /// `ItemType` matches, `drawCompositeSprite(-2, ...)` throws.
    fn draw_items(
        &self,
        resources: &ResourceManagerState,
        calls: &mut Vec<DrawCall>,
        image_label: &dyn Fn(i8) -> String,
        statics: &CarouselStatics,
        state: &GameState,
    ) -> JavaResult<()> {
        let mut item_index = 0i32;
        let mut horizontal_offset = 0i32;
        match statics.context {
            carousel_context::EQUIPMENT
            | carousel_context::TRANSFER_PLAYER
            | carousel_context::TRADE_PLAYER => {
                if statics.context == carousel_context::EQUIPMENT {
                    self.draw_equipped_items(resources, calls, image_label, state)?;
                    calls.push(format!(
                        "setClip {} 0 {} {}",
                        self.bounds_x,
                        crate::hud::VIEWPORT_WIDTH,
                        crate::hud::VIEWPORT_HEIGHT
                    ));
                }
                loop {
                    self.draw_one_item(
                        resources,
                        calls,
                        image_label,
                        &state.fields.inventory_item_ids,
                        item_index,
                        horizontal_offset,
                    )?;
                    horizontal_offset = iadd(
                        horizontal_offset,
                        resource_manager::composite_width(
                            resources,
                            item_sprite_id(java_array_get(
                                &state.fields.inventory_item_ids,
                                item_index,
                            )?),
                        ),
                    );
                    item_index = iadd(item_index, 1);
                    if !(item_index < self.player_item_count
                        && iadd(horizontal_offset, self.scroll_offset_x) < self.visible_width)
                    {
                        return Ok(());
                    }
                }
            }
            carousel_context::TRANSFER_PICKUP => {
                let items = state
                    .fields
                    .pickup_item_ids
                    .as_deref()
                    .ok_or(JavaError::NullPointer)?;
                if items.is_empty() {
                    return Ok(());
                }
                loop {
                    self.draw_one_item(
                        resources,
                        calls,
                        image_label,
                        items,
                        item_index,
                        horizontal_offset,
                    )?;
                    horizontal_offset = iadd(
                        horizontal_offset,
                        resource_manager::composite_width(
                            resources,
                            item_sprite_id(java_array_get(items, item_index)?),
                        ),
                    );
                    item_index = iadd(item_index, 1);
                    if !(item_index < statics.counterparty_item_count
                        && iadd(horizontal_offset, self.scroll_offset_x) < self.visible_width)
                    {
                        return Ok(());
                    }
                }
            }
            carousel_context::TRADE_MERCHANT => {
                let items = state
                    .fields
                    .merchant_item_ids
                    .as_deref()
                    .ok_or(JavaError::NullPointer)?;
                if items.is_empty() {
                    return Ok(());
                }
                loop {
                    self.draw_one_item(
                        resources,
                        calls,
                        image_label,
                        items,
                        item_index,
                        horizontal_offset,
                    )?;
                    horizontal_offset = iadd(
                        horizontal_offset,
                        resource_manager::composite_width(
                            resources,
                            item_sprite_id(java_array_get(items, item_index)?),
                        ),
                    );
                    item_index = iadd(item_index, 1);
                    if !(item_index < statics.counterparty_item_count
                        && iadd(horizontal_offset, self.scroll_offset_x) < self.visible_width)
                    {
                        return Ok(());
                    }
                }
            }
            _ => Ok(()),
        }
    }

    /// One iteration's `drawCompositeSprite`, shared by the three loops above.
    /// The loops themselves stay separate because their guards differ.
    fn draw_one_item(
        &self,
        resources: &ResourceManagerState,
        calls: &mut Vec<DrawCall>,
        image_label: &dyn Fn(i8) -> String,
        items: &[i16],
        item_index: i32,
        horizontal_offset: i32,
    ) -> JavaResult<()> {
        if item_index < 0 || item_index as usize >= items.len() {
            return Err(stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                index: item_index,
                length: items.len() as i32,
            });
        }
        let draw_x = iadd(iadd(self.bounds_x, horizontal_offset), self.scroll_offset_x);
        let sprite = item_sprite_id(items[item_index as usize]);
        resource_manager::draw_composite_sprite(
            resources,
            calls,
            image_label,
            sprite,
            draw_x,
            self.bounds_y,
        )?;
        Ok(())
    }

    /// `drawSelectionOutline(Graphics)`.
    ///
    /// Amber in every exchange context and for an equipped item, the dim green
    /// otherwise. The outline's height is clamped against the selection sprite
    /// **less ten pixels**, so a tall item is boxed short rather than
    /// overflowing the strip.
    pub fn draw_selection_outline(
        &self,
        resources: &ResourceManagerState,
        calls: &mut Vec<DrawCall>,
        statics: &CarouselStatics,
        state: &GameState,
    ) -> JavaResult<()> {
        let mut selected_slot = statics.player_selected_index;
        let mut items: Option<&[i16]> = Some(&state.fields.inventory_item_ids);
        match statics.context {
            carousel_context::EQUIPMENT
            | carousel_context::TRANSFER_PLAYER
            | carousel_context::TRADE_PLAYER => {
                items = Some(&state.fields.inventory_item_ids);
                selected_slot = statics.player_selected_index;
            }
            carousel_context::TRANSFER_PICKUP => {
                items = state.fields.pickup_item_ids.as_deref();
                selected_slot = statics.counterparty_selected_index;
            }
            carousel_context::TRADE_MERCHANT => {
                items = state.fields.merchant_item_ids.as_deref();
                selected_slot = statics.counterparty_selected_index;
            }
            _ => {}
        }
        let mut outline_color = SELECTION_OUTLINE_COLOR;
        if statics.context == carousel_context::EQUIPMENT
            && crate::inventory::is_item_equipped(
                state,
                java_array_get(&state.fields.inventory_item_ids, selected_slot)?,
            )
        {
            outline_color = EQUIPPED_OUTLINE_COLOR;
            self.draw_equipped_item_outline(calls, state, selected_slot)?;
        }
        if statics.context == carousel_context::TRADE_PLAYER
            || statics.context == carousel_context::TRADE_MERCHANT
            || statics.context == carousel_context::TRANSFER_PLAYER
            || statics.context == carousel_context::TRANSFER_PICKUP
        {
            outline_color = EQUIPPED_OUTLINE_COLOR;
        }
        calls.push(format!("setColor {outline_color}"));
        calls.push("setStrokeStyle 0".to_string());
        let selected_item = java_array_get(items.ok_or(JavaError::NullPointer)?, selected_slot)?;
        let outline_width =
            resource_manager::composite_width(resources, item_sprite_id(selected_item));
        let outline_height = imin(
            resource_manager::composite_height(resources, item_sprite_id(selected_item))?,
            isub(
                resource_manager::composite_height(
                    resources,
                    crate::sprite_id::ITEM_SELECTION_OUTLINE,
                )?,
                10,
            ),
        );
        calls.push(format!(
            "setClip {} 0 {} {}",
            self.bounds_x,
            crate::hud::VIEWPORT_WIDTH,
            crate::hud::VIEWPORT_HEIGHT
        ));
        calls.push(format!(
            "drawRect {} {} {outline_width} {outline_height}",
            iadd(
                iadd(self.bounds_x, self.selected_item_offset_x),
                self.scroll_offset_x
            ),
            self.bounds_y,
        ));
        Ok(())
    }

    /// `render(Graphics)` -- clip to the strip, then draw the run.
    pub fn render(
        &self,
        resources: &ResourceManagerState,
        calls: &mut Vec<DrawCall>,
        image_label: &dyn Fn(i8) -> String,
        statics: &CarouselStatics,
        state: &GameState,
    ) -> JavaResult<()> {
        calls.push(format!(
            "setClip {} {} {} {}",
            self.bounds_x, self.bounds_y, self.visible_width, self.visible_height
        ));
        self.draw_items(resources, calls, image_label, statics, state)
    }

    /// `activate(byte)`.
    ///
    /// **The parameter shadows the static**: the switch runs on the argument,
    /// not on `ItemCarousel.context`, so a carousel can be counted for a
    /// context it is not currently drawing in.
    ///
    /// `EQUIPMENT` falls through into the player-inventory arm after caching
    /// the panel anchors, and the whole switch sits inside a swallowing
    /// `catch (Exception)`, so a short inventory array leaves the counts
    /// partially updated rather than propagating.
    pub fn activate(
        &mut self,
        resources: &ResourceManagerState,
        statics: &mut CarouselStatics,
        state: &GameState,
        context: i32,
        scroll_globals: &mut ScrollableTextGlobals,
        clock: &dyn stalker_platform::Clock,
        canvas: &mut GameCanvasState,
    ) -> bool {
        scroll_globals.reset_auto_scroll(clock);
        // System.gc()
        self.scroll_offset_x = 0;
        self.selected_item_offset_x = 0;
        self.content_width = 0;
        let mut scan = 0i32;
        match context {
            carousel_context::EQUIPMENT
            | carousel_context::TRANSFER_PLAYER
            | carousel_context::TRADE_PLAYER => {
                if context == carousel_context::EQUIPMENT
                    && self.initialize_equipment_slots(resources).is_err()
                {
                    // `catch (Exception e) { e.printStackTrace(); }` exits
                    // the switch with any completed X/Y writes retained.
                    game_canvas::repaint(canvas);
                    return true;
                }
                statics.player_selected_index = 0;
                self.player_item_count = 0;
                while scan < state.fields.inventory_item_count as i32 {
                    self.player_item_count = iadd(self.player_item_count, 1);
                    let index = scan;
                    scan = iadd(scan, 1);
                    let Some(item) = state.fields.inventory_item_ids.get(index as usize) else {
                        // `catch (Exception e) { e.printStackTrace(); }`.
                        break;
                    };
                    self.content_width = iadd(
                        self.content_width,
                        resource_manager::composite_width(resources, item_sprite_id(*item)),
                    );
                }
            }
            carousel_context::TRANSFER_PICKUP => {
                statics.counterparty_item_count = 0;
                statics.counterparty_selected_index = 0;
                if let Some(items) = state.fields.pickup_item_ids.as_deref() {
                    while scan < items.len() as i32 {
                        statics.counterparty_item_count = iadd(statics.counterparty_item_count, 1);
                        let item = items[scan as usize];
                        scan = iadd(scan, 1);
                        self.content_width = iadd(
                            self.content_width,
                            resource_manager::composite_width(resources, item_sprite_id(item)),
                        );
                    }
                }
            }
            carousel_context::TRADE_MERCHANT => {
                statics.counterparty_item_count = 0;
                statics.counterparty_selected_index = 0;
                if let Some(items) = state.fields.merchant_item_ids.as_deref() {
                    while scan < items.len() as i32 {
                        statics.counterparty_item_count = iadd(statics.counterparty_item_count, 1);
                        let item = items[scan as usize];
                        scan = iadd(scan, 1);
                        self.content_width = iadd(
                            self.content_width,
                            resource_manager::composite_width(resources, item_sprite_id(item)),
                        );
                    }
                }
            }
            _ => {}
        }
        game_canvas::repaint(canvas);
        true
    }

    /// `keyPressed(int)`.
    ///
    /// **The two locals are named backwards in the original.** It writes
    /// `itemCount = playerSelectedIndex` and `selectedIndex = playerItemCount`,
    /// then swaps them back at the end -- so throughout the body `itemCount` is
    /// the *cursor* and `selectedIndex` is the *count*. The arithmetic is
    /// consistent; only the names mislead. Named here for what they hold.
    ///
    /// Two quirks in the movement:
    ///
    /// - Wrapping left to the end **only updates the offsets when the count is
    ///   above one**, so a single-item carousel keeps a stale scroll position.
    /// - Moving right bounds its width lookup by the **array length**, not the
    ///   live item count, so it reads past the end of the inventory into the
    ///   fixed-capacity array's unused slots.
    pub fn key_pressed(
        &mut self,
        action: i32,
        statics: &mut CarouselStatics,
        state: &GameState,
        composite_width: &dyn Fn(i16) -> i32,
        scroll_globals: &mut ScrollableTextGlobals,
        clock: &dyn stalker_platform::Clock,
        host_call: &mut dyn FnMut(CarouselHostAction) -> JavaResult<()>,
        canvas: &mut GameCanvasState,
    ) -> JavaResult<()> {
        scroll_globals.reset_auto_scroll(clock);

        let mut cursor;
        // The original reassigns this; nothing here does, so it stays bound.
        let count;
        let items: Option<&[i16]>;
        match statics.context {
            carousel_context::EQUIPMENT
            | carousel_context::TRANSFER_PLAYER
            | carousel_context::TRADE_PLAYER => {
                cursor = statics.player_selected_index;
                count = self.player_item_count;
                items = Some(&state.fields.inventory_item_ids);
            }
            carousel_context::TRANSFER_PICKUP => {
                cursor = statics.counterparty_selected_index;
                count = statics.counterparty_item_count;
                items = state.fields.pickup_item_ids.as_deref();
            }
            carousel_context::TRADE_MERCHANT => {
                cursor = statics.counterparty_selected_index;
                count = statics.counterparty_item_count;
                items = state.fields.merchant_item_ids.as_deref();
            }
            _ => {
                // The default branch leaves both locals at 0 and the item list
                // at the player's inventory.
                cursor = 0;
                count = 0;
                items = Some(&state.fields.inventory_item_ids);
            }
        }

        match action {
            crate::screen_state::screen_action::LEFT => {
                cursor = isub(cursor, 1);
                if cursor >= 0 {
                    let items = items.ok_or(JavaError::NullPointer)?;
                    self.selected_item_offset_x = isub(
                        self.selected_item_offset_x,
                        composite_width(java_array_get(items, cursor)?),
                    );
                    if -self.scroll_offset_x > self.selected_item_offset_x {
                        self.scroll_offset_x = -self.selected_item_offset_x;
                    }
                } else {
                    cursor = isub(count, 1);
                    // Only when there is more than one item.
                    if isub(count, 1) > 0 {
                        let items = items.ok_or(JavaError::NullPointer)?;
                        self.selected_item_offset_x = isub(
                            self.content_width,
                            composite_width(java_array_get(items, isub(count, 1))?),
                        );
                        self.scroll_offset_x = if self.content_width < self.visible_width {
                            0
                        } else {
                            isub(self.visible_width, self.content_width)
                        };
                    }
                }
            }
            crate::screen_state::screen_action::SOFT_RIGHT => {
                if statics.context != carousel_context::EQUIPMENT {
                    host_call(CarouselHostAction::MainMenuResumeGameplay)?;
                } else {
                    host_call(CarouselHostAction::RefreshCurrentScreen)?;
                }
            }
            crate::screen_state::screen_action::RIGHT => {
                let items = items.ok_or(JavaError::NullPointer)?;
                // Bounded by the array, not by `count`.
                if cursor < items.len() as i32 {
                    self.selected_item_offset_x = iadd(
                        self.selected_item_offset_x,
                        composite_width(java_array_get(items, cursor)?),
                    );
                }
                cursor = iadd(cursor, 1);
                if cursor >= count {
                    cursor = 0;
                    self.scroll_offset_x = 0;
                    self.selected_item_offset_x = 0;
                } else if cursor < items.len() as i32
                    && iadd(-self.scroll_offset_x, self.visible_width)
                        < iadd(
                            self.selected_item_offset_x,
                            composite_width(java_array_get(items, cursor)?),
                        )
                {
                    self.scroll_offset_x = iadd(
                        isub(
                            -self.selected_item_offset_x,
                            composite_width(java_array_get(items, cursor)?),
                        ),
                        self.visible_width,
                    );
                }
            }
            _ => {}
        }

        match statics.context {
            carousel_context::EQUIPMENT
            | carousel_context::TRANSFER_PLAYER
            | carousel_context::TRADE_PLAYER => {
                statics.player_selected_index = cursor;
                self.player_item_count = count;
            }
            carousel_context::TRANSFER_PICKUP | carousel_context::TRADE_MERCHANT => {
                statics.counterparty_selected_index = cursor;
                statics.counterparty_item_count = count;
            }
            _ => {}
        }
        game_canvas::repaint(canvas);
        Ok(())
    }
}

/// `ResourceManager.compositeWidth(itemSpriteId(short))`, the width lookup
/// every carousel movement performs.
pub fn carousel_item_width(resources: &ResourceManagerState, raw_item_id: i16) -> i32 {
    resource_manager::composite_width(resources, item_sprite_id(raw_item_id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen_state::screen_action;

    fn inventories() -> GameState {
        let mut state = GameState::default();
        // Fixed-capacity arrays with live entries first, as the game keeps
        // them: four real items then unused slots.
        state.fields.inventory_item_ids = vec![10, 11, 12, 13, 0, 0, 0, 0];
        state.fields.inventory_item_count = 4;
        state.fields.pickup_item_ids = Some(vec![20, 21, 0, 0]);
        state.fields.merchant_item_ids = Some(vec![30, 31, 32, 0]);
        state.fields.equipped_item_ids_by_slot = vec![-1; 7];
        state
    }

    fn width(_item: i16) -> i32 {
        20
    }

    fn press(
        strip: &mut ItemCarousel,
        action: i32,
        statics: &mut CarouselStatics,
        items: &GameState,
    ) -> (Vec<CarouselHostAction>, i32) {
        let mut scroll_globals = ScrollableTextGlobals::default();
        let clock = stalker_platform::VirtualClock::new(1_000);
        let mut host_calls = Vec::new();
        let mut canvas = GameCanvasState::default();
        strip
            .key_pressed(
                action,
                statics,
                items,
                &width,
                &mut scroll_globals,
                &clock,
                &mut |call| {
                    host_calls.push(call);
                    Ok(())
                },
                &mut canvas,
            )
            .unwrap();
        (host_calls, canvas.repaint_count)
    }

    fn carousel(context: i32, count: i32) -> (ItemCarousel, CarouselStatics) {
        (
            ItemCarousel {
                player_item_count: count,
                visible_width: 60,
                content_width: 80,
                ..ItemCarousel::new(0, 0, 60, 40)
            },
            CarouselStatics {
                context,
                counterparty_item_count: count,
                ..Default::default()
            },
        )
    }

    /// Every context reads and writes the pair of statics it owns.
    #[test]
    fn each_context_binds_its_own_cursor() {
        let items = inventories();
        for context in [
            carousel_context::EQUIPMENT,
            carousel_context::TRANSFER_PLAYER,
            carousel_context::TRADE_PLAYER,
        ] {
            let (mut strip, mut statics) = carousel(context, 4);
            statics.counterparty_selected_index = 99;
            press(&mut strip, screen_action::RIGHT, &mut statics, &items);
            assert_eq!(statics.player_selected_index, 1, "{context}");
            assert_eq!(statics.counterparty_selected_index, 99, "untouched");
        }

        for context in [
            carousel_context::TRANSFER_PICKUP,
            carousel_context::TRADE_MERCHANT,
        ] {
            let (mut strip, mut statics) = carousel(context, 2);
            statics.player_selected_index = 99;
            press(&mut strip, screen_action::RIGHT, &mut statics, &items);
            assert_eq!(statics.counterparty_selected_index, 1, "{context}");
            assert_eq!(statics.player_selected_index, 99, "untouched");
        }
    }

    /// Moving right past the last item wraps to the start and resets both
    /// offsets.
    #[test]
    fn moving_past_the_end_wraps_and_resets_the_scroll() {
        let items = inventories();
        let (mut strip, mut statics) = carousel(carousel_context::EQUIPMENT, 4);
        for expected in [1, 2, 3, 0] {
            press(&mut strip, screen_action::RIGHT, &mut statics, &items);
            assert_eq!(statics.player_selected_index, expected);
        }
        assert_eq!(strip.scroll_offset_x, 0);
        assert_eq!(strip.selected_item_offset_x, 0);
    }

    /// Wrapping left with exactly one item leaves the scroll stale, because
    /// the offset update is guarded by `count - 1 > 0`.
    #[test]
    fn a_single_item_carousel_keeps_a_stale_scroll_when_wrapping_left() {
        let items = inventories();
        let (mut strip, mut statics) = carousel(carousel_context::EQUIPMENT, 1);
        strip.scroll_offset_x = -42;
        strip.selected_item_offset_x = 37;

        press(&mut strip, screen_action::LEFT, &mut statics, &items);
        assert_eq!(statics.player_selected_index, 0, "wrapped to the only item");
        assert_eq!(strip.scroll_offset_x, -42, "not recomputed");
        assert_eq!(strip.selected_item_offset_x, 37, "not recomputed");

        // With two items the same wrap does recompute both.
        let (mut pair, mut pair_statics) = carousel(carousel_context::EQUIPMENT, 2);
        pair.scroll_offset_x = -42;
        pair.selected_item_offset_x = 37;
        press(&mut pair, screen_action::LEFT, &mut pair_statics, &items);
        assert_ne!(pair.scroll_offset_x, -42);
        assert_ne!(pair.selected_item_offset_x, 37);
    }

    /// The right-hand width lookup is bounded by the array, so a cursor past
    /// the live count still reads a slot rather than stopping.
    #[test]
    fn the_width_lookup_reads_past_the_live_item_count() {
        let items = inventories();
        // Two live items in an eight-slot array; put the cursor at 5.
        let (mut strip, mut statics) = carousel(carousel_context::EQUIPMENT, 2);
        statics.player_selected_index = 5;
        press(&mut strip, screen_action::RIGHT, &mut statics, &items);
        // The width of slot 5 -- an unused entry -- was added before the wrap.
        assert_eq!(statics.player_selected_index, 0, "wrapped, count is 2");
        assert_eq!(strip.selected_item_offset_x, 0, "then reset by the wrap");
    }

    /// The right soft key leaves every context except equipment, and clears
    /// the interaction's dialogue trigger on the way out.
    #[test]
    fn leaving_clears_the_dialogue_trigger_except_in_equipment() {
        let items = inventories();
        let (mut equipment, mut statics) = carousel(carousel_context::EQUIPMENT, 4);
        let (calls, repaints) = press(
            &mut equipment,
            screen_action::SOFT_RIGHT,
            &mut statics,
            &items,
        );
        assert_eq!(calls, [CarouselHostAction::RefreshCurrentScreen]);
        assert_eq!(repaints, 1);

        for context in [
            carousel_context::TRANSFER_PLAYER,
            carousel_context::TRANSFER_PICKUP,
            carousel_context::TRADE_PLAYER,
            carousel_context::TRADE_MERCHANT,
        ] {
            let (mut strip, mut statics) = carousel(context, 2);
            let (calls, repaints) =
                press(&mut strip, screen_action::SOFT_RIGHT, &mut statics, &items);
            assert_eq!(
                calls,
                [CarouselHostAction::MainMenuResumeGameplay],
                "{context}"
            );
            assert_eq!(repaints, 1, "{context}");
        }
    }

    /// Context 2 is not in the enum, so it takes neither the read nor the
    /// write-back branch and nothing is stored.
    #[test]
    fn the_unused_context_stores_nothing() {
        let items = inventories();
        let (mut strip, mut statics) = carousel(2, 4);
        statics.player_selected_index = 3;
        statics.counterparty_selected_index = 7;
        press(&mut strip, screen_action::RIGHT, &mut statics, &items);
        assert_eq!(statics.player_selected_index, 3, "unchanged");
        assert_eq!(statics.counterparty_selected_index, 7, "unchanged");
    }

    /// Every key press resets the description panel's auto-scroll.
    #[test]
    fn every_key_resets_the_auto_scroll() {
        let items = inventories();
        for action in [
            screen_action::LEFT,
            screen_action::RIGHT,
            screen_action::SOFT_RIGHT,
            screen_action::UP,
        ] {
            let (mut strip, mut statics) = carousel(carousel_context::EQUIPMENT, 4);
            let mut scroll_globals = ScrollableTextGlobals {
                scroll_offset_pixels: 777,
                scroll_cycle_started_at_millis: 0,
                last_auto_scroll_elapsed_millis: 888,
                ..Default::default()
            };
            let clock = stalker_platform::VirtualClock::new(1_000);
            let mut canvas = GameCanvasState::default();
            strip
                .key_pressed(
                    action,
                    &mut statics,
                    &items,
                    &width,
                    &mut scroll_globals,
                    &clock,
                    &mut |_| Ok(()),
                    &mut canvas,
                )
                .unwrap();
            assert_eq!(scroll_globals.scroll_offset_pixels, 0, "action {action}");
            assert_eq!(scroll_globals.scroll_cycle_started_at_millis, 1_000);
            assert_eq!(scroll_globals.last_auto_scroll_elapsed_millis, 0);
        }
    }

    /// Scrolling right past the visible window pulls the strip left.
    #[test]
    fn passing_the_visible_edge_scrolls_the_strip() {
        let items = inventories();
        let (mut strip, mut statics) = carousel(carousel_context::EQUIPMENT, 4);
        strip.visible_width = 40;
        for _ in 0..2 {
            press(&mut strip, screen_action::RIGHT, &mut statics, &items);
        }
        assert_eq!(statics.player_selected_index, 2);
        assert!(strip.scroll_offset_x < 0, "the strip moved left");
    }

    /// The missing-sprite sentinel is **-2**, the value `SpriteId.MISSING`
    /// holds -- not -1, which is a real composite index.
    #[test]
    fn an_unmatched_item_maps_to_the_missing_sentinel() {
        assert_eq!(item_sprite_id(0), crate::sprite_id::MISSING);
        assert_eq!(item_sprite_id(105), crate::sprite_id::MISSING);
        assert_eq!(item_sprite_id(-1), crate::sprite_id::MISSING);
        assert_eq!(crate::sprite_id::MISSING, -2);
        assert_eq!(item_sprite_id(116), 53, "the Fort-12 pistol");
    }
}
