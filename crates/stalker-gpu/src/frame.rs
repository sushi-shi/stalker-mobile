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
use stalker_scene::{Bounds, NodeTransform, Scene, SceneLight, ScreenAxes};

use crate::{
    scene_vertices_at, CameraUniform, CameraView, DepthTexture, Draw, GpuModel, GpuVertex,
    Jsr184Layouts, Jsr184Pipelines, MaterialUniform, SceneGeometry,
};

/// What one frame draws from a resident level.
///
/// `Section` is the historical museum view: the active room's primitives and
/// lights only, cleared to that room's recovered background color. `Level`
/// draws every resident room at once in the original shared level coordinate
/// space -- the arrangement the reference level editor shows -- with each
/// primitive lit by its *owning* room's lights. Both scopes clear to the
/// recovered background color; the active section stays meaningful in both for
/// camera framing, labels, and thumbnails.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderScope {
    Section,
    Level,
}

impl RenderScope {
    /// Whether recovered sky meshes draw at all. Both scopes say yes: the sky
    /// is recovered content and the game always shows it.
    ///
    /// Level scope used to answer `false` here, because sky meshes are
    /// room-enclosing boxes and drawing every room's box at once occludes
    /// every neighbour. That was the right answer while whole-level scope was
    /// an opt-in arrangement view and the wrong one the moment it became the
    /// default view of a level, which is how the museum came to show a black
    /// void where the game shows sky.
    ///
    /// The occlusion is instead resolved by residency rather than by blanket
    /// suppression: level scope draws exactly the sky of the room the camera
    /// is inside ([`sky_section_slot`]), which is the one sky the game itself
    /// has resident, and no sky at all from outside every room -- a vantage
    /// the game never had. `set_sky_visible(false)` remains the explicit
    /// override for outside-in inspection.
    pub fn default_sky_visible(self) -> bool {
        true
    }

    /// The bounds a camera frames on reset: the active room in section scope,
    /// the whole resident scene in level scope -- the reference level editor's
    /// all-rooms arrangement.
    pub fn framing_bounds(self, section_bounds: Bounds, level_bounds: Bounds) -> Bounds {
        match self {
            Self::Section => section_bounds,
            Self::Level => level_bounds,
        }
    }

    /// Level scope widens only the far clip plane to the whole resident scene
    /// so distant rooms stay visible during cross-room flight; feed this to
    /// `Camera::scoped_matrix`.
    pub fn far_clip_radius(self, level_radius: f32) -> Option<f32> {
        (self != Self::Section).then_some(level_radius)
    }
}

/// The scope-dependent visibility facts of one frame, shared by the museum
/// viewer and the native host so the two cannot drift on what a level frame
/// draws.
#[derive(Clone, Copy)]
pub struct FrameScope<'a> {
    pub scope: RenderScope,
    pub sky_visible: bool,
    /// The active partition's primitive range, when the scene is a level.
    pub active_range: Option<&'a Range<usize>>,
    /// The selected build's primitive range, when several builds of one level
    /// are resident. Whole-level scope draws this instead of everything:
    /// every build sits in the same recovered world coordinates, so drawing
    /// them all would stack the level on top of itself. `None` for a
    /// single-build level, where it would be the whole scene anyway, and for
    /// standalone scenes.
    pub resident_build_range: Option<&'a Range<usize>>,
    /// Partition slot owning each primitive, aligned with
    /// [`LevelPartitions::sections`]; empty for standalone scenes.
    pub partition_slots: &'a [Option<usize>],
    /// The one partition slot whose sky is resident this frame -- normally
    /// [`sky_section_slot`] of the frame's eye. `None` draws no sky at all.
    /// Ignored in section scope, which has a single resident room already.
    pub sky_section: Option<usize>,
}

impl<'a> FrameScope<'a> {
    /// The partition filter this frame applies: section scope keeps the
    /// historical active-room filter, level scope draws every resident section
    /// **of the selected build**.
    ///
    /// The build restriction is not cosmetic. Two resident builds of a level
    /// occupy the same coordinates, so an unrestricted level frame draws the
    /// whole level twice into the same depth buffer.
    pub fn resident_range(&self) -> Option<&'a Range<usize>> {
        match self.scope {
            RenderScope::Section => self.active_range,
            RenderScope::Level => self.resident_build_range,
        }
    }

    /// Whether the sky primitive at `primitive_index` is resident this frame.
    ///
    /// Section scope has exactly one resident room, so its sky is simply the
    /// sky. Level scope holds every room at once, so it keeps the sky of the
    /// room owning [`FrameScope::sky_section`] and drops the rest -- one
    /// resident sky, as the game has.
    fn sky_resident(&self, primitive_index: usize) -> bool {
        if !self.sky_visible {
            return false;
        }
        match self.scope {
            RenderScope::Section => true,
            RenderScope::Level => {
                let Some(sky_section) = self.sky_section else {
                    return false;
                };
                self.partition_slots
                    .get(primitive_index)
                    .copied()
                    .flatten()
                    .is_some_and(|slot| slot == sky_section)
            }
        }
    }
}

/// The partition slot whose recovered sky is resident for an eye at `eye`:
/// the room whose recovered bounds contain it.
///
/// The game only ever has one sublevel loaded, so it only ever has one sky.
/// The museum's whole-level scope holds every room at once, and the recovered
/// stand-in for "the loaded sublevel" is the room the camera is standing in.
/// Rooms whose axis-aligned bounds overlap are resolved by taking the
/// tightest one containing the eye, so a large room enclosing a small one
/// yields the small one; ties fall to the lowest slot so a frame is never
/// order-dependent.
///
/// `None` when the eye is outside every room. That is a vantage the game never
/// had -- the museum's free camera reaches it, the fixed cameras could not --
/// and drawing a room-enclosing box from outside would hide the very
/// arrangement the visitor flew out to see.
///
/// Only the selected build's rooms are considered. Every resident build of a
/// level repeats the same rooms at the same coordinates, so searching all of
/// them would answer with a room the frame is not drawing.
pub fn sky_section_slot(
    partitions: &LevelPartitions,
    build_slot: usize,
    eye: glam::Vec3,
) -> Option<usize> {
    let offset = partitions
        .build(build_slot)
        .map_or(0, |build| build.section_slots.start);
    partitions
        .build_sections(build_slot)
        .iter()
        .enumerate()
        .map(|(slot, section)| (slot + offset, section))
        .filter(|(_, section)| bounds_contain(&section.bounds, eye))
        .min_by(|(left_slot, left), (right_slot, right)| {
            bounds_volume(&left.bounds)
                .total_cmp(&bounds_volume(&right.bounds))
                .then(left_slot.cmp(right_slot))
        })
        .map(|(slot, _)| slot)
}

