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
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, KeyboardEvent, PointerEvent, WheelEvent};
use wgpu::util::DeviceExt;

use stalker_engine::{InspectionCamera, InspectionRuntime, ENEMY_MOVEMENT_CYCLE_MILLIS};
/// The JSR-184 render state -- shader, layouts, uniforms, pipelines, depth,
/// samplers -- is owned by `stalker-gpu`, level assembly and partitions by
/// `stalker-scene::compose`, and the orbit/fly camera plus render-bundle
/// extraction by `stalker-present`, so the museum viewer and the native host
/// cannot drift apart. What stays here is museum-specific: the canvas
/// surface, browser texture upload, and the DOM event wiring.
use stalker_gpu::{
    active_lights, scoped_background_color, scoped_primitive_visible_at, sky_section_slot,
    CameraUniform, CameraView, Draw, FrameScope, GpuModel, MaterialUniform, RenderScope,
    SectionLightCameras,
};
use stalker_present::driver::{GamePresenter, PrimitiveRoles};
use stalker_present::{
    fly_pointer_direction, fly_speed_scale, level_inspection_runtime, profile_up_axis,
    up_axis_vector, Camera, CameraMode, FLY_KEYBOARD_RADII_PER_SECOND, FLY_POINTER_CLICK_RADII,
    FLY_POINTER_RADII_PER_SECOND,
};
use stalker_scene::compose::{
    LevelModelAsset, LevelPartitions, LevelPlacementManifest, LevelSectionPartition, LivePrimitive,
};

/// Neutral contrast field for composed M3G character inspection.
///
/// The recovered character atlases contain near-black backpack and coat texels.
/// On a black clear they are rendered correctly but disappear perceptually,
/// which makes the rear of a model look as if it was culled. Raw palette nodes
/// such as the synthetic weapon exhibits are not characters and retain the
/// normal black standalone clear.

/// The composed character's own backdrop. `pers.m3g`'s recovered wardrobe is
/// mostly near-black leather and fabric.
/// On a black clear they are rendered correctly but disappear perceptually,
/// which makes the rear of a model look as if it was culled. Raw palette nodes
/// such as the synthetic weapon exhibits are not characters and retain the
/// normal black standalone clear.
const CHARACTER_INSPECTION_BACKGROUND: wgpu::Color = wgpu::Color {
    r: 32.0 / 255.0,
    g: 36.0 / 255.0,
    b: 42.0 / 255.0,
    a: 1.0,
};

/// The browser's WebGPU device is a museum-session resource, not an exhibit
/// resource. Astro swaps exhibit DOM in place, so retaining this handle avoids
/// negotiating a new adapter/device every time Previous or Next is pressed.
/// WebGL2 remains per-canvas: its device is backed by the canvas' GL context
/// and cannot safely migrate to the next surface.
struct SharedWebGpu {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    device_id: u32,
}

thread_local! {
    static SHARED_WEBGPU: RefCell<Option<Rc<SharedWebGpu>>> = const { RefCell::new(None) };
    static NEXT_GPU_DEVICE_ID: RefCell<u32> = const { RefCell::new(1) };
}

struct GpuHandles {
    surface: wgpu::Surface<'static>,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    renderer_backend: &'static str,
    device_id: u32,
}

fn next_gpu_device_id() -> u32 {
    NEXT_GPU_DEVICE_ID.with(|next| {
        let mut next = next.borrow_mut();
        let current = *next;
        *next = next.saturating_add(1);
        current
    })
}

