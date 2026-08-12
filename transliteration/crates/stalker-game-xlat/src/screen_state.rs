//! `PlayerNameScreen` and shared list-navigation state, transliterated.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! `SettingsScreen` and `SaveSlotScreen` are not represented here: their live
//! state is owned once by `application::Runtime` and `screens::ListMenuScreenState`.

use stalker_jvm::math::{iadd, idiv, imul, irem, ishr, isub};
use stalker_jvm::{java_array_get, java_array_mut, JavaError, JavaResult};

/// `PlayerNameLimits`.
pub const MAX_NAME_LENGTH: i32 = 8;
pub const GLYPH_GRID_COLUMNS: i32 = 5;

/// `Application.playerCount`'s ceiling -- three profiles on N70.
pub const MAX_PROFILES: i8 = 3;

/// **Two distinct code spaces**, and mixing them silently misroutes input.
///
/// `PlayerNameScreen.keyPressed` switches on raw device `KeyCode`s, which are
/// negative for the navigation cluster. List screens switch on normalised
/// `ScreenAction`s, which are MIDP `Canvas` game actions plus two soft keys.
/// The value `3` means `DIGIT_5` in one space and `SOFT_RIGHT` in the other.
pub use crate::input_codes::{key_code, screen_action};

/// Where `keyPressed` routed to, so a test can observe the transition without
/// an `Application`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Route {
    #[default]
    None,
    MainMenuWithMusic,
    LoadingSaveProfilesToGameplay,
}

/// `PlayerNameScreen`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerNameScreen {
    pub name_buffer: [i8; MAX_NAME_LENGTH as usize],
    pub name_length: i32,
    pub selected_glyph_index: i8,
}

impl Default for PlayerNameScreen {
    fn default() -> Self {
        Self {
            name_buffer: [0; MAX_NAME_LENGTH as usize],
            name_length: 0,
            selected_glyph_index: 0,
        }
    }
}

/// Stack-only result of one `PlayerNameScreen.keyPressed` invocation.
///
/// Java performs these Application calls directly. Rust returns the decision
/// across the ownership seam and consumes it immediately; it is deliberately
/// not retained as a second screen-state field.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KeyOutcome {
    pub route: Route,
    pub request_repaint: bool,
}

impl PlayerNameScreen {
    /// `keyPressed(int)`.
    ///
    /// The cursor is **linear over a grid**: left and right step by one, so
    /// moving right off the end of a row wraps to the start of the next rather
    /// than stopping at the edge.
    ///
    /// The per-arm guards are kept inside their arms rather than lifted into
    /// match guards: the original is a `switch` with `if`s in its cases, and a
    /// match guard would fall through to the next arm instead of doing nothing.
    #[allow(clippy::collapsible_if, clippy::collapsible_match)]
    pub fn key_pressed(
        &mut self,
        action: i32,
        font: &crate::bitmap_font::BitmapFontState,
    ) -> JavaResult<KeyOutcome> {
        let mut route = Route::None;
        match action {
            key_code::SOFT_RIGHT => {
                route = Route::LoadingSaveProfilesToGameplay;
            }
            key_code::SOFT_LEFT => {
                // An empty name leaves the screen; otherwise backspace.
                if self.name_length <= 0 {
                    route = Route::MainMenuWithMusic;
                } else {
                    self.name_length = 0.max(isub(self.name_length, 1));
                }
            }
            key_code::NAV_FIRE | key_code::DIGIT_5 => {
                if self.name_length >= MAX_NAME_LENGTH {
                    // The return is inside this case in Java, before the
                    // common requestRepaint at the method tail and before any
                    // BitmapFont table access.
                    return Ok(KeyOutcome {
                        route: Route::None,
                        request_repaint: false,
                    });
                }
                // Retail bytecode reads the offset table first, stores the
                // base, and only then resolves the glyph table.
                let alphabet_text_id = i32::from(crate::text_id::ABCDEFGHIJKLMNOPQRSTUVWXYZ_60);
                let offsets = font.text_offsets.as_ref().ok_or(JavaError::NullPointer)?;
                let base = i32::from(java_array_get(offsets, alphabet_text_id)?);
                let glyphs = font.text_glyphs.as_ref().ok_or(JavaError::NullPointer)?;
                let glyph =
                    java_array_get(glyphs, iadd(base, i32::from(self.selected_glyph_index)))?;
                let index = self.name_length;
                // Java publishes the increment before the final `bastore`, so
                // a negative/corrupt index leaves the increment visible when
                // the array store throws.
                self.name_length = iadd(index, 1);
                *java_array_mut(&mut self.name_buffer, index)? = glyph;
            }
            key_code::NAV_RIGHT => {
                if i32::from(self.selected_glyph_index)
                    < isub(
                        crate::bitmap_font::text_length(
                            font,
                            i32::from(crate::text_id::ABCDEFGHIJKLMNOPQRSTUVWXYZ_60),
                        )?,
                        1,
                    )
                {
                    self.selected_glyph_index = iadd(i32::from(self.selected_glyph_index), 1) as i8;
                }
            }
            key_code::NAV_LEFT => {
                if self.selected_glyph_index > 0 {
                    self.selected_glyph_index = isub(i32::from(self.selected_glyph_index), 1) as i8;
                }
            }
            key_code::NAV_DOWN => {
                // Two steps: move down a row, then pull back if that overshot
                // the last glyph. The guard uses integer row division, so the
                // final partial row is reachable only through the second step.
                if idiv(i32::from(self.selected_glyph_index), GLYPH_GRID_COLUMNS)?
                    < idiv(
                        crate::bitmap_font::text_length(
                            font,
                            i32::from(crate::text_id::ABCDEFGHIJKLMNOPQRSTUVWXYZ_60),
                        )?,
                        GLYPH_GRID_COLUMNS,
                    )?
                {
                    self.selected_glyph_index =
                        iadd(i32::from(self.selected_glyph_index), GLYPH_GRID_COLUMNS) as i8;
                }
                if i32::from(self.selected_glyph_index)
                    >= crate::bitmap_font::text_length(
                        font,
                        i32::from(crate::text_id::ABCDEFGHIJKLMNOPQRSTUVWXYZ_60),
                    )?
                {
                    self.selected_glyph_index =
                        isub(i32::from(self.selected_glyph_index), GLYPH_GRID_COLUMNS) as i8;
                }
            }
            key_code::NAV_UP => {
                if idiv(i32::from(self.selected_glyph_index), GLYPH_GRID_COLUMNS)? > 0 {
                    self.selected_glyph_index =
                        isub(i32::from(self.selected_glyph_index), GLYPH_GRID_COLUMNS) as i8;
                }
            }
            _ => {}
        }
        Ok(KeyOutcome {
            route,
            request_repaint: true,
        })
    }
}

