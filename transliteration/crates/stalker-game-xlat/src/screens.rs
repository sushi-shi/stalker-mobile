//! `FramedScreen` and its subclasses' routing tables, transliterated.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! Every framed screen is the same shape: a `short[4][context]` table of prompt
//! text IDs by role, and two parallel destination tables -- one per soft key --
//! mapping the activation context to the screen and context to route to. The
//! subclasses differ only in the table contents, so the tables live here as
//! data and `activate` is written once.
//!
//! Java's `FramedScreen` hierarchy becomes composition here: every subclass
//! owns a [`FramedScreen`] plus its own half, and the two `instanceof` tests the
//! render bodies perform become a [`FramedKind`] tag.

use stalker_jvm::math::{iadd, idiv, imul, ishr, isub};
use stalker_jvm::{java_array_ref, JavaError, JavaResult};

use crate::bitmap_font::{self, BitmapFontState, DrawCall, WrappedLine};
use crate::interval_timer::IntervalTimer;
use crate::main_menu::{LOGICAL_HEIGHT, LOGICAL_WIDTH};
use crate::platform_util;
use crate::resource_manager::{self, ResourceManagerState};
use crate::ui_layout::{UiLayoutState, LIST_ROW_HEIGHT, UI_LINE_HEIGHT};

/// Which row of `promptTextIdsByRoleAndContext` a text ID comes from.
pub mod prompt_role {
    pub const TITLE: usize = 0;
    pub const SECONDARY: usize = 1;
    pub const PRIMARY: usize = 2;
    /// A fourth row exists and is *not* read by `FramedScreen.activate`; the
    /// subclasses use it for their body text.
    pub const BODY: usize = 3;
}

/// Which screen a route lands on. The Java tables hold `Screen` references;
/// the port names them, since identity is what the routing decides.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenRef {
    MainMenu,
    Loading,
    ListMenu,
    Settings,
    SaveSlot,
    Information,
    ConfirmationDialog,
    PlayerName,
    InventoryController,
    /// Not in any routing table: `Application.gameplayScreen` is installed
    /// directly by `resumeGameplay`, which is why leaving the menu is not a
    /// route but an assignment.
    Gameplay,
    /// `DebugScreen`, reached only by its own key handler.
    Debug,
}

impl ScreenRef {
    /// The name a routing dump reports.
    pub fn dump_name(self) -> &'static str {
        match self {
            Self::Gameplay => "Gameplay",
            Self::Debug => "Debug",
            Self::MainMenu => "MainMenu",
            Self::Loading => "Loading",
            Self::ListMenu => "ListMenu",
            Self::Settings => "Settings",
            Self::SaveSlot => "SaveSlot",
            Self::Information => "Information",
            Self::ConfirmationDialog => "ConfirmationDialog",
            Self::PlayerName => "PlayerName",
            Self::InventoryController => "InventoryController",
        }
    }
}

/// Which concrete subclass a `FramedScreen` is.
///
/// `FramedScreen.render` and `ConfirmationDialog.render` both branch on
/// `instanceof`, so the tag is load-bearing rather than documentation: the
/// framed chrome draws an extra row marker for two subclasses, and the dialog
/// body suppresses its centred prompt for one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FramedKind {
    ConfirmationDialog,
    PlayerName,
    Information,
    ListMenu,
    Settings,
    SaveSlot,
}

/// `ConfirmationContext` -- the six rows of `ConfirmationDialog`'s tables.
pub mod confirmation_context {
    /// Unused slot; routes back to the main-menu alias.
    pub const NONE: i8 = 0;
    /// "start new game?"
    pub const START_NEW_GAME: i8 = 1;
    /// "leave the game?"
    pub const LEAVE_THE_GAME: i8 = 2;
    /// "leave application?"
    pub const LEAVE_APPLICATION: i8 = 3;
    /// The fresh-install sound question opened by `LoadingScreen`.
    pub const ENABLE_SOUND: i8 = 4;
    /// "rewrite?" before replacing an occupied save slot.
    pub const REWRITE_SAVE: i8 = 5;
}

/// Animation-frame ordinals of the list-menu selection cursor.
pub mod cursor_frame {
    pub const FRAME_0: i32 = 0;
    pub const FRAME_1: i32 = 1;
    pub const FRAME_2: i32 = 2;
    pub const FRAME_3: i32 = 3;
    pub const FRAME_4: i32 = 4;
    pub const FRAME_5: i32 = 5;
    pub const FRAME_LAST: i32 = 6;
    pub const FIRST_SPRITE_ID: i32 = 131;
}

/// One framed screen's tables.
#[derive(Debug, Clone, PartialEq)]
pub struct FramedScreen {
    pub kind: FramedKind,
    pub prompt_text_ids_by_role_and_context: Vec<Vec<i16>>,
    /// `null` in Java where a screen has no route for that soft key, which is
    /// distinct from an empty table -- `InformationScreen` leaves both primary
    /// tables and its secondary *contexts* unassigned.
    pub primary_destination_screens_by_context: Option<Vec<ScreenRef>>,
    pub primary_destination_contexts_by_context: Option<Vec<i8>>,
    pub secondary_destination_screens_by_context: Option<Vec<ScreenRef>>,
    pub secondary_destination_contexts_by_context: Option<Vec<i8>>,
    // Set by `activate`.
    pub title_text_id: i16,
    pub secondary_prompt_text_id: i16,
    pub primary_prompt_text_id: i16,
    pub selected_context: i8,
    pub frame_composite_id: i8,
}

/// `FramedScreen`'s statics: the content bounds the constructor installs and
/// the redraw clip each subclass rewrites immediately before calling `render`.
///
/// The clip fields start at zero, so a `FramedScreen.render` reached before any
/// subclass has set them clips everything away. Nothing in the recovered call
/// graph does that, but the zeroes are the declared initial state.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FramedScreenStatics {
    pub content_x: i32,
    pub content_y: i32,
    pub content_width: i32,
    pub content_height: i32,
    pub frame_redraw_clip_x: i32,
    pub frame_redraw_clip_y: i32,
    pub frame_redraw_clip_width: i32,
    pub frame_redraw_clip_height: i32,
}

impl FramedScreenStatics {
    /// `initializeContentBounds()`, which the `FramedScreen` constructor calls.
    /// Four literals, so every framed screen shares one content rectangle.
    pub fn initialize_content_bounds(&mut self) {
        self.content_x = 35;
        self.content_y = 45;
        self.content_width = 105;
        self.content_height = 125;
    }

    /// The whole-canvas clip `ConfirmationDialog`, `InformationScreen` and
    /// `ListMenuScreen`'s full redraw all install before delegating up.
    fn set_full_canvas_clip(&mut self) {
        self.frame_redraw_clip_x = 0;
        self.frame_redraw_clip_y = 0;
        self.frame_redraw_clip_width = LOGICAL_WIDTH;
        self.frame_redraw_clip_height = LOGICAL_HEIGHT;
    }
}

impl FramedScreen {
    /// `FramedScreen.initialize()` -- the base lifecycle hook is empty.
    pub fn initialize(&mut self) {}

