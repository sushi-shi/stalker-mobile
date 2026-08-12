//! `ScrollableTextScreen`, transliterated.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! The class is **byte-identical across all four lineages**, which makes it the
//! one screen with no device policy at all. It is also passive: `keyPressed` is
//! empty and `activate` returns `true` unconditionally, so everything it does
//! lives in the wrap-and-measure helpers below.

use stalker_jvm::math::{iadd, imul, isub};
use stalker_jvm::{java_array_get, java_array_ref, JavaResult};

use crate::bitmap_font::{self, BitmapFontState, DrawCall};

/// The screen's header and content geometry plus its scroll state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScrollableTextScreen {
    pub header_left_x: i32,
    pub header_right_x: i32,
    pub header_top_y: i32,
    pub content_left_x: i32,
    pub content_top_y: i32,
    pub content_width: i32,
    pub content_height: i32,
    pub content_bottom_y: i32,
    pub text_y_offset: i32,
    pub wrapped_line_count_scratch: i32,
    pub body_text_height: i32,
    pub line_height: i32,
    pub header_text_id: i32,
    pub body_text_id: i32,
    /// `attributeValues` -- **-1 skips a row entirely**.
    pub attribute_values: Option<Vec<i8>>,
    pub attribute_labels: Vec<Vec<i8>>,
    pub attribute_suffixes: Vec<Vec<i8>>,
}

/// The three retained `ScrollableTextScreen` class statics.
///
/// They deliberately do not live on [`ScrollableTextScreen`]: Java has one
/// class-wide scroll clock even if another instance is constructed. Runtime
/// owns exactly one value and threads it through every static read/write. The
/// fourth Java static, `wrappedLinesScratch`, has no identity observer and is
/// overwritten before both of its reads, so `render_localized_text` keeps that
/// one replacement value local; its declaration adaptation is explicitly
/// crosswalked rather than hidden as a missing global.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ScrollableTextGlobals {
    pub scroll_offset_pixels: i32,
    pub scroll_cycle_started_at_millis: i32,
    pub last_auto_scroll_elapsed_millis: i32,
}

impl ScrollableTextGlobals {
    /// `resetAutoScroll()`.
    pub fn reset_auto_scroll(&mut self, clock: &dyn stalker_platform::Clock) {
        self.reset_auto_scroll_at(clock.current_time_millis() as i32);
    }

    /// The three writes in `resetAutoScroll()`, after its one wall-clock read.
    pub fn reset_auto_scroll_at(&mut self, now_millis: i32) {
        self.scroll_offset_pixels = 0;
        self.scroll_cycle_started_at_millis = now_millis;
        self.last_auto_scroll_elapsed_millis = 0;
    }
}

impl ScrollableTextScreen {
    /// `initialize()`.
    ///
    /// Clears the three content selectors and **nothing else**: the header and
    /// content bounds survive, which is why every owner sets them again right
    /// after calling this.
    pub fn initialize(&mut self) {
        self.header_text_id = -1;
        self.attribute_values = None;
        self.body_text_id = -1;
    }

    /// `activate(byte)` -- unconditionally true; the screen never refuses.
    pub fn activate(&mut self, _context: i8) -> bool {
        true
    }

    /// `keyPressed(int)` -- **empty**. The screen ignores every key; its owner
    /// drives scrolling.
    pub fn key_pressed(&mut self, _action: i32) {}

    /// `setHeaderBounds(int, int, int)`.
    pub fn set_header_bounds(&mut self, left_x: i32, right_x: i32, top_y: i32) {
        self.header_left_x = left_x;
        self.header_right_x = right_x;
        self.header_top_y = top_y;
    }

    /// `setContentBounds(int, int, int, int)`.
    ///
    /// `contentBottomY` is derived as `height + topY`, so the four setters keep
    /// five fields consistent.
    pub fn set_content_bounds(&mut self, left_x: i32, top_y: i32, width: i32, height: i32) {
        self.content_left_x = left_x;
        self.content_top_y = top_y;
        self.content_width = width;
        self.content_height = height;
        self.content_bottom_y = iadd(height, top_y);
    }

