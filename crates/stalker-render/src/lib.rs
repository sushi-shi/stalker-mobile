//! Deterministic CPU snapshots for regression testing the shared scene model.
//!
//! This is a reference path, not the eventual Linux real-time renderer. It
//! deliberately mirrors the museum shader's default camera, lighting, repeat
//! sampler, alpha threshold, blend selection, depth writes, and mesh-wide
//! culling without depending on a particular GPU or browser.
//!
//! Coverage is **not** decided here. The viewport map, edge function,
//! degenerate and back-face tests, barycentric weights, interpolated depth,
//! depth comparison and alpha cutoff all come from
//! [`stalker_me::m3g::coverage`], which the device rasteriser calls too, so the
//! two cannot drift apart on the recovered JSR-184 rules without a test
//! failing. What this file owns is everything above that line: the camera, the
//! museum lighting model, texture sampling, perspective-correct attribute
//! interpolation, and the Mascot blend-mode table.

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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Snapshot {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl Snapshot {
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
        // Sky3 survives in the archive but is absent from the object table;
        // its sibling sky models and UV range identify the shared sky atlas.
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
    let scene = match model_kind.as_str() {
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
    color_over_w: Vec4,
    reciprocal_w: f32,
}

fn project(
    vertex: &stalker_scene::Vertex,
    matrix: Mat4,
    normal_matrix: Mat4,
    width: u32,
    height: u32,
) -> Option<ProjectedVertex> {
    let clip = matrix
        * Vec4::new(
            vertex.position[0],
            vertex.position[1],
            vertex.position[2],
            1.0,
        );
    let projected = coverage::project(clip.to_array(), width as f32, height as f32)?;
    let reciprocal_w = projected.reciprocal_w;
    Some(ProjectedVertex {
        screen: projected.screen,
        texcoord_over_w: Vec2::from_array(vertex.texcoord) * reciprocal_w,
        normal_over_w: normal_matrix
            .transform_vector3(Vec3::from_array(vertex.normal))
            .normalize_or_zero()
            * reciprocal_w,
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

/// The model-view-projection matrix this renderer frames a scene with.
///
/// Public so a differential test can push the *same* clip-space triangles
/// through this renderer and through the device rasteriser in `stalker-me`.
/// Without it a test would have to reimplement the camera, which is exactly the
/// kind of second copy that drifts.
pub fn camera_matrix(scene: &stalker_scene::Scene, options: SnapshotOptions) -> Mat4 {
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
    projection * Mat4::look_at_rh(position, target, up)
}

fn lighting_normal(normal: Vec3, two_sided_lighting: bool, back_facing: bool) -> Vec3 {
    if two_sided_lighting && back_facing {
        -normal
    } else {
        normal
    }
}

/// Renders the scene with the museum's default material and camera semantics.
pub fn render(
    scene: &stalker_scene::Scene,
    textures: &[Option<Texture>],
    options: SnapshotOptions,
) -> Result<Snapshot, RenderError> {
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

    let up = up_vector(scene.up_axis);
    let matrix = camera_matrix(scene, options);
    let light = if up.z > 0.5 {
        Vec3::new(0.35, 0.5, 0.8)
    } else {
        Vec3::new(0.35, 0.8, 0.5)
    }
    .normalize();
    let skeleton_matrices = scene.skeleton_matrices_at(options.animation_time_ms);

    for primitive in &scene.primitives {
        if !scene.primitive_visible_at(primitive, options.animation_time_ms) {
            continue;
        }
        let model = primitive.transform.matrix_at(options.animation_time_ms);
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
        for indices in primitive.indices.chunks_exact(3) {
            let vertices = indices
                .iter()
                .map(|index| {
                    let vertex = primitive.vertices.get(*index as usize)?;
                    let vertex = scene.deform_vertex(vertex, skeleton_matrices.as_deref());
                    project(
                        &vertex,
                        model_view_projection,
                        normal_matrix,
                        options.width,
                        options.height,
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
                    let normal = (barycentric
                        .iter()
                        .enumerate()
                        .map(|(index, weight)| vertices[index].normal_over_w * *weight)
                        .sum::<Vec3>()
                        / reciprocal_w)
                        .normalize_or_zero();
                    let two_sided_lighting = options.show_back_faces
                        || material
                            .two_sided_lighting
                            .unwrap_or(scene.two_sided_lighting);
                    let normal = lighting_normal(normal, two_sided_lighting, back_facing);
                    let diffuse = normal.dot(light).max(0.0);
                    let rim = (1.0 - normal.z.abs()).powi(2) * 0.16;
                    let brightness = if material.unlit {
                        1.0
                    } else {
                        0.2 + diffuse * 0.72 + rim
                    };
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
                        sampled[0]
                            * vertex_color.x
                            * (material.diffuse_color[0] * brightness + material.emissive_color[0]),
                        sampled[1]
                            * vertex_color.y
                            * (material.diffuse_color[1] * brightness + material.emissive_color[1]),
                        sampled[2]
                            * vertex_color.z
                            * (material.diffuse_color[2] * brightness + material.emissive_color[2]),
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
                    depth_buffer[pixel_index] = depth;
                }
            }
        }
    }
    Ok(Snapshot {
        width: options.width,
        height: options.height,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