/// `PlayerNameScreen.render`'s glyph grid geometry, extracted so the layout can
/// be compared without a framebuffer.
pub fn glyph_cell_origin(
    index: i32,
    content_x: i32,
    content_y: i32,
    content_width: i32,
    row_stride: i32,
) -> (i32, i32) {
    (
        iadd(
            iadd(
                content_x,
                imul(
                    irem(index, GLYPH_GRID_COLUMNS).expect("nonzero columns"),
                    idiv(content_width, GLYPH_GRID_COLUMNS).expect("nonzero columns"),
                ),
            ),
            3,
        ),
        iadd(
            iadd(
                content_y,
                imul(
                    idiv(index, GLYPH_GRID_COLUMNS).expect("nonzero columns"),
                    row_stride,
                ),
            ),
            3,
        ),
    )
}

/// The name-entry field's centred origin.
pub fn name_field_origin(content_x: i32, content_width: i32) -> i32 {
    iadd(content_x, ishr(content_width, 1))
}

/// `PlayerNameScreen.glyphRowStride` -- `UiLayout.uiLineHeight + 4`.
///
/// Retail stores the class-initializer result in a second static. N70 never
/// writes `uiLineHeight` after that initializer, so Rust derives the immutable
/// value from its sole owner at the read instead of retaining a mirror.
pub fn glyph_row_stride() -> i32 {
    iadd(crate::ui_layout::UI_LINE_HEIGHT, 4)
}

