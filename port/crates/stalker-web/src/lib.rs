#![cfg(target_arch = "wasm32")]

use bytemuck::{Pod, Zeroable};
use glam::{Mat4, Vec2, Vec3};
use serde::Deserialize;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::rc::Rc;
use wasm_bindgen::prelude::*;
use wasm_bindgen::JsCast;
use web_sys::{HtmlCanvasElement, KeyboardEvent, PointerEvent, WheelEvent};
use wgpu::util::DeviceExt;

const MAX_SCENE_LIGHTS: usize = 40;

const SHADER: &str = r#"
const MAX_SCENE_LIGHTS: u32 = 40u;

struct Light {
    position_mode: vec4<f32>,
    direction_intensity: vec4<f32>,
    color_spot_cos: vec4<f32>,
    attenuation_spot_exponent: vec4<f32>,
};

struct Camera {
    view_projection: mat4x4<f32>,
    inspection: vec4<f32>,
    light_meta: vec4<f32>,
    eye_position: vec4<f32>,
    lights: array<Light, 40>,
};

@group(0) @binding(0)
var<uniform> camera: Camera;

struct VertexInput {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) texcoord: vec2<f32>,
    @location(3) color: vec4<f32>,
    @location(4) model_0: vec4<f32>,
    @location(5) model_1: vec4<f32>,
    @location(6) model_2: vec4<f32>,
    @location(7) model_3: vec4<f32>,
    @location(8) normal_0: vec4<f32>,
    @location(9) normal_1: vec4<f32>,
    @location(10) normal_2: vec4<f32>,
};

struct VertexOutput {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) texcoord: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) world_position: vec3<f32>,
};

struct Material {
    color: vec4<f32>,
    parameters: vec4<f32>,
    emissive: vec4<f32>,
    ambient: vec4<f32>,
};

@group(1) @binding(0)
var material_texture: texture_2d<f32>;

@group(1) @binding(1)
var material_sampler: sampler;

@group(1) @binding(2)
var<uniform> material: Material;

@vertex
fn vertex_main(input: VertexInput) -> VertexOutput {
    var output: VertexOutput;
    let model = mat4x4<f32>(input.model_0, input.model_1, input.model_2, input.model_3);
    let normal_matrix = mat3x3<f32>(input.normal_0.xyz, input.normal_1.xyz, input.normal_2.xyz);
    let world_position = model * vec4<f32>(input.position, 1.0);
    output.clip_position = camera.view_projection * world_position;
    output.normal = normalize(normal_matrix * input.normal);
    output.texcoord = input.texcoord;
    output.color = input.color;
    output.world_position = world_position.xyz;
    return output;
}

@fragment
fn fragment_main(input: VertexOutput, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    var normal = input.normal;
    if (material.parameters.z > 0.5 || camera.inspection.x > 0.5) && !front_facing {
        normal = -normal;
    }
    let sampled = textureSample(material_texture, material_sampler, input.texcoord);
    let surface = mix(vec4<f32>(1.0), sampled, material.parameters.y);
    let texture_alpha = mix(1.0, surface.a, material.emissive.w);
    let alpha = texture_alpha * input.color.a * material.color.a;
    if alpha < material.parameters.x {
        discard;
    }

    var lit = material.emissive.rgb;
    if material.parameters.w > 0.5 {
        lit += material.color.rgb;
    } else if camera.light_meta.x < 0.5 {
        // Standalone assets without recovered lights retain a neutral museum
        // inspection rig so they remain legible.
        let fallback_light = normalize(vec3<f32>(0.35, 0.8, 0.5));
        let diffuse = max(dot(normal, fallback_light), 0.0);
        let rim = pow(1.0 - abs(normal.z), 2.0) * 0.16;
        lit += material.color.rgb * (0.2 + diffuse * 0.72 + rim);
    } else {
        for (var i = 0u; i < MAX_SCENE_LIGHTS; i += 1u) {
            if f32(i) >= camera.light_meta.x {
                break;
            }
            let scene_light = camera.lights[i];
            let mode = u32(scene_light.position_mode.w + 0.5);
            if mode == 128u {
                lit += material.ambient.rgb * scene_light.color_spot_cos.rgb
                    * scene_light.direction_intensity.w;
                continue;
            }

            var to_light = -scene_light.direction_intensity.xyz;
            var attenuation = 1.0;
            var inside_spot = true;
            if mode == 130u || mode == 131u {
                let light_delta = scene_light.position_mode.xyz - input.world_position;
                let distance_to_light = length(light_delta);
                if distance_to_light > 0.000001 {
                    to_light = light_delta / distance_to_light;
                }
                let attenuation_terms = scene_light.attenuation_spot_exponent.xyz;
                attenuation = 1.0 / max(
                    attenuation_terms.x
                        + attenuation_terms.y * distance_to_light
                        + attenuation_terms.z * distance_to_light * distance_to_light,
                    0.000001,
                );
                if mode == 131u {
                    let from_light = -to_light;
                    let spot_alignment = dot(
                        from_light,
                        normalize(scene_light.direction_intensity.xyz),
                    );
                    inside_spot = spot_alignment >= scene_light.color_spot_cos.w;
                    if inside_spot {
                        attenuation *= pow(
                            max(spot_alignment, 0.0),
                            scene_light.attenuation_spot_exponent.w,
                        );
                    }
                }
            }
            if inside_spot {
                let diffuse = max(dot(normal, normalize(to_light)), 0.0);
                lit += material.color.rgb * scene_light.color_spot_cos.rgb
                    * scene_light.direction_intensity.w * attenuation * diffuse;
            }
        }
    }
    return vec4<f32>(surface.rgb * input.color.rgb * lit, alpha);
}
"#;

