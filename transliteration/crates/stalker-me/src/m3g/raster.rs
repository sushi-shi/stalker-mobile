//! The JSR-184 triangle rasteriser.
//!
//! `Graphics3D::render` resolves matrices and hands out [`Submission`]s; this
//! turns one transformed triangle into pixels. It is the deterministic CPU
//! reference: the GPU path must agree with it, and it is what makes a headless
//! frame comparable.
//!
//! Semantics follow the corpus guards recorded in CLAUDE.md -- nearest
//! filtering, depth test *and* write, back-face culling unless the material
//! says `CULL_NONE`, and an alpha threshold that tolerates half of one 8-bit
//! UNORM step.
//!
//! The geometry half -- projection, the edge function, the degenerate and
//! back-face decisions, the barycentric weights, the depth comparison and the
//! alpha cutoff -- is not implemented here. It lives in [`super::coverage`],
//! which `stalker-render` also calls, so the device path and the reference
//! renderer cannot drift apart on it silently. What stays here is what is
//! genuinely this rasteriser's own: Gouraud ARGB interpolation, texture
//! sampling through [`super::sampler`], and the device's blend modes.

use crate::lcdui::Framebuffer;

use super::coverage::{self, CoverageRules, Triangle};
use super::sampler::TextureUnit;
use super::Transform;

/// A vertex after the model-view-projection transform, before the divide.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ClipVertex {
    pub position: [f32; 4],
    pub argb: u32,
    /// Texture coordinates for unit 0, already decoded through the
    /// `VertexBuffer`'s scale and bias. Ignored when no texture is bound.
    pub uv: [f32; 2],
}

impl ClipVertex {
    /// An untextured vertex, which is what a caller with no `Texture2D` builds.
    pub fn new(position: [f32; 4], argb: u32) -> Self {
        Self {
            position,
            argb,
            uv: [0.0; 2],
        }
    }
}

/// The per-material state the rasteriser honours.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RasterState {
    /// `false` is JSR-184's `CULL_NONE`, which the corpus encodes as flag 1.
    pub cull_back_faces: bool,
    pub depth_test: bool,
    pub depth_write: bool,
    /// Source alpha below this is discarded. `0` disables the test.
    pub alpha_threshold: u8,
    /// How a fragment combines with what is already there.
    pub blend: BlendMode,
}

impl Default for RasterState {
    fn default() -> Self {
        Self {
            cull_back_faces: true,
            depth_test: true,
            depth_write: true,
            alpha_threshold: 0,
            blend: BlendMode::Replace,
        }
    }
}

/// A depth buffer paired with a framebuffer.
#[derive(Debug, Clone)]
pub struct DepthBuffer {
    pub width: i32,
    pub height: i32,
    pub depth: Vec<f32>,
}

impl DepthBuffer {
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            width,
            height,
            depth: vec![f32::INFINITY; (width.max(0) * height.max(0)) as usize],
        }
    }

    pub fn clear(&mut self) {
        self.depth.fill(f32::INFINITY);
    }
}

/// Rasterises one untextured triangle.
///
/// Returns the number of pixels written -- zero when the triangle was culled,
/// off-screen, degenerate, or entirely depth-rejected.
///
/// This is [`fill_triangle_textured`] with no texturing unit bound, which is
/// what `Appearance.setTexture(0, null)` means. It is kept as its own entry
/// point because the differential gate against `stalker-render` drives it, and
/// because a caller with no `Texture2D` should not have to say so twice.
pub fn fill_triangle(
    color: &mut Framebuffer,
    depth: &mut DepthBuffer,
    state: &RasterState,
    vertices: [ClipVertex; 3],
) -> u32 {
    fill_triangle_textured(color, depth, state, vertices, None)
}