/// `PlayerNameScreen.render(Graphics)`.
///
/// **The typed name is drawn and then painted over.** `super.render` clears the
/// dialog panel, this body draws the name at `contentY`, and then it clears the
/// *same panel again* before laying out the alphabet grid. The panel starts at
/// `logicalHeight / 4 - 5` = 47 and the name sits at `contentY` = 45, so all but
/// the first two rows of the name are erased by the second `fillRect`. The order
/// is exactly the original's; do not hoist the name draw past the clear.
#[allow(clippy::too_many_arguments)]
pub fn render_player_name(
    screen: &PlayerNameScreen,
    framed: &crate::screens::FramedScreen,
    font: &crate::bitmap_font::BitmapFontState,
    layout: &crate::ui_layout::UiLayoutState,
    resources: &crate::resource_manager::ResourceManagerState,
    statics: &mut crate::screens::FramedScreenStatics,
    image_label: &dyn Fn(i8) -> String,
    calls: &mut Vec<crate::bitmap_font::DrawCall>,
) -> JavaResult<()> {
    use crate::bitmap_font;
    use crate::main_menu::{LOGICAL_HEIGHT, LOGICAL_WIDTH};
    use stalker_jvm::math::imul;

    framed.render_confirmation_dialog(font, layout, resources, statics, image_label, calls)?;
    bitmap_font::draw_glyph_range(
        font,
        calls,
        0,
        &screen.name_buffer,
        0,
        screen.name_length,
        name_field_origin(statics.content_x, statics.content_width),
        statics.content_y,
        9,
    )?;
    let (panel_x, panel_y, panel_width, panel_height) =
        glyph_panel_rect(LOGICAL_WIDTH, LOGICAL_HEIGHT);
    calls.push("setColor 0".to_string());
    calls.push(format!(
        "fillRect {panel_x} {panel_y} {panel_width} {panel_height}"
    ));

    let alphabet_text_id = i32::from(crate::text_id::ABCDEFGHIJKLMNOPQRSTUVWXYZ_60);
    let offsets = font.text_offsets.as_ref().ok_or(JavaError::NullPointer)?;
    let base = i32::from(java_array_get(offsets, alphabet_text_id)?);
    let stride = glyph_row_stride();
    let mut index = 0;
    while index < bitmap_font::text_length(font, alphabet_text_id)? {
        let (cell_x, cell_y) = glyph_cell_origin(
            index,
            statics.content_x,
            statics.content_y,
            statics.content_width,
            stride,
        );
        // Java evaluates the `BitmapFont.textGlyphs` argument on every call,
        // after the loop condition's text-offset reads.
        let glyphs = font.text_glyphs.as_ref().ok_or(JavaError::NullPointer)?;
        bitmap_font::draw_glyph_range(
            font,
            calls,
            0,
            glyphs,
            iadd(base, index),
            iadd(iadd(base, index), 1),
            cell_x,
            cell_y,
            0,
        )?;
        index = iadd(index, 1);
    }

    calls.push("setColor 8421504".to_string());
    // The selection box is placed without the `+ 3` the glyphs get, so it sits
    // three pixels up and left of the letter it marks.
    calls.push(format!(
        "drawRect {} {} {} {}",
        iadd(
            statics.content_x,
            imul(
                (screen.selected_glyph_index as i32) % GLYPH_GRID_COLUMNS,
                idiv(statics.content_width, GLYPH_GRID_COLUMNS).expect("constant divisor"),
            ),
        ),
        iadd(
            statics.content_y,
            imul(
                (screen.selected_glyph_index as i32) / GLYPH_GRID_COLUMNS,
                stride,
            ),
        ),
        iadd(layout.font1_glyph10_width, 6),
        iadd(layout.font1_height, 6),
    ));
    Ok(())
}

