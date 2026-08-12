//! `javax.microedition.m3g.Texture2D` as the rasteriser sees it.
//!
//! [`super::Texture2d`] is the *object*: it records the blend function, the two
//! wrap modes and the filters the recovered loaders set, and points at an
//! `Image2D` handle. It deliberately carries no pixels -- `Image2d` snapshots a
//! label and its dimensions, because the scene arena has no resource handle to
//! read a PNG through.
//!
//! This is the other half: a borrowed view of decoded ARGB pixels plus the
//! sampler state, which is what one fragment actually needs. The host resolves
//! an `Image2D` back to the decoded `lcdui::Image` it was built from and hands
//! the pair here.
//!
//! Semantics are JSR-184's and the corpus guards in CLAUDE.md pin which of them
//! this game reaches: **nearest** filtering at the base level, `WRAP_REPEAT` on
//! both axes, and `FUNC_MODULATE` blending. The other four blend functions are
//! implemented because they are part of the recovered contract, not because a
//! corpus material selects one.

use super::resources::texture as texture_const;

/// Decoded ARGB pixels a texture samples from.
///
/// Borrowed rather than owned: the pixels live in the LCDUI image arena for the
/// whole session, and one `Image2D` is shared by every mesh that names the same
/// PNG -- copying them per draw would copy the level's whole texture set every
/// frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureImage<'a> {
    pub pixels: &'a [u32],
    pub width: i32,
    pub height: i32,
}

impl<'a> TextureImage<'a> {
    /// Wraps a decoded ARGB surface, rejecting one whose pixel count does not
    /// match its declared size rather than sampling past the end of it.
    pub fn new(pixels: &'a [u32], width: i32, height: i32) -> Option<Self> {
        if width <= 0 || height <= 0 {
            return None;
        }
        let expected = (width as i64) * (height as i64);
        if expected != pixels.len() as i64 {
            return None;
        }
        Some(Self {
            pixels,
            width,
            height,
        })
    }
}

/// One texturing unit: the image plus the sampler state bound with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TextureUnit<'a> {
    pub image: TextureImage<'a>,
    /// `WRAP_REPEAT` (241) or `WRAP_CLAMP` (240).
    pub wrapping_s: i32,
    pub wrapping_t: i32,
    /// One of `FUNC_REPLACE`/`MODULATE`/`DECAL`/`BLEND`/`ADD`.
    pub blending: i32,
    /// `setBlendColor`, read only by `FUNC_BLEND`.
    pub blend_color: i32,
}

impl<'a> TextureUnit<'a> {
    /// A unit with JSR-184's `Texture2D` defaults: modulate, repeat, repeat.
    pub fn new(image: TextureImage<'a>) -> Self {
        Self {
            image,
            wrapping_s: texture_const::WRAP_REPEAT,
            wrapping_t: texture_const::WRAP_REPEAT,
            blending: texture_const::FUNC_MODULATE,
            blend_color: 0,
        }
    }

    /// The state one [`super::Texture2d`] carries, over the given pixels.
    pub fn from_texture2d(texture: &super::Texture2d, image: TextureImage<'a>) -> Self {
        Self {
            image,
            wrapping_s: texture.wrapping_s,
            wrapping_t: texture.wrapping_t,
            blending: texture.blending,
            blend_color: texture.blend_color,
        }
    }

    /// Samples one texel with **nearest** filtering.
    ///
    /// The arithmetic is deliberately the same as `stalker-render`'s
    /// `sample_nearest`: wrap the coordinate into the unit square, scale by the
    /// extent, and floor. Doing it in the other order (scale, floor, then wrap
    /// the texel index) is algebraically equal but not bit-equal near an exact
    /// integer, and the two rasterisers are compared byte for byte.
    ///
    /// `WRAP_CLAMP` clamps the resulting *texel index* to the last row or
    /// column. Clamping the unit coordinate alone is not enough: `1.0` scales
    /// to exactly `extent`, which would then wrap round to the first texel and
    /// make clamp indistinguishable from repeat at the seam.
    pub fn sample(&self, u: f32, v: f32) -> u32 {
        let axis = |coordinate: f32, mode: i32, extent: i32| -> i32 {
            if !coordinate.is_finite() {
                return 0;
            }
            if mode == texture_const::WRAP_CLAMP {
                let texel = (coordinate.clamp(0.0, 1.0) * extent as f32).floor();
                return (texel as i32).clamp(0, extent - 1);
            }
            let texel = (coordinate.rem_euclid(1.0) * extent as f32).floor();
            (texel as i32).rem_euclid(extent)
        };
        let x = axis(u, self.wrapping_s, self.image.width);
        let y = axis(v, self.wrapping_t, self.image.height);
        self.image.pixels[(y * self.image.width + x) as usize]
    }

