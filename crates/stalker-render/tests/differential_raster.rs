//! The same input through both software rasterisers, pixel for pixel.
//!
//! `stalker-render` and `stalker-me`'s `fill_triangle` are at genuinely
//! different levels -- one frames and shades a whole `SceneV1`, the other fills
//! one triangle with Gouraud ARGB -- so they are not merged. What they *do*
//! share is [`stalker_me::m3g::coverage`]: the viewport map, the edge function,
//! the degenerate and back-face decisions, the barycentric weights, the
//! interpolated depth, the depth comparison and the alpha cutoff.
//!
//! This test proves the sharing is real rather than nominal. It builds a scene
//! whose materials collapse the reference renderer's shading to the plain
//! vertex colour, pushes the identical clip-space triangles through both
//! rasterisers, and requires the two surfaces to be byte-identical.
//!
//! Two deliberate restrictions keep the comparison honest rather than lucky:
//!
//! * **Flat vertex colours with channels of exactly 0.0 or 1.0.** Colour
//!   *interpolation* is not shared -- the device path interpolates 8-bit
//!   channels affinely, the reference path interpolates floats
//!   perspective-correctly through a lighting model -- so demanding agreement
//!   on a gradient would be demanding that two different things be equal. With
//!   flat 0/1 channels both sides are provably exactly 0 or 255, and every
//!   *coverage* rule is still exercised. The gradient case is covered
//!   separately by `coverage_matches_even_when_shading_cannot`.
//! * **Geometry inside the frustum.** `CoverageRules::REFERENCE` clips depth to
//!   the unit NDC range and `CoverageRules::DEVICE` does not, by design; see
//!   `only_the_reference_rules_clip_depth` in the coverage unit tests.

use glam::{Mat4, Vec4};
use stalker_me::lcdui::Framebuffer;
use stalker_me::m3g::{fill_triangle, ClipVertex, DepthBuffer, RasterState};
use stalker_render::{camera_matrix, render, SnapshotOptions, Texture};
use stalker_scene::{Bounds, Material, Primitive, Scene, UpAxis, Vertex};

const WIDTH: u32 = 160;
const HEIGHT: u32 = 120;

/// A straight-on camera, so the winding of a world-space triangle in the `z=0`
/// plane maps predictably onto screen-space facing.
fn options() -> SnapshotOptions {
    SnapshotOptions {
        width: WIDTH,
        height: HEIGHT,
        yaw_radians: 0.0,
        pitch_radians: 0.0,
        ..SnapshotOptions::default()
    }
}

/// A material whose shading collapses to the vertex colour.
///
/// `unlit` pins brightness at 1.0, a black diffuse with a white emissive makes
/// the per-channel factor exactly 1.0, and with no texture and
/// `use_texture_alpha` off the sampled contribution is exactly 1.0 too. What
/// reaches the blend is therefore the interpolated vertex colour and nothing
/// else -- which is precisely what the device rasteriser writes.
fn flat_material(
    alpha_threshold: f32,
    blending_mode: i8,
    cull_back_faces: Option<bool>,
) -> Material {
    Material {
        name: "differential".to_string(),
        texture: None,
        diffuse_color: [0.0, 0.0, 0.0, 1.0],
        ambient_color: [0.0; 3],
        emissive_color: [1.0; 3],
        unlit: true,
        linear_filtering: false,
        alpha_threshold,
        blending_mode,
        render_flag: 0,
        cull_back_faces,
        two_sided_lighting: Some(false),
        use_texture_alpha: false,
    }
}

fn vertex(position: [f32; 3], color: [f32; 4]) -> Vertex {
    Vertex {
        position,
        normal: [0.0, 0.0, 1.0],
        texcoord: [0.0, 0.0],
        color,
        bone_index: None,
    }
}

/// One triangle as its own primitive, so each gets its own material.
fn primitive(material_index: usize, corners: [[f32; 3]; 3], colors: [[f32; 4]; 3]) -> Primitive {
    Primitive {
        source_user_id: None,
        material_index,
        vertices: vec![
            vertex(corners[0], colors[0]),
            vertex(corners[1], colors[1]),
            vertex(corners[2], colors[2]),
        ],
        indices: vec![0, 1, 2],
        transform: Default::default(),
        pattern_index: None,
        sprite: None,
    }
}