/// `render`'s black backing rect: a quarter inset on each side, pulled up five
/// pixels at the top and made five taller.
pub fn glyph_panel_rect(logical_width: i32, logical_height: i32) -> (i32, i32, i32, i32) {
    (
        idiv(logical_width, 4).expect("constant divisor"),
        isub(idiv(logical_height, 4).expect("constant divisor"), 5),
        idiv(imul(2, logical_width), 4).expect("constant divisor"),
        iadd(
            idiv(imul(2, logical_height), 4).expect("constant divisor"),
            5,
        ),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 26 letters in a five-column grid: rows of 5, 5, 5, 5, 5, 1.
    fn alphabet_font() -> crate::bitmap_font::BitmapFontState {
        let alphabet_text_id = crate::text_id::ABCDEFGHIJKLMNOPQRSTUVWXYZ_60 as usize;
        let mut offsets = vec![0; alphabet_text_id + 2];
        offsets[alphabet_text_id + 1] = 26;
        crate::bitmap_font::BitmapFontState {
            text_offsets: Some(offsets),
            text_glyphs: Some((0..26i8).collect()),
            ..Default::default()
        }
    }

    /// Right and left move by one, so the cursor wraps across rows rather than
    /// stopping at a row edge.
    #[test]
    fn the_glyph_cursor_is_linear_not_grid_bounded() {
        let mut screen = PlayerNameScreen::default();
        let font = alphabet_font();
        screen.selected_glyph_index = 4; // end of the first row
        screen.key_pressed(key_code::NAV_RIGHT, &font).unwrap();
        assert_eq!(screen.selected_glyph_index, 5, "wraps to the next row");

        screen.key_pressed(key_code::NAV_LEFT, &font).unwrap();
        assert_eq!(screen.selected_glyph_index, 4);

        // Both ends clamp.
        screen.selected_glyph_index = 0;
        screen.key_pressed(key_code::NAV_LEFT, &font).unwrap();
        assert_eq!(screen.selected_glyph_index, 0);
        screen.selected_glyph_index = 25;
        screen.key_pressed(key_code::NAV_RIGHT, &font).unwrap();
        assert_eq!(screen.selected_glyph_index, 25);
    }

    /// Down never leaves the alphabet, including from the partial last row.
    #[test]
    fn moving_down_never_overshoots_the_last_glyph() {
        let font = alphabet_font();
        for start in 0..26i8 {
            let mut screen = PlayerNameScreen {
                selected_glyph_index: start,
                ..Default::default()
            };
            screen.key_pressed(key_code::NAV_DOWN, &font).unwrap();
            assert!(
                screen.selected_glyph_index >= 0 && screen.selected_glyph_index < 26,
                "from {start} landed on {}",
                screen.selected_glyph_index
            );
        }
    }

    #[test]
    fn moving_up_stops_at_the_first_row() {
        let font = alphabet_font();
        for start in 0..5i8 {
            let mut screen = PlayerNameScreen {
                selected_glyph_index: start,
                ..Default::default()
            };
            screen.key_pressed(key_code::NAV_UP, &font).unwrap();
            assert_eq!(screen.selected_glyph_index, start, "already on row 0");
        }
        let mut screen = PlayerNameScreen {
            selected_glyph_index: 7,
            ..Default::default()
        };
        screen.key_pressed(key_code::NAV_UP, &font).unwrap();
        assert_eq!(screen.selected_glyph_index, 2);
    }

    /// The name caps at eight characters, and the extra key press is ignored
    /// rather than overwriting the last one.
    #[test]
    fn the_name_stops_at_eight_characters() {
        let font = alphabet_font();
        let mut screen = PlayerNameScreen {
            selected_glyph_index: 3,
            ..Default::default()
        };
        for _ in 0..12 {
            screen.key_pressed(key_code::NAV_FIRE, &font).unwrap();
        }
        assert_eq!(screen.name_length, MAX_NAME_LENGTH);
        assert_eq!(screen.name_buffer, [3; MAX_NAME_LENGTH as usize]);
    }

    /// The left soft key is backspace until the name is empty, then it leaves.
    #[test]
    fn the_left_key_backspaces_before_it_leaves() {
        let mut screen = PlayerNameScreen::default();
        let font = alphabet_font();
        screen.key_pressed(key_code::NAV_FIRE, &font).unwrap();
        screen.key_pressed(key_code::NAV_FIRE, &font).unwrap();
        assert_eq!(screen.name_length, 2);

        let outcome = screen.key_pressed(key_code::SOFT_LEFT, &font).unwrap();
        assert_eq!(screen.name_length, 1);
        assert_eq!(outcome.route, Route::None, "still editing");

        let outcome = screen.key_pressed(key_code::SOFT_LEFT, &font).unwrap();
        assert_eq!(screen.name_length, 0);
        assert_eq!(outcome.route, Route::None, "the last backspace stays");

        let outcome = screen.key_pressed(key_code::SOFT_LEFT, &font).unwrap();
        assert_eq!(outcome.route, Route::MainMenuWithMusic);
    }

    /// The original switch reaches these arms without touching BitmapFont.
    /// Keeping that dependency selective matters because GameCanvas swallows
    /// screen exceptions: an eager read silently loses otherwise valid keys.
    #[test]
    fn soft_keys_do_not_read_an_unloaded_alphabet() {
        let font = crate::bitmap_font::BitmapFontState::default();
        let mut backspace = PlayerNameScreen {
            name_length: 1,
            ..Default::default()
        };
        assert!(
            backspace
                .key_pressed(key_code::SOFT_LEFT, &font)
                .unwrap()
                .request_repaint
        );
        assert_eq!(backspace.name_length, 0);

        let mut accept = PlayerNameScreen::default();
        let outcome = accept.key_pressed(key_code::SOFT_RIGHT, &font).unwrap();
        assert!(outcome.request_repaint);
        assert_eq!(outcome.route, Route::LoadingSaveProfilesToGameplay);
    }

    /// A full-name FIRE returns before both the font read and repaint tail.
    #[test]
    fn full_name_fire_returns_before_reading_the_alphabet() {
        let font = crate::bitmap_font::BitmapFontState::default();
        let mut screen = PlayerNameScreen {
            name_length: MAX_NAME_LENGTH,
            ..Default::default()
        };
        assert!(
            !screen
                .key_pressed(key_code::NAV_FIRE, &font)
                .unwrap()
                .request_repaint
        );
        assert_eq!(screen.name_length, MAX_NAME_LENGTH);
    }

    /// The glyph grid's cell origins step by a fifth of the panel.
    #[test]
    fn the_glyph_grid_steps_by_a_fifth_of_the_panel() {
        let (x0, y0) = glyph_cell_origin(0, 10, 20, 100, 14);
        assert_eq!((x0, y0), (13, 23));
        let (x4, y4) = glyph_cell_origin(4, 10, 20, 100, 14);
        assert_eq!((x4, y4), (10 + 4 * 20 + 3, 23), "same row");
        let (x5, y5) = glyph_cell_origin(5, 10, 20, 100, 14);
        assert_eq!((x5, y5), (13, 20 + 14 + 3), "next row, first column");
    }

    #[test]
    fn the_glyph_panel_is_a_quarter_inset_pulled_up_five() {
        assert_eq!(glyph_panel_rect(176, 208), (44, 47, 88, 109));
        assert_eq!(name_field_origin(10, 100), 60);
    }
}

/// `ListMenuContext` values the navigation special-cases.
pub mod list_menu_context {
    pub const NONE: i8 = 0;
    pub const SETTINGS: i8 = 1;
    pub const PAUSE_MENU: i8 = 2;
    pub const JOURNAL: i8 = 3;
    pub const SAVE_SLOTS: i8 = 4;
}

/// `ListRedrawMode`.
pub mod list_redraw_mode {
    pub const FULL: i8 = 4;
    pub const ROWS_ONLY: i8 = 5;
}

/// `UiLayout` metrics the list navigation uses. `uiLineHeight` is 15 and
/// `listRowHeight` is `uiLineHeight + 6`.
pub use crate::ui_layout::{LIST_ROW_HEIGHT, UI_LINE_HEIGHT};

/// `ListMenuScreen`'s selection and scroll state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ListMenuScreen {
    pub selected_item_index: i32,
    pub first_visible_item_index: i8,
    pub scroll_offset_y: i32,
    pub visible_row_span: i8,
    pub item_count: i32,
    pub redraw_mode: i8,
    /// `itemTextIds` -- a **0 disables the row**, so activating it returns
    /// without routing anywhere.
    /// `ListMenuScreen.itemTextIds` is `int[]` (`[I`), including when it
    /// aliases `GameState.availableMapLocationTextIds`. Keeping the JVM width
    /// lets that Java reference be represented by one Rust owner.
    pub item_text_ids: Vec<i32>,
    /// Whether the Java `itemTextIds` reference itself is null. Rust's empty
    /// `Vec` represents a distinct non-null zero-length array, so the reference
    /// state belongs beside the payload instead of on the composed host.
    pub item_text_ids_null: bool,
    /// `extraHeightByItem`, only read in the journal context.
    pub extra_height_by_item: Vec<i32>,
}