#[derive(Debug, Deserialize)]
struct LevelPlacementManifest {
    sections: Vec<LevelPlacementSection>,
}

#[derive(Debug, Deserialize)]
struct LevelPlacementSection {
    index: usize,
    ambient_light_color: u32,
    ambient_light_intensity: f32,
    background_color: u32,
    instances: Vec<LevelPlacementInstance>,
}

#[derive(Debug, Deserialize)]
struct LevelPlacementInstance {
    object_type: i8,
    render_mode: i8,
    flags: i8,
    model: LevelPlacementResource,
    texture: LevelPlacementResource,
    sprite: Option<stalker_scene::ScaledSprite>,
    transform: Option<stalker_scene::NodeTransform>,
}

#[derive(Debug, Deserialize)]
struct LevelPlacementResource {
    name: String,
    sha256: Option<String>,
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuVertex {
    position: [f32; 3],
    normal: [f32; 3],
    texcoord: [f32; 2],
    color: [f32; 4],
}

impl GpuVertex {
    const ATTRIBUTES: [wgpu::VertexAttribute; 4] =
        wgpu::vertex_attr_array![0 => Float32x3, 1 => Float32x3, 2 => Float32x2, 3 => Float32x4];

    fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuModel {
    model: [[f32; 4]; 4],
    normal: [[f32; 4]; 3],
}

impl GpuModel {
    const ATTRIBUTES: [wgpu::VertexAttribute; 7] = wgpu::vertex_attr_array![
        4 => Float32x4,
        5 => Float32x4,
        6 => Float32x4,
        7 => Float32x4,
        8 => Float32x4,
        9 => Float32x4,
        10 => Float32x4
    ];

    fn new(
        transform: &stalker_scene::NodeTransform,
        animation_time_ms: f32,
        camera: &Camera,
        camera_aligned: bool,
    ) -> Self {
        let source = transform.matrix_at(animation_time_ms);
        let model = if camera_aligned {
            let (right, up, backward) = camera.screen_axes();
            let scale_x = source.transform_vector3(Vec3::X).length();
            let scale_y = source.transform_vector3(Vec3::Y).length();
            let scale_z = source.transform_vector3(Vec3::Z).length();
            Mat4::from_cols(
                (right * scale_x).extend(0.0),
                (up * scale_y).extend(0.0),
                (backward * scale_z).extend(0.0),
                source.transform_point3(Vec3::ZERO).extend(1.0),
            )
        } else {
            source
        };
        let normal = model.inverse().transpose();
        let normal_columns = normal.to_cols_array_2d();
        Self {
            model: model.to_cols_array_2d(),
            normal: [normal_columns[0], normal_columns[1], normal_columns[2]],
        }
    }