/// A triangle wound counter-clockwise in world `XY`, which this camera projects
/// to a negative screen area -- the front-facing sense.
fn facing(centre: [f32; 2], z: f32, size: f32) -> [[f32; 3]; 3] {
    [
        [centre[0] - size, centre[1] - size, z],
        [centre[0] + size, centre[1] - size, z],
        [centre[0], centre[1] + size, z],
    ]
}

/// The same triangle wound the other way, so it is a back face.
fn away(centre: [f32; 2], z: f32, size: f32) -> [[f32; 3]; 3] {
    let front = facing(centre, z, size);
    [front[2], front[1], front[0]]
}

const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];
const RED: [f32; 4] = [1.0, 0.0, 0.0, 1.0];
const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];
const BLUE: [f32; 4] = [0.0, 0.0, 1.0, 1.0];
const TRANSPARENT: [f32; 4] = [1.0, 1.0, 1.0, 0.0];

/// Opaque to within less than half of one 8-bit step.
///
/// This is the value that makes [`stalker_me::m3g::ALPHA_UNORM_TOLERANCE`]
/// load-bearing *for agreement*: the device path packs it to a byte, so it
/// arrives at the cutoff as exactly 255/255, while the reference path keeps it
/// in float as 0.999. Against a threshold of 255 only the tolerance lets the
/// float side through. Drop the tolerance and the two disagree on this
/// triangle, which is precisely what a differential test should notice.
const NEARLY_OPAQUE: [f32; 4] = [1.0, 1.0, 1.0, 0.999];

/// The scene both rasterisers are asked to draw.
///
/// A three-by-three grid of independent cells, one shared rule each, plus two
/// overlapping pairs for depth. Cells do not touch: adjacent triangles would
/// put fragments in the seam gap where `CoverageRules::REFERENCE` and
/// `CoverageRules::DEVICE` legitimately differ, and this test is about the
/// rules they share.
fn shared_scene() -> Scene {
    let flat = |color: [f32; 4]| [color; 3];
    const SIZE: f32 = 0.25;
    Scene {
        source_format: "differential".to_string(),
        up_axis: UpAxis::Y,
        materials: vec![
            flat_material(0.0, 0, None),        // 0: plain replace
            flat_material(0.0, 0, Some(false)), // 1: CULL_NONE
            flat_material(1.0, 0, None),        // 2: alpha cutoff at 255
            flat_material(0.0, 4, None),        // 3: additive
        ],
        primitives: vec![
            // Near first, then a farther overlapping one: the far one loses.
            primitive(0, facing([-1.10, 0.60], 0.30, SIZE), flat(WHITE)),
            primitive(0, facing([-0.98, 0.60], -0.30, SIZE), flat(RED)),
            // Far first, then a nearer overlapping one: the near one wins.
            primitive(0, facing([0.00, 0.60], -0.30, SIZE), flat(RED)),
            primitive(0, facing([0.12, 0.60], 0.30, SIZE), flat(GREEN)),
            // A back face under default culling: drawn by neither.
            primitive(0, away([1.10, 0.60], 0.0, SIZE), flat(BLUE)),
            // A back face under CULL_NONE: drawn by both.
            primitive(1, away([-1.10, -0.05], 0.0, SIZE), flat(BLUE)),
            // Fully opaque against a threshold of 255: admitted.
            primitive(2, facing([0.00, -0.05], 0.0, SIZE), flat(WHITE)),
            // Fully transparent against the same threshold: rejected.
            primitive(2, facing([1.10, -0.05], 0.0, SIZE), flat(TRANSPARENT)),
            // Additive over the background.
            primitive(3, facing([-1.10, -0.70], 0.0, SIZE), flat(RED)),
            // The half-UNORM boundary, opaque to within less than one step.
            primitive(2, facing([0.00, -0.70], 0.0, SIZE), flat(NEARLY_OPAQUE)),
            // Additive over an already-drawn surface: red plus green saturates
            // to yellow rather than replacing.
            primitive(0, facing([1.10, -0.70], 0.10, SIZE), flat(RED)),
            primitive(3, facing([1.10, -0.70], 0.30, SIZE), flat(GREEN)),
        ],
        lights: Vec::new(),
        cull_back_faces: true,
        two_sided_lighting: false,
        animation_duration_ms: None,
        skeleton: None,
        bounds: Bounds {
            minimum: [-1.3, -1.2, -0.4],
            maximum: [1.3, 1.2, 0.4],
            center: [0.0, 0.0, 0.0],
            radius: 1.0,
        },
    }
}