impl ListMenuScreen {
    /// `keyPressed(int)` -- the up/down half.
    ///
    /// Both directions **wrap**: up from the first row jumps to the last, down
    /// from the last returns to the first. Two contexts then override the
    /// result:
    ///
    /// - `PAUSE_MENU` **skips row 2** in both directions, so that row is
    ///   unreachable by navigation.
    /// - `JOURNAL` clamps the selection to `availableMapLocationCount - 1`,
    ///   which with **zero** available locations yields **-1** -- an index the
    ///   renderer then uses unguarded.
    pub fn key_pressed(
        &mut self,
        action: i32,
        selected_context: i8,
        state: &crate::game_state::GameState,
        row_height: i32,
        font_height: i32,
    ) -> JavaResult<(Route, Option<i32>, bool, bool)> {
        let mut outcome = (Route::None, None, false, false);
        match action {
            screen_action::UP | key_code::DIGIT_2 => {
                if self.selected_item_index != 0 {
                    self.selected_item_index = isub(self.selected_item_index, 1);
                    let extra = if selected_context == list_menu_context::JOURNAL {
                        *self
                            .extra_height_by_item
                            .get(self.selected_item_index as usize)
                            .ok_or(JavaError::ArrayIndexOutOfBounds {
                                index: self.selected_item_index,
                                length: self.extra_height_by_item.len() as i32,
                            })?
                    } else {
                        0
                    };
                    if self.selected_item_index < self.first_visible_item_index as i32 {
                        self.first_visible_item_index =
                            self.first_visible_item_index.wrapping_sub(1);
                        self.scroll_offset_y = iadd(self.scroll_offset_y, iadd(row_height, extra));
                        self.redraw_mode = list_redraw_mode::FULL;
                    }
                    if selected_context == list_menu_context::PAUSE_MENU
                        && self.selected_item_index == 2
                    {
                        self.selected_item_index = isub(self.selected_item_index, 1);
                    }
                    if selected_context == list_menu_context::JOURNAL {
                        self.selected_item_index =
                            isub(state.fields.available_map_location_count as i32, 1)
                                .min(self.selected_item_index);
                    }
                } else {
                    self.selected_item_index = isub(self.item_count, 1);
                    if selected_context == list_menu_context::JOURNAL {
                        self.selected_item_index =
                            isub(state.fields.available_map_location_count as i32, 1)
                                .min(self.selected_item_index);
                    }
                    self.first_visible_item_index =
                        isub(self.selected_item_index, self.visible_row_span as i32).max(0) as i8;
                    let journal_stride = if selected_context == list_menu_context::JOURNAL {
                        imul(font_height, 3)
                    } else {
                        0
                    };
                    self.scroll_offset_y = imul(
                        isub(0, self.first_visible_item_index as i32),
                        iadd(row_height, journal_stride),
                    );
                    self.redraw_mode = list_redraw_mode::FULL;
                }
            }
            screen_action::DOWN | key_code::DIGIT_8 => {
                if self.selected_item_index != self.item_count - 1 {
                    // The journal reserves one row, so it scrolls a row early.
                    let reserved = if selected_context == list_menu_context::JOURNAL {
                        1
                    } else {
                        0
                    };
                    if self.selected_item_index
                        == isub(
                            iadd(
                                self.first_visible_item_index as i32,
                                self.visible_row_span as i32,
                            ),
                            reserved,
                        )
                    {
                        self.first_visible_item_index =
                            self.first_visible_item_index.wrapping_add(1);
                        let extra = if selected_context == list_menu_context::JOURNAL {
                            let index = isub(self.first_visible_item_index as i32, 1);
                            *self.extra_height_by_item.get(index as usize).ok_or(
                                JavaError::ArrayIndexOutOfBounds {
                                    index,
                                    length: self.extra_height_by_item.len() as i32,
                                },
                            )?
                        } else {
                            0
                        };
                        self.scroll_offset_y = isub(self.scroll_offset_y, iadd(row_height, extra));
                        self.redraw_mode = list_redraw_mode::FULL;
                    }
                    self.selected_item_index = iadd(self.selected_item_index, 1);
                    if selected_context == list_menu_context::PAUSE_MENU
                        && self.selected_item_index == 2
                    {
                        self.selected_item_index = iadd(self.selected_item_index, 1);
                    }
                    if selected_context == list_menu_context::JOURNAL {
                        self.selected_item_index =
                            isub(state.fields.available_map_location_count as i32, 1)
                                .min(self.selected_item_index);
                    }
                } else {
                    self.selected_item_index = 0;
                    self.first_visible_item_index = 0;
                    self.scroll_offset_y = 0;
                    self.redraw_mode = list_redraw_mode::FULL;
                }
            }
            screen_action::SOFT_RIGHT | screen_action::FIRE | key_code::DIGIT_5 => {
                outcome = self.activate_selected_item(selected_context, state)?;
            }
            screen_action::SOFT_LEFT => {
                // The journal has no back route; it is left another way.
                if selected_context == list_menu_context::JOURNAL {
                    return Ok(outcome);
                }
                // synchronized (this) {}
                outcome.0 = Route::MainMenuWithMusic;
            }
            _ => {}
        }
        Ok(outcome)
    }

