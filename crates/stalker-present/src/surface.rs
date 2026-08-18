//! Software 2D surface mirroring the LCDUI `Graphics` subset the recovered
//! presentation code uses.
//!
//! The recovered `Hud`, menu, and dialogue drawing calls translate onto this
//! surface one to one: `setClip`/`setColor`/`fillRect`/`drawLine`,
//! `drawImage` with MIDP anchors, and `drawRegion` with the MIDP `Sprite`
//! transforms. Rasterizing on the CPU keeps native and browser presentation
//! byte-identical; hosts composite the finished RGBA buffer over the 3D
//! frame.

/// Decoded RGBA8 pixels of one recovered image asset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChromeImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl ChromeImage {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, String> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|texels| texels.checked_mul(4));
        if expected != Some(rgba.len()) {
            return Err(format!(
                "chrome image dimensions {width}x{height} disagree with {} bytes",
                rgba.len()
            ));
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    /// Decodes PNG bytes (the only image format the archives carry).
    pub fn decode_png(bytes: &[u8]) -> Result<Self, String> {
        let decoded = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
            .map_err(|error| format!("PNG did not decode: {error}"))?
            .to_rgba8();
        let (width, height) = decoded.dimensions();
        Self::new(width, height, decoded.into_raw())
    }

    fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let offset = ((y * self.width + x) * 4) as usize;
        [
            self.rgba[offset],
            self.rgba[offset + 1],
            self.rgba[offset + 2],
            self.rgba[offset + 3],
        ]
    }
}

/// MIDP anchor bits used by the recovered draw calls. Anchor `0` behaves as
/// `TOP | LEFT`, exactly as the Nokia implementation treats it.
const ANCHOR_HCENTER: i32 = 1;
const ANCHOR_VCENTER: i32 = 2;
const ANCHOR_RIGHT: i32 = 8;
const ANCHOR_BOTTOM: i32 = 32;

fn anchor_origin(x: i32, y: i32, width: i32, height: i32, anchor: i32) -> (i32, i32) {
    let x = if anchor & ANCHOR_HCENTER != 0 {
        x - width / 2
    } else if anchor & ANCHOR_RIGHT != 0 {
        x - width
    } else {
        x
    };
    let y = if anchor & ANCHOR_VCENTER != 0 {
        y - height / 2
    } else if anchor & ANCHOR_BOTTOM != 0 {
        y - height
    } else {
        y
    };
    (x, y)
}

/// The eight MIDP `Sprite` transforms, by their constant values.
fn transformed_size(transform: i8, width: i32, height: i32) -> (i32, i32) {
    match transform {
        4..=7 => (height, width),
        _ => (width, height),
    }
}

/// Maps a source texel `(u, v)` of a `w x h` region into the transformed
/// destination texel.
fn transform_texel(transform: i8, u: i32, v: i32, w: i32, h: i32) -> (i32, i32) {
    match transform {
        // TRANS_MIRROR_ROT180: vertical flip.
        1 => (u, h - 1 - v),
        // TRANS_MIRROR: horizontal flip.
        2 => (w - 1 - u, v),
        // TRANS_ROT180.
        3 => (w - 1 - u, h - 1 - v),
        // TRANS_MIRROR_ROT270.
        4 => (v, u),
        // TRANS_ROT90.
        5 => (h - 1 - v, u),
        // TRANS_ROT270.
        6 => (v, w - 1 - u),
        // TRANS_MIRROR_ROT90.
        7 => (h - 1 - v, w - 1 - u),
        // TRANS_NONE.
        _ => (u, v),
    }
}

/// A fixed-size RGBA8 canvas with the recovered clip/color/draw semantics.
#[derive(Debug, Clone)]
pub struct Surface {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
    clip: (i32, i32, i32, i32),
    color: u32,
}

impl Surface {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            width,
            height,
            rgba: vec![0; (width * height * 4) as usize],
            clip: (0, 0, width as i32, height as i32),
            color: 0,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    /// Clears the whole surface to fully transparent and resets the clip,
    /// ready for one frame's chrome.
    pub fn begin_frame(&mut self) {
        self.rgba.fill(0);
        self.reset_clip();
    }

    pub fn reset_clip(&mut self) {
        self.clip = (0, 0, self.width as i32, self.height as i32);
    }

    pub fn set_clip(&mut self, x: i32, y: i32, width: i32, height: i32) {
        self.clip = (x, y, width.max(0), height.max(0));
    }

    pub fn set_color(&mut self, rgb: u32) {
        self.color = rgb & 0x00ff_ffff;
    }