    /// `FramedScreen.activate(byte)`.
    ///
    /// Reads rows 0, 1 and 2 for the title and the two soft-key prompts, stores
    /// the context, and always returns true -- a framed screen never refuses to
    /// become active.
    pub fn activate(&mut self, context: i8) -> JavaResult<bool> {
        let slot = context as usize;
        let title_row = self
            .prompt_text_ids_by_role_and_context
            .get(prompt_role::TITLE)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: prompt_role::TITLE as i32,
                length: self.prompt_text_ids_by_role_and_context.len() as i32,
            })?;
        self.title_text_id = *title_row
            .get(slot)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: context as i32,
                length: title_row.len() as i32,
            })?;

        // Keep the three reads and writes separate. Java can publish the title
        // before a ragged second/third row throws.
        let secondary_row = self
            .prompt_text_ids_by_role_and_context
            .get(prompt_role::SECONDARY)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: prompt_role::SECONDARY as i32,
                length: self.prompt_text_ids_by_role_and_context.len() as i32,
            })?;
        self.secondary_prompt_text_id =
            *secondary_row
                .get(slot)
                .ok_or(JavaError::ArrayIndexOutOfBounds {
                    index: context as i32,
                    length: secondary_row.len() as i32,
                })?;

        let primary_row = self
            .prompt_text_ids_by_role_and_context
            .get(prompt_role::PRIMARY)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: prompt_role::PRIMARY as i32,
                length: self.prompt_text_ids_by_role_and_context.len() as i32,
            })?;
        self.primary_prompt_text_id =
            *primary_row
                .get(slot)
                .ok_or(JavaError::ArrayIndexOutOfBounds {
                    index: context as i32,
                    length: primary_row.len() as i32,
                })?;
        self.selected_context = context;
        Ok(true)
    }

    /// `FramedScreen.keyPressed(int)` -- concrete framed screens override it.
    pub fn key_pressed(&mut self, _game_action: i32) {}

    /// `FramedScreen.render(Graphics)`.
    ///
    /// Clips to the subclass's redraw rectangle, clears to black, draws the
    /// frame composite, and lays the three chrome labels out from `UiLayout`'s
    /// centres. The extra row marker is drawn for exactly two subclasses; the
    /// clear is **not** restricted to the clip, so a partial redraw still issues
    /// a full-canvas `fillRect` that the clip is what actually bounds.
    pub fn render(
        &self,
        font: &BitmapFontState,
        layout: &UiLayoutState,
        resources: &ResourceManagerState,
        statics: &FramedScreenStatics,
        image_label: &dyn Fn(i8) -> String,
        calls: &mut Vec<DrawCall>,
    ) -> JavaResult<()> {
        calls.push(format!(
            "setClip {} {} {} {}",
            statics.frame_redraw_clip_x,
            statics.frame_redraw_clip_y,
            statics.frame_redraw_clip_width,
            statics.frame_redraw_clip_height
        ));
        calls.push("setColor 0".to_string());
        calls.push(format!("fillRect 0 0 {LOGICAL_WIDTH} {LOGICAL_HEIGHT}"));
        resource_manager::draw_composite_sprite(
            resources,
            calls,
            image_label,
            self.frame_composite_id as i32,
            0,
            0,
        )?;
        if self.kind == FramedKind::SaveSlot || self.kind == FramedKind::Settings {
            resource_manager::draw_sprite(
                resources,
                calls,
                image_label,
                crate::sprite_id::SETTINGS_ROW_MARKER,
                2,
                187,
                20,
            )?;
        }
        calls.push("setColor 15637809".to_string());
        bitmap_font::draw_text(
            font,
            calls,
            0,
            self.title_text_id as i32,
            layout.chrome_primary_center_x,
            layout.chrome_primary_center_y,
            9,
        )?;
        bitmap_font::draw_text(
            font,
            calls,
            0,
            self.secondary_prompt_text_id as i32,
            layout.chrome_secondary_center_x,
            layout.chrome_secondary_center_y,
            5,
        )?;
        bitmap_font::draw_text(
            font,
            calls,
            0,
            self.primary_prompt_text_id as i32,
            layout.chrome_tertiary_center_x,
            layout.chrome_tertiary_center_y,
            5,
        )?;
        Ok(())
    }

    /// `ConfirmationDialog.activate(byte)` -- the base plus the dialog frame.
    pub fn activate_confirmation_dialog(&mut self, context: i8) -> JavaResult<bool> {
        self.activate(context)?;
        self.frame_composite_id = crate::sprite_id::DIALOG_FRAME as i8;
        Ok(true)
    }

    /// `ConfirmationDialog.render(Graphics)`.
    ///
    /// Draws the framed chrome, punches a black panel over the middle half, and
    /// centres the question. `PlayerNameScreen` reuses this body and **returns
    /// before the question**, because its own render draws the alphabet grid in
    /// that space instead.
    #[allow(clippy::too_many_arguments)]
    pub fn render_confirmation_dialog(
        &self,
        font: &BitmapFontState,
        layout: &UiLayoutState,
        resources: &ResourceManagerState,
        statics: &mut FramedScreenStatics,
        image_label: &dyn Fn(i8) -> String,
        calls: &mut Vec<DrawCall>,
    ) -> JavaResult<()> {
        statics.set_full_canvas_clip();
        self.render(font, layout, resources, statics, image_label, calls)?;
        calls.push("setColor 0".to_string());
        calls.push(format!(
            "fillRect {} {} {} {}",
            idiv(LOGICAL_WIDTH, 4).expect("constant divisor"),
            isub(idiv(LOGICAL_HEIGHT, 4).expect("constant divisor"), 5),
            idiv(imul(2, LOGICAL_WIDTH), 4).expect("constant divisor"),
            iadd(
                idiv(imul(2, LOGICAL_HEIGHT), 4).expect("constant divisor"),
                5
            ),
        ));
        if self.kind == FramedKind::PlayerName {
            return Ok(());
        }
        let body_row = java_array_ref(
            &self.prompt_text_ids_by_role_and_context,
            prompt_role::BODY as i32,
        )?;
        let body_text_id = *java_array_ref(body_row, self.selected_context as i32)?;
        bitmap_font::draw_text(
            font,
            calls,
            0,
            body_text_id as i32,
            iadd(statics.content_x, ishr(statics.content_width, 1)),
            iadd(statics.content_y, ishr(statics.content_height, 1)),
            9,
        )?;
        Ok(())
    }

    /// The route the primary (right) soft key takes from a context.
    pub fn primary_route(&self, context: i8) -> JavaResult<(ScreenRef, i8)> {
        let slot = context as usize;
        let screens = self
            .primary_destination_screens_by_context
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        let screen = *screens.get(slot).ok_or(JavaError::ArrayIndexOutOfBounds {
            index: context as i32,
            length: screens.len() as i32,
        })?;
        let contexts = self
            .primary_destination_contexts_by_context
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        let destination_context = *contexts.get(slot).ok_or(JavaError::ArrayIndexOutOfBounds {
            index: context as i32,
            length: contexts.len() as i32,
        })?;
        Ok((screen, destination_context))
    }

    /// The route the secondary (left) soft key takes from a context.
    pub fn secondary_route(&self, context: i8) -> JavaResult<(ScreenRef, i8)> {
        let slot = context as usize;
        let screens = self
            .secondary_destination_screens_by_context
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        let screen = *screens.get(slot).ok_or(JavaError::ArrayIndexOutOfBounds {
            index: context as i32,
            length: screens.len() as i32,
        })?;
        let contexts = self
            .secondary_destination_contexts_by_context
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        let destination_context = *contexts.get(slot).ok_or(JavaError::ArrayIndexOutOfBounds {
            index: context as i32,
            length: contexts.len() as i32,
        })?;
        Ok((screen, destination_context))
    }

    pub fn context_count(&self) -> usize {
        self.prompt_text_ids_by_role_and_context[prompt_role::TITLE].len()
    }

    /// `ConfirmationDialog.initialize()` (also inherited unchanged by
    /// `PlayerNameScreen`). The constructor installs only the prompt/context
    /// arrays; these screen-reference arrays cannot be built until
    /// `Application.initializeScreens()` has published the other screens.
    pub fn initialize_confirmation_routes(&mut self) {
        self.primary_destination_screens_by_context = Some(vec![
            ScreenRef::MainMenu,
            ScreenRef::Loading,
            ScreenRef::MainMenu,
            ScreenRef::MainMenu,
            ScreenRef::MainMenu,
            ScreenRef::Loading,
        ]);
        self.secondary_destination_screens_by_context = Some(vec![
            ScreenRef::MainMenu,
            ScreenRef::MainMenu,
            ScreenRef::MainMenu,
            ScreenRef::MainMenu,
            ScreenRef::MainMenu,
            ScreenRef::ListMenu,
        ]);
    }

    /// `InformationScreen.initialize()`'s sole assignment.
    pub fn initialize_information_routes(&mut self) {
        self.secondary_destination_screens_by_context = Some(vec![
            ScreenRef::MainMenu,
            ScreenRef::MainMenu,
            ScreenRef::MainMenu,
            ScreenRef::MainMenu,
        ]);
    }
}

