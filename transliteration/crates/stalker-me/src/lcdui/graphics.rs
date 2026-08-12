//! `javax.microedition.lcdui.Graphics`: a software rasteriser plus a recorder.
//!
//! Every call both paints into the framebuffer and appends to a call log. The
//! log is what the retail-versus-candidate oracle compares, since the recovered
//! Java has no rasteriser to compare pixels against; the pixels are covered by
//! this crate's own goldens.

use super::{ClipRect, Framebuffer, ImageId, ImageStore};

/// MIDP anchor constants.
pub mod anchor {
    pub const HCENTER: i32 = 1;
    pub const VCENTER: i32 = 2;
    pub const LEFT: i32 = 4;
    pub const RIGHT: i32 = 8;
    pub const TOP: i32 = 16;
    pub const BOTTOM: i32 = 32;
    pub const BASELINE: i32 = 64;
}

/// MIDP `Sprite` transform constants, as used by `drawRegion`.
pub mod transform {
    pub const NONE: i32 = 0;
    pub const MIRROR_ROT180: i32 = 1;
    pub const MIRROR: i32 = 2;
    pub const ROT180: i32 = 3;
    pub const MIRROR_ROT270: i32 = 4;
    pub const ROT90: i32 = 5;
    pub const ROT270: i32 = 6;
    pub const MIRROR_ROT90: i32 = 7;
}

/// The LCDUI drawing surface.
pub struct Graphics<'a> {
    target: &'a mut Framebuffer,
    clip: ClipRect,
    color: u32,
    translate_x: i32,
    translate_y: i32,
    /// Ordered draw-call log, in the same text form the retail stub emits.
    pub calls: Vec<String>,
}

impl<'a> Graphics<'a> {
    pub fn new(target: &'a mut Framebuffer) -> Self {
        let clip = ClipRect::new(0, 0, target.width, target.height);
        Self {
            target,
            clip,
            color: 0,
            translate_x: 0,
            translate_y: 0,
            calls: Vec::new(),
        }
    }

    pub fn take_calls(&mut self) -> Vec<String> {
        std::mem::take(&mut self.calls)
    }

    pub fn clip(&self) -> ClipRect {
        self.clip
    }

    pub fn color(&self) -> u32 {
        self.color
    }

    /// `getTranslateX()` / `getTranslateY()`.
    pub fn translate_x(&self) -> i32 {
        self.translate_x
    }

    pub fn translate_y(&self) -> i32 {
        self.translate_y
    }

    /// `setClip(int, int, int, int)` -- replaces, in translated coordinates.
    pub fn set_clip(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.calls.push(format!("setClip {x} {y} {width} {height}"));
        self.clip = ClipRect::new(x + self.translate_x, y + self.translate_y, width, height);
    }

    /// `clipRect(int, int, int, int)` -- intersects with the current clip.
    pub fn clip_rect(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.calls
            .push(format!("clipRect {x} {y} {width} {height}"));
        self.clip = self.clip.intersect(ClipRect::new(
            x + self.translate_x,
            y + self.translate_y,
            width,
            height,
        ));
    }

    /// `setColor(int)` -- 0x00RRGGBB; the surface is always opaque.
    pub fn set_color(&mut self, rgb: i32) {
        self.calls.push(format!("setColor {rgb}"));
        self.color = 0xFF00_0000 | (rgb as u32 & 0x00FF_FFFF);
    }

    /// `setColor(int, int, int)`.
    pub fn set_color_rgb(&mut self, red: i32, green: i32, blue: i32) {
        self.calls.push(format!("setColorRGB {red} {green} {blue}"));
        self.color = 0xFF00_0000
            | (((red as u32) & 0xFF) << 16)
            | (((green as u32) & 0xFF) << 8)
            | ((blue as u32) & 0xFF);
    }