    /// The activation half of `keyPressed`.
    ///
    /// A text id of **0 disables the row**: the method returns before doing
    /// anything, so a blank menu entry is inert rather than hidden.
    fn activate_selected_item(
        &mut self,
        selected_context: i8,
        state: &crate::game_state::GameState,
    ) -> JavaResult<(Route, Option<i32>, bool, bool)> {
        if self.item_text_ids_null {
            return Err(JavaError::NullPointer);
        }
        let text_id = *self
            .item_text_ids
            .get(self.selected_item_index as usize)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: self.selected_item_index,
                length: self.item_text_ids.len() as i32,
            })?;
        if text_id == 0 {
            return Ok((Route::None, None, false, false));
        }
        // synchronized (this) {}
        if selected_context == list_menu_context::JOURNAL {
            return Ok((Route::MainMenuWithMusic, None, false, false));
        }
        // Leaving the pause menu by row 1 tears the world down first.
        let world_unload_requested =
            selected_context == list_menu_context::PAUSE_MENU && self.selected_item_index == 1;
        let (activated_item, simulation_resumed) = match self.selected_item_index {
            screen_action::NONE => (Some(screen_action::NONE), true),
            screen_action::RIGHT => {
                // Silently inert when the map has not been found yet.
                if state.fields.map_available {
                    (Some(screen_action::RIGHT), false)
                } else {
                    (None, false)
                }
            }
            screen_action::DOWN => {
                if state.fields.available_map_location_count != 0 {
                    (Some(screen_action::DOWN), false)
                } else {
                    (None, false)
                }
            }
            other => (Some(other), false),
        };
        Ok((
            Route::None,
            activated_item,
            world_unload_requested,
            simulation_resumed,
        ))
    }
}