/// `ConfirmationDialog` -- the six-context yes/no modal.
///
/// Contexts: 0 unused, 1 new game, 2 leave the game, 3 leave the application,
/// 4 enable sound, 5 rewrite a save.
pub fn confirmation_dialog() -> FramedScreen {
    FramedScreen {
        kind: FramedKind::ConfirmationDialog,
        prompt_text_ids_by_role_and_context: vec![
            vec![
                crate::text_id::BLANK_0,
                crate::text_id::NEW_GAME_21,
                crate::text_id::BLANK_18,
                crate::text_id::EXIT_27,
                crate::text_id::BLANK_19,
                crate::text_id::REWRITE_16,
            ],
            vec![
                crate::text_id::BLANK_0,
                crate::text_id::CANCEL_7,
                crate::text_id::NO_4,
                crate::text_id::NO_4,
                crate::text_id::NO_4,
                crate::text_id::CANCEL_7,
            ],
            vec![
                crate::text_id::BLANK_0,
                crate::text_id::OK_2,
                crate::text_id::YES_3,
                crate::text_id::YES_3,
                crate::text_id::YES_3,
                crate::text_id::OK_2,
            ],
            vec![
                crate::text_id::BLANK_0,
                crate::text_id::START_NEW_GAME_28,
                crate::text_id::LEAVE_THE_GAME_33,
                crate::text_id::LEAVE_APPLICATION_32,
                crate::text_id::ENABLE_SOUND_34,
                crate::text_id::REWRITE_16,
            ],
        ],
        primary_destination_screens_by_context: None,
        primary_destination_contexts_by_context: Some(vec![0, 1, 1, 10, 1, 2]),
        secondary_destination_screens_by_context: None,
        secondary_destination_contexts_by_context: Some(vec![0, 1, 14, 1, 16, 2]),
        title_text_id: 0,
        secondary_prompt_text_id: 0,
        primary_prompt_text_id: 0,
        selected_context: 0,
        frame_composite_id: 0,
    }
}

/// `InformationScreen` -- help, about, and message pages.
///
/// Only the secondary destinations are populated: the primary soft key has no
/// route here, so the tables are shorter than `ConfirmationDialog`'s.
pub fn information_screen() -> FramedScreen {
    FramedScreen {
        kind: FramedKind::Information,
        prompt_text_ids_by_role_and_context: vec![
            vec![
                crate::text_id::BLANK_0,
                crate::text_id::HELP_24,
                crate::text_id::ABOUT_25,
                crate::text_id::MESSAGE_17,
            ],
            vec![crate::text_id::BLANK_0; 4],
            vec![
                crate::text_id::BLANK_0,
                crate::text_id::MENU_1,
                crate::text_id::MENU_1,
                crate::text_id::MENU_1,
            ],
            vec![
                crate::text_id::BLANK_0,
                crate::text_id::HELP_30,
                crate::text_id::HERE_WE_ARE_31,
                crate::text_id::TOO_MANY_PLAYERS_35,
            ],
        ],
        primary_destination_screens_by_context: None,
        primary_destination_contexts_by_context: None,
        secondary_destination_screens_by_context: None,
        secondary_destination_contexts_by_context: None,
        title_text_id: 0,
        secondary_prompt_text_id: 0,
        primary_prompt_text_id: 0,
        selected_context: 0,
        frame_composite_id: 0,
    }
}

/// `InformationScreen` -- `FramedScreen` plus the scrolling body it wraps.
#[derive(Debug, Clone, PartialEq)]
pub struct InformationScreen {
    pub framed: FramedScreen,
    pub content_text_id: i16,
    pub text_top_y: i32,
    pub wrapped_line_count: i32,
    pub wrapped_lines: Vec<WrappedLine>,
}

/// `creditsLineTextIds` -- the eight fixed lines context 2 draws instead of a
/// wrapped record.
pub const CREDITS_LINE_TEXT_IDS: [i16; 8] = [
    crate::text_id::T_A_L_K_392,
    crate::text_id::VERSION_1_393,
    crate::text_id::C_DEVELOPER_379,
    crate::text_id::QPLAZE_380,
    crate::text_id::WWW_381,
    crate::text_id::C_PUBLISHER_382,
    crate::text_id::NOMOC_383,
    crate::text_id::WWW_384,
];

impl InformationScreen {
    /// `InformationScreen()`.
    pub fn new(statics: &FramedScreenStatics) -> Self {
        Self {
            framed: information_screen(),
            content_text_id: 0,
            text_top_y: statics.content_y,
            wrapped_line_count: 0,
            wrapped_lines: Vec::new(),
        }
    }

    /// `initialize()` -- only the secondary destinations.
    pub fn initialize(&mut self) {
        self.framed.initialize_information_routes();
    }

