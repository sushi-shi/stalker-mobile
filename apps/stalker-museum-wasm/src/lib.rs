#![cfg(target_arch = "wasm32")]

mod audio;
mod game;

use game::GameDriver;
use glam::{Mat4, Vec2, Vec3};
use serde::{Deserialize, Serialize};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use std::sync::Arc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, KeyboardEvent, PointerEvent, WheelEvent};
use wgpu::util::DeviceExt;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{InspectionCamera, InspectionRuntime, InspectionSession};
use stalker_exhibit::{
    exhibit_world_layout, ExhibitLayoutV1, ExhibitLevelAnchors, ExhibitWorldLayout,
};
/// The JSR-184 render state -- shader, layouts, uniforms, pipelines, depth,
/// samplers -- is owned by `stalker-gpu`, level assembly and partitions by
/// `stalker-scene::compose`, and the orbit/fly camera plus render-bundle
/// extraction by `stalker-present`, so the museum viewer and the native host
/// cannot drift apart. What stays here is museum-specific: the canvas
/// surface, browser texture upload, and the DOM event wiring.
use stalker_gpu::{
    active_lights, scoped_background_color, scoped_primitive_visible_at, CameraUniform, CameraView,
    Draw, FrameScope, GpuModel, MaterialUniform, RenderScope, SectionLightCameras,
};
use stalker_present::{
    fly_pointer_direction, level_inspection_runtime, level_render_bundle, locality_fly_radius,
    up_axis_vector, Camera, CameraMode, LevelRenderBundle, Presentation,
    FLY_KEYBOARD_RADII_PER_SECOND, FLY_POINTER_CLICK_RADII, FLY_POINTER_RADII_PER_SECOND,
};
use stalker_scene::compose::{
    assemble_level_scene as compose_level_scene, compose_exhibit_scene, ExhibitLevelScene,
    LevelModelAsset, LevelPartitions, LevelPlacementManifest, LevelSectionPartition, LivePrimitive,
};

#[derive(Debug, Serialize)]
struct EditorBoard {
    level: String,
    initial_section: Option<usize>,
    initial_viewpoint: Option<usize>,
    bounds: stalker_scene::Bounds,
    rooms: Vec<EditorRoom>,
    connections: Vec<EditorConnection>,
}

#[derive(Debug, Serialize)]
struct EditorRoom {
    section: usize,
    board_position: [f32; 2],
    heading_degrees: f32,
    viewpoints: usize,
    instances: usize,
    enemies: usize,
}

#[derive(Debug, Serialize)]
struct EditorConnection {
    from_section: usize,
    from_viewpoint: Option<usize>,
    to_section: usize,
    to_viewpoint: Option<usize>,
    kind: String,
}

/// Browser-facing proof of the shared import/inspection/presentation path.
///
/// The existing GPU viewer is migrated incrementally, but new museum/editor
/// code can already load an original JAR and navigate its real rooms without
/// reimplementing level state in TypeScript.
#[wasm_bindgen]
pub struct ModernInspection {
    session: Rc<RefCell<InspectionSession>>,
    /// Shared with the session; retained so cross-map exhibit previews can
    /// open additional level sessions from the same imported archive.
    content: Arc<ContentDatabase>,
}

#[wasm_bindgen]
impl ModernInspection {
    #[wasm_bindgen(constructor)]
    pub fn new(jar_bytes: Vec<u8>, level_id: String) -> Result<ModernInspection, JsValue> {
        let content = Arc::new(
            ContentDatabase::import_jar(&jar_bytes)
                .map_err(|error| JsValue::from_str(&error.to_string()))?,
        );
        let level =
            LevelId::new(level_id).map_err(|error| JsValue::from_str(&error.to_string()))?;
        let session = InspectionSession::open_level(Arc::clone(&content), &level)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        Ok(Self {
            session: Rc::new(RefCell::new(session)),
            content,
        })
    }