    /// `translate(int, int)` -- cumulative, not absolute.
    pub fn translate(&mut self, x: i32, y: i32) {
        self.calls.push(format!("translate {x} {y}"));
        self.translate_x += x;
        self.translate_y += y;
    }

    #[inline]
    fn plot(&mut self, x: i32, y: i32, argb: u32) {
        if !self.clip.contains(x, y) {
            return;
        }
        if let Some(index) = self.target.index(x, y) {
            self.target.pixels[index] = argb;
        }
    }

    /// `fillRect(int, int, int, int)`.
    pub fn fill_rect(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.calls
            .push(format!("fillRect {x} {y} {width} {height}"));
        let left = x + self.translate_x;
        let top = y + self.translate_y;
        let color = self.color;
        for row in top..top + height {
            for column in left..left + width {
                self.plot(column, row, color);
            }
        }
    }

    /// `drawRect(int, int, int, int)`.
    ///
    /// MIDP draws the outline of a `width+1` by `height+1` rectangle, so a zero
    /// width still paints a one-pixel line.
    pub fn draw_rect(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.calls
            .push(format!("drawRect {x} {y} {width} {height}"));
        let left = x + self.translate_x;
        let top = y + self.translate_y;
        let color = self.color;
        for column in left..=left + width {
            self.plot(column, top, color);
            self.plot(column, top + height, color);
        }
        for row in top..=top + height {
            self.plot(left, row, color);
            self.plot(left + width, row, color);
        }
    }

    /// `drawLine(int, int, int, int)` -- Bresenham.
    pub fn draw_line(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) {
        self.calls.push(format!("drawLine {x1} {y1} {x2} {y2}"));
        let mut x = x1 + self.translate_x;
        let mut y = y1 + self.translate_y;
        let target_x = x2 + self.translate_x;
        let target_y = y2 + self.translate_y;
        let color = self.color;

        let delta_x = (target_x - x).abs();
        let delta_y = -(target_y - y).abs();
        let step_x = if x < target_x { 1 } else { -1 };
        let step_y = if y < target_y { 1 } else { -1 };
        let mut error = delta_x + delta_y;

        loop {
            self.plot(x, y, color);
            if x == target_x && y == target_y {
                break;
            }
            let doubled = 2 * error;
            if doubled >= delta_y {
                error += delta_y;
                x += step_x;
            }
            if doubled <= delta_x {
                error += delta_x;
                y += step_y;
            }
        }
    }

    /// `drawString(String, int, int, int)` using the host's deterministic
    /// replacement for LCDUI's device font.
    ///
    /// The JAR contains bitmap fonts for game text, but `DebugScreen` alone
    /// asks Nokia's firmware for the system font. Those pixels are not in the
    /// archive and vary by handset, so the native platform supplies a compact
    /// 5x7 ASCII face while preserving the recovered call, color, clip and
    /// anchor semantics. Lowercase uses the corresponding uppercase glyph;
    /// the shipped debugger only displays ASCII developer labels.
    pub fn draw_string(&mut self, value: &str, x: i32, y: i32, anchor: i32) {
        self.calls
            .push(format!("drawString {value} {x} {y} {anchor}"));
        let glyph_count = value.chars().count() as i32;
        let width = if glyph_count == 0 {
            0
        } else {
            glyph_count * 6 - 1
        };
        let height = 7;
        let (left, mut top) = Self::anchor_origin(
            x + self.translate_x,
            y + self.translate_y,
            width,
            height,
            anchor,
        );
        if anchor & anchor::BASELINE != 0 {
            top = y + self.translate_y - height;
        }
        let color = self.color;
        for (glyph_index, character) in value.chars().enumerate() {
            let rows = system_glyph(character);
            let glyph_left = left + glyph_index as i32 * 6;
            for (row, bits) in rows.iter().enumerate() {
                for column in 0..5 {
                    if bits & (1 << (4 - column)) != 0 {
                        self.plot(glyph_left + column, top + row as i32, color);
                    }
                }
            }
        }
    }