    fn layout() -> wgpu::VertexBufferLayout<'static> {
        wgpu::VertexBufferLayout {
            array_stride: std::mem::size_of::<Self>() as wgpu::BufferAddress,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &Self::ATTRIBUTES,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct CameraUniform {
    view_projection: [[f32; 4]; 4],
    inspection: [f32; 4],
    light_meta: [f32; 4],
    eye_position: [f32; 4],
    lights: [GpuLight; MAX_SCENE_LIGHTS],
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct GpuLight {
    position_mode: [f32; 4],
    direction_intensity: [f32; 4],
    color_spot_cos: [f32; 4],
    attenuation_spot_exponent: [f32; 4],
}

impl CameraUniform {
    fn new(
        view_projection: Mat4,
        inspection: bool,
        scene: &stalker_scene::Scene,
        world_time_ms: f32,
        camera: &Camera,
    ) -> Self {
        let states = scene.light_states_at(world_time_ms);
        let count = states.len().min(MAX_SCENE_LIGHTS);
        let mut lights = [GpuLight::zeroed(); MAX_SCENE_LIGHTS];
        for (target, state) in lights.iter_mut().zip(states.into_iter()).take(count) {
            *target = GpuLight {
                position_mode: [
                    state.position[0],
                    state.position[1],
                    state.position[2],
                    f32::from(state.mode),
                ],
                direction_intensity: [
                    state.direction[0],
                    state.direction[1],
                    state.direction[2],
                    state.intensity,
                ],
                color_spot_cos: [
                    state.color[0],
                    state.color[1],
                    state.color[2],
                    state.spot_angle_degrees.to_radians().cos(),
                ],
                attenuation_spot_exponent: [
                    state.attenuation[0],
                    state.attenuation[1],
                    state.attenuation[2],
                    state.spot_exponent,
                ],
            };
        }
        Self {
            view_projection: view_projection.to_cols_array_2d(),
            inspection: [if inspection { 1.0 } else { 0.0 }, 0.0, 0.0, 0.0],
            light_meta: [count as f32, 0.0, 0.0, 0.0],
            eye_position: [camera.position.x, camera.position.y, camera.position.z, 1.0],
            lights,
        }
    }
}

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct MaterialUniform {
    color: [f32; 4],
    parameters: [f32; 4],
    emissive: [f32; 4],
    ambient: [f32; 4],
}

struct Draw {
    indices: Range<u32>,
    material_index: usize,
    model_index: usize,
}

struct Pipelines {
    opaque: wgpu::RenderPipeline,
    alpha: wgpu::RenderPipeline,
    additive: wgpu::RenderPipeline,
    alpha_additive: wgpu::RenderPipeline,
    half: wgpu::RenderPipeline,
    subtract: wgpu::RenderPipeline,
}

#[derive(Clone, Copy)]
enum StencilMode {
    Primary,
    GapFill,
}

impl Pipelines {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::PipelineLayout,
        shader: &wgpu::ShaderModule,
        format: wgpu::TextureFormat,
        cull_mode: Option<wgpu::Face>,
        stencil_mode: StencilMode,
        label: &'static str,
    ) -> Self {
        let additive = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let half = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Constant,
                dst_factor: wgpu::BlendFactor::Constant,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: additive.alpha,
        };
        let subtract = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::ReverseSubtract,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::Zero,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };
        let alpha_additive = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent::OVER,
        };
        Self {
            opaque: create_pipeline(
                device,
                layout,
                shader,
                format,
                cull_mode,
                stencil_mode,
                None,
                label,
            ),
            alpha: create_pipeline(
                device,
                layout,
                shader,
                format,
                cull_mode,
                stencil_mode,
                Some(wgpu::BlendState::ALPHA_BLENDING),
                label,
            ),
            additive: create_pipeline(
                device,
                layout,
                shader,
                format,
                cull_mode,
                stencil_mode,
                Some(additive),
                label,
            ),
            alpha_additive: create_pipeline(
                device,
                layout,
                shader,
                format,
                cull_mode,
                stencil_mode,
                Some(alpha_additive),
                label,
            ),
            half: create_pipeline(
                device,
                layout,
                shader,
                format,
                cull_mode,
                stencil_mode,
                Some(half),
                label,
            ),
            subtract: create_pipeline(
                device,
                layout,
                shader,
                format,
                cull_mode,
                stencil_mode,
                Some(subtract),
                label,
            ),
        }
    }