fn bounds_contain(bounds: &Bounds, point: glam::Vec3) -> bool {
    (0..3).all(|axis| point[axis] >= bounds.minimum[axis] && point[axis] <= bounds.maximum[axis])
}

fn bounds_volume(bounds: &Bounds) -> f32 {
    (0..3)
        .map(|axis| (bounds.maximum[axis] - bounds.minimum[axis]).max(0.0))
        .product()
}

/// [`primitive_visible_at`] plus the scope rules: level scope ignores the
/// active partition, and hidden sky meshes are filtered in either scope.
pub fn scoped_primitive_visible_at(
    scene: &Scene,
    live_primitives: &[Option<LivePrimitive>],
    frame_scope: &FrameScope<'_>,
    primitive_is_sky: &[bool],
    primitive_index: usize,
    animation_time_ms: f32,
) -> bool {
    if primitive_is_sky
        .get(primitive_index)
        .copied()
        .unwrap_or(false)
        && !frame_scope.sky_resident(primitive_index)
    {
        return false;
    }
    primitive_visible_at(
        scene,
        live_primitives,
        frame_scope.resident_range(),
        primitive_index,
        animation_time_ms,
    )
}

/// The frame's clear color: the active room's recovered background, in either
/// scope.
///
/// This is not a clear in the recovered runtime at all.
/// `World.configureSublevelEnvironment` installs a `Background` with
/// `setColorClearEnable(false)` and keeps the section header's
/// `SECTION_BACKGROUND_COLOR` in `World.backgroundColor`; `fillWorldBackground`
/// then paints the whole viewport with it through LCDUI
/// (`graphics.setColor(backgroundColor); graphics.fillRect(...)`) before the
/// 3D pass runs. A flat viewport fill of the recovered color is exactly what a
/// clear to that color does here.
///
/// Level scope used to answer black unconditionally, which is why the museum's
/// default view of `l0` was a black void where the game is sky blue
/// (`0x4A749F`). Whole-level scope has one recovered color to paint and cannot
/// be caught between two: every level in the recovered corpus gives all of its
/// sections the same background color, pinned by
/// `stalker-present/tests/level_background.rs`.
pub fn scoped_background_color(_scope: RenderScope, background: Option<u32>) -> wgpu::Color {
    level_background_color(background)
}

/// One camera uniform per resident level section, sharing the frame's camera
/// pose but holding only that section's `light_range` slice. Level scope binds
/// these per draw so every room is lit by its own lights -- never by the
/// active room's, and never by a global merge that could exceed the shader's
/// light array. Empty for standalone (non-level) scenes.
pub struct SectionLightCameras {
    light_ranges: Vec<Range<usize>>,
    buffers: Vec<wgpu::Buffer>,
    bind_groups: Vec<wgpu::BindGroup>,
}

impl SectionLightCameras {
    pub fn new(
        device: &wgpu::Device,
        layouts: &Jsr184Layouts,
        scene: &Scene,
        partitions: Option<&LevelPartitions>,
        label: &str,
    ) -> Self {
        let light_ranges = partitions
            .map(|partitions| {
                partitions
                    .sections
                    .iter()
                    .map(|partition| partition.light_range.clone())
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default();
        // The pose fields are placeholders; `refresh` rewrites every buffer
        // each level-scope frame before it is bound.
        let neutral_view = CameraView {
            view_projection: glam::Mat4::IDENTITY,
            eye_position: glam::Vec3::ZERO,
            up: glam::Vec3::Y,
        };
        let buffers = light_ranges
            .iter()
            .map(|range| {
                crate::camera_uniform_buffer(
                    device,
                    &CameraUniform::new(&neutral_view, true, &scene.lights[range.clone()], 0.0),
                    &format!("{label} section camera"),
                )
            })
            .collect::<Vec<_>>();
        let bind_groups = buffers
            .iter()
            .map(|buffer| {
                layouts.camera_bind_group(
                    device,
                    buffer,
                    &format!("{label} section camera bind group"),
                )
            })
            .collect();
        Self {
            light_ranges,
            buffers,
            bind_groups,
        }
    }

    /// Rewrites every section's uniform with the frame's shared pose and that
    /// section's own light slice, so a draw is lit by the room that placed it
    /// rather than by the active room. Call once per level-scope frame.
    pub fn refresh(
        &self,
        queue: &wgpu::Queue,
        lights: &[SceneLight],
        view: &CameraView,
        show_back_faces: bool,
        animation_time_ms: f32,
    ) {
        for (range, buffer) in self.light_ranges.iter().zip(&self.buffers) {
            queue.write_buffer(
                buffer,
                0,
                bytemuck::bytes_of(&CameraUniform::new(
                    view,
                    show_back_faces,
                    &lights[range.clone()],
                    animation_time_ms,
                )),
            );
        }
    }

    pub fn bind_group(&self, slot: usize) -> &wgpu::BindGroup {
        &self.bind_groups[slot]
    }

    pub fn is_empty(&self) -> bool {
        self.bind_groups.is_empty()
    }

    /// How many per-section camera uniforms are resident -- one per level
    /// section. Memory accounting uses this; rendering never does.
    pub fn len(&self) -> usize {
        self.bind_groups.len()
    }
}

/// The lights the shader should evaluate this frame.
///
/// A level uploads every section's lights once and keeps them resident, so a
/// room switch is a range selection rather than a re-upload. A standalone model
/// has no partitions and uses all of its lights.
///
/// `build_slot` names which resident build's rooms to look in; it is `0` for
/// every host that loads one build at a time.
pub fn active_lights<'a>(
    scene: &'a Scene,
    level_partitions: Option<&LevelPartitions>,
    build_slot: usize,
    active_section: Option<usize>,
) -> &'a [SceneLight] {
    level_partitions
        .zip(active_section)
        .and_then(|(partitions, section)| partitions.section_in_build(build_slot, section))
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

/// The order one frame encodes its draws in: everything that stamps depth
/// first, in recovered file order, then the order-dependent blends back to
/// front.
///
/// JSR-184 sorts nothing for the application. The retained
/// `Graphics3D.render(World)` call the game makes exposes exactly one ordering
/// control, `Appearance.layer`, and every appearance the corpus ships is
/// layer 0 -- so the content encodes no ordering at all, and
/// `ForestDecors.m3g` interleaves a tree curtain (primitive 1) ahead of two
/// opaque ground meshes (primitives 2 and 3). Nothing here has to repair that:
/// every draw in the head writes depth, so its position in the head cannot
/// change a pixel.
///
/// The split is [`stalker_scene::DrawClass`], and only the genuinely
/// order-dependent modes reach the sorted tail. Sorting is the weaker
/// mechanism and is used only where a depth buffer cannot help, because the
/// sort key is one world-space centroid distance **per draw**. That is per
/// primitive, not per triangle, and a draw is a whole mesh: an `l0s0` foliage
/// curtain spans 56 to 181 units from a camera standing behind it, and sorting
/// it as a single surface at its 108-unit mean is what once painted its far
/// trees over its near ones. Two interpenetrating *blends* still cannot both be
/// right, which is the standard limit of sorted transparency -- but an
/// `ALPHA` cutout is no longer subject to it, because it is resolved per pixel
/// in the depth buffer instead.
pub struct TransparencyOrder {
    /// Draw indices that stamp depth -- replace and cutout alike -- in
    /// recovered file order. These never move.
    opaque: Vec<u32>,
    /// Draw indices that composite without occluding, re-sorted every frame.
    blended: Vec<u32>,
    /// Per draw: the model index it instances, and that primitive's local
    /// centroid. Only the blended entries are ever read; the vector is kept
    /// dense so a draw index can address it directly.
    sort_keys: Vec<(usize, glam::Vec3)>,
}

impl TransparencyOrder {
    /// Splits a resident scene's draws into the depth-writing head and the
    /// sorted tail and records the centroid each sorted draw orders by.
    pub fn new(scene: &Scene, draws: &[Draw], material_blending_modes: &[i8]) -> Self {
        let mut opaque = Vec::new();
        let mut blended = Vec::new();
        let mut sort_keys = Vec::with_capacity(draws.len());
        for (index, draw) in draws.iter().enumerate() {
            let index = index as u32;
            if crate::pipeline::is_blended(material_blending_modes[draw.material_index]) {
                blended.push(index);
            } else {
                opaque.push(index);
            }
            sort_keys.push((
                draw.model_index,
                primitive_centroid(&scene.primitives[draw.model_index]),
            ));
        }
        Self {
            opaque,
            blended,
            sort_keys,
        }
    }