/// Rasterises one triangle, sampling `texture` if a unit is bound.
///
/// Texture coordinates interpolate **perspective-correctly**, through `1/w` --
/// `Z1MeshLoader` sets `PolygonMode.setPerspectiveCorrectionEnable(true)` on
/// every mesh it builds, so an affine interpolation would be a different
/// renderer, not a cheaper one. Vertex colour stays affine in 8-bit channels,
/// which is what the Gouraud path has always done and what the differential
/// against `stalker-render` is calibrated on.
///
/// The order of operations is JSR-184's: interpolate, sample, run the texture
/// blend function, *then* test alpha, then blend into the framebuffer. Testing
/// alpha before the texture unit would ignore a cut-out texture's own alpha,
/// which is exactly how the foliage in this corpus is drawn.
pub fn fill_triangle_textured(
    color: &mut Framebuffer,
    depth: &mut DepthBuffer,
    state: &RasterState,
    vertices: [ClipVertex; 3],
    texture: Option<&TextureUnit<'_>>,
) -> u32 {
    let width = color.width;
    let height = color.height;
    let Some(triangle) = Triangle::setup(
        [
            vertices[0].position,
            vertices[1].position,
            vertices[2].position,
        ],
        width as f32,
        height as f32,
        state.cull_back_faces,
    ) else {
        return 0;
    };
    let bounds = triangle.bounds(width, height);
    // `Triangle::setup` already rejected any vertex at or behind the eye, so
    // every `w` here is positive and finite.
    let reciprocal_w = [
        vertices[0].position[3].recip(),
        vertices[1].position[3].recip(),
        vertices[2].position[3].recip(),
    ];
    let uv_over_w: [[f32; 2]; 3] = std::array::from_fn(|index| {
        [
            vertices[index].uv[0] * reciprocal_w[index],
            vertices[index].uv[1] * reciprocal_w[index],
        ]
    });

    let mut written = 0;
    for y in bounds.min_y..bounds.max_y {
        for x in bounds.min_x..bounds.max_x {
            let Some(fragment) = triangle.fragment(x, y, CoverageRules::DEVICE) else {
                continue;
            };
            let Some(index) = color.index(x, y) else {
                continue;
            };
            if state.depth_test && !coverage::depth_passes(fragment.depth, depth.depth[index]) {
                continue;
            }

            let mut source = blend_vertex_colors(&vertices, fragment.weights);
            if let Some(unit) = texture {
                let interpolated: f32 = fragment
                    .weights
                    .iter()
                    .enumerate()
                    .map(|(corner, weight)| reciprocal_w[corner] * weight)
                    .sum();
                if interpolated.abs() <= f32::EPSILON {
                    continue;
                }
                let coordinate = |axis: usize| -> f32 {
                    fragment
                        .weights
                        .iter()
                        .enumerate()
                        .map(|(corner, weight)| uv_over_w[corner][axis] * weight)
                        .sum::<f32>()
                        / interpolated
                };
                let texel = unit.sample(coordinate(0), coordinate(1));
                source = unit.combine(source, texel);
            }

            let alpha = ((source >> 24) & 0xFF) as u8;
            if !coverage::alpha_passes(
                f32::from(alpha) / 255.0,
                f32::from(state.alpha_threshold) / 255.0,
            ) {
                continue;
            }

            color.pixels[index] = state.blend.apply(color.pixels[index], source);
            if state.depth_write {
                depth.depth[index] = fragment.depth;
            }
            written += 1;
        }
    }
    written
}

/// Gouraud interpolation of the three vertex colours.
fn blend_vertex_colors(vertices: &[ClipVertex; 3], weights: [f32; 3]) -> u32 {
    let mut channels = [0.0f32; 4];
    for (vertex, weight) in vertices.iter().zip(weights) {
        for (channel, shift) in channels.iter_mut().zip([24, 16, 8, 0]) {
            *channel += ((vertex.argb >> shift) & 0xFF) as f32 * weight;
        }
    }
    let mut packed = 0u32;
    for (channel, shift) in channels.iter().zip([24, 16, 8, 0]) {
        packed |= (channel.round().clamp(0.0, 255.0) as u32) << shift;
    }
    packed
}