    pub fn enter_section(&self, section: usize) -> Result<(), JsValue> {
        self.session
            .borrow_mut()
            .enter_section(section)
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    pub fn enter_viewpoint(&self, section: usize, viewpoint: usize) -> Result<(), JsValue> {
        self.session
            .borrow_mut()
            .enter_viewpoint(section, viewpoint)
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    pub fn set_free_camera(
        &self,
        x: f32,
        y: f32,
        z: f32,
        yaw_degrees: f32,
        pitch_degrees: f32,
    ) -> Result<(), JsValue> {
        if ![x, y, z, yaw_degrees, pitch_degrees]
            .iter()
            .all(|value| value.is_finite())
        {
            return Err(JsValue::from_str("camera values must be finite"));
        }
        self.session.borrow_mut().set_free_camera(InspectionCamera {
            position: [x, y, z],
            yaw_degrees,
            pitch_degrees: pitch_degrees.clamp(-89.0, 89.0),
            free_flight: true,
        });
        Ok(())
    }

    pub fn advance_animation(&self, elapsed_milliseconds: f32) {
        self.session
            .borrow_mut()
            .advance_animation(elapsed_milliseconds);
    }

    pub fn inspection_snapshot_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(&self.session.borrow().snapshot())
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    pub fn render_snapshot_json(&self) -> Result<String, JsValue> {
        let snapshot = self.session.borrow().snapshot();
        serde_json::to_string(&Presentation::extract_inspection(&snapshot))
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// Returns the recovered room graph used by the exhibit editor. Board
    /// coordinates are seeded from real section anchors and may be rearranged
    /// only in exhibit metadata.
    pub fn level_board_json(&self) -> Result<String, JsValue> {
        let session = self.session.borrow();
        let level = session.level_map();
        let rooms = level
            .sections
            .iter()
            .map(|section| EditorRoom {
                section: section.index,
                board_position: [section.anchor[0], section.anchor[2]],
                heading_degrees: section.heading_degrees,
                viewpoints: section.viewpoints.len(),
                instances: section.instances.len(),
                enemies: section.enemies.len(),
            })
            .collect();
        let mut connections = Vec::new();
        for section in &level.sections {
            for (viewpoint_index, viewpoint) in section.viewpoints.iter().enumerate() {
                if let Some(destination) = viewpoint.destination_section_index {
                    connections.push(EditorConnection {
                        from_section: section.index,
                        from_viewpoint: Some(viewpoint_index),
                        to_section: destination,
                        to_viewpoint: viewpoint.destination_viewpoint_index,
                        kind: "viewpoint".into(),
                    });
                }
            }
            if let Some(destination) = section.link.and_then(|link| link.section_index) {
                connections.push(EditorConnection {
                    from_section: section.index,
                    from_viewpoint: None,
                    to_section: destination,
                    to_viewpoint: None,
                    kind: "section_link".into(),
                });
            }
        }
        let snapshot = session.snapshot();
        serde_json::to_string(&EditorBoard {
            level: snapshot.level.as_str().to_owned(),
            initial_section: level.initial_section_index,
            initial_viewpoint: level.initial_viewpoint_index,
            bounds: level.bounds,
            rooms,
            connections,
        })
        .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    pub fn validate_exhibit_json(&self, layout_json: Vec<u8>) -> Result<String, JsValue> {
        let layout = ExhibitLayoutV1::from_json(&layout_json)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        serde_json::to_string(&layout.validate(self.session.borrow().content()))
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// Renderer-neutral placement data and exact archive asset names for the
    /// editor's live canvas. The browser only decodes the named PNG bytes; all
    /// placement, camera, and room state remains in Rust -- shared with the
    /// native host through `stalker_present::level_render_bundle`.
    pub fn render_bundle_json(&self) -> Result<String, JsValue> {
        let session = self.session.borrow();
        let bundle = level_render_bundle(&session, stalker_scene::LevelRuntimeProfile::M3g)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        serde_json::to_string(&bundle).map_err(|error| JsValue::from_str(&error.to_string()))
    }

    pub fn asset_bytes(&self, name: String) -> Result<Vec<u8>, JsValue> {
        self.session
            .borrow()
            .content()
            .asset(&name)
            .map(|asset| asset.bytes().to_vec())
            .ok_or_else(|| JsValue::from_str(&format!("archive asset {name} is absent")))
    }

    /// Starts the public museum's resident level renderer while sharing this
    /// editor object's existing InspectionSession.
    #[allow(clippy::too_many_arguments)]
    pub async fn start_viewer(
        &self,
        canvas: HtmlCanvasElement,
        model_names: js_sys::Array,
        texture_names: js_sys::Array,
        model_formats: js_sys::Array,
        model_data: js_sys::Array,
        texture_images: js_sys::Array,
        material_texture_images: js_sys::Array,
        sprite_texture_names: js_sys::Array,
        sprite_texture_images: js_sys::Array,
    ) -> Result<Viewer, JsValue> {
        let bundle: stalker_present::LevelRenderBundle =
            serde_json::from_str(&self.render_bundle_json()?)
                .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let asset_count = model_names.length();
        if texture_names.length() != asset_count
            || model_formats.length() != asset_count
            || model_data.length() != asset_count
            || texture_images.length() != asset_count
            || material_texture_images.length() != asset_count
        {
            return Err(JsValue::from_str(
                "editor model, texture, format, data, and image arrays disagree",
            ));
        }
        let mut assets = HashMap::new();
        for index in 0..asset_count {
            let model_name = array_string(&model_names, index, "model name")?;
            let texture_name = array_string(&texture_names, index, "texture name")?;
            let format = array_string(&model_formats, index, "model format")?;
            let bytes = model_data
                .get(index)
                .dyn_into::<js_sys::Uint8Array>()
                .map_err(|_| JsValue::from_str(&format!("model data {index} is not Uint8Array")))?
                .to_vec();
            let scene = match format.as_str() {
                "z1" => stalker_scene::from_z1(&bytes),
                "m3g" => stalker_scene::from_m3g(&bytes),
                _ => {
                    return Err(JsValue::from_str(&format!(
                        "unsupported editor model format {format}"
                    )))
                }
            }
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
            let per_material_images = material_texture_images
                .get(index)
                .dyn_into::<js_sys::Array>()
                .map_err(|_| {
                    JsValue::from_str(&format!("material texture images {index} is not an Array"))
                })?;
            assets.insert(
                (model_name, texture_name),
                LevelModelAsset {
                    scene: Rc::new(scene),
                    texture_override_image: Some(texture_images.get(index)),
                    material_texture_images: (0..per_material_images.length())
                        .map(|image_index| Some(per_material_images.get(image_index)))
                        .collect(),
                },
            );
        }
        if sprite_texture_names.length() != sprite_texture_images.length() {
            return Err(JsValue::from_str(
                "editor sprite texture names and images disagree",
            ));
        }
        let mut sprite_textures = HashMap::new();
        for index in 0..sprite_texture_names.length() {
            sprite_textures.insert(
                array_string(&sprite_texture_names, index, "sprite texture name")?,
                sprite_texture_images.get(index),
            );
        }
        let section_index = self.session.borrow().section_index();
        let (scene, images, live, sky, partitions, _) =
            assemble_level_scene(&bundle.manifest, section_index, &assets, &sprite_textures)?;
        start_scene_viewer(
            canvas,
            scene,
            images,
            live,
            sky,
            Some(partitions),
            Some(InspectionState::Session(Rc::clone(&self.session))),
            None,
            None,
        )
        .await
    }

    /// What a cross-map exhibit preview must load: the referenced levels with
    /// their board-derived world placement, and every archive texture name to
    /// decode. Placement comes from `stalker_exhibit::exhibit_world_layout`,
    /// so the browser only decodes PNG bytes; all mapping stays in Rust.
    pub fn exhibit_bundle_json(&self, layout_json: Vec<u8>) -> Result<String, JsValue> {
        let layout = ExhibitLayoutV1::from_json(&layout_json)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let (world, levels) = exhibit_levels(&self.content, &layout)?;
        let mut texture_names = std::collections::BTreeSet::new();
        for level in &levels {
            for asset in &level.bundle.assets {
                if let Some(texture) = &asset.texture {
                    texture_names.insert(texture.clone());
                }
                for material in asset.material_textures.iter().flatten() {
                    texture_names.insert(material.clone());
                }
            }
            texture_names.extend(level.bundle.sprite_textures.iter().cloned());
        }
        let levels = world
            .levels
            .iter()
            .map(|placement| ExhibitBundleLevel {
                level: placement.level.as_str().to_owned(),
                root_offset: placement.root_offset,
                sections: levels
                    .iter()
                    .find(|level| level.level == placement.level)
                    .map_or(0, |level| level.bundle.manifest.sections.len()),
            })
            .collect();
        serde_json::to_string(&ExhibitBundle {
            world_per_board_unit: world.world_per_board_unit,
            levels,
            texture_names: texture_names.into_iter().collect(),
        })
        .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// Starts the cross-map exhibit viewer: every level the exhibit board
    /// references, assembled through the shared level composition and placed
    /// by the board's per-level root offsets into one resident scene, so the
    /// camera can fly continuously from a room on one map to a room on
    /// another. `texture_names`/`texture_images` are the browser-decoded
    /// pixels for exactly the names `exhibit_bundle_json` listed.
    pub async fn start_exhibit_viewer(
        &self,
        canvas: HtmlCanvasElement,
        layout_json: Vec<u8>,
        texture_names: js_sys::Array,
        texture_images: js_sys::Array,
    ) -> Result<Viewer, JsValue> {
        if texture_names.length() != texture_images.length() {
            return Err(JsValue::from_str(
                "exhibit texture name and image arrays disagree",
            ));
        }
        let mut images = HashMap::new();
        for index in 0..texture_names.length() {
            images.insert(
                array_string(&texture_names, index, "texture name")?,
                texture_images.get(index),
            );
        }
        let layout = ExhibitLayoutV1::from_json(&layout_json)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let (world, levels) = exhibit_levels(&self.content, &layout)?;
        let mut placed = Vec::with_capacity(world.levels.len());
        for placement in &world.levels {
            let level = levels
                .iter()
                .find(|level| level.level == placement.level)
                .expect("the world layout only places referenced levels");
            let mut assets = HashMap::new();
            for asset in &level.bundle.assets {
                let bytes = self
                    .content
                    .asset(&asset.model)
                    .ok_or_else(|| {
                        JsValue::from_str(&format!("archive model {} is absent", asset.model))
                    })?
                    .bytes();
                let scene = match asset.format.as_str() {
                    "z1" => stalker_scene::from_z1(bytes),
                    "m3g" => stalker_scene::from_m3g(bytes),
                    _ => {
                        return Err(JsValue::from_str(&format!(
                            "unsupported exhibit model format {}",
                            asset.format
                        )))
                    }
                }
                .map_err(|error| JsValue::from_str(&format!("model {}: {error}", asset.model)))?;
                let texture_key = asset.texture.clone().unwrap_or_default();
                let texture_override_image = asset
                    .texture
                    .as_ref()
                    .map(|name| exhibit_texture(&images, name))
                    .transpose()?;
                let material_texture_images = asset
                    .material_textures
                    .iter()
                    .map(|name| {
                        name.as_ref()
                            .map(|name| exhibit_texture(&images, name))
                            .transpose()
                    })
                    .collect::<Result<Vec<_>, JsValue>>()?;
                assets.insert(
                    (asset.model.clone(), texture_key),
                    LevelModelAsset {
                        scene: Rc::new(scene),
                        texture_override_image,
                        material_texture_images,
                    },
                );
            }
            let mut sprite_textures = HashMap::new();
            for name in &level.bundle.sprite_textures {
                sprite_textures.insert(name.clone(), exhibit_texture(&images, name)?);
            }
            let assembled = compose_level_scene(&level.bundle.manifest, &assets, &sprite_textures)
                .map_err(|error| {
                    JsValue::from_str(&format!("level {}: {error}", placement.level))
                })?;
            placed.push(ExhibitLevelScene {
                assembled,
                root_offset: placement.root_offset,
            });
        }
        let exhibit =
            compose_exhibit_scene(placed).map_err(|error| JsValue::from_str(&error.to_string()))?;
        let texture_array = js_sys::Array::new();
        for image in exhibit.texture_images {
            texture_array.push(&image.unwrap_or(JsValue::UNDEFINED));
        }
        start_scene_viewer(
            canvas,
            exhibit.scene,
            texture_array,
            exhibit.live_primitives,
            exhibit.sky_primitives,
            Some(exhibit.partitions),
            None,
            Some(exhibit.levels.len()),
            None,
        )
        .await
    }
}

#[derive(Debug, Serialize)]
struct ExhibitBundleLevel {
    level: String,
    root_offset: [f32; 3],
    sections: usize,
}

#[derive(Debug, Serialize)]
struct ExhibitBundle {
    world_per_board_unit: f32,
    levels: Vec<ExhibitBundleLevel>,
    /// Every archive texture name the exhibit needs decoded, sorted.
    texture_names: Vec<String>,
}

/// One referenced level's render bundle plus its recovered board anchors.
struct ExhibitLevelData {
    level: LevelId,
    bundle: LevelRenderBundle,
}

/// Opens every level the exhibit board references (sorted by level ID),
/// extracts its render bundle through the shared `stalker-present` path, and
/// derives the board-to-world placement from the recovered section anchors.
fn exhibit_levels(
    content: &Arc<ContentDatabase>,
    layout: &ExhibitLayoutV1,
) -> Result<(ExhibitWorldLayout, Vec<ExhibitLevelData>), JsValue> {
    let referenced = layout
        .rooms
        .iter()
        .map(|room| room.room.level.clone())
        .collect::<std::collections::BTreeSet<_>>();
    if referenced.is_empty() {
        return Err(JsValue::from_str("the exhibit references no rooms"));
    }
    let mut anchors = Vec::with_capacity(referenced.len());
    let mut levels = Vec::with_capacity(referenced.len());
    for level_id in referenced {
        let session = InspectionSession::open_level(Arc::clone(content), &level_id)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let bundle = level_render_bundle(&session, stalker_scene::LevelRuntimeProfile::M3g)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let map = session.level_map();
        anchors.push(ExhibitLevelAnchors {
            level: level_id.clone(),
            profile: stalker_scene::LevelRuntimeProfile::M3g,
            anchors: map
                .sections
                .iter()
                .map(|section| (section.index, section.anchor))
                .collect(),
            radius: map.bounds.radius,
        });
        levels.push(ExhibitLevelData {
            level: level_id,
            bundle,
        });
    }
    let world = exhibit_world_layout(layout, &anchors)
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
    Ok((world, levels))
}

fn exhibit_texture(images: &HashMap<String, JsValue>, name: &str) -> Result<JsValue, JsValue> {
    images
        .get(name)
        .cloned()
        .ok_or_else(|| JsValue::from_str(&format!("exhibit texture {name} was not decoded")))
}

/// Validates browser-edited museum metadata against immutable rooms imported
/// from the supplied original archive.
#[wasm_bindgen]
pub fn validate_exhibit_layout(
    jar_bytes: Vec<u8>,
    layout_json: Vec<u8>,
) -> Result<String, JsValue> {
    let content = ContentDatabase::import_jar(&jar_bytes)
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
    let layout = ExhibitLayoutV1::from_json(&layout_json)
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
    serde_json::to_string(&layout.validate(&content))
        .map_err(|error| JsValue::from_str(&error.to_string()))
}

/// Evaluates one scene node for the shared instance layout.
///
/// Camera-aligned primitives are the museum's only reason to know about the
/// camera here: a JSR-184 scaled `Sprite3D` faces the viewer, so its instance
/// matrix depends on where the viewer is.
fn gpu_model(
    transform: &stalker_scene::NodeTransform,
    animation_time_ms: f32,
    camera: &Camera,
    camera_aligned: bool,
) -> GpuModel {
    GpuModel::new(
        transform,
        animation_time_ms,
        camera_aligned.then(|| camera.screen_axes()),
    )
}

/// The camera facts the shared uniform needs, taken from the museum camera.
fn camera_view(camera: &Camera, view_projection: Mat4) -> CameraView {
    CameraView {
        view_projection,
        eye_position: camera.position,
        up: camera.up,
    }
}

/// Resident GPU allocation sizes reported by
/// `Viewer::resident_buffer_report_json`.
#[derive(Debug, Serialize)]
struct ResidentBufferReport {
    vertex_bytes: u64,
    index_bytes: u64,
    model_bytes: u64,
    material_texture_bytes: u64,
    camera_uniform_bytes: u64,
    primitives: usize,
    materials: usize,
    lights: usize,
    sections: usize,
    exhibit_levels: usize,
}

#[derive(Debug, Serialize, Deserialize)]
struct CameraState {
    mode: String,
    target: [f32; 3],
    position: [f32; 3],
    yaw: f32,
    pitch: f32,
    distance: f32,
}

/// Builds one bind group per recovered material.
///
/// The texture, sampler, uniform, and bind group all come from `stalker-gpu`.
/// What is museum-specific is only the *source* of the pixels: a browser
/// `ImageBitmap` decoded by the page, copied straight into the shared texture.
/// The native host fills the identical texture from bytes it decoded itself.
fn material_bind_groups(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layouts: &stalker_gpu::Jsr184Layouts,
    scene: &stalker_scene::Scene,
    texture_images: &js_sys::Array,
) -> (Vec<wgpu::BindGroup>, u64) {
    let mut texture_bytes = 0u64;
    let bind_groups = scene
        .materials
        .iter()
        .enumerate()
        .map(|(material_index, material)| {
            let sampler = stalker_gpu::material_sampler(
                device,
                material.linear_filtering,
                "museum material sampler",
            );
            let value = texture_images.get(material_index as u32);
            let image = value.dyn_into::<web_sys::ImageBitmap>().ok();
            let (width, height) = image
                .as_ref()
                .map(|image| (image.width().max(1), image.height().max(1)))
                .unwrap_or((1, 1));
            texture_bytes += u64::from(width) * u64::from(height) * 4;
            let texture =
                stalker_gpu::material_texture(device, width, height, "museum material texture");
            if let Some(image) = image {
                queue.copy_external_image_to_texture(
                    &wgpu::CopyExternalImageSourceInfo {
                        source: wgpu::ExternalImageSource::ImageBitmap(image),
                        origin: wgpu::Origin2d::ZERO,
                        flip_y: false,
                    },
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    }
                    .to_tagged(wgpu::PredefinedColorSpace::Srgb, false),
                    wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                );
            } else {
                stalker_gpu::write_white_pixel(queue, &texture);
            }
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let buffer = stalker_gpu::material_uniform_buffer(
                device,
                &MaterialUniform::new(material, scene.two_sided_lighting),
                "museum material uniform",
            );
            layouts.material_bind_group(
                device,
                &view,
                &sampler,
                &buffer,
                "museum material bind group",
            )
        })
        .collect();
    (bind_groups, texture_bytes)
}

enum InspectionState {
    Runtime(InspectionRuntime),
    Session(Rc<RefCell<InspectionSession>>),
}

impl InspectionState {
    fn section_index(&self) -> usize {
        match self {
            Self::Runtime(runtime) => runtime.section_index(),
            Self::Session(session) => session.borrow().section_index(),
        }
    }

    fn camera(&self) -> InspectionCamera {
        match self {
            Self::Runtime(runtime) => runtime.camera(),
            Self::Session(session) => session.borrow().camera(),
        }
    }

    fn select_section(&mut self, section: usize, reset_camera: bool) -> Result<(), JsValue> {
        match self {
            Self::Runtime(runtime) => runtime
                .select_section(section, reset_camera)
                .map_err(|error| JsValue::from_str(&error.to_string())),
            Self::Session(session) => session
                .borrow_mut()
                .select_section(section, reset_camera)
                .map_err(|error| JsValue::from_str(&error.to_string())),
        }
    }

    fn enter_viewpoint(&mut self, section: usize, viewpoint: usize) -> Result<(), JsValue> {
        match self {
            Self::Runtime(runtime) => runtime
                .enter_viewpoint(section, viewpoint)
                .map_err(|error| JsValue::from_str(&error.to_string())),
            Self::Session(session) => session
                .borrow_mut()
                .enter_viewpoint(section, viewpoint)
                .map_err(|error| JsValue::from_str(&error.to_string())),
        }
    }

    fn update_camera(&mut self, camera: InspectionCamera) {
        match self {
            Self::Runtime(runtime) => runtime.update_camera(camera),
            Self::Session(session) => session.borrow_mut().update_camera(camera),
        }
    }

    fn animation_time_milliseconds(&self) -> f32 {
        match self {
            Self::Runtime(runtime) => runtime.animation_time_milliseconds(),
            Self::Session(session) => session.borrow().animation_time_milliseconds(),
        }
    }

    fn set_animation_time(&mut self, milliseconds: f32) {
        match self {
            Self::Runtime(runtime) => runtime.set_animation_time(milliseconds),
            Self::Session(session) => session.borrow_mut().set_animation_time(milliseconds),
        }
    }

    fn section_count(&self) -> usize {
        match self {
            Self::Runtime(runtime) => runtime.section_count(),
            Self::Session(session) => session.borrow().level_map().sections.len(),
        }
    }

    fn viewpoint_count(&self, section: usize) -> Option<usize> {
        match self {
            Self::Runtime(runtime) => runtime.viewpoint_count(section),
            Self::Session(session) => session
                .borrow()
                .level_map()
                .sections
                .get(section)
                .map(|section| section.viewpoints.len()),
        }
    }
}

struct App {
    canvas: HtmlCanvasElement,
    renderer_backend: &'static str,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipelines: stalker_gpu::Jsr184Pipelines,
    vertex_buffer: wgpu::Buffer,
    model_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    transforms: Vec<stalker_scene::NodeTransform>,
    camera_aligned: Vec<bool>,
    vertex_ranges: Vec<Range<usize>>,
    live_primitives: Vec<Option<LivePrimitive>>,
    draws: Vec<Draw>,
    material_bind_groups: Vec<wgpu::BindGroup>,
    material_blending_modes: Vec<i8>,
    material_cull_back_faces: Vec<bool>,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    /// Per-section light cameras for level scope, so every room is lit by its
    /// own lights; empty for standalone (non-level) scenes.
    section_cameras: SectionLightCameras,
    /// Partition slot owning each primitive, aligned with
    /// `LevelPartitions::sections`. `None` for standalone scenes.
    primitive_partition_slots: Vec<Option<usize>>,
    /// Per-primitive Z1 sky identity, carried into draw metadata once at
    /// assembly instead of re-derived per frame.
    primitive_is_sky: Vec<bool>,
    render_scope: RenderScope,
    sky_visible: bool,
    /// How many placed maps a cross-map exhibit scene holds; `None` for
    /// ordinary standalone and single-level scenes. Exhibit scenes render
    /// only in exhibit scope and have no per-room navigation state.
    exhibit_level_count: Option<usize>,
    /// Every resident section's bounding sphere (already in world space, so
    /// exhibit sections carry their board offsets), feeding the smooth
    /// locality-based fly speed. Empty for standalone scenes.
    fly_room_spheres: Vec<(Vec3, f32)>,
    /// Total bytes of the uploaded material textures, for the resident-memory
    /// report only.
    material_texture_bytes: u64,
    depth: stalker_gpu::DepthTexture,
    camera: Camera,
    bounds: stalker_scene::Bounds,
    pressed_keys: HashSet<String>,
    drag_button: Option<i16>,
    fly_pointer_buttons: u16,
    last_pointer: Vec2,
    last_frame_ms: f64,
    animation_duration_ms: Option<f32>,
    standalone_animation_time_ms: f32,
    animation_playing: bool,
    running: bool,
    capture_in_progress: bool,
    show_back_faces: bool,
    scene: stalker_scene::Scene,
    level_partitions: Option<LevelPartitions>,
    inspection_state: Option<InspectionState>,
    /// Live game driver: present when this viewer renders a `GameSession`
    /// through the generalized bundle path instead of an inspection. The
    /// driver advances the session each frame and owns the per-frame dynamic
    /// state (camera pose, enemy visibility and positions).
    game: Option<GameDriver>,
    /// The recovered chrome compositor of a live game: the CPU-rasterized
    /// 176x208 presentation uploaded and blended over the 3D frame.
    overlay: Option<stalker_gpu::OverlayRenderer>,
    /// The fixed logical surface of the faithful 176x208 canvas; `None` keeps
    /// the museum's client-size x device-pixel-ratio surface.
    fixed_surface: Option<(u32, u32)>,
}

type AssembledLevelScene = (
    stalker_scene::Scene,
    js_sys::Array,
    Vec<Option<LivePrimitive>>,
    Vec<bool>,
    LevelPartitions,
    InspectionRuntime,
);

fn canvas_surface_size(canvas: &HtmlCanvasElement, maximum_extent: u32) -> (u32, u32) {
    let ratio = web_sys::window()
        .map(|window| window.device_pixel_ratio())
        .unwrap_or(1.0)
        .clamp(1.0, 2.0);
    let width = (f64::from(canvas.client_width().max(1)) * ratio) as u32;
    let height = (f64::from(canvas.client_height().max(1)) * ratio) as u32;
    stalker_scene::fit_render_target(width, height, maximum_extent)
}

impl App {
    #[allow(clippy::too_many_arguments)] // internal seam mirroring the wasm-bindgen entry points.
    async fn new(
        canvas: HtmlCanvasElement,
        scene: stalker_scene::Scene,
        texture_images: &js_sys::Array,
        mut live_primitives: Vec<Option<LivePrimitive>>,
        placed_sky_primitives: Vec<bool>,
        level_partitions: Option<LevelPartitions>,
        inspection_state: Option<InspectionState>,
        exhibit_level_count: Option<usize>,
        game: Option<GameDriver>,
    ) -> Result<Self, JsValue> {
        // A live game renders on the faithful N70 logical canvas; the page
        // upscales it by an integer factor with pixelated CSS scaling.
        let fixed_surface = game.as_ref().map(|_| {
            (
                stalker_present::FAITHFUL_LOGICAL_WIDTH,
                stalker_present::FAITHFUL_LOGICAL_HEIGHT,
            )
        });
        if live_primitives.is_empty() {
            live_primitives.resize(scene.primitives.len(), None);
        } else if live_primitives.len() != scene.primitives.len() {
            return Err(JsValue::from_str(
                "live primitive map does not match the assembled scene",
            ));
        }
        if !placed_sky_primitives.is_empty()
            && placed_sky_primitives.len() != scene.primitives.len()
        {
            return Err(JsValue::from_str(
                "sky primitive map does not match the assembled scene",
            ));
        }
        // Level assembly already unions the placement-name identity recovered
        // for Mascot skies with the Z1 material rule; a standalone scene has
        // only the material half.
        let primitive_is_sky = if placed_sky_primitives.is_empty() {
            scene
                .primitives
                .iter()
                .map(|primitive| scene.materials[primitive.material_index].is_sky())
                .collect()
        } else {
            placed_sky_primitives
        };
        let transforms = scene
            .primitives
            .iter()
            .map(|primitive| primitive.transform.clone())
            .collect::<Vec<_>>();
        let camera_aligned = scene
            .primitives
            .iter()
            .map(|primitive| primitive.sprite.is_some())
            .collect::<Vec<_>>();
        let stalker_gpu::SceneGeometry {
            vertices,
            indices,
            draws,
            vertex_ranges,
        } = stalker_gpu::SceneGeometry::new(&scene);

        let instance = wgpu::Instance::new(&wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL,
            ..Default::default()
        });
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                // wgpu's `None` preference does not consider CPU/virtual
                // adapters, while `LowPower` does. That distinction matters
                // for deterministic Chromium/SwiftShader browser tests and is
                // harmless for normal browsers, which still prefer an
                // integrated or discrete adapter before software fallbacks.
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .map_err(|_| JsValue::from_str("no WebGPU or WebGL2 adapter is available"))?;
        let renderer_backend = match adapter.get_info().backend {
            wgpu::Backend::BrowserWebGpu => "webgpu",
            wgpu::Backend::Gl => "webgl2",
            _ => "unknown",
        };
        let limits = if adapter.get_info().backend == wgpu::Backend::Gl {
            wgpu::Limits::downlevel_webgl2_defaults()
        } else {
            wgpu::Limits::default()
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                label: Some("museum device"),
                required_features: wgpu::Features::empty(),
                required_limits: limits,
                memory_hints: wgpu::MemoryHints::default(),
                experimental_features: wgpu::ExperimentalFeatures::disabled(),
                trace: wgpu::Trace::Off,
            })
            .await
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let capabilities = surface.get_capabilities(&adapter);
        // The shader's output is already display-encoded, so the swapchain
        // must not encode it a second time — the same rule both native hosts
        // follow. Preferring an sRGB format here was lifting every mid-tone
        // by a measured mean of 48/255 against the CPU reference.
        let format = stalker_gpu::display_surface_format(&capabilities.formats);
        let present_mode = capabilities
            .present_modes
            .iter()
            .copied()
            .find(|mode| *mode == wgpu::PresentMode::Fifo)
            .unwrap_or(capabilities.present_modes[0]);
        let (width, height) = fixed_surface.unwrap_or_else(|| {
            canvas_surface_size(&canvas, device.limits().max_texture_dimension_2d)
        });
        canvas.set_width(width);
        canvas.set_height(height);
        let config = wgpu::SurfaceConfiguration {
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            format,
            width,
            height,
            present_mode,
            alpha_mode: capabilities.alpha_modes[0],
            view_formats: vec![],
            desired_maximum_frame_latency: 2,
        };
        surface.configure(&device, &config);

        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("museum vertices"),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let active_section = inspection_state
            .as_ref()
            .map(InspectionState::section_index);
        let bounds = level_partitions
            .as_ref()
            .zip(active_section)
            .and_then(|(partitions, section)| partitions.section(section))
            .map(|partition| partition.bounds)
            .unwrap_or(scene.bounds);
        let mut camera = Camera::new(bounds, up_axis_vector(scene.up_axis));
        if let Some(inspection) = inspection_state.as_ref() {
            camera.apply_inspection_pose(bounds, inspection.camera());
        }
        let models = transforms
            .iter()
            .zip(&camera_aligned)
            .map(|(transform, aligned)| gpu_model(transform, 0.0, &camera, *aligned))
            .collect::<Vec<_>>();
        let model_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("museum model transforms"),
            contents: bytemuck::cast_slice(&models),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("museum indices"),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let camera_uniform = CameraUniform::new(
            &camera_view(&camera, camera.matrix(width as f32 / height as f32)),
            true,
            active_lights(&scene, level_partitions.as_ref(), active_section),
            0.0,
        );
        let camera_buffer =
            stalker_gpu::camera_uniform_buffer(&device, &camera_uniform, "museum camera");
        // Shader, bind group layouts, and every blend/cull pipeline come from
        // the shared JSR-184 layer, so the museum and the native host cannot
        // drift apart on render state.
        let pipelines = stalker_gpu::Jsr184Pipelines::new(&device, format, "museum");
        let camera_bind_group = pipelines.layouts.camera_bind_group(
            &device,
            &camera_buffer,
            "museum camera bind group",
        );
        // Level scope needs one resident camera uniform per section so each
        // draw can select its owning room's light slice; the shared frame
        // layer rewrites the pose fields every level-scope frame.
        let section_cameras = SectionLightCameras::new(
            &device,
            &pipelines.layouts,
            &scene,
            level_partitions.as_ref(),
            "museum",
        );
        let primitive_partition_slots = level_partitions
            .as_ref()
            .map(|partitions| partitions.primitive_slots(scene.primitives.len()))
            .unwrap_or_else(|| vec![None; scene.primitives.len()]);
        let fly_room_spheres = level_partitions
            .as_ref()
            .map(|partitions| {
                partitions
                    .sections
                    .iter()
                    .map(|section| {
                        (
                            Vec3::from_array(section.bounds.center),
                            section.bounds.radius,
                        )
                    })
                    .collect()
            })
            .unwrap_or_default();
        let (material_bind_groups, material_texture_bytes) =
            material_bind_groups(&device, &queue, &pipelines.layouts, &scene, texture_images);
        let material_blending_modes = scene
            .materials
            .iter()
            .map(|material| material.blending_mode)
            .collect();
        let material_cull_back_faces = scene
            .materials
            .iter()
            .map(|material| material.cull_back_faces.unwrap_or(scene.cull_back_faces))
            .collect();
        let depth = stalker_gpu::DepthTexture::new(&device, width, height, "museum depth texture");
        // A live game composites the recovered 176x208 chrome over the frame.
        let overlay = game.as_ref().map(|_| {
            stalker_gpu::OverlayRenderer::new(
                &device,
                format,
                stalker_present::FAITHFUL_LOGICAL_WIDTH,
                stalker_present::FAITHFUL_LOGICAL_HEIGHT,
                "play chrome",
            )
        });
        // A cross-map exhibit scene opens directly in exhibit scope (its only
        // scope) with that scope's hidden-sky default.
        let render_scope = if exhibit_level_count.is_some() {
            RenderScope::Exhibit
        } else {
            RenderScope::Section
        };
        Ok(Self {
            canvas,
            renderer_backend,
            surface,
            device,
            queue,
            config,
            pipelines,
            vertex_buffer,
            model_buffer,
            index_buffer,
            transforms,
            camera_aligned,
            vertex_ranges,
            live_primitives,
            draws,
            material_bind_groups,
            material_blending_modes,
            material_cull_back_faces,
            camera_buffer,
            camera_bind_group,
            section_cameras,
            primitive_partition_slots,
            primitive_is_sky,
            render_scope,
            sky_visible: render_scope.default_sky_visible(),
            exhibit_level_count,
            fly_room_spheres,
            material_texture_bytes,
            depth,
            camera,
            bounds,
            pressed_keys: HashSet::new(),
            drag_button: None,
            fly_pointer_buttons: 0,
            last_pointer: Vec2::ZERO,
            last_frame_ms: 0.0,
            animation_duration_ms: scene.animation_duration_ms,
            standalone_animation_time_ms: 0.0,
            animation_playing: scene.animation_duration_ms.is_some(),
            running: true,
            capture_in_progress: false,
            // Museum rotation is two-sided by default. Both orientations draw
            // in one depth-tested pass, so the nearest surface wins; recovered
            // source culling remains available as an explicit comparison mode.
            show_back_faces: true,
            scene,
            level_partitions,
            inspection_state,
            game,
            overlay,
            fixed_surface,
        })
    }

    fn active_section_index(&self) -> Option<usize> {
        if let Some(game) = &self.game {
            return Some(game.section_index());
        }
        self.inspection_state
            .as_ref()
            .map(InspectionState::section_index)
    }

    fn active_partition(&self) -> Option<&LevelSectionPartition> {
        self.level_partitions
            .as_ref()?
            .section(self.active_section_index()?)
    }

    /// The bounds the camera frames on reset: the active room in section
    /// scope, the whole resident level in level scope.
    fn framing_bounds(&self) -> stalker_scene::Bounds {
        self.render_scope
            .framing_bounds(self.bounds, self.scene.bounds)
    }

    /// Level scope widens only the far clip plane to the whole level so
    /// distant rooms stay visible during cross-room flight.
    fn far_clip_radius(&self) -> Option<f32> {
        self.render_scope.far_clip_radius(self.scene.bounds.radius)
    }

    /// The shared scope-dependent visibility facts of the current frame.
    fn frame_scope(&self) -> FrameScope<'_> {
        FrameScope {
            scope: self.render_scope,
            sky_visible: self.sky_visible,
            active_range: self
                .active_partition()
                .map(|partition| &partition.primitive_range),
        }
    }

    /// The radius fly speed scales with this frame: a smooth locality-based
    /// blend of every resident room's scale, so crossing a room or map
    /// boundary never snaps the speed. Standalone scenes have no rooms and
    /// keep the historical framing-radius speed. Orbit behavior is untouched
    /// -- `camera.radius` still drives zoom limits and reset framing.
    fn fly_speed_radius(&self) -> f32 {
        locality_fly_radius(
            &self.fly_room_spheres,
            self.camera.position,
            self.camera.radius,
        )
    }

    fn animation_time_ms(&self) -> f32 {
        if let Some(game) = &self.game {
            // The game's world clock (frozen while paused or in dialogue) is
            // what recovered world animation advances on.
            return game.animation_time_ms();
        }
        self.inspection_state.as_ref().map_or(
            self.standalone_animation_time_ms,
            InspectionState::animation_time_milliseconds,
        )
    }

    fn set_animation_time_ms(&mut self, time_ms: f32) {
        if self.game.is_some() {
            return;
        }
        if let Some(inspection) = self.inspection_state.as_mut() {
            inspection.set_animation_time(time_ms);
        } else {
            self.standalone_animation_time_ms = time_ms.max(0.0);
        }
    }

    fn sync_inspection_camera(&mut self) {
        if let Some(inspection) = self.inspection_state.as_mut() {
            inspection.update_camera(self.camera.inspection_pose());
        }
    }

    fn resize(&mut self) {
        // The faithful game canvas never follows the client size; the page
        // scales the fixed logical surface up instead.
        if self.fixed_surface.is_some() {
            return;
        }
        let (width, height) =
            canvas_surface_size(&self.canvas, self.device.limits().max_texture_dimension_2d);
        if width != self.config.width || height != self.config.height {
            self.config.width = width;
            self.config.height = height;
            self.canvas.set_width(width);
            self.canvas.set_height(height);
            self.surface.configure(&self.device, &self.config);
            self.depth =
                stalker_gpu::DepthTexture::new(&self.device, width, height, "museum depth texture");
        }
    }

    fn update(&mut self, timestamp_ms: f64) {
        self.update_game(timestamp_ms);
        let delta = if self.last_frame_ms == 0.0 {
            0.0
        } else {
            ((timestamp_ms - self.last_frame_ms) / 1000.0).min(0.1) as f32
        };
        self.last_frame_ms = timestamp_ms;
        if self.animation_playing && delta > 0.0 {
            let mut animation_time_ms = self.animation_time_ms() + delta * 1_000.0;
            if let Some(duration) = self
                .animation_duration_ms
                .filter(|duration| *duration > 0.0)
            {
                animation_time_ms = animation_time_ms.rem_euclid(duration);
            }
            self.set_animation_time_ms(animation_time_ms);
        }
        if self.camera.mode == CameraMode::Fly && delta > 0.0 {
            let forward = self.camera.forward();
            let right = forward.cross(self.camera.up).normalize_or_zero();
            let mut movement = Vec3::ZERO;
            if self.pressed_keys.contains("KeyW") {
                movement += forward;
            }
            if self.pressed_keys.contains("KeyS") {
                movement -= forward;
            }
            if self.pressed_keys.contains("KeyD") {
                movement += right;
            }
            if self.pressed_keys.contains("KeyA") {
                movement -= right;
            }
            if self.pressed_keys.contains("KeyE") {
                movement += self.camera.up;
            }
            if self.pressed_keys.contains("KeyQ") {
                movement -= self.camera.up;
            }
            let boost = if self.pressed_keys.contains("ShiftLeft")
                || self.pressed_keys.contains("ShiftRight")
            {
                4.0
            } else {
                1.0
            };
            // Speed follows the smooth locality-based room scale rather than
            // the active section's radius, so flight through a whole level or
            // a cross-map exhibit never snaps at room or map boundaries;
            // Shift boost multiplies it as before.
            let speed_radius = self.fly_speed_radius();
            self.camera.position += movement.normalize_or_zero()
                * speed_radius
                * FLY_KEYBOARD_RADII_PER_SECOND
                * boost
                * delta;
            // Pointer locomotion is intentionally slower than W/S so a held
            // mouse button is useful for inspecting a model rather than
            // immediately flying through it. PointerEvent.buttons uses bit 0
            // for LMB and bit 1 for RMB; holding both cancels locomotion.
            let pointer_direction = fly_pointer_direction(self.fly_pointer_buttons);
            self.camera.position +=
                forward * speed_radius * FLY_POINTER_RADII_PER_SECOND * pointer_direction * delta;
        }
        self.sync_inspection_camera();
    }

    fn background_color(&self) -> wgpu::Color {
        scoped_background_color(
            self.render_scope,
            self.active_partition()
                .map(|partition| partition.background_color),
        )
    }

    fn primitive_visible_at(&self, primitive_index: usize) -> bool {
        if let Some(game) = &self.game {
            if game.enemy_primitive_hidden(primitive_index) {
                return false;
            }
        }
        scoped_primitive_visible_at(
            &self.scene,
            &self.live_primitives,
            &self.frame_scope(),
            &self.primitive_is_sky,
            primitive_index,
            self.animation_time_ms(),
        )
    }

    fn prepare_gpu_state(&mut self, width: u32, height: u32) {
        let animation_time_ms = self.animation_time_ms();
        let active_section = self.active_section_index();
        let matrix = self
            .camera
            .scoped_matrix(width as f32 / height as f32, self.far_clip_radius());
        let view = camera_view(&self.camera, matrix);
        self.queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::bytes_of(&CameraUniform::new(
                &view,
                self.show_back_faces,
                active_lights(&self.scene, self.level_partitions.as_ref(), active_section),
                animation_time_ms,
            )),
        );
        // Level and exhibit scope refresh every section's camera uniform with
        // the shared pose and that section's own light slice, so a draw is
        // lit by the room that placed it rather than by the active room.
        if self.render_scope != RenderScope::Section {
            self.section_cameras.refresh(
                &self.queue,
                &self.scene.lights,
                &view,
                self.show_back_faces,
                animation_time_ms,
            );
        }
        if stalker_gpu::needs_model_stream_update(&self.scene) {
            let models = self
                .transforms
                .iter()
                .zip(&self.camera_aligned)
                .map(|(transform, aligned)| {
                    gpu_model(transform, animation_time_ms, &self.camera, *aligned)
                })
                .collect::<Vec<_>>();
            self.queue
                .write_buffer(&self.model_buffer, 0, bytemuck::cast_slice(&models));
        }
        if stalker_gpu::needs_vertex_stream_update(&self.scene, &self.live_primitives) {
            let vertices = stalker_gpu::frame_vertices(
                &self.scene,
                &self.live_primitives,
                &self.vertex_ranges,
                animation_time_ms,
            );
            self.queue
                .write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(&vertices));
        }
    }