    /// Resolves an anchor to the top-left corner of a `width` x `height` box.
    ///
    /// `BASELINE` is only meaningful for text; for an image MIDP treats it as
    /// an error, but the recovered code never passes it, so it is folded into
    /// `TOP` rather than made a failure.
    fn anchor_origin(x: i32, y: i32, width: i32, height: i32, anchor: i32) -> (i32, i32) {
        let left = if anchor & anchor::HCENTER != 0 {
            x - width / 2
        } else if anchor & anchor::RIGHT != 0 {
            x - width
        } else {
            x
        };
        let top = if anchor & anchor::VCENTER != 0 {
            y - height / 2
        } else if anchor & anchor::BOTTOM != 0 {
            y - height
        } else {
            y
        };
        (left, top)
    }

    /// `drawImage(Image, int, int, int)`.
    pub fn draw_image(
        &mut self,
        images: &ImageStore,
        image: Option<ImageId>,
        x: i32,
        y: i32,
        anchor: i32,
    ) {
        self.calls.push(format!(
            "drawImage {} {x} {y} {anchor}",
            images.identify(image)
        ));
        let Some(source) = image.and_then(|id| images.get(id)) else {
            return;
        };
        let (left, top) = Self::anchor_origin(
            x + self.translate_x,
            y + self.translate_y,
            source.width,
            source.height,
            anchor,
        );
        for row in 0..source.height {
            for column in 0..source.width {
                if let Some(pixel) = source.pixel(column, row) {
                    self.blend(left + column, top + row, pixel);
                }
            }
        }
    }

    /// `drawRegion(Image, int, int, int, int, int, int, int, int)`.
    ///
    /// The source rectangle is taken from the image, transformed, then anchored
    /// at the destination. A 90/270-degree transform swaps the drawn extents,
    /// which is what the anchor is resolved against.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_region(
        &mut self,
        images: &ImageStore,
        image: Option<ImageId>,
        source_x: i32,
        source_y: i32,
        width: i32,
        height: i32,
        transform: i32,
        destination_x: i32,
        destination_y: i32,
        anchor: i32,
    ) {
        self.calls.push(format!(
            "drawRegion {} {source_x} {source_y} {width} {height} {transform} \
             {destination_x} {destination_y} {anchor}",
            images.identify(image)
        ));
        let Some(source) = image.and_then(|id| images.get(id)) else {
            return;
        };
        if width <= 0 || height <= 0 {
            return;
        }

        let rotated = matches!(
            transform,
            transform::MIRROR_ROT270
                | transform::ROT90
                | transform::ROT270
                | transform::MIRROR_ROT90
        );
        let (drawn_width, drawn_height) = if rotated {
            (height, width)
        } else {
            (width, height)
        };
        let (left, top) = Self::anchor_origin(
            destination_x + self.translate_x,
            destination_y + self.translate_y,
            drawn_width,
            drawn_height,
            anchor,
        );

        for row in 0..drawn_height {
            for column in 0..drawn_width {
                // Map the destination pixel back into the source rectangle.
                let (sample_x, sample_y) = match transform {
                    transform::NONE => (column, row),
                    transform::MIRROR => (width - 1 - column, row),
                    transform::ROT180 => (width - 1 - column, height - 1 - row),
                    transform::MIRROR_ROT180 => (column, height - 1 - row),
                    transform::ROT90 => (row, height - 1 - column),
                    transform::ROT270 => (width - 1 - row, column),
                    transform::MIRROR_ROT90 => (width - 1 - row, height - 1 - column),
                    transform::MIRROR_ROT270 => (row, column),
                    _ => (column, row),
                };
                if let Some(pixel) = source.pixel(source_x + sample_x, source_y + sample_y) {
                    self.blend(left + column, top + row, pixel);
                }
            }
        }
    }

    /// Source-over with a binary alpha test.
    ///
    /// MIDP images are either opaque or use a palette transparency index, so
    /// there is no partial blending to reproduce -- a non-opaque source pixel
    /// simply does not paint.
    #[inline]
    fn blend(&mut self, x: i32, y: i32, argb: u32) {
        if (argb >> 24) == 0 {
            return;
        }
        self.plot(x, y, 0xFF00_0000 | (argb & 0x00FF_FFFF));
    }
}