    /// `activate(byte)`.
    pub fn activate(&mut self, context: i8, statics: &FramedScreenStatics) -> JavaResult<bool> {
        self.framed.activate(context)?;
        let body_row = self
            .framed
            .prompt_text_ids_by_role_and_context
            .get(prompt_role::BODY)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: prompt_role::BODY as i32,
                length: self.framed.prompt_text_ids_by_role_and_context.len() as i32,
            })?;
        self.content_text_id =
            *body_row
                .get(context as usize)
                .ok_or(JavaError::ArrayIndexOutOfBounds {
                    index: context as i32,
                    length: body_row.len() as i32,
                })?;
        self.framed.frame_composite_id = crate::sprite_id::CONTENT_FRAME as i8;
        self.wrapped_line_count = 0;
        self.text_top_y = statics.content_y;
        Ok(true)
    }

    /// `render(Graphics)`.
    ///
    /// The credits path returns **before** the scrollbar, so context 2 is the
    /// one information page with no scrollbar at all.
    ///
    /// Note the wrap width is `contentWidth + 15` while the frame composite is
    /// drawn at the plain content bounds, so the body deliberately overhangs the
    /// frame by fifteen pixels.
    pub fn render(
        &mut self,
        font: &BitmapFontState,
        layout: &UiLayoutState,
        resources: &ResourceManagerState,
        statics: &mut FramedScreenStatics,
        image_label: &dyn Fn(i8) -> String,
        calls: &mut Vec<DrawCall>,
    ) -> JavaResult<()> {
        statics.set_full_canvas_clip();
        self.framed
            .render(font, layout, resources, statics, image_label, calls)?;
        if self.content_text_id == 31 {
            render_credits(font, layout, statics, calls)?;
            return Ok(());
        }
        self.wrapped_lines = bitmap_font::wrap_text(
            font,
            self.content_text_id as i32,
            iadd(statics.content_width, 15),
            1,
        )?;
        self.wrapped_line_count = 0;
        calls.push(format!(
            "setClip {} {} {} {}",
            statics.content_x,
            statics.content_y,
            iadd(statics.content_width, 15),
            statics.content_height
        ));
        calls.push("setColor 8421504".to_string());
        self.wrapped_line_count = self.wrapped_lines.len() as i32;
        bitmap_font::draw_wrapped_text(
            font,
            calls,
            self.content_text_id as i32,
            iadd(statics.content_x, 5),
            self.text_top_y,
            0,
            1,
            0,
            -1,
            &self.wrapped_lines,
        )?;
        calls.push(format!("setClip 0 0 {LOGICAL_WIDTH} {LOGICAL_HEIGHT}"));
        self.render_scrollbar(font, resources, statics, calls)
    }

    /// `renderScrollbar()`.
    ///
    /// Two divisions by `overflowHeight`, neither guarded: a page whose wrapped
    /// height lands exactly on the content height divides by zero and throws
    /// out of `render`. The port returns that as `Err` rather than panicking so
    /// the reachable case stays observable.
    fn render_scrollbar(
        &self,
        font: &BitmapFontState,
        resources: &ResourceManagerState,
        statics: &FramedScreenStatics,
        calls: &mut Vec<DrawCall>,
    ) -> JavaResult<()> {
        let overflow_height = isub(
            imul(
                iadd(self.wrapped_line_count, 1),
                bitmap_font::font_height(font, 1)?,
            ),
            statics.content_height,
        );
        let scrolled = platform_util::abs_int(isub(self.text_top_y, statics.content_y));
        let track_x = iadd(iadd(statics.content_x, statics.content_width), 10);
        let track_y = iadd(
            resource_manager::composite_part_bounds(
                resources,
                crate::sprite_id::CONTENT_FRAME,
                4,
                0,
            )?[1],
            5,
        );
        calls.push("setColor 8421504".to_string());
        calls.push(format!("drawRect {track_x} {track_y} 5 148"));
        let thumb_height = idiv(
            imul(148, bitmap_font::font_height(font, 1)?),
            overflow_height,
        )?;
        let mut thumb_y = iadd(
            track_y,
            idiv(imul(isub(148, thumb_height), scrolled), overflow_height)?,
        );
        if platform_util::abs_int(isub(overflow_height, scrolled))
            < bitmap_font::font_height(font, 1)?
        {
            thumb_y = iadd(thumb_y, isub(overflow_height, scrolled));
        }
        calls.push(format!("fillRect {track_x} {thumb_y} 5 {thumb_height}"));
        Ok(())
    }

    /// `keyPressed(int)`.
    ///
    /// Up and down move the body by one line each and are **asymmetrically
    /// bounded**: up stops once the text is back at the top, down stops once the
    /// last line has passed the content bottom.
    pub fn key_pressed(
        &mut self,
        action: i32,
        font: &BitmapFontState,
        statics: &FramedScreenStatics,
    ) -> JavaResult<Option<(ScreenRef, i8)>> {
        use crate::screen_state::screen_action;
        match action {
            screen_action::UP => {
                if self.text_top_y < statics.content_y {
                    self.text_top_y = iadd(self.text_top_y, bitmap_font::font_height(font, 1)?);
                }
                Ok(None)
            }
            screen_action::SOFT_RIGHT => {
                // The context is the literal `MainMenuContext.SHOW_WITH_MUSIC`,
                // not a lookup: `secondaryDestinationContextsByContext` is never
                // assigned on this screen.
                let screens = self
                    .framed
                    .secondary_destination_screens_by_context
                    .as_ref()
                    .ok_or(JavaError::NullPointer)?;
                let screen = *screens.get(self.framed.selected_context as usize).ok_or(
                    JavaError::ArrayIndexOutOfBounds {
                        index: self.framed.selected_context as i32,
                        length: screens.len() as i32,
                    },
                )?;
                Ok(Some((
                    screen,
                    crate::main_menu::main_menu_context::SHOW_WITH_MUSIC,
                )))
            }
            screen_action::DOWN => {
                if iadd(
                    self.text_top_y,
                    imul(self.wrapped_line_count, bitmap_font::font_height(font, 1)?),
                ) > iadd(statics.content_y, statics.content_height)
                {
                    self.text_top_y = isub(self.text_top_y, bitmap_font::font_height(font, 1)?);
                }
                Ok(None)
            }
            _ => Ok(None),
        }
    }
}

/// `InformationScreen.renderCredits()` -- eight centred lines in font 1.
pub fn render_credits(
    font: &BitmapFontState,
    _layout: &UiLayoutState,
    statics: &FramedScreenStatics,
    calls: &mut Vec<DrawCall>,
) -> JavaResult<()> {
    let mut line_index = 0i8;
    while (line_index as i32) < 8 {
        bitmap_font::draw_text(
            font,
            calls,
            1,
            CREDITS_LINE_TEXT_IDS[line_index as usize] as i32,
            isub(
                idiv(LOGICAL_WIDTH, 2).expect("constant divisor"),
                idiv(
                    bitmap_font::measure_text_with_cell_spacing(
                        font,
                        1,
                        CREDITS_LINE_TEXT_IDS[line_index as usize] as i32,
                    )?,
                    2,
                )
                .expect("constant divisor"),
            ),
            iadd(statics.content_y, imul(UI_LINE_HEIGHT, line_index as i32)),
            0,
        )?;
        line_index = (line_index as i32 + 1) as i8;
    }
    Ok(())
}