    /// The scene pass plus, for a live game, the chrome overlay pass — the
    /// same composition the swapchain frame and every capture use.
    fn encode_frame(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color_view: &wgpu::TextureView,
        depth: &stalker_gpu::DepthTexture,
    ) {
        // The overlay texture is a view of the chrome surface: refresh it
        // here so a screen opened by a key that landed between animation
        // frames still composites as itself.
        self.sync_chrome_overlay();
        self.encode_scene_pass(encoder, color_view, depth);
        if let Some(overlay) = self.overlay.as_ref() {
            overlay.encode(encoder, color_view);
        }
    }

    fn encode_scene_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color_view: &wgpu::TextureView,
        depth: &stalker_gpu::DepthTexture,
    ) {
        stalker_gpu::encode_scene_pass(
            encoder,
            color_view,
            depth,
            &stalker_gpu::ScenePassResources {
                pipelines: &self.pipelines,
                camera_bind_group: &self.camera_bind_group,
                vertex_buffer: &self.vertex_buffer,
                model_buffer: &self.model_buffer,
                index_buffer: &self.index_buffer,
                draws: &self.draws,
                material_bind_groups: &self.material_bind_groups,
                material_blending_modes: &self.material_blending_modes,
                material_cull_back_faces: &self.material_cull_back_faces,
                show_back_faces: self.show_back_faces,
                clear_color: self.background_color(),
                section_cameras: (self.render_scope != RenderScope::Section
                    && !self.section_cameras.is_empty())
                .then_some((
                    self.primitive_partition_slots.as_slice(),
                    &self.section_cameras,
                )),
                label: "museum render pass",
            },
            |primitive_index| self.primitive_visible_at(primitive_index),
        );
    }

    fn render(&mut self, timestamp_ms: f64) {
        if self.capture_in_progress {
            return;
        }
        self.resize();
        self.update(timestamp_ms);
        self.prepare_gpu_state(self.config.width, self.config.height);
        let frame = match self.surface.get_current_texture() {
            Ok(frame) => frame,
            Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                self.surface.configure(&self.device, &self.config);
                return;
            }
            Err(_) => return,
        };
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("museum frame"),
            });
        self.encode_frame(&mut encoder, &view, &self.depth);
        self.queue.submit(Some(encoder.finish()));
        frame.present();
    }
}