    /// Combines a sampled texel with the fragment colour that reached the unit.
    ///
    /// The five JSR-184 texture blend functions, with `Cf`/`Af` the incoming
    /// fragment, `Ct`/`At` the texel and `Cc` the blend colour:
    ///
    /// | function | colour | alpha |
    /// |---|---|---|
    /// | `FUNC_REPLACE` | `Ct` | `At` |
    /// | `FUNC_MODULATE` | `Cf * Ct` | `Af * At` |
    /// | `FUNC_DECAL` | `Cf * (1 - At) + Ct * At` | `Af` |
    /// | `FUNC_BLEND` | `Cf * (1 - Ct) + Cc * Ct` | `Af * At` |
    /// | `FUNC_ADD` | `Cf + Ct` | `Af * At` |
    ///
    /// An unrecognised function modulates, which is `Texture2D`'s constructed
    /// default rather than a guess at what was meant.
    pub fn combine(&self, fragment: u32, texel: u32) -> u32 {
        let channel = |packed: u32, shift: u32| (packed >> shift) & 0xFF;
        // `round(a * b / 255)`. `a * b` is an integer and 255 is odd, so the
        // quotient is never exactly one half and the rounding has no tie case.
        let product = |a: u32, b: u32| (a * b + 127) / 255;
        let mut packed = 0u32;
        for shift in [24, 16, 8, 0] {
            let source = channel(fragment, shift);
            let sampled = channel(texel, shift);
            let alpha = channel(texel, 24);
            let value = if shift == 24 {
                match self.blending {
                    texture_const::FUNC_REPLACE => sampled,
                    texture_const::FUNC_DECAL => source,
                    _ => product(source, sampled),
                }
            } else {
                match self.blending {
                    texture_const::FUNC_REPLACE => sampled,
                    texture_const::FUNC_DECAL => {
                        product(source, 255 - alpha) + product(sampled, alpha)
                    }
                    texture_const::FUNC_BLEND => {
                        let blend = channel(self.blend_color as u32, shift);
                        product(source, 255 - sampled) + product(blend, sampled)
                    }
                    texture_const::FUNC_ADD => (source + sampled).min(255),
                    _ => product(source, sampled),
                }
            };
            packed |= value.min(255) << shift;
        }
        packed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 2x2 image: red, green / blue, white.
    const QUAD: [u32; 4] = [0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF, 0xFFFF_FFFF];

    fn quad() -> TextureImage<'static> {
        TextureImage::new(&QUAD, 2, 2).expect("a 2x2 image")
    }

    /// A surface whose pixel count contradicts its declared size is rejected
    /// rather than sampled past the end of.
    #[test]
    fn a_mismatched_surface_is_rejected() {
        assert!(TextureImage::new(&QUAD, 3, 2).is_none());
        assert!(TextureImage::new(&QUAD, 0, 0).is_none());
        assert!(TextureImage::new(&[], 1, 1).is_none());
        assert!(TextureImage::new(&QUAD, 2, 2).is_some());
    }

    /// Nearest filtering picks the texel the coordinate lands in, with `v`
    /// increasing down the image.
    #[test]
    fn nearest_sampling_picks_the_covering_texel() {
        let unit = TextureUnit::new(quad());
        assert_eq!(unit.sample(0.25, 0.25), 0xFFFF_0000, "top left");
        assert_eq!(unit.sample(0.75, 0.25), 0xFF00_FF00, "top right");
        assert_eq!(unit.sample(0.25, 0.75), 0xFF00_00FF, "bottom left");
        assert_eq!(unit.sample(0.75, 0.75), 0xFFFF_FFFF, "bottom right");
    }

    /// `WRAP_REPEAT` tiles; `WRAP_CLAMP` does not.
    #[test]
    fn the_wrap_modes_differ_outside_the_unit_square() {
        let repeat = TextureUnit::new(quad());
        assert_eq!(repeat.sample(1.25, 0.25), 0xFFFF_0000, "1.25 wraps to 0.25");
        assert_eq!(
            repeat.sample(-0.25, 0.25),
            0xFF00_FF00,
            "-0.25 wraps to .75"
        );

        let clamped = TextureUnit {
            wrapping_s: texture_const::WRAP_CLAMP,
            wrapping_t: texture_const::WRAP_CLAMP,
            ..TextureUnit::new(quad())
        };
        assert_eq!(
            clamped.sample(1.25, 0.25),
            0xFF00_FF00,
            "clamps to the last"
        );
        assert_eq!(clamped.sample(-0.25, 0.25), 0xFFFF_0000, "and to the first");
        // The exact upper edge must stay inside the image either way.
        assert_eq!(clamped.sample(1.0, 1.0), 0xFFFF_FFFF);
        assert_eq!(repeat.sample(1.0, 1.0), 0xFFFF_0000);
    }