async fn museum_gpu(canvas: HtmlCanvasElement) -> Result<GpuHandles, JsValue> {
    let cached = SHARED_WEBGPU.with(|slot| slot.borrow().clone());
    let instance = cached.as_ref().map_or_else(
        || {
            wgpu::Instance::new(&wgpu::InstanceDescriptor {
                backends: wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL,
                ..Default::default()
            })
        },
        |shared| shared.instance.clone(),
    );
    let surface = instance
        .create_surface(wgpu::SurfaceTarget::Canvas(canvas))
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
    if let Some(shared) = cached {
        return Ok(GpuHandles {
            surface,
            adapter: shared.adapter.clone(),
            device: shared.device.clone(),
            queue: shared.queue.clone(),
            renderer_backend: "webgpu",
            device_id: shared.device_id,
        });
    }

    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions {
            // wgpu's `None` preference does not consider CPU/virtual
            // adapters, while `LowPower` does. That distinction matters for
            // deterministic Chromium/SwiftShader browser tests.
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: Some(&surface),
            force_fallback_adapter: false,
        })
        .await
        .map_err(|_| JsValue::from_str("no WebGPU or WebGL2 adapter is available"))?;
    let backend = adapter.get_info().backend;
    let renderer_backend = match backend {
        wgpu::Backend::BrowserWebGpu => "webgpu",
        wgpu::Backend::Gl => "webgl2",
        _ => "unknown",
    };
    let limits = if backend == wgpu::Backend::Gl {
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
    let device_id = next_gpu_device_id();
    if backend == wgpu::Backend::BrowserWebGpu {
        SHARED_WEBGPU.with(|slot| {
            *slot.borrow_mut() = Some(Rc::new(SharedWebGpu {
                instance,
                adapter: adapter.clone(),
                device: device.clone(),
                queue: queue.clone(),
                device_id,
            }));
        });
    }
    Ok(GpuHandles {
        surface,
        adapter,
        device,
        queue,
        renderer_backend,
        device_id,
    })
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
    /// Bytes of the *distinct* material textures uploaded. Slots sharing one
    /// decoded image share one upload, so this is smaller than the naive
    /// per-slot sum whenever a level places a model more than once.
    material_texture_bytes: u64,
    /// How many distinct textures the material slots resolved to. Compared
    /// against `materials`, this is what makes the deduplication visible: a
    /// level with 217 material slots and 6 distinct textures is sharing.
    distinct_material_textures: usize,
    /// How many builds of this level are held resident at once. Every one of
    /// them, always: there is no working-set bound to evict against.
    resident_builds: usize,
    camera_uniform_bytes: u64,
    primitives: usize,
    materials: usize,
    lights: usize,
    sections: usize,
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
///
/// Material slots that hold the *same* `ImageBitmap` share one upload. The
/// page decodes through a cache keyed by asset URL -- which is the content
/// SHA-256 -- so one bitmap object means one payload, and a level that places
/// a model ninety times stops paying ninety times for its texture. Identity is
/// the object, never the name: two builds ship different bytes under
/// `texobj2.png`, and the exhibit keeps several builds resident.
fn material_bind_groups(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layouts: &stalker_gpu::Jsr184Layouts,
    scene: &stalker_scene::Scene,
    texture_images: &js_sys::Array,
) -> MaterialResidency {
    let images = (0..scene.materials.len())
        .map(|material_index| {
            let value = texture_images.get(material_index as u32);
            // Normalize every non-bitmap slot to one value so untextured
            // materials all land in the same group instead of each keeping an
            // `undefined` of their own.
            value
                .dyn_into::<web_sys::ImageBitmap>()
                .map(JsValue::from)
                .unwrap_or(JsValue::NULL)
        })
        .collect::<Vec<_>>();
    let (slots, representatives) = stalker_gpu::distinct_texture_groups(&images, |left, right| {
        js_sys::Object::is(left, right)
    });
    let mut texture_bytes = 0u64;
    let views = representatives
        .iter()
        .map(|&representative| {
            let image = images[representative]
                .clone()
                .dyn_into::<web_sys::ImageBitmap>()
                .ok();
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
            texture.create_view(&wgpu::TextureViewDescriptor::default())
        })
        .collect::<Vec<_>>();
    // Filtering is a recovered per-material fact with exactly two values, so
    // the samplers are shared too rather than allocated per slot.
    let samplers = [false, true]
        .map(|linear| stalker_gpu::material_sampler(device, linear, "museum material sampler"));
    let bind_groups = scene
        .materials
        .iter()
        .zip(&slots)
        .map(|(material, &slot)| {
            let buffer = stalker_gpu::material_uniform_buffer(
                device,
                &MaterialUniform::new(material, scene.two_sided_lighting),
                "museum material uniform",
            );
            layouts.material_bind_group(
                device,
                &views[slot],
                &samplers[usize::from(material.linear_filtering)],
                &buffer,
                "museum material bind group",
            )
        })
        .collect();
    MaterialResidency {
        bind_groups,
        texture_bytes,
        distinct_textures: views.len(),
    }
}

/// What one scene's material bind groups cost in resident texture memory.
struct MaterialResidency {
    bind_groups: Vec<wgpu::BindGroup>,
    texture_bytes: u64,
    distinct_textures: usize,
}

/// The museum's recovered character exhibit: `pers.m3g` shown the way
/// `CharacterModelFactory` builds an enemy group rather than as the raw file.
///
/// The file holds twenty meshes -- twelve body parts, three enemy weapons, the
/// third-person player attachment, and four target-marker anchors -- and the
/// recovered runtime never draws them all at once: it duplicates the twelve
/// body parts, re-skins them with the variant's faction texture, adds exactly
/// one weapon mesh, and duplicates the anchors and the muzzle-flash light with
/// rendering disabled. It also never plays the 2,800 ms clip straight through;
/// it samples one 200 ms stance window and interpolates it across the movement
/// cycle. Both rules live in `stalker-present`; this struct is only the
/// exhibit's selection state.
struct CharacterExhibit {
    /// Recovered enemy variant (`EnemyVariant`, 0-12): a faction body texture
    /// crossed with a weapon tier.
    archetype: i8,
    /// `World.enemyMovementDirection` (`EnemyStance`, 0-4). Kept while dying
    /// too, because the death window is a function of the stance fallen from.
    stance: i8,
    /// Whether the exhibit plays `animateEnemyDeath`'s fall instead of the
    /// movement cycle.
    dying: bool,
    /// `ENEMY_MOVEMENT_CYCLE_MILLIS`: the exhibit's own timeline, deliberately
    /// not the clip length.
    cycle_millis: i32,
    /// Per-primitive membership of the composed group.
    visible: Vec<bool>,
}

impl CharacterExhibit {
    /// The primitives one composed character draws: the twelve body meshes,
    /// the single weapon mesh the variant attaches, and the third-person
    /// player's backpack (`PLAYER_ATTACHMENT_MESH`, user ID 25). The
    /// recovered M3G game appends the backpack only to the player group,
    /// and in that lineage the backpack is the model's only authored back
    /// coverage - without it the open-shelled rear reads as hollow. The
    /// Mascot lineage needs none of this: its ported bodies are closed
    /// shells with the pack modelled in, legible from every angle.
    fn visibility(scene: &stalker_scene::Scene, archetype: i8) -> Result<Vec<bool>, JsValue> {
        let weapon = stalker_present::enemy_weapon_user_id(archetype).ok_or_else(|| {
            JsValue::from_str(&format!("unsupported M3G enemy archetype {archetype}"))
        })?;
        Ok(scene
            .primitives
            .iter()
            .map(|primitive| {
                primitive.source_user_id.is_some_and(|user_id| {
                    stalker_present::CHARACTER_BODY_USER_IDS.contains(&user_id)
                        || user_id == stalker_present::PLAYER_ATTACHMENT_USER_ID
                        || user_id == weapon
                })
            })
            .collect())
    }

    fn new(scene: &stalker_scene::Scene, archetype: i8) -> Result<Self, JsValue> {
        Ok(Self {
            archetype,
            stance: 0,
            dying: false,
            cycle_millis: ENEMY_MOVEMENT_CYCLE_MILLIS,
            visible: Self::visibility(scene, archetype)?,
        })
    }

    fn pose_time_ms(&self, cycle_elapsed_ms: f32) -> f32 {
        if self.dying {
            // The fall is shorter than the exhibit's timeline, so the rest of
            // the cycle holds the corpse frame -- which is what the game shows
            // once `animateEnemyDeath` releases the dying slot.
            return stalker_present::stance_death_pose_time_ms(
                self.stance,
                cycle_elapsed_ms as i32,
            );
        }
        stalker_present::stance_cycle_pose_time_ms(
            self.stance,
            cycle_elapsed_ms as i32,
            self.cycle_millis,
        )
    }

    /// Animation-sampled bounds of the composed group, for framing.
    fn composed_bounds(&self, scene: &stalker_scene::Scene) -> Option<stalker_scene::Bounds> {
        let composed = scene
            .primitives
            .iter()
            .zip(&self.visible)
            .filter(|(_, visible)| **visible)
            .map(|(primitive, _)| primitive.clone())
            .collect::<Vec<_>>();
        stalker_scene::primitive_bounds(&composed, scene.skeleton.as_ref()).ok()
    }
}

/// The engine's level inspection runtime at the browser boundary: the only
/// thing added here is the `JsValue` error conversion the wasm-bindgen methods
/// need, so room, viewpoint, camera, and animation state keep exactly one
/// owner inside `stalker-engine`.
struct InspectionState(InspectionRuntime);

impl InspectionState {
    fn section_index(&self) -> usize {
        self.0.section_index()
    }

    fn camera(&self) -> InspectionCamera {
        self.0.camera()
    }

    fn enter_viewpoint(&mut self, section: usize, viewpoint: usize) -> Result<(), JsValue> {
        self.0
            .enter_viewpoint(section, viewpoint)
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    fn enter_section(&mut self, section: usize) -> Result<Option<usize>, JsValue> {
        self.0
            .enter_section(section)
            .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    fn update_camera(&mut self, camera: InspectionCamera) {
        self.0.update_camera(camera);
    }

    fn animation_time_milliseconds(&self) -> f32 {
        self.0.animation_time_milliseconds()
    }

    fn set_animation_time(&mut self, milliseconds: f32) {
        self.0.set_animation_time(milliseconds);
    }

    fn section_count(&self) -> usize {
        self.0.section_count()
    }

    fn viewpoint_count(&self, section: usize) -> Option<usize> {
        self.0.viewpoint_count(section)
    }
}

/// Which resident build of a level is showing, and the per-build navigation
/// state that selecting one switches between.
///
/// This is the **single owner** of the selection. The room selector, the
/// section list, the URL, and the build `<select>` are all read back off it
/// rather than kept in step beside it -- the museum's build lens used to be a
/// page navigation precisely because the selection lived in the URL and
/// nowhere else, so every change had to reload the world to be believed.
///
/// What is *not* here is as deliberate. The resident set itself, and the
/// exported id of each build, live once in `LevelPartitions::builds`; this
/// holds only slot-aligned state and the slot in view, so an id can never be
/// spelled two ways. The archival pose presenter is likewise single: it is
/// built from the combined scene's per-primitive maps, which already span
/// every resident build, so one per build would be seven identical tables.
///
/// Animation time is deliberately synchronized across every inspection below:
/// it is exhibit state, not build state. Pausing or scrubbing once must show
/// every resident renderer/build at the same recovered instant.
struct LevelBuildLens {
    /// One navigation runtime per resident build, in `LevelPartitions::builds`
    /// order.
    inspections: Vec<InspectionState>,
    selected: usize,
    /// Recovered per-primitive clocks of the assembled level, over every
    /// resident build's primitives at once.
    exhibit: GamePresenter,
}

impl LevelBuildLens {
    fn selected(&self) -> &InspectionState {
        &self.inspections[self.selected]
    }

    fn selected_mut(&mut self) -> &mut InspectionState {
        &mut self.inspections[self.selected]
    }

    fn set_animation_time(&mut self, milliseconds: f32) {
        for inspection in &mut self.inspections {
            inspection.set_animation_time(milliseconds);
        }
    }
}

struct App {
    canvas: HtmlCanvasElement,
    renderer_backend: &'static str,
    renderer_device_id: u32,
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
    /// Opaque-first, blended-back-to-front draw ordering for the scene pass.
    transparency: stalker_gpu::TransparencyOrder,
    material_bind_groups: Vec<wgpu::BindGroup>,
    /// Standalone exhibit texture variants uploaded before the loading cover
    /// is removed. Selector changes clone only lightweight GPU handles from
    /// this table; they never fetch, decode, or upload an image.
    resident_material_sets: HashMap<String, MaterialResidency>,
    /// Identifier of the resident set currently bound to the scene. Exposed
    /// for deterministic browser checks so a character-tier switch cannot
    /// silently fall back to the raw model's `null.png` materials.
    active_material_set_id: Option<String>,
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
    /// Bytes of the distinct uploaded material textures, and how many there
    /// are, for the resident-memory report only.
    material_texture_bytes: u64,
    distinct_material_textures: usize,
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
    /// Set only after a swapchain image has been submitted and presented.
    /// The browser keeps its prerendered exhibit above the canvas until this
    /// becomes true, so an initialized-but-unpainted canvas never flashes.
    has_presented_frame: bool,
    capture_in_progress: bool,
    show_back_faces: bool,
    scene: stalker_scene::Scene,
    level_partitions: Option<LevelPartitions>,
    /// Sole owner of the resident build set and the selected build. `None`
    /// for standalone (non-level) scenes.
    level_lens: Option<LevelBuildLens>,
    /// Live game driver: present when this viewer renders a `GameSession`
    /// through the generalized bundle path instead of an inspection. The
    /// driver advances the session each frame and owns the per-frame dynamic
    /// state (camera pose, enemy visibility and positions).
    game: Option<GameDriver>,
    /// The recovered chrome compositor of a live game: the CPU-rasterized
    /// 176x208 presentation uploaded and blended over the 3D frame.
    overlay: Option<stalker_gpu::OverlayRenderer>,
    /// Recovered character composition: present when this viewer shows
    /// `pers.m3g` as an enemy group rather than as the raw file.
    character: Option<CharacterExhibit>,
    /// Museum-only playback rate: how much exhibit time one second of wall
    /// clock advances. `1.0` is the recovered rate and the default; smaller
    /// values slow an animation down for inspection. This scales only the
    /// wall-clock-to-exhibit-clock conversion -- every recovered window, cycle,
    /// and pose value downstream stays in recovered milliseconds.
    playback_speed: f32,
    /// `World.find`-style node selection for a raw M3G palette exhibit: the
    /// node user IDs this viewer is currently showing. Empty means the whole
    /// file, matching the selection convention `stalker-scene` already uses
    /// for level placements.
    node_selection: Vec<u32>,
}

/// The default and faithful playback rate.
const RECOVERED_PLAYBACK_SPEED: f32 = 1.0;

type AssembledLevelScene = (
    stalker_scene::Scene,
    js_sys::Array,
    Vec<Option<LivePrimitive>>,
    Vec<bool>,
    LevelPartitions,
    Vec<InspectionState>,
    GamePresenter,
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
        level_lens: Option<LevelBuildLens>,
        game: Option<GameDriver>,
        character_archetype: Option<i8>,
    ) -> Result<Self, JsValue> {
        let character = character_archetype
            .map(|archetype| CharacterExhibit::new(&scene, archetype))
            .transpose()?;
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
            .map(|primitive| primitive.sprite.is_some_and(|sprite| sprite.camera_aligned))
            .collect::<Vec<_>>();
        let stalker_gpu::SceneGeometry {
            vertices,
            indices,
            draws,
            vertex_ranges,
        } = stalker_gpu::SceneGeometry::new(&scene);

        let GpuHandles {
            surface,
            adapter,
            device,
            queue,
            renderer_backend,
            device_id: renderer_device_id,
        } = museum_gpu(canvas.clone()).await?;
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
        let (width, height) =
            canvas_surface_size(&canvas, device.limits().max_texture_dimension_2d);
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
        let selected_build = level_lens.as_ref().map_or(0, |lens| lens.selected);
        let active_section = level_lens
            .as_ref()
            .map(|lens| lens.selected().section_index());
        let bounds = level_partitions
            .as_ref()
            .zip(active_section)
            .and_then(|(partitions, section)| partitions.section_in_build(selected_build, section))
            .map(|partition| partition.bounds)
            .or_else(|| {
                // Frame what the composed character group actually draws, not
                // every mesh the shared file carries.
                character
                    .as_ref()
                    .and_then(|exhibit| exhibit.composed_bounds(&scene))
            })
            .unwrap_or(scene.bounds);
        let camera_up = level_partitions
            .as_ref()
            .and_then(|partitions| partitions.build(selected_build))
            .map_or_else(
                || up_axis_vector(scene.up_axis),
                |build| profile_up_axis(build.runtime_profile),
            );
        let mut camera = Camera::new(bounds, camera_up);
        if let Some(lens) = level_lens.as_ref() {
            camera.apply_inspection_pose(bounds, lens.selected().camera());
            // Public level exhibits are navigation spaces, not turntables.
            // Establish fly as a Rust-owned invariant before the page gets a
            // handle to the viewer; the DOM no longer chooses a camera mode.
            camera.mode = CameraMode::Fly;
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
            active_lights(
                &scene,
                level_partitions.as_ref(),
                selected_build,
                active_section,
            ),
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
        let materials =
            material_bind_groups(&device, &queue, &pipelines.layouts, &scene, texture_images);
        let material_texture_bytes = materials.texture_bytes;
        let distinct_material_textures = materials.distinct_textures;
        let material_bind_groups = materials.bind_groups;
        let material_blending_modes = scene
            .materials
            .iter()
            .map(|material| material.blending_mode)
            .collect::<Vec<_>>();
        let material_cull_back_faces = scene
            .materials
            .iter()
            .map(|material| material.cull_back_faces.unwrap_or(scene.cull_back_faces))
            .collect();
        let transparency = stalker_gpu::TransparencyOrder::new(&scene, &draws);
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
        // A public level exhibit is the assembled level, never one isolated
        // room. Gameplay still owns section residency independently, and a
        // standalone model continues to use Section as the single-scene
        // visibility contract.
        let render_scope = if game.is_none() && level_lens.is_some() {
            RenderScope::Level
        } else {
            RenderScope::Section
        };
        Ok(Self {
            canvas,
            renderer_backend,
            renderer_device_id,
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
            transparency,
            material_bind_groups,
            resident_material_sets: HashMap::new(),
            active_material_set_id: None,
            material_blending_modes,
            material_cull_back_faces,
            camera_buffer,
            camera_bind_group,
            section_cameras,
            primitive_partition_slots,
            primitive_is_sky,
            render_scope,
            sky_visible: render_scope.default_sky_visible(),
            material_texture_bytes,
            distinct_material_textures,
            depth,
            camera,
            bounds,
            pressed_keys: HashSet::new(),
            drag_button: None,
            fly_pointer_buttons: 0,
            last_pointer: Vec2::ZERO,
            last_frame_ms: 0.0,
            // An exhibit's timeline is the clock the *recovered runtime* runs,
            // never the authored clip length.
            //
            // The character exhibit's is the movement cycle: the pose it
            // samples never leaves one 200 ms stance window of a 2,800 ms file.
            //
            // A level room's is the same movement cycle, for the same reason
            // plus two more: its `sfire1.png` sprite sheets and `Fire1_00`
            // pattern cycles both loop in 1,000 ms, which divides it exactly,
            // so neither is cut mid-loop. (The one animated light per section
            // runs on `simulationTimeMillis & 1000`, a bit mask that is not
            // periodic in any short window and cannot be accommodated by any
            // choice here.)
            animation_duration_ms: match (&character, &level_lens) {
                (Some(exhibit), _) => Some(exhibit.cycle_millis as f32),
                // A room with nothing animated keeps no timeline at all, so
                // the page does not offer a scrubber over a still scene.
                (None, Some(_)) => scene
                    .animation_duration_ms
                    .map(|_| ENEMY_MOVEMENT_CYCLE_MILLIS as f32),
                (None, None) => scene.animation_duration_ms,
            },
            standalone_animation_time_ms: 0.0,
            animation_playing: character.is_some() || scene.animation_duration_ms.is_some(),
            running: true,
            has_presented_frame: false,
            capture_in_progress: false,
            // Museum rotation is two-sided by default. Both orientations draw
            // in one depth-tested pass, so the nearest surface wins; recovered
            // source culling remains available as an explicit comparison mode.
            show_back_faces: true,
            scene,
            level_partitions,
            level_lens,
            game,
            overlay,
            character,
            playback_speed: RECOVERED_PLAYBACK_SPEED,
            node_selection: Vec::new(),
        })
    }

    /// Replaces a live play viewer's uploaded scene in place: same canvas,
    /// same surface, same device, same running render loop — only the
    /// scene-lifetime state (geometry buffers, materials, partitions,
    /// section lights, and the game driver) rebuilds. The next presented
    /// frame is the new scene; there is never a second canvas, an
    /// unconfigured surface, or a dark gap.
    #[allow(clippy::too_many_arguments)] // mirrors the construction seam.
    fn replace_play_scene(
        &mut self,
        scene: stalker_scene::Scene,
        texture_images: &js_sys::Array,
        mut live_primitives: Vec<Option<LivePrimitive>>,
        placed_sky_primitives: Vec<bool>,
        level_partitions: Option<LevelPartitions>,
        game: GameDriver,
    ) -> Result<(), JsValue> {
        if self.game.is_none() {
            return Err(JsValue::from_str(
                "only a live play viewer reloads its scene in place",
            ));
        }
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
            .map(|primitive| primitive.sprite.is_some_and(|sprite| sprite.camera_aligned))
            .collect::<Vec<_>>();
        let stalker_gpu::SceneGeometry {
            vertices,
            indices,
            draws,
            vertex_ranges,
        } = stalker_gpu::SceneGeometry::new(&scene);
        let vertex_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("museum vertices"),
                contents: bytemuck::cast_slice(&vertices),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
        let models = transforms
            .iter()
            .zip(&camera_aligned)
            .map(|(transform, aligned)| gpu_model(transform, 0.0, &self.camera, *aligned))
            .collect::<Vec<_>>();
        let model_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("museum model transforms"),
                contents: bytemuck::cast_slice(&models),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            });
        let index_buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("museum indices"),
                contents: bytemuck::cast_slice(&indices),
                usage: wgpu::BufferUsages::INDEX,
            });
        let section_cameras = SectionLightCameras::new(
            &self.device,
            &self.pipelines.layouts,
            &scene,
            level_partitions.as_ref(),
            "museum",
        );
        let primitive_partition_slots = level_partitions
            .as_ref()
            .map(|partitions| partitions.primitive_slots(scene.primitives.len()))
            .unwrap_or_else(|| vec![None; scene.primitives.len()]);
        let materials = material_bind_groups(
            &self.device,
            &self.queue,
            &self.pipelines.layouts,
            &scene,
            texture_images,
        );
        self.material_texture_bytes = materials.texture_bytes;
        self.distinct_material_textures = materials.distinct_textures;
        self.material_bind_groups = materials.bind_groups;
        self.material_blending_modes = scene
            .materials
            .iter()
            .map(|material| material.blending_mode)
            .collect();
        self.material_cull_back_faces = scene
            .materials
            .iter()
            .map(|material| material.cull_back_faces.unwrap_or(scene.cull_back_faces))
            .collect();
        self.transparency = stalker_gpu::TransparencyOrder::new(&scene, &draws);
        self.vertex_buffer = vertex_buffer;
        self.model_buffer = model_buffer;
        self.index_buffer = index_buffer;
        self.transforms = transforms;
        self.camera_aligned = camera_aligned;
        self.vertex_ranges = vertex_ranges;
        self.live_primitives = live_primitives;
        self.draws = draws;
        self.section_cameras = section_cameras;
        self.primitive_partition_slots = primitive_partition_slots;
        self.primitive_is_sky = primitive_is_sky;
        self.bounds = scene.bounds;
        self.animation_duration_ms = scene.animation_duration_ms;
        self.animation_playing = scene.animation_duration_ms.is_some();
        self.scene = scene;
        self.level_partitions = level_partitions;
        self.game = Some(game);
        Ok(())
    }

    /// The selected build's slot in `LevelPartitions::builds`. Standalone
    /// scenes and the live game both answer `0`, which is the only build they
    /// ever have.
    fn selected_build_slot(&self) -> usize {
        self.level_lens.as_ref().map_or(0, |lens| lens.selected)
    }

    /// The camera mode fixed by the kind of public museum exhibit. A live
    /// game is deliberately outside this policy: its driver owns the camera,
    /// and the viewer API remains usable by render probes.
    fn fixed_museum_camera_mode(&self) -> Option<CameraMode> {
        if self.game.is_some() {
            None
        } else if self.level_lens.is_some() {
            Some(CameraMode::Fly)
        } else {
            Some(CameraMode::Orbit)
        }
    }

    /// Reframes without violating the exhibit's fixed camera mode. Returns
    /// whether the browser pointer lock must be released.
    fn reset_inspection_camera(&mut self) -> bool {
        let release_pointer = self.camera.mode == CameraMode::Fly || self.camera.pointer_captured;
        let fixed_mode = self.fixed_museum_camera_mode();
        let bounds = self.framing_bounds();
        if let Some(profile) = self.level_partitions.as_ref().and_then(|partitions| {
            partitions
                .build(self.selected_build_slot())
                .map(|build| build.runtime_profile)
        }) {
            self.camera.reset_level(bounds, profile);
        } else {
            self.camera.reset(bounds);
        }
        if let Some(mode) = fixed_mode {
            self.camera.mode = mode;
        }
        self.fly_pointer_buttons = 0;
        self.sync_inspection_camera();
        release_pointer
    }

    /// The selected build's navigation runtime, or `None` for a standalone
    /// scene.
    fn inspection(&self) -> Option<&InspectionState> {
        Some(self.level_lens.as_ref()?.selected())
    }

    fn inspection_mut(&mut self) -> Option<&mut InspectionState> {
        Some(self.level_lens.as_mut()?.selected_mut())
    }

    fn active_section_index(&self) -> Option<usize> {
        if let Some(game) = &self.game {
            return Some(game.section_index());
        }
        self.inspection().map(InspectionState::section_index)
    }

    fn active_partition(&self) -> Option<&LevelSectionPartition> {
        self.level_partitions
            .as_ref()?
            .section_in_build(self.selected_build_slot(), self.active_section_index()?)
    }

    /// The selected build's whole primitive range: what whole-level scope
    /// draws. Every resident build sits in the same world coordinates, so a
    /// frame shows exactly one of them.
    fn resident_build_range(&self) -> Option<&std::ops::Range<usize>> {
        Some(
            &self
                .level_partitions
                .as_ref()?
                .build(self.selected_build_slot())?
                .primitive_range,
        )
    }

    /// Bounds of the selected palette entries, so framing follows the node on
    /// show instead of the whole container.
    fn node_selection_bounds(&self) -> Option<stalker_scene::Bounds> {
        if self.node_selection.is_empty() {
            return None;
        }
        let selected = self
            .scene
            .primitives
            .iter()
            .filter(|primitive| {
                primitive
                    .source_user_id
                    .is_some_and(|user_id| self.node_selection.contains(&user_id))
            })
            .cloned()
            .collect::<Vec<_>>();
        // Palette-node exhibits are intentionally frozen at clip time zero.
        // Frame exactly that posed geometry: sampling the whole cycle points
        // behind a rifle, while discarding the action points at its bind pose,
        // which is not necessarily where frame zero draws it either.
        stalker_scene::primitive_bounds_at(&selected, self.scene.skeleton.as_ref(), 0.0).ok()
    }

    /// The bounds the camera frames on reset: the active room in section
    /// scope, the selected build's whole level in level scope.
    ///
    /// A resident museum level contains every M3G and Mascot build. Their
    /// coordinate bases are intentionally distinct, so `scene.bounds` spans
    /// incompatible spaces and is not a valid frame for either renderer.
    fn framing_bounds(&self) -> stalker_scene::Bounds {
        let selected_level = self
            .level_partitions
            .as_ref()
            .and_then(|partitions| partitions.build_bounds(self.selected_build_slot()))
            .unwrap_or(self.scene.bounds);
        self.render_scope
            .framing_bounds(self.bounds, selected_level)
    }

    /// Level scope widens only the far clip plane to the whole level so
    /// distant rooms stay visible during cross-room flight.
    fn far_clip_radius(&self) -> Option<f32> {
        let selected_radius = self
            .level_partitions
            .as_ref()
            .and_then(|partitions| partitions.build_bounds(self.selected_build_slot()))
            .map_or(self.scene.bounds.radius, |bounds| bounds.radius);
        self.render_scope.far_clip_radius(selected_radius)
    }

    /// The shared scope-dependent visibility facts of the current frame.
    fn frame_scope(&self) -> FrameScope<'_> {
        FrameScope {
            scope: self.render_scope,
            sky_visible: self.sky_visible,
            active_range: self
                .active_partition()
                .map(|partition| &partition.primitive_range),
            resident_build_range: self.resident_build_range(),
            partition_slots: &self.primitive_partition_slots,
            sky_section: self.level_partitions.as_ref().and_then(|partitions| {
                sky_section_slot(partitions, self.selected_build_slot(), self.camera.position)
            }),
        }
    }

    /// Levels use one constant source-coordinate flight speed, converted to
    /// their runtime basis. Standalone models retain framing-radius scaling so
    /// differently sized artifacts remain inspectable. Orbit framing is
    /// untouched.
    fn fly_speed_scale(&self) -> f32 {
        let selected_profile = self.level_partitions.as_ref().and_then(|partitions| {
            partitions
                .build(self.selected_build_slot())
                .map(|build| build.runtime_profile)
        });
        fly_speed_scale(
            selected_profile.map(|profile| match profile {
                stalker_scene::LevelRuntimeProfile::M3g => stalker_scene::UpAxis::Y,
                stalker_scene::LevelRuntimeProfile::Mascot => stalker_scene::UpAxis::Z,
            }),
            self.camera.radius,
        )
    }

    /// The exhibit's own timeline: what the scrubber shows, what playback
    /// advances, and what `animation_duration_ms` wraps.
    fn animation_clock_ms(&self) -> f32 {
        if let Some(game) = &self.game {
            // The game's world clock (frozen while paused or in dialogue) is
            // what recovered world animation advances on.
            return game.animation_time_ms();
        }
        self.inspection().map_or(
            self.standalone_animation_time_ms,
            InspectionState::animation_time_milliseconds,
        )
    }

    /// The clip time the renderer poses the scene at. It equals the timeline
    /// everywhere except the character exhibit, whose timeline is the movement
    /// cycle and whose pose is that cycle mapped through the stance window.
    fn animation_time_ms(&self) -> f32 {
        let clock = self.animation_clock_ms();
        match &self.character {
            Some(exhibit) => exhibit.pose_time_ms(clock),
            None => clock,
        }
    }

    /// Repins each live level primitive to the frame the recovered runtime
    /// holds it at, through the shared [`GamePresenter`]. A live game does this
    /// from real gameplay state instead, so it is skipped there.
    fn apply_archival_level_poses(&mut self) {
        if self.game.is_some() {
            return;
        }
        let Some(lens) = self.level_lens.as_ref() else {
            return;
        };
        let exhibit = &lens.exhibit;
        let world_time_ms = self.animation_clock_ms();
        for pose in exhibit.archival_poses(world_time_ms, ENEMY_MOVEMENT_CYCLE_MILLIS) {
            if let Some(live) = self
                .live_primitives
                .get_mut(pose.primitive_index)
                .and_then(Option::as_mut)
            {
                live.phase_offset_ms = pose.phase_offset_ms;
            }
        }
    }

    fn set_animation_time_ms(&mut self, time_ms: f32) {
        if self.game.is_some() {
            return;
        }
        if let Some(lens) = self.level_lens.as_mut() {
            lens.set_animation_time(time_ms);
        } else {
            self.standalone_animation_time_ms = time_ms.max(0.0);
        }
    }

    fn sync_inspection_camera(&mut self) {
        let pose = self.camera.inspection_pose();
        if let Some(inspection) = self.inspection_mut() {
            inspection.update_camera(pose);
        }
    }

    fn resize(&mut self) {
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
            // `playback_speed` is a museum viewing control and scales exactly
            // one thing: how much exhibit time a second of wall clock buys.
            // The clock it produces, and therefore every window, cycle, and
            // pose derived from it, stays in recovered milliseconds.
            let mut animation_time_ms =
                self.animation_clock_ms() + delta * 1_000.0 * self.playback_speed;
            if let Some(duration) = self
                .animation_duration_ms
                .filter(|duration| *duration > 0.0)
            {
                animation_time_ms = animation_time_ms.rem_euclid(duration);
            }
            self.set_animation_time_ms(animation_time_ms);
        }
        // Locomotion follows the *pointer*, not just the mode: a level opens
        // in fly, and until the visitor has clicked to hand the browser its
        // pointer lock the scene has no claim on their keyboard either.
        if self.camera.fly_input_active() && delta > 0.0 {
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
            let speed_scale = self.fly_speed_scale();
            self.camera.position += movement.normalize_or_zero()
                * speed_scale
                * FLY_KEYBOARD_RADII_PER_SECOND
                * boost
                * delta;
            // Pointer locomotion is intentionally slower than W/S so a held
            // mouse button is useful for inspecting a model rather than
            // immediately flying through it. PointerEvent.buttons uses bit 0
            // for LMB and bit 1 for RMB; holding both cancels locomotion.
            let pointer_direction = fly_pointer_direction(self.fly_pointer_buttons);
            self.camera.position +=
                forward * speed_scale * FLY_POINTER_RADII_PER_SECOND * pointer_direction * delta;
        }
        self.sync_inspection_camera();
    }

    fn background_color(&self) -> wgpu::Color {
        // The composed character sits on its own lighter backdrop. This was
        // removed once for one-ground-for-every-exhibit uniformity, and the
        // museum promptly reproduced the problem the constant documents:
        // black clothing on a black clear disappears perceptually and the
        // rear of the model reads as culled.
        if self.game.is_none() && self.level_lens.is_none() && self.character.is_some() {
            return CHARACTER_INSPECTION_BACKGROUND;
        }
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
        } else if self
            .level_lens
            .as_ref()
            .is_some_and(|lens| lens.exhibit.archival_primitive_hidden(primitive_index))
        {
            return false;
        }
        // A raw M3G exhibit shows one palette entry at a time, because
        // `World.loadLocation` duplicates exactly one `World.find` result per
        // placed record and discards the rest of the loaded file.
        if !self.node_selection.is_empty()
            && !self
                .scene
                .primitives
                .get(primitive_index)
                .and_then(|primitive| primitive.source_user_id)
                .is_some_and(|user_id| self.node_selection.contains(&user_id))
        {
            return false;
        }
        if let Some(exhibit) = &self.character {
            // Meshes outside the composed group -- the two weapons this
            // variant does not carry, the third-person player attachment, and
            // the four target-marker anchors -- are duplicated with rendering
            // disabled or never duplicated at all.
            if !exhibit
                .visible
                .get(primitive_index)
                .copied()
                .unwrap_or(false)
            {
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
        // Ahead of reading the clock, so a scrubbed time captured without an
        // intervening frame is posed at the time it is rendered at.
        self.apply_archival_level_poses();
        let animation_time_ms = self.animation_time_ms();
        let active_section = self.active_section_index();
        let matrix = self
            .camera
            .scoped_matrix(width as f32 / height as f32, self.far_clip_radius());
        let view = camera_view(&self.camera, matrix);
        // The character rig's key light follows the camera, so an orbited
        // back is as legible as the front. A directional light's aim is its
        // transformed local -Z, so rotating -Z onto the camera forward aims
        // the key along the view.
        if self.character.is_some() {
            let forward = self.camera.forward();
            if let Some(key) = self.scene.lights.iter_mut().find(|light| {
                light.user_id == stalker_present::CHARACTER_INSPECTION_KEY_LIGHT_USER_ID
            }) {
                key.transform.orientation =
                    glam::Quat::from_rotation_arc(glam::Vec3::NEG_Z, forward).to_array();
            }
        }
        let mut camera_uniform = CameraUniform::new(
            &view,
            self.show_back_faces,
            active_lights(
                &self.scene,
                self.level_partitions.as_ref(),
                self.selected_build_slot(),
                active_section,
            ),
            animation_time_ms,
        );
        if self.character.is_some() {
            camera_uniform = camera_uniform.with_shadowed_interiors();
        }
        self.queue
            .write_buffer(&self.camera_buffer, 0, bytemuck::bytes_of(&camera_uniform));
        // Level scope refreshes every section's camera uniform with the
        // shared pose and that section's own light slice, so a draw is lit by
        // the room that placed it rather than by the active room.
        if self.render_scope != RenderScope::Section {
            let outside_every_room = self.level_partitions.as_ref().is_some_and(|partitions| {
                sky_section_slot(partitions, self.selected_build_slot(), self.camera.position)
                    .is_none()
            });
            self.section_cameras.refresh(
                &self.queue,
                &self.scene.lights,
                &view,
                self.show_back_faces,
                animation_time_ms,
                outside_every_room,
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
        let background_primitives = self
            .level_partitions
            .as_ref()
            .map_or(&[] as &[bool], |_| self.primitive_is_sky.as_slice());
        let draw_order = self.transparency.frame_order(
            &self.transforms,
            &self.camera_aligned,
            self.camera.position,
            self.animation_time_ms(),
            background_primitives,
        );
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
                background_primitives,
                show_back_faces: self.show_back_faces,
                clear_color: self.background_color(),
                section_cameras: (self.render_scope != RenderScope::Section
                    && !self.section_cameras.is_empty())
                .then_some((
                    self.primitive_partition_slots.as_slice(),
                    &self.section_cameras,
                )),
                draw_order: &draw_order,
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
        self.has_presented_frame = true;
    }
}

#[wasm_bindgen]
pub struct Viewer {
    app: Rc<RefCell<App>>,
}

impl Viewer {
    /// Crate-internal bridge for [`crate::game::ModernGame::reload_player`]:
    /// swaps the play scene on the running viewer.
    pub(crate) fn replace_play_scene_internal(
        &self,
        scene: stalker_scene::Scene,
        texture_images: &js_sys::Array,
        live_primitives: Vec<Option<LivePrimitive>>,
        placed_sky_primitives: Vec<bool>,
        level_partitions: Option<LevelPartitions>,
        game: GameDriver,
    ) -> Result<(), JsValue> {
        self.app.borrow_mut().replace_play_scene(
            scene,
            texture_images,
            live_primitives,
            placed_sky_primitives,
            level_partitions,
            game,
        )
    }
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

    /// Opaque identity of the GPU device serving this viewer. It changes for
    /// per-canvas WebGL2 contexts and remains stable across museum-page swaps
    /// on WebGPU, which lets the browser regression prove device reuse without
    /// exposing a backend object to JavaScript.
    pub fn renderer_device_id(&self) -> u32 {
        self.app.borrow().renderer_device_id
    }

    pub fn stop(&self) {
        self.app.borrow_mut().running = false;
    }

    /// Whether this canvas has submitted and presented at least one complete
    /// frame. Renderer construction alone is deliberately not considered
    /// ready: its first `requestAnimationFrame` has not run yet.
    pub fn has_presented_frame(&self) -> bool {
        self.app.borrow().has_presented_frame
    }

    pub fn set_camera_mode(&self, mode: &str) -> Result<(), JsValue> {
        let mut app = self.app.borrow_mut();
        let requested = match mode {
            "orbit" => CameraMode::Orbit,
            "fly" => CameraMode::Fly,
            _ => return Err(JsValue::from_str("camera mode must be orbit or fly")),
        };
        if let Some(required) = app.fixed_museum_camera_mode() {
            if requested != required {
                let message = match required {
                    CameraMode::Orbit => "standalone museum exhibits support orbit only",
                    CameraMode::Fly => "level museum exhibits support fly only",
                };
                return Err(JsValue::from_str(message));
            }
        }
        match requested {
            CameraMode::Orbit => {
                app.camera.leave_fly();
                app.fly_pointer_buttons = 0;
                if let Some(document) = web_sys::window().and_then(|window| window.document()) {
                    document.exit_pointer_lock();
                }
            }
            CameraMode::Fly => {
                app.camera.mode = CameraMode::Fly;
            }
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
        let release_pointer = app.reset_inspection_camera();
        // Re-framing releases the pointer even though a level remains in fly:
        // the next trusted canvas click resumes look input from the new pose.
        if release_pointer {
            if let Some(document) = web_sys::window().and_then(|window| window.document()) {
                document.exit_pointer_lock();
            }
        }
    }

    /// Whether the browser's pointer lock is currently held by this canvas.
    ///
    /// Distinct from [`Viewer::camera_mode`] on purpose: a scene opens in fly
    /// long before any click, and Pointer Lock is only granted from a trusted
    /// user gesture, so "the visitor wants to fly" and "the scene has the
    /// mouse" are different facts. The page shows its click-to-look
    /// affordance on exactly this one.
    pub fn pointer_captured(&self) -> bool {
        self.app.borrow().camera.pointer_captured
    }

    /// Selects what a frame draws for internal probes and the live game. A
    /// public museum level is fixed to `"level"`, while a standalone exhibit
    /// is fixed to its one-scene `"section"` scope; callers cannot restore the
    /// removed public scope toggle through the WASM API.
    pub fn set_render_scope(&self, scope: &str) -> Result<(), JsValue> {
        let mut app = self.app.borrow_mut();
        let scope = match scope {
            "section" => RenderScope::Section,
            "level" => RenderScope::Level,
            _ => return Err(JsValue::from_str("render scope must be section or level")),
        };
        if app.game.is_none() {
            let required = if app.level_lens.is_some() {
                RenderScope::Level
            } else {
                RenderScope::Section
            };
            if scope != required {
                let message = if required == RenderScope::Level {
                    "level museum exhibits always render the whole level"
                } else {
                    "standalone museum exhibits have no level scope"
                };
                return Err(JsValue::from_str(message));
            }
        }
        if scope == RenderScope::Level && app.level_partitions.is_none() {
            return Err(JsValue::from_str("viewer is not a level scene"));
        }
        app.render_scope = scope;
        app.sky_visible = scope.default_sky_visible();
        Ok(())
    }

    pub fn render_scope(&self) -> String {
        match self.app.borrow().render_scope {
            RenderScope::Section => "section",
            RenderScope::Level => "level",
        }
        .to_owned()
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
            distinct_material_textures: app.distinct_material_textures,
            resident_builds: app
                .level_partitions
                .as_ref()
                .filter(|_| app.level_lens.is_some())
                .map_or(0, |partitions| partitions.builds.len()),
            camera_uniform_bytes: camera_uniform_size * (1 + app.section_cameras.len() as u64),
            primitives: app.scene.primitives.len(),
            materials: app.scene.materials.len(),
            lights: app.scene.lights.len(),
            sections: app
                .level_partitions
                .as_ref()
                .map_or(0, |partitions| partitions.sections.len()),
        })
        .map_err(|error| JsValue::from_str(&error.to_string()))
    }

    pub fn sky_visible(&self) -> bool {
        self.app.borrow().sky_visible
    }

    /// Enters a resident section the way a visitor picks one out of a list or
    /// names one in a URL: at that room's recovered entry viewpoint.
    ///
    /// Returns the viewpoint entered so the caller can put it in the URL and
    /// get this exact camera back. `undefined` means the room recovered no
    /// viewpoint at all and its bounds were framed instead -- the only
    /// remaining case where the museum shows a camera the game never had.
    ///
    /// Picking a room used to call `set_level_section(index, true)` and frame
    /// its bounding box, so choosing a room by hand and arriving at the same
    /// room by link gave two different cameras for the same room.
    pub fn enter_level_section(&self, section_index: usize) -> Result<Option<usize>, JsValue> {
        let mut app = self.app.borrow_mut();
        let build_slot = app.selected_build_slot();
        let section = app
            .level_partitions
            .as_ref()
            .and_then(|partitions| partitions.section_in_build(build_slot, section_index))
            .cloned()
            .ok_or_else(|| {
                JsValue::from_str(&format!("level section {section_index} is absent"))
            })?;
        let entered = app
            .inspection_mut()
            .ok_or_else(|| JsValue::from_str("viewer is not a level scene"))?
            .enter_section(section_index)?;
        let pose = app
            .inspection()
            .expect("section entry proved inspection state exists")
            .camera();
        app.bounds = section.bounds;
        app.camera.apply_inspection_pose(section.bounds, pose);
        app.sync_inspection_camera();
        Ok(entered)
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
        let build_slot = app.selected_build_slot();
        let section = app
            .level_partitions
            .as_ref()
            .and_then(|partitions| partitions.section_in_build(build_slot, section_index))
            .cloned()
            .ok_or_else(|| {
                JsValue::from_str(&format!("level section {section_index} is absent"))
            })?;
        app.inspection_mut()
            .ok_or_else(|| JsValue::from_str("viewer is not a level scene"))?
            .enter_viewpoint(section_index, viewpoint_index)?;
        let pose = app
            .inspection()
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
            .inspection()
            .and_then(|inspection| inspection.viewpoint_count(section_index))
            .ok_or_else(|| JsValue::from_str(&format!("level section {section_index} is absent")))
    }

    pub fn level_section(&self) -> Result<usize, JsValue> {
        self.app
            .borrow()
            .inspection()
            .map(InspectionState::section_index)
            .ok_or_else(|| JsValue::from_str("viewer is not a level scene"))
    }

    pub fn level_section_count(&self) -> usize {
        self.app
            .borrow()
            .inspection()
            .map_or(0, InspectionState::section_count)
    }

    /// How many builds of this level are resident at once.
    ///
    /// All of them, for every level in the recovered corpus: the widest is
    /// seven object sets, and with texture uploads shared by content the whole
    /// set costs under a megabyte of texture memory. There is no working-set
    /// bound and therefore nothing that can silently evict.
    pub fn level_build_count(&self) -> usize {
        self.app
            .borrow()
            .level_partitions
            .as_ref()
            .map_or(0, |partitions| partitions.builds.len())
    }

    /// The exported id of the build currently showing -- the single fact the
    /// page's `<select>` and the `?objects=` query are both derived from.
    pub fn level_build(&self) -> Result<String, JsValue> {
        let app = self.app.borrow();
        app.level_partitions
            .as_ref()
            .filter(|_| app.level_lens.is_some())
            .and_then(|partitions| partitions.build(app.selected_build_slot()))
            .map(|build| build.id.clone())
            .ok_or_else(|| JsValue::from_str("viewer is not a level scene"))
    }

    /// The exported id of resident build `slot`, so the page can check its
    /// selector against the viewer rather than trusting two lists to agree.
    pub fn level_build_id(&self, slot: usize) -> Result<String, JsValue> {
        self.app
            .borrow()
            .level_partitions
            .as_ref()
            .and_then(|partitions| partitions.build(slot))
            .map(|build| build.id.clone())
            .ok_or_else(|| JsValue::from_str(&format!("level build slot {slot} is absent")))
    }

    /// Runtime lineage of the selected resident build, for keeping the page's
    /// renderer selector derived from the viewer rather than from URL state.
    pub fn level_runtime_profile(&self) -> Result<String, JsValue> {
        let app = self.app.borrow();
        app.level_partitions
            .as_ref()
            .and_then(|partitions| partitions.build(app.selected_build_slot()))
            .map(|build| match build.runtime_profile {
                stalker_scene::LevelRuntimeProfile::M3g => "m3g".to_owned(),
                stalker_scene::LevelRuntimeProfile::Mascot => "mascot".to_owned(),
            })
            .ok_or_else(|| JsValue::from_str("viewer is not a level scene"))
    }

    /// Shows another resident build of this level.
    ///
    /// Nothing is fetched, parsed or uploaded: every build is already resident,
    /// so this selects a primitive range and a navigation runtime. Three things
    /// are carried across deliberately, because the point of the lens is
    /// comparison and a comparison is only fair if everything except the build
    /// holds still:
    ///
    /// * the physical camera viewpoint, converted between the M3G and Mascot
    ///   coordinate bases when the selected runtime changes;
    /// * the animation clock, so both builds are seen at the same moment of
    ///   the same recovered cycle;
    /// * the room, by its recovered index, falling back to the new build's own
    ///   initial room when it does not have that index at all.
    pub fn select_level_build(&self, id: &str) -> Result<(), JsValue> {
        let mut app = self.app.borrow_mut();
        if app.level_lens.is_none() {
            return Err(JsValue::from_str("viewer is not a level scene"));
        }
        // The resident set is the partition table's to name, so the id is
        // resolved there and never against a second list.
        let slot = app
            .level_partitions
            .as_ref()
            .and_then(|partitions| partitions.build_slot(id))
            .ok_or_else(|| JsValue::from_str(&format!("level build {id} is not resident")))?;
        if slot == app.selected_build_slot() {
            return Ok(());
        }
        let previous_slot = app.selected_build_slot();
        let (previous_profile, next_profile) = app
            .level_partitions
            .as_ref()
            .and_then(|partitions| {
                Some((
                    partitions.build(previous_slot)?.runtime_profile,
                    partitions.build(slot)?.runtime_profile,
                ))
            })
            .expect("both resident build slots were resolved above");
        let lens = app.level_lens.as_ref().expect("lens presence proved above");
        let section_index = lens.selected().section_index();
        let animation_time_ms = lens.selected().animation_time_milliseconds();
        app.camera
            .rebase_level_profile(previous_profile, next_profile);
        let camera_pose = app.camera.inspection_pose();
        let lens = app.level_lens.as_mut().expect("lens presence proved above");
        lens.selected = slot;
        let entering = lens.selected_mut();
        // A build that recovered the same room keeps it; one that did not
        // keeps whatever room it is already on rather than failing the switch.
        let _ = entering.enter_section(section_index);
        entering.set_animation_time(animation_time_ms);
        entering.update_camera(camera_pose);
        let entered_section = app
            .inspection()
            .expect("lens presence proved above")
            .section_index();
        if let Some(bounds) = app
            .level_partitions
            .as_ref()
            .and_then(|partitions| partitions.section_in_build(slot, entered_section))
            .map(|section| section.bounds)
        {
            app.bounds = bounds;
        }
        Ok(())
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

    /// The bounds this exhibit is actually framed against, in the basis the
    /// viewer holds it in.
    ///
    /// A caller cannot derive these from the exported SceneV1 alone: a
    /// standalone Mascot weapon is ported into the M3G weapon node's basis
    /// before framing, and a level scene frames the selected build's
    /// partition rather than the whole file.
    pub fn framing_bounds_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(&self.app.borrow().framing_bounds())
            .map_err(|error| JsValue::from_str(&error.to_string()))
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
        let requested_mode = match state.mode.as_str() {
            "orbit" => CameraMode::Orbit,
            "fly" => CameraMode::Fly,
            _ => return Err(JsValue::from_str("camera state has an invalid mode")),
        };
        // Old session entries may contain a mode the current exhibit no
        // longer supports. Preserve their pose, but normalize the mode at the
        // Rust boundary so stale storage cannot resurrect removed controls.
        app.camera.mode = app.fixed_museum_camera_mode().unwrap_or(requested_mode);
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

    /// Shows only the listed `World.find` node user IDs and reframes on them.
    /// An empty list restores the whole container.
    ///
    /// An M3G file is a palette: `World.loadLocation` loads it, duplicates the
    /// single `World.find(userID)` result a level record names, and drops
    /// everything else, so drawing every node at once shows an arrangement the
    /// game never had. The composed character exhibit already owns its own
    /// selection and rejects this call rather than fighting it.
    pub fn set_node_selection(&self, user_ids: Vec<u32>) -> Result<(), JsValue> {
        let mut app = self.app.borrow_mut();
        if app.character.is_some() {
            return Err(JsValue::from_str(
                "the composed character exhibit owns its own node selection",
            ));
        }
        let available = app
            .scene
            .primitives
            .iter()
            .filter_map(|primitive| primitive.source_user_id)
            .collect::<HashSet<_>>();
        if let Some(missing) = user_ids.iter().find(|user_id| !available.contains(user_id)) {
            return Err(JsValue::from_str(&format!(
                "this model has no renderable node with user ID {missing}"
            )));
        }
        app.node_selection = user_ids;
        let bounds = app.node_selection_bounds().unwrap_or(app.scene.bounds);
        app.bounds = bounds;
        Ok(())
    }

    pub fn node_selection(&self) -> Vec<u32> {
        self.app.borrow().node_selection.clone()
    }

    /// Frames the current model or selected palette node broadside: its bore
    /// axis is perpendicular to the view direction, avoiding foreshortening
    /// while leaving recovered geometry and free orbit untouched.
    pub fn frame_weapon_profile(&self) {
        let mut app = self.app.borrow_mut();
        let primitives = app
            .scene
            .primitives
            .iter()
            .filter(|primitive| {
                app.node_selection.is_empty()
                    || primitive
                        .source_user_id
                        .is_some_and(|user_id| app.node_selection.contains(&user_id))
            })
            .cloned()
            .collect::<Vec<_>>();
        let bounds = app.node_selection_bounds().unwrap_or(app.scene.bounds);
        app.bounds = bounds;
        app.camera = Camera::new(bounds, app.camera.up);
        if let Some([yaw, pitch]) =
            stalker_scene::primitive_profile_camera_angles_at(&app.scene, &primitives, 0.0)
        {
            app.camera.set_orbit_angles(yaw, pitch);
        }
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

    /// Museum-only inspection aid: how much exhibit time one second of wall
    /// clock advances. `1.0` is the recovered rate and the default; `0.5` and
    /// `0.25` let a recovered animation be watched frame by frame.
    ///
    /// This is a *viewing* control. It scales nothing but the wall-clock to
    /// exhibit-clock conversion, so the timeline this viewer reports, the
    /// stance windows, the movement cycle, and the clip times the renderer
    /// samples all remain in recovered milliseconds. Non-finite and
    /// non-positive values are refused so playback cannot stall or reverse
    /// through this control -- pausing is `set_animation_playing(false)`.
    pub fn set_playback_speed(&self, speed: f32) {
        if speed.is_finite() && speed > 0.0 {
            self.app.borrow_mut().playback_speed = speed;
        }
    }

    pub fn playback_speed(&self) -> f32 {
        self.app.borrow().playback_speed
    }

    pub fn animation_duration_ms(&self) -> f32 {
        self.app.borrow().animation_duration_ms.unwrap_or(0.0)
    }

    /// The exhibit timeline position the scrubber tracks. For the character
    /// exhibit this is the position inside the movement cycle, not the clip
    /// time the pose is sampled at -- see [`Viewer::character_pose_time_ms`].
    pub fn animation_time_ms(&self) -> f32 {
        self.app.borrow().animation_clock_ms()
    }

    /// The clip time the composed character group is posed at this frame: the
    /// selected stance window interpolated across the movement cycle.
    pub fn character_pose_time_ms(&self) -> f32 {
        self.app.borrow().animation_time_ms()
    }

    /// The recovered enemy variant this exhibit composes, or `-1` when the
    /// viewer is not a character exhibit.
    pub fn character_archetype(&self) -> i8 {
        self.app
            .borrow()
            .character
            .as_ref()
            .map_or(-1, |exhibit| exhibit.archetype)
    }

    /// Uploads one complete material-image array into the exhibit's resident
    /// texture table. The page calls this for every selector option before it
    /// removes the loading cover.
    pub fn preload_material_set(
        &self,
        id: String,
        texture_images: js_sys::Array,
    ) -> Result<(), JsValue> {
        let mut app = self.app.borrow_mut();
        if app.resident_material_sets.contains_key(&id) {
            return Ok(());
        }
        let materials = material_bind_groups(
            &app.device,
            &app.queue,
            &app.pipelines.layouts,
            &app.scene,
            &texture_images,
        );
        app.resident_material_sets.insert(id, materials);
        Ok(())
    }

    /// Selects a texture set that was uploaded by
    /// [`Viewer::preload_material_set`]. This is intentionally synchronous:
    /// no network, image decode, or GPU upload is permitted on selector input.
    pub fn set_material_set(&self, id: String) -> Result<(), JsValue> {
        let mut app = self.app.borrow_mut();
        let Some(materials) = app.resident_material_sets.get(&id) else {
            return Err(JsValue::from_str(&format!(
                "material set {id} was not preloaded"
            )));
        };
        let bind_groups = materials.bind_groups.clone();
        let texture_bytes = materials.texture_bytes;
        let distinct_textures = materials.distinct_textures;
        app.material_bind_groups = bind_groups;
        app.material_texture_bytes = texture_bytes;
        app.distinct_material_textures = distinct_textures;
        app.active_material_set_id = Some(id);
        Ok(())
    }

    /// The resident material set currently bound to the exhibit.
    pub fn material_set_id(&self) -> String {
        self.app
            .borrow()
            .active_material_set_id
            .clone()
            .unwrap_or_default()
    }

    /// Rebinds the composed group to another recovered enemy variant with a
    /// texture set that is already GPU-resident: the faction body texture and
    /// the single weapon mesh move together, exactly as
    /// `loadEnemyCharacterModel` binds them.
    pub fn set_character_archetype_preloaded(
        &self,
        archetype: i8,
        material_set_id: String,
    ) -> Result<(), JsValue> {
        {
            let app = self.app.borrow();
            if app.character.is_none() {
                return Err(JsValue::from_str("viewer is not a character exhibit"));
            }
        }
        let visible = {
            let app = self.app.borrow();
            CharacterExhibit::visibility(&app.scene, archetype)?
        };
        self.set_material_set(material_set_id)?;
        let mut app = self.app.borrow_mut();
        if let Some(exhibit) = app.character.as_mut() {
            exhibit.archetype = archetype;
            exhibit.visible = visible;
        }
        Ok(())
    }

    /// Selects the recovered stance (`EnemyStance` 0-4) whose 200 ms window
    /// the movement cycle interpolates. `-1` is the recovered "no stance"
    /// value, which holds the last animated frame.
    ///
    /// [`stalker_present::DEATH_STANCE_SELECTOR`] instead plays
    /// `animateEnemyDeath`'s fall and then holds the corpse. It does not
    /// replace the stance: the fall's window is a function of the stance being
    /// fallen from, so the last movement stance is kept and restored when a
    /// movement stance is selected again.
    pub fn set_character_stance(&self, stance: i8) -> Result<(), JsValue> {
        if !(-1..=stalker_present::DEATH_STANCE_SELECTOR).contains(&stance) {
            return Err(JsValue::from_str(&format!("unknown enemy stance {stance}")));
        }
        let mut app = self.app.borrow_mut();
        let Some(exhibit) = app.character.as_mut() else {
            return Err(JsValue::from_str("viewer is not a character exhibit"));
        };
        exhibit.dying = stance == stalker_present::DEATH_STANCE_SELECTOR;
        if !exhibit.dying {
            exhibit.stance = stance;
        }
        Ok(())
    }

    pub fn character_stance(&self) -> i8 {
        self.app.borrow().character.as_ref().map_or(-1, |exhibit| {
            if exhibit.dying {
                stalker_present::DEATH_STANCE_SELECTOR
            } else {
                exhibit.stance
            }
        })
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
            if !app.camera.pointer_captured {
                // Browsers only grant pointer lock from a trusted user
                // gesture, so a scene physically cannot take the mouse when
                // it opens; the earliest the platform allows is this click.
                // It therefore does exactly one thing -- acquire the lock.
                // Nudging the visitor forward on the same click charged them
                // a step for the act of starting to look, and made the
                // affordance ("click the scene to look") a lie.
                app.canvas.request_pointer_lock();
                app.fly_pointer_buttons = 0;
            } else {
                // A short click can begin and end between animation frames.
                // Give it a small deterministic step while retaining the
                // slower held LMB/RMB locomotion in `App::update`.
                let direction = match event.button() {
                    0 => 1.0,
                    2 => -1.0,
                    _ => 0.0,
                };
                let forward = app.camera.forward();
                let distance = app.fly_speed_scale() * FLY_POINTER_CLICK_RADII * direction;
                app.camera.position += forward * distance;
                app.camera.target = app.camera.position + forward * app.camera.distance;
            }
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
            // `fly_look` ignores a pointer the host does not hold, so a mouse
            // merely hovering the canvas before the first click cannot turn
            // the view -- and fly never falls back to the orbit drag path.
            app.camera
                .fly_look(event.movement_x() as f32, event.movement_y() as f32);
            return;
        }
        let current = Vec2::new(event.client_x() as f32, event.client_y() as f32);
        let delta = current - app.last_pointer;
        app.last_pointer = current;
        match app.drag_button {
            Some(0) => {
                app.camera.orbit_drag(delta.x, delta.y);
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
        let mut app = pointer_lock_app.borrow_mut();
        if !app.running {
            return;
        }
        // The lock counts only while *this* canvas holds it; another element
        // owning the pointer is not this scene's pointer.
        let held = document
            .pointer_lock_element()
            .is_some_and(|element| element.is_same_node(Some(&app.canvas)));
        app.camera.set_pointer_captured(held);
        if !held {
            // Losing the lock suspends look and locomotion and nothing else.
            // Leaving fly here was the second half of the reported defect:
            // Esc releases the lock by browser policy, so it silently turned
            // the camera back to Orbit, and the canvas click that would
            // re-acquire the lock was itself gated on still being in Fly.
            app.fly_pointer_buttons = 0;
            app.pressed_keys.clear();
        }
    })?;
    let window_target: web_sys::EventTarget = window.into();
    let blur_app = Rc::clone(app);
    add_event(&window_target, "blur", move |_| {
        let mut app = blur_app.borrow_mut();
        if !app.running {
            return;
        }
        app.pressed_keys.clear();
        app.drag_button = None;
        app.fly_pointer_buttons = 0;
    })?;
    let key_app = Rc::clone(app);
    add_event(&window_target, "keydown", move |event| {
        let event: KeyboardEvent = event.unchecked_into();
        let mut app = key_app.borrow_mut();
        if !app.running {
            return;
        }
        if event.code() == "Escape" {
            // Esc ends the pointer *lock*, never the visitor's choice to fly.
            // `pointerlockchange` suspends look and locomotion; the next
            // canvas click re-acquires the lock and flight resumes. Leaving
            // fly stays a toolbar decision.
            if let Some(document) = web_sys::window().and_then(|window| window.document()) {
                document.exit_pointer_lock();
            }
        }
        app.pressed_keys.insert(event.code());
        if event.code() == "KeyR" || event.code() == "KeyF" {
            let release_pointer = app.reset_inspection_camera();
            if release_pointer {
                if let Some(document) = web_sys::window().and_then(|window| window.document()) {
                    document.exit_pointer_lock();
                }
            }
        }
    })?;
    let key_app = Rc::clone(app);
    add_event(&window_target, "keyup", move |event| {
        let event: KeyboardEvent = event.unchecked_into();
        let mut app = key_app.borrow_mut();
        if app.running {
            app.pressed_keys.remove(&event.code());
        }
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

/// Builds every build of a level into one GPU-ready scene through the shared
/// `stalker-scene` composition, and seeds one navigation runtime and one
/// archival pose presenter per build.
///
/// Section ranges stay explicit so a room switch is a range selection, and now
/// build ranges do too, so changing the build lens is the same kind of
/// selection rather than a page load. The asset table is shared across builds,
/// so a model or texture that two builds ship identically is parsed once and
/// uploaded once.
fn assemble_level_builds(
    builds: &[(String, LevelPlacementManifest)],
    initial_section_index: usize,
    assets: &HashMap<(String, String), JsLevelModelAsset>,
    sprite_textures: &HashMap<String, JsValue>,
) -> Result<AssembledLevelScene, JsValue> {
    let sources = builds
        .iter()
        .map(|(id, manifest)| (id.as_str(), manifest))
        .collect::<Vec<_>>();
    let assembled =
        stalker_scene::compose::assemble_level_builds(&sources, assets, sprite_textures)
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
    let primitive_roles = PrimitiveRoles::from(&assembled);
    let texture_images = js_sys::Array::new();
    for image in assembled.texture_images {
        texture_images.push(&image.unwrap_or(JsValue::UNDEFINED));
    }
    let base_phase_offsets_ms: Vec<f32> = assembled
        .live_primitives
        .iter()
        .map(|live| live.as_ref().map_or(0.0, |live| live.phase_offset_ms))
        .collect();
    let exhibit = GamePresenter::new(
        primitive_roles,
        base_phase_offsets_ms,
        &assembled.partitions,
        assembled.scene.primitives.len(),
        Vec::new(),
    );
    let mut resident = Vec::with_capacity(builds.len());
    for (slot, (id, manifest)) in builds.iter().enumerate() {
        // Each build navigates its own rooms. `level_inspection_runtime` reads
        // the partition table, so it is handed the slice belonging to this
        // build rather than the whole resident set.
        let build_partitions = LevelPartitions::single_build_with_profile(
            id.clone(),
            manifest.runtime_profile,
            assembled.partitions.build_sections(slot).to_vec(),
        );
        let inspection =
            level_inspection_runtime(manifest, &build_partitions, initial_section_index)
                .or_else(|_| {
                    // A build that never recovered the requested room opens on its
                    // own initial one instead of refusing to be resident.
                    let fallback = manifest
                        .initial_section_index
                        .or_else(|| manifest.sections.first().map(|section| section.index))
                        .unwrap_or(initial_section_index);
                    level_inspection_runtime(manifest, &build_partitions, fallback)
                })
                .map_err(|error| JsValue::from_str(&error.to_string()))?;
        resident.push(InspectionState(inspection));
    }
    Ok((
        assembled.scene,
        texture_images,
        assembled.live_primitives,
        assembled.sky_primitives,
        assembled.partitions,
        resident,
        exhibit,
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
    let scene = stalker_scene::from_z1_presentation(&data)
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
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
    let mut scene =
        stalker_scene::from_m3g(&data).map_err(|error| JsValue::from_str(&error.to_string()))?;
    stalker_present::prepare_character_inspection_scene(&mut scene);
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

/// Shows the shared character model the way `CharacterModelFactory` composes
/// an enemy: the twelve body meshes wearing the variant's faction skin plus
/// the one weapon mesh it attaches, posed by the recovered stance cycle rather
/// than by the raw 2,800 ms clip.
///
/// The model itself ships no skin -- every body appearance names `null.png`
/// with a white diffuse -- so the page supplies the archive `p*.png` its build
/// packages through `texture_images`, in scene-material order, exactly as the
/// plain M3G entry point takes them.
#[wasm_bindgen]
pub async fn start_character_viewer(
    canvas: HtmlCanvasElement,
    data: Vec<u8>,
    texture_images: js_sys::Array,
    archetype: i8,
) -> Result<Viewer, JsValue> {
    let mut scene =
        stalker_scene::from_m3g(&data).map_err(|error| JsValue::from_str(&error.to_string()))?;
    stalker_present::prepare_character_inspection_scene(&mut scene);
    start_scene_viewer(
        canvas,
        scene,
        texture_images,
        Vec::new(),
        Vec::new(),
        None,
        None,
        None,
        Some(archetype),
    )
    .await
}

/// The same SceneV1 entry point, converted into the M3G basis first.
///
/// A standalone Mascot weapon is Z-up and carries `from_mascot`'s
/// 180-degree presentation half-turn, while the M3G weapon node it is
/// compared against is Y-up with neither. Two bases mean a yaw or pitch
/// turns the two exhibits about different axes, so the comparison drifts
/// apart the moment a visitor rotates it. This is the same conversion the
/// level path already applies to these very meshes when the ported Sony
/// characters stand in for `pers.m3g`.
#[wasm_bindgen]
pub async fn start_ported_scene_viewer_json(
    canvas: HtmlCanvasElement,
    data: Vec<u8>,
    texture_images: js_sys::Array,
) -> Result<Viewer, JsValue> {
    let scene: stalker_scene::Scene = serde_json::from_slice(&data)
        .map_err(|error| JsValue::from_str(&format!("invalid SceneV1 JSON: {error}")))?;
    let mut scene = stalker_scene::port_mascot_character_to_m3g(scene)
        .map_err(|error| JsValue::from_str(&format!("Mascot basis conversion failed: {error}")))?;
    // A recovered Mascot weapon file carries no lights of its own, where the
    // M3G container it is compared against carries one. Converting the basis
    // also turns the geometry relative to whatever fill lights it, so without
    // an explicit light of its own the ported exhibit reads dimmer than the
    // M3G node beside it — the same neutral fill the character exhibit gets
    // puts the two back on equal footing.
    if scene.lights.is_empty() {
        scene
            .lights
            .push(stalker_scene::outside_level_inspection_light());
    }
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
    build_ids: js_sys::Array,
    build_manifests: js_sys::Array,
    selected_build: usize,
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
    if build_ids.length() != build_manifests.length() || build_ids.length() == 0 {
        return Err(JsValue::from_str(
            "level build id and manifest arrays disagree, or no build was given",
        ));
    }
    if selected_build >= build_ids.length() as usize {
        return Err(JsValue::from_str(&format!(
            "selected level build {selected_build} is outside the {} resident builds",
            build_ids.length()
        )));
    }
    let mut builds = Vec::with_capacity(build_ids.length() as usize);
    for index in 0..build_ids.length() {
        let id = array_string(&build_ids, index, "level build id")?;
        let bytes = build_manifests
            .get(index)
            .dyn_into::<js_sys::Uint8Array>()
            .map_err(|_| {
                JsValue::from_str(&format!("level build manifest {index} is not Uint8Array"))
            })?
            .to_vec();
        let manifest: LevelPlacementManifest = serde_json::from_slice(&bytes).map_err(|error| {
            JsValue::from_str(&format!("invalid level placement JSON for {id}: {error}"))
        })?;
        builds.push((id, manifest));
    }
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
        resident_builds,
        level_exhibit,
    ) = assemble_level_builds(&builds, section_index, &assets, &sprite_textures)?;
    start_scene_viewer(
        canvas,
        scene,
        expanded_texture_images,
        live_primitives,
        sky_primitives,
        Some(level_partitions),
        Some(LevelBuildLens {
            inspections: resident_builds,
            selected: selected_build,
            exhibit: level_exhibit,
        }),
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
    level_lens: Option<LevelBuildLens>,
    game: Option<GameDriver>,
    character_archetype: Option<i8>,
) -> Result<Viewer, JsValue> {
    crate::game::install_panic_hook();
    let app = Rc::new(RefCell::new(
        App::new(
            canvas,
            scene,
            &texture_images,
            live_primitives,
            placed_sky_primitives,
            level_partitions,
            level_lens,
            game,
            character_archetype,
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