#[wasm_bindgen]
pub struct Viewer {
    app: Rc<RefCell<App>>,
}

struct RenderCaptureGuard {
    app: Rc<RefCell<App>>,
}

impl RenderCaptureGuard {
    fn acquire(app: &Rc<RefCell<App>>) -> Result<Self, JsValue> {
        let mut state = app.borrow_mut();
        if state.capture_in_progress {
            return Err(JsValue::from_str("another renderer capture is in progress"));
        }
        state.capture_in_progress = true;
        drop(state);
        Ok(Self {
            app: Rc::clone(app),
        })
    }
}

impl Drop for RenderCaptureGuard {
    fn drop(&mut self) {
        self.app.borrow_mut().capture_in_progress = false;
    }
}

#[wasm_bindgen]
impl Viewer {
    /// Reports the backend that actually created the adapter. Browser tests
    /// use this instead of assuming that a launch flag selected WebGPU/GL.
    pub fn renderer_backend(&self) -> String {
        self.app.borrow().renderer_backend.to_owned()
    }

    pub fn stop(&self) {
        self.app.borrow_mut().running = false;
    }

    pub fn set_camera_mode(&self, mode: &str) -> Result<(), JsValue> {
        let mut app = self.app.borrow_mut();
        match mode {
            "orbit" => {
                app.camera.leave_fly();
                app.fly_pointer_buttons = 0;
                if let Some(document) = web_sys::window().and_then(|window| window.document()) {
                    document.exit_pointer_lock();
                }
            }
            "fly" => {
                app.camera.mode = CameraMode::Fly;
            }
            _ => return Err(JsValue::from_str("camera mode must be orbit or fly")),
        }
        app.sync_inspection_camera();
        Ok(())
    }