    fn clip_bounds(&self) -> (i32, i32, i32, i32) {
        let (cx, cy, cw, ch) = self.clip;
        let x0 = cx.max(0);
        let y0 = cy.max(0);
        let x1 = (cx + cw).min(self.width as i32);
        let y1 = (cy + ch).min(self.height as i32);
        (x0, y0, x1, y1)
    }

    fn put_opaque(&mut self, x: i32, y: i32, rgb: u32) {
        let (x0, y0, x1, y1) = self.clip_bounds();
        if x < x0 || x >= x1 || y < y0 || y >= y1 {
            return;
        }
        let offset = ((y as u32 * self.width + x as u32) * 4) as usize;
        self.rgba[offset] = (rgb >> 16) as u8;
        self.rgba[offset + 1] = (rgb >> 8) as u8;
        self.rgba[offset + 2] = rgb as u8;
        self.rgba[offset + 3] = 0xff;
    }

    fn blend(&mut self, x: i32, y: i32, source: [u8; 4]) {
        if source[3] == 0 {
            return;
        }
        let (x0, y0, x1, y1) = self.clip_bounds();
        if x < x0 || x >= x1 || y < y0 || y >= y1 {
            return;
        }
        let offset = ((y as u32 * self.width + x as u32) * 4) as usize;
        if source[3] == 0xff {
            self.rgba[offset..offset + 4].copy_from_slice(&source);
            return;
        }
        // Straight-alpha source-over, matching the platform image compositor.
        let alpha = source[3] as u32;
        let inverse = 255 - alpha;
        for (channel, &value) in source.iter().enumerate().take(3) {
            let destination = self.rgba[offset + channel] as u32;
            self.rgba[offset + channel] =
                ((value as u32 * alpha + destination * inverse) / 255) as u8;
        }
        let destination_alpha = self.rgba[offset + 3] as u32;
        self.rgba[offset + 3] = (alpha + destination_alpha * inverse / 255) as u8;
    }

    pub fn fill_rect(&mut self, x: i32, y: i32, width: i32, height: i32) {
        let color = self.color;
        for row in y..y + height.max(0) {
            for column in x..x + width.max(0) {
                self.put_opaque(column, row, color);
            }
        }
    }

    /// Halves the RGB intensity inside a clipped rectangle while preserving
    /// alpha. Dialogue uses this for a third, disabled text state even though
    /// the recovered pack contains only highlight and regular font atlases.
    pub fn dim_rect(&mut self, x: i32, y: i32, width: i32, height: i32) {
        let (clip_x0, clip_y0, clip_x1, clip_y1) = self.clip_bounds();
        let x0 = x.max(clip_x0);
        let y0 = y.max(clip_y0);
        let x1 = (x + width.max(0)).min(clip_x1);
        let y1 = (y + height.max(0)).min(clip_y1);
        for row in y0..y1 {
            for column in x0..x1 {
                let offset = ((row as u32 * self.width + column as u32) * 4) as usize;
                for channel in 0..3 {
                    self.rgba[offset + channel] /= 2;
                }
            }
        }
    }

    /// `Graphics.drawRect`: the MIDP outline covers `width + 1` by
    /// `height + 1` pixels (both endpoints inclusive); negative extents draw
    /// nothing.
    pub fn draw_rect(&mut self, x: i32, y: i32, width: i32, height: i32) {
        if width < 0 || height < 0 {
            return;
        }
        let color = self.color;
        for column in x..=x + width {
            self.put_opaque(column, y, color);
            self.put_opaque(column, y + height, color);
        }
        for row in y..=y + height {
            self.put_opaque(x, row, color);
            self.put_opaque(x + width, row, color);
        }
    }

    pub fn draw_line(&mut self, x1: i32, y1: i32, x2: i32, y2: i32) {
        let color = self.color;
        let dx = (x2 - x1).abs();
        let dy = (y2 - y1).abs();
        let sx = if x1 < x2 { 1 } else { -1 };
        let sy = if y1 < y2 { 1 } else { -1 };
        let mut error = dx - dy;
        let (mut x, mut y) = (x1, y1);
        loop {
            self.put_opaque(x, y, color);
            if x == x2 && y == y2 {
                break;
            }
            let doubled = 2 * error;
            if doubled > -dy {
                error -= dy;
                x += sx;
            }
            if doubled < dx {
                error += dx;
                y += sy;
            }
        }
    }

