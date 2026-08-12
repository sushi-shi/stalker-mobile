#![cfg(target_arch = "wasm32")]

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

/// The JSR-184 render state -- shader, layouts, uniforms, pipelines, depth,
/// samplers -- is owned by `stalker-gpu` so the museum viewer and the native
/// host cannot drift apart. What stays here is museum-specific: the
/// orbit/fly camera, the canvas surface, browser texture upload, level
/// partitioning, and the DOM event wiring.
use stalker_gpu::{
    CameraUniform, CameraView, Draw, GpuModel, GpuVertex, MaterialUniform, ScreenAxes,
};

const FLY_KEYBOARD_RADII_PER_SECOND: f32 = 1.5;
const FLY_POINTER_RADII_PER_SECOND: f32 = 0.4;
const FLY_POINTER_CLICK_RADII: f32 = 0.015;

#[derive(Debug, Deserialize)]
struct LevelPlacementManifest {
    runtime_profile: stalker_scene::LevelRuntimeProfile,
    #[serde(default)]
    initial_section_index: Option<usize>,
    #[serde(default)]
    initial_viewpoint_index: Option<usize>,
    sections: Vec<LevelPlacementSection>,
}

#[derive(Debug, Deserialize)]
struct LevelPlacementSection {
    index: usize,
    ambient_light_color: u32,
    ambient_light_intensity: f32,
    background_color: u32,
    #[serde(default)]
    viewpoints: Vec<LevelPlacementViewpoint>,
    instances: Vec<LevelPlacementInstance>,
    #[serde(default)]
    enemies: Vec<LevelPlacementEnemy>,
}

#[derive(Debug, Deserialize)]
struct LevelPlacementViewpoint {
    index: usize,
    camera: stalker_scene::LevelViewpointCameraPose,
}

#[derive(Debug, Deserialize)]
struct LevelPlacementInstance {
    object_type: i8,
    render_mode: i8,
    flags: i8,
    model: LevelPlacementResource,
    texture: LevelPlacementResource,
    #[serde(default)]
    source_user_ids: Vec<u32>,
    #[serde(default)]
    texture_override_user_ids: Vec<u32>,
    sprite: Option<stalker_scene::ScaledSprite>,
    #[serde(default)]
    animation_time_ms: f32,
    #[serde(default)]
    character_components: Vec<LevelCharacterComponent>,
    transform: Option<stalker_scene::NodeTransform>,
}

#[derive(Debug, Deserialize)]
struct LevelPlacementEnemy {
    transform: stalker_scene::NodeTransform,
    components: Vec<LevelCharacterComponent>,
}

#[derive(Debug, Deserialize)]
struct LevelCharacterComponent {
    model: LevelPlacementResource,
    texture_override: Option<LevelPlacementResource>,
    #[serde(default)]
    source_user_ids: Vec<u32>,
    #[serde(default)]
    texture_override_user_ids: Vec<u32>,
    #[serde(default)]
    animation_time_ms: f32,
    initially_visible: bool,
}

