//! `InventoryController` and its children, transliterated.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! One router owning eight context slots, four of which are placeholders, plus
//! the equipment, character, transfer and trade screens that share its carousel
//! pair and description panel.

use stalker_jvm::math::{iadd, idiv, imul, isub};
use stalker_jvm::{java_array_get, JavaError, JavaResult};

use crate::bitmap_font::{self, BitmapFontState, DrawCall};
use crate::hud::{self, HudRuntime};
use crate::item_carousel::{carousel_context, CarouselSlot, CarouselStatics, ItemCarousel};
use crate::main_menu::{LOGICAL_HEIGHT, LOGICAL_WIDTH};
use crate::resource_manager::{self, ResourceManagerState};
use crate::screen_state::screen_action;
use crate::scrollable_text::{ScrollableTextGlobals, ScrollableTextScreen};
use crate::sprite_id;

/// `InventoryContext`. Four of the eight slots are `EmptySceneScreen`
/// placeholders -- present so the array can be indexed by context directly.
pub mod inventory_context {
    pub const UNUSED_0: i8 = 0;
    pub const UNUSED_1: i8 = 1;
    pub const UNUSED_2: i8 = 2;
    pub const EQUIPMENT: i8 = 3;
    pub const UNUSED_4: i8 = 4;
    pub const CHARACTER: i8 = 5;
    pub const ITEM_TRANSFER: i8 = 6;
    pub const TRADE: i8 = 7;
    pub const COUNT: usize = 8;
}

/// Which child a context selects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InventoryChild {
    EmptyScene,
    Equipment,
    Character,
    ItemTransfer,
    Trade,
}

/// `InventoryController.screensByContext`, in construction order.
pub const CHILD_BY_CONTEXT: [InventoryChild; inventory_context::COUNT] = [
    InventoryChild::EmptyScene,
    InventoryChild::EmptyScene,
    InventoryChild::EmptyScene,
    InventoryChild::Equipment,
    InventoryChild::EmptyScene,
    InventoryChild::Character,
    InventoryChild::ItemTransfer,
    InventoryChild::Trade,
];

/// `InventoryController`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct InventoryController {
    pub active_child: Option<InventoryChild>,
}

impl InventoryController {
    /// `activate(byte)`.
    ///
    /// **Discards the child's return value** and always reports success, so a
    /// child that refuses activation is still installed as the active screen.
    /// An out-of-range context indexes the array and throws.
    pub fn activate(&mut self, context: i8) -> Result<bool, stalker_jvm::JavaError> {
        if context < 0 || context as usize >= inventory_context::COUNT {
            return Err(stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                index: context as i32,
                length: inventory_context::COUNT as i32,
            });
        }
        let child = CHILD_BY_CONTEXT[context as usize];
        self.active_child = Some(child);
        Ok(true)
    }
}

/// `EquipmentScreen`'s route targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EquipmentRoute {
    #[default]
    None,
    PauseMenu,
}

/// `EquipmentScreen`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EquipmentScreen {}

/// `EquipmentScreen.itemDescriptionTextId(short)`.
///
/// A bare offset from the first item record with **no range check**, so an ID
/// outside 101..=126 addresses a neighbouring text record rather than falling
/// back to a blank one.
pub fn item_description_text_id(raw_item_id: i16) -> i16 {
    iadd(
        crate::text_id::FIELD_FIRST_AID_SET_311 as i32,
        isub(
            raw_item_id as i32,
            crate::inventory::item_id::FIELD_FIRST_AID_KIT as i32,
        ),
    ) as i16
}

impl EquipmentScreen {
    /// `initialize()` -- empty on the N70 implementation.
    pub fn initialize(&mut self) {}

    /// `keyPressed(int)`.
    ///
    /// **`SOFT_LEFT` and `FIRE` share one action**: both toggle the selected
    /// item's equipped state. Left and right forward literal `2` and `5` to the
    /// carousel -- `ScreenAction.LEFT` and `RIGHT` written as raw numbers.
    ///
    /// The toggle re-activates the carousel afterwards with context **1**
    /// (`EQUIPMENT`), which is how the strip picks up an item that just became
    /// equipped. The re-activation needs the sprite tables, so it is latched
    /// here and performed by [`InventoryScreens::key_pressed`].
    #[allow(clippy::too_many_arguments)]
    pub fn key_pressed(
        &mut self,
        action: i32,
        state: &mut crate::game_state::GameState,
        world: &mut crate::world_state::World,
        hud: &mut crate::hud::HudTimingState,
        effects: &mut Vec<crate::gameplay_input::GameplayInputEffect>,
        carousel: &mut ItemCarousel,
        statics: &mut CarouselStatics,
        composite_width: &dyn Fn(i16) -> i32,
        scroll_globals: &mut ScrollableTextGlobals,
        clock: &dyn stalker_platform::Clock,
        canvas: &mut crate::game_canvas::GameCanvasState,
    ) -> JavaResult<(EquipmentRoute, bool)> {
        let mut route = EquipmentRoute::None;
        let mut reactivate_carousel = false;
        match action {
            screen_action::LEFT => carousel.key_pressed(
                screen_action::LEFT,
                statics,
                state,
                composite_width,
                scroll_globals,
                clock,
                &mut |_| Ok(()),
                canvas,
            )?,
            screen_action::SOFT_RIGHT => route = EquipmentRoute::PauseMenu,
            screen_action::SOFT_LEFT | screen_action::FIRE => {
                let selected = statics.player_selected_index;
                let item = java_array_get(&state.fields.inventory_item_ids, selected)?;
                if crate::inventory::is_item_equipped(state, item) {
                    crate::inventory::deactivate_inventory_item(state, hud, world, item)?;
                } else {
                    crate::inventory::activate_inventory_item(state, hud, world, effects, item)?;
                }
                reactivate_carousel = true;
            }
            screen_action::RIGHT => carousel.key_pressed(
                screen_action::RIGHT,
                statics,
                state,
                composite_width,
                scroll_globals,
                clock,
                &mut |_| Ok(()),
                canvas,
            )?,
            _ => {}
        }
        Ok((route, reactivate_carousel))
    }
}

/// `CharacterScreen`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct CharacterScreen {
    /// Three upgradable attributes, indices 0..=2.
    pub selected_attribute_index: i8,
}

impl CharacterScreen {
    /// `initialize()` -- empty on the N70 implementation.
    pub fn initialize(&mut self) {}

    /// `keyPressed(int)`.
    ///
    /// The cursor wraps through three attributes. Note the asymmetry in how the
    /// wraps are written: up tests `== -1` while down tests `> 2`, so a cursor
    /// somehow below -1 would keep decrementing rather than wrapping.
    pub fn key_pressed(&mut self, action: i32) -> (EquipmentRoute, Option<i8>) {
        let mut route = EquipmentRoute::None;
        let mut upgrade = None;
        match action {
            screen_action::UP => {
                self.selected_attribute_index = self.selected_attribute_index.wrapping_sub(1);
                if self.selected_attribute_index == -1 {
                    self.selected_attribute_index = 2;
                }
            }
            screen_action::SOFT_RIGHT => route = EquipmentRoute::PauseMenu,
            screen_action::SOFT_LEFT => {
                upgrade = Some(self.selected_attribute_index);
            }
            screen_action::DOWN => {
                self.selected_attribute_index = self.selected_attribute_index.wrapping_add(1);
                if self.selected_attribute_index > 2 {
                    self.selected_attribute_index = 0;
                }
            }
            _ => {}
        }
        (route, upgrade)
    }
}

/// Which panel a transfer/trade screen has focus on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivePanel {
    /// Java's `null` value between construction and the first `activate()`.
    Uninitialized,
    PlayerCarousel,
    CounterpartyCarousel,
    /// The description panel, which is not an `ItemCarousel` and therefore
    /// receives up/down itself instead of switching panels.
    Description,
}

/// The shared shape of `ItemTransferScreen` and `TradeScreen`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExchangeScreen {
    pub active_panel: ActivePanel,
}

impl Default for ExchangeScreen {
    fn default() -> Self {
        Self {
            active_panel: ActivePanel::Uninitialized,
        }
    }
}

/// Whether an exchange screen trades goods or moves them for free.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExchangeKind {
    /// `ItemTransferScreen` -- looting a container.
    Transfer,
    /// `TradeScreen` -- buying and selling.
    Trade,
}

impl ExchangeScreen {
    /// `initialize()` -- empty in both concrete N70 subclasses.
    pub fn initialize(&mut self) {}