    /// This frame's draw order for the camera at `eye`.
    ///
    /// Node transforms are evaluated at `animation_time_ms`, so an animated
    /// primitive sorts by where it actually is this frame. A camera-aligned
    /// sprite sorts by its node origin, which is the one point of it the
    /// screen-plane basis does not move.
    pub fn frame_order(
        &self,
        transforms: &[NodeTransform],
        camera_aligned: &[bool],
        eye: glam::Vec3,
        animation_time_ms: f32,
    ) -> Vec<u32> {
        let mut order = self.opaque.clone();
        if self.blended.is_empty() {
            return order;
        }
        let distance = |draw: u32| {
            let (model, centroid) = self.sort_keys[draw as usize];
            let matrix = transforms[model].matrix_at(animation_time_ms);
            let origin = if camera_aligned[model] {
                matrix.transform_point3(glam::Vec3::ZERO)
            } else {
                matrix.transform_point3(centroid)
            };
            (origin - eye).length_squared()
        };
        let mut sorted = self
            .blended
            .iter()
            .map(|draw| (distance(*draw), *draw))
            .collect::<Vec<_>>();
        // Farthest first. `total_cmp` keeps a NaN centroid from making the sort
        // order depend on comparison order, and the draw index breaks ties so
        // two coincident surfaces keep recovered file order.
        sorted.sort_by(|left, right| {
            right
                .0
                .total_cmp(&left.0)
                .then_with(|| left.1.cmp(&right.1))
        });
        order.extend(sorted.into_iter().map(|(_, draw)| draw));
        order
    }
}

/// The mean of a primitive's recovered vertex positions, in its own local
/// space.
///
/// Skinned and sprite-sheet primitives move their vertices per frame; the
/// resident centroid is deliberately the bind-pose one, because re-averaging
/// every vertex of every blended primitive each frame would cost far more than
/// the ordering is worth and a sort key only has to be approximately right.
fn primitive_centroid(primitive: &stalker_scene::Primitive) -> glam::Vec3 {
    if primitive.vertices.is_empty() {
        return glam::Vec3::ZERO;
    }
    let sum = primitive
        .vertices
        .iter()
        .fold(glam::Vec3::ZERO, |sum, vertex| {
            sum + glam::Vec3::from(vertex.position)
        });
    sum / primitive.vertices.len() as f32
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
    /// Per-draw camera selection for level scope: each primitive's owning
    /// partition slot ([`LevelPartitions::primitive_slots`]) plus the
    /// per-section light cameras. `None` keeps the single shared
    /// `camera_bind_group` for the whole pass -- section scope's command
    /// stream stays byte-identical to the pre-scope museum.
    pub section_cameras: Option<(&'a [Option<usize>], &'a SectionLightCameras)>,
    /// The order `draws` is encoded in, from
    /// [`TransparencyOrder::frame_order`]: opaque first, blended back to front.
    /// A scene with no blended material gets recovered file order back, so its
    /// command stream is unchanged.
    pub draw_order: &'a [u32],
    pub label: &'a str,
}

/// Encodes the single-pass two-sided `Depth32Float` inspection pass: draws in
/// [`TransparencyOrder`] order, selecting the shared blend/cull pipeline per
/// material and its blend constant where the mode requires one.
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
    // Which camera uniform (and therefore which room's lights) is bound.
    // `None` is the shared active-section uniform bound above; without
    // `section_cameras` the pass never rebinds group 0.
    let mut bound_camera_slot: Option<usize> = None;
    // Indexed rather than looked up: `draw_order` is built from this same
    // `draws` slice, so an out-of-range entry is a wiring error that should
    // stop the frame instead of silently dropping geometry.
    for draw in resources
        .draw_order
        .iter()
        .map(|index| &resources.draws[*index as usize])
    {
        if !visible(draw.model_index) {
            continue;
        }
        if let Some((slots, cameras)) = resources.section_cameras {
            let slot = slots[draw.model_index];
            if slot != bound_camera_slot {
                let bind_group = slot
                    .map(|slot| cameras.bind_group(slot))
                    .unwrap_or(resources.camera_bind_group);
                pass.set_bind_group(0, bind_group, &[]);
                bound_camera_slot = slot;
            }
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

/// One bind group per recovered material, plus what the shared texture uploads
/// behind them actually cost.
///
/// The bind groups stay per material because a material's colours, blending
/// and culling are its own; only the *texture* behind them is shared.
pub struct MaterialBindGroups {
    pub groups: Vec<wgpu::BindGroup>,
    /// Bytes of the distinct textures actually uploaded.
    pub texture_bytes: u64,
    /// How many distinct textures those material slots resolved to.
    pub distinct_textures: usize,
}

/// Builds one bind group per recovered material from CPU-decoded pixels.
///
/// The texture, sampler, uniform, and bind group construction is identical to
/// the museum's `ImageBitmap` path; only the source of the pixels differs. A
/// `None` image becomes the shared opaque-white pixel, so an untextured
/// material renders its own diffuse color.
///
/// Slots holding the same decoded image share one upload
/// ([`crate::distinct_texture_groups`]); samplers likewise come in only the two
/// recovered filtering variants, so they are shared as well.
pub fn material_bind_groups_from_images(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layouts: &Jsr184Layouts,
    scene: &Scene,
    images: &[Option<&RgbaImage>],
    label: &str,
) -> Result<MaterialBindGroups, FrameError> {
    if images.len() != scene.materials.len() {
        return Err(FrameError(format!(
            "scene has {} materials but {} texture slots",
            scene.materials.len(),
            images.len()
        )));
    }
    let (slots, representatives) = crate::distinct_texture_groups(images, |left, right| {
        match (left, right) {
            (None, None) => true,
            // Handle identity: `Rc<RgbaImage>` clones of one decode share an
            // address, two separate decodes never do.
            (Some(left), Some(right)) => std::ptr::eq(*left, *right),
            _ => false,
        }
    });
    let mut texture_bytes = 0u64;
    let views = representatives
        .iter()
        .map(|&representative| {
            let image = images[representative];
            let (width, height) = image.map_or((1, 1), |image| (image.width, image.height));
            texture_bytes += u64::from(width) * u64::from(height) * 4;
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
            texture.create_view(&wgpu::TextureViewDescriptor::default())
        })
        .collect::<Vec<_>>();
    let samplers = [false, true].map(|linear| {
        crate::material_sampler(device, linear, &format!("{label} material sampler"))
    });
    let groups = scene
        .materials
        .iter()
        .zip(&slots)
        .map(|(material, &slot)| {
            let buffer = crate::material_uniform_buffer(
                device,
                &MaterialUniform::new(material, scene.two_sided_lighting),
                &format!("{label} material uniform"),
            );
            layouts.material_bind_group(
                device,
                &views[slot],
                &samplers[usize::from(material.linear_filtering)],
                &buffer,
                &format!("{label} material bind group"),
            )
        })
        .collect();
    Ok(MaterialBindGroups {
        groups,
        texture_bytes,
        distinct_textures: views.len(),
    })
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
    transparency: TransparencyOrder,
    pipelines: Jsr184Pipelines,
    vertex_buffer: wgpu::Buffer,
    model_buffer: wgpu::Buffer,
    index_buffer: wgpu::Buffer,
    material_bind_groups: Vec<wgpu::BindGroup>,
    material_blending_modes: Vec<i8>,
    material_cull_back_faces: Vec<bool>,
    camera_buffer: wgpu::Buffer,
    camera_bind_group: wgpu::BindGroup,
    /// Partition slot owning each primitive, aligned with
    /// `LevelPartitions::sections`; all `None` for standalone scenes.
    partition_slots: Vec<Option<usize>>,
    /// Per-primitive sky identity, carried into draw metadata once at
    /// construction instead of re-derived per frame.
    primitive_is_sky: Vec<bool>,
    section_cameras: SectionLightCameras,
    render_scope: RenderScope,
    sky_visible: bool,
    /// Per-primitive host override: a live game hides spawn-gated enemies
    /// here without touching the shared visibility rules. Empty means none.
    primitive_hidden: Vec<bool>,
    /// Bytes of the distinct material textures actually uploaded, and how many
    /// of them there are. Reported, never used to draw.
    material_texture_bytes: u64,
    distinct_material_textures: usize,
}

impl LevelSceneRenderer {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        target_format: wgpu::TextureFormat,
        scene: Scene,
        mut live_primitives: Vec<Option<LivePrimitive>>,
        placed_sky_primitives: Vec<bool>,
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
        if !placed_sky_primitives.is_empty()
            && placed_sky_primitives.len() != scene.primitives.len()
        {
            return Err(FrameError(
                "sky primitive map does not match the assembled scene".into(),
            ));
        }
        // Level assembly already unions the placement-name rule with the
        // material rule; a standalone scene has only the material half.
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
        let materials = material_bind_groups_from_images(
            device,
            queue,
            &pipelines.layouts,
            &scene,
            images,
            label,
        )?;
        let material_texture_bytes = materials.texture_bytes;
        let distinct_material_textures = materials.distinct_textures;
        let material_bind_groups = materials.groups;
        let material_blending_modes = scene
            .materials
            .iter()
            .map(|material| material.blending_mode)
            .collect::<Vec<_>>();
        let material_cull_back_faces = scene
            .materials
            .iter()
            .map(|material| material.cull_back_faces.unwrap_or(scene.cull_back_faces))
            .collect::<Vec<_>>();
        let transparency = TransparencyOrder::new(&scene, &draws, &material_blending_modes);
        let partition_slots = partitions
            .as_ref()
            .map(|partitions| partitions.primitive_slots(scene.primitives.len()))
            .unwrap_or_else(|| vec![None; scene.primitives.len()]);
        let section_cameras = SectionLightCameras::new(
            device,
            &pipelines.layouts,
            &scene,
            partitions.as_ref(),
            label,
        );
        let primitive_hidden = vec![false; scene.primitives.len()];
        Ok(Self {
            scene,
            live_primitives,
            partitions,
            transforms,
            camera_aligned,
            vertex_ranges,
            draws,
            transparency,
            pipelines,
            vertex_buffer,
            model_buffer,
            index_buffer,
            material_bind_groups,
            material_blending_modes,
            material_cull_back_faces,
            camera_buffer,
            camera_bind_group,
            partition_slots,
            primitive_is_sky,
            section_cameras,
            render_scope: RenderScope::Section,
            sky_visible: RenderScope::Section.default_sky_visible(),
            primitive_hidden,
            material_texture_bytes,
            distinct_material_textures,
        })
    }

    pub fn scene(&self) -> &Scene {
        &self.scene
    }

    /// Bytes of the distinct material textures resident on the GPU, and how
    /// many distinct textures the scene's material slots resolved to. The
    /// second number is what proves the first one is deduplicated: a scene
    /// with more material slots than distinct textures is sharing uploads.
    pub fn material_texture_residency(&self) -> (u64, usize) {
        (self.material_texture_bytes, self.distinct_material_textures)
    }

    // ------------------------------------------------------------------
    // Live-pose API: a game host drives placed live primitives per frame
    // (enemy positions, recovered pose clocks, spawn gating) without owning
    // the resident buffers.
    // ------------------------------------------------------------------

    /// How many resident primitives the scene holds (live or not).
    pub fn primitive_count(&self) -> usize {
        self.scene.primitives.len()
    }

    /// Whether `primitive_index` is a placed live primitive.
    pub fn is_live_primitive(&self, primitive_index: usize) -> bool {
        self.live_primitives
            .get(primitive_index)
            .is_some_and(Option::is_some)
    }

    /// Moves one live primitive's placement translation (an enemy's live
    /// interpolated position). Returns `false` for non-live primitives.
    pub fn set_live_translation(&mut self, primitive_index: usize, translation: [f32; 3]) -> bool {
        match self
            .live_primitives
            .get_mut(primitive_index)
            .and_then(Option::as_mut)
        {
            Some(live) => {
                live.placement.translation = translation;
                true
            }
            None => false,
        }
    }

    /// Pins one live primitive's source-time phase (the recovered pose
    /// clock). Returns `false` for non-live primitives.
    pub fn set_live_phase_offset_ms(&mut self, primitive_index: usize, phase_ms: f32) -> bool {
        match self
            .live_primitives
            .get_mut(primitive_index)
            .and_then(Option::as_mut)
        {
            Some(live) => {
                live.phase_offset_ms = phase_ms;
                true
            }
            None => false,
        }
    }

    /// Host-side visibility override: a hidden primitive is skipped by every
    /// scope. Used for spawn-connection-gated enemies.
    pub fn set_primitive_hidden(&mut self, primitive_index: usize, hidden: bool) {
        if let Some(slot) = self.primitive_hidden.get_mut(primitive_index) {
            *slot = hidden;
        }
    }

    pub fn partitions(&self) -> Option<&LevelPartitions> {
        self.partitions.as_ref()
    }

    /// Selects what a level frame draws; entering a scope applies its default
    /// sky-mesh visibility ([`RenderScope::default_sky_visible`]), which
    /// [`LevelSceneRenderer::set_sky_visible`] may override afterwards. The
    /// caller's camera is deliberately untouched so switching scope mid-flight
    /// never snaps the view.
    pub fn set_render_scope(&mut self, scope: RenderScope) -> Result<(), FrameError> {
        match scope {
            RenderScope::Section => {}
            RenderScope::Level => {
                if self.partitions.is_none() {
                    return Err(FrameError("the scene is not a level".into()));
                }
            }
        }
        self.render_scope = scope;
        self.sky_visible = scope.default_sky_visible();
        Ok(())
    }

    pub fn render_scope(&self) -> RenderScope {
        self.render_scope
    }

    /// Shows or hides the recovered sky meshes (the room-enclosing boxes).
    /// Hiding them is how a multi-room view or an outside-in thumbnail sees
    /// interiors.
    pub fn set_sky_visible(&mut self, visible: bool) {
        self.sky_visible = visible;
    }

    pub fn sky_visible(&self) -> bool {
        self.sky_visible
    }

    /// The bounds a camera should frame on reset in the current scope.
    pub fn framing_bounds(&self, section_bounds: Bounds) -> Bounds {
        self.render_scope
            .framing_bounds(section_bounds, self.scene.bounds)
    }

    /// The whole-level far-plane radius for `Camera::scoped_matrix`, when the
    /// current scope needs one.
    pub fn far_clip_radius(&self) -> Option<f32> {
        self.render_scope.far_clip_radius(self.scene.bounds.radius)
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
                active_lights(
                    &self.scene,
                    self.partitions.as_ref(),
                    0,
                    frame.active_section,
                ),
                frame.animation_time_ms,
            )),
        );
        if self.render_scope == RenderScope::Level {
            self.section_cameras.refresh(
                queue,
                &self.scene.lights,
                &frame.view,
                frame.show_back_faces,
                frame.animation_time_ms,
            );
        }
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

