//! Per-frame level-scene semantics shared by the museum viewer and the native
//! desktop host.
//!
//! Extracted from `stalker-web` so the frame rules cannot drift between
//! frontends: which lights are resident for the selected room, how a placed
//! live primitive re-evaluates its *source* scene at its Java-derived phase
//! offset, when a primitive is visible, what the room clear color is, and the
//! exact draw ordering/blend-constant selection of the single-pass two-sided
//! `Depth32Float` inspection pass.
//!
//! [`LevelSceneRenderer`] additionally bundles the resident GPU state for
//! hosts that decode textures to CPU bytes (the native path). The museum keeps
//! its own state object because its textures arrive as browser `ImageBitmap`s,
//! but it delegates every rule in this module.

use std::ops::Range;

use wgpu::util::DeviceExt;

use stalker_scene::compose::{LevelPartitions, LivePrimitive};
use stalker_scene::{NodeTransform, Scene, SceneLight, ScreenAxes};

use crate::{
    scene_vertices_at, CameraUniform, CameraView, DepthTexture, Draw, GpuModel, GpuVertex,
    Jsr184Layouts, Jsr184Pipelines, MaterialUniform, SceneGeometry,
};

/// The lights the shader should evaluate this frame.
///
/// A level uploads every section's lights once and keeps them resident, so a
/// room switch is a range selection rather than a re-upload. A standalone model
/// has no partitions and uses all of its lights.
pub fn active_lights<'a>(
    scene: &'a Scene,
    level_partitions: Option<&LevelPartitions>,
    active_section: Option<usize>,
) -> &'a [SceneLight] {
    level_partitions
        .zip(active_section)
        .and_then(|(partitions, section)| partitions.section(section))
        .map_or(scene.lights.as_slice(), |partition| {
            &scene.lights[partition.light_range.clone()]
        })
}