/// Seven five-bit rows of a small platform fallback font.
fn system_glyph(character: char) -> [u8; 7] {
    match character.to_ascii_uppercase() {
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'C' => [15, 16, 16, 16, 16, 16, 15],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'G' => [15, 16, 16, 19, 17, 17, 15],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'I' => [31, 4, 4, 4, 4, 4, 31],
        'J' => [1, 1, 1, 1, 17, 17, 14],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        'N' => [17, 25, 21, 19, 17, 17, 17],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'Q' => [14, 17, 17, 17, 21, 18, 13],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 21, 10],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'Z' => [31, 1, 2, 4, 8, 16, 31],
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        ':' => [0, 4, 4, 0, 4, 4, 0],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        '_' => [0, 0, 0, 0, 0, 0, 31],
        '.' => [0, 0, 0, 0, 0, 12, 12],
        '/' => [1, 2, 2, 4, 8, 8, 16],
        ' ' => [0; 7],
        _ => [31, 17, 1, 2, 4, 0, 4],
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surface() -> Framebuffer {
        Framebuffer::new(8, 8)
    }

    #[test]
    fn fill_rect_respects_the_clip() {
        let mut target = surface();
        {
            let mut graphics = Graphics::new(&mut target);
            graphics.set_color(0x00FF_0000);
            graphics.set_clip(2, 2, 3, 3);
            graphics.fill_rect(0, 0, 8, 8);
        }
        assert_eq!(target.painted_pixels(), 9);
        assert_eq!(target.pixels[2 * 8 + 2], 0xFFFF_0000);
        assert_eq!(target.pixels[0], 0xFF00_0000);
    }

    #[test]
    fn translate_is_cumulative_and_moves_drawing() {
        let mut target = surface();
        {
            let mut graphics = Graphics::new(&mut target);
            graphics.set_color(0x0000_FF00);
            graphics.translate(1, 1);
            graphics.translate(1, 1);
            assert_eq!((graphics.translate_x(), graphics.translate_y()), (2, 2));
            graphics.fill_rect(0, 0, 1, 1);
        }
        assert_eq!(target.pixels[2 * 8 + 2], 0xFF00_FF00);
    }

    #[test]
    fn system_text_records_and_rasterizes_with_anchors() {
        let mut target = Framebuffer::new(32, 16);
        let calls = {
            let mut graphics = Graphics::new(&mut target);
            graphics.set_color(0x20_2020);
            graphics.draw_string("A 1", 16, 2, anchor::HCENTER | anchor::TOP);
            graphics.take_calls()
        };
        assert_eq!(calls, vec!["setColor 2105376", "drawString A 1 16 2 17"]);
        assert!(target.painted_pixels() > 0);
        assert!(
            target.pixels[2 * 32 + 8..2 * 32 + 24].contains(&0xFF20_2020),
            "HCENTER placed the text around x=16"
        );
    }

    #[test]
    fn clip_rect_intersects_rather_than_replaces() {
        let mut target = surface();
        let mut graphics = Graphics::new(&mut target);
        graphics.set_clip(0, 0, 4, 4);
        graphics.clip_rect(2, 2, 4, 4);
        assert_eq!(graphics.clip(), ClipRect::new(2, 2, 2, 2));
    }

    #[test]
    fn anchors_place_the_box_correctly() {
        assert_eq!(Graphics::anchor_origin(10, 10, 4, 6, 0), (10, 10));
        assert_eq!(
            Graphics::anchor_origin(10, 10, 4, 6, anchor::HCENTER | anchor::VCENTER),
            (8, 7)
        );
        assert_eq!(
            Graphics::anchor_origin(10, 10, 4, 6, anchor::RIGHT | anchor::BOTTOM),
            (6, 4)
        );
    }

    #[test]
    fn draw_region_transforms_sample_the_right_corner() {
        let mut store = ImageStore::new();
        // A 2x2 image with a distinct value per corner.
        let id = store.create_rgb(
            &[0xFF00_0001, 0xFF00_0002, 0xFF00_0003, 0xFF00_0004],
            2,
            2,
            true,
        );

        for (transform, expected_top_left) in [
            (transform::NONE, 0xFF00_0001),
            (transform::MIRROR, 0xFF00_0002),
            (transform::ROT180, 0xFF00_0004),
            (transform::MIRROR_ROT180, 0xFF00_0003),
        ] {
            let mut target = surface();
            {
                let mut graphics = Graphics::new(&mut target);
                graphics.draw_region(&store, Some(id), 0, 0, 2, 2, transform, 0, 0, 0);
            }
            assert_eq!(
                target.pixels[0], expected_top_left,
                "transform {transform} top-left"
            );
        }
    }

    #[test]
    fn a_ninety_degree_transform_swaps_the_drawn_extents() {
        let mut store = ImageStore::new();
        let id = store.create_rgb(&[0xFF00_00FF; 2 * 4], 2, 4, true);
        let mut target = Framebuffer::new(8, 8);
        {
            let mut graphics = Graphics::new(&mut target);
            // A 2x4 region rotated 90 degrees paints a 4x2 area.
            graphics.draw_region(&store, Some(id), 0, 0, 2, 4, transform::ROT90, 0, 0, 0);
        }
        assert_eq!(target.painted_pixels(), 8);
        assert_ne!(target.pixels[3], 0xFF00_0000, "column 3 of row 0 painted");
        assert_eq!(target.pixels[2 * 8], 0xFF00_0000, "row 2 untouched");
    }

    #[test]
    fn transparent_source_pixels_do_not_paint() {
        let mut store = ImageStore::new();
        let id = store.create_rgb(&[0x0000_0000], 1, 1, true);
        let mut target = surface();
        {
            let mut graphics = Graphics::new(&mut target);
            graphics.draw_image(&store, Some(id), 0, 0, 0);
        }
        assert_eq!(target.painted_pixels(), 0);
    }

    #[test]
    fn a_null_image_draws_nothing_but_still_records() {
        let store = ImageStore::new();
        let mut target = surface();
        let calls = {
            let mut graphics = Graphics::new(&mut target);
            graphics.draw_image(&store, None, 0, 0, 0);
            graphics.take_calls()
        };
        assert_eq!(target.painted_pixels(), 0);
        assert_eq!(calls, vec!["drawImage null 0 0 0"]);
    }

    #[test]
    fn every_call_is_recorded_in_order() {
        let mut target = surface();
        let mut graphics = Graphics::new(&mut target);
        graphics.set_color(1);
        graphics.set_clip(0, 0, 8, 8);
        graphics.fill_rect(1, 2, 3, 4);
        graphics.draw_line(0, 0, 7, 7);
        assert_eq!(
            graphics.take_calls(),
            vec![
                "setColor 1",
                "setClip 0 0 8 8",
                "fillRect 1 2 3 4",
                "drawLine 0 0 7 7",
            ]
        );
    }

    #[test]
    fn a_diagonal_line_paints_both_endpoints() {
        let mut target = surface();
        {
            let mut graphics = Graphics::new(&mut target);
            graphics.set_color(0x00FF_FFFF);
            graphics.draw_line(0, 0, 7, 7);
        }
        assert_eq!(target.pixels[0], 0xFFFF_FFFF);
        assert_eq!(target.pixels[7 * 8 + 7], 0xFFFF_FFFF);
        assert_eq!(target.painted_pixels(), 8);
    }
}