    /// Encodes the shared scene pass for the frame's active section and the
    /// renderer's current scope.
    pub fn encode(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color_view: &wgpu::TextureView,
        depth: &DepthTexture,
        frame: &SceneFrameParams,
    ) {
        // The native host loads one build at a time, so its selected build is
        // always slot 0; the museum is the host that keeps several resident.
        let partition = frame
            .active_section
            .zip(self.partitions.as_ref())
            .and_then(|(section, partitions)| partitions.section_in_build(0, section));
        let frame_scope = FrameScope {
            scope: self.render_scope,
            sky_visible: self.sky_visible,
            active_range: partition.map(|partition| &partition.primitive_range),
            resident_build_range: self
                .partitions
                .as_ref()
                .and_then(|partitions| partitions.build(0))
                .map(|build| &build.primitive_range),
            partition_slots: &self.partition_slots,
            sky_section: self
                .partitions
                .as_ref()
                .and_then(|partitions| sky_section_slot(partitions, 0, frame.view.eye_position)),
        };
        let draw_order = self.transparency.frame_order(
            &self.transforms,
            &self.camera_aligned,
            frame.view.eye_position,
            frame.animation_time_ms,
        );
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
                clear_color: scoped_background_color(
                    self.render_scope,
                    partition.map(|partition| partition.background_color),
                ),
                section_cameras: (self.render_scope == RenderScope::Level
                    && !self.section_cameras.is_empty())
                .then_some((self.partition_slots.as_slice(), &self.section_cameras)),
                draw_order: &draw_order,
                label: "shared scene pass",
            },
            |primitive_index| {
                !self
                    .primitive_hidden
                    .get(primitive_index)
                    .copied()
                    .unwrap_or(false)
                    && scoped_primitive_visible_at(
                        &self.scene,
                        &self.live_primitives,
                        &frame_scope,
                        &self.primitive_is_sky,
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
    use stalker_scene::compose::LevelBuildPartition;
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
            animation_clock: stalker_scene::LightAnimationClock::World,
        }
    }

