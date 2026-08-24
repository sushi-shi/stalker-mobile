//! Deterministic CPU snapshots for regression testing the shared scene model.
//!
//! This is a reference path, not the eventual Linux real-time renderer. It
//! produces the encyclopedia's preview and thumbnail images, so what it draws
//! is what a visitor sees *beside* the live museum canvas -- and it must
//! therefore reproduce `jsr184.wgsl`'s pixels without depending on a GPU or a
//! browser. `tests/differential_gpu.rs` renders both and holds them to a stated
//! tolerance; that gate is the only thing standing between the two, because a
//! WGSL fragment stage cannot be called from a CPU rasteriser.
//!
//! Coverage is **not** decided here. The viewport map, edge function,
//! degenerate and back-face tests, barycentric weights, interpolated depth,
//! depth comparison and alpha cutoff all come from
//! [`stalker_me::m3g::coverage`], which the device rasteriser calls too, so the
//! two cannot drift apart on the recovered JSR-184 rules without a test
//! failing.
//!
//! Frame *policy* is not decided here either. Which materials blend, the order
//! blended geometry draws in, how a camera-aligned sprite is placed, and which
//! room's sky is resident all come from [`stalker_scene`], which the GPU layer
//! calls too. What this file owns is the camera, the JSR-184 fixed-function
//! lighting model, texture sampling, perspective-correct attribute
//! interpolation, and the blend-mode table.

use glam::{Mat4, Vec2, Vec3, Vec4};
use rusqlite::{params, Connection};
use stalker_me::m3g::coverage::{self, CoverageRules, Triangle};
use std::collections::HashMap;
use std::fmt;
use std::path::Path;

const BACKGROUND: [u8; 4] = [2, 3, 2, 255];
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderError(String);