#[derive(Debug, Deserialize)]
struct LevelPlacementResource {
    name: String,
    sha256: Option<String>,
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

#[derive(Clone)]
struct LivePrimitive {
    source_scene: Rc<stalker_scene::Scene>,
    source_primitive_index: usize,
    placement: stalker_scene::NodeTransform,
    phase_offset_ms: f32,
}

impl LivePrimitive {
    fn source_time_ms(&self, world_time_ms: f32) -> f32 {
        world_time_ms + self.phase_offset_ms
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CameraMode {
    Orbit,
    Fly,
}

fn fly_pointer_direction(buttons: u16) -> f32 {
    f32::from(u8::from(buttons & 1 != 0)) - f32::from(u8::from(buttons & 2 != 0))
}

struct Camera {
    mode: CameraMode,
    target: Vec3,
    position: Vec3,
    up: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
    radius: f32,
}

impl Camera {
    fn new(bounds: stalker_scene::Bounds, up: Vec3) -> Self {
        let target = Vec3::from_array(bounds.center);
        let radius = bounds.radius.max(0.0001);
        let mut camera = Self {
            mode: CameraMode::Orbit,
            target,
            position: Vec3::ZERO,
            up,
            yaw: 0.75,
            pitch: 0.35,
            distance: radius * 2.7,
            radius,
        };
        camera.update_orbit_position();
        camera
    }

    fn update_orbit_position(&mut self) {
        let horizontal = self.distance * self.pitch.cos();
        let horizontal_forward = if self.up.z > 0.5 { Vec3::Y } else { Vec3::Z };
        self.position = self.target
            + Vec3::X * (horizontal * self.yaw.sin())
            + self.up * (self.distance * self.pitch.sin())
            + horizontal_forward * (horizontal * self.yaw.cos());
    }

    fn forward(&self) -> Vec3 {
        let horizontal_forward = if self.up.z > 0.5 { Vec3::Y } else { Vec3::Z };
        (-Vec3::X * (self.yaw.sin() * self.pitch.cos())
            - self.up * self.pitch.sin()
            - horizontal_forward * (self.yaw.cos() * self.pitch.cos()))
        .normalize_or_zero()
    }

    fn view_direction(&self) -> Vec3 {
        if self.mode == CameraMode::Orbit {
            (self.target - self.position).normalize_or_zero()
        } else {
            self.forward()
        }
    }

    /// World-space axes of the screen plane. JSR-184 scaled Sprite3D nodes
    /// project their local unit X/Y rectangle onto these axes.
    fn screen_axes(&self) -> ScreenAxes {
        ScreenAxes::from_view(self.view_direction(), self.up)
    }

    fn matrix(&self, aspect: f32) -> Mat4 {
        // A fixed 0.01 near plane paired with a far plane hundreds of model
        // radii away exhausted Depth24 precision for Mascot's integer-scale
        // coordinates. Keep the inspection volume proportional to the asset
        // so adjacent front/back surfaces remain stably ordered.
        let [near, far] =
            stalker_scene::inspection_clip_planes(self.radius, self.position.distance(self.target));
        let projection = Mat4::perspective_rh(50.0f32.to_radians(), aspect.max(0.01), near, far);
        let target = if self.mode == CameraMode::Orbit {
            self.target
        } else {
            self.position + self.forward()
        };
        projection * Mat4::look_at_rh(self.position, target, self.up)
    }

    fn reset(&mut self, bounds: stalker_scene::Bounds) {
        *self = Self::new(bounds, self.up);
    }

    fn leave_fly(&mut self) {
        if self.mode == CameraMode::Fly {
            self.mode = CameraMode::Orbit;
            self.target = self.position + self.forward() * self.distance;
            self.update_orbit_position();
        }
    }

    fn enter_viewpoint(
        &mut self,
        bounds: stalker_scene::Bounds,
        pose: stalker_scene::LevelViewpointCameraPose,
    ) {
        self.radius = bounds.radius.max(0.0001);
        self.yaw = pose.yaw_degrees.to_radians();
        self.pitch = 0.0;
        self.distance = self.radius.max(1.0);
        self.position = Vec3::from_array(pose.position);
        self.target = self.position + self.forward() * self.distance;
    }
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

fn scene_up_axis(scene: &stalker_scene::Scene) -> Vec3 {
    match scene.up_axis {
        stalker_scene::UpAxis::Y => Vec3::Y,
        stalker_scene::UpAxis::Z => Vec3::Z,
    }
}

/// The lights the shader should evaluate this frame.
///
/// A level uploads every section's lights once and keeps them resident, so a
/// room switch is a range selection rather than a re-upload. A standalone model
/// has no partitions and uses all of its lights.
fn active_lights<'a>(
    scene: &'a stalker_scene::Scene,
    level_partitions: Option<&LevelPartitions>,
) -> &'a [stalker_scene::SceneLight] {
    level_partitions.map_or(scene.lights.as_slice(), |partitions| {
        &scene.lights[partitions.active().light_range.clone()]
    })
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
) -> Vec<wgpu::BindGroup> {
    scene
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
        .collect()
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
    depth: stalker_gpu::DepthTexture,
    camera: Camera,
    bounds: stalker_scene::Bounds,
    pressed_keys: HashSet<String>,
    drag_button: Option<i16>,
    fly_pointer_buttons: u16,
    last_pointer: Vec2,
    last_frame_ms: f64,
    animation_duration_ms: Option<f32>,
    animation_time_ms: f32,
    animation_playing: bool,
    show_back_faces: bool,
    scene: stalker_scene::Scene,
    level_partitions: Option<LevelPartitions>,
}

#[derive(Clone)]
struct LevelSectionPartition {
    index: usize,
    primitive_range: Range<usize>,
    light_range: Range<usize>,
    bounds: stalker_scene::Bounds,
    background_color: u32,
    viewpoints: Vec<(usize, stalker_scene::LevelViewpointCameraPose)>,
}

struct LevelPartitions {
    sections: Vec<LevelSectionPartition>,
    active: usize,
}

type AssembledLevelScene = (
    stalker_scene::Scene,
    js_sys::Array,
    Vec<Option<LivePrimitive>>,
    LevelPartitions,
);

impl LevelPartitions {
    fn active(&self) -> &LevelSectionPartition {
        &self.sections[self.active]
    }