/// Packs a `SceneV1` colour into the device's ARGB, as the game bridge does.
fn pack_argb(color: [f32; 4]) -> u32 {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
    (channel(color[3]) << 24)
        | (channel(color[0]) << 16)
        | (channel(color[1]) << 8)
        | channel(color[2])
}

/// The raster state one `SceneV1` material implies.
///
/// This mirrors `stalker_linux::scene_bridge::raster_state_for`, which owns the
/// mapping for the game. It is restated rather than imported because
/// `stalker-render` must not depend on the Linux host; the mapping itself is
/// unit-tested where it lives.
fn raster_state(material: &Material, scene_cull: bool) -> RasterState {
    RasterState {
        cull_back_faces: material
            .cull_back_faces
            .unwrap_or(material.render_flag != 1 && scene_cull),
        depth_test: true,
        depth_write: true,
        alpha_threshold: (material.alpha_threshold.clamp(0.0, 1.0) * 255.0).round() as u8,
        blend: stalker_me::m3g::BlendMode::from_code(material.blending_mode),
    }
}

/// Draws the scene through the device rasteriser, using the reference
/// renderer's own camera so the clip-space input really is identical.
fn device_surface(scene: &Scene, options: SnapshotOptions, background: u32) -> Framebuffer {
    let mut color = Framebuffer::new(options.width as i32, options.height as i32);
    color.pixels.fill(background);
    let mut depth = DepthBuffer::new(options.width as i32, options.height as i32);
    let matrix = camera_matrix(scene, options);

    for primitive in &scene.primitives {
        let material = &scene.materials[primitive.material_index];
        let state = raster_state(material, scene.cull_back_faces);
        let model: Mat4 = primitive.transform.matrix_at(options.animation_time_ms);
        let model_view_projection = matrix * model;
        for indices in primitive.indices.chunks_exact(3) {
            let corner = |index: &u32| {
                let source = &primitive.vertices[*index as usize];
                let clip = model_view_projection
                    * Vec4::new(
                        source.position[0],
                        source.position[1],
                        source.position[2],
                        1.0,
                    );
                // `uv` is carried by `ClipVertex` because a vertex owns its
                // attributes, but no material in this scene binds a texture,
                // so the device path never samples and the value is inert.
                ClipVertex {
                    position: clip.to_array(),
                    argb: pack_argb(source.color),
                    uv: source.texcoord,
                }
            };
            fill_triangle(
                &mut color,
                &mut depth,
                &state,
                [
                    corner(&indices[0]),
                    corner(&indices[1]),
                    corner(&indices[2]),
                ],
            );
        }
    }
    color
}

/// The reference renderer's clear colour, taken from the renderer rather than
/// hardcoded, so the device surface starts from the same place.
fn background() -> ([u8; 4], u32) {
    let empty = Scene {
        primitives: Vec::new(),
        materials: Vec::new(),
        ..shared_scene()
    };
    let snapshot = render(&empty, &[], options()).expect("an empty scene renders");
    let rgba: [u8; 4] = snapshot.rgba[..4].try_into().expect("four-byte pixel");
    let argb = (u32::from(rgba[3]) << 24)
        | (u32::from(rgba[0]) << 16)
        | (u32::from(rgba[1]) << 8)
        | u32::from(rgba[2]);
    (rgba, argb)
}

fn device_rgba(pixel: u32) -> [u8; 4] {
    [
        ((pixel >> 16) & 0xFF) as u8,
        ((pixel >> 8) & 0xFF) as u8,
        (pixel & 0xFF) as u8,
        ((pixel >> 24) & 0xFF) as u8,
    ]
}

/// Every pixel the two rasterisers disagree about.
fn disagreements(reference: &[u8], device: &Framebuffer) -> Vec<(usize, [u8; 4], [u8; 4])> {
    reference
        .chunks_exact(4)
        .zip(&device.pixels)
        .enumerate()
        .filter_map(|(index, (expected, actual))| {
            let expected: [u8; 4] = expected.try_into().expect("four-byte pixel");
            let actual = device_rgba(*actual);
            (expected != actual).then_some((index, expected, actual))
        })
        .collect()
}