    /// `switchActiveCarousel()`.
    ///
    /// Follows the carousel's `linkedCarousel`, so the two strips form a cycle
    /// and up/down toggle between them.
    pub fn switch_active_carousel(
        &mut self,
        player_linked_carousel: Option<CarouselSlot>,
        counterparty_linked_carousel: Option<CarouselSlot>,
        scroll_globals: &mut ScrollableTextGlobals,
        clock: &dyn stalker_platform::Clock,
    ) -> JavaResult<()> {
        let linked_carousel = match self.active_panel {
            ActivePanel::PlayerCarousel => player_linked_carousel,
            ActivePanel::CounterpartyCarousel => counterparty_linked_carousel,
            ActivePanel::Description => return Err(JavaError::ClassCast),
            ActivePanel::Uninitialized => return Err(JavaError::NullPointer),
        };
        self.active_panel = match linked_carousel {
            Some(CarouselSlot::Player) => ActivePanel::PlayerCarousel,
            Some(CarouselSlot::Counterparty) => ActivePanel::CounterpartyCarousel,
            None => ActivePanel::Uninitialized,
        };
        scroll_globals.reset_auto_scroll(clock);
        Ok(())
    }
}

/// `EmptySceneScreen`.
///
/// A debug placeholder that fills four of the eight inventory contexts. It
/// draws the literal string `"Empty scene"` through `Graphics.drawString`, the
/// only device-font text in the game, and accepts exactly one key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct EmptySceneScreen {}

impl EmptySceneScreen {
    /// `initialize()` -- empty on the N70 implementation.
    pub fn initialize(&mut self) {}

    /// `render(Graphics)`.
    ///
    /// Although no retail destination selects these four placeholder slots,
    /// each slot holds a real screen whose body draws the standard dialog
    /// frame and one literal through LCDUI's device font.
    pub fn render(
        &self,
        resources: &ResourceManagerState,
        calls: &mut Vec<DrawCall>,
        image_label: &dyn Fn(i8) -> String,
    ) -> JavaResult<()> {
        resource_manager::draw_composite_sprite(
            resources,
            calls,
            image_label,
            sprite_id::DIALOG_FRAME,
            0,
            0,
        )?;
        calls.push(format!("setClip 0 0 {LOGICAL_WIDTH} {LOGICAL_HEIGHT}"));
        calls.push(format!(
            "drawString Empty scene {} {} 17",
            idiv(LOGICAL_WIDTH, 2).expect("constant divisor"),
            idiv(LOGICAL_HEIGHT, 2).expect("constant divisor")
        ));
        Ok(())
    }

    /// `activate(byte)` -- always true, for any context.
    pub fn activate(&mut self, _context: i8) -> bool {
        true
    }

    /// `keyPressed(int)` -- only the right soft key does anything.
    pub fn key_pressed(&self, action: i32) -> EquipmentRoute {
        if action == screen_action::SOFT_RIGHT {
            EquipmentRoute::PauseMenu
        } else {
            EquipmentRoute::None
        }
    }
}

/// The transfer screen's confirm case, driven through the real inventory
/// functions so the resulting arrays can be compared against retail.
///
/// Mirrors `ItemTransferScreen.keyPressed`'s `SOFT_LEFT`/`FIRE` arm exactly,
/// including the unreachable inner branch (which is therefore simply absent).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConfirmedExchange {
    None,
    Counterparty,
    Player,
}

pub fn transfer_confirm(
    state: &mut crate::game_state::GameState,
    hud: &mut crate::hud::HudTimingState,
    world: &mut crate::world_state::World,
    panel: ActivePanel,
    player_selected: i32,
    counterparty_selected: i32,
) -> JavaResult<ConfirmedExchange> {
    let taking = if panel == ActivePanel::CounterpartyCarousel {
        java_array_get(
            state
                .fields
                .pickup_item_ids
                .as_deref()
                .ok_or(JavaError::NullPointer)?,
            counterparty_selected,
        )? != -1
    } else {
        false
    };
    if taking {
        crate::inventory::add_inventory_item(
            state,
            hud,
            world,
            java_array_get(
                state
                    .fields
                    .pickup_item_ids
                    .as_deref()
                    .ok_or(JavaError::NullPointer)?,
                counterparty_selected,
            )?,
        )?;
        // `PlatformUtil.removeShortAt` evaluates the array and selected index
        // again, then reallocates the pile.
        let compacted = crate::platform_util::remove_short_at(
            state
                .fields
                .pickup_item_ids
                .as_mut()
                .ok_or(JavaError::NullPointer)?,
            counterparty_selected,
        )?;
        state.fields.pickup_item_ids = Some(compacted);
        // The `else if (activePanel == playerItemsCarousel)` that the original
        // has here cannot run: this arm required the counterparty panel.
        Ok(ConfirmedExchange::Counterparty)
    } else if panel == ActivePanel::PlayerCarousel {
        if crate::inventory::is_item_equipped(
            state,
            java_array_get(&state.fields.inventory_item_ids, player_selected)?,
        ) {
            crate::inventory::deactivate_inventory_item(
                state,
                hud,
                world,
                java_array_get(&state.fields.inventory_item_ids, player_selected)?,
            )?;
        }
        crate::inventory::remove_inventory_item(
            state,
            java_array_get(&state.fields.inventory_item_ids, player_selected)?,
        );
        Ok(ConfirmedExchange::Player)
    } else {
        Ok(ConfirmedExchange::None)
    }
}

/// The trade screen's confirm case, the money-carrying twin of
/// [`transfer_confirm`].
///
/// The same unreachable inner branch is likewise simply absent.
pub fn trade_confirm(
    state: &mut crate::game_state::GameState,
    hud: &mut crate::hud::HudTimingState,
    world: &mut crate::world_state::World,
    panel: ActivePanel,
    player_selected: i32,
    counterparty_selected: i32,
) -> JavaResult<ConfirmedExchange> {
    let buying = if panel == ActivePanel::CounterpartyCarousel {
        java_array_get(
            state
                .fields
                .merchant_item_ids
                .as_deref()
                .ok_or(JavaError::NullPointer)?,
            counterparty_selected,
        )? != -1
    } else {
        false
    };
    if buying {
        crate::inventory::buy_item(
            state,
            hud,
            world,
            java_array_get(
                state
                    .fields
                    .merchant_item_ids
                    .as_deref()
                    .ok_or(JavaError::NullPointer)?,
                counterparty_selected,
            )?,
        )?;
        Ok(ConfirmedExchange::Counterparty)
    } else if panel == ActivePanel::PlayerCarousel {
        crate::inventory::sell_item(
            state,
            hud,
            world,
            java_array_get(&state.fields.inventory_item_ids, player_selected)?,
        )?;
        Ok(ConfirmedExchange::Player)
    } else {
        Ok(ConfirmedExchange::None)
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

/// Everything one inventory render reads that is not the screen's own state.
///
/// Grouped only so the four render bodies keep a signature a reviewer can hold
/// against the Java; nothing here is a Java object.
pub struct InventoryRenderInput<'a> {
    pub font: &'a BitmapFontState,
    pub resources: &'a ResourceManagerState,
    pub image_label: &'a dyn Fn(i8) -> String,
    pub state: &'a crate::game_state::GameState,
    pub world: &'a crate::world_state::World,
    pub clock: &'a dyn stalker_platform::Clock,
}

/// `InventoryController` plus every widget it owns.
///
/// `initializeSharedWidgets` builds the two carousels and the description
/// panel from the sprite tables, so this is constructed once the `/d` pack has
/// been read -- the same point `new InventoryController()` runs at inside
/// `Application.initializeScreens`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct InventoryScreens {
    pub controller: InventoryController,
    pub player_items_carousel: ItemCarousel,
    pub counterparty_items_carousel: ItemCarousel,
    pub item_description_screen: ScrollableTextScreen,
    /// `ScrollableTextScreen`'s three class statics, shared by every caller.
    pub scrollable_text_globals: ScrollableTextGlobals,
    /// `ItemCarousel`'s statics, shared by both carousels above.
    pub carousel: CarouselStatics,
    pub equipment: EquipmentScreen,
    pub character: CharacterScreen,
    pub item_transfer: ExchangeScreen,
    pub trade: ExchangeScreen,
    pub empty_scene: EmptySceneScreen,
}