    fn activate(&mut self, section_index: usize) -> Option<&LevelSectionPartition> {
        self.active = self
            .sections
            .iter()
            .position(|section| section.index == section_index)?;
        Some(self.active())
    }
}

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
    async fn new(
        canvas: HtmlCanvasElement,
        scene: stalker_scene::Scene,
        texture_images: &js_sys::Array,
        mut live_primitives: Vec<Option<LivePrimitive>>,
        level_partitions: Option<LevelPartitions>,
    ) -> Result<Self, JsValue> {
        if live_primitives.is_empty() {
            live_primitives.resize(scene.primitives.len(), None);
        } else if live_primitives.len() != scene.primitives.len() {
            return Err(JsValue::from_str(
                "live primitive map does not match the assembled scene",
            ));
        }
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
        let format = capabilities
            .formats
            .iter()
            .copied()
            .find(wgpu::TextureFormat::is_srgb)
            .unwrap_or(capabilities.formats[0]);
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
        let bounds = level_partitions
            .as_ref()
            .map(|partitions| partitions.active().bounds)
            .unwrap_or(scene.bounds);
        let camera = Camera::new(bounds, scene_up_axis(&scene));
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
            active_lights(&scene, level_partitions.as_ref()),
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
        let material_bind_groups =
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
            depth,
            camera,
            bounds,
            pressed_keys: HashSet::new(),
            drag_button: None,
            fly_pointer_buttons: 0,
            last_pointer: Vec2::ZERO,
            last_frame_ms: 0.0,
            animation_duration_ms: scene.animation_duration_ms,
            animation_time_ms: 0.0,
            animation_playing: scene.animation_duration_ms.is_some(),
            // Museum rotation is two-sided by default. Both orientations draw
            // in one depth-tested pass, so the nearest surface wins; recovered
            // source culling remains available as an explicit comparison mode.
            show_back_faces: true,
            scene,
            level_partitions,
        })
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
        let delta = if self.last_frame_ms == 0.0 {
            0.0
        } else {
            ((timestamp_ms - self.last_frame_ms) / 1000.0).min(0.1) as f32
        };
        self.last_frame_ms = timestamp_ms;
        if self.animation_playing && delta > 0.0 {
            self.animation_time_ms += delta * 1_000.0;
            if let Some(duration) = self
                .animation_duration_ms
                .filter(|duration| *duration > 0.0)
            {
                self.animation_time_ms = self.animation_time_ms.rem_euclid(duration);
            }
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
            self.camera.position += movement.normalize_or_zero()
                * self.camera.radius
                * FLY_KEYBOARD_RADII_PER_SECOND
                * boost
                * delta;
            // Pointer locomotion is intentionally slower than W/S so a held
            // mouse button is useful for inspecting a model rather than
            // immediately flying through it. PointerEvent.buttons uses bit 0
            // for LMB and bit 1 for RMB; holding both cancels locomotion.
            let pointer_direction = fly_pointer_direction(self.fly_pointer_buttons);
            self.camera.position += forward
                * self.camera.radius
                * FLY_POINTER_RADII_PER_SECOND
                * pointer_direction
                * delta;
        }
    }

    fn background_color(&self) -> wgpu::Color {
        let Some(color) = self
            .level_partitions
            .as_ref()
            .map(|partitions| partitions.active().background_color)
        else {
            return wgpu::Color {
                r: 0.008,
                g: 0.012,
                b: 0.008,
                a: 1.0,
            };
        };
        wgpu::Color {
            r: f64::from((color >> 16) & 0xff) / 255.0,
            g: f64::from((color >> 8) & 0xff) / 255.0,
            b: f64::from(color & 0xff) / 255.0,
            a: 1.0,
        }
    }

    fn primitive_visible_at(&self, primitive_index: usize) -> bool {
        if self.level_partitions.as_ref().is_some_and(|partitions| {
            !partitions
                .active()
                .primitive_range
                .contains(&primitive_index)
        }) {
            return false;
        }
        self.live_primitives
            .get(primitive_index)
            .and_then(Option::as_ref)
            .map_or_else(
                || {
                    self.scene.primitive_visible_at(
                        &self.scene.primitives[primitive_index],
                        self.animation_time_ms,
                    )
                },
                |live| {
                    live.source_scene.primitive_visible_at(
                        &live.source_scene.primitives[live.source_primitive_index],
                        live.source_time_ms(self.animation_time_ms),
                    )
                },
            )
    }

    fn gpu_vertices_at(&self, world_time_ms: f32) -> Vec<GpuVertex> {
        let mut vertices = stalker_gpu::scene_vertices_at(&self.scene, world_time_ms);

        // A placed level primitive is animated by its *source* scene at its own
        // Java-derived phase offset, not by the flattened combined scene, so it
        // overwrites its own range after the base evaluation.
        for (primitive_index, live) in self.live_primitives.iter().enumerate() {
            let Some(live) = live else {
                continue;
            };
            let source_time_ms = live.source_time_ms(world_time_ms);
            let source_primitive = &live.source_scene.primitives[live.source_primitive_index];
            let evaluated = stalker_scene::placed_primitive_vertices_at(
                &live.source_scene,
                source_primitive,
                &live.placement,
                source_time_ms,
            );
            let target_range = self.vertex_ranges[primitive_index].clone();
            debug_assert_eq!(target_range.len(), evaluated.len());
            for (target, source) in vertices[target_range].iter_mut().zip(evaluated) {
                target.position = source.position;
                target.normal = source.normal;
                target.texcoord = live.source_scene.primitive_texcoord_at(
                    source_primitive,
                    source.texcoord,
                    source_time_ms,
                );
                target.color = source.color;
            }
        }
        vertices
    }

    fn render(&mut self, timestamp_ms: f64) {
        self.resize();
        self.update(timestamp_ms);
        let matrix = self
            .camera
            .matrix(self.config.width as f32 / self.config.height as f32);
        self.queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::bytes_of(&CameraUniform::new(
                &camera_view(&self.camera, matrix),
                self.show_back_faces,
                active_lights(&self.scene, self.level_partitions.as_ref()),
                self.animation_time_ms,
            )),
        );
        if self.animation_duration_ms.is_some() || self.camera_aligned.iter().any(|value| *value) {
            let models = self
                .transforms
                .iter()
                .zip(&self.camera_aligned)
                .map(|(transform, aligned)| {
                    gpu_model(transform, self.animation_time_ms, &self.camera, *aligned)
                })
                .collect::<Vec<_>>();
            self.queue
                .write_buffer(&self.model_buffer, 0, bytemuck::cast_slice(&models));
        }
        let animated_sprite = self.scene.primitives.iter().any(|primitive| {
            primitive
                .sprite
                .is_some_and(|sprite| sprite.animation_duration_ms().is_some())
        });
        if self.scene.skeleton.is_some()
            || animated_sprite
            || self.live_primitives.iter().any(Option::is_some)
        {
            let vertices = self.gpu_vertices_at(self.animation_time_ms);
            self.queue
                .write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(&vertices));
        }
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
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("museum render pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    // New in wgpu 25: 2D targets have no depth slice.
                    depth_slice: None,
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(self.background_color()),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(self.depth.attachment()),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            // In museum mode both orientations participate in the same depth
            // test. This is materially different from drawing recovered front
            // faces first and filling stencil holes later: a nearer back-facing
            // surface must be allowed to beat a farther front-facing surface.
            for draw in &self.draws {
                if !self.primitive_visible_at(draw.model_index) {
                    continue;
                }
                let model_size = GpuModel::STRIDE;
                let model_start = draw.model_index as wgpu::BufferAddress * model_size;
                pass.set_vertex_buffer(
                    1,
                    self.model_buffer
                        .slice(model_start..model_start + model_size),
                );
                let blending_mode = self.material_blending_modes[draw.material_index];
                // `show_back_faces` is the museum's inspection override; with it
                // off the recovered per-material culling decides.
                let cull_back_faces =
                    !self.show_back_faces && self.material_cull_back_faces[draw.material_index];
                pass.set_pipeline(self.pipelines.select(cull_back_faces, blending_mode));
                if let Some(constant) =
                    stalker_gpu::Jsr184Pipelines::blend_constant_for(blending_mode)
                {
                    pass.set_blend_constant(constant);
                }
                pass.set_bind_group(1, &self.material_bind_groups[draw.material_index], &[]);
                pass.draw_indexed(draw.indices.clone(), 0, 0..1);
            }
        }
        self.queue.submit(Some(encoder.finish()));
        frame.present();
    }
}