#[cfg(test)]
mod list_menu_tests {
    use super::*;

    fn menu(context: i8, items: i32) -> ListMenuScreen {
        let _ = context;
        ListMenuScreen {
            item_count: items,
            visible_row_span: items.min(5) as i8,
            item_text_ids: vec![1; items as usize],
            extra_height_by_item: vec![0; items as usize],
            ..Default::default()
        }
    }

    /// Both directions wrap around the ends.
    #[test]
    fn the_selection_wraps_at_both_ends() {
        let world = crate::game_state::GameState::default();
        let mut list = menu(0, 4);
        list.key_pressed(screen_action::UP, 0, &world, LIST_ROW_HEIGHT, 9)
            .unwrap();
        assert_eq!(list.selected_item_index, 3, "up from the first wraps");

        list.key_pressed(screen_action::DOWN, 0, &world, LIST_ROW_HEIGHT, 9)
            .unwrap();
        assert_eq!(list.selected_item_index, 0, "down from the last wraps");
    }

    /// The pause menu's row 2 is skipped in both directions, so navigation
    /// can never land on it.
    #[test]
    fn the_pause_menu_skips_its_third_row() {
        let world = crate::game_state::GameState::default();
        let mut list = menu(list_menu_context::PAUSE_MENU, 5);

        let mut seen = Vec::new();
        for _ in 0..8 {
            list.key_pressed(
                screen_action::DOWN,
                list_menu_context::PAUSE_MENU,
                &world,
                LIST_ROW_HEIGHT,
                9,
            )
            .unwrap();
            seen.push(list.selected_item_index);
        }
        assert!(!seen.contains(&2), "row 2 unreachable going down: {seen:?}");

        let mut seen = Vec::new();
        for _ in 0..8 {
            list.key_pressed(
                screen_action::UP,
                list_menu_context::PAUSE_MENU,
                &world,
                LIST_ROW_HEIGHT,
                9,
            )
            .unwrap();
            seen.push(list.selected_item_index);
        }
        assert!(!seen.contains(&2), "row 2 unreachable going up: {seen:?}");
    }

    /// With no map locations discovered the journal clamps the selection to
    /// **-1**, which is not a valid row.
    #[test]
    fn an_empty_journal_clamps_the_selection_below_zero() {
        let empty = crate::game_state::GameState::default();
        let mut list = menu(list_menu_context::JOURNAL, 4);
        list.selected_item_index = 2;
        list.key_pressed(screen_action::UP, list_menu_context::JOURNAL, &empty, 14, 9)
            .unwrap();
        assert_eq!(list.selected_item_index, -1, "min(0 - 1, 1)");

        // With locations available it clamps to the last valid one instead.
        let mut three = crate::game_state::GameState::default();
        three.fields.available_map_location_count = 3;
        let mut list = menu(list_menu_context::JOURNAL, 10);
        list.selected_item_index = 8;
        list.key_pressed(
            screen_action::DOWN,
            list_menu_context::JOURNAL,
            &three,
            14,
            9,
        )
        .unwrap();
        assert_eq!(list.selected_item_index, 2);
    }

    /// A row whose text id is 0 is inert: activating it does nothing at all.
    #[test]
    fn a_blank_row_is_inert_rather_than_hidden() {
        let mut world = crate::game_state::GameState::default();
        world.fields.map_available = true;
        world.fields.available_map_location_count = 4;
        let mut list = menu(0, 4);
        list.item_text_ids[2] = 0;
        list.selected_item_index = 2;
        let outcome = list
            .key_pressed(screen_action::FIRE, 0, &world, LIST_ROW_HEIGHT, 9)
            .unwrap();
        assert_eq!(outcome.1, None);
        assert_eq!(outcome.0, Route::None);

        // A normal row activates.
        list.selected_item_index = 3;
        let outcome = list
            .key_pressed(screen_action::FIRE, 0, &world, LIST_ROW_HEIGHT, 9)
            .unwrap();
        assert_eq!(outcome.1, Some(3));
    }

