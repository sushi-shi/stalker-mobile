//! Native desktop loading pipeline for the shared level inspection path.
//!
//! This library is deliberately thin: JAR import, session opening, render
//! bundle extraction, and level assembly are all shared crate calls
//! (`stalker-content`, `stalker-engine`, `stalker-present`,
//! `stalker-scene::compose`). What is native-specific is only the host
//! capability the platform boundary assigns to it -- decoding the named
//! texture bytes -- exactly as the browser museum decodes the same names into
//! `ImageBitmap`s. The binary and the headless render test both load through
//! [`load_level`], so the test exercises the live production path.

use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::InspectionSession;
use stalker_gpu::RgbaImage;
use stalker_present::{level_render_bundle, up_axis_vector, Camera, LevelRenderBundle};
use stalker_scene::compose::{AssembledLevelScene, LevelModelAsset, LevelPartitions};
use stalker_scene::{Bounds, LevelRuntimeProfile, Scene};

/// Decoded textures are shared between the override slot and every material
/// slot that references the same archive name.
pub type TextureHandle = Rc<RgbaImage>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DesktopError(String);

impl DesktopError {
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl fmt::Display for DesktopError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for DesktopError {}

/// One imported level ready for the GPU host: the open session (the single
/// navigation owner), the shared render bundle it was assembled from, and the
/// assembled resident scene with decoded texture handles in material order.
pub struct LoadedLevel {
    pub session: InspectionSession,
    pub bundle: LevelRenderBundle,
    pub assembled: AssembledLevelScene<TextureHandle>,
    /// Texture names that failed to decode and will render as untextured
    /// white, matching the browser's decode-failure behavior.
    pub texture_warnings: Vec<String>,
}

/// Imports a user-supplied JAR into the shared content database. No manual
/// unpacking is exposed anywhere in this path.
pub fn import_content(jar_bytes: &[u8]) -> Result<Arc<ContentDatabase>, DesktopError> {
    ContentDatabase::import_jar(jar_bytes)
        .map(Arc::new)
        .map_err(|error| DesktopError(format!("cannot import JAR: {error}")))
}

/// The recovered level IDs of an imported archive, in stable order.
pub fn level_ids(content: &ContentDatabase) -> Vec<String> {
    let mut ids = content
        .level_ids()
        .map(|id| id.as_str().to_owned())
        .collect::<Vec<_>>();
    ids.sort();
    ids
}

fn decode_texture(
    content: &ContentDatabase,
    cache: &mut HashMap<String, Option<TextureHandle>>,
    warnings: &mut Vec<String>,
    name: &str,
) -> Option<TextureHandle> {
    if let Some(cached) = cache.get(name) {
        return cached.clone();
    }
    let decoded =
        content
            .asset(name)
            .and_then(|record| match image::load_from_memory(record.bytes()) {
                Ok(decoded) => {
                    let rgba = decoded.to_rgba8();
                    let (width, height) = rgba.dimensions();
                    match RgbaImage::new(width, height, rgba.into_raw()) {
                        Ok(image) => Some(Rc::new(image)),
                        Err(error) => {
                            warnings.push(format!("texture {name}: {error}"));
                            None
                        }
                    }
                }
                Err(error) => {
                    warnings.push(format!("texture {name} did not decode: {error}"));
                    None
                }
            });
    cache.insert(name.to_owned(), decoded.clone());
    decoded
}

/// Opens one recovered level and assembles it through the shared composition:
/// session, render bundle, parsed models, decoded textures, resident scene.
pub fn load_level(
    content: &Arc<ContentDatabase>,
    level_id: &str,
) -> Result<LoadedLevel, DesktopError> {
    let level = LevelId::new(level_id.to_owned())
        .map_err(|error| DesktopError(format!("invalid level id {level_id:?}: {error}")))?;
    let session = InspectionSession::open_level(Arc::clone(content), &level)
        .map_err(|error| DesktopError(error.to_string()))?;
    let bundle = level_render_bundle(&session, LevelRuntimeProfile::M3g)
        .map_err(|error| DesktopError(error.to_string()))?;

    let mut warnings = Vec::new();
    let mut cache = HashMap::new();
    let mut assets = HashMap::new();
    for asset in &bundle.assets {
        let bytes = content
            .asset(&asset.model)
            .ok_or_else(|| DesktopError(format!("archive model {} is absent", asset.model)))?
            .bytes();
        let scene = match asset.format.as_str() {
            "z1" => stalker_scene::from_z1(bytes),
            "m3g" => stalker_scene::from_m3g(bytes),
            other => {
                return Err(DesktopError(format!(
                    "model {} has unsupported format {other}",
                    asset.model
                )))
            }
        }
        .map_err(|error| DesktopError(format!("model {}: {error}", asset.model)))?;
        let texture_override_image = asset
            .texture
            .as_deref()
            .and_then(|name| decode_texture(content, &mut cache, &mut warnings, name));
        let material_texture_images = asset
            .material_textures
            .iter()
            .map(|texture| {
                texture
                    .as_deref()
                    .and_then(|name| decode_texture(content, &mut cache, &mut warnings, name))
            })
            .collect();
        assets.insert(
            (
                asset.model.clone(),
                asset.texture.clone().unwrap_or_default(),
            ),
            LevelModelAsset {
                scene: Rc::new(scene),
                texture_override_image,
                material_texture_images,
            },
        );
    }
    let mut sprite_textures = HashMap::new();
    for name in &bundle.sprite_textures {
        let image = decode_texture(content, &mut cache, &mut warnings, name).ok_or_else(|| {
            DesktopError(format!("sprite texture {name} is absent or did not decode"))
        })?;
        sprite_textures.insert(name.clone(), image);
    }
    let assembled =
        stalker_scene::compose::assemble_level_scene(&bundle.manifest, &assets, &sprite_textures)
            .map_err(|error| DesktopError(error.to_string()))?;
    Ok(LoadedLevel {
        session,
        bundle,
        assembled,
        texture_warnings: warnings,
    })
}

/// The shared camera framing an open session's active room, exactly as the
/// museum viewer starts: the room's assembled bounds and the session's
/// canonical entry pose.
pub fn initial_camera(
    scene: &Scene,
    partitions: Option<&LevelPartitions>,
    session: &InspectionSession,
) -> (Camera, Bounds) {
    let bounds = partitions
        .and_then(|partitions| partitions.section(session.section_index()))
        .map(|partition| partition.bounds)
        .unwrap_or(scene.bounds);
    let mut camera = Camera::new(bounds, up_axis_vector(scene.up_axis));
    camera.apply_inspection_pose(bounds, session.camera());
    (camera, bounds)
}