    /// A non-finite coordinate samples texel zero instead of panicking on the
    /// cast, which is what a degenerate UV would otherwise do.
    #[test]
    fn a_non_finite_coordinate_is_safe() {
        let unit = TextureUnit::new(quad());
        assert_eq!(unit.sample(f32::NAN, 0.25), 0xFFFF_0000);
        assert_eq!(unit.sample(0.25, f32::INFINITY), 0xFFFF_0000);
    }

    /// `FUNC_MODULATE` multiplies both colour and alpha, which is the function
    /// every corpus texture uses.
    #[test]
    fn modulate_multiplies_colour_and_alpha() {
        let unit = TextureUnit::new(quad());
        assert_eq!(unit.combine(0xFFFF_FFFF, 0xFF80_4020), 0xFF80_4020);
        assert_eq!(unit.combine(0xFF80_8080, 0xFFFF_FFFF), 0xFF80_8080);
        assert_eq!(unit.combine(0xFF00_0000, 0xFFFF_FFFF), 0xFF00_0000);
        // Alpha modulates too: a half-alpha fragment through a half-alpha
        // texel is a quarter.
        assert_eq!((unit.combine(0x80FF_FFFF, 0x80FF_FFFF) >> 24) & 0xFF, 64);
    }

    /// The other four functions are distinct equations, not aliases of
    /// modulate. `FUNC_DECAL` keeps the fragment's alpha; `FUNC_REPLACE`
    /// discards the fragment entirely.
    #[test]
    fn each_texture_function_has_its_own_equation() {
        let with = |blending: i32| TextureUnit {
            blending,
            blend_color: 0x00FF_0000,
            ..TextureUnit::new(quad())
        };
        let fragment = 0x8040_4040;
        let texel = 0x80FF_FFFF;

        assert_eq!(
            with(texture_const::FUNC_REPLACE).combine(fragment, texel),
            texel
        );
        assert_eq!(
            with(texture_const::FUNC_MODULATE).combine(fragment, texel),
            0x4040_4040
        );
        // Decal keeps `Af` and mixes colour by `At` -- half way here.
        let decal = with(texture_const::FUNC_DECAL).combine(fragment, texel);
        assert_eq!((decal >> 24) & 0xFF, 0x80, "decal keeps the fragment alpha");
        assert_eq!(decal & 0xFF, 0xA0, "and mixes toward the texel by At");
        // Add saturates rather than wrapping.
        assert_eq!(
            with(texture_const::FUNC_ADD).combine(0xFF80_8080, 0xFFC0_C0C0) & 0x00FF_FFFF,
            0x00FF_FFFF
        );
        // Blend interpolates toward the blend colour by the texel value.
        let blended = with(texture_const::FUNC_BLEND).combine(0xFF00_0000, 0xFFFF_FFFF);
        assert_eq!(blended & 0x00FF_FFFF, 0x00FF_0000);

        // And an unrecognised function is the constructed default.
        assert_eq!(
            with(0).combine(fragment, texel),
            with(texture_const::FUNC_MODULATE).combine(fragment, texel)
        );
    }

    /// The sampler state comes off the `Texture2D` the loader built, so a
    /// recovered `setWrapping`/`setBlending` reaches the fragment.
    #[test]
    fn the_unit_reads_its_state_from_the_texture_object() {
        let mut texture = super::super::Texture2d::new(None);
        texture.wrapping_s = texture_const::WRAP_CLAMP;
        texture.blending = texture_const::FUNC_REPLACE;
        texture.blend_color = 0x0012_3456;
        let unit = TextureUnit::from_texture2d(&texture, quad());
        assert_eq!(unit.wrapping_s, texture_const::WRAP_CLAMP);
        assert_eq!(unit.wrapping_t, texture_const::WRAP_REPEAT);
        assert_eq!(unit.blending, texture_const::FUNC_REPLACE);
        assert_eq!(unit.blend_color, 0x0012_3456);
    }
}