    /// The map and journal rows are silently inert until they are unlocked.
    #[test]
    fn the_map_and_journal_rows_need_their_unlocks() {
        let locked = crate::game_state::GameState::default();
        let mut list = menu(0, 8);

        list.selected_item_index = screen_action::RIGHT;
        let outcome = list
            .key_pressed(screen_action::FIRE, 0, &locked, 14, 9)
            .unwrap();
        assert_eq!(outcome.1, None, "no map yet");

        list.selected_item_index = screen_action::DOWN;
        let outcome = list
            .key_pressed(screen_action::FIRE, 0, &locked, 14, 9)
            .unwrap();
        assert_eq!(outcome.1, None, "nothing discovered yet");

        let mut unlocked = crate::game_state::GameState::default();
        unlocked.fields.map_available = true;
        unlocked.fields.available_map_location_count = 2;
        list.selected_item_index = screen_action::RIGHT;
        let outcome = list
            .key_pressed(screen_action::FIRE, 0, &unlocked, 14, 9)
            .unwrap();
        assert_eq!(outcome.1, Some(screen_action::RIGHT));

        list.selected_item_index = screen_action::DOWN;
        let outcome = list
            .key_pressed(screen_action::FIRE, 0, &unlocked, 14, 9)
            .unwrap();
        assert_eq!(outcome.1, Some(screen_action::DOWN));
    }

    /// Resuming clears the pause, and leaving by row 1 tears the world down.
    #[test]
    fn the_pause_menu_rows_have_distinct_side_effects() {
        let world = crate::game_state::GameState::default();
        let mut list = menu(list_menu_context::PAUSE_MENU, 5);

        list.selected_item_index = 0;
        let outcome = list
            .key_pressed(
                screen_action::FIRE,
                list_menu_context::PAUSE_MENU,
                &world,
                LIST_ROW_HEIGHT,
                9,
            )
            .unwrap();
        assert!(outcome.3);
        assert!(!outcome.2);

        let mut leave = menu(list_menu_context::PAUSE_MENU, 5);
        leave.selected_item_index = 1;
        let outcome = leave
            .key_pressed(
                screen_action::FIRE,
                list_menu_context::PAUSE_MENU,
                &world,
                LIST_ROW_HEIGHT,
                9,
            )
            .unwrap();
        assert!(outcome.2, "row 1 unloads the world");
    }

    /// The journal ignores the left soft key; every other context leaves.
    #[test]
    fn only_the_journal_ignores_the_back_key() {
        let world = crate::game_state::GameState::default();
        let mut journal = menu(list_menu_context::JOURNAL, 4);
        let outcome = journal
            .key_pressed(
                screen_action::SOFT_LEFT,
                list_menu_context::JOURNAL,
                &world,
                LIST_ROW_HEIGHT,
                9,
            )
            .unwrap();
        assert_eq!(outcome.0, Route::None);

        let mut other = menu(0, 4);
        let outcome = other
            .key_pressed(screen_action::SOFT_LEFT, 0, &world, LIST_ROW_HEIGHT, 9)
            .unwrap();
        assert_eq!(outcome.0, Route::MainMenuWithMusic);
    }

    /// Scrolling past the visible span moves the window and forces a redraw.
    #[test]
    fn passing_the_visible_span_scrolls_the_window() {
        let world = crate::game_state::GameState::default();
        let mut list = ListMenuScreen {
            item_count: 10,
            visible_row_span: 3,
            item_text_ids: vec![1; 10],
            extra_height_by_item: vec![0; 10],
            ..Default::default()
        };
        // The scroll check compares the selection *before* it advances, so
        // the window only moves once the selection has already reached the
        // last visible row -- the fourth press here, not the third.
        for _ in 0..3 {
            list.key_pressed(screen_action::DOWN, 0, &world, LIST_ROW_HEIGHT, 9)
                .unwrap();
        }
        assert_eq!(list.selected_item_index, 3);
        assert_eq!(list.first_visible_item_index, 0, "still not scrolled");
        assert_eq!(list.scroll_offset_y, 0);

        list.key_pressed(screen_action::DOWN, 0, &world, LIST_ROW_HEIGHT, 9)
            .unwrap();
        assert_eq!(list.selected_item_index, 4);
        assert_eq!(list.first_visible_item_index, 1, "now the window moves");
        assert_eq!(list.scroll_offset_y, -LIST_ROW_HEIGHT);
        assert_eq!(list.redraw_mode, list_redraw_mode::FULL);
    }

    /// The digit keys are aliases for the navigation cluster.
    #[test]
    fn the_digit_keys_navigate_too() {
        let world = crate::game_state::GameState::default();
        let mut digits = menu(0, 4);
        digits
            .key_pressed(key_code::DIGIT_8, 0, &world, LIST_ROW_HEIGHT, 9)
            .unwrap();
        let mut arrows = menu(0, 4);
        arrows
            .key_pressed(screen_action::DOWN, 0, &world, LIST_ROW_HEIGHT, 9)
            .unwrap();
        assert_eq!(digits.selected_item_index, arrows.selected_item_index);
    }
}