    pub fn camera_mode(&self) -> String {
        match self.app.borrow().camera.mode {
            CameraMode::Orbit => "orbit",
            CameraMode::Fly => "fly",
        }
        .to_owned()
    }

    pub fn reset_camera(&self) {
        let mut app = self.app.borrow_mut();
        let bounds = app.framing_bounds();
        app.camera.reset(bounds);
        app.sync_inspection_camera();
    }

    /// Selects what a level frame draws: `"section"` renders only the active
    /// room against its recovered background; `"level"` renders every
    /// resident room simultaneously against black, each lit by its own
    /// section's lights; `"exhibit"` is the cross-map equivalent and is the
    /// only scope an exhibit scene renders in (its resident scene is a union
    /// of placed maps with no per-room navigation). Entering a scope applies
    /// its default sky-mesh visibility; `set_sky_visible` may override it
    /// afterwards. The camera is deliberately left untouched so switching
    /// scope mid-flight never snaps the view.
    pub fn set_render_scope(&self, scope: &str) -> Result<(), JsValue> {
        let mut app = self.app.borrow_mut();
        let scope = match scope {
            "section" => RenderScope::Section,
            "level" => RenderScope::Level,
            "exhibit" => RenderScope::Exhibit,
            _ => {
                return Err(JsValue::from_str(
                    "render scope must be section, level, or exhibit",
                ))
            }
        };
        match scope {
            RenderScope::Section | RenderScope::Level if app.exhibit_level_count.is_some() => {
                return Err(JsValue::from_str(
                    "exhibit scenes render only in exhibit scope",
                ));
            }
            RenderScope::Level if app.level_partitions.is_none() => {
                return Err(JsValue::from_str("viewer is not a level scene"));
            }
            RenderScope::Exhibit if app.exhibit_level_count.is_none() => {
                return Err(JsValue::from_str("viewer is not an exhibit scene"));
            }
            _ => {}
        }
        app.render_scope = scope;
        app.sky_visible = scope.default_sky_visible();
        Ok(())
    }