/// Re-evaluates the resident vertex stream at `world_time_ms`.
///
/// A placed level primitive is animated by its *source* scene at its own
/// Java-derived phase offset, not by the flattened combined scene, so it
/// overwrites its own range after the base evaluation.
pub fn frame_vertices(
    scene: &Scene,
    live_primitives: &[Option<LivePrimitive>],
    vertex_ranges: &[Range<usize>],
    world_time_ms: f32,
) -> Vec<GpuVertex> {
    let mut vertices = scene_vertices_at(scene, world_time_ms);
    for (primitive_index, live) in live_primitives.iter().enumerate() {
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
        let target_range = vertex_ranges[primitive_index].clone();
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

/// Whether the instance-transform stream depends on the frame (node animation
/// or camera-aligned sprites).
pub fn needs_model_stream_update(scene: &Scene) -> bool {
    scene.animation_duration_ms.is_some()
        || scene
            .primitives
            .iter()
            .any(|primitive| primitive.sprite.is_some())
}

/// Whether the vertex stream depends on the frame (skeletons, animated sprite
/// sheets, or placed live primitives).
pub fn needs_vertex_stream_update(
    scene: &Scene,
    live_primitives: &[Option<LivePrimitive>],
) -> bool {
    let animated_sprite = scene.primitives.iter().any(|primitive| {
        primitive
            .sprite
            .is_some_and(|sprite| sprite.animation_duration_ms().is_some())
    });
    scene.skeleton.is_some() || animated_sprite || live_primitives.iter().any(Option::is_some)
}

/// Whether one resident primitive is drawn this frame: it must lie in the
/// active partition's range and be visible at the frame time -- evaluated
/// against its source scene when it is a placed live primitive.
pub fn primitive_visible_at(
    scene: &Scene,
    live_primitives: &[Option<LivePrimitive>],
    resident_range: Option<&Range<usize>>,
    primitive_index: usize,
    animation_time_ms: f32,
) -> bool {
    if resident_range.is_some_and(|range| !range.contains(&primitive_index)) {
        return false;
    }
    live_primitives
        .get(primitive_index)
        .and_then(Option::as_ref)
        .map_or_else(
            || scene.primitive_visible_at(&scene.primitives[primitive_index], animation_time_ms),
            |live| {
                live.source_scene.primitive_visible_at(
                    &live.source_scene.primitives[live.source_primitive_index],
                    live.source_time_ms(animation_time_ms),
                )
            },
        )
}

/// The room clear color, or the museum's default near-black green when the
/// scene has no active level partition.
pub fn level_background_color(background: Option<u32>) -> wgpu::Color {
    let Some(color) = background else {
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

/// The resident buffers and material state one scene pass draws from.
pub struct ScenePassResources<'a> {
    pub pipelines: &'a Jsr184Pipelines,
    pub camera_bind_group: &'a wgpu::BindGroup,
    pub vertex_buffer: &'a wgpu::Buffer,
    pub model_buffer: &'a wgpu::Buffer,
    pub index_buffer: &'a wgpu::Buffer,
    pub draws: &'a [Draw],
    pub material_bind_groups: &'a [wgpu::BindGroup],
    pub material_blending_modes: &'a [i8],
    pub material_cull_back_faces: &'a [bool],
    pub show_back_faces: bool,
    pub clear_color: wgpu::Color,
    pub label: &'a str,
}

/// Encodes the single-pass two-sided `Depth32Float` inspection pass: draws in
/// primitive order, selecting the shared blend/cull pipeline per material and
/// its blend constant where the mode requires one.
pub fn encode_scene_pass(
    encoder: &mut wgpu::CommandEncoder,
    color_view: &wgpu::TextureView,
    depth: &DepthTexture,
    resources: &ScenePassResources<'_>,
    mut visible: impl FnMut(usize) -> bool,
) {
    let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some(resources.label),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            depth_slice: None,
            view: color_view,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Clear(resources.clear_color),
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(depth.attachment()),
        timestamp_writes: None,
        occlusion_query_set: None,
    });
    pass.set_bind_group(0, resources.camera_bind_group, &[]);
    pass.set_vertex_buffer(0, resources.vertex_buffer.slice(..));
    pass.set_index_buffer(resources.index_buffer.slice(..), wgpu::IndexFormat::Uint32);
    for draw in resources.draws {
        if !visible(draw.model_index) {
            continue;
        }
        let model_size = GpuModel::STRIDE;
        let model_start = draw.model_index as wgpu::BufferAddress * model_size;
        pass.set_vertex_buffer(
            1,
            resources
                .model_buffer
                .slice(model_start..model_start + model_size),
        );
        let blending_mode = resources.material_blending_modes[draw.material_index];
        let cull_back_faces =
            !resources.show_back_faces && resources.material_cull_back_faces[draw.material_index];
        pass.set_pipeline(resources.pipelines.select(cull_back_faces, blending_mode));
        if let Some(constant) = Jsr184Pipelines::blend_constant_for(blending_mode) {
            pass.set_blend_constant(constant);
        }
        pass.set_bind_group(1, &resources.material_bind_groups[draw.material_index], &[]);
        pass.draw_indexed(draw.indices.clone(), 0, 0..1);
    }
}

/// CPU-decoded RGBA8 pixels ready for [`material_bind_groups_from_images`].
///
/// Values are the texture's own (sRGB-encoded) bytes; like the browser path,
/// no color-space conversion happens on upload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    width: u32,
    height: u32,
    pixels: Vec<u8>,
}

impl RgbaImage {
    /// Rejects dimension/byte-length mismatches instead of panicking later in
    /// the upload.
    pub fn new(width: u32, height: u32, pixels: Vec<u8>) -> Result<Self, FrameError> {
        let expected = (width as usize)
            .checked_mul(height as usize)
            .and_then(|texels| texels.checked_mul(4));
        if width == 0 || height == 0 || expected != Some(pixels.len()) {
            return Err(FrameError(format!(
                "RGBA image dimensions {width}x{height} disagree with {} bytes",
                pixels.len()
            )));
        }
        Ok(Self {
            width,
            height,
            pixels,
        })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }
}