impl InventoryScreens {
    /// `initializeSharedWidgets()`, then the constructor's eight child
    /// allocations -- which in the port are plain fields.
    ///
    /// The two carousels are sized from `INVENTORY_PANEL`'s parts: 14/15 for
    /// the player's strip (with **two pixels** added to its top) and 0/1 for
    /// the counterparty's. The description panel's eight attribute labels and
    /// suffixes are built here even though N70 never sets `attributeValues`, so
    /// they are never drawn; the third suffix is a single percent glyph lifted
    /// out of the alphabet record by offset.
    pub fn new(font: &BitmapFontState, resources: &ResourceManagerState) -> JavaResult<Self> {
        let player_x =
            resource_manager::composite_part_x(resources, sprite_id::INVENTORY_PANEL, 14)?;
        let player_y =
            resource_manager::composite_part_y(resources, sprite_id::INVENTORY_PANEL, 14)?;
        let player_items_carousel = ItemCarousel::new(
            player_x,
            iadd(player_y, 2),
            isub(
                resource_manager::composite_part_x(resources, sprite_id::INVENTORY_PANEL, 15)?,
                player_x,
            ),
            isub(
                resource_manager::composite_part_y(resources, sprite_id::INVENTORY_PANEL, 15)?,
                player_y,
            ),
        );
        let other_x = resource_manager::composite_part_x(resources, sprite_id::INVENTORY_PANEL, 0)?;
        let other_y = resource_manager::composite_part_y(resources, sprite_id::INVENTORY_PANEL, 0)?;
        let counterparty_items_carousel = ItemCarousel::new(
            other_x,
            other_y,
            isub(
                resource_manager::composite_part_x(resources, sprite_id::INVENTORY_PANEL, 1)?,
                other_x,
            ),
            isub(
                resource_manager::composite_part_y(resources, sprite_id::INVENTORY_PANEL, 1)?,
                other_y,
            ),
        );

        let percent_glyph = vec![bitmap_font::text_glyph_at(
            font,
            i32::from(crate::text_id::ABCDEFGHIJKLMNOPQRSTUVWXYZ_60),
            18,
        )?];
        let item_description_screen = ScrollableTextScreen {
            attribute_labels: (68..=75)
                .map(|text_id| bitmap_font::require_text_glyphs(font, text_id))
                .collect::<JavaResult<Vec<_>>>()?,
            attribute_suffixes: vec![
                bitmap_font::require_text_glyphs(font, 76)?,
                bitmap_font::require_text_glyphs(font, 76)?,
                percent_glyph,
                bitmap_font::require_text_glyphs(font, 76)?,
                bitmap_font::require_text_glyphs(font, 76)?,
                bitmap_font::require_text_glyphs(font, 76)?,
                bitmap_font::require_text_glyphs(font, 63)?,
                bitmap_font::require_text_glyphs(font, 63)?,
            ],
            ..Default::default()
        };

        Ok(Self {
            player_items_carousel,
            counterparty_items_carousel,
            item_description_screen,
            ..Default::default()
        })
    }

    /// `InventoryController.initialize()`.
    ///
    /// Retail visits all eight children in array order. Every N70 child has an
    /// empty `initialize()` body, so there is no state to manufacture here;
    /// keeping the controller call explicit preserves the virtual lifecycle
    /// edge and its position in `Application.initializeScreens()`.
    pub fn initialize(&mut self) {
        for child in CHILD_BY_CONTEXT {
            self.initialize_child(child);
        }
    }

    /// The explicit Rust equivalent of `screensByContext[i].initialize()`'s
    /// virtual dispatch. Four array entries reach the placeholder instance;
    /// transfer and trade reach their two concrete Java objects even though
    /// both are represented by the shared [`ExchangeScreen`] shape here.
    fn initialize_child(&mut self, child: InventoryChild) {
        match child {
            InventoryChild::EmptyScene => self.empty_scene.initialize(),
            InventoryChild::Equipment => self.equipment.initialize(),
            InventoryChild::Character => self.character.initialize(),
            InventoryChild::ItemTransfer => self.item_transfer.initialize(),
            InventoryChild::Trade => self.trade.initialize(),
        }
    }

    /// `InventoryController.activate(byte)` -- select the child, then activate
    /// it.
    ///
    /// The child's answer is discarded and this always reports success.
    pub fn activate(
        &mut self,
        context: i8,
        resources: &ResourceManagerState,
        state: &crate::game_state::GameState,
        clock: &dyn stalker_platform::Clock,
        canvas: &mut crate::game_canvas::GameCanvasState,
    ) -> JavaResult<bool> {
        self.controller.activate(context)?;
        let child = self.controller.active_child.ok_or(JavaError::NullPointer)?;
        match child {
            InventoryChild::Equipment => {
                self.activate_equipment(resources, state, clock, canvas)?
            }
            InventoryChild::Character => {
                // `CharacterScreen.activate` is `return true;`.
            }
            InventoryChild::ItemTransfer => {
                self.activate_exchange(ExchangeKind::Transfer, resources, state, clock, canvas)?
            }
            InventoryChild::Trade => {
                self.activate_exchange(ExchangeKind::Trade, resources, state, clock, canvas)?
            }
            InventoryChild::EmptyScene => {
                self.empty_scene.activate(context);
            }
        }
        Ok(true)
    }

    /// `EquipmentScreen.activate(byte)`.
    fn activate_equipment(
        &mut self,
        resources: &ResourceManagerState,
        state: &crate::game_state::GameState,
        clock: &dyn stalker_platform::Clock,
        canvas: &mut crate::game_canvas::GameCanvasState,
    ) -> JavaResult<()> {
        self.item_description_screen.initialize();
        let panel = sprite_id::EQUIPMENT_SLOT_PANEL;
        let header_left = resource_manager::composite_part_x(resources, panel, 15)?;
        let header_right = resource_manager::composite_part_x(resources, panel, 16)?;
        let header_top = resource_manager::composite_part_y(resources, panel, 15)?;
        let content_bottom = resource_manager::composite_part_y(resources, panel, 18)?;
        self.item_description_screen
            .set_header_bounds(header_left, header_right, header_top);
        let content_left = resource_manager::composite_part_x(resources, panel, 17)?;
        self.item_description_screen.set_content_bounds(
            content_left,
            header_top,
            isub(
                resource_manager::composite_part_x(resources, panel, 18)?,
                content_left,
            ),
            isub(content_bottom, header_top),
        );
        self.player_items_carousel.activate(
            resources,
            &mut self.carousel,
            state,
            carousel_context::EQUIPMENT,
            &mut self.scrollable_text_globals,
            clock,
            canvas,
        );
        Ok(())
    }

    /// `ItemTransferScreen.activate(byte)` / `TradeScreen.activate(byte)`.
    ///
    /// The two differ only in which composite supplies the description bounds
    /// and which pair of carousel contexts the strips are counted for; the
    /// transfer screen reads `TRANSFER_COUNTERPARTY` parts 2/3/4/5 and the
    /// trade screen `INVENTORY_PANEL`'s same four.
    fn activate_exchange(
        &mut self,
        kind: ExchangeKind,
        resources: &ResourceManagerState,
        state: &crate::game_state::GameState,
        clock: &dyn stalker_platform::Clock,
        canvas: &mut crate::game_canvas::GameCanvasState,
    ) -> JavaResult<()> {
        let panel = match kind {
            ExchangeKind::Transfer => sprite_id::TRANSFER_COUNTERPARTY,
            ExchangeKind::Trade => sprite_id::INVENTORY_PANEL,
        };
        self.item_description_screen.initialize();
        let header_left = resource_manager::composite_part_x(resources, panel, 2)?;
        let header_right = resource_manager::composite_part_x(resources, panel, 3)?;
        let header_top = resource_manager::composite_part_y(resources, panel, 2)?;
        let content_bottom = resource_manager::composite_part_y(resources, panel, 5)?;
        self.item_description_screen
            .set_header_bounds(header_left, header_right, header_top);
        let content_left = resource_manager::composite_part_x(resources, panel, 4)?;
        self.item_description_screen.set_content_bounds(
            content_left,
            header_top,
            isub(
                resource_manager::composite_part_x(resources, panel, 5)?,
                content_left,
            ),
            isub(content_bottom, header_top),
        );
        let (player_context, counterparty_context) = match kind {
            ExchangeKind::Transfer => (
                carousel_context::TRANSFER_PLAYER,
                carousel_context::TRANSFER_PICKUP,
            ),
            ExchangeKind::Trade => (
                carousel_context::TRADE_PLAYER,
                carousel_context::TRADE_MERCHANT,
            ),
        };
        self.player_items_carousel.activate(
            resources,
            &mut self.carousel,
            state,
            player_context,
            &mut self.scrollable_text_globals,
            clock,
            canvas,
        );
        self.player_items_carousel.linked_carousel = Some(CarouselSlot::Counterparty);
        self.counterparty_items_carousel.activate(
            resources,
            &mut self.carousel,
            state,
            counterparty_context,
            &mut self.scrollable_text_globals,
            clock,
            canvas,
        );
        self.counterparty_items_carousel.linked_carousel = Some(CarouselSlot::Player);
        let screen = match kind {
            ExchangeKind::Transfer => &mut self.item_transfer,
            ExchangeKind::Trade => &mut self.trade,
        };
        screen.active_panel = ActivePanel::PlayerCarousel;
        Ok(())
    }

