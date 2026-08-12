//! Drawing the game's own live scene graph.
//!
//! `World.loadLocation` builds a JSR-184 scene in `stalker-me`'s node arena --
//! `Mesh` nodes with `VertexBuffer`s and `TriangleStripArray`s, under `Group`s
//! with composed transforms. This walks that graph and produces clip-space
//! triangles plus the per-submesh raster state, which is what `Graphics3D.render`
//! hands the rasteriser.
//!
//! This is the game path. [`crate::scene_bridge`] is the *analysis* path: it
//! builds nodes from `SceneV1`, the corpus-tested conversion the museum uses.
//! Both exist on purpose -- CLAUDE.md requires it, because the game's loader
//! carries the game's own quirks and the analysis loader must not -- and a
//! corpus test asserts they agree on all 63 Z1 meshes. Do not collapse them.

use stalker_me::m3g::{
    blending, light_mode, polygon, BlendMode, ClipVertex, Material, NodeId, NodeKind, RasterState,
    Scene, Texture2dId, Transform, VertexBufferId,
};

use crate::frame::ClipTriangle;

/// One submesh ready to draw: its triangles and the state they draw under.
#[derive(Debug, Clone, PartialEq)]
pub struct DrawBatch {
    pub node: NodeId,
    pub submesh: usize,
    pub raster: RasterState,
    /// The `Texture2D` bound to unit 0 of this submesh's `Appearance`.
    ///
    /// A handle rather than pixels: `Image2D` snapshots a label and a size, and
    /// the decoded surface lives in the LCDUI image arena the loaders read
    /// through. The host resolves the pair at draw time.
    pub texture: Option<Texture2dId>,
    pub triangles: Vec<ClipTriangle>,
}

/// What a walk of the scene found, including what it could not draw.
#[derive(Debug, Default, Clone, PartialEq)]
pub struct WorldGeometry {
    pub batches: Vec<DrawBatch>,
    /// Mesh nodes skipped because `setRenderingEnable(false)`.
    pub hidden_meshes: usize,
    /// Enabled mesh nodes excluded because their scope does not intersect the
    /// active Camera's scope. Scope is independent of hierarchy, so their
    /// children are still walked.
    pub camera_scope_culled_meshes: usize,
    /// Mesh nodes carrying **no vertex buffer at all**.
    ///
    /// Expected to be zero. It was not always: `stalker-me`'s M3G loader used
    /// to frame a mesh's vertex-buffer and submesh references without
    /// materialising them, so every figure built from `pers.m3g` and every
    /// piece of `ForestDecors.m3g` scenery was a correctly positioned node
    /// that drew nothing. Both loaders now resolve their references and a
    /// differential against `stalker-formats` holds them to it.
    ///
    /// The field stays because it distinguishes "the node has no geometry" from
    /// "the walk failed to read geometry that is there" -- two causes that look
    /// identical in a triangle count, and folding them together is what let the
    /// first hide for as long as it did.
    pub meshes_without_geometry: usize,
    /// Mesh nodes that have a vertex buffer and submeshes but still produced
    /// no triangles. **This should be zero**; a non-zero count is a genuine
    /// failure to read geometry that is there.
    pub unresolved_meshes: usize,
    /// Mesh nodes whose geometry decoded successfully but whose triangles all
    /// lie behind the active camera's near plane.
    ///
    /// This is an ordinary visibility outcome, not a load failure. Keeping it
    /// separate prevents an authored off-camera prop from masquerading as an
    /// unresolved model in the native location report.
    pub fully_clipped_meshes: usize,
    /// `Sprite3D` nodes seen. Each enabled one with an image and a camera
    /// basis to face becomes a two-triangle batch; the count stays so a frame
    /// report can distinguish "no sprites" from "sprites not drawn".
    pub sprites: usize,
}

/// One enabled retained-mode light, resolved into world space.
///
/// JSR-184 defines a light's local direction as `-Z`. Its node transform is
/// composed through the same parent chain as a mesh, while ambient lights use
/// neither the resolved position nor direction.
#[derive(Debug, Clone, Copy, PartialEq)]
struct LiveLight {
    scope: u32,
    mode: u8,
    position: [f32; 3],
    direction: [f32; 3],
    color: [f32; 3],
    intensity: f32,
    attenuation: [f32; 3],
    spot_cosine: f32,
    spot_exponent: f32,
}

#[derive(Debug, Clone, Copy)]
struct MaterialLighting {
    material: Option<Material>,
    two_sided: bool,
    flat: bool,
    local_camera: bool,
}

struct LightingContext<'a> {
    lights: &'a [LiveLight],
    camera_scope: u32,
    camera_position: Option<[f32; 3]>,
    /// The fixed OpenGL viewer vector `(0, 0, 1)` transformed into world space.
    camera_positive_z: [f32; 3],
}

impl WorldGeometry {
    pub fn triangles(&self) -> usize {
        self.batches.iter().map(|batch| batch.triangles.len()).sum()
    }

    /// Every batch's triangles, flattened. Convenient for a single-state draw;
    /// a faithful frame draws each batch under its own `raster`.
    pub fn all_triangles(&self) -> Vec<ClipTriangle> {
        self.batches
            .iter()
            .flat_map(|batch| batch.triangles.iter().copied())
            .collect()
    }
}

/// Walks the scene under `root`, projecting every enabled mesh with `mvp`.
///
/// `camera_world` is the active camera's camera-to-world transform. It is what
/// a `Sprite3D` quad faces; without one the walk still counts sprites but
/// draws none, which is the diagnostic-path behaviour.
pub fn collect(
    scene: &Scene,
    root: NodeId,
    mvp: &Transform,
    camera_world: Option<&Transform>,
) -> WorldGeometry {
    collect_with_camera_scope(scene, root, mvp, camera_world, u32::MAX)
}

/// The live [`collect`] path with the active Camera's exact scope mask.
///
/// Diagnostic callers without a retained camera use [`collect`], whose
/// all-bits mask makes every mesh visible. `Graphics3D.render(World)` instead
/// respects the active Camera scope in addition to each light/mesh scope.
pub fn collect_with_camera_scope(
    scene: &Scene,
    root: NodeId,
    mvp: &Transform,
    camera_world: Option<&Transform>,
    camera_scope: u32,
) -> WorldGeometry {
    let mut geometry = WorldGeometry::default();
    let mut lights = Vec::new();
    collect_lights(scene, root, &Transform::identity(), &mut lights);
    let camera_position = camera_world.map(Transform::translation_column);
    let camera_positive_z = camera_world
        .map(|camera| transform_direction(camera, [0.0, 0.0, 1.0]))
        .unwrap_or([0.0, 0.0, 1.0]);
    let lighting = LightingContext {
        lights: &lights,
        camera_scope,
        camera_position,
        camera_positive_z,
    };
    walk(
        scene,
        root,
        &Transform::identity(),
        mvp,
        camera_world,
        &lighting,
        &mut geometry,
    );
    geometry
}