    pub fn render_scope(&self) -> String {
        match self.app.borrow().render_scope {
            RenderScope::Section => "section",
            RenderScope::Level => "level",
            RenderScope::Exhibit => "exhibit",
        }
        .to_owned()
    }

    /// How many placed maps a cross-map exhibit scene holds; zero for
    /// ordinary standalone and single-level scenes.
    pub fn exhibit_level_count(&self) -> usize {
        self.app.borrow().exhibit_level_count.unwrap_or(0)
    }

    /// The resident GPU allocation sizes of this scene, for evidence and
    /// memory-budget reporting: geometry and instance buffers, uploaded
    /// material texture bytes, and the per-section camera uniforms.
    pub fn resident_buffer_report_json(&self) -> Result<String, JsValue> {
        let app = self.app.borrow();
        let camera_uniform_size = std::mem::size_of::<CameraUniform>() as u64;
        serde_json::to_string(&ResidentBufferReport {
            vertex_bytes: app.vertex_buffer.size(),
            index_bytes: app.index_buffer.size(),
            model_bytes: app.model_buffer.size(),
            material_texture_bytes: app.material_texture_bytes,
            camera_uniform_bytes: camera_uniform_size * (1 + app.section_cameras.len() as u64),
            primitives: app.scene.primitives.len(),
            materials: app.scene.materials.len(),
            lights: app.scene.lights.len(),
            sections: app
                .level_partitions
                .as_ref()
                .map_or(0, |partitions| partitions.sections.len()),
            exhibit_levels: app.exhibit_level_count.unwrap_or(0),
        })
        .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    /// Shows or hides the recovered sky meshes (the Z1 threshold-zero
    /// white-emissive room boxes). They enclose whole rooms, so hiding them
    /// is how a multi-room view or an outside-in thumbnail sees interiors.
    pub fn set_sky_visible(&self, visible: bool) {
        self.app.borrow_mut().sky_visible = visible;
    }

    pub fn sky_visible(&self) -> bool {
        self.app.borrow().sky_visible
    }

    /// Selects an already-uploaded level section. Geometry, textures, viewer
    /// controls, and animation state stay resident; `reset_camera` only frames
    /// the destination room when requested by navigation UI.
    pub fn set_level_section(
        &self,
        section_index: usize,
        reset_camera: bool,
    ) -> Result<(), JsValue> {
        let mut app = self.app.borrow_mut();
        let section = app
            .level_partitions
            .as_ref()
            .and_then(|partitions| {
                partitions
                    .sections
                    .iter()
                    .find(|section| section.index == section_index)
            })
            .cloned()
            .ok_or_else(|| {
                JsValue::from_str(&format!("level section {section_index} is absent"))
            })?;
        app.inspection_state
            .as_mut()
            .ok_or_else(|| JsValue::from_str("viewer is not a level scene"))?
            .select_section(section_index, reset_camera)?;
        app.bounds = section.bounds;
        if reset_camera {
            let mode = app.camera.mode;
            app.camera.reset(section.bounds);
            app.camera.mode = mode;
        } else {
            app.camera.radius = section.bounds.radius.max(0.0001);
        }
        app.sync_inspection_camera();
        Ok(())
    }

    /// Enters a resident section at the exact camera position and initial yaw
    /// recovered for its destination viewpoint. The current orbit/fly choice,
    /// animation clock, and inspection settings are deliberately preserved.
    pub fn enter_level_viewpoint(
        &self,
        section_index: usize,
        viewpoint_index: usize,
    ) -> Result<(), JsValue> {
        let mut app = self.app.borrow_mut();
        let section = app
            .level_partitions
            .as_ref()
            .and_then(|partitions| {
                partitions
                    .sections
                    .iter()
                    .find(|section| section.index == section_index)
            })
            .cloned()
            .ok_or_else(|| {
                JsValue::from_str(&format!("level section {section_index} is absent"))
            })?;
        app.inspection_state
            .as_mut()
            .ok_or_else(|| JsValue::from_str("viewer is not a level scene"))?
            .enter_viewpoint(section_index, viewpoint_index)?;
        let pose = app
            .inspection_state
            .as_ref()
            .expect("viewpoint entry proved inspection state exists")
            .camera();
        app.bounds = section.bounds;
        app.camera.apply_inspection_pose(section.bounds, pose);
        app.sync_inspection_camera();
        Ok(())
    }

    pub fn level_viewpoint_count(&self, section_index: usize) -> Result<usize, JsValue> {
        self.app
            .borrow()
            .inspection_state
            .as_ref()
            .and_then(|inspection| inspection.viewpoint_count(section_index))
            .ok_or_else(|| JsValue::from_str(&format!("level section {section_index} is absent")))
    }

    pub fn level_section(&self) -> Result<usize, JsValue> {
        self.app
            .borrow()
            .inspection_state
            .as_ref()
            .map(InspectionState::section_index)
            .ok_or_else(|| JsValue::from_str("viewer is not a level scene"))
    }

    pub fn level_section_count(&self) -> usize {
        self.app
            .borrow()
            .inspection_state
            .as_ref()
            .map_or(0, InspectionState::section_count)
    }

    pub fn level_section_primitive_count(&self) -> usize {
        self.app
            .borrow()
            .active_partition()
            .map_or(0, |partition| partition.primitive_range.len())
    }

    /// Renders the current room into a copyable offscreen target and returns
    /// tightly packed RGBA pixels. Browser canvas serialization is not used:
    /// WebGPU/WebGL may discard a swapchain image immediately after present.
    ///
    /// The readback buffer is `MAP_READ | COPY_DST` and receives the texture
    /// copy directly; WebGPU permits that combination, and it avoids
    /// `wgpu::util::DownloadBuffer`'s intermediate buffer-to-buffer copy.
    pub async fn capture_thumbnail_rgba(
        &self,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, JsValue> {
        if width == 0 || height == 0 || width > 2_048 || height > 2_048 {
            return Err(JsValue::from_str(
                "thumbnail dimensions must be between 1 and 2048",
            ));
        }
        let _capture_guard = RenderCaptureGuard::acquire(&self.app)?;
        let bytes_per_row = width
            .checked_mul(4)
            .ok_or_else(|| JsValue::from_str("thumbnail row size overflow"))?;
        let padded_bytes_per_row = bytes_per_row.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        // The offscreen texture and depth attachment stay alive in this tuple
        // until the mapping resolves; the submitted pass reads them on the
        // GPU timeline after this function has already awaited.
        let (readback, format, device, _texture, _depth) = {
            let mut app = self.app.borrow_mut();
            app.device.push_error_scope(wgpu::ErrorFilter::Validation);
            app.prepare_gpu_state(width, height);
            let texture = app.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("museum thumbnail color"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: app.config.format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                view_formats: &[],
            });
            let color_view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let depth = stalker_gpu::DepthTexture::new(
                &app.device,
                width,
                height,
                "museum thumbnail depth",
            );
            let buffer_size = u64::from(padded_bytes_per_row) * u64::from(height);
            let readback = app.device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("museum thumbnail readback"),
                size: buffer_size,
                usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                mapped_at_creation: false,
            });
            let mut encoder = app
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("museum thumbnail encoder"),
                });
            app.encode_frame(&mut encoder, &color_view, &depth);
            encoder.copy_texture_to_buffer(
                texture.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &readback,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(padded_bytes_per_row),
                        rows_per_image: None,
                    },
                },
                wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
            );
            app.queue.submit(Some(encoder.finish()));
            (
                readback,
                app.config.format,
                app.device.clone(),
                texture,
                depth,
            )
        };
        if let Some(error) = device.pop_error_scope().await {
            return Err(JsValue::from_str(&format!(
                "thumbnail GPU validation failed: {error}"
            )));
        }
        let (map_sender, map_receiver) = futures_channel::oneshot::channel();
        readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = map_sender.send(result);
            });
        map_receiver
            .await
            .map_err(|_| JsValue::from_str("thumbnail readback callback was dropped"))?
            .map_err(|error| {
                JsValue::from_str(&format!(
                    "thumbnail readback failed for {format:?}: {error}"
                ))
            })?;
        let bgra = matches!(
            format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        let rgba = {
            let mapped = readback.slice(..).get_mapped_range();
            let mut rgba = Vec::with_capacity(bytes_per_row as usize * height as usize);
            for row in mapped.chunks_exact(padded_bytes_per_row as usize) {
                let row = &row[..bytes_per_row as usize];
                if bgra {
                    for pixel in row.chunks_exact(4) {
                        rgba.extend_from_slice(&[pixel[2], pixel[1], pixel[0], pixel[3]]);
                    }
                } else {
                    rgba.extend_from_slice(row);
                }
            }
            rgba
        };
        readback.unmap();
        Ok(rgba)
    }

    /// Serializes only the user's inspection transform so a texture/build
    /// variant can be reloaded without snapping the model back to its default.
    pub fn camera_state_json(&self) -> Result<String, JsValue> {
        let camera = &self.app.borrow().camera;
        serde_json::to_string(&CameraState {
            mode: match camera.mode {
                CameraMode::Orbit => "orbit",
                CameraMode::Fly => "fly",
            }
            .to_owned(),
            target: camera.target.to_array(),
            position: camera.position.to_array(),
            yaw: camera.yaw,
            pitch: camera.pitch,
            distance: camera.distance,
        })
        .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    pub fn set_camera_state_json(&self, state: &str) -> Result<(), JsValue> {
        let state: CameraState = serde_json::from_str(state)
            .map_err(|error| JsValue::from_str(&format!("invalid camera state: {error}")))?;
        let finite = state
            .target
            .into_iter()
            .chain(state.position)
            .all(f32::is_finite)
            && [state.yaw, state.pitch, state.distance]
                .into_iter()
                .all(f32::is_finite);
        if !finite || state.distance <= 0.0 {
            return Err(JsValue::from_str("camera state contains invalid values"));
        }
        let mut app = self.app.borrow_mut();
        app.camera.mode = match state.mode.as_str() {
            "orbit" => CameraMode::Orbit,
            "fly" => CameraMode::Fly,
            _ => return Err(JsValue::from_str("camera state has an invalid mode")),
        };
        app.camera.target = Vec3::from_array(state.target);
        app.camera.position = Vec3::from_array(state.position);
        app.camera.yaw = state.yaw;
        app.camera.pitch = state.pitch;
        app.camera.distance = state.distance;
        if app.camera.mode == CameraMode::Orbit {
            app.camera.update_orbit_position();
        }
        app.sync_inspection_camera();
        Ok(())
    }

    /// Controls the museum-only inspection override. Disabling it restores
    /// the material's recovered game culling and lighting behavior.
    pub fn set_show_back_faces(&self, show: bool) {
        self.app.borrow_mut().show_back_faces = show;
    }

    pub fn show_back_faces(&self) -> bool {
        self.app.borrow().show_back_faces
    }

    pub fn set_animation_playing(&self, playing: bool) {
        self.app.borrow_mut().animation_playing = playing;
    }

    pub fn set_animation_time_ms(&self, time_ms: f32) {
        let mut app = self.app.borrow_mut();
        let normalized = app
            .animation_duration_ms
            .filter(|duration| *duration > 0.0)
            .map_or(0.0, |duration| time_ms.rem_euclid(duration));
        app.set_animation_time_ms(normalized);
    }

    pub fn animation_duration_ms(&self) -> f32 {
        self.app.borrow().animation_duration_ms.unwrap_or(0.0)
    }

    pub fn animation_time_ms(&self) -> f32 {
        self.app.borrow().animation_time_ms()
    }
}