    fn for_mode(&self, mode: i8) -> &wgpu::RenderPipeline {
        match mode {
            0 => &self.opaque,
            2 => &self.half,
            4 => &self.additive,
            6 => &self.subtract,
            65 => &self.alpha_additive,
            _ => &self.alpha,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CameraMode {
    Orbit,
    Fly,
}

struct Camera {
    mode: CameraMode,
    target: Vec3,
    position: Vec3,
    yaw: f32,
    pitch: f32,
    distance: f32,
    radius: f32,
}

impl Camera {
    fn new(bounds: stalker_scene::Bounds) -> Self {
        let target = Vec3::from_array(bounds.center);
        let radius = bounds.radius.max(0.5);
        let mut camera = Self {
            mode: CameraMode::Orbit,
            target,
            position: Vec3::ZERO,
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
        self.position = self.target
            + Vec3::new(
                horizontal * self.yaw.sin(),
                self.distance * self.pitch.sin(),
                horizontal * self.yaw.cos(),
            );
    }

    fn forward(&self) -> Vec3 {
        Vec3::new(
            -self.yaw.sin() * self.pitch.cos(),
            -self.pitch.sin(),
            -self.yaw.cos() * self.pitch.cos(),
        )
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
    fn screen_axes(&self) -> (Vec3, Vec3, Vec3) {
        let forward = self.view_direction();
        let right = forward.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(forward).normalize_or_zero();
        (right, up, -forward)
    }

    fn matrix(&self, aspect: f32) -> Mat4 {
        let projection = Mat4::perspective_rh(
            50.0f32.to_radians(),
            aspect.max(0.01),
            0.01,
            self.radius * 200.0 + 100.0,
        );
        let target = if self.mode == CameraMode::Orbit {
            self.target
        } else {
            self.position + self.forward()
        };
        projection * Mat4::look_at_rh(self.position, target, Vec3::Y)
    }

    fn reset(&mut self, bounds: stalker_scene::Bounds) {
        *self = Self::new(bounds);
    }
}

struct DepthTexture {
    view: wgpu::TextureView,
}

impl DepthTexture {
    fn new(device: &wgpu::Device, width: u32, height: u32) -> Self {
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("museum depth texture"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Depth24PlusStencil8,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        Self {
            view: texture.create_view(&wgpu::TextureViewDescriptor::default()),
        }
    }
}

fn create_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    cull_mode: Option<wgpu::Face>,
    stencil_mode: StencilMode,
    blend: Option<wgpu::BlendState>,
    label: &'static str,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: "vertex_main",
            buffers: &[GpuVertex::layout(), GpuModel::layout()],
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: "fragment_main",
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            topology: wgpu::PrimitiveTopology::TriangleList,
            cull_mode,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: wgpu::TextureFormat::Depth24PlusStencil8,
            depth_write_enabled: true,
            depth_compare: wgpu::CompareFunction::Less,
            stencil: wgpu::StencilState {
                front: wgpu::StencilFaceState {
                    compare: match stencil_mode {
                        StencilMode::Primary => wgpu::CompareFunction::Always,
                        StencilMode::GapFill => wgpu::CompareFunction::Equal,
                    },
                    fail_op: wgpu::StencilOperation::Keep,
                    depth_fail_op: wgpu::StencilOperation::Keep,
                    pass_op: match stencil_mode {
                        StencilMode::Primary => wgpu::StencilOperation::Replace,
                        StencilMode::GapFill => wgpu::StencilOperation::Keep,
                    },
                },
                back: wgpu::StencilFaceState {
                    compare: match stencil_mode {
                        StencilMode::Primary => wgpu::CompareFunction::Always,
                        StencilMode::GapFill => wgpu::CompareFunction::Equal,
                    },
                    fail_op: wgpu::StencilOperation::Keep,
                    depth_fail_op: wgpu::StencilOperation::Keep,
                    pass_op: match stencil_mode {
                        StencilMode::Primary => wgpu::StencilOperation::Replace,
                        StencilMode::GapFill => wgpu::StencilOperation::Keep,
                    },
                },
                read_mask: 0xff,
                write_mask: 0xff,
            },
            bias: Default::default(),
        }),
        multisample: Default::default(),
        multiview: None,
    })
}

fn material_bind_groups(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    scene: &stalker_scene::Scene,
    texture_images: &js_sys::Array,
) -> Vec<wgpu::BindGroup> {
    scene
        .materials
        .iter()
        .enumerate()
        .map(|(material_index, material)| {
            let filter = if material.linear_filtering {
                wgpu::FilterMode::Linear
            } else {
                wgpu::FilterMode::Nearest
            };
            let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("museum material sampler"),
                address_mode_u: wgpu::AddressMode::Repeat,
                address_mode_v: wgpu::AddressMode::Repeat,
                address_mode_w: wgpu::AddressMode::Repeat,
                mag_filter: filter,
                min_filter: filter,
                mipmap_filter: wgpu::FilterMode::Nearest,
                ..Default::default()
            });
            let value = texture_images.get(material_index as u32);
            let image = value.dyn_into::<web_sys::ImageBitmap>().ok();
            let (width, height) = image
                .as_ref()
                .map(|image| (image.width().max(1), image.height().max(1)))
                .unwrap_or((1, 1));
            let texture = device.create_texture(&wgpu::TextureDescriptor {
                label: Some("museum material texture"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                // Keep the external-copy destination compatible with WebGPU and
                // Firefox's WebGL backend; color conversion happens during upload.
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_DST
                    | wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            if let Some(image) = image {
                queue.copy_external_image_to_texture(
                    &wgpu::ImageCopyExternalImage {
                        source: wgpu::ExternalImageSource::ImageBitmap(image),
                        origin: wgpu::Origin2d::ZERO,
                        flip_y: false,
                    },
                    wgpu::ImageCopyTexture {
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
                queue.write_texture(
                    wgpu::ImageCopyTexture {
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &[255, 255, 255, 255],
                    wgpu::ImageDataLayout {
                        offset: 0,
                        bytes_per_row: Some(4),
                        rows_per_image: Some(1),
                    },
                    wgpu::Extent3d {
                        width: 1,
                        height: 1,
                        depth_or_array_layers: 1,
                    },
                );
            }
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let uniform = MaterialUniform {
                color: material.diffuse_color,
                parameters: [
                    material.alpha_threshold.clamp(0.0, 1.0),
                    if material.texture.is_some() { 1.0 } else { 0.0 },
                    if material
                        .two_sided_lighting
                        .unwrap_or(scene.two_sided_lighting)
                    {
                        1.0
                    } else {
                        0.0
                    },
                    if material.unlit { 1.0 } else { 0.0 },
                ],
                emissive: [
                    material.emissive_color[0],
                    material.emissive_color[1],
                    material.emissive_color[2],
                    if material.use_texture_alpha { 1.0 } else { 0.0 },
                ],
                ambient: [
                    material.ambient_color[0],
                    material.ambient_color[1],
                    material.ambient_color[2],
                    1.0,
                ],
            };
            let buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("museum material uniform"),
                contents: bytemuck::bytes_of(&uniform),
                usage: wgpu::BufferUsages::UNIFORM,
            });
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("museum material bind group"),
                layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&view),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&sampler),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: buffer.as_entire_binding(),
                    },
                ],
            })
        })
        .collect()
}