    /// `InventoryController.render(Graphics)`.
    ///
    /// **Clears to black first.** That one `fillRect` is why the inventory is a
    /// full repaint where the settings and help screens are partial ones: every
    /// child draws over a cleared surface rather than over the retained frame.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        input: &InventoryRenderInput<'_>,
        hud_runtime: &mut HudRuntime,
        canvas: &mut crate::game_canvas::GameCanvasState,
        calls: &mut Vec<DrawCall>,
    ) -> JavaResult<()> {
        calls.push("setColor 0".to_string());
        calls.push(format!("fillRect 0 0 {LOGICAL_WIDTH} {LOGICAL_HEIGHT}"));
        let child = self.controller.active_child.ok_or(JavaError::NullPointer)?;
        match child {
            InventoryChild::Equipment => self.render_equipment(input, hud_runtime, canvas, calls),
            InventoryChild::Character => self.render_character(input, calls),
            InventoryChild::ItemTransfer => {
                self.render_exchange(ExchangeKind::Transfer, input, canvas, calls)
            }
            InventoryChild::Trade => {
                self.render_exchange(ExchangeKind::Trade, input, canvas, calls)
            }
            InventoryChild::EmptyScene => {
                self.empty_scene
                    .render(input.resources, calls, input.image_label)
            }
        }
    }

    /// `EquipmentScreen.render(Graphics)`.
    fn render_equipment(
        &mut self,
        input: &InventoryRenderInput<'_>,
        hud_runtime: &mut HudRuntime,
        canvas: &mut crate::game_canvas::GameCanvasState,
        calls: &mut Vec<DrawCall>,
    ) -> JavaResult<()> {
        let resources = input.resources;
        let font = input.font;
        let panel = sprite_id::EQUIPMENT_SLOT_PANEL;
        resource_manager::draw_composite_sprite(
            resources,
            calls,
            input.image_label,
            sprite_id::EQUIPMENT_BACKGROUND,
            0,
            0,
        )?;
        calls.push(format!("setClip 0 0 {LOGICAL_WIDTH} {LOGICAL_HEIGHT}"));
        hud::draw_soft_keys(
            font,
            resources,
            calls,
            input.image_label,
            input.world,
            input.state,
            0,
            1,
            6,
            true,
        )?;
        for chrome in [77, 79] {
            resource_manager::draw_composite_sprite(
                resources,
                calls,
                input.image_label,
                chrome,
                0,
                0,
            )?;
        }

        let fields = &input.state.fields;
        let weight_glyphs = bitmap_font::concat_glyphs(
            &bitmap_font::concat_glyphs(
                &bitmap_font::tenths_decimal_glyphs(fields.current_carry_weight_tenths as i32),
                &bitmap_font::require_text_glyphs(font, 65)?,
            ),
            &bitmap_font::concat_glyphs(
                &bitmap_font::unsigned_decimal_glyphs(
                    idiv(fields.maximum_carry_weight_tenths as i32, 10).expect("constant divisor"),
                ),
                &bitmap_font::require_text_glyphs(font, 64)?,
            ),
        );
        bitmap_font::draw_glyph_range_with_decimal_point(
            font,
            calls,
            1,
            &weight_glyphs,
            0,
            weight_glyphs.len() as i32,
            resource_manager::composite_part_x(resources, panel, 20)?,
            resource_manager::composite_part_y(resources, panel, 20)?,
            5,
        )?;

        let selected_item = self.selected_player_item(input.state)?;
        let item_weight_glyphs = bitmap_font::concat_glyphs(
            &bitmap_font::tenths_decimal_glyphs(crate::game_state::item_weight_tenths_raw(
                selected_item,
            ) as i32),
            &bitmap_font::require_text_glyphs(font, 64)?,
        );
        bitmap_font::draw_glyph_range_with_decimal_point(
            font,
            calls,
            1,
            &item_weight_glyphs,
            0,
            item_weight_glyphs.len() as i32,
            resource_manager::composite_part_x(resources, panel, 19)?,
            resource_manager::composite_part_y(resources, panel, 19)?,
            5,
        )?;

        let mut money = bitmap_font::number_sprite_ids(font, fields.money_balance as i32, false)?;
        let last = money.len() - 1;
        money[last] = 105;
        bitmap_font::draw_sprite_run(
            resources,
            calls,
            input.image_label,
            &money,
            resource_manager::composite_part_x(resources, panel, 21)?,
            resource_manager::composite_part_y(resources, panel, 21)?,
            bitmap_font::sprite_run_anchor::HORIZONTAL_CENTER,
        )?;

        hud::draw_health_and_damage_overlay(
            resources,
            calls,
            &mut hud_runtime.state,
            input.world,
            input.state,
            true,
        )?;

        // Text 373 is TAKE OFF's counterpart: the pistol is the one equipped
        // item whose prompt stays on the "equip" wording, because
        // `deactivateInventoryItem` refuses to unequip it.
        let prompt = if !crate::inventory::is_item_equipped(input.state, selected_item)
            || selected_item == crate::inventory::item_id::FORT_12_PISTOL
        {
            373
        } else {
            374
        };
        hud::draw_soft_keys(
            font,
            resources,
            calls,
            input.image_label,
            input.world,
            input.state,
            1,
            0,
            prompt,
            true,
        )?;

        self.item_description_screen.body_text_id = item_description_text_id(selected_item) as i32;
        self.item_description_screen.render(
            &mut self.scrollable_text_globals,
            font,
            calls,
            input.clock,
            canvas,
        )?;

        self.carousel.context = carousel_context::EQUIPMENT;
        self.player_items_carousel.render(
            resources,
            calls,
            input.image_label,
            &self.carousel,
            input.state,
        )?;
        self.player_items_carousel.draw_selection_outline(
            resources,
            calls,
            &self.carousel,
            input.state,
        )
    }

    /// `GameState.inventoryItemIds[ItemCarousel.playerSelectedIndex]`, which
    /// the equipment body reads five times without a range check.
    fn selected_player_item(&self, state: &crate::game_state::GameState) -> JavaResult<i16> {
        let index = self.carousel.player_selected_index;
        java_array_get(&state.fields.inventory_item_ids, index)
    }

    /// `CharacterScreen.render(Graphics)`.
    fn render_character(
        &mut self,
        input: &InventoryRenderInput<'_>,
        calls: &mut Vec<DrawCall>,
    ) -> JavaResult<()> {
        let resources = input.resources;
        let font = input.font;
        let rows = sprite_id::CHARACTER_STAT_ROWS;
        resource_manager::draw_composite_sprite(
            resources,
            calls,
            input.image_label,
            sprite_id::CHARACTER_PANEL,
            0,
            0,
        )?;
        calls.push(format!("setClip 0 0 {LOGICAL_WIDTH} {LOGICAL_HEIGHT}"));
        for chrome in [86, 85] {
            resource_manager::draw_composite_sprite(
                resources,
                calls,
                input.image_label,
                chrome,
                0,
                0,
            )?;
        }

        let fields = &input.state.fields;
        let level_glyphs = bitmap_font::concat_glyphs(
            &bitmap_font::require_text_glyphs(font, 39)?,
            &bitmap_font::unsigned_decimal_glyphs(fields.player_level as i32),
        );
        bitmap_font::draw_glyph_range(
            font,
            calls,
            0,
            &level_glyphs,
            0,
            level_glyphs.len() as i32,
            resource_manager::composite_part_x(resources, rows, 0)?,
            resource_manager::composite_part_y(resources, rows, 0)?,
            4,
        )?;

        let allocation = attribute_allocation_summary(input.state);
        let stats = character_stat_values(input.state);

        // Three rows, each written out in full in the original with its own
        // pair of locals; the label's font index is 0 when the row is selected
        // and 1 otherwise, and only the selected row draws the `+` marker.
        for (row, (label_text_id, label_part, value_part)) in [
            (i32::from(crate::text_id::ACCURACY_68), 2, 3),
            (i32::from(crate::text_id::HEALTH_74), 4, 5),
            (i32::from(crate::text_id::STRENGTH_75), 6, 7),
        ]
        .into_iter()
        .enumerate()
        {
            let font_index = i32::from(self.character.selected_attribute_index != row as i8);
            bitmap_font::draw_text(
                font,
                calls,
                font_index,
                label_text_id,
                resource_manager::composite_part_x(resources, rows, label_part)?,
                resource_manager::composite_part_y(resources, rows, label_part)?,
                4,
            )?;
            let value_x = resource_manager::composite_part_x(resources, rows, value_part)?;
            let value_y = resource_manager::composite_part_y(resources, rows, value_part)?;
            let value_glyphs = bitmap_font::unsigned_decimal_glyphs(allocation[row] as i32);
            bitmap_font::draw_glyph_range(
                font,
                calls,
                font_index,
                &value_glyphs,
                0,
                value_glyphs.len() as i32,
                value_x,
                value_y,
                6,
            )?;
            if self.character.selected_attribute_index == row as i8 {
                bitmap_font::draw_text(
                    font,
                    calls,
                    font_index,
                    i32::from(crate::text_id::SYMBOL_67),
                    iadd(value_x, 10),
                    value_y,
                    5,
                )?;
            }
        }

        // Five derived statistics, each a sprite run whose last slot is a
        // sign glyph -- except the second, maximum health, which is given
        // `SpriteId.MISSING` and so draws no unit at all.
        for (stat, part) in [(0usize, 14), (1, 15), (2, 16), (3, 17), (4, 18)] {
            let mut run = bitmap_font::number_sprite_ids(font, stats[stat] as i32, true)?;
            let last = run.len() - 1;
            run[last] = if stat == 1 {
                sprite_id::MISSING as i16
            } else if stats[stat] < 0 {
                sprite_id::STAT_NEGATIVE_GLYPH as i16
            } else {
                sprite_id::STAT_POSITIVE_GLYPH as i16
            };
            bitmap_font::draw_sprite_run(
                resources,
                calls,
                input.image_label,
                &run,
                resource_manager::composite_part_x(resources, rows, part)?,
                resource_manager::composite_part_y(resources, rows, part)?,
                bitmap_font::sprite_run_anchor::RIGHT,
            )?;
        }

        let points_glyphs = bitmap_font::concat_glyphs(
            &bitmap_font::require_text_glyphs(font, 77)?,
            &bitmap_font::unsigned_decimal_glyphs(allocation[4] as i32),
        );
        bitmap_font::draw_glyph_range(
            font,
            calls,
            1,
            &points_glyphs,
            0,
            points_glyphs.len() as i32,
            resource_manager::composite_part_x(resources, rows, 12)?,
            resource_manager::composite_part_y(resources, rows, 12)?,
            4,
        )?;
        let weight_glyphs = bitmap_font::concat_glyphs(
            &bitmap_font::unsigned_decimal_glyphs(
                idiv(fields.maximum_carry_weight_tenths as i32, 10).expect("constant divisor"),
            ),
            &bitmap_font::require_text_glyphs(font, 64)?,
        );
        bitmap_font::draw_glyph_range(
            font,
            calls,
            0,
            &weight_glyphs,
            0,
            weight_glyphs.len() as i32,
            resource_manager::composite_part_x(resources, rows, 13)?,
            resource_manager::composite_part_y(resources, rows, 13)?,
            5,
        )?;

        // The experience bar: three stacked fills whose width is the level out
        // of ten, over the combined width of `CHARACTER_PANEL` parts 8, 9 and
        // 10. Part 8 supplies the origin and the height.
        let panel = sprite_id::CHARACTER_PANEL;
        let bar_width = iadd(
            iadd(
                resource_manager::composite_part_bounds(resources, panel, 5, 8)?[2],
                resource_manager::composite_part_bounds(resources, panel, 5, 9)?[2],
            ),
            resource_manager::composite_part_bounds(resources, panel, 5, 10)?[2],
        );
        let row_height = isub(
            idiv(
                resource_manager::composite_part_bounds(resources, panel, 5, 8)?[3],
                3,
            )
            .expect("constant divisor"),
            1,
        );
        let bar_x = resource_manager::composite_part_bounds(resources, panel, 5, 8)?[0];
        let bar_y = iadd(
            iadd(
                resource_manager::composite_part_bounds(resources, panel, 5, 8)?[1],
                row_height,
            ),
            1,
        );
        let filled =
            idiv(imul(bar_width, fields.player_level as i32), 10).expect("constant divisor");
        let third = idiv(row_height, 3).expect("constant divisor");
        calls.push("setColor 1594115".to_string());
        calls.push(format!("fillRect {bar_x} {bar_y} {filled} {third}"));
        calls.push("setColor 2670136".to_string());
        calls.push(format!(
            "fillRect {bar_x} {} {filled} {third}",
            iadd(bar_y, third)
        ));
        calls.push("setColor 1594115".to_string());
        calls.push(format!(
            "fillRect {bar_x} {} {filled} {third}",
            iadd(
                bar_y,
                idiv(imul(2, row_height), 3).expect("constant divisor")
            )
        ));

        hud::draw_soft_keys(
            font,
            resources,
            calls,
            input.image_label,
            input.world,
            input.state,
            1,
            0,
            391,
            true,
        )?;
        hud::draw_soft_keys(
            font,
            resources,
            calls,
            input.image_label,
            input.world,
            input.state,
            0,
            1,
            6,
            true,
        )?;
        Ok(())
    }

    /// `ItemTransferScreen.render(Graphics)` / `TradeScreen.render(Graphics)`.
    ///
    /// The two bodies differ in their panel composites, their soft-key prompts
    /// and the trade screen's extra price readout -- which **halves the price
    /// when the player's own strip has focus**, the only place the sell margin
    /// appears in the interface.
    fn render_exchange(
        &mut self,
        kind: ExchangeKind,
        input: &InventoryRenderInput<'_>,
        canvas: &mut crate::game_canvas::GameCanvasState,
        calls: &mut Vec<DrawCall>,
    ) -> JavaResult<()> {
        let resources = input.resources;
        let font = input.font;
        let screen = match kind {
            ExchangeKind::Transfer => &self.item_transfer,
            ExchangeKind::Trade => &self.trade,
        };
        let active_panel = screen.active_panel;
        let counterparty_focused = active_panel == ActivePanel::CounterpartyCarousel;
        let player_focused = active_panel == ActivePanel::PlayerCarousel;
        let (items, index): (Option<&[i16]>, i32) = if counterparty_focused {
            let list = match kind {
                ExchangeKind::Transfer => input.state.fields.pickup_item_ids.as_deref(),
                ExchangeKind::Trade => input.state.fields.merchant_item_ids.as_deref(),
            };
            (list, self.carousel.counterparty_selected_index)
        } else {
            (
                Some(&input.state.fields.inventory_item_ids),
                self.carousel.player_selected_index,
            )
        };

        let (background, readout_a, readout_b, panel) = match kind {
            ExchangeKind::Transfer => (
                sprite_id::TRANSFER_PANEL,
                sprite_id::TRANSFER_ACTION_ROW,
                sprite_id::TRANSFER_WEIGHT_READOUT,
                sprite_id::TRANSFER_COUNTERPARTY,
            ),
            ExchangeKind::Trade => (
                sprite_id::TRADE_PANEL,
                sprite_id::TRADE_PRICE_READOUT,
                sprite_id::TRANSFER_WEIGHT_READOUT,
                sprite_id::INVENTORY_PANEL,
            ),
        };
        resource_manager::draw_composite_sprite(
            resources,
            calls,
            input.image_label,
            background,
            0,
            0,
        )?;
        calls.push(format!("setClip 0 0 {LOGICAL_WIDTH} {LOGICAL_HEIGHT}"));
        if matches!(
            active_panel,
            ActivePanel::PlayerCarousel | ActivePanel::CounterpartyCarousel
        ) {
            let item = java_array_get(items.ok_or(JavaError::NullPointer)?, index)?;
            self.item_description_screen.body_text_id = item_description_text_id(item) as i32;
            self.item_description_screen.render(
                &mut self.scrollable_text_globals,
                font,
                calls,
                input.clock,
                canvas,
            )?;
        } else if active_panel == ActivePanel::Description {
            self.item_description_screen.render(
                &mut self.scrollable_text_globals,
                font,
                calls,
                input.clock,
                canvas,
            )?;
        }
        calls.push(format!("setClip 0 0 {LOGICAL_WIDTH} {LOGICAL_HEIGHT}"));
        for readout in [readout_a, readout_b] {
            resource_manager::draw_composite_sprite(
                resources,
                calls,
                input.image_label,
                readout,
                0,
                0,
            )?;
        }
        let prompt = match (kind, player_focused) {
            (ExchangeKind::Transfer, true) => 372,
            (ExchangeKind::Transfer, false) => 10,
            (ExchangeKind::Trade, true) => 375,
            (ExchangeKind::Trade, false) => 376,
        };
        hud::draw_soft_keys(
            font,
            resources,
            calls,
            input.image_label,
            input.world,
            input.state,
            1,
            0,
            prompt,
            true,
        )?;
        hud::draw_soft_keys(
            font,
            resources,
            calls,
            input.image_label,
            input.world,
            input.state,
            0,
            1,
            6,
            true,
        )?;

        bitmap_font::draw_text(
            font,
            calls,
            1,
            i32::from(crate::text_id::WEIGHT_309),
            resource_manager::composite_part_x(resources, panel, 6)?,
            resource_manager::composite_part_y(resources, panel, 6)?,
            5,
        )?;
        if kind == ExchangeKind::Trade {
            bitmap_font::draw_text(
                font,
                calls,
                1,
                i32::from(crate::text_id::PRICE_310),
                resource_manager::composite_part_x(resources, panel, 10)?,
                resource_manager::composite_part_y(resources, panel, 10)?,
                5,
            )?;
        }

        let fields = &input.state.fields;
        let carried = bitmap_font::concat_glyphs(
            &bitmap_font::concat_glyphs(
                &bitmap_font::tenths_decimal_glyphs(fields.current_carry_weight_tenths as i32),
                &bitmap_font::require_text_glyphs(font, 65)?,
            ),
            &bitmap_font::concat_glyphs(
                &bitmap_font::unsigned_decimal_glyphs(
                    idiv(fields.maximum_carry_weight_tenths as i32, 10).expect("constant divisor"),
                ),
                &bitmap_font::require_text_glyphs(font, 64)?,
            ),
        );
        let carried_part = if kind == ExchangeKind::Trade { 12 } else { 10 };
        bitmap_font::draw_glyph_range_with_decimal_point(
            font,
            calls,
            1,
            &carried,
            0,
            carried.len() as i32,
            resource_manager::composite_part_x(resources, panel, carried_part)?,
            resource_manager::composite_part_y(resources, panel, carried_part)?,
            5,
        )?;
        let selected = java_array_get(items.ok_or(JavaError::NullPointer)?, index)?;
        let item_weight = bitmap_font::concat_glyphs(
            &bitmap_font::tenths_decimal_glyphs(
                crate::game_state::item_weight_tenths_raw(selected) as i32,
            ),
            &bitmap_font::require_text_glyphs(font, 64)?,
        );
        bitmap_font::draw_glyph_range_with_decimal_point(
            font,
            calls,
            1,
            &item_weight,
            0,
            item_weight.len() as i32,
            resource_manager::composite_part_x(resources, panel, 7)?,
            resource_manager::composite_part_y(resources, panel, 7)?,
            5,
        )?;

        if kind == ExchangeKind::Trade {
            let shown = if player_focused {
                idiv(
                    crate::game_state::item_price_raw(java_array_get(
                        items.ok_or(JavaError::NullPointer)?,
                        index,
                    )?) as i32,
                    2,
                )
                .expect("constant divisor")
            } else {
                crate::game_state::item_price_raw(java_array_get(
                    items.ok_or(JavaError::NullPointer)?,
                    index,
                )?) as i32
            };
            let price_glyphs = bitmap_font::concat_glyphs(
                &bitmap_font::unsigned_decimal_glyphs(shown),
                &bitmap_font::require_text_glyphs(font, 66)?,
            );
            bitmap_font::draw_glyph_range(
                font,
                calls,
                1,
                &price_glyphs,
                0,
                price_glyphs.len() as i32,
                resource_manager::composite_part_x(resources, panel, 11)?,
                resource_manager::composite_part_y(resources, panel, 11)?,
                5,
            )?;
            let mut money =
                bitmap_font::number_sprite_ids(font, fields.money_balance as i32, false)?;
            let last = money.len() - 1;
            money[last] = 105;
            bitmap_font::draw_sprite_run(
                resources,
                calls,
                input.image_label,
                &money,
                resource_manager::composite_part_x(resources, panel, 13)?,
                resource_manager::composite_part_y(resources, panel, 13)?,
                bitmap_font::sprite_run_anchor::HORIZONTAL_CENTER,
            )?;
        }

        let (player_context, counterparty_context) = match kind {
            ExchangeKind::Transfer => (
                carousel_context::TRANSFER_PLAYER,
                carousel_context::TRANSFER_PICKUP,
            ),
            ExchangeKind::Trade => (
                carousel_context::TRADE_PLAYER,
                carousel_context::TRADE_MERCHANT,
            ),
        };
        self.carousel.context = player_context;
        self.player_items_carousel.render(
            resources,
            calls,
            input.image_label,
            &self.carousel,
            input.state,
        )?;
        if player_focused {
            self.player_items_carousel.draw_selection_outline(
                resources,
                calls,
                &self.carousel,
                input.state,
            )?;
        }
        self.carousel.context = counterparty_context;
        self.counterparty_items_carousel.render(
            resources,
            calls,
            input.image_label,
            &self.carousel,
            input.state,
        )?;
        if counterparty_focused {
            self.counterparty_items_carousel.draw_selection_outline(
                resources,
                calls,
                &self.carousel,
                input.state,
            )?;
        }
        Ok(())
    }
}