/// `ListMenuScreen`'s prompt table -- **three roles, not four**. `FramedScreen`
/// only reads rows 0-2, and no list screen has a body row, so indexing row 3
/// here would throw.
pub fn list_menu_prompt_table() -> Vec<Vec<i16>> {
    vec![
        vec![0, 23, 37, 367, 41],
        vec![0, 6, 0, 0, 7],
        vec![0, 10, 10, 6, 11],
    ]
}

/// `settingsItemTextIds` / `pauseMenuItemTextIds` and their context tables.
pub const SETTINGS_ITEM_TEXT_IDS: [i32; 2] = [42, 43];
pub const SETTINGS_ITEM_DESTINATION_CONTEXTS: [i8; 2] = [0, 0];
pub const PAUSE_MENU_ITEM_TEXT_IDS: [i32; 7] = [57, 58, 0, 50, 51, 56, 367];
pub const PAUSE_MENU_ITEM_DESTINATION_CONTEXTS: [i8; 7] = [14, 1, 0, 3, 5, 14, 3];

/// `itemTextIdsByActivationContext` -- **four slots, two of them null**, while
/// the prompt table has five contexts. Context 4 therefore overruns this table
/// and context 0 dereferences a null one; both are reachable through
/// `showScreen`.
pub fn item_text_ids_by_activation_context() -> Vec<Option<Vec<i32>>> {
    vec![
        None,
        Some(SETTINGS_ITEM_TEXT_IDS.to_vec()),
        Some(PAUSE_MENU_ITEM_TEXT_IDS.to_vec()),
        None,
    ]
}

pub fn item_destination_contexts_by_activation_context() -> Vec<Option<Vec<i8>>> {
    vec![
        None,
        Some(SETTINGS_ITEM_DESTINATION_CONTEXTS.to_vec()),
        Some(PAUSE_MENU_ITEM_DESTINATION_CONTEXTS.to_vec()),
        None,
    ]
}

/// The three screen-reference statics assigned by `ListMenuScreen.initialize`.
/// They are null after class initialization and shared by ListMenuScreen plus
/// both subclasses; constructing per-instance copies would change early
/// activation from `NullPointerException` into a valid route.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListMenuStatics {
    pub settings_item_destination_screens: Option<Vec<ScreenRef>>,
    pub pause_menu_item_destination_screens: Option<Vec<ScreenRef>>,
    pub item_destination_screens_by_activation_context: Option<Vec<Option<Vec<ScreenRef>>>>,
}

/// `Object.notifyAll()` from `ListMenuScreen.activate`.
///
/// The N70 lineage has no waiter on this monitor, so the native runtime has no
/// thread to wake. Keeping the boundary explicit preserves the original
/// operation in the call graph instead of silently deleting it during the
/// single-threaded adaptation.
fn notify_all_list_waiters() {}

/// The subclass-only fields of a list screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ListMenuExtra {
    /// A plain `ListMenuScreen`.
    None,
    /// `SettingsScreen.settingValues` -- sound and vibration, 0 off / 1 on, and
    /// **-1 suppresses the row's value glyph entirely**.
    Settings(Vec<i8>),
    /// `SaveSlotScreen.profileNames`, three slots of encoded glyph bytes.
    SaveSlot([Option<Vec<i8>>; 3]),
}

/// `ListMenuScreen` and its two subclasses, composed.
///
/// `FramedScreen.selected_context` is the sole persistent context. The list
/// body receives it at each call instead of mirroring it on the subclass.
#[derive(Debug, Clone, PartialEq)]
pub struct ListMenuScreenState {
    pub framed: FramedScreen,
    pub list: crate::screen_state::ListMenuScreen,
    pub extra: ListMenuExtra,
    /// Whether `prepareWrappedItemLayout` has run. The three wrapped-row arrays
    /// are null until the journal context allocates them together, and an empty
    /// `Vec` is not the same observation as a null array.
    pub wrapped_layout_prepared: bool,
    pub item_destination_screens: Option<Vec<ScreenRef>>,
    pub item_destination_contexts: Option<Vec<i8>>,
    pub cumulative_extra_height_through_item: Vec<i32>,
    pub wrapped_item_lines: Vec<Vec<WrappedLine>>,
    pub sum_of_cumulative_extra_heights: i32,
    pub total_wrapped_line_count: i32,
    /// `cursorAnimationTimer` -- one repeating timer per Java screen instance.
    ///
    /// This must not be lifted into the host: `ListMenuScreen`,
    /// `SettingsScreen` and `SaveSlotScreen` each construct and reset their own
    /// timer, and only the active instance polls it while rendering.
    cursor_animation_timer: IntervalTimer,
}

impl ListMenuScreenState {
    /// `ListMenuScreen()`, `SettingsScreen()` and `SaveSlotScreen()`.
    ///
    /// `visibleRowSpan` is derived here from an `itemCount` that is still zero,
    /// so the constructor always leaves it at zero; `activate` recomputes it.
    /// `SaveSlotScreen` additionally allocates a three-entry `itemTextIds`.
    pub fn new(kind: FramedKind, extra: ListMenuExtra) -> Self {
        Self {
            framed: FramedScreen {
                kind,
                prompt_text_ids_by_role_and_context: list_menu_prompt_table(),
                primary_destination_screens_by_context: None,
                primary_destination_contexts_by_context: None,
                secondary_destination_screens_by_context: None,
                secondary_destination_contexts_by_context: Some(vec![0, 1, 0, 2, 0]),
                title_text_id: 0,
                secondary_prompt_text_id: 0,
                primary_prompt_text_id: 0,
                selected_context: 0,
                frame_composite_id: 0,
            },
            list: crate::screen_state::ListMenuScreen {
                item_text_ids: if kind == FramedKind::SaveSlot {
                    vec![0; 3]
                } else {
                    Vec::new()
                },
                item_text_ids_null: kind != FramedKind::SaveSlot,
                ..Default::default()
            },
            extra,
            wrapped_layout_prepared: false,
            item_destination_screens: None,
            item_destination_contexts: None,
            cumulative_extra_height_through_item: Vec::new(),
            wrapped_item_lines: Vec::new(),
            sum_of_cumulative_extra_heights: 0,
            total_wrapped_line_count: 0,
            cursor_animation_timer: IntervalTimer::new(true, 100),
        }
    }

    /// Completes the observable arithmetic in `ListMenuScreen()` at the real
    /// Java construction site. Storage is created separately because
    /// `Runtime` also needs an inert placeholder before `initializeScreens`
    /// constructs the actual list object.
    pub fn finish_java_constructor(&mut self, statics: &FramedScreenStatics) -> JavaResult<()> {
        self.list.visible_row_span =
            idiv(statics.content_height, LIST_ROW_HEIGHT)?.min(self.list.item_count) as i8;
        Ok(())
    }