    /// `renderWrappedBytes(int, byte[], int, boolean)`.
    ///
    /// Greedy fill, then back up to the last break glyph. Returns
    /// `[totalHeight, lastLineWidth]`, where the second entry is only written
    /// on the final line.
    ///
    /// `measureOnly` does **not** suppress drawing -- it moves the anchor: the
    /// text is drawn at the left edge with anchor 0 instead of the right edge
    /// with anchor 10. Both paths emit draw calls, so the name is misleading.
    ///
    pub fn render_wrapped_bytes(
        &mut self,
        font: &BitmapFontState,
        calls: &mut Vec<DrawCall>,
        font_index: i32,
        glyphs: Option<&[i8]>,
        top_y: i32,
        measure_only: bool,
    ) -> JavaResult<[i32; 2]> {
        let Some(glyphs) = glyphs else {
            return Ok([0, 0]);
        };
        self.line_height = bitmap_font::font_height(font, font_index)?;
        calls.push(format!(
            "setClip {} {} {} {}",
            self.content_left_x, self.content_top_y, self.content_width, self.content_height
        ));
        let mut line_start = 0i32;
        self.wrapped_line_count_scratch = 0;
        let break_glyph = bitmap_font::text_glyph_at(font, i32::from(crate::text_id::BLANK_63), 0)?;
        let mut result = [0i32; 2];
        loop {
            let mut end = bitmap_font::fit_end_index(
                font,
                font_index,
                glyphs,
                line_start,
                self.content_width,
            );
            if java_array_get(glyphs, end)? != break_glyph && end < isub(glyphs.len() as i32, 1) {
                let last_break = bitmap_font::last_index_of_glyph(glyphs, break_glyph, end)?;
                end = if last_break == -1 || last_break == line_start {
                    end
                } else {
                    last_break
                };
            }
            bitmap_font::draw_glyph_range(
                font,
                calls,
                font_index,
                glyphs,
                line_start,
                iadd(end, 1),
                if measure_only {
                    self.content_left_x
                } else {
                    iadd(self.content_left_x, self.content_width)
                },
                iadd(
                    iadd(
                        iadd(self.content_top_y, top_y),
                        imul(self.wrapped_line_count_scratch, self.line_height),
                    ),
                    self.text_y_offset,
                ),
                if measure_only { 0 } else { 10 },
            )?;
            if end == isub(glyphs.len() as i32, 1) {
                result[1] =
                    bitmap_font::measure_glyph_range(font, font_index, glyphs, line_start, end)?;
            }
            self.wrapped_line_count_scratch = iadd(self.wrapped_line_count_scratch, 1);
            // The cursor moves to `end`, not `end + 1`, so the break glyph is
            // re-measured at the start of the next line.
            line_start = end;
            if end >= isub(glyphs.len() as i32, 1) {
                break;
            }
        }
        result[0] = imul(self.line_height, self.wrapped_line_count_scratch);
        Ok(result)
    }