/// Builds one bind group per recovered material from CPU-decoded pixels.
///
/// The texture, sampler, uniform, and bind group construction is identical to
/// the museum's `ImageBitmap` path; only the source of the pixels differs. A
/// `None` image becomes the shared opaque-white pixel, so an untextured
/// material renders its own diffuse color.
pub fn material_bind_groups_from_images(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layouts: &Jsr184Layouts,
    scene: &Scene,
    images: &[Option<&RgbaImage>],
    label: &str,
) -> Result<Vec<wgpu::BindGroup>, FrameError> {
    if images.len() != scene.materials.len() {
        return Err(FrameError(format!(
            "scene has {} materials but {} texture slots",
            scene.materials.len(),
            images.len()
        )));
    }
    Ok(scene
        .materials
        .iter()
        .zip(images)
        .map(|(material, image)| {
            let sampler = crate::material_sampler(
                device,
                material.linear_filtering,
                &format!("{label} material sampler"),
            );
            let (width, height) = image.map_or((1, 1), |image| (image.width, image.height));
            let texture = crate::material_texture(
                device,
                width,
                height,
                &format!("{label} material texture"),
            );
            if let Some(image) = image {
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d::ZERO,
                        aspect: wgpu::TextureAspect::All,
                    },
                    &image.pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(image.width * 4),
                        rows_per_image: Some(image.height),
                    },
                    wgpu::Extent3d {
                        width,
                        height,
                        depth_or_array_layers: 1,
                    },
                );
            } else {
                crate::write_white_pixel(queue, &texture);
            }
            let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
            let buffer = crate::material_uniform_buffer(
                device,
                &MaterialUniform::new(material, scene.two_sided_lighting),
                &format!("{label} material uniform"),
            );
            layouts.material_bind_group(
                device,
                &view,
                &sampler,
                &buffer,
                &format!("{label} material bind group"),
            )
        })
        .collect())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameError(String);

impl std::fmt::Display for FrameError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for FrameError {}

/// The camera facts, viewer preferences, and clock one frame needs.
#[derive(Clone, Copy)]
pub struct SceneFrameParams {
    pub view: CameraView,
    pub screen_axes: ScreenAxes,
    pub show_back_faces: bool,
    pub active_section: Option<usize>,
    pub animation_time_ms: f32,
}

/// Resident GPU state for a level (or standalone) scene whose textures arrive
/// as CPU bytes: the native desktop path.
///
/// All frame semantics delegate to the free functions above -- the same ones
/// the museum viewer calls -- so this struct is buffer bookkeeping, not a
/// second renderer. Call [`LevelSceneRenderer::prepare`] before the first
/// [`LevelSceneRenderer::encode`] each frame.
pub struct LevelSceneRenderer {
    scene: Scene,
    live_primitives: Vec<Option<LivePrimitive>>,
    partitions: Option<LevelPartitions>,
    transforms: Vec<NodeTransform>,
    camera_aligned: Vec<bool>,
    vertex_ranges: Vec<Range<usize>>,
    draws: Vec<Draw>,
    pipelines: Jsr184Pipelines,
    vertex_buffer: wgpu::Buffer,
    model_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    material_bind_groups: Vec<wgpu::BindGroup>,
    material_blending_modes: Vec<i8>,
    material_cull_back_faces: Vec<bool>,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
}