    /// `initialize()` -- the back-route table.
    pub fn initialize(&mut self, list_statics: &mut ListMenuStatics) {
        list_statics.settings_item_destination_screens =
            Some(vec![ScreenRef::MainMenu, ScreenRef::MainMenu]);
        list_statics.pause_menu_item_destination_screens = Some(vec![
            ScreenRef::MainMenu,
            ScreenRef::MainMenu,
            ScreenRef::MainMenu,
            ScreenRef::InventoryController,
            ScreenRef::InventoryController,
            ScreenRef::MainMenu,
            ScreenRef::ListMenu,
        ]);
        list_statics.item_destination_screens_by_activation_context = Some(vec![
            None,
            list_statics.settings_item_destination_screens.clone(),
            list_statics.pause_menu_item_destination_screens.clone(),
            None,
        ]);
        self.framed.secondary_destination_screens_by_context = Some(vec![
            ScreenRef::MainMenu,
            ScreenRef::MainMenu,
            ScreenRef::MainMenu,
            ScreenRef::ListMenu,
            ScreenRef::MainMenu,
        ]);
    }

    /// The complete `ListMenuScreen.activate(byte)` superclass body.
    ///
    /// `SaveSlotScreen` skips the whole per-context table lookup through an
    /// `instanceof`, which is the only reason context 4 works at all: the tables
    /// have four slots and the prompt table has five contexts.
    ///
    #[allow(clippy::too_many_arguments)]
    pub fn activate_base(
        &mut self,
        context: i8,
        statics: &FramedScreenStatics,
        layout: &mut UiLayoutState,
        font: &BitmapFontState,
        resources: &ResourceManagerState,
        list_statics: &ListMenuStatics,
        journal_count: i32,
        journal_text_ids: Option<&[i32]>,
        clock: &dyn stalker_platform::Clock,
    ) -> JavaResult<bool> {
        self.framed.activate(context)?;
        if context == crate::screen_state::list_menu_context::JOURNAL {
            // A plain assignment: a null journal table is only dereferenced by
            // `prepareWrappedItemLayout`, and only once the count is non-zero.
            self.list.item_count = journal_count;
            self.list.item_text_ids = journal_text_ids.unwrap_or(&[]).to_vec();
            self.list.item_text_ids_null = journal_text_ids.is_none();
            self.prepare_wrapped_item_layout(font, journal_count, journal_text_ids)?;
        } else if self.framed.kind != FramedKind::SaveSlot {
            let text_ids = item_text_ids_by_activation_context();
            let slot = context as usize;
            if slot >= text_ids.len() {
                return Err(JavaError::ArrayIndexOutOfBounds {
                    index: context as i32,
                    length: text_ids.len() as i32,
                });
            }
            // Four assignments in this order; the null slots 0 and 3 leave all
            // three tables null and then throw on `itemTextIds.length`.
            self.list.item_text_ids_null = text_ids[slot].is_none();
            self.list.item_text_ids = text_ids[slot].clone().unwrap_or_default();
            let destination_screens = list_statics
                .item_destination_screens_by_activation_context
                .as_ref()
                .ok_or(JavaError::NullPointer)?;
            if slot >= destination_screens.len() {
                return Err(JavaError::ArrayIndexOutOfBounds {
                    index: context as i32,
                    length: destination_screens.len() as i32,
                });
            }
            self.item_destination_screens = destination_screens[slot].clone();
            self.item_destination_contexts =
                item_destination_contexts_by_activation_context()[slot].clone();
            if self.list.item_text_ids_null {
                return Err(JavaError::NullPointer);
            }
            self.list.item_count = self.list.item_text_ids.len() as i32;
        }
        self.framed.frame_composite_id = crate::sprite_id::CONTENT_FRAME as i8;
        self.list.selected_item_index = 0;
        self.list.first_visible_item_index = 0;
        let journal_stride = if context == crate::screen_state::list_menu_context::JOURNAL {
            imul(bitmap_font::font_height(font, 0)?, 3)
        } else {
            0
        };
        self.list.visible_row_span = idiv(
            statics.content_height,
            iadd(LIST_ROW_HEIGHT, journal_stride),
        )?
        .min(self.list.item_count) as i8;
        self.list.scroll_offset_y = 0;
        self.list.redraw_mode = crate::screen_state::list_redraw_mode::FULL;
        // `cursorAnimationTimer.reset()` is synchronous and belongs to this
        // screen instance. The following monitor notification has no observer
        // on this lineage, but remains an explicit operation.
        self.cursor_animation_timer.reset(clock);
        notify_all_list_waiters();
        layout.list_text_x =
            resource_manager::composite_part_x(resources, crate::sprite_id::LIST_FRAME, 0)?;
        Ok(true)
    }

    /// `prepareWrappedItemLayout()`.
    ///
    /// Runs only for the journal. Every row is wrapped to a hard 80 pixels --
    /// not the content width -- and each row's *extra* height is the wrapped
    /// line count minus one, accumulated so a row's top can be found without
    /// re-wrapping.
    fn prepare_wrapped_item_layout(
        &mut self,
        font: &BitmapFontState,
        journal_count: i32,
        journal_text_ids: Option<&[i32]>,
    ) -> JavaResult<()> {
        self.sum_of_cumulative_extra_heights = 0;
        self.total_wrapped_line_count = 0;
        if journal_count < 0 {
            return Err(JavaError::NegativeArraySize(journal_count));
        }
        self.cumulative_extra_height_through_item = vec![0; journal_count as usize];
        self.list.extra_height_by_item = vec![0; journal_count as usize];
        self.wrapped_item_lines = vec![Vec::new(); journal_count as usize];
        self.wrapped_layout_prepared = true;
        let mut item_index = 0i8;
        while (item_index as i32) < journal_count {
            let index = item_index as i32;
            let slot = item_index as usize;
            let text_ids = journal_text_ids.ok_or(JavaError::NullPointer)?;
            let text_id = *text_ids.get(slot).ok_or(JavaError::ArrayIndexOutOfBounds {
                index,
                length: text_ids.len() as i32,
            })?;
            self.wrapped_item_lines[slot] = bitmap_font::wrap_text(font, text_id, 80, 0)?;
            let extra = imul(
                bitmap_font::font_height(font, 0)?,
                isub(self.wrapped_item_lines[slot].len() as i32, 1),
            );
            self.cumulative_extra_height_through_item[slot] = if item_index > 0 {
                iadd(self.cumulative_extra_height_through_item[slot - 1], extra)
            } else {
                extra
            };
            self.list.extra_height_by_item[slot] = extra;
            self.sum_of_cumulative_extra_heights = iadd(
                self.sum_of_cumulative_extra_heights,
                self.cumulative_extra_height_through_item[slot],
            );
            self.total_wrapped_line_count = iadd(
                self.total_wrapped_line_count,
                self.wrapped_item_lines[slot].len() as i32,
            );
            item_index = (item_index as i32 + 1) as i8;
        }
        Ok(())
    }