    /// `renderHeaderText(int, int)`.
    ///
    /// A `headerTextId` of -1 short-circuits before any table access.
    pub fn render_header_text(
        &mut self,
        font: &BitmapFontState,
        calls: &mut Vec<DrawCall>,
        font_index: i32,
        text_id: i32,
    ) -> JavaResult<i32> {
        if text_id == -1 {
            return Ok(0);
        }
        let glyphs = bitmap_font::require_text_glyphs(font, text_id)?;
        let mut line_index = 0i32;
        let mut line_count = 0i32;
        let break_glyph = bitmap_font::text_glyph_at(font, i32::from(crate::text_id::BLANK_63), 0)?;
        loop {
            let mut end = bitmap_font::fit_end_index(
                font,
                font_index,
                &glyphs,
                line_index,
                isub(self.header_right_x, self.header_left_x),
            );
            if java_array_get(&glyphs, end)? != break_glyph && end < isub(glyphs.len() as i32, 1) {
                let last_break =
                    bitmap_font::last_index_of_text_glyph(font, text_id, break_glyph, end)?;
                end = if last_break == -1 { end } else { last_break };
            }
            bitmap_font::draw_glyph_range(
                font,
                calls,
                font_index,
                &glyphs,
                line_index,
                iadd(end, 1),
                self.header_left_x,
                iadd(
                    self.header_top_y,
                    imul(line_count, bitmap_font::font_height(font, font_index)?),
                ),
                0,
            )?;
            line_count = iadd(line_count, 1);
            line_index = end;
            if end >= isub(glyphs.len() as i32, 1) {
                break;
            }
        }
        Ok(imul(
            line_count,
            bitmap_font::font_height(font, font_index)?,
        ))
    }

    /// `renderLocalizedText(int, int, int, boolean)`.
    ///
    /// Returns `[wrappedHeight, 0]`. Unlike `renderWrappedBytes` this wraps
    /// through `BitmapFont.wrapText`, which does terminate on every corpus
    /// record, so it is the safe half of the class.
    ///
    /// `measureOnly` again only moves the anchor -- both paths draw.
    pub fn render_localized_text(
        &mut self,
        globals: &ScrollableTextGlobals,
        font: &BitmapFontState,
        calls: &mut Vec<DrawCall>,
        font_index: i32,
        text_id: i32,
        top_y: i32,
        measure_only: bool,
    ) -> JavaResult<[i32; 2]> {
        if text_id == -1 {
            return Ok([0, 0]);
        }
        let lines = bitmap_font::wrap_text(font, text_id, self.content_width, font_index)?;
        self.line_height = bitmap_font::font_height(font, font_index)?;
        calls.push(format!(
            "setClip {} {} {} {}",
            self.content_left_x, self.content_top_y, self.content_width, self.content_height
        ));
        bitmap_font::draw_wrapped_text(
            font,
            calls,
            text_id,
            if measure_only {
                self.content_left_x
            } else {
                iadd(self.content_left_x, self.content_width)
            },
            isub(
                iadd(
                    iadd(
                        iadd(self.content_top_y, top_y),
                        imul(self.wrapped_line_count_scratch, self.line_height),
                    ),
                    self.text_y_offset,
                ),
                globals.scroll_offset_pixels,
            ),
            0,
            font_index,
            0,
            -1,
            &lines,
        )?;
        Ok([
            imul(
                bitmap_font::font_height(font, font_index)?,
                lines.len() as i32,
            ),
            0,
        ])
    }

    /// `render(Graphics)`.
    ///
    /// Lays the header out first because its height *is* the content's top, then
    /// the attribute rows, then the body -- and only afterwards decides whether
    /// the body overflows enough to auto-scroll. The scroll step is applied
    /// **after** the frame it was decided in has already drawn, so the offset a
    /// render leaves behind belongs to the next one.
    ///
    pub fn render(
        &mut self,
        globals: &mut ScrollableTextGlobals,
        font: &BitmapFontState,
        calls: &mut Vec<DrawCall>,
        clock: &dyn stalker_platform::Clock,
        canvas: &mut crate::game_canvas::GameCanvasState,
    ) -> JavaResult<()> {
        let header_text_id = self.header_text_id;
        self.content_top_y = iadd(
            self.header_top_y,
            self.render_header_text(font, calls, 0, header_text_id)?,
        );
        self.content_height = isub(self.content_bottom_y, self.content_top_y);
        let values = self.attribute_values.clone();
        let attribute_height = self.render_attribute_rows(font, calls, values.as_deref())?;
        let body_text_id = self.body_text_id;
        self.body_text_height = self.render_localized_text(
            globals,
            font,
            calls,
            1,
            body_text_id,
            attribute_height,
            true,
        )?[0];
        if self.body_text_height >= self.content_height {
            let elapsed = (clock.current_time_millis()
                - globals.scroll_cycle_started_at_millis as i64) as i32;
            if elapsed >= 3000 && isub(elapsed, globals.last_auto_scroll_elapsed_millis) >= 200 {
                globals.last_auto_scroll_elapsed_millis = elapsed;
                globals.scroll_offset_pixels = iadd(
                    globals.scroll_offset_pixels,
                    stalker_jvm::math::idiv(self.line_height, 4).expect("constant divisor"),
                );
                if iadd(
                    isub(attribute_height, globals.scroll_offset_pixels),
                    self.body_text_height,
                ) < iadd(
                    attribute_height,
                    stalker_jvm::math::idiv(self.content_height, 2).expect("constant divisor"),
                ) {
                    globals.reset_auto_scroll(clock);
                }
            }
        }
        crate::game_canvas::repaint(canvas);
        Ok(())
    }