/// The headline claim: the same scene, both rasterisers, byte for byte.
#[test]
fn the_two_rasterisers_agree_pixel_for_pixel() {
    let scene = shared_scene();
    let (background_rgba, background_argb) = background();
    let textures = vec![None::<Texture>; scene.materials.len()];

    let reference = render(&scene, &textures, options()).expect("the scene renders");
    let device = device_surface(&scene, options(), background_argb);

    // The comparison must not be able to pass on two blank images.
    let drawn = reference
        .rgba
        .chunks_exact(4)
        .filter(|pixel| *pixel != background_rgba)
        .count();
    assert!(
        drawn > 2_000,
        "the reference renderer drew only {drawn} pixels; the scene is not exercising anything"
    );

    let differences = disagreements(&reference.rgba, &device);
    assert!(
        differences.is_empty(),
        "{} of {} pixels differ between the reference and device rasterisers; first five: {:?}",
        differences.len(),
        reference.rgba.len() / 4,
        &differences[..differences.len().min(5)]
    );
}

/// Each shared rule is actually reached by the scene above.
///
/// Without this, a future edit could quietly stop exercising culling or the
/// alpha cutoff and the pixel comparison would still pass.
#[test]
fn the_shared_scene_exercises_every_rule() {
    let scene = shared_scene();
    let (background_rgba, _) = background();
    let textures = vec![None::<Texture>; scene.materials.len()];
    let snapshot = render(&scene, &textures, options()).expect("the scene renders");

    let present = |wanted: [u8; 4]| {
        snapshot
            .rgba
            .chunks_exact(4)
            .any(|pixel| pixel == wanted.as_slice())
    };

    // Depth: the nearer surface of each overlapping pair survives.
    assert!(
        present([255, 255, 255, 255]),
        "the near white triangle drew"
    );
    assert!(present([0, 255, 0, 255]), "the near green triangle drew");
    // CULL_NONE let a back face through; default culling did not, so the only
    // blue on the surface is the CULL_NONE one.
    assert!(present([0, 0, 255, 255]), "the CULL_NONE back face drew");
    // The additive triangle saturates red over the background.
    assert!(
        present([255, background_rgba[1], background_rgba[2], 255]),
        "the additive triangle blended over the background"
    );
    // Additive over an already-drawn red surface reaches yellow.
    assert!(
        present([255, 255, 0, 255]),
        "additive green over red saturated to yellow"
    );

    // The rejected primitives really are absent: the fully transparent
    // triangle and the back face under default culling left no pixels. Both
    // would be white and blue respectively, so count where they sit.
    let cell_is_background = |centre_x: f32, centre_y: f32| {
        let matrix = camera_matrix(&scene, options());
        let clip = matrix * glam::Vec4::new(centre_x, centre_y, 0.0, 1.0);
        let ndc = clip.truncate() / clip.w;
        let x = ((ndc.x * 0.5 + 0.5) * WIDTH as f32) as usize;
        let y = ((0.5 - ndc.y * 0.5) * HEIGHT as f32) as usize;
        let offset = (y * WIDTH as usize + x) * 4;
        snapshot.rgba[offset..offset + 4] == background_rgba
    };
    assert!(
        cell_is_background(1.10, 0.55),
        "the back face under default culling must leave the surface untouched"
    );
    assert!(
        cell_is_background(1.10, -0.10),
        "the fully transparent triangle must be cut away by the threshold"
    );
}