/// How a fragment combines with the destination.
///
/// This replaces an earlier `additive: bool`, which collapsed five distinct
/// equations onto one. `SceneV1::blending_mode` is an **overloaded** field:
/// small values are Mascot vendor codes (0 replace, 2 average, 4 add,
/// 6 subtract) and 64-67 are the raw JSR-184 constants. Mode 4 and mode 65 are
/// both "additive" in English and are **not** the same equation, which is the
/// distinction the boolean lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum BlendMode {
    /// The source replaces the destination. JSR-184 `REPLACE`, Mascot 0.
    #[default]
    Replace,
    /// JSR-184 `ALPHA` (64): `C_dst = C_src * A_src + C_dst * (1 - A_src)`.
    ///
    /// Ordinary source-alpha blending, and the **only** thing that cuts the
    /// foliage out in this corpus. `ForestDecors.m3g`'s billboards declare
    /// mode 64 with an alpha threshold of zero, so nothing discards their
    /// transparent texels: what makes the tree a tree rather than a white
    /// rectangle is that a texel with `A_src = 0` contributes nothing and
    /// leaves the sky behind it intact.
    Alpha,
    /// Mascot's vendor "add" (4): `C_dst = C_src + C_dst`, unmodulated.
    Add,
    /// JSR-184 `ALPHA_ADD` (65): `C_dst = C_src * A_src + C_dst`.
    ///
    /// The source is modulated by **its own alpha** before the add, so a
    /// translucent additive surface contributes proportionally. Adding the
    /// unmodulated source instead makes every such surface too bright --
    /// saturating to white where it should be a partial glow.
    AlphaAdd,
}

impl BlendMode {
    /// The recovered code for this mode, as `SceneV1::blending_mode` stores it.
    pub fn code(self) -> i8 {
        match self {
            BlendMode::Replace => 0,
            BlendMode::Alpha => 64,
            BlendMode::Add => 4,
            BlendMode::AlphaAdd => 65,
        }
    }

    /// Reads a `SceneV1::blending_mode`. An unrecognised code is `Replace`,
    /// which is JSR-184's default, rather than a guess at what was meant.
    ///
    /// `68` is JSR-184's own `REPLACE` and normalises to `0`, which is how
    /// `SceneV1` stores it.
    pub fn from_code(code: i8) -> Self {
        match code {
            4 => BlendMode::Add,
            64 => BlendMode::Alpha,
            65 => BlendMode::AlphaAdd,
            _ => BlendMode::Replace,
        }
    }

    /// Combines one fragment with the destination.
    ///
    /// Computed in floating point and rounded once at the end, matching
    /// `stalker-render`'s reference equations exactly -- the two rasterisers
    /// are compared byte for byte, so the rounding is part of the contract.
    pub fn apply(self, destination: u32, source: u32) -> u32 {
        match self {
            BlendMode::Replace => source,
            BlendMode::Alpha => {
                let channel = |packed: u32, shift: u32| ((packed >> shift) & 0xFF) as f32 / 255.0;
                let source_alpha = channel(source, 24);
                let inverse = 1.0 - source_alpha;
                let quantize = |value: f32| ((value.clamp(0.0, 1.0) * 255.0 + 0.5).floor()) as u32;
                let mut packed = quantize(source_alpha + channel(destination, 24) * inverse) << 24;
                for shift in [16, 8, 0] {
                    let value = channel(source, shift) * source_alpha
                        + channel(destination, shift) * inverse;
                    packed |= quantize(value) << shift;
                }
                packed
            }
            BlendMode::Add => {
                let mut packed = 0u32;
                for shift in [24, 16, 8, 0] {
                    let sum = ((destination >> shift) & 0xFF) + ((source >> shift) & 0xFF);
                    packed |= sum.min(255) << shift;
                }
                packed
            }
            BlendMode::AlphaAdd => {
                let channel = |packed: u32, shift: u32| ((packed >> shift) & 0xFF) as f32 / 255.0;
                let source_alpha = channel(source, 24);
                let quantize = |value: f32| ((value.clamp(0.0, 1.0) * 255.0 + 0.5).floor()) as u32;
                let mut packed =
                    quantize(source_alpha + channel(destination, 24) * (1.0 - source_alpha)) << 24;
                for shift in [16, 8, 0] {
                    let value = channel(source, shift) * source_alpha + channel(destination, shift);
                    packed |= quantize(value) << shift;
                }
                packed
            }
        }
    }
}