struct App {
    canvas: HtmlCanvasElement,
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    culled_pipelines: Pipelines,
    unculled_pipelines: Pipelines,
    backface_gap_pipelines: Pipelines,
    vertex_buffer: wgpu::Buffer,
    model_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    transforms: Vec<stalker_scene::NodeTransform>,
    camera_aligned: Vec<bool>,
    draws: Vec<Draw>,
    material_bind_groups: Vec<wgpu::BindGroup>,
    material_blending_modes: Vec<i8>,
    material_cull_back_faces: Vec<bool>,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    depth: DepthTexture,
    camera: Camera,
    bounds: stalker_scene::Bounds,
    pressed_keys: HashSet<String>,
    drag_button: Option<i16>,
    last_pointer: Vec2,
    last_frame_ms: f64,
    animation_duration_ms: Option<f32>,
    animation_time_ms: f32,
    animation_playing: bool,
    show_back_faces: bool,
    scene: stalker_scene::Scene,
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
    ) -> Result<Self, JsValue> {
        let mut vertices = Vec::new();
        let mut indices = Vec::new();
        let mut draws = Vec::new();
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
        let skeleton_matrices = scene.skeleton_matrices_at(0.0);
        for (model_index, primitive) in scene.primitives.iter().enumerate() {
            let base = vertices.len() as u32;
            let first_index = indices.len() as u32;
            vertices.extend(primitive.vertices.iter().map(|vertex| {
                let vertex = scene.deform_vertex(vertex, skeleton_matrices.as_deref());
                GpuVertex {
                    position: vertex.position,
                    normal: vertex.normal,
                    texcoord: scene.primitive_texcoord_at(primitive, vertex.texcoord, 0.0),
                    color: vertex.color,
                }
            }));
            indices.extend(primitive.indices.iter().map(|index| index + base));
            draws.push(Draw {
                indices: first_index..indices.len() as u32,
                material_index: primitive.material_index,
                model_index,
            });
        }

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::BROWSER_WEBGPU | wgpu::Backends::GL,
            ..Default::default()
        });
        let surface = instance
            .create_surface(wgpu::SurfaceTarget::Canvas(canvas.clone()))
            .map_err(|error| JsValue::from_str(&error.to_string()))?;
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::HighPerformance,
                compatible_surface: Some(&surface),
                force_fallback_adapter: false,
            })
            .await
            .ok_or_else(|| JsValue::from_str("no WebGPU or WebGL2 adapter is available"))?;
        let limits = if adapter.get_info().backend == wgpu::Backend::Gl {
            wgpu::Limits::downlevel_webgl2_defaults()
        } else {
            wgpu::Limits::default()
        };
        let (device, queue) = adapter
            .request_device(
                &wgpu::DeviceDescriptor {
                    label: Some("museum device"),
                    required_features: wgpu::Features::empty(),
                    required_limits: limits,
                },
                None,
            )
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
        let camera = Camera::new(scene.bounds);
        let models = transforms
            .iter()
            .zip(&camera_aligned)
            .map(|(transform, aligned)| GpuModel::new(transform, 0.0, &camera, *aligned))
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
            camera.matrix(width as f32 / height as f32),
            true,
            &scene,
            0.0,
            &camera,
        );
        let camera_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("museum camera"),
            contents: bytemuck::bytes_of(&camera_uniform),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let camera_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("museum camera layout"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let camera_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("museum camera bind group"),
            layout: &camera_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buffer.as_entire_binding(),
            }],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("museum shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let material_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("museum material layout"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("museum pipeline layout"),
            bind_group_layouts: &[&camera_layout, &material_layout],
            push_constant_ranges: &[],
        });
        let culled_pipelines = Pipelines::new(
            &device,
            &pipeline_layout,
            &shader,
            format,
            Some(wgpu::Face::Back),
            StencilMode::Primary,
            "museum culled pipeline",
        );
        let unculled_pipelines = Pipelines::new(
            &device,
            &pipeline_layout,
            &shader,
            format,
            None,
            StencilMode::Primary,
            "museum two-sided pipeline",
        );
        let backface_gap_pipelines = Pipelines::new(
            &device,
            &pipeline_layout,
            &shader,
            format,
            Some(wgpu::Face::Front),
            StencilMode::GapFill,
            "museum back-face gap pipeline",
        );
        let material_bind_groups =
            material_bind_groups(&device, &queue, &material_layout, &scene, texture_images);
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
        let depth = DepthTexture::new(&device, width, height);
        Ok(Self {
            canvas,
            surface,
            device,
            queue,
            config,
            culled_pipelines,
            unculled_pipelines,
            backface_gap_pipelines,
            vertex_buffer,
            model_buffer,
            index_buffer,
            transforms,
            camera_aligned,
            draws,
            material_bind_groups,
            material_blending_modes,
            material_cull_back_faces,
            camera_buffer,
            camera_bind_group,
            depth,
            camera,
            bounds: scene.bounds,
            pressed_keys: HashSet::new(),
            drag_button: None,
            last_pointer: Vec2::ZERO,
            last_frame_ms: 0.0,
            animation_duration_ms: scene.animation_duration_ms,
            animation_time_ms: 0.0,
            animation_playing: scene.animation_duration_ms.is_some(),
            // The museum is an inspection environment with a free camera.
            // Many game meshes are open shells authored only for viewpoints
            // reachable in gameplay, so reveal their back faces by default.
            // SceneV1 and the native reference renderer still retain the
            // original Java/JSR-184 culling state.
            show_back_faces: true,
            scene,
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
            self.depth = DepthTexture::new(&self.device, width, height);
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
            let right = forward.cross(Vec3::Y).normalize_or_zero();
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
                movement += Vec3::Y;
            }
            if self.pressed_keys.contains("KeyQ") {
                movement -= Vec3::Y;
            }
            let boost = if self.pressed_keys.contains("ShiftLeft")
                || self.pressed_keys.contains("ShiftRight")
            {
                4.0
            } else {
                1.0
            };
            self.camera.position +=
                movement.normalize_or_zero() * self.camera.radius * 1.5 * boost * delta;
        }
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
                matrix,
                self.show_back_faces,
                &self.scene,
                self.animation_time_ms,
                &self.camera,
            )),
        );
        if self.animation_duration_ms.is_some() || self.camera_aligned.iter().any(|value| *value) {
            let models = self
                .transforms
                .iter()
                .zip(&self.camera_aligned)
                .map(|(transform, aligned)| {
                    GpuModel::new(transform, self.animation_time_ms, &self.camera, *aligned)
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
        if self.scene.skeleton.is_some() || animated_sprite {
            let skeleton_matrices = self.scene.skeleton_matrices_at(self.animation_time_ms);
            let vertices = self
                .scene
                .primitives
                .iter()
                .flat_map(|primitive| {
                    primitive.vertices.iter().map(|vertex| {
                        let vertex = self
                            .scene
                            .deform_vertex(vertex, skeleton_matrices.as_deref());
                        GpuVertex {
                            position: vertex.position,
                            normal: vertex.normal,
                            texcoord: self.scene.primitive_texcoord_at(
                                primitive,
                                vertex.texcoord,
                                self.animation_time_ms,
                            ),
                            color: vertex.color,
                        }
                    })
                })
                .collect::<Vec<_>>();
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
                    view: &view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.008,
                            g: 0.012,
                            b: 0.008,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &self.depth.view,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(0),
                        store: wgpu::StoreOp::Store,
                    }),
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            pass.set_bind_group(0, &self.camera_bind_group, &[]);
            pass.set_vertex_buffer(0, self.vertex_buffer.slice(..));
            pass.set_index_buffer(self.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            // First preserve the recovered material culling exactly and mark
            // every pixel that receives game-visible geometry. The optional
            // inspection pass below is then restricted to untouched pixels.
            pass.set_stencil_reference(1);
            for draw in &self.draws {
                if !self.scene.primitive_visible_at(
                    &self.scene.primitives[draw.model_index],
                    self.animation_time_ms,
                ) {
                    continue;
                }
                let model_size = std::mem::size_of::<GpuModel>() as wgpu::BufferAddress;
                let model_start = draw.model_index as wgpu::BufferAddress * model_size;
                pass.set_vertex_buffer(
                    1,
                    self.model_buffer
                        .slice(model_start..model_start + model_size),
                );
                let blending_mode = self.material_blending_modes[draw.material_index];
                let pipelines = if self.material_cull_back_faces[draw.material_index] {
                    &self.culled_pipelines
                } else {
                    &self.unculled_pipelines
                };
                let pipeline = pipelines.for_mode(blending_mode);
                pass.set_pipeline(pipeline);
                if blending_mode == 2 {
                    pass.set_blend_constant(wgpu::Color {
                        r: 0.5,
                        g: 0.5,
                        b: 0.5,
                        a: 1.0,
                    });
                }
                pass.set_bind_group(1, &self.material_bind_groups[draw.material_index], &[]);
                pass.draw_indexed(draw.indices.clone(), 0, 0..1);
            }
            if self.show_back_faces {
                // Fill only silhouette holes left by the recovered pass. This
                // reveals open-shell undersides without allowing interior back
                // faces to overwrite or visually contaminate correct surfaces.
                pass.set_stencil_reference(0);
                for draw in &self.draws {
                    if !self.material_cull_back_faces[draw.material_index]
                        || !self.scene.primitive_visible_at(
                            &self.scene.primitives[draw.model_index],
                            self.animation_time_ms,
                        )
                    {
                        continue;
                    }
                    let model_size = std::mem::size_of::<GpuModel>() as wgpu::BufferAddress;
                    let model_start = draw.model_index as wgpu::BufferAddress * model_size;
                    pass.set_vertex_buffer(
                        1,
                        self.model_buffer
                            .slice(model_start..model_start + model_size),
                    );
                    let blending_mode = self.material_blending_modes[draw.material_index];
                    pass.set_pipeline(self.backface_gap_pipelines.for_mode(blending_mode));
                    if blending_mode == 2 {
                        pass.set_blend_constant(wgpu::Color {
                            r: 0.5,
                            g: 0.5,
                            b: 0.5,
                            a: 1.0,
                        });
                    }
                    pass.set_bind_group(1, &self.material_bind_groups[draw.material_index], &[]);
                    pass.draw_indexed(draw.indices.clone(), 0, 0..1);
                }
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
    pub fn set_camera_mode(&self, mode: &str) -> Result<(), JsValue> {
        let mut app = self.app.borrow_mut();
        match mode {
            "orbit" => {
                app.camera.mode = CameraMode::Orbit;
                app.camera.target =
                    app.camera.position + app.camera.forward() * app.camera.distance;
                app.camera.update_orbit_position();
                if let Some(document) = web_sys::window().and_then(|window| window.document()) {
                    document.exit_pointer_lock();
                }
            }
            "fly" => {
                app.camera.mode = CameraMode::Fly;
                app.canvas.request_pointer_lock();
            }
            _ => return Err(JsValue::from_str("camera mode must be orbit or fly")),
        }
        Ok(())
    }

    pub fn reset_camera(&self) {
        let mut app = self.app.borrow_mut();
        let bounds = app.bounds;
        app.camera.reset(bounds);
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
        app.last_pointer = Vec2::new(event.client_x() as f32, event.client_y() as f32);
        let _ = app.canvas.set_pointer_capture(event.pointer_id());
    })?;
    let pointer_app = Rc::clone(app);
    add_event(&canvas_target, "pointerup", move |event| {
        let event: PointerEvent = event.unchecked_into();
        pointer_app.borrow_mut().drag_button = None;
        let _ = pointer_app
            .borrow()
            .canvas
            .release_pointer_capture(event.pointer_id());
    })?;
    let pointer_app = Rc::clone(app);
    add_event(&canvas_target, "pointermove", move |event| {
        let event: PointerEvent = event.unchecked_into();
        let mut app = pointer_app.borrow_mut();
        if app.camera.mode == CameraMode::Fly {
            app.camera.yaw -= event.movement_x() as f32 * 0.003;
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
                let forward = (app.camera.target - app.camera.position).normalize_or_zero();
                let right = forward.cross(Vec3::Y).normalize_or_zero();
                let up = right.cross(forward).normalize_or_zero();
                let scale = app.camera.distance * 0.0018;
                app.camera.target += (-right * delta.x + up * delta.y) * scale;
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
        event.prevent_default()
    })?;

    let window = web_sys::window().ok_or_else(|| JsValue::from_str("window is unavailable"))?;
    let window_target: web_sys::EventTarget = window.into();
    let key_app = Rc::clone(app);
    add_event(&window_target, "keydown", move |event| {
        let event: KeyboardEvent = event.unchecked_into();
        let mut app = key_app.borrow_mut();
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
    let callback: Rc<RefCell<Option<Closure<dyn FnMut(f64)>>>> = Rc::new(RefCell::new(None));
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
    scene: stalker_scene::Scene,
    texture_image: JsValue,
}

fn assemble_level_section(
    manifest: &LevelPlacementManifest,
    section_index: usize,
    assets: &HashMap<(String, String), LevelModelAsset>,
    sprite_textures: &HashMap<String, JsValue>,
) -> Result<(stalker_scene::Scene, js_sys::Array), JsValue> {
    let section = manifest
        .sections
        .iter()
        .find(|section| section.index == section_index)
        .ok_or_else(|| JsValue::from_str(&format!("level section {section_index} is absent")))?;
    let mut scene_instances = Vec::new();
    let texture_images = js_sys::Array::new();
    for instance in &section.instances {
        if matches!(instance.object_type, 1 | 2) {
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
        for _ in &asset.scene.materials {
            texture_images.push(&asset.texture_image);
        }
        scene_instances.push(stalker_scene::StaticSceneInstance {
            scene: &asset.scene,
            transform,
            texture_override: (!texture_sha256.is_empty()).then_some(texture_sha256),
            time_ms: 0.0,
        });
    }
    let mut scene = if scene_instances.is_empty() {
        stalker_scene::Scene {
            source_format: "stalker-assembled-level-scene-v2".into(),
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
    Ok((scene, texture_images))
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
    start_scene_viewer(canvas, scene, texture_images).await
}

#[wasm_bindgen]
pub async fn start_m3g_viewer(
    canvas: HtmlCanvasElement,
    data: Vec<u8>,
    texture_images: js_sys::Array,
) -> Result<Viewer, JsValue> {
    let scene =
        stalker_scene::from_m3g(&data).map_err(|error| JsValue::from_str(&error.to_string()))?;
    start_scene_viewer(canvas, scene, texture_images).await
}

#[wasm_bindgen]
pub async fn start_scene_viewer_json(
    canvas: HtmlCanvasElement,
    data: Vec<u8>,
    texture_images: js_sys::Array,
) -> Result<Viewer, JsValue> {
    let scene = serde_json::from_slice(&data)
        .map_err(|error| JsValue::from_str(&format!("invalid SceneV1 JSON: {error}")))?;
    start_scene_viewer(canvas, scene, texture_images).await
}

/// Builds one static room pose from an exact build-bound placement manifest.
/// Animated source assets are evaluated at frame zero; the individual model
/// exhibits remain the authoritative interactive animation views.
#[wasm_bindgen]
pub async fn start_level_scene_viewer_json(
    canvas: HtmlCanvasElement,
    manifest_data: Vec<u8>,
    section_index: usize,
    model_hashes: js_sys::Array,
    texture_hashes: js_sys::Array,
    model_formats: js_sys::Array,
    model_data: js_sys::Array,
    texture_images: js_sys::Array,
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
        assets.insert(
            (model_sha256, texture_sha256),
            LevelModelAsset {
                scene,
                texture_image: texture_images.get(index),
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
    let (scene, expanded_texture_images) =
        assemble_level_section(&manifest, section_index, &assets, &sprite_textures)?;
    start_scene_viewer(canvas, scene, expanded_texture_images).await
}

async fn start_scene_viewer(
    canvas: HtmlCanvasElement,
    scene: stalker_scene::Scene,
    texture_images: js_sys::Array,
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
        App::new(canvas, scene, &texture_images).await?,
    ));
    attach_events(&app)?;
    start_render_loop(Rc::clone(&app))?;
    Ok(Viewer { app })
}