/// JSR-184 `ALPHA_ADD` agrees between the two rasterisers, and is **not** the
/// vendor add.
///
/// `SceneV1::blending_mode` is an overloaded field. Small values are Mascot
/// vendor codes (0 replace, 2 average, 4 add, 6 subtract); 64-67 are the raw
/// JSR-184 constants, of which 65 is `ALPHA_ADD` and 68 (`REPLACE`) is
/// normalised to 0. Mode 4 and mode 65 are both "additive" in English and are
/// different equations:
///
/// - vendor 4:    `C_dst = C_src + C_dst`
/// - JSR-184 65:  `C_dst = C_src * A_src + C_dst`
///
/// The device rasteriser used to carry a single `additive: bool`, collapsing
/// the two, so every translucent additive surface came out too bright --
/// saturating to white where it should be a partial glow. It now carries a
/// `BlendMode`, and this test holds both halves of that fix: the two
/// rasterisers must agree, **and** the agreed answer must differ from what the
/// vendor add would produce. Without the second assertion the test would pass
/// again the moment someone collapsed the modes back together.
#[test]
fn alpha_add_agrees_and_is_not_the_vendor_add() {
    let translucent = [1.0, 1.0, 1.0, 0.6];
    let alpha_add = Scene {
        materials: vec![flat_material(0.0, 65, None)],
        primitives: vec![primitive(0, facing([0.0, 0.0], 0.0, 0.5), [translucent; 3])],
        ..shared_scene()
    };

    let (background_rgba, background_argb) = background();
    let reference = render(&alpha_add, &[None::<Texture>], options()).expect("the scene renders");
    let device = device_surface(&alpha_add, options(), background_argb);

    let differences = disagreements(&reference.rgba, &device);
    assert!(
        differences.is_empty(),
        "ALPHA_ADD disagrees at {} pixels, first {:?}",
        differences.len(),
        differences.first()
    );

    // The sample must land on the triangle, or "they agree" is vacuous.
    let painted = reference
        .rgba
        .chunks_exact(4)
        .position(|pixel| pixel != background_rgba);
    let painted = painted.expect("the triangle covers some pixel");
    let agreed: [u8; 4] = reference.rgba[painted * 4..painted * 4 + 4]
        .try_into()
        .expect("four-byte pixel");

    // And the agreed answer must not be the vendor add's. A 60%-alpha white
    // source saturates to white under mode 4 and does not under mode 65.
    let vendor = Scene {
        materials: vec![flat_material(0.0, 4, None)],
        primitives: vec![primitive(0, facing([0.0, 0.0], 0.0, 0.5), [translucent; 3])],
        ..shared_scene()
    };
    let vendor_reference =
        render(&vendor, &[None::<Texture>], options()).expect("the scene renders");
    let vendor_pixel: [u8; 4] = vendor_reference.rgba[painted * 4..painted * 4 + 4]
        .try_into()
        .expect("four-byte pixel");
    assert_ne!(
        agreed, vendor_pixel,
        "mode 65 produced the vendor add's answer; the alpha modulation is gone"
    );
    assert_eq!(
        vendor_pixel,
        [255, 255, 255, 255],
        "the vendor add saturates, which is what mode 65 must not do"
    );
}

/// JSR-184 `ALPHA` (64) agrees between the two rasterisers, and is **not**
/// `REPLACE`.
///
/// Mode 64 is ordinary source-alpha blending and it is what cuts this corpus's
/// foliage out: `ForestDecors.m3g`'s billboards declare it with an alpha
/// threshold of *zero*, so nothing discards their transparent texels. The
/// blend is the only thing standing between the tree and a white rectangle.
///
/// The device rasteriser used to map every code except 65 onto `Replace`, so
/// mode 64 blended nothing. This holds both halves of that fix: the two
/// rasterisers must agree, **and** the agreed answer must differ from what
/// `REPLACE` would have written.
#[test]
fn alpha_blending_agrees_and_is_not_replace() {
    let translucent = [1.0, 1.0, 1.0, 0.6];
    let alpha = Scene {
        materials: vec![flat_material(0.0, 64, None)],
        primitives: vec![primitive(0, facing([0.0, 0.0], 0.0, 0.5), [translucent; 3])],
        ..shared_scene()
    };

    let (background_rgba, background_argb) = background();
    let reference = render(&alpha, &[None::<Texture>], options()).expect("the scene renders");
    let device = device_surface(&alpha, options(), background_argb);

    let differences = disagreements(&reference.rgba, &device);
    assert!(
        differences.is_empty(),
        "ALPHA disagrees at {} pixels, first {:?}",
        differences.len(),
        differences.first()
    );

    let painted = reference
        .rgba
        .chunks_exact(4)
        .position(|pixel| pixel != background_rgba)
        .expect("the triangle covers some pixel");
    let agreed: [u8; 4] = reference.rgba[painted * 4..painted * 4 + 4]
        .try_into()
        .expect("four-byte pixel");
    assert_ne!(
        agreed,
        [255, 255, 255, 255],
        "mode 64 wrote the source unchanged; the blend is gone"
    );
    // It sits between the background and the source, which is what blending
    // means and what neither REPLACE nor either add would produce.
    for channel in 0..3 {
        assert!(
            agreed[channel] > background_rgba[channel] && agreed[channel] < 255,
            "channel {channel} is {} -- not between {} and 255",
            agreed[channel],
            background_rgba[channel]
        );
    }
}