    fn partitions() -> LevelPartitions {
        LevelPartitions::single_build(
            "set-0",
            vec![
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
        )
    }

    /// A room switch selects resident light and primitive ranges; it never
    /// falls back to the whole scene while a partition matches.
    #[test]
    fn room_selection_is_a_range_selection() {
        let scene = scene_with(vec![primitive(), primitive()], vec![light(), light()]);
        let partitions = partitions();
        assert_eq!(
            active_lights(&scene, Some(&partitions), 0, Some(1)).len(),
            1
        );
        assert_eq!(active_lights(&scene, Some(&partitions), 0, None).len(), 2);
        assert_eq!(active_lights(&scene, None, 0, Some(1)).len(), 2);
        let range = partitions
            .section_in_build(0, 1)
            .map(|p| p.primitive_range.clone());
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
                .section_in_build(0, 1)
                .map(|partition| partition.background_color),
        );
        assert_eq!(active.r, 1.0);
        assert_eq!(active.g, 0.0);
        let fallback = level_background_color(None);
        assert!((fallback.r - 0.008).abs() < 1e-9);
        assert!((fallback.g - 0.012).abs() < 1e-9);
    }

    /// A scene of one blending mode only: whichever mode that is, the order is
    /// the recovered file order and the pass encodes exactly what it used to.
    #[test]
    fn a_single_blending_mode_keeps_recovered_file_order() {
        // Replace, the alpha cutout, and a genuinely order-dependent blend.
        for mode in [0i8, 64, 65] {
            let mut scene = scene_with(vec![primitive(), primitive(), primitive()], Vec::new());
            scene.materials[0].blending_mode = mode;
            let SceneGeometry { draws, .. } = SceneGeometry::new(&scene);
            let order = TransparencyOrder::new(&scene, &draws, &[mode]);
            let transforms = vec![NodeTransform::default(); 3];
            assert_eq!(
                order.frame_order(&transforms, &[false; 3], glam::Vec3::ZERO, 0.0),
                [0, 1, 2]
            );
        }
    }