    /// `renderItemRow(int)` across all three subclasses.
    ///
    /// The base body greys out two pause-menu rows by switching to font 1 --
    /// which is a *different font*, not a colour, so "disabled" reads as a size
    /// change on the device.
    #[allow(clippy::too_many_arguments)]
    pub fn render_item_row(
        &self,
        font: &BitmapFontState,
        layout: &UiLayoutState,
        statics: &FramedScreenStatics,
        calls: &mut Vec<DrawCall>,
        item_index: i32,
        map_available: bool,
        available_map_location_count: i32,
    ) -> JavaResult<()> {
        if let ListMenuExtra::SaveSlot(names) = &self.extra {
            // `SaveSlotScreen.renderItemRow` replaces the body outright and
            // ignores `scrollOffsetY`, so a scrolled profile list draws its rows
            // at the unscrolled positions.
            let slot = item_index as usize;
            let glyphs = names
                .get(slot)
                .ok_or(JavaError::ArrayIndexOutOfBounds {
                    index: item_index,
                    length: names.len() as i32,
                })?
                .as_ref()
                .ok_or(JavaError::NullPointer)?;
            bitmap_font::draw_glyph_range(
                font,
                calls,
                0,
                glyphs,
                0,
                glyphs.len() as i32,
                iadd(layout.list_text_x, 2),
                iadd(
                    iadd(statics.content_y, imul(LIST_ROW_HEIGHT, item_index)),
                    3,
                ),
                0,
            )?;
            return Ok(());
        }

        self.render_base_item_row(
            font,
            layout,
            statics,
            calls,
            item_index,
            map_available,
            available_map_location_count,
        )?;

        if let ListMenuExtra::Settings(values) = &self.extra {
            // `SettingsScreen.renderItemRow` calls super first, then stamps the
            // on/off glyph at the content's right edge with anchor 2.
            let value =
                *values
                    .get(item_index as usize)
                    .ok_or(JavaError::ArrayIndexOutOfBounds {
                        index: item_index,
                        length: values.len() as i32,
                    })?;
            if value != -1 {
                bitmap_font::draw_text(
                    font,
                    calls,
                    1,
                    if value == 0 { 62 } else { 61 },
                    iadd(statics.content_x, statics.content_width),
                    iadd(
                        iadd(statics.content_y, imul(LIST_ROW_HEIGHT, item_index)),
                        3,
                    ),
                    2,
                )?;
            }
        }
        Ok(())
    }

    /// The non-virtual `ListMenuScreen.renderItemRow(int)` body. Keeping this
    /// separate makes `SettingsScreen`'s `super` call a real Rust call edge,
    /// while `SaveSlotScreen` still replaces the body outright.
    #[allow(clippy::too_many_arguments)]
    fn render_base_item_row(
        &self,
        font: &BitmapFontState,
        layout: &UiLayoutState,
        statics: &FramedScreenStatics,
        calls: &mut Vec<DrawCall>,
        item_index: i32,
        map_available: bool,
        available_map_location_count: i32,
    ) -> JavaResult<()> {
        if self.framed.selected_context == crate::screen_state::list_menu_context::JOURNAL {
            let text_id = *self.list.item_text_ids.get(item_index as usize).ok_or(
                JavaError::ArrayIndexOutOfBounds {
                    index: item_index,
                    length: self.list.item_text_ids.len() as i32,
                },
            )?;
            let prior_extra = if item_index > 0 {
                let index = isub(item_index, 1);
                *self
                    .cumulative_extra_height_through_item
                    .get(index as usize)
                    .ok_or(JavaError::ArrayIndexOutOfBounds {
                        index,
                        length: self.cumulative_extra_height_through_item.len() as i32,
                    })?
            } else {
                0
            };
            let wrapped = self.wrapped_item_lines.get(item_index as usize).ok_or(
                JavaError::ArrayIndexOutOfBounds {
                    index: item_index,
                    length: self.wrapped_item_lines.len() as i32,
                },
            )?;
            bitmap_font::draw_wrapped_text(
                font,
                calls,
                text_id,
                iadd(layout.list_text_x, 2),
                iadd(
                    iadd(
                        iadd(
                            iadd(statics.content_y, self.list.scroll_offset_y),
                            imul(LIST_ROW_HEIGHT, item_index),
                        ),
                        3,
                    ),
                    prior_extra,
                ),
                0,
                0,
                0,
                -1,
                wrapped,
            )?;
            return Ok(());
        }

        let mut style_index = 0i32;
        if self.framed.selected_context == crate::screen_state::list_menu_context::PAUSE_MENU
            && ((item_index == 5 && !map_available)
                || (item_index == 6 && available_map_location_count == 0))
        {
            style_index = 1;
        }
        let text_id = *self.list.item_text_ids.get(item_index as usize).ok_or(
            JavaError::ArrayIndexOutOfBounds {
                index: item_index,
                length: self.list.item_text_ids.len() as i32,
            },
        )?;
        bitmap_font::draw_text(
            font,
            calls,
            style_index,
            text_id,
            iadd(layout.list_text_x, 2),
            iadd(
                iadd(
                    iadd(statics.content_y, self.list.scroll_offset_y),
                    imul(LIST_ROW_HEIGHT, item_index),
                ),
                3,
            ),
            0,
        )?;
        Ok(())
    }

    /// `renderSelectionCursor()`.
    ///
    /// The seven cursor frames are consecutive sprite IDs 131-137 chosen by the
    /// screen instance's 100 ms timer. Frame six resets that same timer before
    /// the draw, exactly as the Java body does.
    ///
    /// The cursor is offset by **half sprite 131's width** regardless of which
    /// frame is drawn, so wider frames hang further right.
    #[allow(clippy::too_many_arguments)]
    pub fn render_selection_cursor(
        &mut self,
        layout: &UiLayoutState,
        resources: &ResourceManagerState,
        statics: &FramedScreenStatics,
        image_label: &dyn Fn(i8) -> String,
        calls: &mut Vec<DrawCall>,
        clock: &dyn stalker_platform::Clock,
    ) -> JavaResult<()> {
        if self.list.item_count == 0 {
            return Ok(());
        }
        let cursor_frame = self.cursor_animation_timer.poll(clock);
        let mut cursor_sprite_id = 0i32;
        match cursor_frame {
            cursor_frame::FRAME_0 => cursor_sprite_id = 131,
            cursor_frame::FRAME_1 => cursor_sprite_id = 132,
            cursor_frame::FRAME_2 => cursor_sprite_id = 133,
            cursor_frame::FRAME_3 => cursor_sprite_id = 134,
            cursor_frame::FRAME_4 => cursor_sprite_id = 135,
            cursor_frame::FRAME_5 => cursor_sprite_id = 136,
            cursor_frame::FRAME_LAST => {
                cursor_sprite_id = 137;
                self.cursor_animation_timer.reset(clock);
            }
            _ => {}
        }
        let cursor_y =
            if self.framed.selected_context == crate::screen_state::list_menu_context::JOURNAL {
                if self.list.selected_item_index > 0 {
                    let index = isub(self.list.selected_item_index, 1);
                    *self
                        .cumulative_extra_height_through_item
                        .get(index as usize)
                        .ok_or(JavaError::ArrayIndexOutOfBounds {
                            index,
                            length: self.cumulative_extra_height_through_item.len() as i32,
                        })?
                } else {
                    0
                }
            } else {
                0
            };
        resource_manager::draw_sprite(
            resources,
            calls,
            image_label,
            cursor_sprite_id,
            isub(
                isub(layout.list_text_x, 2),
                ishr(resource_manager::sprite_width(resources, 131)?, 1),
            ),
            iadd(
                iadd(
                    iadd(
                        iadd(statics.content_y, self.list.scroll_offset_y),
                        imul(self.list.selected_item_index, LIST_ROW_HEIGHT),
                    ),
                    3,
                ),
                cursor_y,
            ),
            17,
        )?;
        Ok(())
    }