/// Coverage agrees even where shading deliberately cannot.
///
/// With a colour gradient the two rasterisers interpolate differently on
/// purpose, so their pixel values diverge. The *set of pixels they touch* is
/// pure shared-kernel output and must still match exactly.
#[test]
fn coverage_matches_even_when_shading_cannot() {
    let mut scene = shared_scene();
    // Give every triangle three different corner colours.
    for primitive in &mut scene.primitives {
        for (vertex, color) in primitive.vertices.iter_mut().zip([RED, GREEN, BLUE]) {
            // Preserve alpha so the cutoff primitives keep testing the cutoff.
            vertex.color = [color[0], color[1], color[2], vertex.color[3]];
        }
    }

    let (background_rgba, background_argb) = background();
    let textures = vec![None::<Texture>; scene.materials.len()];
    let reference = render(&scene, &textures, options()).expect("the scene renders");
    let device = device_surface(&scene, options(), background_argb);

    let reference_touched = reference
        .rgba
        .chunks_exact(4)
        .map(|pixel| pixel != background_rgba)
        .collect::<Vec<_>>();
    let device_touched = device
        .pixels
        .iter()
        .map(|pixel| device_rgba(*pixel) != background_rgba)
        .collect::<Vec<_>>();

    let touched = reference_touched.iter().filter(|value| **value).count();
    assert!(touched > 2_000, "only {touched} pixels were touched");

    let mismatched = reference_touched
        .iter()
        .zip(&device_touched)
        .filter(|(expected, actual)| expected != actual)
        .count();
    assert_eq!(
        mismatched, 0,
        "{mismatched} pixels are covered by one rasteriser but not the other"
    );
}

/// The one place these two rasterisers are *meant* to disagree, pinned so the
/// disagreement can never become silent.
///
/// `stalker-me`'s `fill_triangle` is the recovered handset path. JSR-184 gives
/// it `CompositingMode.ALPHA` with `depth_write_enabled` true and an alpha
/// threshold of zero, so a fully transparent `ForestDecors.m3g` texel is
/// *composited* -- which changes no colour -- and then stamps depth, hiding
/// whatever is drawn behind it afterwards. That is what the original runtime
/// did, and the transliteration must keep doing it.
///
/// `stalker-render` is the museum reference renderer, and it *discards* that
/// fragment instead ([`stalker_scene::DrawClass::Cutout`]). Over a corpus with
/// no partial alpha on any `ALPHA` material the two are colour-identical
/// wherever anything is actually painted -- the difference is only which
/// surface survives behind the hole, which is exactly what a free museum camera
/// flying behind the trees is looking at.
///
/// The scene below makes that difference visible: a transparent near triangle
/// emitted first, an opaque far triangle emitted second. The museum shows the
/// far triangle; the handset path hides it. Both answers are correct for their
/// own renderer, and neither may drift into the other by accident.
#[test]
fn the_museum_reference_cuts_out_where_the_recovered_device_composites() {
    let scene = Scene {
        materials: vec![
            flat_material(0.0, 64, None), // 0: the recovered ALPHA curtain
            flat_material(0.0, 0, None),  // 1: ordinary opaque ground
        ],
        primitives: vec![
            primitive(0, facing([0.0, 0.0], 0.30, 0.5), [TRANSPARENT; 3]),
            primitive(1, facing([0.0, 0.0], -0.30, 0.5), [RED; 3]),
        ],
        ..shared_scene()
    };

    let (background_rgba, background_argb) = background();
    let reference = render(&scene, &[None::<Texture>, None], options()).expect("the scene renders");
    let device = device_surface(&scene, options(), background_argb);

    let centre = (HEIGHT as usize / 2) * WIDTH as usize + WIDTH as usize / 2;
    let museum: [u8; 4] = reference.rgba[centre * 4..centre * 4 + 4]
        .try_into()
        .expect("four-byte pixel");
    let handset = device_rgba(device.pixels[centre]);

    assert_eq!(
        museum,
        [255, 0, 0, 255],
        "the museum must show the surface behind a transparent cutout texel"
    );
    assert_eq!(
        handset, background_rgba,
        "the recovered device path must keep stamping depth from that texel"
    );

    // And the disagreement is confined to the region the cutout covers: this
    // is one named exception, not a general drift between the two renderers.
    let differences = disagreements(&reference.rgba, &device);
    assert!(
        !differences.is_empty(),
        "the exception is vacuous -- the two rasterisers already agree here"
    );
    assert!(
        differences
            .iter()
            .all(|(_, museum, handset)| *museum == [255, 0, 0, 255] && *handset == background_rgba),
        "the two rasterisers disagree somewhere other than behind the cutout"
    );
}
