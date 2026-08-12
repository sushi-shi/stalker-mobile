//! `javax.microedition.lcdui`: the 2D surface the game draws its whole UI on.
//!
//! The original composites everything into one LCDUI surface per frame:
//!
//! ```text
//! g.fillRect(background)        // World.drawWorld
//! Graphics3D.bindTarget(g)      // the 3D scene, over the same surface
//! Hud.render()                  // 2D overlay, on top
//! ```
//!
//! So this is a software rasteriser into a single ARGB framebuffer at the
//! device's logical size (176x208 on the N70), not a GPU abstraction. Being
//! software makes it deterministic and directly golden-testable, and at this
//! resolution it is far below the cost of a frame.
//!
//! Every draw call is also *recorded*, so the ordered call sequence can be
//! compared against the recovered Java without needing the rasteriser to exist
//! on that side. See docs/PORT_PROGRESS.md.

mod graphics;
mod image;

pub use graphics::{anchor, transform, Graphics};
pub use image::{byte_array_label, crc32, Image, ImageId, ImageStore};

/// Packed ARGB pixels at the device's logical resolution.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Framebuffer {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u32>,
}

impl Framebuffer {
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            width,
            height,
            pixels: vec![0xFF00_0000; (width.max(0) * height.max(0)) as usize],
        }
    }

    #[inline]
    pub fn index(&self, x: i32, y: i32) -> Option<usize> {
        if x < 0 || y < 0 || x >= self.width || y >= self.height {
            return None;
        }
        Some((y * self.width + x) as usize)
    }

    /// A stable digest of the whole surface, for golden comparison.
    pub fn fnv1a64(&self) -> u64 {
        let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
        for pixel in &self.pixels {
            for byte in pixel.to_be_bytes() {
                hash ^= byte as u64;
                hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
        hash
    }

    /// How many pixels differ from the initial opaque black.
    pub fn painted_pixels(&self) -> usize {
        self.pixels
            .iter()
            .filter(|pixel| **pixel != 0xFF00_0000)
            .count()
    }
}

/// An axis-aligned clip rectangle in device space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipRect {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

impl ClipRect {
    pub fn new(x: i32, y: i32, width: i32, height: i32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// `clipRect` intersects rather than replaces.
    pub fn intersect(self, other: ClipRect) -> ClipRect {
        let left = self.x.max(other.x);
        let top = self.y.max(other.y);
        let right = (self.x + self.width).min(other.x + other.width);
        let bottom = (self.y + self.height).min(other.y + other.height);
        ClipRect::new(left, top, (right - left).max(0), (bottom - top).max(0))
    }

    #[inline]
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.width && y < self.y + self.height
    }

    pub fn is_empty(&self) -> bool {
        self.width <= 0 || self.height <= 0
    }
}
