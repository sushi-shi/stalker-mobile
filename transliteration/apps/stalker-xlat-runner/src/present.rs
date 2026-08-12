//! Framebuffer presentation.
//!
//! The finished ARGB surface is uploaded to a wgpu texture and blitted to the
//! window with **nearest** sampling at an integer scale. That is the whole
//! presentation path: the game never learns the window size, and nothing
//! resamples art drawn for a 176x208 canvas.

use crate::framebuffer::{present_rect, present_rect_for, Framebuffer, PresentRect};

/// The blit shader: a fullscreen triangle sampling the uploaded surface.
///
/// Nearest filtering is chosen by the sampler, not here; this only maps the
/// destination rectangle onto the source.
pub const BLIT_SHADER: &str = r#"
@group(0) @binding(0) var surface_texture: texture_2d<f32>;
@group(0) @binding(1) var surface_sampler: sampler;

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

@vertex
fn vertex_main(@builtin(vertex_index) index: u32) -> VertexOutput {
    // One oversized triangle covering the viewport.
    let uv = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    var output: VertexOutput;
    output.clip_position = vec4<f32>(uv * 2.0 - 1.0, 0.0, 1.0);
    output.uv = vec2<f32>(uv.x, 1.0 - uv.y);
    return output;
}

@fragment
fn fragment_main(input: VertexOutput) -> @location(0) vec4<f32> {
    return textureSample(surface_texture, surface_sampler, input.uv);
}
"#;

/// Converts the device's packed ARGB into the RGBA byte order wgpu uploads.
///
/// The framebuffer is ARGB because that is what LCDUI's `Graphics` produces;
/// `Rgba8UnormSrgb` wants R,G,B,A in memory order, so this is a channel
/// rotation, not a colour-space change.
pub fn argb_to_rgba_bytes(pixels: &[u32], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(pixels.len() * 4);
    for pixel in pixels {
        out.push(((pixel >> 16) & 0xFF) as u8);
        out.push(((pixel >> 8) & 0xFF) as u8);
        out.push((pixel & 0xFF) as u8);
        out.push(((pixel >> 24) & 0xFF) as u8);
    }
}

/// The viewport a frame is blitted into, in physical pixels.
///
/// wgpu's viewport is unsigned, so a rect that would start off-screen (a window
/// smaller than the canvas) is clamped to the origin and cropped rather than
/// being passed a negative offset.
pub fn blit_viewport(
    window_width: u32,
    window_height: u32,
    buffer: &Framebuffer,
) -> (u32, u32, u32, u32) {
    let rect = present_rect(window_width, window_height, buffer);
    clamp_viewport(window_width, window_height, rect)
}

/// The same viewport, given the canvas size directly.
pub fn blit_viewport_for(
    window_width: u32,
    window_height: u32,
    canvas_width: u32,
    canvas_height: u32,
) -> (u32, u32, u32, u32) {
    let rect = present_rect_for(window_width, window_height, canvas_width, canvas_height);
    clamp_viewport(window_width, window_height, rect)
}

fn clamp_viewport(
    window_width: u32,
    window_height: u32,
    rect: PresentRect,
) -> (u32, u32, u32, u32) {
    let PresentRect {
        x,
        y,
        width,
        height,
        ..
    } = rect;
    let x = x.max(0) as u32;
    let y = y.max(0) as u32;
    (
        x,
        y,
        width.min(window_width.saturating_sub(x)),
        height.min(window_height.saturating_sub(y)),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn argb_becomes_rgba_in_memory_order() {
        let mut bytes = Vec::new();
        argb_to_rgba_bytes(&[0xFF_12_34_56], &mut bytes);
        assert_eq!(bytes, vec![0x12, 0x34, 0x56, 0xFF]);

        argb_to_rgba_bytes(&[0x80_00_00_FF, 0x00_FF_00_00], &mut bytes);
        assert_eq!(bytes, vec![0x00, 0x00, 0xFF, 0x80, 0xFF, 0x00, 0x00, 0x00]);
    }

    #[test]
    fn the_conversion_reuses_its_buffer() {
        let mut bytes = vec![9u8; 64];
        argb_to_rgba_bytes(&[0xFFFFFFFF], &mut bytes);
        assert_eq!(bytes.len(), 4, "cleared before writing");
    }

    /// An exactly-fitting window blits at the origin.
    #[test]
    fn an_exact_fit_starts_at_the_origin() {
        let buffer = Framebuffer::default();
        assert_eq!(blit_viewport(528, 624, &buffer), (0, 0, 528, 624));
    }

    /// A roomy window centres the scaled image.
    #[test]
    fn a_roomy_window_centres_the_image() {
        let buffer = Framebuffer::default();
        let (x, y, width, height) = blit_viewport(600, 700, &buffer);
        assert_eq!((width, height), (528, 624));
        assert_eq!(x, 36);
        assert_eq!(y, 38);
    }

    /// A window smaller than the canvas clamps to the origin and crops, rather
    /// than handing wgpu a negative offset.
    #[test]
    fn a_small_window_clamps_instead_of_going_negative() {
        let buffer = Framebuffer::default();
        let (x, y, width, height) = blit_viewport(100, 100, &buffer);
        assert_eq!((x, y), (0, 0));
        assert!(width <= 100 && height <= 100, "cropped to the window");
    }

    /// A zero-sized window produces a zero-sized viewport, not a panic.
    #[test]
    fn a_zero_sized_window_is_safe() {
        let buffer = Framebuffer::default();
        assert_eq!(blit_viewport(0, 0, &buffer), (0, 0, 0, 0));
    }

    /// The blit shader declares both stages and samples one texture.
    #[test]
    fn the_blit_shader_is_a_vertex_fragment_pair() {
        assert!(BLIT_SHADER.contains("@vertex"));
        assert!(BLIT_SHADER.contains("@fragment"));
        assert!(BLIT_SHADER.contains("textureSample"));
    }
}