    /// `renderAttributeRows(byte[])`.
    ///
    /// One row per attribute, skipping any whose value is **-1**. When the
    /// label and the value would not fit on one line the value is pushed to its
    /// own line below.
    ///
    /// The returned height adds one extra row height past the last row, so an
    /// all-skipped table still reports one row of height rather than zero.
    pub fn render_attribute_rows(
        &mut self,
        font: &BitmapFontState,
        calls: &mut Vec<DrawCall>,
        values: Option<&[i8]>,
    ) -> JavaResult<i32> {
        let values = match values {
            None => return Ok(0),
            Some(values) => values.to_vec(),
        };
        let row_height = bitmap_font::font_height(font, 1)?;
        let mut row_top = 0i32;
        for (row, value) in values.iter().enumerate() {
            if *value == -1 {
                continue;
            }
            let label = java_array_ref(&self.attribute_labels, row as i32)?.clone();
            let measured =
                self.render_wrapped_bytes(font, calls, 1, Some(&label), row_top, true)?;
            let mut value_top = iadd(row_top, measured[0]);
            let text = bitmap_font::concat_glyphs(
                &bitmap_font::unsigned_decimal_glyphs(*value as i32),
                java_array_ref(&self.attribute_suffixes, row as i32)?,
            );
            if isub(self.content_width, measured[1])
                <= bitmap_font::measure_glyph_range(font, 1, &text, 0, text.len() as i32)?
            {
                value_top = iadd(value_top, row_height);
            }
            self.render_wrapped_bytes(font, calls, 1, Some(&text), value_top, false)?;
            row_top = iadd(value_top, row_height);
        }
        Ok(iadd(row_top, row_height))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_screen_is_passive() {
        let mut screen = ScrollableTextScreen::default();
        assert!(screen.activate(3));
        let before = screen.clone();
        for action in -8..12 {
            screen.key_pressed(action);
        }
        assert_eq!(screen, before, "no key changes anything");
    }

    #[test]
    fn the_content_bottom_is_derived_from_the_other_bounds() {
        let mut screen = ScrollableTextScreen::default();
        screen.set_content_bounds(5, 20, 100, 60);
        assert_eq!(screen.content_bottom_y, 80);
        assert_eq!((screen.content_left_x, screen.content_top_y), (5, 20));

        screen.set_header_bounds(3, 170, 8);
        assert_eq!(
            (
                screen.header_left_x,
                screen.header_right_x,
                screen.header_top_y
            ),
            (3, 170, 8)
        );
    }

    /// Falling off the array returns its last index from retail's catch block.
    #[test]
    fn fitting_returns_the_last_index_when_the_run_never_overflows() {
        let font = BitmapFontState::synthetic();
        let glyphs: Vec<i8> = (0..20).collect();

        assert_eq!(
            bitmap_font::fit_end_index(&font, 0, &glyphs, 0, 100_000),
            glyphs.len() as i32 - 1
        );

        let end = bitmap_font::fit_end_index(&font, 0, &glyphs, 0, 10);
        assert!(end >= 0);
    }

    /// The break-glyph search skips index zero, so a break in the first slot is
    /// invisible to it.
    #[test]
    fn the_break_search_excludes_index_zero() {
        let glyphs = [7i8, 1, 2, 7, 3];
        assert_eq!(bitmap_font::last_index_of_glyph(&glyphs, 7, 4).unwrap(), 3);
        assert_eq!(
            bitmap_font::last_index_of_glyph(&glyphs, 7, 2).unwrap(),
            -1,
            "the 7 at index 0 is not found"
        );
    }

    #[test]
    fn decimal_glyphs_are_trimmed_to_their_digit_count() {
        assert_eq!(bitmap_font::unsigned_decimal_glyphs(0), vec![0]);
        assert_eq!(bitmap_font::unsigned_decimal_glyphs(407), vec![4, 0, 7]);
        assert_eq!(bitmap_font::concat_glyphs(&[1, 2], &[3]), vec![1, 2, 3]);
        assert_eq!(bitmap_font::concat_glyphs(&[], &[]), Vec::<i8>::new());
    }

    /// A -1 value skips its row completely, and an all-skipped table still
    /// reports one row of height.
    #[test]
    fn a_skipped_attribute_row_contributes_nothing() {
        let font = BitmapFontState::synthetic();
        let mut screen = ScrollableTextScreen {
            attribute_labels: vec![vec![1i8, 2], vec![3, 4]],
            attribute_suffixes: vec![vec![5i8], vec![6]],
            ..Default::default()
        };
        screen.set_content_bounds(0, 0, 4, 60);

        let mut calls = Vec::new();
        let all_skipped = screen
            .render_attribute_rows(&font, &mut calls, Some(&[-1, -1]))
            .expect("terminates");
        assert!(calls.is_empty(), "nothing drawn");
        assert_eq!(
            all_skipped,
            bitmap_font::font_height(&font, 1).unwrap(),
            "one row height even with no rows"
        );

        // A null table is zero, not one row.
        let mut calls = Vec::new();
        assert_eq!(
            screen
                .render_attribute_rows(&font, &mut calls, None)
                .expect("null is the explicit zero-height case"),
            0
        );
    }

    /// A wide run reaches retail's catch and is emitted as one complete line.
    #[test]
    fn a_wide_wrap_finishes_at_the_last_glyph() {
        let font = BitmapFontState::synthetic();
        let glyphs: Vec<i8> = (0..8).collect();
        let mut screen = ScrollableTextScreen::default();
        screen.set_content_bounds(4, 0, 100_000, 60);
        let mut calls = Vec::new();
        let result = screen
            .render_wrapped_bytes(&font, &mut calls, 1, Some(&glyphs), 0, true)
            .expect("retail catch returns the final index");
        assert_eq!(result[0], bitmap_font::font_height(&font, 1).unwrap());
        assert!(!calls.is_empty());
    }

    /// The measure/draw split is still observable one line at a time, through
    /// the anchor `renderWrappedBytes` would have passed on.
    #[test]
    fn measure_only_selects_the_other_anchor() {
        let font = BitmapFontState::synthetic();
        let glyphs: Vec<i8> = (0..4).collect();
        let mut measured = Vec::new();
        bitmap_font::draw_glyph_range(&font, &mut measured, 1, &glyphs, 0, 4, 4, 0, 0).unwrap();
        let mut drawn = Vec::new();
        bitmap_font::draw_glyph_range(&font, &mut drawn, 1, &glyphs, 0, 4, 4 + 40, 0, 10).unwrap();
        assert!(!measured.is_empty());
        assert_ne!(measured, drawn, "left/anchor 0 versus right/anchor 10");
    }
}