#[wasm_bindgen]
pub struct Viewer {
    app: Rc<RefCell<App>>,
}

#[wasm_bindgen]
impl Viewer {
    /// Reports the backend that actually created the adapter. Browser tests
    /// use this instead of assuming that a launch flag selected WebGPU/GL.
    pub fn renderer_backend(&self) -> String {
        self.app.borrow().renderer_backend.to_owned()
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
        let bounds = app.bounds;
        app.camera.reset(bounds);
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
        let _ = app
            .level_partitions
            .as_mut()
            .expect("section lookup proved level partitions exist")
            .activate(section_index);
        app.bounds = section.bounds;
        if reset_camera {
            let mode = app.camera.mode;
            app.camera.reset(section.bounds);
            app.camera.mode = mode;
        } else {
            app.camera.radius = section.bounds.radius.max(0.0001);
        }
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
        let pose = section
            .viewpoints
            .iter()
            .find(|(index, _)| *index == viewpoint_index)
            .map(|(_, pose)| *pose)
            .ok_or_else(|| {
                JsValue::from_str(&format!(
                    "level section {section_index} viewpoint {viewpoint_index} is absent"
                ))
            })?;
        let _ = app
            .level_partitions
            .as_mut()
            .expect("section lookup proved level partitions exist")
            .activate(section_index);
        app.bounds = section.bounds;
        app.camera.enter_viewpoint(section.bounds, pose);
        Ok(())
    }

    pub fn level_viewpoint_count(&self, section_index: usize) -> Result<usize, JsValue> {
        self.app
            .borrow()
            .level_partitions
            .as_ref()
            .and_then(|partitions| {
                partitions
                    .sections
                    .iter()
                    .find(|section| section.index == section_index)
            })
            .map(|section| section.viewpoints.len())
            .ok_or_else(|| JsValue::from_str(&format!("level section {section_index} is absent")))
    }