    /// Occluding draws keep file order and come first; blended draws follow,
    /// farthest from the eye first, and re-sort when the eye moves.
    ///
    /// Material 1 is mode 65 (`ALPHA_ADD`) rather than 64: an additive surface
    /// is the corpus case that genuinely has to be sorted, because it neither
    /// replaces what is behind it nor discards what it does not cover. Mode 64
    /// is deliberately *not* used here -- it is an alpha cutout, it writes
    /// depth, and `the_alpha_cutout_joins_the_unsorted_head` below is where it
    /// belongs.
    #[test]
    fn blended_draws_are_encoded_last_and_back_to_front() {
        // Materials 0 and 2 replace; material 1 blends.
        let modes = [0i8, 65, 0];
        let mut scene = scene_with(
            vec![primitive(), primitive(), primitive(), primitive()],
            Vec::new(),
        );
        scene.materials = modes
            .iter()
            .map(|mode| Material {
                blending_mode: *mode,
                ..scene.materials[0].clone()
            })
            .collect();
        // Draw 0 opaque, draws 1 and 3 blended, draw 2 opaque.
        for (index, material_index) in [0usize, 1, 2, 1].into_iter().enumerate() {
            scene.primitives[index].material_index = material_index;
        }
        let SceneGeometry { draws, .. } = SceneGeometry::new(&scene);
        let order = TransparencyOrder::new(&scene, &draws, &modes);

        // Draw 1 sits at z = 1 and draw 3 at z = 5.
        let at = |z: f32| NodeTransform {
            translation: [0.0, 0.0, z],
            ..Default::default()
        };
        let transforms = vec![at(0.0), at(1.0), at(0.0), at(5.0)];
        let camera_aligned = [false; 4];
        assert_eq!(
            order.frame_order(&transforms, &camera_aligned, glam::Vec3::ZERO, 0.0),
            [0, 2, 3, 1],
            "opaque first in file order, then the farthest blended draw"
        );
        assert_eq!(
            order.frame_order(
                &transforms,
                &camera_aligned,
                glam::Vec3::new(0.0, 0.0, 10.0),
                0.0
            ),
            [0, 2, 1, 3],
            "moving the eye past both blended draws reverses their order"
        );
    }

    /// Coincident blended draws fall back to recovered file order rather than
    /// to whatever the sort happened to do, so a frame stays reproducible.
    #[test]
    fn blended_draws_at_equal_distance_keep_file_order() {
        let mut scene = scene_with(vec![primitive(), primitive(), primitive()], Vec::new());
        scene.materials[0].blending_mode = 65;
        let SceneGeometry { draws, .. } = SceneGeometry::new(&scene);
        let order = TransparencyOrder::new(&scene, &draws, &[65]);
        let transforms = vec![NodeTransform::default(); 3];
        assert_eq!(
            order.frame_order(&transforms, &[false; 3], glam::Vec3::ONE, 0.0),
            [0, 1, 2]
        );
    }