fn collect_lights(scene: &Scene, id: NodeId, parent: &Transform, out: &mut Vec<LiveLight>) {
    let node = scene.get(id);
    if !node.rendering_enabled {
        return;
    }
    let world = parent.multiply(&node.composite_transform());
    if node.kind == NodeKind::Light {
        out.push(LiveLight {
            scope: node.scope,
            mode: node.light_mode,
            position: world.translation_column(),
            direction: transform_direction(&world, [0.0, 0.0, -1.0]),
            color: node.effective_light_color(),
            intensity: node.effective_light_intensity().max(0.0),
            attenuation: node.light_attenuation,
            spot_cosine: node.light_spot_angle.to_radians().cos(),
            spot_exponent: node.light_spot_exponent,
        });
    }
    for child in &node.children {
        collect_lights(scene, *child, &world, out);
    }
}

fn walk(
    scene: &Scene,
    id: NodeId,
    parent: &Transform,
    mvp: &Transform,
    camera_world: Option<&Transform>,
    lighting: &LightingContext<'_>,
    out: &mut WorldGeometry,
) {
    let node = scene.get(id);
    // A disabled node hides its whole subtree, which is how `World` turns a
    // section off without unlinking it.
    if !node.rendering_enabled {
        if node.kind == NodeKind::Mesh {
            out.hidden_meshes += 1;
        }
        return;
    }

    let world = parent.multiply(&node.composite_transform());

    match node.kind {
        NodeKind::Mesh if node.scope & lighting.camera_scope == 0 => {
            out.camera_scope_culled_meshes += 1;
        }
        NodeKind::Mesh => collect_mesh(scene, id, &world, mvp, lighting, out),
        NodeKind::Sprite3D => {
            out.sprites += 1;
            if node.scope & lighting.camera_scope != 0 {
                if let Some(camera) = camera_world {
                    collect_sprite(scene, id, &world, mvp, camera, out);
                }
            }
        }
        _ => {}
    }

    for child in &node.children {
        walk(scene, *child, &world, mvp, camera_world, lighting, out);
    }
}

/// A scaled `Sprite3D` as JSR-184 draws it: a unit quad at the node's origin,
/// facing the camera, its extents scaled by the norms of the node's world X
/// and Y axes. The crop rectangle selects the image region; an unset crop is
/// the whole image. All three game sprites -- the blood marker, the muzzle
/// flash and the animated fire -- are scaled sprites.
fn collect_sprite(
    scene: &Scene,
    id: NodeId,
    world: &Transform,
    mvp: &Transform,
    camera_world: &Transform,
    out: &mut WorldGeometry,
) {
    let node = scene.get(id);
    let Some(image_id) = node.sprite_image else {
        return;
    };
    let image = scene.image2d(image_id);
    if image.width <= 0 || image.height <= 0 {
        return;
    }

    let origin = world.transform_point([0.0, 0.0, 0.0, 1.0]);
    let axis_norm = |axis: [f32; 4]| {
        let transformed = world.transform_point(axis);
        (transformed[0] * transformed[0]
            + transformed[1] * transformed[1]
            + transformed[2] * transformed[2])
            .sqrt()
    };
    let half_width = axis_norm([1.0, 0.0, 0.0, 0.0]) * 0.5;
    let half_height = axis_norm([0.0, 1.0, 0.0, 0.0]) * 0.5;

    let camera_axis = |axis: [f32; 4]| {
        let transformed = camera_world.transform_point(axis);
        let length = (transformed[0] * transformed[0]
            + transformed[1] * transformed[1]
            + transformed[2] * transformed[2])
            .sqrt();
        if length <= f32::EPSILON {
            [0.0, 0.0, 0.0]
        } else {
            [
                transformed[0] / length,
                transformed[1] / length,
                transformed[2] / length,
            ]
        }
    };
    let right = camera_axis([1.0, 0.0, 0.0, 0.0]);
    let up = camera_axis([0.0, 1.0, 0.0, 0.0]);

    // The crop, defaulting to the full image; negative width or height
    // mirrors, per the JSR-184 crop contract.
    let [crop_x, crop_y, mut crop_w, mut crop_h] = node.sprite_crop;
    if crop_w == 0 && crop_h == 0 {
        crop_w = image.width;
        crop_h = image.height;
    }
    let u0 = crop_x as f32 / image.width as f32;
    let v0 = crop_y as f32 / image.height as f32;
    let u1 = (crop_x + crop_w) as f32 / image.width as f32;
    let v1 = (crop_y + crop_h) as f32 / image.height as f32;

    let corner = |sx: f32, sy: f32, uv: [f32; 2]| {
        let position = [
            origin[0] + right[0] * half_width * sx + up[0] * half_height * sy,
            origin[1] + right[1] * half_width * sx + up[1] * half_height * sy,
            origin[2] + right[2] * half_width * sx + up[2] * half_height * sy,
            1.0,
        ];
        ClipVertex {
            position: mvp.transform_point(position),
            argb: 0xFFFF_FFFF,
            uv,
        }
    };
    // Image V grows downward while the quad's +Y is up.
    let bottom_left = corner(-1.0, -1.0, [u0, v1]);
    let bottom_right = corner(1.0, -1.0, [u1, v1]);
    let top_right = corner(1.0, 1.0, [u1, v0]);
    let top_left = corner(-1.0, 1.0, [u0, v0]);

    let raster = sprite_raster_state(scene, id);
    let texture = node
        .sprite_appearance
        .map(|appearance| scene.appearance(appearance).textures[0])
        .unwrap_or_default();

    let mut triangles = Vec::new();
    triangles.extend(stalker_me::m3g::clip_near([
        bottom_left,
        bottom_right,
        top_right,
    ]));
    triangles.extend(stalker_me::m3g::clip_near([
        bottom_left,
        top_right,
        top_left,
    ]));
    if !triangles.is_empty() {
        out.batches.push(DrawBatch {
            node: id,
            submesh: 0,
            raster,
            texture,
            triangles,
        });
    }
}