/// What an inventory key press asked the application to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum InventoryRoute {
    #[default]
    None,
    /// `showScreen(UiLayout.listMenuScreen, ListMenuContext.PAUSE_MENU)`.
    PauseMenu,
    /// `releaseUiImages()` then `showScreen(..., RESUME_GAMEPLAY)`.
    ResumeGameplay,
    /// The transfer screen's right-soft-key order: release, show, then clear
    /// the interaction trigger.
    ResumeGameplayThenClearDialogue,
    /// The last-loot-item order: clear the trigger first, then release and
    /// show. This is observably different if `showScreen` throws.
    ClearDialogueThenResumeGameplay,
}

/// Java statics read during one `InventoryController.keyPressed` call.
///
/// These remain borrowed from their sole owners. Grouping the read-only call
/// environment keeps the translated virtual-dispatch boundary explicit
/// without storing a second clock, resource table, or simulation timestamp on
/// an inventory screen.
#[derive(Clone, Copy)]
pub struct InventoryKeyInput<'a> {
    pub resources: &'a ResourceManagerState,
    pub clock: &'a dyn stalker_platform::Clock,
}

impl InventoryScreens {
    /// `InventoryController.keyPressed(int)` -- `activeScreen.keyPressed(i)`.
    ///
    /// Returns what the child asked the application to do, because the original
    /// calls `Application.showScreen` from inside the handler and the port
    /// keeps the game layer clear of the router.
    #[allow(clippy::too_many_arguments)]
    pub fn key_pressed(
        &mut self,
        action: i32,
        state: &mut crate::game_state::GameState,
        world: &mut crate::world_state::World,
        hud_timing: &mut crate::hud::HudTimingState,
        effects: &mut Vec<crate::gameplay_input::GameplayInputEffect>,
        input: InventoryKeyInput<'_>,
        canvas: &mut crate::game_canvas::GameCanvasState,
    ) -> JavaResult<InventoryRoute> {
        let child = self.controller.active_child.ok_or(JavaError::NullPointer)?;
        let route = match child {
            InventoryChild::Equipment => self.equipment_key_pressed(
                action,
                input.resources,
                state,
                world,
                hud_timing,
                effects,
                input.clock,
                canvas,
            )?,
            InventoryChild::Character => {
                let (route, upgrade) = self.character.key_pressed(action);
                if let Some(index) = upgrade {
                    crate::inventory::upgrade_attribute(state, index)?;
                }
                match route {
                    EquipmentRoute::PauseMenu => InventoryRoute::PauseMenu,
                    EquipmentRoute::None => InventoryRoute::None,
                }
            }
            InventoryChild::ItemTransfer => self.exchange_key_pressed(
                ExchangeKind::Transfer,
                action,
                input.resources,
                state,
                world,
                hud_timing,
                input.clock,
                canvas,
            )?,
            InventoryChild::Trade => self.exchange_key_pressed(
                ExchangeKind::Trade,
                action,
                input.resources,
                state,
                world,
                hud_timing,
                input.clock,
                canvas,
            )?,
            InventoryChild::EmptyScene => match self.empty_scene.key_pressed(action) {
                EquipmentRoute::PauseMenu => InventoryRoute::PauseMenu,
                EquipmentRoute::None => InventoryRoute::None,
            },
        };
        Ok(route)
    }