    /// `render(Graphics)`.
    ///
    /// **`case FULL` has no `break`.** A full redraw draws the frame and every
    /// row, sets the mode to rows-only, and then *falls through* into the
    /// rows-only arm, which narrows the clip to the cursor gutter and draws the
    /// frame a second time in the same frame. Both `super.render` calls are
    /// real; removing either changes what reaches the device.
    ///
    /// `renderSelectionCursor` polls and resets this screen's own timer. The
    /// injected clock substitutes only `System.currentTimeMillis`; it does not
    /// move timer state into the host.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &mut self,
        font: &BitmapFontState,
        layout: &UiLayoutState,
        resources: &ResourceManagerState,
        statics: &mut FramedScreenStatics,
        image_label: &dyn Fn(i8) -> String,
        calls: &mut Vec<DrawCall>,
        world: &crate::world_state::World,
        game_state: &crate::game_state::GameState,
        clock: &dyn stalker_platform::Clock,
    ) -> JavaResult<()> {
        let mode = self.list.redraw_mode;
        if mode != crate::screen_state::list_redraw_mode::FULL
            && mode != crate::screen_state::list_redraw_mode::ROWS_ONLY
        {
            return Ok(());
        }
        if mode == crate::screen_state::list_redraw_mode::FULL {
            statics.set_full_canvas_clip();
            self.framed
                .render(font, layout, resources, statics, image_label, calls)?;
            if self.framed.selected_context == crate::screen_state::list_menu_context::SAVE_SLOTS {
                crate::hud::draw_soft_keys(
                    font,
                    resources,
                    calls,
                    image_label,
                    world,
                    game_state,
                    1,
                    0,
                    6,
                    false,
                )?;
            }
            calls.push("setColor 8421504".to_string());
            calls.push(format!(
                "setClip {} {} {} {}",
                statics.content_x, statics.content_y, statics.content_width, statics.content_height
            ));
            for item_index in 0..self.list.item_count {
                self.render_item_row(
                    font,
                    layout,
                    statics,
                    calls,
                    item_index,
                    game_state.fields.map_available,
                    game_state.fields.available_map_location_count as i32,
                )?;
            }
            self.list.redraw_mode = crate::screen_state::list_redraw_mode::ROWS_ONLY;
            // Falls through -- see above.
        }
        statics.frame_redraw_clip_x = statics.content_x;
        statics.frame_redraw_clip_y = statics.content_y;
        statics.frame_redraw_clip_width = isub(layout.list_text_x, statics.content_x);
        statics.frame_redraw_clip_height = statics.content_height;
        self.framed
            .render(font, layout, resources, statics, image_label, calls)?;
        self.render_selection_cursor(layout, resources, statics, image_label, calls, clock)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn initialized_confirmation_dialog() -> FramedScreen {
        let mut screen = confirmation_dialog();
        screen.initialize_confirmation_routes();
        screen
    }

    #[test]
    fn activate_reads_the_three_prompt_roles() {
        let mut screen = confirmation_dialog();
        assert_eq!(screen.activate(1), Ok(true));
        assert_eq!(screen.title_text_id, 21, "new game");
        assert_eq!(screen.secondary_prompt_text_id, 7, "cancel");
        assert_eq!(screen.primary_prompt_text_id, 2, "ok");
        assert_eq!(screen.selected_context, 1);
    }

    #[test]
    fn a_framed_screen_never_refuses_activation() {
        let mut screen = confirmation_dialog();
        for context in 0..screen.context_count() as i8 {
            assert_eq!(screen.activate(context), Ok(true));
        }
    }

    /// Context 3 -- "leave the application" -- routes its primary key to
    /// context **10**, which is outside the dialog's own six contexts. That is
    /// a route into the main menu's context space, not a table overrun.
    #[test]
    fn the_exit_route_targets_a_foreign_context() {
        let screen = initialized_confirmation_dialog();
        assert_eq!(screen.primary_route(3), Ok((ScreenRef::MainMenu, 10)));
        assert_eq!(screen.secondary_route(3), Ok((ScreenRef::MainMenu, 1)));
    }

    #[test]
    fn confirming_a_new_game_routes_through_loading() {
        let screen = initialized_confirmation_dialog();
        assert_eq!(screen.primary_route(1), Ok((ScreenRef::Loading, 1)));
        // Cancelling returns to the menu.
        assert_eq!(screen.secondary_route(1), Ok((ScreenRef::MainMenu, 1)));
    }

    #[test]
    fn rewriting_a_save_routes_back_to_the_list_menu() {
        let screen = initialized_confirmation_dialog();
        assert_eq!(screen.primary_route(5), Ok((ScreenRef::Loading, 2)));
        assert_eq!(screen.secondary_route(5), Ok((ScreenRef::ListMenu, 2)));
    }

    /// Both main-menu slots resolve to the same object, so a dump keyed on
    /// identity cannot distinguish them.
    #[test]
    fn the_information_screen_has_no_primary_route() {
        let mut screen = information_screen();
        screen.initialize_information_routes();
        assert_eq!(screen.primary_route(1), Err(JavaError::NullPointer));
        assert_eq!(screen.context_count(), 4);
    }

    #[test]
    fn constructors_do_not_install_routes_that_initialize_builds() {
        let mut confirmation = confirmation_dialog();
        assert!(confirmation
            .primary_destination_screens_by_context
            .is_none());
        assert!(confirmation
            .secondary_destination_screens_by_context
            .is_none());
        confirmation.initialize_confirmation_routes();
        assert!(confirmation
            .primary_destination_screens_by_context
            .is_some());
        assert!(confirmation
            .secondary_destination_screens_by_context
            .is_some());

        let mut information = information_screen();
        assert!(information
            .secondary_destination_screens_by_context
            .is_none());
        information.initialize_information_routes();
        assert!(information
            .secondary_destination_screens_by_context
            .is_some());
    }

    #[test]
    fn every_prompt_table_has_four_roles() {
        for screen in [confirmation_dialog(), information_screen()] {
            assert_eq!(screen.prompt_text_ids_by_role_and_context.len(), 4);
            let width = screen.context_count();
            for row in &screen.prompt_text_ids_by_role_and_context {
                assert_eq!(row.len(), width, "every role covers every context");
            }
        }
    }
}