/// The raster state a sprite draws under: its appearance's compositing mode,
/// with no polygon mode -- a camera-facing quad has no back face to cull.
fn sprite_raster_state(scene: &Scene, id: NodeId) -> RasterState {
    let mut state = RasterState {
        cull_back_faces: false,
        ..RasterState::default()
    };
    let Some(appearance_id) = scene.get(id).sprite_appearance else {
        return state;
    };
    let appearance = scene.appearance(appearance_id);
    if let Some(compositing) = appearance.compositing_mode {
        let compositing = scene.compositing_mode(compositing);
        state.blend = match compositing.blending {
            blending::ALPHA => BlendMode::Alpha,
            blending::ALPHA_ADD => BlendMode::AlphaAdd,
            _ => BlendMode::Replace,
        };
        state.depth_test = compositing.depth_test_enabled;
        state.depth_write = compositing.depth_write_enabled;
        state.alpha_threshold = (compositing.alpha_threshold.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    state
}

fn collect_mesh(
    scene: &Scene,
    id: NodeId,
    world: &Transform,
    mvp: &Transform,
    lighting_context: &LightingContext<'_>,
    out: &mut WorldGeometry,
) {
    let node = scene.get(id);
    let Some(buffer_id) = node.vertex_buffer else {
        out.meshes_without_geometry += 1;
        return;
    };
    let Some(positions) = decode_positions(scene, buffer_id) else {
        out.unresolved_meshes += 1;
        return;
    };
    let colors = decode_colors(scene, buffer_id);
    let normals = decode_normals(scene, buffer_id);
    let tex_coords = decode_tex_coords(scene, buffer_id);

    let clip = mvp.multiply(world);
    let mut drew_any = false;
    let mut decoded_triangle_count = 0usize;

    for (index, submesh) in node.submeshes.iter().enumerate() {
        let Some(buffer) = submesh.index_buffer else {
            continue;
        };
        let indices = scene.index_buffer(buffer);
        let raster = raster_state_for(scene, id, index);
        let texture = texture_for(scene, id, index);
        let lighting = material_lighting(scene, id, index);

        let mut triangles = Vec::new();
        let mut cursor = 0usize;
        for length in &indices.strip_lengths {
            let length = (*length).max(0) as usize;
            // A strip of n vertices is n-2 triangles, with the winding of
            // every odd one reversed. The corpus only ships length 3, but the
            // general rule is what JSR-184 specifies.
            for step in 0..length.saturating_sub(2) {
                let a = indices.indices.get(cursor + step).copied();
                let b = indices.indices.get(cursor + step + 1).copied();
                let c = indices.indices.get(cursor + step + 2).copied();
                let (Some(a), Some(b), Some(c)) = (a, b, c) else {
                    continue;
                };
                decoded_triangle_count += 1;
                let (a, b, c) = if step % 2 == 1 { (b, a, c) } else { (a, b, c) };
                let vertex_slots = [a, b, c].map(|vertex| vertex.max(0) as usize);
                let world_positions = vertex_slots.map(|slot| {
                    let position = positions.get(slot).copied().unwrap_or([0.0; 3]);
                    let transformed =
                        world.transform_point([position[0], position[1], position[2], 1.0]);
                    [transformed[0], transformed[1], transformed[2]]
                });
                let world_normals = vertex_slots.map(|slot| {
                    normals
                        .as_ref()
                        .and_then(|table| table.get(slot).copied())
                        .map(|normal| transform_normal(world, normal))
                        .unwrap_or([0.0; 3])
                });
                let vertex_colors = vertex_slots.map(|slot| {
                    colors
                        .as_ref()
                        .and_then(|table| table.get(slot).copied())
                        .unwrap_or(scene.vertex_buffer(buffer_id).default_color as u32)
                });
                let mut corners = vertex_slots.map(|slot| {
                    let position = positions.get(slot).copied().unwrap_or([0.0; 3]);
                    ClipVertex {
                        position: clip.transform_point([
                            position[0],
                            position[1],
                            position[2],
                            1.0,
                        ]),
                        argb: 0,
                        uv: tex_coords
                            .as_ref()
                            .and_then(|table| table.get(slot).copied())
                            .unwrap_or([0.0; 2]),
                    }
                });
                // `array::map` does not expose the source index, so publish the
                // three exact default/per-vertex colors after constructing the
                // shared position/UV shape.
                for (corner, color) in corners.iter_mut().zip(vertex_colors) {
                    corner.argb = color;
                }
                let back_facing = triangle_is_back_facing(corners).unwrap_or(false);
                for corner_index in 0..3 {
                    corners[corner_index].argb = shade_vertex(
                        &lighting,
                        lighting_context,
                        node.scope,
                        world_positions[corner_index],
                        world_normals[corner_index],
                        vertex_colors[corner_index],
                        back_facing,
                    );
                }
                if lighting.flat {
                    let provoking = corners[2].argb;
                    for corner in &mut corners {
                        corner.argb = provoking;
                    }
                }
                // `Graphics3D.render` resolves the frustum before the
                // rasteriser sees anything. A level's floor is a few very
                // large triangles reaching back past the player's feet, and
                // the rasteriser rejects a triangle with any vertex behind the
                // eye -- so without this, a background-coloured wedge opens
                // across the bottom of the screen wherever the camera turns.
                triangles.extend(stalker_me::m3g::clip_near(corners));
            }
            cursor += length;
        }

        if !triangles.is_empty() {
            drew_any = true;
            out.batches.push(DrawBatch {
                node: id,
                submesh: index,
                raster,
                texture,
                triangles,
            });
        }
    }

    if !drew_any && !node.submeshes.is_empty() {
        if decoded_triangle_count == 0 {
            out.unresolved_meshes += 1;
        } else {
            out.fully_clipped_meshes += 1;
        }
    }
}

/// Decodes and normalizes a `VertexBuffer`'s normal vectors.
///
/// JSR-184 maps the stored signed integers monotonically into `[-1, 1]`, but
/// the common scale cancels during the mandatory normalization. Using the raw
/// signed components therefore produces the exact direction without inventing
/// a component-width-specific scale.
fn decode_normals(scene: &Scene, buffer: VertexBufferId) -> Option<Vec<[f32; 3]>> {
    let array_id = scene.vertex_buffer(buffer).normals?;
    let array = scene.vertex_array(array_id);
    if array.component_count < 3 {
        return None;
    }
    let stride = array.component_count as usize;
    let count = array.vertex_count.max(0) as usize;
    let mut out = Vec::with_capacity(count);
    for vertex in 0..count {
        let base = vertex * stride;
        if base + 2 >= array.components.len() {
            break;
        }
        out.push(normalize([
            array.components[base] as f32,
            array.components[base + 1] as f32,
            array.components[base + 2] as f32,
        ]));
    }
    (!out.is_empty()).then_some(out)
}

/// Decodes a `VertexBuffer`'s positions through its scale and bias.
///
/// M3G stores positions as 16-bit components with a per-buffer `scale` and
/// `bias`; the decoded value is `component * scale + bias`. Dropping either
/// collapses a level to a point or scatters it, so both are applied here
/// rather than being assumed to be identity.
fn decode_positions(scene: &Scene, buffer: VertexBufferId) -> Option<Vec<[f32; 3]>> {
    let attribute = scene.vertex_buffer(buffer).positions.clone()?;
    let array = scene.vertex_array(attribute.array);
    if array.component_count < 3 {
        return None;
    }
    let stride = array.component_count as usize;
    let count = array.vertex_count.max(0) as usize;
    let mut out = Vec::with_capacity(count);
    for vertex in 0..count {
        let base = vertex * stride;
        if base + 2 >= array.components.len() {
            break;
        }
        out.push([
            array.components[base] as f32 * attribute.scale + attribute.bias[0],
            array.components[base + 1] as f32 * attribute.scale + attribute.bias[1],
            array.components[base + 2] as f32 * attribute.scale + attribute.bias[2],
        ]);
    }
    (!out.is_empty()).then_some(out)
}

/// Decodes texturing unit 0's coordinates through their scale and bias.
///
/// M3G stores these the same way it stores positions -- 16-bit components with
/// a per-attribute `scale` and `bias` -- and `Z1MeshLoader` builds its own
/// buffer the same way, biasing at read time and carrying the `1/1e6` scale on
/// the attribute. The decoded value is `component * scale + bias`, in the
/// normalised `0..1` space `Texture2D` samples in.
///
/// Only the first two components are used. A `VertexArray` here always
/// declares two, but the decode is written not to assume it.
fn decode_tex_coords(scene: &Scene, buffer: VertexBufferId) -> Option<Vec<[f32; 2]>> {
    let attribute = scene.vertex_buffer(buffer).tex_coords[0].clone()?;
    let array = scene.vertex_array(attribute.array);
    if array.component_count < 2 {
        return None;
    }
    let stride = array.component_count as usize;
    let count = array.vertex_count.max(0) as usize;
    let mut out = Vec::with_capacity(count);
    for vertex in 0..count {
        let base = vertex * stride;
        if base + 1 >= array.components.len() {
            break;
        }
        out.push([
            array.components[base] as f32 * attribute.scale + attribute.bias[0],
            array.components[base + 1] as f32 * attribute.scale + attribute.bias[1],
        ]);
    }
    (!out.is_empty()).then_some(out)
}

/// Decodes per-vertex colours, if the buffer carries any.
fn decode_colors(scene: &Scene, buffer: VertexBufferId) -> Option<Vec<u32>> {
    let array_id = scene.vertex_buffer(buffer).colors?;
    let array = scene.vertex_array(array_id);
    let stride = array.component_count.max(1) as usize;
    let count = array.vertex_count.max(0) as usize;
    let mut out = Vec::with_capacity(count);
    for vertex in 0..count {
        let base = vertex * stride;
        if base + 2 >= array.components.len() {
            break;
        }
        let channel = |value: i16| (value as u32) & 0xFF;
        let alpha = if stride >= 4 {
            array.components.get(base + 3).map_or(255, |v| channel(*v))
        } else {
            255
        };
        out.push(
            (alpha << 24)
                | (channel(array.components[base]) << 16)
                | (channel(array.components[base + 1]) << 8)
                | channel(array.components[base + 2]),
        );
    }
    (!out.is_empty()).then_some(out)
}

fn material_lighting(scene: &Scene, node: NodeId, submesh: usize) -> MaterialLighting {
    let Some(appearance_id) = scene.mesh_appearance(node, submesh) else {
        return MaterialLighting {
            material: None,
            two_sided: false,
            flat: false,
            local_camera: false,
        };
    };
    let appearance = scene.appearance(appearance_id);
    let material = appearance.material.map(|id| *scene.material(id));
    let polygon = appearance.polygon_mode.map(|id| scene.polygon_mode(id));
    MaterialLighting {
        material,
        two_sided: polygon.is_some_and(|mode| mode.two_sided_lighting_enabled),
        flat: polygon.is_some_and(|mode| mode.shading == polygon::SHADE_FLAT),
        local_camera: polygon.is_some_and(|mode| mode.local_camera_lighting_enabled),
    }
}

/// Applies the JSR-184/OpenGL 1.3 per-vertex lighting equation.
///
/// A null Material disables lighting and returns the VertexBuffer color. An
/// ambient Light contributes only `material.ambient`; the other three modes
/// contribute diffuse and specular terms but no ambient term. JSR-184 has no
/// global scene ambient. Texture modulation happens later in the rasterizer.
fn shade_vertex(
    lighting: &MaterialLighting,
    context: &LightingContext<'_>,
    mesh_scope: u32,
    position: [f32; 3],
    mut normal: [f32; 3],
    vertex_argb: u32,
    back_facing: bool,
) -> u32 {
    let Some(material) = lighting.material else {
        return vertex_argb;
    };
    if lighting.two_sided && back_facing {
        normal = [-normal[0], -normal[1], -normal[2]];
    }
    let tracked = material.vertex_color_tracking_enabled;
    let vertex = unpack_argb(vertex_argb);
    let ambient = if tracked {
        [vertex[0], vertex[1], vertex[2]]
    } else {
        unpack_rgb(material.ambient_color)
    };
    let diffuse_argb = material.diffuse_color as u32;
    let diffuse = if tracked {
        [vertex[0], vertex[1], vertex[2]]
    } else {
        unpack_rgb(material.diffuse_color)
    };
    let alpha = if tracked {
        vertex[3]
    } else {
        ((diffuse_argb >> 24) & 0xFF) as f32 / 255.0
    };
    let emissive = unpack_rgb(material.emissive_color);
    let specular = unpack_rgb(material.specular_color);
    let mut lit = emissive;

    for light in context.lights {
        if mesh_scope & light.scope == 0 {
            continue;
        }
        let light_rgb = [
            light.color[0] * light.intensity,
            light.color[1] * light.intensity,
            light.color[2] * light.intensity,
        ];
        if light.mode == light_mode::AMBIENT {
            for channel in 0..3 {
                lit[channel] += ambient[channel] * light_rgb[channel];
            }
            continue;
        }

        let (to_light, attenuation, inside_spot) = match light.mode {
            light_mode::DIRECTIONAL => (
                [
                    -light.direction[0],
                    -light.direction[1],
                    -light.direction[2],
                ],
                1.0,
                true,
            ),
            light_mode::OMNI | light_mode::SPOT => {
                let delta = sub(light.position, position);
                let distance = length(delta);
                let to_light = if distance > f32::EPSILON {
                    scale(delta, 1.0 / distance)
                } else {
                    [0.0; 3]
                };
                let denominator = light.attenuation[0]
                    + light.attenuation[1] * distance
                    + light.attenuation[2] * distance * distance;
                let mut attenuation = 1.0 / denominator.max(1.0e-6);
                let mut inside = true;
                if light.mode == light_mode::SPOT {
                    let from_light = [-to_light[0], -to_light[1], -to_light[2]];
                    let alignment = dot(from_light, light.direction);
                    inside = alignment >= light.spot_cosine;
                    if inside {
                        attenuation *= alignment.max(0.0).powf(light.spot_exponent);
                    }
                }
                (to_light, attenuation, inside)
            }
            _ => continue,
        };
        if !inside_spot {
            continue;
        }
        let normal_dot_light = dot(normal, to_light).max(0.0);
        for channel in 0..3 {
            lit[channel] += diffuse[channel] * light_rgb[channel] * attenuation * normal_dot_light;
        }

        // The shipped materials have a black specular color, but keeping the
        // term here makes the retained runtime faithful for loaded M3G data
        // instead of baking that current corpus fact into the renderer.
        if normal_dot_light > 0.0 && specular.iter().any(|channel| *channel != 0.0) {
            let view = if lighting.local_camera {
                context
                    .camera_position
                    .map(|camera| normalize(sub(camera, position)))
                    .unwrap_or(context.camera_positive_z)
            } else {
                context.camera_positive_z
            };
            let half = normalize(add(to_light, view));
            let factor = dot(normal, half).max(0.0).powf(material.shininess);
            for channel in 0..3 {
                lit[channel] += specular[channel] * light_rgb[channel] * attenuation * factor;
            }
        }
    }
    pack_argb(lit, alpha)
}

fn triangle_is_back_facing(corners: [ClipVertex; 3]) -> Option<bool> {
    let clipped = stalker_me::m3g::clip_near(corners);
    let first = clipped.as_slice().first()?;
    let triangle = stalker_me::m3g::coverage::Triangle::setup(
        first.map(|corner| corner.position),
        2.0,
        2.0,
        false,
    )?;
    Some(triangle.back_facing())
}

fn unpack_argb(argb: u32) -> [f32; 4] {
    [
        ((argb >> 16) & 0xFF) as f32 / 255.0,
        ((argb >> 8) & 0xFF) as f32 / 255.0,
        (argb & 0xFF) as f32 / 255.0,
        ((argb >> 24) & 0xFF) as f32 / 255.0,
    ]
}

fn unpack_rgb(argb: i32) -> [f32; 3] {
    let argb = argb as u32;
    [
        ((argb >> 16) & 0xFF) as f32 / 255.0,
        ((argb >> 8) & 0xFF) as f32 / 255.0,
        (argb & 0xFF) as f32 / 255.0,
    ]
}

fn pack_argb(rgb: [f32; 3], alpha: f32) -> u32 {
    let channel = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u32;
    (channel(alpha) << 24) | (channel(rgb[0]) << 16) | (channel(rgb[1]) << 8) | channel(rgb[2])
}

fn transform_direction(transform: &Transform, direction: [f32; 3]) -> [f32; 3] {
    let transformed = transform.transform_point([direction[0], direction[1], direction[2], 0.0]);
    normalize([transformed[0], transformed[1], transformed[2]])
}

fn transform_normal(transform: &Transform, normal: [f32; 3]) -> [f32; 3] {
    let Some(inverse) = transform.invert() else {
        return [0.0; 3];
    };
    normalize([
        inverse.m[0] * normal[0] + inverse.m[4] * normal[1] + inverse.m[8] * normal[2],
        inverse.m[1] * normal[0] + inverse.m[5] * normal[1] + inverse.m[9] * normal[2],
        inverse.m[2] * normal[0] + inverse.m[6] * normal[1] + inverse.m[10] * normal[2],
    ])
}

fn add(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [left[0] + right[0], left[1] + right[1], left[2] + right[2]]
}

fn sub(left: [f32; 3], right: [f32; 3]) -> [f32; 3] {
    [left[0] - right[0], left[1] - right[1], left[2] - right[2]]
}

fn scale(vector: [f32; 3], scalar: f32) -> [f32; 3] {
    [vector[0] * scalar, vector[1] * scalar, vector[2] * scalar]
}

fn dot(left: [f32; 3], right: [f32; 3]) -> f32 {
    left[0] * right[0] + left[1] * right[1] + left[2] * right[2]
}

fn length(vector: [f32; 3]) -> f32 {
    dot(vector, vector).sqrt()
}

fn normalize(vector: [f32; 3]) -> [f32; 3] {
    let magnitude = length(vector);
    if magnitude > f32::EPSILON {
        scale(vector, 1.0 / magnitude)
    } else {
        [0.0; 3]
    }
}

/// The raster state one submesh draws under.
///
/// **Render flag 1 is `CULL_NONE`**, per the corpus guard -- it is not a
/// separate boolean, and the appearance's `PolygonMode` is where the game
/// recorded it. Blending is only the default or `ALPHA_ADD`; depth test and
/// depth write are separable.
pub fn raster_state_for(scene: &Scene, node: NodeId, submesh: usize) -> RasterState {
    let mut state = RasterState::default();
    let Some(appearance_id) = scene.mesh_appearance(node, submesh) else {
        return state;
    };
    let appearance = scene.appearance(appearance_id);

    if let Some(polygon) = appearance.polygon_mode {
        let polygon = scene.polygon_mode(polygon);
        state.cull_back_faces = polygon.culling == stalker_me::m3g::polygon::CULL_BACK;
    }
    if let Some(compositing) = appearance.compositing_mode {
        let compositing = scene.compositing_mode(compositing);
        // `CompositingMode.blending` carries the raw JSR-184 constant, and each
        // one keeps its own equation: `ALPHA` (64) is what cuts the foliage
        // out, `ALPHA_ADD` (65) modulates the source by its own alpha before
        // adding, and `REPLACE` (68) is the default. `MODULATE` and
        // `MODULATE_X2` are not reached by this corpus and are **not** given a
        // visual fallback -- they fall to the JSR-184 default rather than being
        // guessed at, and would show up as a flat surface rather than as
        // something plausible.
        state.blend = match compositing.blending {
            blending::ALPHA => BlendMode::Alpha,
            blending::ALPHA_ADD => BlendMode::AlphaAdd,
            _ => BlendMode::Replace,
        };
        state.depth_test = compositing.depth_test_enabled;
        state.depth_write = compositing.depth_write_enabled;
        state.alpha_threshold = (compositing.alpha_threshold.clamp(0.0, 1.0) * 255.0).round() as u8;
    }
    state
}

/// The `Texture2D` one submesh draws with, from texturing unit 0.
///
/// JSR-184 exposes two units and the recovered loaders only ever set unit 0;
/// unit 1 is left alone rather than being folded in here, so a build that did
/// use it would show up as untextured rather than as silently wrong.
pub fn texture_for(scene: &Scene, node: NodeId, submesh: usize) -> Option<Texture2dId> {
    let appearance = scene.mesh_appearance(node, submesh)?;
    scene.appearance(appearance).textures[0]
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_me::m3g::polygon;

    /// Builds a one-triangle mesh at the origin, in the shape the M3G loader
    /// produces: 16-bit components with a scale and bias.
    fn triangle_scene() -> (Scene, NodeId) {
        let mut scene = Scene::new();
        let world = scene.create(NodeKind::World);

        let array = scene.create_vertex_array(3, 3, 2);
        scene.vertex_array_mut(array).components = vec![0, 0, 0, 10, 0, 0, 0, 10, 0];
        let buffer = scene.create_vertex_buffer();
        scene.vertex_buffer_mut(buffer).positions = Some(stalker_me::m3g::VertexAttribute {
            array,
            scale: 0.1,
            bias: [1.0, 2.0, 3.0],
        });
        let indices = scene.create_triangle_strip_array(vec![0, 1, 2], vec![3]);
        let mesh = scene.create_mesh(buffer, &[Some(indices)], &[None]);
        scene.add_child(world, mesh);
        (scene, world)
    }

    /// A front-facing triangle with +Z normals and a real `Material`.
    ///
    /// Keeping this separate from `triangle_scene` is important: a null
    /// Material disables lighting in JSR-184, so retrofitting a material onto
    /// the older geometry tests would silently change what those tests prove.
    fn lit_triangle_scene() -> (Scene, NodeId, NodeId) {
        let mut scene = Scene::new();
        let world = scene.create(NodeKind::World);

        let positions = scene.create_vertex_array(3, 3, 2);
        scene.vertex_array_mut(positions).components = vec![-1, -1, 0, 1, -1, 0, -1, 1, 0];
        let normals = scene.create_vertex_array(3, 3, 1);
        scene.vertex_array_mut(normals).components = vec![0, 0, 127, 0, 0, 127, 0, 0, 127];
        let buffer = scene.create_vertex_buffer();
        scene.vertex_buffer_mut(buffer).positions = Some(stalker_me::m3g::VertexAttribute {
            array: positions,
            scale: 1.0,
            bias: [0.0; 3],
        });
        scene.vertex_buffer_mut(buffer).normals = Some(normals);
        scene.vertex_buffer_mut(buffer).default_color = 0xFFFF_FFFFu32 as i32;

        let material = scene.create_material();
        let appearance = scene.create_appearance();
        scene.appearance_mut(appearance).material = Some(material);
        let indices = scene.create_triangle_strip_array(vec![0, 1, 2], vec![3]);
        let mesh = scene.create_mesh(buffer, &[Some(indices)], &[Some(appearance)]);
        scene.add_child(world, mesh);
        (scene, world, mesh)
    }

    fn add_light(scene: &mut Scene, world: NodeId, mode: u8) -> NodeId {
        let light = scene.create(NodeKind::Light);
        scene.get_mut(light).light_mode = mode;
        scene.add_child(world, light);
        light
    }

    fn first_triangle_color(scene: &Scene, world: NodeId) -> u32 {
        let geometry = collect(scene, world, &Transform::identity(), None);
        assert_eq!(geometry.triangles(), 1);
        let triangle = geometry.batches[0].triangles[0];
        assert!(triangle
            .iter()
            .all(|corner| corner.argb == triangle[0].argb));
        triangle[0].argb
    }

    /// The scale and bias are both applied. Dropping either is the classic way
    /// a level collapses to one coordinate.
    #[test]
    fn positions_decode_through_scale_and_bias() {
        let (scene, world) = triangle_scene();
        let geometry = collect(&scene, world, &Transform::identity(), None);
        assert_eq!(geometry.triangles(), 1);
        let corners = geometry.batches[0].triangles[0];
        // vertex 0 is (0,0,0) * 0.1 + (1,2,3)
        assert_eq!(&corners[0].position[..3], &[1.0, 2.0, 3.0]);
        // vertex 1 is (10,0,0) * 0.1 + bias
        assert_eq!(&corners[1].position[..3], &[2.0, 2.0, 3.0]);
        assert_eq!(&corners[2].position[..3], &[1.0, 3.0, 3.0]);
    }

    /// A parent group's transform composes onto its children.
    #[test]
    fn parent_transforms_compose() {
        let (mut scene, world) = triangle_scene();
        let mesh = scene.get(world).children[0];
        let group = scene.create(NodeKind::Group);
        scene.remove_child(world, mesh);
        scene.add_child(world, group);
        scene.add_child(group, mesh);
        scene.set_translation(group, 100.0, 0.0, 0.0);

        let geometry = collect(&scene, world, &Transform::identity(), None);
        assert_eq!(geometry.batches[0].triangles[0][0].position[0], 101.0);
    }

    /// An ambient light multiplies only the material's ambient colour. The
    /// default ambient is 0x333333, so half-intensity red is 0x1A0000 after
    /// 8-bit rounding; diffuse does not leak into the result.
    #[test]
    fn ambient_lights_use_the_material_ambient_color() {
        let (mut scene, world, _) = lit_triangle_scene();
        let light = add_light(&mut scene, world, light_mode::AMBIENT);
        scene.get_mut(light).light_color = [1.0, 0.0, 0.0];
        scene.get_mut(light).light_intensity = 0.5;

        assert_eq!(first_triangle_color(&scene, world), 0xFF1A_0000);
    }

    /// A directional light's local -Z axis points *from* the light. The vector
    /// from the surface toward that light is therefore +Z, exactly aligned
    /// with this triangle's normals and the default 0xCCCCCC diffuse colour.
    #[test]
    fn directional_lights_use_the_transformed_negative_z_axis() {
        let (mut scene, world, _) = lit_triangle_scene();
        add_light(&mut scene, world, light_mode::DIRECTIONAL);

        assert_eq!(first_triangle_color(&scene, world), 0xFFCC_CCCC);
    }

    /// Direction follows the light node's full parent-composed transform; it
    /// is not a permanently hard-coded world -Z vector.
    #[test]
    fn directional_light_orientation_reaches_shading() {
        let (mut scene, world, _) = lit_triangle_scene();
        let light = add_light(&mut scene, world, light_mode::DIRECTIONAL);
        scene.set_orientation(light, 180.0, 0.0, 1.0, 0.0);

        assert_eq!(first_triangle_color(&scene, world), 0xFF00_0000);
    }

    /// `Object3D.animate` publishes evaluated light properties separately
    /// from their authored values. Rendering must prefer that evaluated pose.
    #[test]
    fn animated_light_color_and_intensity_reach_shading() {
        let (mut scene, world, _) = lit_triangle_scene();
        let light = add_light(&mut scene, world, light_mode::AMBIENT);
        scene.get_mut(light).light_color = [0.0, 0.0, 1.0];
        scene.get_mut(light).light_intensity = 1.0;
        scene.get_mut(light).animated_light_color = Some([1.0, 0.0, 0.0]);
        scene.get_mut(light).animated_light_intensity = Some(0.5);

        assert_eq!(first_triangle_color(&scene, world), 0xFF1A_0000);
    }

    /// A null Material is the lighting-off switch. Vertex/default colour must
    /// pass through even when retained lights are present.
    #[test]
    fn a_null_material_leaves_vertex_color_unlit() {
        let (mut scene, world) = triangle_scene();
        let mesh = scene.get(world).children[0];
        let buffer = scene.get(mesh).vertex_buffer.expect("triangle buffer");
        scene.vertex_buffer_mut(buffer).default_color = 0x7F12_3456;
        let light = add_light(&mut scene, world, light_mode::AMBIENT);
        scene.get_mut(light).light_color = [1.0, 0.0, 0.0];

        assert_eq!(first_triangle_color(&scene, world), 0x7F12_3456);
    }

    /// `Node.scope` is not inert file metadata: a light affects a mesh only
    /// when their bit masks intersect.
    #[test]
    fn light_and_mesh_scopes_must_intersect() {
        let (mut scene, world, mesh) = lit_triangle_scene();
        let light = add_light(&mut scene, world, light_mode::DIRECTIONAL);
        scene.get_mut(mesh).scope = 0b0001;
        scene.get_mut(light).scope = 0b0010;
        assert_eq!(first_triangle_color(&scene, world), 0xFF00_0000);

        scene.get_mut(light).scope = 0b0101;
        assert_eq!(first_triangle_color(&scene, world), 0xFFCC_CCCC);
    }

    /// Camera visibility uses the same intersection rule, but is independent
    /// of the light relation and of the scene hierarchy.
    #[test]
    fn camera_and_mesh_scopes_must_intersect() {
        let (mut scene, world, mesh) = lit_triangle_scene();
        scene.get_mut(mesh).scope = 0b0010;
        let hidden = collect_with_camera_scope(&scene, world, &Transform::identity(), None, 0b0001);
        assert_eq!(hidden.triangles(), 0);
        assert_eq!(hidden.camera_scope_culled_meshes, 1);
        assert_eq!(hidden.hidden_meshes, 0, "scope culling is not disabling");

        let visible =
            collect_with_camera_scope(&scene, world, &Transform::identity(), None, 0b0110);
        assert_eq!(visible.triangles(), 1);
        assert_eq!(visible.camera_scope_culled_meshes, 0);
    }

    /// The attenuation denominator is `constant + linear*d + quadratic*d²`.
    /// At distance 2 with `[1, 1, 0]`, default 0.8 diffuse becomes 0.8 / 3.
    #[test]
    fn omni_lights_apply_distance_attenuation() {
        let lighting = MaterialLighting {
            material: Some(Material::default()),
            two_sided: false,
            flat: false,
            local_camera: false,
        };
        let light = LiveLight {
            scope: u32::MAX,
            mode: light_mode::OMNI,
            position: [0.0, 0.0, 2.0],
            direction: [0.0, 0.0, -1.0],
            color: [1.0; 3],
            intensity: 1.0,
            attenuation: [1.0, 1.0, 0.0],
            spot_cosine: -1.0,
            spot_exponent: 0.0,
        };
        let context = LightingContext {
            lights: std::slice::from_ref(&light),
            camera_scope: u32::MAX,
            camera_position: None,
            camera_positive_z: [0.0, 0.0, 1.0],
        };

        assert_eq!(
            shade_vertex(
                &lighting,
                &context,
                u32::MAX,
                [0.0; 3],
                [0.0, 0.0, 1.0],
                0xFFFF_FFFF,
                false,
            ),
            0xFF44_4444
        );
    }

    /// Vertex color tracking replaces both ambient and diffuse material RGB,
    /// and supplies the final diffuse alpha.
    #[test]
    fn vertex_color_tracking_replaces_material_color_and_alpha() {
        let material = Material {
            vertex_color_tracking_enabled: true,
            ..Material::default()
        };
        let lighting = MaterialLighting {
            material: Some(material),
            two_sided: false,
            flat: false,
            local_camera: false,
        };
        let light = LiveLight {
            scope: u32::MAX,
            mode: light_mode::AMBIENT,
            position: [0.0; 3],
            direction: [0.0, 0.0, -1.0],
            color: [1.0, 0.0, 0.0],
            intensity: 1.0,
            attenuation: [1.0, 0.0, 0.0],
            spot_cosine: -1.0,
            spot_exponent: 0.0,
        };
        let context = LightingContext {
            lights: std::slice::from_ref(&light),
            camera_scope: u32::MAX,
            camera_position: None,
            camera_positive_z: [0.0, 0.0, 1.0],
        };

        assert_eq!(
            shade_vertex(
                &lighting,
                &context,
                u32::MAX,
                [0.0; 3],
                [0.0, 0.0, 1.0],
                0x8010_2030,
                false,
            ),
            0x8010_0000
        );
    }

    /// Specular is black in the shipped corpus, but it is part of the loaded
    /// M3G contract. A synthetic material keeps that general path executable.
    #[test]
    fn a_non_black_specular_material_uses_the_viewer_vector() {
        let material = Material {
            diffuse_color: 0xFF00_0000u32 as i32,
            specular_color: 0x00FF_FFFF,
            shininess: 32.0,
            ..Material::default()
        };
        let lighting = MaterialLighting {
            material: Some(material),
            two_sided: false,
            flat: false,
            local_camera: false,
        };
        let light = LiveLight {
            scope: u32::MAX,
            mode: light_mode::DIRECTIONAL,
            position: [0.0; 3],
            direction: [0.0, 0.0, -1.0],
            color: [1.0; 3],
            intensity: 1.0,
            attenuation: [1.0, 0.0, 0.0],
            spot_cosine: -1.0,
            spot_exponent: 0.0,
        };
        let context = LightingContext {
            lights: std::slice::from_ref(&light),
            camera_scope: u32::MAX,
            camera_position: None,
            camera_positive_z: [0.0, 0.0, 1.0],
        };

        assert_eq!(
            shade_vertex(
                &lighting,
                &context,
                u32::MAX,
                [0.0; 3],
                [0.0, 0.0, 1.0],
                0xFFFF_FFFF,
                false,
            ),
            0xFFFF_FFFF
        );
    }

    /// A spotlight uses the angle between its transformed -Z direction and
    /// the ray from light to vertex. A vertex outside the cone receives no
    /// diffuse term even when it is otherwise facing the light.
    #[test]
    fn spotlights_reject_vertices_outside_the_cone() {
        let lighting = MaterialLighting {
            material: Some(Material::default()),
            two_sided: false,
            flat: false,
            local_camera: false,
        };
        let light = LiveLight {
            scope: u32::MAX,
            mode: light_mode::SPOT,
            position: [0.0, 0.0, 2.0],
            direction: [0.0, 0.0, -1.0],
            color: [1.0; 3],
            intensity: 1.0,
            attenuation: [1.0, 0.0, 0.0],
            spot_cosine: 30.0_f32.to_radians().cos(),
            spot_exponent: 0.0,
        };
        let context = LightingContext {
            lights: std::slice::from_ref(&light),
            camera_scope: u32::MAX,
            camera_position: None,
            camera_positive_z: [0.0, 0.0, 1.0],
        };
        let shade = |position, normal| {
            shade_vertex(
                &lighting,
                &context,
                u32::MAX,
                position,
                normal,
                0xFFFF_FFFF,
                false,
            )
        };

        assert_eq!(shade([0.0; 3], [0.0, 0.0, 1.0]), 0xFFCC_CCCC);
        assert_eq!(
            shade([2.0, 0.0, 0.0], normalize([-2.0, 0.0, 2.0])),
            0xFF00_0000
        );
    }

    /// Two-sided lighting reverses the normal for a retained back face. With
    /// CULL_NONE, this is observably different from merely disabling culling.
    #[test]
    fn two_sided_lighting_reverses_back_face_normals() {
        let (mut scene, world, mesh) = lit_triangle_scene();
        let light = add_light(&mut scene, world, light_mode::DIRECTIONAL);
        let appearance = scene.mesh_appearance(mesh, 0).expect("appearance");
        let polygon_mode = scene.create_polygon_mode();
        scene.polygon_mode_mut(polygon_mode).culling = polygon::CULL_NONE;
        scene.appearance_mut(appearance).polygon_mode = Some(polygon_mode);

        let reversed = scene.create_triangle_strip_array(vec![0, 2, 1], vec![3]);
        scene.get_mut(mesh).submeshes[0].index_buffer = Some(reversed);
        assert_eq!(first_triangle_color(&scene, world), 0xFFCC_CCCC);

        scene
            .polygon_mode_mut(polygon_mode)
            .two_sided_lighting_enabled = true;
        assert_eq!(first_triangle_color(&scene, world), 0xFF00_0000);

        // Keep the handle live through both collections: the light is the
        // evidence source, not an accidentally empty scene.
        assert_eq!(scene.get(light).kind, NodeKind::Light);
    }

    /// Flat shading takes the third (provoking) vertex's lit colour, while
    /// smooth shading retains each vertex result for Gouraud interpolation.
    #[test]
    fn flat_shading_uses_the_third_vertex() {
        let (mut scene, world, mesh) = lit_triangle_scene();
        add_light(&mut scene, world, light_mode::DIRECTIONAL);
        let buffer = scene.get(mesh).vertex_buffer.expect("buffer");
        let normals = scene.vertex_buffer(buffer).normals.expect("normals");
        scene.vertex_array_mut(normals).components = vec![0, 0, 127, 0, 0, 127, 0, 0, -127];

        let smooth = collect(&scene, world, &Transform::identity(), None);
        let colors = smooth.batches[0].triangles[0].map(|corner| corner.argb);
        assert_eq!(colors, [0xFFCC_CCCC, 0xFFCC_CCCC, 0xFF00_0000]);

        let appearance = scene.mesh_appearance(mesh, 0).expect("appearance");
        let polygon_mode = scene.create_polygon_mode();
        scene.polygon_mode_mut(polygon_mode).shading = polygon::SHADE_FLAT;
        scene.appearance_mut(appearance).polygon_mode = Some(polygon_mode);
        assert_eq!(first_triangle_color(&scene, world), 0xFF00_0000);
    }

    /// `setRenderingEnable(false)` hides the node and its whole subtree, and
    /// the walk reports it rather than quietly returning fewer triangles.
    #[test]
    fn a_disabled_node_hides_its_subtree() {
        let (mut scene, world) = triangle_scene();
        let mesh = scene.get(world).children[0];
        scene.set_rendering_enable(mesh, false);

        let geometry = collect(&scene, world, &Transform::identity(), None);
        assert_eq!(geometry.triangles(), 0);
        assert_eq!(geometry.hidden_meshes, 1);
        assert_eq!(geometry.unresolved_meshes, 0, "hidden is not unresolved");
    }

    /// A strip longer than three vertices becomes several triangles with the
    /// odd ones' winding reversed, which is what JSR-184 specifies. The corpus
    /// only ships length 3, so this guards the general path.
    #[test]
    fn long_strips_alternate_winding() {
        let mut scene = Scene::new();
        let world = scene.create(NodeKind::World);
        let array = scene.create_vertex_array(4, 3, 2);
        scene.vertex_array_mut(array).components = vec![0, 0, 0, 1, 0, 0, 0, 1, 0, 1, 1, 0];
        let buffer = scene.create_vertex_buffer();
        scene.vertex_buffer_mut(buffer).positions = Some(stalker_me::m3g::VertexAttribute {
            array,
            scale: 1.0,
            bias: [0.0; 3],
        });
        let indices = scene.create_triangle_strip_array(vec![0, 1, 2, 3], vec![4]);
        let mesh = scene.create_mesh(buffer, &[Some(indices)], &[None]);
        scene.add_child(world, mesh);

        let geometry = collect(&scene, world, &Transform::identity(), None);
        assert_eq!(geometry.triangles(), 2, "a 4-strip is two triangles");
        let first = geometry.batches[0].triangles[0];
        let second = geometry.batches[0].triangles[1];
        // The second triangle starts from the swapped pair.
        assert_eq!(first[0].position[..3], [0.0, 0.0, 0.0]);
        assert_eq!(second[0].position[..3], [0.0, 1.0, 0.0]);
        assert_eq!(second[1].position[..3], [1.0, 0.0, 0.0]);
    }

    /// Render flag 1 is `CULL_NONE`, read off the appearance's `PolygonMode`.
    #[test]
    fn cull_none_comes_from_the_polygon_mode() {
        let (mut scene, world) = triangle_scene();
        let mesh = scene.get(world).children[0];

        let appearance = scene.create_appearance();
        let polygon = scene.create_polygon_mode();
        scene.polygon_mode_mut(polygon).culling = polygon::CULL_NONE;
        scene.appearance_mut(appearance).polygon_mode = Some(polygon);
        scene
            .set_mesh_appearance(mesh, 0, Some(appearance))
            .unwrap();

        assert!(!raster_state_for(&scene, mesh, 0).cull_back_faces);

        scene.polygon_mode_mut(polygon).culling = polygon::CULL_BACK;
        assert!(raster_state_for(&scene, mesh, 0).cull_back_faces);
    }

    /// An empty scene produces nothing and reports nothing missing, so a real
    /// hole in the load path stays distinguishable from an empty room.
    #[test]
    fn an_empty_scene_is_not_an_unresolved_one() {
        let mut scene = Scene::new();
        let world = scene.create(NodeKind::World);
        let geometry = collect(&scene, world, &Transform::identity(), None);
        assert_eq!(geometry.triangles(), 0);
        assert_eq!(geometry.unresolved_meshes, 0);
        assert_eq!(geometry.hidden_meshes, 0);
    }
}