    #[allow(clippy::too_many_arguments)]
    fn equipment_key_pressed(
        &mut self,
        action: i32,
        resources: &ResourceManagerState,
        state: &mut crate::game_state::GameState,
        world: &mut crate::world_state::World,
        hud_timing: &mut crate::hud::HudTimingState,
        effects: &mut Vec<crate::gameplay_input::GameplayInputEffect>,
        clock: &dyn stalker_platform::Clock,
        canvas: &mut crate::game_canvas::GameCanvasState,
    ) -> JavaResult<InventoryRoute> {
        let width = |item: i16| crate::item_carousel::carousel_item_width(resources, item);
        let (route, reactivate_carousel) = self.equipment.key_pressed(
            action,
            state,
            world,
            hud_timing,
            effects,
            &mut self.player_items_carousel,
            &mut self.carousel,
            &width,
            &mut self.scrollable_text_globals,
            clock,
            canvas,
        )?;
        if reactivate_carousel {
            // `playerItemsCarousel.activate((byte) 1)`, re-counting the strip
            // after the toggle.
            self.player_items_carousel.activate(
                resources,
                &mut self.carousel,
                state,
                carousel_context::EQUIPMENT,
                &mut self.scrollable_text_globals,
                clock,
                canvas,
            );
        }
        Ok(match route {
            EquipmentRoute::PauseMenu => InventoryRoute::PauseMenu,
            EquipmentRoute::None => InventoryRoute::None,
        })
    }