impl RenderError {
    fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for RenderError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for RenderError {}

impl From<rusqlite::Error> for RenderError {
    fn from(error: rusqlite::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<image::ImageError> for RenderError {
    fn from(error: image::ImageError) -> Self {
        Self(error.to_string())
    }
}

impl From<std::io::Error> for RenderError {
    fn from(error: std::io::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<stalker_scene::SceneError> for RenderError {
    fn from(error: stalker_scene::SceneError) -> Self {
        Self(error.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl Texture {
    pub fn decode(data: &[u8]) -> Result<Self, RenderError> {
        let image = image::load_from_memory(data)?.into_rgba8();
        Ok(Self {
            width: image.width(),
            height: image.height(),
            rgba: image.into_raw(),
        })
    }

    /// Decodes a catalog image blob the way the recovered runtime binds it.
    ///
    /// Mascot atlases are 8-bit palette BMPs whose palette entry 0 is a colour
    /// key rather than a drawable colour -- `t3.bmp` stores it as
    /// `(252, 2, 252)`. `stalker_formats::mascot::parse_texture` owns that rule
    /// and clears alpha on index 0; a general BMP decoder has no notion of it
    /// and hands back opaque magenta instead. A Mascot material that sets flag
    /// bit 0 asks for the alpha test, so decoding such an atlas generically
    /// leaves the test nothing to reject and paints the key colour.
    ///
    /// This is the same "Mascot first, general image second" order the exporter
    /// already uses to derive a blob's `preview.png`, which is what the browser
    /// fetches -- so routing every catalog texture through one owner is what
    /// keeps the native preview and the museum showing the same pixels.
    pub fn decode_catalog(data: &[u8]) -> Result<Self, RenderError> {
        match stalker_formats::mascot::parse_texture(data) {
            Ok(texture) => Self::from_rgba(texture.width, texture.height, texture.rgba),
            Err(_) => Self::decode(data),
        }
    }

    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Result<Self, RenderError> {
        let expected = usize::try_from(width)
            .ok()
            .and_then(|width| {
                usize::try_from(height)
                    .ok()
                    .map(|height| width * height * 4)
            })
            .ok_or_else(|| RenderError::new("texture dimensions overflow"))?;
        if width == 0 || height == 0 || rgba.len() != expected {
            return Err(RenderError::new(format!(
                "invalid {width}x{height} RGBA texture with {} bytes",
                rgba.len()
            )));
        }
        Ok(Self {
            width,
            height,
            rgba,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// The decoded RGBA bytes, in the texture's own (display-encoded) space.
    ///
    /// Exposed so the GPU differential can upload the *same* decoded bytes this
    /// renderer samples rather than decoding a second time; a second decode is
    /// exactly where the Mascot colour-key defect hid once already.
    pub fn rgba(&self) -> &[u8] {
        &self.rgba
    }

    fn texel(&self, x: i32, y: i32) -> [f32; 4] {
        let x = x.rem_euclid(self.width as i32) as usize;
        let y = y.rem_euclid(self.height as i32) as usize;
        let offset = (y * self.width as usize + x) * 4;
        std::array::from_fn(|channel| f32::from(self.rgba[offset + channel]) / 255.0)
    }

    fn sample_nearest(&self, uv: Vec2) -> [f32; 4] {
        let x = (uv.x.rem_euclid(1.0) * self.width as f32).floor() as i32;
        let y = (uv.y.rem_euclid(1.0) * self.height as f32).floor() as i32;
        self.texel(x, y)
    }

    fn sample_linear(&self, uv: Vec2) -> [f32; 4] {
        let x = uv.x.rem_euclid(1.0) * self.width as f32 - 0.5;
        let y = uv.y.rem_euclid(1.0) * self.height as f32 - 0.5;
        let x0 = x.floor() as i32;
        let y0 = y.floor() as i32;
        let tx = x - x.floor();
        let ty = y - y.floor();
        let top = mix(self.texel(x0, y0), self.texel(x0 + 1, y0), tx);
        let bottom = mix(self.texel(x0, y0 + 1), self.texel(x0 + 1, y0 + 1), tx);
        mix(top, bottom, ty)
    }
}

fn mix(first: [f32; 4], second: [f32; 4], amount: f32) -> [f32; 4] {
    std::array::from_fn(|index| first[index] * (1.0 - amount) + second[index] * amount)
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SnapshotOptions {
    pub width: u32,
    pub height: u32,
    pub yaw_radians: f32,
    pub pitch_radians: f32,
    pub distance_in_radii: f32,
    pub animation_time_ms: f32,
    /// Museum inspection override. The default remains false so deterministic
    /// reference snapshots preserve recovered game culling semantics.
    pub show_back_faces: bool,
}

impl Default for SnapshotOptions {
    fn default() -> Self {
        Self {
            width: 320,
            height: 240,
            yaw_radians: 0.75,
            pitch_radians: 0.35,
            distance_in_radii: 2.7,
            animation_time_ms: 0.0,
            show_back_faces: false,
        }
    }
}

impl SnapshotOptions {
    /// The encyclopedia fallback must match the museum's initial inspection
    /// mode. This is deliberately separate from `Default`, which preserves the
    /// recovered game's culling semantics for faithful-renderer tests.
    pub fn museum_preview() -> Self {
        Self {
            show_back_faces: true,
            ..Self::default()
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Snapshot {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    /// Which room owns each pixel, as the level partition slot that last
    /// stamped depth there; [`Snapshot::NO_SECTION`] where nothing was drawn
    /// or the scene has no rooms at all.
    ///
    /// This is what lets a caller mask one render per room after the fact —
    /// the PDA map draws only the rooms the player has stood in — without
    /// rendering the level once per room and losing the occlusion between
    /// them. It follows the depth stamp exactly, so a pixel is attributed to
    /// whatever ends up visible in it.
    pub section_ids: Vec<u16>,
    /// The view-projection this image was rendered with, column-major.
    ///
    /// It travels with the image so a caller can put a world position on the
    /// picture — the PDA map's player dot — without reconstructing the camera
    /// from the options and risking a second, drifting copy of the framing
    /// rule. [`Snapshot::project`] is that projection.
    pub view_projection: [f32; 16],
}

impl Snapshot {
    /// The [`Snapshot::section_ids`] value for a pixel no room owns.
    pub const NO_SECTION: u16 = u16::MAX;

    /// Where a world position lands on this image, in pixels.
    ///
    /// `None` when the point is behind the camera, which for an overview
    /// framing means it is not on the picture at all.
    pub fn project(
        view_projection: &[f32; 16],
        width: u32,
        height: u32,
        world: [f32; 3],
    ) -> Option<(f32, f32)> {
        stalker_scene::project_to_image(view_projection, width, height, world)
    }

    pub fn png_bytes(&self) -> Result<Vec<u8>, RenderError> {
        let image = image::RgbaImage::from_raw(self.width, self.height, self.rgba.clone())
            .ok_or_else(|| RenderError::new("snapshot RGBA storage is inconsistent"))?;
        let mut output = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image).write_to(&mut output, image::ImageFormat::Png)?;
        Ok(output.into_inner())
    }

    pub fn save_png(&self, path: &Path) -> Result<(), RenderError> {
        std::fs::write(path, self.png_bytes()?)?;
        Ok(())
    }

    /// Stable dependency-free digest used by cross-platform regression tests.
    pub fn fnv1a64(&self) -> u64 {
        self.rgba.iter().fold(0xcbf29ce484222325, |hash, byte| {
            (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
        })
    }

    pub fn foreground_pixels(&self) -> usize {
        self.rgba
            .chunks_exact(4)
            .filter(|pixel| *pixel != BACKGROUND)
            .count()
    }
}

#[derive(Debug)]
pub struct CatalogScene {
    pub scene: stalker_scene::Scene,
    pub textures: Vec<Option<Texture>>,
    pub texture_sha256: Vec<Option<String>>,
}

fn normalized_path(path: &str) -> String {
    path.trim_start_matches('/').to_lowercase()
}

/// The shared Mascot atlas and MTRA action table the recovered runtime binds to
/// a model whose entry the build's `objects` registry does not carry.
///
/// The registry maps ordinary scenery to its atlas by name; characters, the
/// weapons they carry, and the muzzle flash are bound in code instead, and they
/// are the only models with an action table at all. One owner so the exporter
/// and the renderer cannot disagree about which track drives which model.
pub fn mascot_special_binding(model_path: &str) -> Option<(&'static str, Option<&'static str>)> {
    let path = normalized_path(model_path);
    let path = path.rsplit('/').next().unwrap_or(&path);
    if path.starts_with("pers_") {
        Some(("t3.bmp", Some("anim_pers.mtra")))
    } else if path.starts_with("weap_") {
        Some(("t2.bmp", Some("anim_weap.mtra")))
    } else if path == "flash.mbac" {
        Some(("t3.bmp", Some("flash.mtra")))
    } else if path == "sky3_00.mbac" {
        // Sky3 survives in the archive but is absent from the object table.
        // `t3` supplies the containing build's atlas dimensions needed to
        // normalize its pixel UVs; `load_catalog_scene` deliberately clears
        // the material binding below because those UVs select the atlas slots
        // reused for fire and foliage, not a surviving third Mascot sky.
        Some(("t3.bmp", None))
    } else {
        None
    }
}

/// Loads one model with the texture resources visible in a specific build.
pub fn load_catalog_scene(
    database: &Path,
    model_sha256: &str,
    archive: &str,
) -> Result<CatalogScene, RenderError> {
    load_catalog_scene_with_z1_basis(database, model_sha256, archive, true)
}

/// Loads a model for composition into a recovered level. Unlike the museum
/// loader, Z1 remains in its M3G Y-up runtime basis.
pub fn load_catalog_level_scene(
    database: &Path,
    model_sha256: &str,
    archive: &str,
) -> Result<CatalogScene, RenderError> {
    load_catalog_scene_with_z1_basis(database, model_sha256, archive, false)
}

fn load_catalog_scene_with_z1_basis(
    database: &Path,
    model_sha256: &str,
    archive: &str,
    z1_presentation: bool,
) -> Result<CatalogScene, RenderError> {
    let connection =
        Connection::open_with_flags(database, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    let (model_kind, model): (String, Vec<u8>) = connection
        .query_row(
            "SELECT kind, data FROM resources WHERE sha256=? AND kind IN \
             ('custom/z1', 'model/m3g', 'model/mascot-mbac')",
            params![model_sha256],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(|error| {
            RenderError::new(format!(
                "cannot load scene resource {model_sha256} from {}: {error}",
                database.display()
            ))
        })?;
    let build_id: i64 = connection
        .query_row(
            "SELECT id FROM builds WHERE archive=?",
            params![archive],
            |row| row.get(0),
        )
        .map_err(|error| RenderError::new(format!("cannot find build {archive:?}: {error}")))?;
    let model_path: String = connection
        .query_row(
            "SELECT o.path FROM occurrences o JOIN resources r ON r.id=o.resource_id \
             WHERE o.build_id=? AND r.sha256=? ORDER BY o.path LIMIT 1",
            params![build_id, model_sha256],
            |row| row.get(0),
        )
        .map_err(|error| {
            RenderError::new(format!("cannot locate model in {archive:?}: {error}"))
        })?;
    let mut statement = connection.prepare(
        "SELECT o.path, r.sha256, r.kind, r.data FROM occurrences o \
         JOIN resources r ON r.id=o.resource_id \
         WHERE o.build_id=? ORDER BY o.path",
    )?;
    let resources = statement
        .query_map(params![build_id], |row| {
            Ok((
                normalized_path(&row.get::<_, String>(0)?),
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, Vec<u8>>(3)?,
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?
        .into_iter()
        .map(|(path, sha256, kind, data)| (path, (sha256, kind, data)))
        .collect::<HashMap<_, _>>();
    let mascot_texture = if model_kind == "model/mascot-mbac" {
        let model_path = normalized_path(&model_path);
        let special = mascot_special_binding(&model_path);
        let (texture_name, action_name) = if let Some(special) = special {
            (special.0.to_owned(), special.1)
        } else {
            let (_, kind, objects_data) = resources.get("objects").ok_or_else(|| {
                RenderError::new(format!("build {archive:?} has no objects registry"))
            })?;
            if kind != "custom/objects" {
                return Err(RenderError::new(format!(
                    "build {archive:?} objects resource has unexpected kind {kind:?}"
                )));
            }
            let objects = stalker_formats::objects::parse(objects_data)
                .map_err(|error| RenderError::new(error.to_string()))?;
            let texture = objects
                .objects
                .iter()
                .find(|object| normalized_path(&object.model) == model_path)
                .map(|object| normalized_path(&object.texture))
                .filter(|texture| texture != "*")
                .ok_or_else(|| {
                    RenderError::new(format!(
                        "build {archive:?} does not map Mascot model {model_path:?} to a texture"
                    ))
                })?;
            (texture, None)
        };
        let (_, kind, texture_data) = resources.get(&texture_name).ok_or_else(|| {
            RenderError::new(format!(
                "build {archive:?} does not contain Mascot texture {texture_name:?}"
            ))
        })?;
        if kind != "image/bmp" {
            return Err(RenderError::new(format!(
                "Mascot texture {texture_name:?} has unexpected kind {kind:?}"
            )));
        }
        let texture = stalker_formats::mascot::parse_texture(texture_data)
            .map_err(|error| RenderError::new(error.to_string()))?;
        let action_data = action_name
            .map(|name| {
                resources
                    .get(name)
                    .map(|(_, _, data)| data.as_slice())
                    .ok_or_else(|| {
                        RenderError::new(format!(
                            "build {archive:?} does not contain Mascot action {name:?}"
                        ))
                    })
            })
            .transpose()?;
        Some((texture_name, texture, action_data))
    } else {
        None
    };
    let mut scene = match model_kind.as_str() {
        "custom/z1" if z1_presentation => stalker_scene::from_z1_presentation(&model)?,
        "custom/z1" => stalker_scene::from_z1(&model)?,
        "model/m3g" => stalker_scene::from_m3g(&model)?,
        "model/mascot-mbac" => {
            let (name, texture, action) = mascot_texture
                .as_ref()
                .expect("Mascot binding is prepared for Mascot model");
            stalker_scene::from_mascot(&model, name, [texture.width, texture.height], *action)?
        }
        _ => unreachable!("catalog query limits scene kinds"),
    };
    if model_kind == "model/mascot-mbac" && normalized_path(&model_path) == "sky3_00.mbac" {
        for material in &mut scene.materials {
            material.texture = None;
        }
    }
    let mut textures = Vec::with_capacity(scene.materials.len());
    let mut texture_sha256 = Vec::with_capacity(scene.materials.len());
    for material in &scene.materials {
        if let Some(name) = &material.texture {
            let (sha256, _, data) = resources.get(&normalized_path(name)).ok_or_else(|| {
                RenderError::new(format!(
                    "build {archive:?} does not resolve texture {name:?} for {model_sha256}"
                ))
            })?;
            let texture = if model_kind == "model/mascot-mbac" {
                let texture = stalker_formats::mascot::parse_texture(data)
                    .map_err(|error| RenderError::new(error.to_string()))?;
                Texture::from_rgba(texture.width, texture.height, texture.rgba)?
            } else {
                Texture::decode(data)?
            };
            textures.push(Some(texture));
            texture_sha256.push(Some(sha256.clone()));
        } else {
            textures.push(None);
            texture_sha256.push(None);
        }
    }
    Ok(CatalogScene {
        scene,
        textures,
        texture_sha256,
    })
}

/// A vertex projected to screen space with its perspective-divided attributes.
///
/// `screen` is whatever [`coverage::project`] produced; the attributes are this
/// renderer's own, because the device rasteriser interpolates nothing but
/// vertex colour.
#[derive(Clone, Copy)]
struct ProjectedVertex {
    screen: [f32; 3],
    texcoord_over_w: Vec2,
    normal_over_w: Vec3,
    /// World position over `w`. The recovered omni and spot lights attenuate by
    /// distance from the *fragment*, so this has to be interpolated like every
    /// other varying rather than taken per primitive.
    world_over_w: Vec3,
    color_over_w: Vec4,
    reciprocal_w: f32,
}

#[allow(clippy::too_many_arguments)]
fn project(
    scene: &stalker_scene::Scene,
    primitive: &stalker_scene::Primitive,
    vertex: &stalker_scene::Vertex,
    model: Mat4,
    matrix: Mat4,
    normal_matrix: Mat4,
    options: SnapshotOptions,
) -> Option<ProjectedVertex> {
    let position = Vec3::from_array(vertex.position);
    let clip = matrix * position.extend(1.0);
    let projected =
        coverage::project(clip.to_array(), options.width as f32, options.height as f32)?;
    let reciprocal_w = projected.reciprocal_w;
    // Mascot sprite-sheet primitives walk their atlas by frame; the shared
    // scene owns which cell this clock is on, so the still cannot show a
    // different frame from the live view.
    let texcoord =
        scene.primitive_texcoord_at(primitive, vertex.texcoord, options.animation_time_ms);
    Some(ProjectedVertex {
        screen: projected.screen,
        texcoord_over_w: Vec2::from_array(texcoord) * reciprocal_w,
        normal_over_w: normal_matrix
            .transform_vector3(Vec3::from_array(vertex.normal))
            .normalize_or_zero()
            * reciprocal_w,
        world_over_w: model.transform_point3(position) * reciprocal_w,
        color_over_w: Vec4::from_array(vertex.color) * reciprocal_w,
        reciprocal_w,
    })
}

fn quantize(color: [f32; 4]) -> [u8; 4] {
    color.map(|channel| (channel.clamp(0.0, 1.0) * 255.0 + 0.5).floor() as u8)
}

fn blend(source: [f32; 4], destination: [u8; 4], mode: i8) -> [u8; 4] {
    if mode == 0 {
        return quantize(source);
    }
    let destination = destination.map(|channel| f32::from(channel) / 255.0);
    if mode == 2 {
        return quantize([
            (source[0] + destination[0]) * 0.5,
            (source[1] + destination[1]) * 0.5,
            (source[2] + destination[2]) * 0.5,
            source[3] + destination[3],
        ]);
    }
    if mode == 4 {
        return quantize(std::array::from_fn(|channel| {
            source[channel] + destination[channel]
        }));
    }
    if mode == 6 {
        return quantize([
            destination[0] - source[0],
            destination[1] - source[1],
            destination[2] - source[2],
            destination[3],
        ]);
    }
    let inverse_alpha = 1.0 - source[3];
    let mut output = [0.0; 4];
    for channel in 0..3 {
        output[channel] = if mode == 65 {
            source[channel] * source[3] + destination[channel]
        } else {
            source[channel] * source[3] + destination[channel] * inverse_alpha
        };
    }
    output[3] = source[3] + destination[3] * inverse_alpha;
    quantize(output)
}

/// The vertical axis a scene declares.
///
/// `SceneV1` states this explicitly; never infer it from a filename or a
/// `source_format` string.
fn up_vector(up_axis: stalker_scene::UpAxis) -> Vec3 {
    match up_axis {
        stalker_scene::UpAxis::Y => Vec3::Y,
        stalker_scene::UpAxis::Z => Vec3::Z,
    }
}

/// Where this renderer puts the eye, and the matrix that follows from it.
///
/// The GPU shader needs more of the camera than the matrix: omni and spot
/// lights attenuate by distance from `position`, and the transparency sort
/// orders blended draws by distance from it too. Deriving the eye a second time
/// in a caller is exactly the split-owner mistake the project forbids, so both
/// facts come out of one function and [`camera_matrix`] is a view of it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CameraPose {
    pub position: Vec3,
    pub target: Vec3,
    /// The scene's own declared vertical axis in world space, never inferred.
    pub up: Vec3,
    pub view_projection: Mat4,
}

/// The model-view-projection matrix this renderer frames a scene with.
///
/// Public so a differential test can push the *same* clip-space triangles
/// through this renderer and through the device rasteriser in `stalker-me`.
/// Without it a test would have to reimplement the camera, which is exactly the
/// kind of second copy that drifts.
pub fn camera_matrix(scene: &stalker_scene::Scene, options: SnapshotOptions) -> Mat4 {
    camera_pose(scene, options).view_projection
}

/// The complete camera this renderer frames a scene with.
pub fn camera_pose(scene: &stalker_scene::Scene, options: SnapshotOptions) -> CameraPose {
    let radius = scene.bounds.radius.max(0.0001);
    let target = Vec3::from_array(scene.bounds.center);
    let up = up_vector(scene.up_axis);
    let horizontal_forward = if up.z > 0.5 { Vec3::Y } else { Vec3::Z };
    let distance = radius * options.distance_in_radii;
    let horizontal = distance * options.pitch_radians.cos();
    let position = target
        + Vec3::X * (horizontal * options.yaw_radians.sin())
        + up * (distance * options.pitch_radians.sin())
        + horizontal_forward * (horizontal * options.yaw_radians.cos());
    let (near, far) = if up.z > 0.5 {
        let near = (radius * 0.01).max(0.000001);
        (near, (distance + radius * 12.0).max(near * 100.0))
    } else {
        // Preserve the established deterministic Z1/M3G baselines. Their CPU
        // depth buffer is f32 and does not have the browser Depth24 precision
        // failure that the interactive renderer must avoid.
        (0.01, radius * 200.0 + 100.0)
    };
    let projection = Mat4::perspective_rh(
        50.0f32.to_radians(),
        options.width as f32 / options.height as f32,
        near,
        far,
    );
    CameraPose {
        position,
        target,
        up,
        view_projection: projection * Mat4::look_at_rh(position, target, up),
    }
}

fn lighting_normal(normal: Vec3, two_sided_lighting: bool, back_facing: bool) -> Vec3 {
    if two_sided_lighting && back_facing {
        -normal
    } else {
        normal
    }
}

/// The shader's light-array bound. A scene with more resident lights than this
/// uploads a prefix, so the reference renderer must drop the same tail.
const MAX_SCENE_LIGHTS: usize = 40;

/// The accumulated fixed-function lit colour for one fragment, before the
/// clamp and before texture modulation.
///
/// This is a **second implementation** of `jsr184.wgsl`'s fragment lighting,
/// deliberately: one is WGSL and cannot be called from a CPU rasteriser, and
/// the CPU/GPU differential exists to hold the two together. Every branch here
/// mirrors a branch there --
///
/// * an `unlit` material takes its own diffuse colour whole;
/// * a scene with **no** resident lights takes the museum's neutral inspection
///   rig, which is a viewer aid for standalone catalog assets and not recovered
///   content;
/// * otherwise the recovered JSR-184 lights are accumulated: mode 128 scales
///   the material's ambient reflectance, modes 130/131 attenuate by distance
///   from the fragment with the recovered constant/linear/quadratic terms, and
///   131 additionally gates and shapes by the spot cone.
///
/// Mode 129 (`DIRECTIONAL`) is not branched on because no corpus M3G file has
/// one; it falls through to the un-attenuated directional term exactly as the
/// shader's untested path does.
fn accumulated_light(
    material: &stalker_scene::Material,
    lights: &[stalker_scene::SceneLightState],
    normal: Vec3,
    world_position: Vec3,
    fallback_light: Vec3,
) -> Vec3 {
    let diffuse_color = Vec3::new(
        material.diffuse_color[0],
        material.diffuse_color[1],
        material.diffuse_color[2],
    );
    let mut lit = Vec3::from_array(material.emissive_color);
    if material.unlit {
        return lit + diffuse_color;
    }
    if lights.is_empty() {
        let diffuse = normal.dot(fallback_light).max(0.0);
        let rim = (1.0 - normal.z.abs()).powi(2) * 0.16;
        return lit + diffuse_color * (0.2 + diffuse * 0.72 + rim);
    }
    let ambient_color = Vec3::from_array(material.ambient_color);
    for light in lights.iter().take(MAX_SCENE_LIGHTS) {
        let color = Vec3::from_array(light.color);
        if light.mode == 128 {
            lit += ambient_color * color * light.intensity;
            continue;
        }
        let mut to_light = -Vec3::from_array(light.direction);
        let mut attenuation = 1.0;
        let mut inside_spot = true;
        if light.mode == 130 || light.mode == 131 {
            let light_delta = Vec3::from_array(light.position) - world_position;
            let distance_to_light = light_delta.length();
            if distance_to_light > 0.000001 {
                to_light = light_delta / distance_to_light;
            }
            let terms = light.attenuation;
            attenuation = 1.0
                / (terms[0]
                    + terms[1] * distance_to_light
                    + terms[2] * distance_to_light * distance_to_light)
                    .max(0.000001);
            if light.mode == 131 {
                let spot_alignment =
                    (-to_light).dot(Vec3::from_array(light.direction).normalize_or_zero());
                inside_spot = spot_alignment >= light.spot_angle_degrees.to_radians().cos();
                if inside_spot {
                    attenuation *= spot_alignment.max(0.0).powf(light.spot_exponent);
                }
            }
        }
        if inside_spot {
            let diffuse = normal.dot(to_light.normalize_or_zero()).max(0.0);
            lit += diffuse_color * color * light.intensity * attenuation * diffuse;
        }
    }
    lit
}

/// Renders the scene with the museum's default material and camera semantics.
pub fn render(
    scene: &stalker_scene::Scene,
    textures: &[Option<Texture>],
    options: SnapshotOptions,
) -> Result<Snapshot, RenderError> {
    render_level(scene, textures, options, None)
}

/// What a whole-level frame needs beyond the flattened scene.
///
/// Level scope is not "the scene, drawn": every room is resident at once, each
/// lit by its own recovered lights, and exactly one room's sky is drawn -- the
/// room the eye is standing in. Those are the rules `stalker-gpu`'s
/// `FrameScope` applies to the live view, and a still that skipped them would
/// be a different picture of the same level.
#[derive(Clone, Copy)]
pub struct LevelFrame<'a> {
    pub partitions: &'a stalker_scene::compose::LevelPartitions,
    /// Per-primitive sky identity, from `AssembledLevelScene::sky_primitives`.
    pub sky_primitives: &'a [bool],
    /// The explicit override for outside-in inspection. `true` keeps the
    /// recovered residency rule, which already draws no sky from a vantage
    /// outside every room.
    pub sky_visible: bool,
    /// Forces the neutral whole-level inspection light even if the framed
    /// camera happens to fall inside a recovered room bound. Prerendered map
    /// cards use bounds with room-enclosing sky geometry removed, so their
    /// camera is an outside overview by construction even when a much larger
    /// recovered room bound still contains it.
    pub force_outside_inspection_light: bool,
    /// Which resident build of the level is being drawn. Every build repeats
    /// the same rooms at the same coordinates, so the sky must be resolved
    /// against the one the frame is actually drawing.
    pub build_slot: usize,
}

/// Renders an assembled level with each room lit by its **own** recovered
/// lights and one resident sky.
///
/// A level scene concatenates every section's lights into one list and records
/// the per-section range; the GPU binds one camera uniform per room for exactly
/// this reason. Passing the level frame here is what keeps a whole-level still
/// lit and skied the same way as the live whole-level view. `None` is a
/// standalone model, whose lights (usually none at all) apply to everything.
pub fn render_level(
    scene: &stalker_scene::Scene,
    textures: &[Option<Texture>],
    options: SnapshotOptions,
    level: Option<LevelFrame<'_>>,
) -> Result<Snapshot, RenderError> {
    let partitions = level.map(|level| level.partitions);
    if options.width == 0 || options.height == 0 {
        return Err(RenderError::new("snapshot dimensions must be non-zero"));
    }
    if textures.len() < scene.materials.len() {
        return Err(RenderError::new(format!(
            "scene has {} materials but only {} texture slots",
            scene.materials.len(),
            textures.len()
        )));
    }
    let pixel_count = usize::try_from(options.width)
        .ok()
        .and_then(|width| {
            usize::try_from(options.height)
                .ok()
                .and_then(|height| width.checked_mul(height))
        })
        .ok_or_else(|| RenderError::new("snapshot dimensions overflow"))?;
    let mut rgba = BACKGROUND.repeat(pixel_count);
    let mut depth_buffer = vec![f32::INFINITY; pixel_count];
    let mut section_ids = vec![Snapshot::NO_SECTION; pixel_count];

    let pose = camera_pose(scene, options);
    let matrix = pose.view_projection;
    let fallback_light = if pose.up.z > 0.5 {
        Vec3::new(0.35, 0.5, 0.8)
    } else {
        Vec3::new(0.35, 0.8, 0.5)
    }
    .normalize();
    let skeleton_matrices = scene.skeleton_matrices_at(options.animation_time_ms);
    // Every light is evaluated once at this frame's clock, then sliced per
    // room -- the same order the GPU's per-section camera uniforms use.
    let light_states = scene
        .lights
        .iter()
        .map(|light| light.state_at(options.animation_time_ms))
        .collect::<Vec<_>>();
    let partition_slots =
        partitions.map(|partitions| partitions.primitive_slots(scene.primitives.len()));
    let camera_section = level.and_then(|level| {
        level
            .partitions
            .sky_section_slot(level.build_slot, pose.position)
    });
    // One resident sky: the room the eye is standing in, or none at all from
    // outside every room.
    let sky_section = level.filter(|level| level.sky_visible).and(camera_section);
    let outside_level_lights = level
        .is_some_and(|level| level.force_outside_inspection_light || camera_section.is_none())
        .then(|| {
            [stalker_scene::outside_level_inspection_light().state_at(options.animation_time_ms)]
        });

    // Opaque geometry in recovered file order, then blended geometry back to
    // front, with the blended half testing depth without writing it. Both
    // rules come from `stalker-scene` so they cannot differ from the live view.
    let transforms = scene
        .primitives
        .iter()
        .map(|primitive| primitive.transform.clone())
        .collect::<Vec<_>>();
    let camera_aligned = scene
        .primitives
        .iter()
        .map(|primitive| primitive.sprite.is_some_and(|sprite| sprite.camera_aligned))
        .collect::<Vec<_>>();
    let screen_axes = stalker_scene::ScreenAxes::from_view(pose.target - pose.position, pose.up);
    let transparency = stalker_scene::TransparencyOrder::new(scene);
    let background_primitives = level.map_or(&[] as &[bool], |level| level.sky_primitives);
    let draw_order = transparency.frame_order(
        &transforms,
        &camera_aligned,
        pose.position,
        options.animation_time_ms,
        background_primitives,
    );

    for primitive_index in draw_order {
        let primitive = &scene.primitives[primitive_index];
        if !scene.primitive_visible_at(primitive, options.animation_time_ms) {
            continue;
        }
        let owning_slot = partition_slots
            .as_ref()
            .and_then(|slots| slots[primitive_index]);
        if level.is_some_and(|level| {
            level
                .sky_primitives
                .get(primitive_index)
                .copied()
                .unwrap_or(false)
        }) && sky_section.is_none_or(|resident| owning_slot != Some(resident))
        {
            continue;
        }
        let model = stalker_scene::model_matrix(
            &primitive.transform,
            options.animation_time_ms,
            camera_aligned[primitive_index].then_some(screen_axes),
        );
        let model_view_projection = matrix * model;
        let normal_matrix = model.inverse().transpose();
        let material = scene
            .materials
            .get(primitive.material_index)
            .ok_or_else(|| {
                RenderError::new(format!(
                    "primitive references missing material {}",
                    primitive.material_index
                ))
            })?;
        // A placed sky is enclosing background geometry. It remains
        // depth-tested, but never stamps the buffer: ordinary scenery drawn
        // after it must survive even when it protrudes through the sky box.
        let is_background = background_primitives
            .get(primitive_index)
            .copied()
            .unwrap_or(false);
        let writes_depth =
            stalker_scene::depth_write_enabled(material.blending_mode, is_background);
        let lights = if let Some(outside) = &outside_level_lights {
            outside.as_slice()
        } else {
            match owning_slot
                .and_then(|slot| partitions.and_then(|partitions| partitions.sections.get(slot)))
            {
                Some(partition) => &light_states[partition.light_range.clone()],
                None => light_states.as_slice(),
            }
        };
        for indices in primitive.indices.chunks_exact(3) {
            let vertices = indices
                .iter()
                .map(|index| {
                    let vertex = primitive.vertices.get(*index as usize)?;
                    let vertex = scene.deform_vertex(vertex, skeleton_matrices.as_deref());
                    project(
                        scene,
                        primitive,
                        &vertex,
                        model,
                        model_view_projection,
                        normal_matrix,
                        options,
                    )
                })
                .collect::<Option<Vec<_>>>();
            let Some(vertices) = vertices else {
                continue;
            };
            let cull_back_faces = !options.show_back_faces
                && material.cull_back_faces.unwrap_or(scene.cull_back_faces);
            let Some(triangle) = Triangle::new(
                [vertices[0].screen, vertices[1].screen, vertices[2].screen],
                cull_back_faces,
            ) else {
                continue;
            };
            let back_facing = triangle.back_facing();
            let bounds = triangle.bounds(options.width as i32, options.height as i32);

            for y in bounds.min_y..bounds.max_y {
                for x in bounds.min_x..bounds.max_x {
                    let Some(fragment) = triangle.fragment(x, y, CoverageRules::REFERENCE) else {
                        continue;
                    };
                    let barycentric = fragment.weights;
                    let depth = fragment.depth;
                    let pixel_index = y as usize * options.width as usize + x as usize;
                    if !coverage::depth_passes(depth, depth_buffer[pixel_index]) {
                        continue;
                    }
                    let reciprocal_w = barycentric
                        .iter()
                        .enumerate()
                        .map(|(index, weight)| vertices[index].reciprocal_w * weight)
                        .sum::<f32>();
                    if reciprocal_w.abs() <= f32::EPSILON {
                        continue;
                    }
                    let texcoord = barycentric
                        .iter()
                        .enumerate()
                        .map(|(index, weight)| vertices[index].texcoord_over_w * *weight)
                        .sum::<Vec2>()
                        / reciprocal_w;
                    // Deliberately **not** re-normalised. The shader normalises
                    // once per vertex and lets the rasteriser interpolate the
                    // result, and `dot` is linear, so an un-normalised
                    // interpolated normal reproduces JSR-184's per-vertex
                    // Gouraud diffuse term. Re-normalising here would be Phong
                    // shading the handset never had -- and it measurably
                    // brightened this renderer against the live view by up to
                    // 25/255 on curved Z1 surfaces.
                    let normal = barycentric
                        .iter()
                        .enumerate()
                        .map(|(index, weight)| vertices[index].normal_over_w * *weight)
                        .sum::<Vec3>()
                        / reciprocal_w;
                    let world_position = barycentric
                        .iter()
                        .enumerate()
                        .map(|(index, weight)| vertices[index].world_over_w * *weight)
                        .sum::<Vec3>()
                        / reciprocal_w;
                    let two_sided_lighting = options.show_back_faces
                        || material
                            .two_sided_lighting
                            .unwrap_or(scene.two_sided_lighting);
                    let normal = lighting_normal(normal, two_sided_lighting, back_facing);
                    // JSR-184 lighting is fixed-function OpenGL 1.3: the
                    // accumulated colour is clamped to [0, 1] *before* texture
                    // modulation, matching the transliteration's `pack_argb`.
                    // Without the clamp a room whose recovered lights sum past
                    // one multiplies every texel above its own value.
                    let lit =
                        accumulated_light(material, lights, normal, world_position, fallback_light)
                            .clamp(Vec3::ZERO, Vec3::ONE);
                    let vertex_color = barycentric
                        .iter()
                        .enumerate()
                        .map(|(index, weight)| vertices[index].color_over_w * *weight)
                        .sum::<Vec4>()
                        / reciprocal_w;
                    let sampled =
                        textures[primitive.material_index]
                            .as_ref()
                            .map_or([1.0; 4], |texture| {
                                if material.linear_filtering {
                                    texture.sample_linear(texcoord)
                                } else {
                                    texture.sample_nearest(texcoord)
                                }
                            });
                    let texture_alpha = if material.use_texture_alpha {
                        sampled[3]
                    } else {
                        1.0
                    };
                    let alpha = texture_alpha * vertex_color.w * material.diffuse_color[3];
                    // The *effective* cutoff, shared with `stalker-gpu`'s
                    // material uniform: this rasteriser writes depth for every
                    // fragment it keeps, so a `CompositingMode.ALPHA` cutout's
                    // transparent texels have to be discarded rather than
                    // composited -- blending them was already a no-op on the
                    // colour, but the depth they stamped hid whatever was
                    // behind the branches.
                    if !coverage::alpha_passes(alpha, material.effective_alpha_threshold()) {
                        continue;
                    }
                    let source = [
                        sampled[0] * vertex_color.x * lit.x,
                        sampled[1] * vertex_color.y * lit.y,
                        sampled[2] * vertex_color.z * lit.z,
                        alpha,
                    ];
                    let offset = pixel_index * 4;
                    let destination = rgba[offset..offset + 4]
                        .try_into()
                        .expect("four-byte pixel");
                    rgba[offset..offset + 4].copy_from_slice(&blend(
                        source,
                        destination,
                        material.blending_mode,
                    ));
                    // Only a `DrawClass::Blended` fragment declines to stamp
                    // depth, because it is the one class that composites with
                    // what is behind it and would erase it view-dependently.
                    // A cutout has already discarded its transparent texels
                    // above, so what is left is opaque and occludes. Depth
                    // *testing* stays on for every class.
                    if writes_depth {
                        depth_buffer[pixel_index] = depth;
                        section_ids[pixel_index] = owning_slot
                            .and_then(|slot| u16::try_from(slot).ok())
                            .unwrap_or(Snapshot::NO_SECTION);
                    }
                }
            }
        }
    }
    Ok(Snapshot {
        width: options.width,
        height: options.height,
        rgba,
        section_ids,
        view_projection: matrix.to_cols_array(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_scene::compose::{LevelPartitions, LevelSectionPartition};
    use stalker_scene::{Bounds, Material, Primitive, Scene, UpAxis, Vertex};

    fn quad(z: f32, material_index: usize, color: [f32; 4]) -> Primitive {
        let vertex = |x: f32, y: f32| Vertex {
            position: [x, y, z],
            normal: [0.0, 0.0, 1.0],
            texcoord: [0.0, 0.0],
            color,
            bone_index: None,
        };
        Primitive {
            source_user_id: None,
            material_index,
            vertices: vec![
                vertex(-1.0, -1.0),
                vertex(1.0, -1.0),
                vertex(1.0, 1.0),
                vertex(-1.0, 1.0),
            ],
            indices: vec![0, 1, 2, 0, 2, 3],
            transform: Default::default(),
            pattern_index: None,
            sprite: None,
        }
    }

    fn flat_material(blending_mode: i8) -> Material {
        Material {
            name: "flat".into(),
            texture: None,
            diffuse_color: [1.0; 4],
            ambient_color: [1.0; 3],
            emissive_color: [0.0; 3],
            unlit: true,
            linear_filtering: false,
            alpha_threshold: 0.0,
            blending_mode,
            render_flag: 0,
            cull_back_faces: Some(false),
            two_sided_lighting: Some(false),
            use_texture_alpha: false,
        }
    }

    fn two_quads(near_mode: i8) -> Scene {
        Scene {
            source_format: "depth-policy-test".into(),
            up_axis: UpAxis::Y,
            // The near quad is primitive 0, so recovered file order draws it
            // first -- the interleaving that made the defect appear.
            primitives: vec![
                quad(1.0, 0, [1.0, 0.0, 0.0, 0.25]),
                quad(-1.0, 1, [0.0, 1.0, 0.0, 1.0]),
            ],
            materials: vec![flat_material(near_mode), flat_material(0)],
            lights: Vec::new(),
            cull_back_faces: false,
            two_sided_lighting: false,
            animation_duration_ms: None,
            skeleton: None,
            bounds: Bounds {
                minimum: [-1.0, -1.0, -1.0],
                maximum: [1.0, 1.0, 1.0],
                center: [0.0; 3],
                radius: 2.0,
            },
        }
    }

    #[test]
    fn fixed_sprite_planes_keep_their_volume_in_cpu_prerenders() {
        let scene = Scene::m3g_scaled_sprite_exhibit(
            "effect.png".into(),
            65,
            stalker_scene::ScaledSprite {
                sheet_columns: 1,
                frame_count: 1,
                frame_duration_ms: 0.0,
                phase_offset_ms: 0.0,
                camera_aligned: true,
            },
        )
        .expect("crossed sprite scene");
        let texture = Texture::from_rgba(1, 1, vec![255; 4]).expect("opaque texture");
        let textures = [Some(texture.clone()), Some(texture)];
        let options = SnapshotOptions {
            width: 64,
            height: 64,
            yaw_radians: 0.0,
            pitch_radians: 0.0,
            ..SnapshotOptions::museum_preview()
        };
        let face_on = render(&scene, &textures, options).expect("face-on render");
        let diagonal = render(
            &scene,
            &textures,
            SnapshotOptions {
                yaw_radians: std::f32::consts::FRAC_PI_4,
                ..options
            },
        )
        .expect("diagonal render");

        assert_ne!(
            face_on.fnv1a64(),
            diagonal.fnv1a64(),
            "fixed crossed planes collapsed into camera-facing billboards"
        );
    }

    fn centre_pixel(snapshot: &Snapshot) -> [u8; 4] {
        let index =
            (snapshot.height as usize / 2) * snapshot.width as usize + snapshot.width as usize / 2;
        snapshot.rgba[index * 4..index * 4 + 4]
            .try_into()
            .expect("four-byte pixel")
    }

    /// One primitive whose own near face sits over its own far face, drawn
    /// once per [`stalker_scene::DrawClass`].
    ///
    /// This is the fixture the depth-write rule is actually visible in.
    /// *Between* primitives the sorted tail already draws every depth-writing
    /// draw first, so a `Blended` surface that wrongly wrote depth would still
    /// look right -- which is exactly how a version of this test built from two
    /// separate quads passed with the rule deleted. Inside one draw nothing
    /// sorts, so only the depth-write rule keeps the far face alive. That is
    /// the corpus shape too: `ForestDecors.m3g`'s tree curtain is one mesh
    /// holding many overlapping billboards.
    ///
    /// All three classes are asserted because each half holds the others
    /// honest: without the `Blended` case the rule could become a blanket
    /// "always write depth", and without the `Cutout` and `Opaque` cases it
    /// could become a blanket "never write depth".
    #[test]
    fn only_a_blended_primitive_declines_to_occlude_its_own_far_faces() {
        let options = SnapshotOptions {
            width: 32,
            height: 32,
            yaw_radians: 0.0,
            pitch_radians: 0.0,
            ..SnapshotOptions::default()
        };
        // The near face is emitted first and is 25% red; the far face behind it
        // is opaque green, so the far face's survival is legible as green.
        let scene = |blending_mode: i8| {
            let mut scene = two_quads(blending_mode);
            let near = quad(1.0, 0, [1.0, 0.0, 0.0, 0.25]);
            let far = quad(-1.0, 0, [0.0, 1.0, 0.0, 1.0]);
            let mut vertices = near.vertices;
            vertices.extend(far.vertices);
            scene.primitives = vec![Primitive {
                source_user_id: None,
                material_index: 0,
                vertices,
                indices: vec![0, 1, 2, 0, 2, 3, 4, 5, 6, 4, 6, 7],
                transform: Default::default(),
                pattern_index: None,
                sprite: None,
            }];
            scene
        };
        let textures = [None, None];
        let centre =
            |mode| centre_pixel(&render(&scene(mode), &textures, options).expect("renders"));

        // `ALPHA_ADD` (65) is genuinely order-dependent compositing, so it does
        // not stamp depth and its own far face survives.
        let blended = centre(65);
        assert!(
            blended[1] > 100,
            "a Blended near face inside one draw rejected its own far face: {blended:?}"
        );

        // `ALPHA` (64) is the cutout class: its transparent texels are
        // discarded, so what is left occludes and the far face is gone. The
        // near face is 25% alpha and above the cutout's 1/255 cutoff, so it
        // survives the discard and is the occluder.
        let cutout = centre(64);
        assert!(
            cutout[1] < 10,
            "a Cutout near face must occlude its own far face: {cutout:?}"
        );

        // And plain `REPLACE` occludes too.
        let opaque = centre(0);
        assert!(
            opaque[1] < 10 && opaque[0] > 200,
            "an Opaque near face must occlude its own far face: {opaque:?}"
        );
    }

    /// Level scope draws the sky of the room the eye is standing in, and no
    /// other room's -- the rule `stalker-gpu`'s `FrameScope` applies to the
    /// live view.
    #[test]
    fn level_scope_draws_only_the_sky_of_the_room_holding_the_eye() {
        let mut scene = two_quads(0);
        // Both primitives are skies, one per room. Room 1's sky is the
        // *nearer* of the two, so if residency stopped filtering it, it would
        // cover room 0's rather than hide behind it -- a suppression test whose
        // subject is occluded anyway proves nothing.
        let sky_primitives = [true, true];
        scene.primitives[0] = quad(-1.0, 0, [1.0, 0.0, 0.0, 1.0]);
        scene.primitives[1] = quad(0.0, 1, [0.0, 1.0, 0.0, 1.0]);
        let partitions = LevelPartitions::single_build(
            "set-0",
            vec![
                LevelSectionPartition {
                    index: 0,
                    primitive_range: 0..1,
                    light_range: 0..0,
                    bounds: Bounds {
                        minimum: [-1.0, -1.0, -1.0],
                        maximum: [1.0, 1.0, 1.0],
                        center: [0.0; 3],
                        radius: 2.0,
                    },
                    background_color: 0,
                },
                LevelSectionPartition {
                    index: 1,
                    primitive_range: 1..2,
                    light_range: 0..0,
                    bounds: Bounds {
                        minimum: [100.0, 100.0, 100.0],
                        maximum: [101.0, 101.0, 101.0],
                        center: [100.5; 3],
                        radius: 1.0,
                    },
                    background_color: 0,
                },
            ],
        );
        let frame = LevelFrame {
            partitions: &partitions,
            sky_primitives: &sky_primitives,
            sky_visible: true,
            force_outside_inspection_light: false,
            build_slot: 0,
        };
        let options = SnapshotOptions {
            width: 32,
            height: 32,
            yaw_radians: 0.0,
            pitch_radians: 0.0,
            ..SnapshotOptions::default()
        };
        let textures = [None, None];

        // A camera at 2.7 radii sits well outside both rooms: no sky at all,
        // which is the vantage the recovered fixed cameras never had.
        let outside = render_level(&scene, &textures, options, Some(frame)).expect("renders");
        assert_eq!(outside.foreground_pixels(), 0, "a sky drew from outside");

        // Standing in room 0 -- its own sky draws and room 1's does not, which
        // the colours separate: room 0's quad is red, room 1's is green. A
        // quarter of the two-unit radius puts the eye at z = 0.5, inside room
        // 0's recovered bounds and in front of both quads.
        let inside = SnapshotOptions {
            distance_in_radii: 0.25,
            ..options
        };
        let inside = render_level(&scene, &textures, inside, Some(frame)).expect("renders");
        assert!(
            inside.foreground_pixels() > 0,
            "the resident sky is missing"
        );
        assert!(
            inside
                .rgba
                .chunks_exact(4)
                .all(|pixel| pixel[1] < 10 || pixel == BACKGROUND),
            "a room the eye is not standing in contributed its sky"
        );
    }

    #[test]
    fn a_placed_sky_cannot_occlude_scenery_outside_its_box() {
        let mut scene = two_quads(0);
        // File order is deliberately hostile: the farther green scenery is
        // first, then the nearer red sky wall. Ordinary opaque rendering
        // would let that wall cover the scenery. Level background ordering
        // moves the sky first, and its disabled depth write lets the later,
        // farther scenery remain visible.
        scene.primitives[0] = quad(-1.0, 0, [0.0, 1.0, 0.0, 1.0]);
        scene.primitives[1] = quad(0.0, 1, [1.0, 0.0, 0.0, 1.0]);
        let partitions = LevelPartitions::single_build(
            "set-0",
            vec![LevelSectionPartition {
                index: 0,
                primitive_range: 0..2,
                light_range: 0..0,
                bounds: Bounds {
                    minimum: [-2.0; 3],
                    maximum: [2.0; 3],
                    center: [0.0; 3],
                    radius: 2.0,
                },
                background_color: 0,
            }],
        );
        let frame = LevelFrame {
            partitions: &partitions,
            sky_primitives: &[false, true],
            sky_visible: true,
            force_outside_inspection_light: false,
            build_slot: 0,
        };
        let snapshot = render_level(
            &scene,
            &[None, None],
            SnapshotOptions {
                width: 32,
                height: 32,
                yaw_radians: 0.0,
                pitch_radians: 0.0,
                distance_in_radii: 0.25,
                ..SnapshotOptions::default()
            },
            Some(frame),
        )
        .expect("renders");
        let centre = centre_pixel(&snapshot);
        assert!(
            centre[1] > 200 && centre[0] < 10,
            "sky wall covered the protruding scenery: {centre:?}"
        );
    }

    #[test]
    fn prerendered_level_overview_can_force_the_outside_inspection_light() {
        let mut scene = two_quads(0);
        scene.primitives.truncate(1);
        for vertex in &mut scene.primitives[0].vertices {
            vertex.color = [1.0; 4];
        }
        scene.materials.truncate(1);
        scene.materials[0].unlit = false;
        let mut zero_ambient = stalker_scene::outside_level_inspection_light();
        zero_ambient.intensity = 0.0;
        scene.lights = vec![zero_ambient];

        let partitions = LevelPartitions::single_build(
            "set-0",
            vec![LevelSectionPartition {
                index: 0,
                primitive_range: 0..1,
                light_range: 0..1,
                // Deliberately contains the camera used below. A built-map
                // card is still an outside overview when a room-enclosing sky
                // makes the recovered section bound much larger than the
                // visible, sky-free arrangement it frames.
                bounds: Bounds {
                    minimum: [-10.0; 3],
                    maximum: [10.0; 3],
                    center: [0.0; 3],
                    radius: 20.0,
                },
                background_color: 0,
            }],
        );
        let sky_primitives = [false];
        let recovered_frame = LevelFrame {
            partitions: &partitions,
            sky_primitives: &sky_primitives,
            sky_visible: false,
            force_outside_inspection_light: false,
            build_slot: 0,
        };
        let options = SnapshotOptions {
            width: 32,
            height: 32,
            yaw_radians: 0.0,
            pitch_radians: 0.0,
            distance_in_radii: 2.7,
            ..SnapshotOptions::museum_preview()
        };
        let recovered = render_level(&scene, &[None], options, Some(recovered_frame))
            .expect("recovered zero ambient renders");
        let forced = render_level(
            &scene,
            &[None],
            options,
            Some(LevelFrame {
                force_outside_inspection_light: true,
                ..recovered_frame
            }),
        )
        .expect("forced inspection ambient renders");
        let recovered_rgb = centre_pixel(&recovered)[..3]
            .iter()
            .map(|component| u16::from(*component))
            .sum::<u16>();
        let forced_rgb = centre_pixel(&forced)[..3]
            .iter()
            .map(|component| u16::from(*component))
            .sum::<u16>();
        assert!(
            forced_rgb > recovered_rgb + 500,
            "forced overview light did not brighten zero-ambient geometry: \
             recovered={recovered_rgb}, forced={forced_rgb}"
        );
    }

    #[test]
    fn repeat_sampler_wraps_and_interpolates() {
        let texture = Texture::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
        assert_eq!(
            quantize(texture.sample_linear(Vec2::new(0.25, 0.5))),
            [255, 0, 0, 255]
        );
        assert_eq!(
            quantize(texture.sample_linear(Vec2::new(1.25, 0.5))),
            [255, 0, 0, 255]
        );
        assert_eq!(
            quantize(texture.sample_linear(Vec2::new(0.5, 0.5))),
            [128, 0, 128, 255]
        );
    }

    #[test]
    fn nearest_sampler_uses_the_java_z1_filter() {
        let texture = Texture::from_rgba(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).unwrap();
        assert_eq!(
            quantize(texture.sample_nearest(Vec2::new(0.49, 0.5))),
            [255, 0, 0, 255]
        );
        assert_eq!(
            quantize(texture.sample_nearest(Vec2::new(0.5, 0.5))),
            [0, 0, 255, 255]
        );
        assert_eq!(
            quantize(texture.sample_nearest(Vec2::new(1.49, 0.5))),
            [255, 0, 0, 255]
        );
    }

    #[test]
    fn rejects_invalid_texture_storage() {
        assert!(Texture::from_rgba(2, 2, vec![0; 15]).is_err());
        assert!(Texture::from_rgba(0, 1, Vec::new()).is_err());
    }

    #[test]
    fn two_sided_lighting_flips_only_back_face_normals() {
        let normal = Vec3::new(0.0, 0.0, 1.0);
        assert_eq!(lighting_normal(normal, true, true), -normal);
        assert_eq!(lighting_normal(normal, true, false), normal);
        assert_eq!(lighting_normal(normal, false, true), normal);
    }

    #[test]
    fn mascot_blend_modes_match_vendor_equations() {
        let source = [0.4, 0.2, 0.1, 0.25];
        let destination = [51, 102, 153, 128];
        assert_eq!(blend(source, destination, 2), [77, 77, 89, 192]);
        assert_eq!(blend(source, destination, 4), [153, 153, 179, 192]);
        assert_eq!(blend(source, destination, 6), [0, 51, 128, 128]);
    }
}