    /// The alpha cutout is encoded with the opaque head, in recovered file
    /// order, and never re-sorted -- which is the whole point of it. It writes
    /// depth, so the order it is drawn in cannot change a pixel, and leaving it
    /// in the sorted tail is what let a whole tree curtain win or lose against
    /// a billboard on one centroid comparison.
    #[test]
    fn the_alpha_cutout_joins_the_unsorted_head() {
        let modes = [0i8, stalker_scene::JSR184_ALPHA_BLENDING_MODE, 65];
        let mut scene = scene_with(
            vec![primitive(), primitive(), primitive(), primitive()],
            Vec::new(),
        );
        scene.materials = modes
            .iter()
            .map(|mode| Material {
                blending_mode: *mode,
                ..scene.materials[0].clone()
            })
            .collect();
        // Draw 0 opaque, draw 1 a cutout, draw 2 additive, draw 3 a cutout.
        for (index, material_index) in [0usize, 1, 2, 1].into_iter().enumerate() {
            scene.primitives[index].material_index = material_index;
        }
        let SceneGeometry { draws, .. } = SceneGeometry::new(&scene);
        let order = TransparencyOrder::new(&scene, &draws, &modes);
        let at = |z: f32| NodeTransform {
            translation: [0.0, 0.0, z],
            ..Default::default()
        };
        let transforms = vec![at(0.0), at(1.0), at(0.0), at(5.0)];
        let camera_aligned = [false; 4];
        // Both cutouts stay in file order beside the opaque draw even though
        // one of them is five times farther away, and only the additive draw
        // is moved to the tail.
        for eye in [glam::Vec3::ZERO, glam::Vec3::new(0.0, 0.0, 10.0)] {
            assert_eq!(
                order.frame_order(&transforms, &camera_aligned, eye, 0.0),
                [0, 1, 3, 2],
                "the cutouts must not be sorted from {eye:?}"
            );
        }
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

    /// Whole-level scope draws exactly the selected build, and the sky comes
    /// from a room of that build.
    ///
    /// This is the load-bearing half of making the build lens resident. Every
    /// build of a level sits in the same recovered world coordinates, so a
    /// level frame that ignored the build range would draw the level once per
    /// resident build into one depth buffer. The test therefore asserts both
    /// that the selected build's primitives are drawn *and* that the others
    /// are not -- a scope that draws everything satisfies only the first.
    #[test]
    fn whole_level_scope_draws_only_the_selected_build() {
        let room =
            |index: usize, primitives: Range<usize>, minimum: [f32; 3]| LevelSectionPartition {
                index,
                primitive_range: primitives,
                light_range: 0..0,
                bounds: Bounds {
                    minimum,
                    maximum: [minimum[0] + 10.0, minimum[1] + 10.0, minimum[2] + 10.0],
                    center: [0.0; 3],
                    radius: 1.0,
                },
                background_color: 0,
            };
        // Two builds of one level, each with two rooms at the same coordinates
        // -- which is what a real build pair looks like.
        let partitions = LevelPartitions {
            sections: vec![
                room(0, 0..1, [0.0; 3]),
                room(1, 1..2, [20.0; 3]),
                room(0, 2..3, [0.0; 3]),
                room(1, 3..4, [20.0; 3]),
            ],
            builds: vec![
                LevelBuildPartition {
                    id: "set-0".into(),
                    section_slots: 0..2,
                    primitive_range: 0..2,
                },
                LevelBuildPartition {
                    id: "set-1".into(),
                    section_slots: 2..4,
                    primitive_range: 2..4,
                },
            ],
        };
        let scene = scene_with(vec![primitive(); 4], Vec::new());
        let slots = partitions.primitive_slots(4);
        let live: [Option<LivePrimitive>; 4] = [None, None, None, None];
        let drawn = |build_slot: usize| {
            let build = partitions.build(build_slot).expect("resident build");
            let scope = FrameScope {
                scope: RenderScope::Level,
                sky_visible: true,
                active_range: None,
                resident_build_range: Some(&build.primitive_range),
                partition_slots: &slots,
                sky_section: None,
            };
            (0..4)
                .filter(|index| {
                    scoped_primitive_visible_at(&scene, &live, &scope, &[false; 4], *index, 0.0)
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(drawn(0), vec![0, 1], "set-0 must draw its own two rooms");
        assert_eq!(drawn(1), vec![2, 3], "set-1 must draw its own two rooms");
        // The eye is inside room 0, which both builds place at the origin; the
        // sky must come from the selected build's copy of it.
        let eye = glam::Vec3::splat(5.0);
        assert_eq!(sky_section_slot(&partitions, 0, eye), Some(0));
        assert_eq!(sky_section_slot(&partitions, 1, eye), Some(2));
        // A single-build level keeps the historical answer: no build range, so
        // level scope draws everything resident.
        let single = LevelPartitions::single_build("set-0", vec![room(0, 0..1, [0.0; 3])]);
        assert_eq!(
            single.build(0).map(|build| build.primitive_range.clone()),
            Some(0..1)
        );
    }

    /// An image whose byte length disagrees with its dimensions is rejected
    /// instead of panicking in the upload.
    #[test]
    fn malformed_rgba_images_are_rejected() {
        assert!(RgbaImage::new(2, 2, vec![0; 16]).is_ok());
        assert!(RgbaImage::new(2, 2, vec![0; 15]).is_err());
        assert!(RgbaImage::new(0, 2, Vec::new()).is_err());
    }

    /// Level scope draws every resident section while section scope keeps the
    /// historical active-partition filter; hidden skies are filtered in both.
    #[test]
    fn scope_and_sky_rules_gate_visibility() {
        let scene = scene_with(vec![primitive(), primitive()], vec![light(), light()]);
        let partitions = partitions();
        let active_range = partitions
            .section_in_build(0, 1)
            .map(|p| p.primitive_range.clone());
        let slots = partitions.primitive_slots(2);
        let live: [Option<LivePrimitive>; 2] = [None, None];
        let visible = |scope, sky_visible, is_sky: &[bool], sky_section, index| {
            scoped_primitive_visible_at(
                &scene,
                &live,
                &FrameScope {
                    scope,
                    sky_visible,
                    active_range: active_range.as_ref(),
                    resident_build_range: None,
                    partition_slots: &slots,
                    sky_section,
                },
                is_sky,
                index,
                0.0,
            )
        };
        // Section scope: only the active partition's primitive draws.
        assert!(!visible(
            RenderScope::Section,
            true,
            &[false, false],
            None,
            0
        ));
        assert!(visible(
            RenderScope::Section,
            true,
            &[false, false],
            None,
            1
        ));
        // Level scope: every resident section draws.
        assert!(visible(RenderScope::Level, true, &[false, false], None, 0));
        assert!(visible(RenderScope::Level, true, &[false, false], None, 1));
        // The explicit `set_sky_visible(false)` override wins in both scopes.
        assert!(!visible(
            RenderScope::Level,
            false,
            &[true, false],
            Some(0),
            0
        ));
        assert!(!visible(
            RenderScope::Section,
            false,
            &[false, true],
            None,
            1
        ));
        // Section scope has one resident room, so its sky needs no residency
        // question asked of it.
        assert!(visible(RenderScope::Section, true, &[false, true], None, 1));
        // Level scope keeps exactly the sky of the room holding the camera and
        // drops every other room's enclosing box.
        assert!(visible(RenderScope::Level, true, &[true, true], Some(0), 0));
        assert!(!visible(
            RenderScope::Level,
            true,
            &[true, true],
            Some(0),
            1
        ));
        assert!(!visible(
            RenderScope::Level,
            true,
            &[true, true],
            Some(1),
            0
        ));
        assert!(visible(RenderScope::Level, true, &[true, true], Some(1), 1));
        // Outside every room -- a vantage the game never had -- no sky draws,
        // but the rooms themselves still do.
        assert!(!visible(RenderScope::Level, true, &[true, true], None, 0));
        assert!(!visible(RenderScope::Level, true, &[true, true], None, 1));
        assert!(visible(RenderScope::Level, true, &[false, false], None, 0));
    }

    /// The resident sky follows the camera into a room and is dropped outside
    /// every room; overlapping rooms resolve to the tightest one holding it.
    #[test]
    fn the_resident_sky_is_the_room_holding_the_camera() {
        let room = |index: usize, minimum: [f32; 3], maximum: [f32; 3]| LevelSectionPartition {
            index,
            primitive_range: index..index + 1,
            light_range: index..index + 1,
            bounds: Bounds {
                minimum,
                maximum,
                center: [0.0; 3],
                radius: 1.0,
            },
            background_color: 0,
        };
        let partitions = LevelPartitions::single_build(
            "set-0",
            vec![room(0, [0.0; 3], [10.0; 3]), room(1, [20.0; 3], [30.0; 3])],
        );
        assert_eq!(
            sky_section_slot(&partitions, 0, glam::Vec3::new(5.0, 5.0, 5.0)),
            Some(0)
        );
        assert_eq!(
            sky_section_slot(&partitions, 0, glam::Vec3::new(25.0, 25.0, 25.0)),
            Some(1)
        );
        // Between the rooms, and on the far side of both.
        assert_eq!(
            sky_section_slot(&partitions, 0, glam::Vec3::new(15.0, 15.0, 15.0)),
            None
        );
        assert_eq!(
            sky_section_slot(&partitions, 0, glam::Vec3::new(-1.0, 5.0, 5.0)),
            None
        );
        // Boundaries count as inside, so a camera resting exactly on a room's
        // recovered extent keeps that room's sky rather than losing it.
        assert_eq!(sky_section_slot(&partitions, 0, glam::Vec3::ZERO), Some(0));
        // A room enclosed by a larger one yields the tighter room.
        let nested = LevelPartitions::single_build(
            "set-0",
            vec![room(0, [0.0; 3], [100.0; 3]), room(1, [40.0; 3], [60.0; 3])],
        );
        assert_eq!(
            sky_section_slot(&nested, 0, glam::Vec3::new(50.0, 50.0, 50.0)),
            Some(1)
        );
        assert_eq!(
            sky_section_slot(&nested, 0, glam::Vec3::new(10.0, 10.0, 10.0)),
            Some(0)
        );
        // Identical rooms are resolved by slot, so a frame never depends on
        // iteration order.
        let twins = LevelPartitions::single_build(
            "set-0",
            vec![room(0, [0.0; 3], [10.0; 3]), room(1, [0.0; 3], [10.0; 3])],
        );
        assert_eq!(sky_section_slot(&twins, 0, glam::Vec3::splat(5.0)), Some(0));
        assert_eq!(
            sky_section_slot(
                &LevelPartitions::single_build("set-0", Vec::new()),
                0,
                glam::Vec3::ZERO
            ),
            None
        );
    }

    /// Both scopes paint the recovered background. `fillWorldBackground` fills
    /// the viewport with the section header's color and the M3G `Background`
    /// never clears, so there is no recovered scope in which the game shows
    /// anything else -- and no level in the corpus whose sections disagree
    /// about the color (`stalker-present/tests/level_background.rs`).
    #[test]
    fn scoped_background_is_the_recovered_color_in_every_scope() {
        let partitions = partitions();
        let background = partitions
            .section_in_build(0, 1)
            .map(|partition| partition.background_color);
        for scope in [RenderScope::Section, RenderScope::Level] {
            assert_eq!(
                scoped_background_color(scope, background),
                level_background_color(background)
            );
        }
        // The l0 sky blue that whole-level scope used to paint black.
        let sky_blue = scoped_background_color(RenderScope::Level, Some(0x004a_749f));
        assert_ne!(sky_blue, wgpu::Color::BLACK);
        assert!((sky_blue.b - 0.623_529_43).abs() < 1e-6);
    }

    /// Scope defaults and camera helpers: the recovered sky draws in both
    /// scopes, level scope frames and clips to the whole resident level.
    #[test]
    fn scope_defaults_and_camera_helpers_are_scope_dependent() {
        assert!(RenderScope::Section.default_sky_visible());
        assert!(RenderScope::Level.default_sky_visible());
        let section_bounds = Bounds {
            minimum: [0.0; 3],
            maximum: [1.0; 3],
            center: [0.5; 3],
            radius: 1.0,
        };
        let level_bounds = Bounds {
            minimum: [-9.0; 3],
            maximum: [9.0; 3],
            center: [0.0; 3],
            radius: 9.0,
        };
        assert_eq!(
            RenderScope::Section
                .framing_bounds(section_bounds, level_bounds)
                .radius,
            1.0
        );
        assert_eq!(
            RenderScope::Level
                .framing_bounds(section_bounds, level_bounds)
                .radius,
            9.0
        );
        assert_eq!(RenderScope::Section.far_clip_radius(9.0), None);
        assert_eq!(RenderScope::Level.far_clip_radius(9.0), Some(9.0));
    }
}