    /// `ItemTransferScreen.keyPressed(int)` / `TradeScreen.keyPressed(int)`.
    #[allow(clippy::too_many_arguments)]
    fn exchange_key_pressed(
        &mut self,
        kind: ExchangeKind,
        action: i32,
        resources: &ResourceManagerState,
        state: &mut crate::game_state::GameState,
        world: &mut crate::world_state::World,
        hud_timing: &mut crate::hud::HudTimingState,
        clock: &dyn stalker_platform::Clock,
        canvas: &mut crate::game_canvas::GameCanvasState,
    ) -> JavaResult<InventoryRoute> {
        let (player_selected, counterparty_selected) = (
            self.carousel.player_selected_index,
            self.carousel.counterparty_selected_index,
        );
        let (player_context, counterparty_context) = match kind {
            ExchangeKind::Transfer => (
                carousel_context::TRANSFER_PLAYER,
                carousel_context::TRANSFER_PICKUP,
            ),
            ExchangeKind::Trade => (
                carousel_context::TRADE_PLAYER,
                carousel_context::TRADE_MERCHANT,
            ),
        };
        let panel = match kind {
            ExchangeKind::Transfer => self.item_transfer.active_panel,
            ExchangeKind::Trade => self.trade.active_panel,
        };
        let mut route = InventoryRoute::None;
        match action {
            screen_action::UP | screen_action::DOWN => match panel {
                ActivePanel::Description => self.item_description_screen.key_pressed(action),
                ActivePanel::Uninitialized => return Err(JavaError::NullPointer),
                ActivePanel::PlayerCarousel | ActivePanel::CounterpartyCarousel => {
                    let screen = match kind {
                        ExchangeKind::Transfer => &mut self.item_transfer,
                        ExchangeKind::Trade => &mut self.trade,
                    };
                    screen.switch_active_carousel(
                        self.player_items_carousel.linked_carousel,
                        self.counterparty_items_carousel.linked_carousel,
                        &mut self.scrollable_text_globals,
                        clock,
                    )?
                }
            },
            screen_action::LEFT | screen_action::RIGHT => {
                if panel == ActivePanel::PlayerCarousel {
                    self.carousel.context = player_context;
                }
                if panel == ActivePanel::CounterpartyCarousel {
                    self.carousel.context = counterparty_context;
                }
                let width = |item: i16| crate::item_carousel::carousel_item_width(resources, item);
                match panel {
                    ActivePanel::PlayerCarousel => self.player_items_carousel.key_pressed(
                        action,
                        &mut self.carousel,
                        state,
                        &width,
                        &mut self.scrollable_text_globals,
                        clock,
                        &mut |_| Ok(()),
                        canvas,
                    )?,
                    ActivePanel::CounterpartyCarousel => {
                        self.counterparty_items_carousel.key_pressed(
                            action,
                            &mut self.carousel,
                            state,
                            &width,
                            &mut self.scrollable_text_globals,
                            clock,
                            &mut |_| Ok(()),
                            canvas,
                        )?
                    }
                    ActivePanel::Description => self.item_description_screen.key_pressed(action),
                    ActivePanel::Uninitialized => return Err(JavaError::NullPointer),
                }
            }
            screen_action::SOFT_RIGHT => {
                route = match kind {
                    ExchangeKind::Transfer => InventoryRoute::ResumeGameplayThenClearDialogue,
                    ExchangeKind::Trade => InventoryRoute::ResumeGameplay,
                };
            }
            screen_action::SOFT_LEFT | screen_action::FIRE => {
                let confirmed = match kind {
                    ExchangeKind::Transfer => transfer_confirm(
                        state,
                        hud_timing,
                        world,
                        panel,
                        player_selected,
                        counterparty_selected,
                    )?,
                    ExchangeKind::Trade => trade_confirm(
                        state,
                        hud_timing,
                        world,
                        panel,
                        player_selected,
                        counterparty_selected,
                    )?,
                };
                match confirmed {
                    ConfirmedExchange::Counterparty => {
                        self.counterparty_items_carousel.activate(
                            resources,
                            &mut self.carousel,
                            state,
                            counterparty_context,
                            &mut self.scrollable_text_globals,
                            clock,
                            canvas,
                        );
                        self.player_items_carousel.activate(
                            resources,
                            &mut self.carousel,
                            state,
                            player_context,
                            &mut self.scrollable_text_globals,
                            clock,
                            canvas,
                        );
                        let counterparty_empty = match kind {
                            ExchangeKind::Transfer => state
                                .fields
                                .pickup_item_ids
                                .as_ref()
                                .ok_or(JavaError::NullPointer)?
                                .is_empty(),
                            ExchangeKind::Trade => state
                                .fields
                                .merchant_item_ids
                                .as_ref()
                                .ok_or(JavaError::NullPointer)?
                                .is_empty(),
                        };
                        if counterparty_empty {
                            route = match kind {
                                ExchangeKind::Transfer => {
                                    InventoryRoute::ClearDialogueThenResumeGameplay
                                }
                                ExchangeKind::Trade => InventoryRoute::ResumeGameplay,
                            };
                        }
                        // Retail's following `else if (activePanel == player)`
                        // is unreachable because this branch required the
                        // counterparty carousel and never reassigns it.
                    }
                    ConfirmedExchange::Player => {
                        self.player_items_carousel.activate(
                            resources,
                            &mut self.carousel,
                            state,
                            player_context,
                            &mut self.scrollable_text_globals,
                            clock,
                            canvas,
                        );
                        self.counterparty_items_carousel.activate(
                            resources,
                            &mut self.carousel,
                            state,
                            counterparty_context,
                            &mut self.scrollable_text_globals,
                            clock,
                            canvas,
                        );
                    }
                    ConfirmedExchange::None => {}
                }
            }
            _ => {}
        }
        Ok(route)
    }
}

/// `CharacterScreen.attributeAllocationSummary()`.
///
/// Six columns: the three upgrade counts, a reserved zero, the unspent points
/// and the total budget. The unspent count narrows the **sum** to a byte before
/// subtracting it from the level, so four upgrades past 127 would wrap -- a
/// dormant overflow, since the level caps the sum well below that.
pub fn attribute_allocation_summary(state: &crate::game_state::GameState) -> [i8; 6] {
    let counts = &state.fields.attribute_upgrade_counts;
    let spent = iadd(iadd(counts[0] as i32, counts[1] as i32), counts[2] as i32) as i8;
    [
        counts[0],
        counts[1],
        counts[2],
        0,
        isub(state.fields.player_level as i32, spent as i32) as i8,
        state.fields.player_level as i8,
    ]
}