fn add_event<F>(target: &web_sys::EventTarget, name: &str, callback: F) -> Result<(), JsValue>
where
    F: FnMut(web_sys::Event) + 'static,
{
    let closure = Closure::<dyn FnMut(web_sys::Event)>::new(callback);
    target.add_event_listener_with_callback(name, closure.as_ref().unchecked_ref())?;
    closure.forget();
    Ok(())
}

fn attach_events(app: &Rc<RefCell<App>>) -> Result<(), JsValue> {
    let canvas_target: web_sys::EventTarget = app.borrow().canvas.clone().into();
    let pointer_app = Rc::clone(app);
    add_event(&canvas_target, "pointerdown", move |event| {
        let event: PointerEvent = event.unchecked_into();
        event.prevent_default();
        let mut app = pointer_app.borrow_mut();
        app.drag_button = Some(event.button());
        app.fly_pointer_buttons = event.buttons();
        app.last_pointer = Vec2::new(event.client_x() as f32, event.client_y() as f32);
        if app.camera.mode == CameraMode::Fly {
            // Browsers only grant pointer lock from a trusted user gesture.
            // Entering Fly after the asynchronous level load is therefore too
            // early; acquire it on the first click instead so rotation is not
            // limited by the edge of the screen.
            app.canvas.request_pointer_lock();

            // A short click can begin and end between animation frames. Give
            // it a small deterministic step while retaining the slower held
            // LMB/RMB locomotion in `App::update`.
            let direction = match event.button() {
                0 => 1.0,
                2 => -1.0,
                _ => 0.0,
            };
            let forward = app.camera.forward();
            let distance = app.fly_speed_radius() * FLY_POINTER_CLICK_RADII * direction;
            app.camera.position += forward * distance;
            app.camera.target = app.camera.position + forward * app.camera.distance;
        }
        let _ = app.canvas.set_pointer_capture(event.pointer_id());
    })?;
    let pointer_app = Rc::clone(app);
    add_event(&canvas_target, "pointerup", move |event| {
        let event: PointerEvent = event.unchecked_into();
        let mut app = pointer_app.borrow_mut();
        app.drag_button = None;
        app.fly_pointer_buttons = event.buttons();
        drop(app);
        let _ = pointer_app
            .borrow()
            .canvas
            .release_pointer_capture(event.pointer_id());
    })?;
    let pointer_app = Rc::clone(app);
    add_event(&canvas_target, "pointercancel", move |_| {
        let mut app = pointer_app.borrow_mut();
        app.drag_button = None;
        app.fly_pointer_buttons = 0;
    })?;
    let pointer_app = Rc::clone(app);
    add_event(&canvas_target, "pointermove", move |event| {
        let event: PointerEvent = event.unchecked_into();
        let mut app = pointer_app.borrow_mut();
        if app.camera.mode == CameraMode::Fly {
            app.camera.yaw += event.movement_x() as f32 * 0.003;
            app.camera.pitch =
                (app.camera.pitch + event.movement_y() as f32 * 0.003).clamp(-1.52, 1.52);
            return;
        }
        let current = Vec2::new(event.client_x() as f32, event.client_y() as f32);
        let delta = current - app.last_pointer;
        app.last_pointer = current;
        match app.drag_button {
            Some(0) => {
                app.camera.yaw -= delta.x * 0.008;
                app.camera.pitch = (app.camera.pitch + delta.y * 0.008).clamp(-1.52, 1.52);
                app.camera.update_orbit_position();
            }
            Some(2) => {
                // The pan plane must be built against the *scene's* up axis.
                // This used to hardcode `Vec3::Y`, which tilted the pan out of
                // plane for every Z-up Mascot model and collapsed it entirely
                // as the view approached +/-Y. The shared camera's screen_axes
                // is the same computation the sprite path uses, and it is
                // unit-tested natively -- which this wasm-only file cannot be.
                let axes = app.camera.screen_axes();
                let scale = app.camera.distance * 0.0018;
                app.camera.target += (-axes.right * delta.x + axes.up * delta.y) * scale;
                app.camera.update_orbit_position();
            }
            _ => {}
        }
    })?;
    let wheel_app = Rc::clone(app);
    add_event(&canvas_target, "wheel", move |event| {
        let event: WheelEvent = event.unchecked_into();
        event.prevent_default();
        let mut app = wheel_app.borrow_mut();
        if app.camera.mode == CameraMode::Orbit {
            app.camera.distance = (app.camera.distance * (event.delta_y() as f32 * 0.001).exp())
                .clamp(app.camera.radius * 0.05, app.camera.radius * 100.0);
            app.camera.update_orbit_position();
        }
    })?;
    add_event(&canvas_target, "contextmenu", |event| {
        // RMB is a fly-navigation input, not a request for the browser menu.
        event.prevent_default()
    })?;

    let window = web_sys::window().ok_or_else(|| JsValue::from_str("window is unavailable"))?;
    let document = window
        .document()
        .ok_or_else(|| JsValue::from_str("document is unavailable"))?;
    let document_target: web_sys::EventTarget = document.clone().into();
    let pointer_lock_app = Rc::clone(app);
    add_event(&document_target, "pointerlockchange", move |_| {
        if document.pointer_lock_element().is_none() {
            let mut app = pointer_lock_app.borrow_mut();
            app.camera.leave_fly();
            app.fly_pointer_buttons = 0;
        }
    })?;
    let window_target: web_sys::EventTarget = window.into();
    let blur_app = Rc::clone(app);
    add_event(&window_target, "blur", move |_| {
        let mut app = blur_app.borrow_mut();
        app.pressed_keys.clear();
        app.drag_button = None;
        app.fly_pointer_buttons = 0;
    })?;
    let key_app = Rc::clone(app);
    add_event(&window_target, "keydown", move |event| {
        let event: KeyboardEvent = event.unchecked_into();
        let mut app = key_app.borrow_mut();
        if event.code() == "Escape" {
            app.camera.leave_fly();
            app.fly_pointer_buttons = 0;
            if let Some(document) = web_sys::window().and_then(|window| window.document()) {
                document.exit_pointer_lock();
            }
        }
        app.pressed_keys.insert(event.code());
        if event.code() == "KeyR" || event.code() == "KeyF" {
            let bounds = app.framing_bounds();
            app.camera.reset(bounds);
        }
    })?;
    let key_app = Rc::clone(app);
    add_event(&window_target, "keyup", move |event| {
        let event: KeyboardEvent = event.unchecked_into();
        key_app.borrow_mut().pressed_keys.remove(&event.code());
    })?;
    Ok(())
}