    pub fn draw_image(&mut self, image: &ChromeImage, x: i32, y: i32, anchor: i32) {
        self.draw_region(
            image,
            0,
            0,
            image.width as i32,
            image.height as i32,
            0,
            x,
            y,
            anchor,
        );
    }

    /// `Graphics.drawRegion`: a source rectangle, one of the eight MIDP
    /// transforms, and the anchor applied to the transformed size.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_region(
        &mut self,
        image: &ChromeImage,
        source_x: i32,
        source_y: i32,
        width: i32,
        height: i32,
        transform: i8,
        x: i32,
        y: i32,
        anchor: i32,
    ) {
        if width <= 0 || height <= 0 {
            return;
        }
        let (out_width, out_height) = transformed_size(transform, width, height);
        let (origin_x, origin_y) = anchor_origin(x, y, out_width, out_height, anchor);
        for v in 0..height {
            let sy = source_y + v;
            if sy < 0 || sy >= image.height as i32 {
                continue;
            }
            for u in 0..width {
                let sx = source_x + u;
                if sx < 0 || sx >= image.width as i32 {
                    continue;
                }
                let (du, dv) = transform_texel(transform, u, v, width, height);
                self.blend(
                    origin_x + du,
                    origin_y + dv,
                    image.pixel(sx as u32, sy as u32),
                );
            }
        }
    }

    /// The RGBA of one pixel, for tests and canary assertions.
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let offset = ((y * self.width + x) * 4) as usize;
        [
            self.rgba[offset],
            self.rgba[offset + 1],
            self.rgba[offset + 2],
            self.rgba[offset + 3],
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_by_one() -> ChromeImage {
        // Left pixel red, right pixel green, both opaque.
        ChromeImage::new(2, 1, vec![255, 0, 0, 255, 0, 255, 0, 255]).unwrap()
    }

    #[test]
    fn fill_respects_clip_and_color() {
        let mut surface = Surface::new(4, 4);
        surface.set_color(0x00ff_0000);
        surface.set_clip(1, 1, 2, 2);
        surface.fill_rect(0, 0, 4, 4);
        assert_eq!(surface.pixel(0, 0), [0, 0, 0, 0]);
        assert_eq!(surface.pixel(1, 1), [255, 0, 0, 255]);
        assert_eq!(surface.pixel(2, 2), [255, 0, 0, 255]);
        assert_eq!(surface.pixel(3, 3), [0, 0, 0, 0]);
    }

    #[test]
    fn mirror_transform_flips_horizontally() {
        let mut surface = Surface::new(2, 1);
        surface.draw_region(&two_by_one(), 0, 0, 2, 1, 2, 0, 0, 0);
        assert_eq!(surface.pixel(0, 0), [0, 255, 0, 255]);
        assert_eq!(surface.pixel(1, 0), [255, 0, 0, 255]);
    }

    #[test]
    fn anchors_offset_the_origin() {
        let mut surface = Surface::new(4, 4);
        // HCENTER | VCENTER at (2, 2) puts the 2x1 image at (1, 2)..(3, 3).
        surface.draw_image(&two_by_one(), 2, 2, 3);
        assert_eq!(surface.pixel(1, 2), [255, 0, 0, 255]);
        assert_eq!(surface.pixel(2, 2), [0, 255, 0, 255]);
    }

    #[test]
    fn alpha_blends_source_over() {
        let mut surface = Surface::new(1, 1);
        surface.set_color(0x0000_00ff);
        surface.fill_rect(0, 0, 1, 1);
        let half_red = ChromeImage::new(1, 1, vec![255, 0, 0, 128]).unwrap();
        surface.draw_image(&half_red, 0, 0, 0);
        let pixel = surface.pixel(0, 0);
        assert!(pixel[0] > 120 && pixel[0] < 136, "red blended: {pixel:?}");
        assert!(pixel[2] > 120 && pixel[2] < 136, "blue retained: {pixel:?}");
        assert_eq!(pixel[3], 255);
    }

    #[test]
    fn dim_rect_respects_the_clip_and_preserves_alpha() {
        let mut surface = Surface::new(3, 1);
        surface.set_color(0x80_40_20);
        surface.fill_rect(0, 0, 3, 1);
        surface.set_clip(1, 0, 1, 1);
        surface.dim_rect(0, 0, 3, 1);

        assert_eq!(surface.pixel(0, 0), [0x80, 0x40, 0x20, 0xff]);
        assert_eq!(surface.pixel(1, 0), [0x40, 0x20, 0x10, 0xff]);
        assert_eq!(surface.pixel(2, 0), [0x80, 0x40, 0x20, 0xff]);
    }
}
