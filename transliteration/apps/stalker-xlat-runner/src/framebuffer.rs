//! The device framebuffer and its presentation path.
//!
//! The original composites 2D and 3D into **one** LCDUI surface, so the host
//! does the same: everything lands in a single ARGB buffer at the build's
//! logical size, which is then uploaded and blitted to the window. Scaling
//! happens once, at the end, and never inside the game.

/// The N70 logical canvas. Other builds carry their own size; this is not a
/// window size, it is the size the game believes it is drawing to.
pub const LOGICAL_WIDTH: u32 = 176;
pub const LOGICAL_HEIGHT: u32 = 208;

/// One device framebuffer: 32-bit ARGB plus an `f32` depth buffer, exactly the
/// pair `Graphics` and `Graphics3D` share on the device.
#[derive(Debug, Clone)]
pub struct Framebuffer {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
    pub depth: Vec<f32>,
}

impl Default for Framebuffer {
    fn default() -> Self {
        Self::new(LOGICAL_WIDTH, LOGICAL_HEIGHT)
    }
}

impl Framebuffer {
    pub fn new(width: u32, height: u32) -> Self {
        let pixels = (width * height) as usize;
        Self {
            width,
            height,
            pixels: vec![0xFF00_0000; pixels],
            depth: vec![f32::INFINITY; pixels],
        }
    }

    /// Clears colour and depth together, as a frame start does.
    pub fn clear(&mut self, argb: u32) {
        self.pixels.fill(argb);
        self.depth.fill(f32::INFINITY);
    }

    /// The byte count of one uploaded frame.
    pub fn byte_len(&self) -> usize {
        self.pixels.len() * 4
    }

    /// The row stride wgpu wants for the upload.
    pub fn bytes_per_row(&self) -> u32 {
        self.width * 4
    }
}

/// How the logical framebuffer maps onto a window.
///
/// **Integer scaling, centred.** A non-integer stretch would resample art drawn
/// for nearest-neighbour sampling; the original had no filtering and neither
/// does this. A window smaller than the canvas falls back to scale 1 and crops
/// rather than shrinking below one device pixel per game pixel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresentRect {
    pub scale: u32,
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
}

pub fn present_rect(window_width: u32, window_height: u32, buffer: &Framebuffer) -> PresentRect {
    present_rect_for(window_width, window_height, buffer.width, buffer.height)
}

/// The same fit, given the canvas size directly.
///
/// The frame loop composites into `stalker_me::lcdui::Framebuffer`, which is a
/// different type from the host's; both are the same 32-bit ARGB surface, so
/// the fit is expressed in dimensions rather than in either type.
pub fn present_rect_for(
    window_width: u32,
    window_height: u32,
    canvas_width: u32,
    canvas_height: u32,
) -> PresentRect {
    let scale_x = window_width / canvas_width.max(1);
    let scale_y = window_height / canvas_height.max(1);
    let scale = scale_x.min(scale_y).max(1);
    let width = canvas_width * scale;
    let height = canvas_height * scale;
    PresentRect {
        scale,
        x: (window_width as i32 - width as i32) / 2,
        y: (window_height as i32 - height as i32) / 2,
        width,
        height,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fresh_buffer_is_opaque_black_at_infinite_depth() {
        let buffer = Framebuffer::default();
        assert_eq!(buffer.width, LOGICAL_WIDTH);
        assert_eq!(buffer.height, LOGICAL_HEIGHT);
        assert!(buffer.pixels.iter().all(|pixel| *pixel == 0xFF00_0000));
        assert!(buffer.depth.iter().all(|depth| depth.is_infinite()));
        assert_eq!(buffer.byte_len(), 176 * 208 * 4);
        assert_eq!(buffer.bytes_per_row(), 176 * 4);
    }

    #[test]
    fn clearing_resets_colour_and_depth_together() {
        let mut buffer = Framebuffer::new(4, 4);
        buffer.pixels[5] = 0x1234_5678;
        buffer.depth[5] = 0.5;
        buffer.clear(0xFF33_6699);
        assert!(buffer.pixels.iter().all(|pixel| *pixel == 0xFF33_6699));
        assert!(buffer.depth.iter().all(|depth| depth.is_infinite()));
    }

    /// The scale is always a whole number.
    #[test]
    fn presentation_scales_by_whole_numbers_only() {
        let buffer = Framebuffer::default();
        let exact = present_rect(528, 624, &buffer);
        assert_eq!(exact.scale, 3);
        assert_eq!((exact.x, exact.y), (0, 0));

        let roomy = present_rect(600, 700, &buffer);
        assert_eq!(roomy.scale, 3);
        assert_eq!(roomy.x, (600 - 528) / 2);
        assert_eq!(roomy.y, (700 - 624) / 2);

        let narrow = present_rect(400, 900, &buffer);
        assert_eq!(narrow.scale, 2, "width allows 2, height allows 4");
    }

    /// A window smaller than the canvas never shrinks below 1:1.
    #[test]
    fn a_small_window_never_goes_below_one_to_one() {
        let buffer = Framebuffer::default();
        let cramped = present_rect(100, 100, &buffer);
        assert_eq!(cramped.scale, 1);
        assert_eq!(cramped.width, LOGICAL_WIDTH);
        assert!(cramped.x < 0, "it crops rather than squashing");
    }

    /// A zero-sized window does not divide by zero.
    #[test]
    fn a_zero_sized_window_is_safe() {
        let buffer = Framebuffer::default();
        let zero = present_rect(0, 0, &buffer);
        assert_eq!(zero.scale, 1);
    }
}