fn start_render_loop(app: Rc<RefCell<App>>) -> Result<(), JsValue> {
    type RenderCallback = Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>>;
    let callback: RenderCallback = Rc::new(RefCell::new(None));
    let callback_clone = Rc::clone(&callback);
    let app_clone = Rc::clone(&app);
    *callback_clone.borrow_mut() = Some(Closure::wrap(Box::new(move |timestamp: f64| {
        if !app_clone.borrow().running {
            return;
        }
        app_clone.borrow_mut().render(timestamp);
        if let (Some(window), Some(callback)) = (web_sys::window(), callback.borrow().as_ref()) {
            let _ = window.request_animation_frame(callback.as_ref().unchecked_ref());
        }
    }) as Box<dyn FnMut(f64)>));
    let window = web_sys::window().ok_or_else(|| JsValue::from_str("window is unavailable"))?;
    window.request_animation_frame(
        callback_clone
            .borrow()
            .as_ref()
            .expect("render callback")
            .as_ref()
            .unchecked_ref(),
    )?;
    std::mem::forget(callback_clone);
    Ok(())
}

/// One parsed level model plus its browser-decoded texture handles, in the
/// shared composition's generic asset shape.
type JsLevelModelAsset = LevelModelAsset<JsValue>;

/// Builds every section from one exact build manifest into a single GPU-ready
/// scene through the shared `stalker-scene` composition, then seeds the shared
/// navigation runtime for it. Section ranges remain explicit so the viewer can
/// change rooms by selecting resident primitives and lights instead of
/// rebuilding or reloading.
fn assemble_level_scene(
    manifest: &LevelPlacementManifest,
    initial_section_index: usize,
    assets: &HashMap<(String, String), JsLevelModelAsset>,
    sprite_textures: &HashMap<String, JsValue>,
) -> Result<AssembledLevelScene, JsValue> {
    let assembled = stalker_scene::compose::assemble_level_scene(manifest, assets, sprite_textures)
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
    let inspection_runtime =
        level_inspection_runtime(manifest, &assembled.partitions, initial_section_index)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
    let texture_images = js_sys::Array::new();
    for image in assembled.texture_images {
        texture_images.push(&image.unwrap_or(JsValue::UNDEFINED));
    }
    Ok((
        assembled.scene,
        texture_images,
        assembled.live_primitives,
        assembled.sky_primitives,
        assembled.partitions,
        inspection_runtime,
    ))
}

fn array_string(values: &js_sys::Array, index: u32, label: &str) -> Result<String, JsValue> {
    values
        .get(index)
        .as_string()
        .ok_or_else(|| JsValue::from_str(&format!("{label} {index} is not a string")))
}

#[wasm_bindgen]
pub async fn start_z1_viewer(
    canvas: HtmlCanvasElement,
    data: Vec<u8>,
    texture_images: js_sys::Array,
) -> Result<Viewer, JsValue> {
    let scene =
        stalker_scene::from_z1(&data).map_err(|error| JsValue::from_str(&error.to_string()))?;
    start_scene_viewer(
        canvas,
        scene,
        texture_images,
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        None,
    )
    .await
}

#[wasm_bindgen]
pub async fn start_m3g_viewer(
    canvas: HtmlCanvasElement,
    data: Vec<u8>,
    texture_images: js_sys::Array,
) -> Result<Viewer, JsValue> {
    let scene =
        stalker_scene::from_m3g(&data).map_err(|error| JsValue::from_str(&error.to_string()))?;
    start_scene_viewer(
        canvas,
        scene,
        texture_images,
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        None,
    )
    .await
}

#[wasm_bindgen]
pub async fn start_scene_viewer_json(
    canvas: HtmlCanvasElement,
    data: Vec<u8>,
    texture_images: js_sys::Array,
) -> Result<Viewer, JsValue> {
    let scene = serde_json::from_slice(&data)
        .map_err(|error| JsValue::from_str(&format!("invalid SceneV1 JSON: {error}")))?;
    start_scene_viewer(
        canvas,
        scene,
        texture_images,
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        None,
    )
    .await
}

/// Builds one archival room from an exact build-bound placement manifest. It
/// composes recovered source-node selections, character components, sprites,
/// and lights while retaining source animation and Java-derived phase offsets.
/// Dynamic gameplay state is intentionally not simulated.
#[wasm_bindgen]
#[allow(clippy::too_many_arguments)] // wasm-bindgen does not expose a typed Rust asset bundle to JS.
pub async fn start_level_scene_viewer_json(
    canvas: HtmlCanvasElement,
    manifest_data: Vec<u8>,
    section_index: usize,
    model_hashes: js_sys::Array,
    texture_hashes: js_sys::Array,
    model_formats: js_sys::Array,
    model_data: js_sys::Array,
    texture_images: js_sys::Array,
    material_texture_images: js_sys::Array,
    sprite_texture_hashes: js_sys::Array,
    sprite_texture_images: js_sys::Array,
) -> Result<Viewer, JsValue> {
    let manifest: LevelPlacementManifest = serde_json::from_slice(&manifest_data)
        .map_err(|error| JsValue::from_str(&format!("invalid level placement JSON: {error}")))?;
    let asset_count = model_hashes.length();
    if texture_hashes.length() != asset_count
        || model_formats.length() != asset_count
        || model_data.length() != asset_count
        || texture_images.length() != asset_count
        || material_texture_images.length() != asset_count
    {
        return Err(JsValue::from_str(
            "level model, texture, format, data, and image arrays disagree",
        ));
    }
    let mut assets = HashMap::new();
    for index in 0..asset_count {
        let model_sha256 = array_string(&model_hashes, index, "model hash")?;
        let texture_sha256 = array_string(&texture_hashes, index, "texture hash")?;
        let format = array_string(&model_formats, index, "model format")?;
        let bytes = model_data
            .get(index)
            .dyn_into::<js_sys::Uint8Array>()
            .map_err(|_| JsValue::from_str(&format!("model data {index} is not Uint8Array")))?
            .to_vec();
        let scene: Result<stalker_scene::Scene, JsValue> = match format.as_str() {
            "z1" => stalker_scene::from_z1(&bytes)
                .map_err(|error| JsValue::from_str(&error.to_string())),
            "m3g" => stalker_scene::from_m3g(&bytes)
                .map_err(|error| JsValue::from_str(&error.to_string())),
            "scene" => serde_json::from_slice(&bytes)
                .map_err(|error| JsValue::from_str(&format!("invalid SceneV1: {error}"))),
            _ => {
                return Err(JsValue::from_str(&format!(
                    "unsupported level model format {format}"
                )))
            }
        };
        let scene = scene.map_err(|error| {
            JsValue::from_str(&format!(
                "model {model_sha256}: {}",
                error.as_string().unwrap_or_else(|| "parse error".into())
            ))
        })?;
        let per_material_images = material_texture_images
            .get(index)
            .dyn_into::<js_sys::Array>()
            .map_err(|_| {
                JsValue::from_str(&format!("material texture images {index} is not an Array"))
            })?;
        assets.insert(
            (model_sha256, texture_sha256),
            LevelModelAsset {
                scene: Rc::new(scene),
                texture_override_image: Some(texture_images.get(index)),
                material_texture_images: (0..per_material_images.length())
                    .map(|image_index| Some(per_material_images.get(image_index)))
                    .collect(),
            },
        );
    }
    if sprite_texture_hashes.length() != sprite_texture_images.length() {
        return Err(JsValue::from_str(
            "sprite texture hash and image arrays disagree",
        ));
    }
    let mut sprite_textures = HashMap::new();
    for index in 0..sprite_texture_hashes.length() {
        sprite_textures.insert(
            array_string(&sprite_texture_hashes, index, "sprite texture hash")?,
            sprite_texture_images.get(index),
        );
    }
    let (
        scene,
        expanded_texture_images,
        live_primitives,
        sky_primitives,
        level_partitions,
        inspection_runtime,
    ) = assemble_level_scene(&manifest, section_index, &assets, &sprite_textures)?;
    start_scene_viewer(
        canvas,
        scene,
        expanded_texture_images,
        live_primitives,
        sky_primitives,
        Some(level_partitions),
        Some(InspectionState::Runtime(inspection_runtime)),
        None,
        None,
    )
    .await
}

#[allow(clippy::too_many_arguments)] // internal seam mirroring the wasm-bindgen entry points.
async fn start_scene_viewer(
    canvas: HtmlCanvasElement,
    scene: stalker_scene::Scene,
    texture_images: js_sys::Array,
    live_primitives: Vec<Option<LivePrimitive>>,
    placed_sky_primitives: Vec<bool>,
    level_partitions: Option<LevelPartitions>,
    inspection_state: Option<InspectionState>,
    exhibit_level_count: Option<usize>,
    game: Option<GameDriver>,
) -> Result<Viewer, JsValue> {
    std::panic::set_hook(Box::new(|panic| {
        console_error_panic_hook::hook(panic);
        if let Some(loading) = web_sys::window()
            .and_then(|window| window.document())
            .and_then(|document| {
                document
                    .query_selector("[data-viewer-loading], [data-level-loading]")
                    .ok()
                    .flatten()
            })
        {
            loading.set_text_content(Some(&format!("viewer panic: {panic}")));
        }
    }));
    let app = Rc::new(RefCell::new(
        App::new(
            canvas,
            scene,
            &texture_images,
            live_primitives,
            placed_sky_primitives,
            level_partitions,
            inspection_state,
            exhibit_level_count,
            game,
        )
        .await?,
    ));
    // A live game receives input through the engine's InputCommand boundary
    // (the page maps keys/pointer to commands); the museum camera events
    // would fight the gameplay camera every frame.
    if app.borrow().game.is_none() {
        attach_events(&app)?;
    }
    start_render_loop(Rc::clone(&app))?;
    Ok(Viewer { app })
}