/// `CharacterScreen.characterStatValues()`.
///
/// Accuracy percent, maximum health, and the bullet, radiation and anomaly
/// defence percentages.
pub fn character_stat_values(state: &crate::game_state::GameState) -> [i16; 5] {
    let fields = &state.fields;
    [
        fields.weapon_accuracy_percent as i16,
        fields.maximum_health,
        fields.bullet_defense_percent as i16,
        fields.radiation_defense_percent as i16,
        fields.anomaly_defense_percent as i16,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn inventories() -> crate::game_state::GameState {
        let mut state = crate::game_state::GameState::default();
        state.fields.inventory_item_ids = vec![101, 102, 110, 0, 0, 0, 0, 0];
        state.fields.inventory_item_count = 3;
        state.fields.pickup_item_ids = Some(vec![0; 4]);
        state.fields.merchant_item_ids = Some(vec![0; 4]);
        state.fields.equipped_item_ids_by_slot = vec![-1; 7];
        state
    }

    fn width(_item: i16) -> i32 {
        20
    }

    /// Half the context slots are placeholders.
    #[test]
    fn four_of_the_eight_contexts_are_placeholders() {
        let placeholders = CHILD_BY_CONTEXT
            .iter()
            .filter(|child| **child == InventoryChild::EmptyScene)
            .count();
        assert_eq!(placeholders, 4);
        assert_eq!(
            CHILD_BY_CONTEXT[inventory_context::EQUIPMENT as usize],
            InventoryChild::Equipment
        );
        assert_eq!(
            CHILD_BY_CONTEXT[inventory_context::TRADE as usize],
            InventoryChild::Trade
        );
    }

    /// The router installs the child and reports success regardless.
    #[test]
    fn the_router_always_reports_success() {
        let mut controller = InventoryController::default();
        for context in 0..inventory_context::COUNT as i8 {
            assert_eq!(controller.activate(context), Ok(true), "context {context}");
            assert_eq!(
                controller.active_child,
                Some(CHILD_BY_CONTEXT[context as usize])
            );
        }
    }

    /// An out-of-range context indexes past the array.
    #[test]
    fn an_unknown_context_is_out_of_bounds() {
        let mut controller = InventoryController::default();
        assert!(controller.activate(8).is_err());
        assert!(controller.activate(-1).is_err());
        assert_eq!(controller.active_child, None);
    }

    /// Two different keys perform the same toggle.
    #[test]
    fn the_left_key_and_fire_both_toggle_the_item() {
        for action in [screen_action::SOFT_LEFT, screen_action::FIRE] {
            let mut state = inventories();
            let mut screen = EquipmentScreen::default();
            let mut carousel = ItemCarousel {
                player_item_count: 3,
                ..ItemCarousel::new(0, 0, 60, 40)
            };
            let mut statics = CarouselStatics {
                context: carousel_context::EQUIPMENT,
                player_selected_index: 1,
                ..Default::default()
            };
            let mut hud = crate::hud::HudTimingState::default();
            let mut world = crate::world_state::World::default();
            let mut effects = Vec::new();
            let outcome = screen
                .key_pressed(
                    action,
                    &mut state,
                    &mut world,
                    &mut hud,
                    &mut effects,
                    &mut carousel,
                    &mut statics,
                    &width,
                    &mut ScrollableTextGlobals::default(),
                    &stalker_platform::VirtualClock::new(1_000),
                    &mut crate::game_canvas::GameCanvasState::default(),
                )
                .unwrap();
            // 102 is a consumable: activating it never fills a slot.
            assert_eq!(outcome, (EquipmentRoute::None, true), "action {action}");
            assert!(!crate::inventory::is_item_equipped(&state, 102));
        }
    }

    /// The toggle is a toggle: an equipped item is taken off.
    #[test]
    fn an_equipped_item_is_unequipped() {
        let mut screen = EquipmentScreen::default();
        let mut carousel = ItemCarousel {
            player_item_count: 3,
            ..ItemCarousel::new(0, 0, 60, 40)
        };
        let mut statics = CarouselStatics {
            context: carousel_context::EQUIPMENT,
            player_selected_index: 2,
            ..Default::default()
        };
        let mut state = inventories();
        let mut hud = crate::hud::HudTimingState::default();
        let mut world = crate::world_state::World::default();
        let mut effects = Vec::new();
        crate::inventory::activate_inventory_item(
            &mut state,
            &mut hud,
            &mut world,
            &mut effects,
            110,
        )
        .unwrap();
        assert!(crate::inventory::is_item_equipped(&state, 110), "jacket on");
        let outcome = screen
            .key_pressed(
                screen_action::FIRE,
                &mut state,
                &mut world,
                &mut hud,
                &mut effects,
                &mut carousel,
                &mut statics,
                &width,
                &mut ScrollableTextGlobals::default(),
                &stalker_platform::VirtualClock::new(1_000),
                &mut crate::game_canvas::GameCanvasState::default(),
            )
            .unwrap();
        assert_eq!(outcome, (EquipmentRoute::None, true));
        assert!(
            !crate::inventory::is_item_equipped(&state, 110),
            "taken off"
        );
    }

    /// Left and right are forwarded to the carousel rather than handled here.
    #[test]
    fn the_arrows_are_forwarded_to_the_carousel() {
        let mut screen = EquipmentScreen::default();
        let mut carousel = ItemCarousel {
            player_item_count: 3,
            ..ItemCarousel::new(0, 0, 60, 40)
        };
        let mut statics = CarouselStatics {
            context: carousel_context::EQUIPMENT,
            ..Default::default()
        };
        let mut state = inventories();
        let mut hud = crate::hud::HudTimingState::default();
        let mut world = crate::world_state::World::default();
        let mut effects = Vec::new();
        let outcome = screen
            .key_pressed(
                screen_action::RIGHT,
                &mut state,
                &mut world,
                &mut hud,
                &mut effects,
                &mut carousel,
                &mut statics,
                &width,
                &mut ScrollableTextGlobals::default(),
                &stalker_platform::VirtualClock::new(1_000),
                &mut crate::game_canvas::GameCanvasState::default(),
            )
            .unwrap();
        assert_eq!(outcome, (EquipmentRoute::None, false));
        assert_eq!(statics.player_selected_index, 1);
        let outcome = screen
            .key_pressed(
                screen_action::LEFT,
                &mut state,
                &mut world,
                &mut hud,
                &mut effects,
                &mut carousel,
                &mut statics,
                &width,
                &mut ScrollableTextGlobals::default(),
                &stalker_platform::VirtualClock::new(1_000),
                &mut crate::game_canvas::GameCanvasState::default(),
            )
            .unwrap();
        assert_eq!(outcome, (EquipmentRoute::None, false));
        assert_eq!(statics.player_selected_index, 0);
    }

    #[test]
    fn the_right_soft_key_opens_the_pause_menu() {
        let mut screen = EquipmentScreen::default();
        let mut carousel = ItemCarousel::new(0, 0, 60, 40);
        let mut statics = CarouselStatics::default();
        let mut state = inventories();
        let mut hud = crate::hud::HudTimingState::default();
        let mut world = crate::world_state::World::default();
        let mut effects = Vec::new();
        let outcome = screen
            .key_pressed(
                screen_action::SOFT_RIGHT,
                &mut state,
                &mut world,
                &mut hud,
                &mut effects,
                &mut carousel,
                &mut statics,
                &width,
                &mut ScrollableTextGlobals::default(),
                &stalker_platform::VirtualClock::new(1_000),
                &mut crate::game_canvas::GameCanvasState::default(),
            )
            .unwrap();
        assert_eq!(outcome, (EquipmentRoute::PauseMenu, false));

        let mut character = CharacterScreen::default();
        assert_eq!(
            character.key_pressed(screen_action::SOFT_RIGHT),
            (EquipmentRoute::PauseMenu, None)
        );
    }

    /// The attribute cursor wraps through exactly three entries.
    #[test]
    fn the_attribute_cursor_wraps_through_three() {
        let mut screen = CharacterScreen::default();
        let mut seen = Vec::new();
        for _ in 0..7 {
            screen.key_pressed(screen_action::DOWN);
            seen.push(screen.selected_attribute_index);
        }
        assert_eq!(seen, vec![1, 2, 0, 1, 2, 0, 1]);

        let mut up = CharacterScreen::default();
        let mut seen = Vec::new();
        for _ in 0..7 {
            up.key_pressed(screen_action::UP);
            seen.push(up.selected_attribute_index);
        }
        assert_eq!(seen, vec![2, 1, 0, 2, 1, 0, 2]);
    }

    /// The left soft key requests an upgrade for whichever row is selected.
    #[test]
    fn the_left_key_upgrades_the_selected_attribute() {
        let mut screen = CharacterScreen::default();
        let mut requested = Vec::new();
        requested.push(screen.key_pressed(screen_action::SOFT_LEFT).1.unwrap());
        screen.key_pressed(screen_action::DOWN);
        requested.push(screen.key_pressed(screen_action::SOFT_LEFT).1.unwrap());
        screen.key_pressed(screen_action::DOWN);
        requested.push(screen.key_pressed(screen_action::SOFT_LEFT).1.unwrap());
        assert_eq!(requested, vec![0, 1, 2]);
    }

    /// The description record is a bare offset from the first item's text.
    #[test]
    fn the_description_text_is_an_offset_from_the_first_item() {
        assert_eq!(item_description_text_id(101), 311);
        assert_eq!(item_description_text_id(126), 336);
        // No range check: an ID below the first item addresses an earlier
        // record rather than falling back.
        assert_eq!(item_description_text_id(100), 310);
    }

    /// The unspent-points column is the level less the three upgrade counts.
    #[test]
    fn the_allocation_summary_reports_unspent_points() {
        let mut state = crate::game_state::GameState::new();
        state.fields.player_level = 5;
        state.fields.attribute_upgrade_counts = vec![1, 2, 0];
        let summary = attribute_allocation_summary(&state);
        assert_eq!(summary, [1, 2, 0, 0, 2, 5]);

        let stats = character_stat_values(&state);
        assert_eq!(stats[1], state.fields.maximum_health);
        assert_eq!(stats[0], state.fields.weapon_accuracy_percent as i16);
    }
}

#[cfg(test)]
mod empty_scene_tests {
    use super::*;

    #[test]
    fn the_empty_scene_screen_accepts_one_key() {
        let mut empty = EmptySceneScreen::default();
        for context in -2..10i8 {
            assert!(empty.activate(context));
        }
        for action in [
            screen_action::UP,
            screen_action::FIRE,
            screen_action::SOFT_LEFT,
        ] {
            assert_eq!(
                empty.key_pressed(action),
                EquipmentRoute::None,
                "action {action}"
            );
        }
        assert_eq!(
            empty.key_pressed(screen_action::SOFT_RIGHT),
            EquipmentRoute::PauseMenu
        );
    }

    #[test]
    fn the_empty_scene_screen_draws_its_frame_and_literal() {
        let resources = ResourceManagerState::synthetic(51, 1);
        let mut calls = Vec::new();
        EmptySceneScreen::default()
            .render(&resources, &mut calls, &|_| "atlas".to_string())
            .unwrap();

        assert_eq!(calls.len(), 3);
        assert!(calls[0].starts_with("drawRegion atlas "));
        assert_eq!(calls[1], "setClip 0 0 176 208");
        assert_eq!(calls[2], "drawString Empty scene 88 104 17");
    }
}