/// Transforms a model-space position by an MVP matrix into clip space.
pub fn transform_vertex(mvp: &Transform, position: [f32; 3], argb: u32) -> ClipVertex {
    ClipVertex::new(
        mvp.transform_point([position[0], position[1], position[2], 1.0]),
        argb,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn surfaces() -> (Framebuffer, DepthBuffer) {
        (Framebuffer::new(8, 8), DepthBuffer::new(8, 8))
    }

    /// A vertex is placed at the given clip coordinates directly.
    fn at(x: f32, y: f32, z: f32, argb: u32) -> ClipVertex {
        ClipVertex::new([x, y, z, 1.0], argb)
    }

    /// The same, carrying a texture coordinate.
    fn at_uv(x: f32, y: f32, argb: u32, uv: [f32; 2]) -> ClipVertex {
        ClipVertex {
            position: [x, y, 0.0, 1.0],
            argb,
            uv,
        }
    }

    /// A front-facing triangle covering the surface fills pixels.
    #[test]
    fn a_front_facing_triangle_writes_pixels() {
        let (mut color, mut depth) = surfaces();
        let written = fill_triangle(
            &mut color,
            &mut depth,
            &RasterState::default(),
            [
                at(-1.0, -1.0, 0.0, 0xFFFF_0000),
                at(1.0, -1.0, 0.0, 0xFFFF_0000),
                at(0.0, 1.0, 0.0, 0xFFFF_0000),
            ],
        );
        assert!(written > 0, "the triangle covered pixels");
        assert!(color.pixels.contains(&0xFFFF_0000));
    }

    /// Reversing the winding culls it, and `CULL_NONE` lets it through.
    #[test]
    fn winding_decides_culling_unless_cull_none() {
        let reversed = [
            at(0.0, 1.0, 0.0, 0xFFFF_0000),
            at(1.0, -1.0, 0.0, 0xFFFF_0000),
            at(-1.0, -1.0, 0.0, 0xFFFF_0000),
        ];

        let (mut color, mut depth) = surfaces();
        let culled = fill_triangle(&mut color, &mut depth, &RasterState::default(), reversed);

        let (mut color, mut depth) = surfaces();
        let kept = fill_triangle(
            &mut color,
            &mut depth,
            &RasterState {
                cull_back_faces: false,
                ..Default::default()
            },
            reversed,
        );

        assert_eq!(culled, 0, "back face culled");
        assert!(kept > 0, "CULL_NONE keeps it");
    }

    /// A nearer triangle wins the depth test; a farther one loses.
    #[test]
    fn the_nearer_surface_wins() {
        let (mut color, mut depth) = surfaces();
        let near = [
            at(-1.0, -1.0, -0.5, 0xFF00_FF00),
            at(1.0, -1.0, -0.5, 0xFF00_FF00),
            at(0.0, 1.0, -0.5, 0xFF00_FF00),
        ];
        let far = [
            at(-1.0, -1.0, 0.5, 0xFF00_00FF),
            at(1.0, -1.0, 0.5, 0xFF00_00FF),
            at(0.0, 1.0, 0.5, 0xFF00_00FF),
        ];
        fill_triangle(&mut color, &mut depth, &RasterState::default(), near);
        let overdrawn = fill_triangle(&mut color, &mut depth, &RasterState::default(), far);
        assert_eq!(overdrawn, 0, "the far triangle is entirely rejected");
        assert!(color.pixels.contains(&0xFF00_FF00));
        assert!(!color.pixels.contains(&0xFF00_00FF));

        // Drawn the other way round, the near one overwrites.
        let (mut color, mut depth) = surfaces();
        fill_triangle(&mut color, &mut depth, &RasterState::default(), far);
        let written = fill_triangle(&mut color, &mut depth, &RasterState::default(), near);
        assert!(written > 0);
        assert!(color.pixels.contains(&0xFF00_FF00));
    }

    /// Depth writes can be disabled without disabling the test.
    #[test]
    fn depth_write_is_separable_from_depth_test() {
        let (mut color, mut depth) = surfaces();
        let triangle = [
            at(-1.0, -1.0, 0.0, 0xFFFF_FFFF),
            at(1.0, -1.0, 0.0, 0xFFFF_FFFF),
            at(0.0, 1.0, 0.0, 0xFFFF_FFFF),
        ];
        fill_triangle(
            &mut color,
            &mut depth,
            &RasterState {
                depth_write: false,
                ..Default::default()
            },
            triangle,
        );
        assert!(
            depth.depth.iter().all(|value| value.is_infinite()),
            "nothing was written to depth"
        );
    }

    /// The alpha threshold tolerates half a UNORM step -- 255 passes 255.
    #[test]
    fn a_full_alpha_passes_a_full_threshold() {
        let opaque = [
            at(-1.0, -1.0, 0.0, 0xFFFF_FFFF),
            at(1.0, -1.0, 0.0, 0xFFFF_FFFF),
            at(0.0, 1.0, 0.0, 0xFFFF_FFFF),
        ];
        let (mut color, mut depth) = surfaces();
        let written = fill_triangle(
            &mut color,
            &mut depth,
            &RasterState {
                alpha_threshold: 255,
                ..Default::default()
            },
            opaque,
        );
        assert!(written > 0, "decoded 255 must pass a threshold of 255");

        // And one step below must not.
        let almost = [
            at(-1.0, -1.0, 0.0, 0xFEFF_FFFF),
            at(1.0, -1.0, 0.0, 0xFEFF_FFFF),
            at(0.0, 1.0, 0.0, 0xFEFF_FFFF),
        ];
        let (mut color, mut depth) = surfaces();
        let rejected = fill_triangle(
            &mut color,
            &mut depth,
            &RasterState {
                alpha_threshold: 255,
                ..Default::default()
            },
            almost,
        );
        assert_eq!(rejected, 0, "decoded 254 must not sneak through");
    }

    /// Mascot's vendor add saturates rather than wrapping.
    #[test]
    fn vendor_add_saturates() {
        let add = BlendMode::Add;
        assert_eq!(add.apply(0x8080_8080, 0x8080_8080), 0xFFFF_FFFF);
        assert_eq!(add.apply(0x0000_0000, 0x1020_3040), 0x1020_3040);
        assert_eq!(add.apply(0xFFFF_FFFF, 0xFFFF_FFFF), 0xFFFF_FFFF);
    }

    /// JSR-184 `ALPHA_ADD` modulates the source by its own alpha first.
    ///
    /// This is the whole difference from the vendor add, and getting it wrong
    /// makes every translucent additive surface too bright. A 60%-alpha white
    /// source over black contributes 60% of itself, not all of it.
    #[test]
    fn alpha_add_modulates_the_source_by_its_own_alpha() {
        let alpha_add = BlendMode::AlphaAdd;
        // 0x99 is 153/255 = 0.6.
        let source = 0x9900_0000 | 0x00FF_FFFF;
        let over_black = alpha_add.apply(0xFF00_0000, source);
        for shift in [16, 8, 0] {
            let channel = (over_black >> shift) & 0xFF;
            assert_eq!(channel, 153, "0.6 * 255 rounds to 153, not 255");
        }

        // The unmodulated add would saturate instead, which is the defect.
        assert_eq!(
            (BlendMode::Add.apply(0xFF00_0000, source) >> 16) & 0xFF,
            255
        );

        // A fully opaque source is the same under both.
        let opaque = 0xFFFF_FFFF;
        assert_eq!(
            alpha_add.apply(0xFF00_0000, opaque) & 0x00FF_FFFF,
            BlendMode::Add.apply(0xFF00_0000, opaque) & 0x00FF_FFFF
        );
    }

    /// The codes are the recovered ones, and an unknown code is JSR-184's
    /// default rather than a guess.
    #[test]
    fn blend_codes_round_trip() {
        for mode in [
            BlendMode::Replace,
            BlendMode::Alpha,
            BlendMode::Add,
            BlendMode::AlphaAdd,
        ] {
            assert_eq!(BlendMode::from_code(mode.code()), mode);
        }
        assert_eq!(BlendMode::from_code(2), BlendMode::Replace);
        assert_eq!(BlendMode::from_code(6), BlendMode::Replace);
        // JSR-184's own REPLACE constant.
        assert_eq!(BlendMode::from_code(68), BlendMode::Replace);
    }

    /// JSR-184 `ALPHA` leaves the destination alone where the source is fully
    /// transparent, and replaces it where the source is opaque.
    ///
    /// This is what cuts the foliage out: `ForestDecors.m3g`'s billboards
    /// declare mode 64 with a zero alpha threshold, so nothing *discards* the
    /// transparent texels -- the blend has to.
    #[test]
    fn alpha_blending_is_what_cuts_a_cut_out_out() {
        let alpha = BlendMode::Alpha;
        let sky = 0xFF4A_749F;
        assert_eq!(
            alpha.apply(sky, 0x00FF_FFFF),
            sky,
            "a fully transparent source leaves the sky behind it"
        );
        assert_eq!(
            alpha.apply(sky, 0xFF12_3456),
            0xFF12_3456,
            "and a fully opaque one replaces it"
        );
        // Half way is half way, per channel.
        let half = alpha.apply(0xFF00_0000, 0x80FF_FFFF);
        for shift in [16, 8, 0] {
            assert_eq!((half >> shift) & 0xFF, 128);
        }

        // Replace would have painted the transparent texel's white instead,
        // which is exactly the defect this mode exists to avoid.
        assert_eq!(BlendMode::Replace.apply(sky, 0x00FF_FFFF), 0x00FF_FFFF);
    }

    /// A vertex behind the eye rejects the whole triangle rather than wrapping.
    #[test]
    fn a_vertex_behind_the_eye_rejects_the_triangle() {
        let (mut color, mut depth) = surfaces();
        let straddling = [
            ClipVertex::new([-1.0, -1.0, 0.0, -1.0], 0xFFFF_FFFF),
            at(1.0, -1.0, 0.0, 0xFFFF_FFFF),
            at(0.0, 1.0, 0.0, 0xFFFF_FFFF),
        ];
        assert_eq!(
            fill_triangle(&mut color, &mut depth, &RasterState::default(), straddling),
            0
        );
    }

    /// A degenerate triangle is rejected without dividing by zero.
    #[test]
    fn a_degenerate_triangle_is_safe() {
        let (mut color, mut depth) = surfaces();
        let collinear = [
            at(-1.0, 0.0, 0.0, 0xFFFF_FFFF),
            at(0.0, 0.0, 0.0, 0xFFFF_FFFF),
            at(1.0, 0.0, 0.0, 0xFFFF_FFFF),
        ];
        assert_eq!(
            fill_triangle(&mut color, &mut depth, &RasterState::default(), collinear),
            0
        );
    }

    /// A triangle entirely off-screen writes nothing.
    #[test]
    fn an_offscreen_triangle_writes_nothing() {
        let (mut color, mut depth) = surfaces();
        let away = [
            at(5.0, 5.0, 0.0, 0xFFFF_FFFF),
            at(6.0, 5.0, 0.0, 0xFFFF_FFFF),
            at(5.5, 6.0, 0.0, 0xFFFF_FFFF),
        ];
        assert_eq!(
            fill_triangle(&mut color, &mut depth, &RasterState::default(), away),
            0
        );
    }

    /// Vertex colours interpolate across the surface.
    #[test]
    fn vertex_colours_interpolate() {
        let corners = blend_vertex_colors(
            &[
                at(0.0, 0.0, 0.0, 0xFFFF_0000),
                at(0.0, 0.0, 0.0, 0xFF00_FF00),
                at(0.0, 0.0, 0.0, 0xFF00_00FF),
            ],
            [1.0, 0.0, 0.0],
        );
        assert_eq!(corners, 0xFFFF_0000, "a corner takes its own colour");

        let centre = blend_vertex_colors(
            &[
                at(0.0, 0.0, 0.0, 0xFF00_0000),
                at(0.0, 0.0, 0.0, 0xFF00_0000),
                at(0.0, 0.0, 0.0, 0xFFFF_0000),
            ],
            [0.5, 0.5, 0.0],
        );
        assert_eq!(centre, 0xFF00_0000);
    }

    /// A four-quadrant texture, so which texel a fragment sampled is legible
    /// from the pixel it wrote.
    const QUADRANTS: [u32; 4] = [0xFFFF_0000, 0xFF00_FF00, 0xFF00_00FF, 0xFFFF_FF00];

    fn quadrants() -> TextureUnit<'static> {
        TextureUnit::new(
            super::super::sampler::TextureImage::new(&QUADRANTS, 2, 2).expect("a 2x2 image"),
        )
    }

    /// A screen-filling quad, wound front-facing, with UVs across the whole
    /// texture. Two triangles, so the quad really is covered.
    fn textured_quad() -> [[ClipVertex; 3]; 2] {
        let white = 0xFFFF_FFFF;
        let top_left = at_uv(-1.0, 1.0, white, [0.0, 0.0]);
        let top_right = at_uv(1.0, 1.0, white, [1.0, 0.0]);
        let bottom_left = at_uv(-1.0, -1.0, white, [0.0, 1.0]);
        let bottom_right = at_uv(1.0, -1.0, white, [1.0, 1.0]);
        [
            [bottom_left, bottom_right, top_left],
            [top_left, bottom_right, top_right],
        ]
    }

    /// The texel a fragment writes depends on **where** it is.
    ///
    /// This is the assertion a lookup returning a constant colour cannot pass:
    /// all four quadrants must appear, each in its own corner, and `v` must
    /// increase downward so the image is not vertically mirrored.
    #[test]
    fn texturing_samples_a_different_texel_per_quadrant() {
        let (mut color, mut depth) = surfaces();
        let unit = quadrants();
        for triangle in textured_quad() {
            fill_triangle_textured(
                &mut color,
                &mut depth,
                &RasterState::default(),
                triangle,
                Some(&unit),
            );
        }

        let at_pixel = |x: i32, y: i32| color.pixels[color.index(x, y).expect("on surface")];
        assert_eq!(at_pixel(1, 1), QUADRANTS[0], "top left is texel (0, 0)");
        assert_eq!(at_pixel(6, 1), QUADRANTS[1], "top right is texel (1, 0)");
        assert_eq!(at_pixel(1, 6), QUADRANTS[2], "bottom left is texel (0, 1)");
        assert_eq!(at_pixel(6, 6), QUADRANTS[3], "bottom right is texel (1, 1)");

        // And the untextured entry point on the same geometry is flat white,
        // so the four colours above came from the sampler and nowhere else.
        let (mut plain, mut plain_depth) = surfaces();
        for triangle in textured_quad() {
            fill_triangle(
                &mut plain,
                &mut plain_depth,
                &RasterState::default(),
                triangle,
            );
        }
        assert!(plain.pixels.iter().all(|pixel| *pixel == 0xFFFF_FFFF));
    }

    /// `FUNC_MODULATE` multiplies the interpolated vertex colour into the
    /// texel, so a half-bright fragment halves every sampled channel.
    #[test]
    fn the_texture_modulates_the_vertex_colour() {
        let (mut color, mut depth) = surfaces();
        let unit = quadrants();
        let half = 0xFF80_8080;
        let corners = [
            at_uv(-1.0, -1.0, half, [0.0, 1.0]),
            at_uv(1.0, -1.0, half, [1.0, 1.0]),
            at_uv(-1.0, 1.0, half, [0.0, 0.0]),
        ];
        fill_triangle_textured(
            &mut color,
            &mut depth,
            &RasterState::default(),
            corners,
            Some(&unit),
        );
        // 0xFF0000 modulated by 0x808080 is 0x800000, not 0xFF0000.
        assert!(
            color.pixels.contains(&0xFF80_0000),
            "the red texel was modulated to half brightness"
        );
        assert!(
            !color.pixels.contains(&0xFFFF_0000),
            "an unmodulated texel reached the surface"
        );
    }

    /// The texel's alpha reaches the cutoff.
    ///
    /// This is how the corpus draws cut-out foliage: an opaque vertex colour
    /// over a texture whose transparent texels must be discarded. Testing
    /// alpha before the texture unit would draw them.
    #[test]
    fn a_transparent_texel_is_cut_away() {
        const HALF_TRANSPARENT: [u32; 2] = [0x00FF_FFFF, 0xFFFF_FFFF];
        let unit = TextureUnit::new(
            super::super::sampler::TextureImage::new(&HALF_TRANSPARENT, 2, 1).expect("a 2x1 image"),
        );
        let state = RasterState {
            alpha_threshold: 128,
            ..Default::default()
        };
        let (mut color, mut depth) = surfaces();
        let mut written = 0;
        for triangle in textured_quad() {
            written +=
                fill_triangle_textured(&mut color, &mut depth, &state, triangle, Some(&unit));
        }
        assert!(written > 0, "the opaque half drew");
        let left = color.pixels[color.index(1, 4).expect("on surface")];
        let right = color.pixels[color.index(6, 4).expect("on surface")];
        assert_eq!(left, 0xFF00_0000, "the transparent texel was discarded");
        assert_eq!(right, 0xFFFF_FFFF, "the opaque texel drew");
    }

    /// Texture coordinates interpolate through `1/w`, not affinely.
    ///
    /// A quad seen edge-on has one far edge and one near edge. Under affine
    /// interpolation the midpoint of the screen-space span carries `u = 0.5`;
    /// under perspective correction it carries markedly less, because the near
    /// half of the surface occupies more of the screen. The recovered
    /// `PolygonMode.setPerspectiveCorrectionEnable(true)` is what asks for the
    /// second.
    #[test]
    fn texture_coordinates_are_perspective_correct() {
        // A 16-texel ramp along `u`, so the sampled colour reports which
        // sixteenth of the surface a fragment landed on.
        let ramp: Vec<u32> = (0..16u32).map(|step| 0xFF00_0000 | (step << 4)).collect();
        let unit = TextureUnit::new(
            super::super::sampler::TextureImage::new(&ramp, 16, 1).expect("a 16x1 image"),
        );

        // Left edge at w = 1, right edge at w = 8: the surface recedes to the
        // right. Clip x is scaled by w so the projected quad still spans the
        // whole viewport.
        let vertex = |ndc_x: f32, ndc_y: f32, w: f32, u: f32| ClipVertex {
            position: [ndc_x * w, ndc_y * w, 0.0, w],
            argb: 0xFFFF_FFFF,
            uv: [u, 0.5],
        };
        let bottom_left = vertex(-1.0, -1.0, 1.0, 0.0);
        let bottom_right = vertex(1.0, -1.0, 8.0, 1.0);
        let top_left = vertex(-1.0, 1.0, 1.0, 0.0);
        let top_right = vertex(1.0, 1.0, 8.0, 1.0);
        let mut color = Framebuffer::new(64, 8);
        let mut depth = DepthBuffer::new(64, 8);
        for corners in [
            [bottom_left, bottom_right, top_left],
            [top_left, bottom_right, top_right],
        ] {
            fill_triangle_textured(
                &mut color,
                &mut depth,
                &RasterState::default(),
                corners,
                Some(&unit),
            );
        }

        let step_at = |x: i32| -> u32 {
            let pixel = color.pixels[color.index(x, 6).expect("on surface")];
            (pixel & 0xFF) >> 4
        };
        let middle = step_at(31);
        assert!(
            middle < 6,
            "the midpoint sampled step {middle}; affine interpolation would put it near 8"
        );
        // The far end still reaches the end of the ramp, so the coordinate is
        // compressed toward the horizon rather than merely scaled down.
        assert!(step_at(62) >= 13, "the far edge reaches the ramp's end");
        // And it is monotonic left to right.
        assert!(step_at(10) <= step_at(31) && step_at(31) <= step_at(52));
    }

    /// The rasterised output is deterministic -- the same input digests the
    /// same, which is what makes a headless frame comparable.
    #[test]
    fn rasterisation_is_deterministic() {
        let triangle = [
            at(-1.0, -1.0, 0.0, 0xFF12_3456),
            at(1.0, -1.0, 0.0, 0xFF65_4321),
            at(0.0, 1.0, 0.0, 0xFFAB_CDEF),
        ];
        let digest = || {
            let (mut color, mut depth) = surfaces();
            fill_triangle(&mut color, &mut depth, &RasterState::default(), triangle);
            color.fnv1a64()
        };
        assert_eq!(digest(), digest());
    }
}