    pub fn level_section(&self) -> Result<usize, JsValue> {
        self.app
            .borrow()
            .level_partitions
            .as_ref()
            .map(|partitions| partitions.active().index)
            .ok_or_else(|| JsValue::from_str("viewer is not a level scene"))
    }

    pub fn level_section_count(&self) -> usize {
        self.app
            .borrow()
            .level_partitions
            .as_ref()
            .map_or(0, |partitions| partitions.sections.len())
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
        app.animation_time_ms = app
            .animation_duration_ms
            .filter(|duration| *duration > 0.0)
            .map_or(0.0, |duration| time_ms.rem_euclid(duration));
    }

    pub fn animation_duration_ms(&self) -> f32 {
        self.app.borrow().animation_duration_ms.unwrap_or(0.0)
    }

    pub fn animation_time_ms(&self) -> f32 {
        self.app.borrow().animation_time_ms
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
            let distance = app.camera.radius * FLY_POINTER_CLICK_RADII * direction;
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
                // as the view approached +/-Y. `ScreenAxes::from_view` is the
                // same computation the sprite path uses, and it is unit-tested
                // natively -- which this file cannot be, being wasm-only.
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
            let bounds = app.bounds;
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

struct LevelModelAsset {
    scene: Rc<stalker_scene::Scene>,
    texture_override_image: JsValue,
    material_texture_images: js_sys::Array,
}

struct LevelSceneSeed {
    scene: Rc<stalker_scene::Scene>,
    transform: stalker_scene::NodeTransform,
    source_user_ids: Vec<u32>,
    texture_override: Option<String>,
    texture_override_user_ids: Vec<u32>,
    animation_time_ms: f32,
}

impl LevelSceneSeed {
    fn is_live(&self) -> bool {
        self.scene.animation_duration_ms.is_some()
    }

    fn includes(&self, primitive: &stalker_scene::Primitive) -> bool {
        self.source_user_ids.is_empty()
            || primitive
                .source_user_id
                .is_some_and(|user_id| self.source_user_ids.contains(&user_id))
    }
}

struct LevelInstanceDefinition<'a> {
    model: &'a LevelPlacementResource,
    texture_override: Option<&'a LevelPlacementResource>,
    transform: &'a stalker_scene::NodeTransform,
    source_user_ids: &'a [u32],
    texture_override_user_ids: &'a [u32],
    animation_time_ms: f32,
}

fn append_level_model_instance(
    scene_seeds: &mut Vec<LevelSceneSeed>,
    expanded_texture_images: &js_sys::Array,
    assets: &HashMap<(String, String), LevelModelAsset>,
    definition: LevelInstanceDefinition<'_>,
) {
    let Some(model_sha256) = definition.model.sha256.as_ref() else {
        return;
    };
    let texture_sha256 = definition
        .texture_override
        .and_then(|texture| texture.sha256.as_deref())
        .unwrap_or_default();
    let Some(asset) = assets.get(&(model_sha256.clone(), texture_sha256.to_owned())) else {
        return;
    };
    for material_index in 0..asset.scene.materials.len() {
        let override_selected = definition.texture_override_user_ids.is_empty()
            || asset.scene.primitives.iter().any(|primitive| {
                primitive.material_index == material_index
                    && primitive.source_user_id.is_some_and(|user_id| {
                        definition.texture_override_user_ids.contains(&user_id)
                    })
            });
        let image = if !texture_sha256.is_empty() && override_selected {
            asset.texture_override_image.clone()
        } else {
            asset.material_texture_images.get(material_index as u32)
        };
        expanded_texture_images.push(&image);
    }
    scene_seeds.push(LevelSceneSeed {
        scene: Rc::clone(&asset.scene),
        transform: definition.transform.clone(),
        source_user_ids: definition.source_user_ids.to_vec(),
        texture_override: (!texture_sha256.is_empty()).then(|| texture_sha256.to_owned()),
        texture_override_user_ids: definition.texture_override_user_ids.to_vec(),
        animation_time_ms: definition.animation_time_ms,
    });
}

fn assemble_level_section(
    manifest: &LevelPlacementManifest,
    section_index: usize,
    assets: &HashMap<(String, String), LevelModelAsset>,
    sprite_textures: &HashMap<String, JsValue>,
) -> Result<
    (
        stalker_scene::Scene,
        js_sys::Array,
        Vec<Option<LivePrimitive>>,
    ),
    JsValue,
> {
    let section = manifest
        .sections
        .iter()
        .find(|section| section.index == section_index)
        .ok_or_else(|| JsValue::from_str(&format!("level section {section_index} is absent")))?;
    let mut scene_seeds = Vec::new();
    let texture_images = js_sys::Array::new();
    for instance in &section.instances {
        if matches!(instance.object_type, 1 | 2) {
            continue;
        }
        let Some(transform) = instance.transform.as_ref() else {
            continue;
        };
        if !instance.character_components.is_empty() {
            for component in &instance.character_components {
                if !component.initially_visible {
                    continue;
                }
                append_level_model_instance(
                    &mut scene_seeds,
                    &texture_images,
                    assets,
                    LevelInstanceDefinition {
                        model: &component.model,
                        texture_override: component.texture_override.as_ref(),
                        transform,
                        source_user_ids: &component.source_user_ids,
                        texture_override_user_ids: &component.texture_override_user_ids,
                        animation_time_ms: component.animation_time_ms,
                    },
                );
            }
            continue;
        }
        append_level_model_instance(
            &mut scene_seeds,
            &texture_images,
            assets,
            LevelInstanceDefinition {
                model: &instance.model,
                texture_override: Some(&instance.texture),
                transform,
                source_user_ids: &instance.source_user_ids,
                texture_override_user_ids: &instance.texture_override_user_ids,
                animation_time_ms: instance.animation_time_ms,
            },
        );
    }
    // The museum shows every recovered spawn in the selected section as an
    // archival overlay. Runtime visibility still depends on viewpoint/combat
    // state, which is preserved in the manifest rather than guessed here.
    for enemy in &section.enemies {
        for component in &enemy.components {
            if !component.initially_visible {
                continue;
            }
            append_level_model_instance(
                &mut scene_seeds,
                &texture_images,
                assets,
                LevelInstanceDefinition {
                    model: &component.model,
                    texture_override: component.texture_override.as_ref(),
                    transform: &enemy.transform,
                    source_user_ids: &component.source_user_ids,
                    texture_override_user_ids: &component.texture_override_user_ids,
                    animation_time_ms: component.animation_time_ms,
                },
            );
        }
    }
    let scene_instances = scene_seeds
        .iter()
        .map(|seed| stalker_scene::StaticSceneInstance {
            scene: &seed.scene,
            transform: &seed.transform,
            source_user_ids: (!seed.source_user_ids.is_empty())
                .then_some(seed.source_user_ids.as_slice()),
            texture_override: seed.texture_override.as_deref(),
            texture_override_user_ids: (!seed.texture_override_user_ids.is_empty())
                .then_some(seed.texture_override_user_ids.as_slice()),
            time_ms: seed.animation_time_ms,
            include_invisible_primitives: seed.is_live(),
        })
        .collect::<Vec<_>>();
    let mut scene = if scene_instances.is_empty() {
        stalker_scene::Scene {
            source_format: "stalker-assembled-level-scene-v2".into(),
            up_axis: match manifest.runtime_profile {
                stalker_scene::LevelRuntimeProfile::M3g => stalker_scene::UpAxis::Y,
                stalker_scene::LevelRuntimeProfile::Mascot => stalker_scene::UpAxis::Z,
            },
            primitives: Vec::new(),
            materials: Vec::new(),
            lights: Vec::new(),
            cull_back_faces: true,
            two_sided_lighting: false,
            animation_duration_ms: None,
            skeleton: None,
            bounds: stalker_scene::Bounds {
                minimum: [0.0; 3],
                maximum: [0.0; 3],
                center: [0.0; 3],
                radius: 1.0,
            },
        }
    } else {
        stalker_scene::assemble_static_scene_instances(&scene_instances)
            .map_err(|error| JsValue::from_str(&error.to_string()))?
    };
    scene.source_format = match manifest.runtime_profile {
        stalker_scene::LevelRuntimeProfile::Mascot => {
            "stalker-assembled-mascot-level-scene-v2".into()
        }
        stalker_scene::LevelRuntimeProfile::M3g => "stalker-assembled-m3g-level-scene-v2".into(),
    };
    let mut live_primitives = Vec::with_capacity(scene.primitives.len());
    for seed in &scene_seeds {
        for (source_primitive_index, primitive) in seed.scene.primitives.iter().enumerate() {
            if !seed.includes(primitive)
                || (!seed.is_live()
                    && !seed
                        .scene
                        .primitive_visible_at(primitive, seed.animation_time_ms))
            {
                continue;
            }
            live_primitives.push(seed.is_live().then(|| LivePrimitive {
                source_scene: Rc::clone(&seed.scene),
                source_primitive_index,
                placement: seed.transform.clone(),
                phase_offset_ms: seed.animation_time_ms,
            }));
        }
        if let Some(duration) = seed.scene.animation_duration_ms {
            scene.animation_duration_ms = Some(
                scene
                    .animation_duration_ms
                    .map_or(duration, |current| current.max(duration)),
            );
        }
    }
    if live_primitives.len() != scene.primitives.len() {
        return Err(JsValue::from_str(
            "assembled level primitive map disagrees with its source selections",
        ));
    }
    let packed_ambient = section.ambient_light_color;
    if section.ambient_light_intensity != 0.0 {
        scene.lights.push(stalker_scene::SceneLight {
            user_id: 0,
            mode: 128,
            transform: stalker_scene::NodeTransform::default(),
            color: [
                ((packed_ambient >> 16) & 0xff) as f32 / 255.0,
                ((packed_ambient >> 8) & 0xff) as f32 / 255.0,
                (packed_ambient & 0xff) as f32 / 255.0,
            ],
            intensity: section.ambient_light_intensity,
            attenuation: [1.0, 0.0, 0.0],
            spot_angle_degrees: 45.0,
            spot_exponent: 0.0,
            color_animation: None,
            intensity_animation: None,
        });
    }
    let _background_color = section.background_color;
    for instance in &section.instances {
        if instance.object_type != 2 {
            continue;
        }
        let (Some(transform), Some(model_sha256)) =
            (instance.transform.as_ref(), instance.model.sha256.as_ref())
        else {
            continue;
        };
        let texture_sha256 = instance.texture.sha256.as_deref().unwrap_or_default();
        let Some(asset) = assets.get(&(model_sha256.clone(), texture_sha256.to_owned())) else {
            continue;
        };
        let user_id = u32::try_from(instance.flags).map_err(|_| {
            JsValue::from_str(&format!(
                "light object has invalid negative M3G user ID {}",
                instance.flags
            ))
        })?;
        let mut light = asset
            .scene
            .lights
            .iter()
            .find(|light| light.user_id == user_id)
            .cloned()
            .ok_or_else(|| {
                JsValue::from_str(&format!(
                    "{} contains no M3G light with user ID {user_id}",
                    instance.model.name
                ))
            })?;
        let translation_animation = light.transform.translation_animation.take();
        let orientation_animation = light.transform.orientation_animation.take();
        light.transform = transform.clone();
        light.transform.translation_animation = translation_animation;
        light.transform.orientation_animation = orientation_animation;
        for duration in [
            light.transform.translation_animation.as_ref(),
            light.transform.orientation_animation.as_ref(),
            light.color_animation.as_ref(),
            light.intensity_animation.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(|channel| channel.duration_ms)
        {
            scene.animation_duration_ms = Some(
                scene
                    .animation_duration_ms
                    .map_or(duration, |current| current.max(duration)),
            );
        }
        scene.lights.push(light);
    }
    for instance in &section.instances {
        let (Some(sprite), Some(transform), Some(texture_sha256)) = (
            instance.sprite,
            instance.transform.as_ref(),
            instance.texture.sha256.as_ref(),
        ) else {
            continue;
        };
        let texture_image = sprite_textures.get(texture_sha256).ok_or_else(|| {
            JsValue::from_str(&format!(
                "sprite texture {} ({texture_sha256}) was not loaded",
                instance.texture.name
            ))
        })?;
        scene
            .push_m3g_scaled_sprite(
                texture_sha256.clone(),
                transform.clone(),
                instance.render_mode,
                sprite,
            )
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        texture_images.push(texture_image);
    }
    scene
        .recalculate_bounds()
        .map_err(|error| JsValue::from_str(&error.to_string()))?;
    live_primitives.resize(scene.primitives.len(), None);
    Ok((scene, texture_images, live_primitives))
}

/// Builds every section from one exact build manifest into a single GPU-ready
/// scene. Section ranges remain explicit so the viewer can change rooms by
/// selecting resident primitives and lights instead of rebuilding or reloading.
fn assemble_level_scene(
    manifest: &LevelPlacementManifest,
    initial_section_index: usize,
    assets: &HashMap<(String, String), LevelModelAsset>,
    sprite_textures: &HashMap<String, JsValue>,
) -> Result<AssembledLevelScene, JsValue> {
    if let Some(section_index) = manifest.initial_section_index {
        let initial_section = manifest
            .sections
            .iter()
            .find(|section| section.index == section_index)
            .ok_or_else(|| JsValue::from_str("initial level section is absent"))?;
        if let Some(viewpoint_index) = manifest.initial_viewpoint_index {
            if !initial_section
                .viewpoints
                .iter()
                .any(|viewpoint| viewpoint.index == viewpoint_index)
            {
                return Err(JsValue::from_str("initial level viewpoint is absent"));
            }
        }
    } else if manifest.initial_viewpoint_index.is_some() {
        return Err(JsValue::from_str(
            "initial level viewpoint has no initial section",
        ));
    }
    let up_axis = match manifest.runtime_profile {
        stalker_scene::LevelRuntimeProfile::M3g => stalker_scene::UpAxis::Y,
        stalker_scene::LevelRuntimeProfile::Mascot => stalker_scene::UpAxis::Z,
    };
    let mut combined = stalker_scene::Scene {
        source_format: match manifest.runtime_profile {
            stalker_scene::LevelRuntimeProfile::Mascot => {
                "stalker-assembled-mascot-level-scene-v3".into()
            }
            stalker_scene::LevelRuntimeProfile::M3g => {
                "stalker-assembled-m3g-level-scene-v3".into()
            }
        },
        up_axis,
        primitives: Vec::new(),
        materials: Vec::new(),
        lights: Vec::new(),
        cull_back_faces: true,
        two_sided_lighting: false,
        animation_duration_ms: None,
        skeleton: None,
        bounds: stalker_scene::Bounds {
            minimum: [0.0; 3],
            maximum: [0.0; 3],
            center: [0.0; 3],
            radius: 1.0,
        },
    };
    let texture_images = js_sys::Array::new();
    let mut live_primitives = Vec::new();
    let mut sections = Vec::with_capacity(manifest.sections.len());

    for manifest_section in &manifest.sections {
        let (mut section, section_images, section_live_primitives) =
            assemble_level_section(manifest, manifest_section.index, assets, sprite_textures)?;
        if section.skeleton.is_some() {
            return Err(JsValue::from_str(
                "assembled level sections must contain flattened skeletons",
            ));
        }
        if section_images.length() != section.materials.len() as u32 {
            return Err(JsValue::from_str(&format!(
                "level section {} has {} materials but {} texture slots",
                manifest_section.index,
                section.materials.len(),
                section_images.length()
            )));
        }
        let primitive_start = combined.primitives.len();
        let light_start = combined.lights.len();
        let material_base = combined.materials.len();
        for primitive in &mut section.primitives {
            primitive.material_index += material_base;
        }
        for image_index in 0..section_images.length() {
            texture_images.push(&section_images.get(image_index));
        }
        combined.primitives.append(&mut section.primitives);
        combined.materials.append(&mut section.materials);
        combined.lights.append(&mut section.lights);
        combined.cull_back_faces &= section.cull_back_faces;
        combined.two_sided_lighting |= section.two_sided_lighting;
        if let Some(duration) = section.animation_duration_ms {
            combined.animation_duration_ms = Some(
                combined
                    .animation_duration_ms
                    .map_or(duration, |current| current.max(duration)),
            );
        }
        live_primitives.extend(section_live_primitives);
        sections.push(LevelSectionPartition {
            index: manifest_section.index,
            primitive_range: primitive_start..combined.primitives.len(),
            light_range: light_start..combined.lights.len(),
            bounds: section.bounds,
            background_color: manifest_section.background_color,
            viewpoints: manifest_section
                .viewpoints
                .iter()
                .map(|viewpoint| (viewpoint.index, viewpoint.camera))
                .collect(),
        });
    }

    let active = sections
        .iter()
        .position(|section| section.index == initial_section_index)
        .ok_or_else(|| {
            JsValue::from_str(&format!("level section {initial_section_index} is absent"))
        })?;
    if !combined.primitives.is_empty() {
        combined
            .recalculate_bounds()
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
    }
    Ok((
        combined,
        texture_images,
        live_primitives,
        LevelPartitions { sections, active },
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
    start_scene_viewer(canvas, scene, texture_images, Vec::new(), None).await
}

#[wasm_bindgen]
pub async fn start_m3g_viewer(
    canvas: HtmlCanvasElement,
    data: Vec<u8>,
    texture_images: js_sys::Array,
) -> Result<Viewer, JsValue> {
    let scene =
        stalker_scene::from_m3g(&data).map_err(|error| JsValue::from_str(&error.to_string()))?;
    start_scene_viewer(canvas, scene, texture_images, Vec::new(), None).await
}

#[wasm_bindgen]
pub async fn start_scene_viewer_json(
    canvas: HtmlCanvasElement,
    data: Vec<u8>,
    texture_images: js_sys::Array,
) -> Result<Viewer, JsValue> {
    let scene = serde_json::from_slice(&data)
        .map_err(|error| JsValue::from_str(&format!("invalid SceneV1 JSON: {error}")))?;
    start_scene_viewer(canvas, scene, texture_images, Vec::new(), None).await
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
                texture_override_image: texture_images.get(index),
                material_texture_images: per_material_images,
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
    let (scene, expanded_texture_images, live_primitives, level_partitions) =
        assemble_level_scene(&manifest, section_index, &assets, &sprite_textures)?;
    start_scene_viewer(
        canvas,
        scene,
        expanded_texture_images,
        live_primitives,
        Some(level_partitions),
    )
    .await
}

async fn start_scene_viewer(
    canvas: HtmlCanvasElement,
    scene: stalker_scene::Scene,
    texture_images: js_sys::Array,
    live_primitives: Vec<Option<LivePrimitive>>,
    level_partitions: Option<LevelPartitions>,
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
            level_partitions,
        )
        .await?,
    ));
    attach_events(&app)?;
    start_render_loop(Rc::clone(&app))?;
    Ok(Viewer { app })
}

#[cfg(test)]
mod tests {
    use super::fly_pointer_direction;

    #[test]
    fn fly_pointer_buttons_move_in_opposite_directions_and_cancel_together() {
        assert_eq!(fly_pointer_direction(0), 0.0);
        assert_eq!(fly_pointer_direction(1), 1.0);
        assert_eq!(fly_pointer_direction(2), -1.0);
        assert_eq!(fly_pointer_direction(3), 0.0);
    }
}