impl LevelSceneRenderer {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_format: wgpu::TextureFormat,
        scene: Scene,
        mut live_primitives: Vec<Option<LivePrimitive>>,
        partitions: Option<LevelPartitions>,
        images: &[Option<&RgbaImage>],
        label: &str,
    ) -> Result<Self, FrameError> {
        if live_primitives.is_empty() {
            live_primitives.resize(scene.primitives.len(), None);
        } else if live_primitives.len() != scene.primitives.len() {
            return Err(FrameError(
                "live primitive map does not match the assembled scene".into(),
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
        let SceneGeometry {
            vertices,
            indices,
            draws,
            vertex_ranges,
        } = SceneGeometry::new(&scene);
        let vertex_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label} vertices")),
            contents: bytemuck::cast_slice(&vertices),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let models = transforms
            .iter()
            .map(|transform| GpuModel::new(transform, 0.0, None))
            .collect::<Vec<_>>();
        let model_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label} model transforms")),
            contents: bytemuck::cast_slice(&models),
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        });
        let index_buffer = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some(&format!("{label} indices")),
            contents: bytemuck::cast_slice(&indices),
            usage: wgpu::BufferUsages::INDEX,
        });
        let pipelines = Jsr184Pipelines::new(device, target_format, label);
        let camera_buffer = crate::camera_uniform_buffer(
            device,
            &CameraUniform::new(
                &CameraView {
                    view_projection: glam::Mat4::IDENTITY,
                    eye_position: glam::Vec3::ZERO,
                    up: glam::Vec3::Y,
                },
                true,
                &[],
                0.0,
            ),
            &format!("{label} camera"),
        );
        let camera_bind_group = pipelines.layouts.camera_bind_group(
            device,
            &camera_buffer,
            &format!("{label} camera bind group"),
        );
        let material_bind_groups = material_bind_groups_from_images(
            device,
            queue,
            &pipelines.layouts,
            &scene,
            images,
            label,
        )?;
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
        Ok(Self {
            scene,
            live_primitives,
            partitions,
            transforms,
            camera_aligned,
            vertex_ranges,
            draws,
            pipelines,
            vertex_buffer,
            model_buffer,
            index_buffer,
            material_bind_groups,
            material_blending_modes,
            material_cull_back_faces,
            camera_buffer,
            camera_bind_group,
        })
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    pub fn partitions(&self) -> Option<&LevelPartitions> {
        self.partitions.as_ref()
    }

    /// Uploads the frame's camera uniform and re-evaluates the model and
    /// vertex streams when the scene needs it.
    pub fn prepare(&self, queue: &wgpu::Queue, frame: &SceneFrameParams) {
        queue.write_buffer(
            &self.camera_buffer,
            0,
            bytemuck::bytes_of(&CameraUniform::new(
                &frame.view,
                frame.show_back_faces,
                active_lights(&self.scene, self.partitions.as_ref(), frame.active_section),
                frame.animation_time_ms,
            )),
        );
        if needs_model_stream_update(&self.scene) {
            let models = self
                .transforms
                .iter()
                .zip(&self.camera_aligned)
                .map(|(transform, aligned)| {
                    GpuModel::new(
                        transform,
                        frame.animation_time_ms,
                        aligned.then_some(frame.screen_axes),
                    )
                })
                .collect::<Vec<_>>();
            queue.write_buffer(&self.model_buffer, 0, bytemuck::cast_slice(&models));
        }
        if needs_vertex_stream_update(&self.scene, &self.live_primitives) {
            let vertices = frame_vertices(
                &self.scene,
                &self.live_primitives,
                &self.vertex_ranges,
                frame.animation_time_ms,
            );
            queue.write_buffer(&self.vertex_buffer, 0, bytemuck::cast_slice(&vertices));
        }
    }

    /// Encodes the shared scene pass for the frame's active section.
    pub fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color_view: &wgpu::TextureView,
        depth: &DepthTexture,
        frame: &SceneFrameParams,
    ) {
        let partition = frame
            .active_section
            .zip(self.partitions.as_ref())
            .and_then(|(section, partitions)| partitions.section(section));
        let resident_range = partition.map(|partition| partition.primitive_range.clone());
        encode_scene_pass(
            encoder,
            color_view,
            depth,
            &ScenePassResources {
                pipelines: &self.pipelines,
                camera_bind_group: &self.camera_bind_group,
                vertex_buffer: &self.vertex_buffer,
                model_buffer: &self.model_buffer,
                index_buffer: &self.index_buffer,
                draws: &self.draws,
                material_bind_groups: &self.material_bind_groups,
                material_blending_modes: &self.material_blending_modes,
                material_cull_back_faces: &self.material_cull_back_faces,
                show_back_faces: frame.show_back_faces,
                clear_color: level_background_color(
                    partition.map(|partition| partition.background_color),
                ),
                label: "shared scene pass",
            },
            |primitive_index| {
                primitive_visible_at(
                    &self.scene,
                    &self.live_primitives,
                    resident_range.as_ref(),
                    primitive_index,
                    frame.animation_time_ms,
                )
            },
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_scene::compose::LevelSectionPartition;
    use stalker_scene::{Bounds, Material, Primitive, UpAxis, Vertex};

    fn scene_with(primitives: Vec<Primitive>, lights: Vec<SceneLight>) -> Scene {
        Scene {
            source_format: "test".into(),
            up_axis: UpAxis::Y,
            primitives,
            materials: vec![Material {
                name: "m".into(),
                texture: None,
                diffuse_color: [1.0; 4],
                ambient_color: [1.0; 3],
                emissive_color: [0.0; 3],
                unlit: false,
                linear_filtering: false,
                alpha_threshold: 0.0,
                blending_mode: 0,
                render_flag: 0,
                cull_back_faces: None,
                two_sided_lighting: None,
                use_texture_alpha: true,
            }],
            lights,
            cull_back_faces: true,
            two_sided_lighting: false,
            animation_duration_ms: None,
            skeleton: None,
            bounds: Bounds {
                minimum: [0.0; 3],
                maximum: [0.0; 3],
                center: [0.0; 3],
                radius: 1.0,
            },
        }
    }

    fn primitive() -> Primitive {
        Primitive {
            source_user_id: None,
            material_index: 0,
            vertices: vec![Vertex {
                position: [0.0; 3],
                normal: [0.0, 1.0, 0.0],
                texcoord: [0.0; 2],
                color: [1.0; 4],
                bone_index: None,
            }],
            indices: vec![0],
            transform: NodeTransform::default(),
            pattern_index: None,
            sprite: None,
        }
    }

    fn light() -> SceneLight {
        SceneLight {
            user_id: 0,
            mode: 128,
            transform: NodeTransform::default(),
            color: [1.0; 3],
            intensity: 1.0,
            attenuation: [1.0, 0.0, 0.0],
            spot_angle_degrees: 45.0,
            spot_exponent: 0.0,
            color_animation: None,
            intensity_animation: None,
        }
    }

    fn partitions() -> LevelPartitions {
        LevelPartitions {
            sections: vec![
                LevelSectionPartition {
                    index: 0,
                    primitive_range: 0..1,
                    light_range: 0..1,
                    bounds: Bounds {
                        minimum: [0.0; 3],
                        maximum: [0.0; 3],
                        center: [0.0; 3],
                        radius: 1.0,
                    },
                    background_color: 0x0010_2030,
                },
                LevelSectionPartition {
                    index: 1,
                    primitive_range: 1..2,
                    light_range: 1..2,
                    bounds: Bounds {
                        minimum: [0.0; 3],
                        maximum: [0.0; 3],
                        center: [0.0; 3],
                        radius: 1.0,
                    },
                    background_color: 0x00ff_0000,
                },
            ],
        }
    }

    /// A room switch selects resident light and primitive ranges; it never
    /// falls back to the whole scene while a partition matches.
    #[test]
    fn room_selection_is_a_range_selection() {
        let scene = scene_with(vec![primitive(), primitive()], vec![light(), light()]);
        let partitions = partitions();
        assert_eq!(active_lights(&scene, Some(&partitions), Some(1)).len(), 1);
        assert_eq!(active_lights(&scene, Some(&partitions), None).len(), 2);
        assert_eq!(active_lights(&scene, None, Some(1)).len(), 2);
        let range = partitions.section(1).map(|p| p.primitive_range.clone());
        assert!(!primitive_visible_at(
            &scene,
            &[None, None],
            range.as_ref(),
            0,
            0.0
        ));
        assert!(primitive_visible_at(
            &scene,
            &[None, None],
            range.as_ref(),
            1,
            0.0
        ));
    }

    /// The clear color is the active room's recovered background, and the
    /// museum's default dark green only when no partition is active.
    #[test]
    fn background_color_follows_the_active_partition() {
        let partitions = partitions();
        let active = level_background_color(
            partitions
                .section(1)
                .map(|partition| partition.background_color),
        );
        assert_eq!(active.r, 1.0);
        assert_eq!(active.g, 0.0);
        let fallback = level_background_color(None);
        assert!((fallback.r - 0.008).abs() < 1e-9);
        assert!((fallback.g - 0.012).abs() < 1e-9);
    }

    /// Static scenes never rewrite their streams; skeletons, sprites, and
    /// placed live primitives do.
    #[test]
    fn stream_updates_are_demand_driven() {
        let static_scene = scene_with(vec![primitive()], Vec::new());
        assert!(!needs_model_stream_update(&static_scene));
        assert!(!needs_vertex_stream_update(&static_scene, &[None]));
        let mut animated = scene_with(vec![primitive()], Vec::new());
        animated.animation_duration_ms = Some(100.0);
        assert!(needs_model_stream_update(&animated));
        let live = LivePrimitive {
            source_scene: std::rc::Rc::new(static_scene),
            source_primitive_index: 0,
            placement: NodeTransform::default(),
            phase_offset_ms: 0.0,
        };
        let host_scene = scene_with(vec![primitive()], Vec::new());
        assert!(needs_vertex_stream_update(&host_scene, &[Some(live)]));
    }

    /// An image whose byte length disagrees with its dimensions is rejected
    /// instead of panicking in the upload.
    #[test]
    fn malformed_rgba_images_are_rejected() {
        assert!(RgbaImage::new(2, 2, vec![0; 16]).is_ok());
        assert!(RgbaImage::new(2, 2, vec![0; 15]).is_err());
        assert!(RgbaImage::new(0, 2, Vec::new()).is_err());
    }
}
