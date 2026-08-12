//! Transliterated from `java/src/main/java/defpackage/Z1MeshLoader.java`
//! (original `ac.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! This is the **game's own** Z1 reader, not the analysis one.
//! `stalker_formats::z1` decodes the container for the catalog and the museum;
//! this reproduces what the MIDlet does with the same bytes, including the
//! parts an analysis parser has no reason to have -- the 100-entry texture
//! cache with its two-phase reuse marking, the `Sprite3D` factory with its two
//! negative sentinel selectors, and the last-sprite dimensions the animated
//! fire sheet reads back out. Both must stay; `tests/z1_parser_agreement.rs`
//! asserts they decode all 63 corpus meshes identically.

use crate::world_runtime::Runtime;
use crate::world_state::World;
use stalker_jvm::math::{i2b, i2s, iadd, imul};
use stalker_jvm::{java_array_len, DataInputStream, JavaError, JavaResult};
use stalker_me::m3g::resources::{
    blending, image_format, material_target, polygon, texture as texture_const, IndexBufferId,
    Texture2dId, VertexArrayId, VertexAttribute, VertexBufferId,
};
use stalker_me::m3g::NodeId;

/// `Z1Format`'s compiled-in constants.
pub mod z1_format {
    /// The N70/E61 cache size. The 6630 ships 50; that is device policy.
    pub const TEXTURE_CACHE_CAPACITY: i32 = 100;
    pub const COMPONENTS_PER_VECTOR: i32 = 3;
    pub const VERTICES_PER_TRIANGLE: i32 = 3;
    pub const VERTEX_COMPONENT_BYTES: i32 = 2;
    /// The blood decal sprite selector.
    pub const SPRITE_BLOOD: i32 = -100;
    /// The muzzle-flash sprite selector.
    pub const SPRITE_MUZZLE_FLASH: i32 = -101;
    /// Selectors greater than this index the object registry.
    pub const SPRITE_SENTINEL_MAX: i32 = -100;
}

/// `Z1MeshLoader`'s static fields, in declaration order.
///
/// Every one is a JVM default at class load; the `static { }` block at
/// `Z1MeshLoader.java:378` allocates one three-element `float[]` and discards
/// it, so it assigns nothing.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Z1MeshLoaderState {
    pub position_vertex_array: Option<VertexArrayId>,
    pub normal_vertex_array: Option<VertexArrayId>,
    pub vertex_buffer: Option<VertexBufferId>,
    pub submesh_index_buffers: Option<Vec<Option<IndexBufferId>>>,
    pub source_position_count: i16,
    pub source_positions: Option<Vec<i16>>,
    pub source_normals: Option<Vec<i16>>,
    pub source_tex_coords: Option<Vec<i16>>,
    pub submesh_vertex_indices_scratch: Option<Vec<i32>>,
    /// Each Java array is independently `null` until its assignment in
    /// `initializeTextureCache`; keeping three Options preserves that exact
    /// partial-initialization state without a derived allocation flag.
    pub texture_cache: Option<Vec<Option<Texture2dId>>>,
    pub texture_cache_names: Option<Vec<Option<String>>>,
    pub texture_cache_insertion_index: i8,
    pub texture_cache_entry_reused: Option<Vec<bool>>,
    pub last_sprite_width: i32,
    pub last_sprite_height: i32,
}

impl Z1MeshLoaderState {
    /// `Z1MeshLoader.<clinit>`.
    ///
    /// `static { float[] originVector = {0.0f, 0.0f, 0.0f}; }` --
    /// `Z1MeshLoader.java:378`. Preserved defect: allocated and discarded.
    pub fn class_init() -> Self {
        let _origin_vector: [f32; 3] = [0.0, 0.0, 0.0];
        Self::default()
    }
}

/// `Z1MeshLoader()` -- the implicit public constructor only invokes
/// `Object.<init>` and owns no instance fields. Production never instantiates
/// this all-static utility class, but the executable bytecode body is retained
/// explicitly rather than disappearing from the port.
pub fn construct_object() {}

/// `finishTextureCachePass()`.
///
/// Drops every slot this pass did not mark as reused, then resets the
/// insertion cursor **without** clearing the reuse marks -- so the next pass
/// starts with whatever the previous one set. `loadLocation` is the only
/// caller, and on a cold start it runs `initializeTextureCache` first, which is
/// where the marks are actually zeroed.
pub fn finish_texture_cache_pass(state: &mut Z1MeshLoaderState) -> JavaResult<()> {
    let mut scan: i8 = 0;
    loop {
        let cache_slot = scan;
        if cache_slot as i32 >= z1_format::TEXTURE_CACHE_CAPACITY {
            // System.gc()
            state.texture_cache_insertion_index = 0;
            return Ok(());
        }
        let slot = cache_slot as usize;
        let reused_entries = state
            .texture_cache_entry_reused
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        let reused = *reused_entries
            .get(slot)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: cache_slot as i32,
                length: reused_entries.len() as i32,
            })?;
        if !reused {
            let cache = state.texture_cache.as_mut().ok_or(JavaError::NullPointer)?;
            let cache_length = cache.len() as i32;
            *cache
                .get_mut(slot)
                .ok_or(JavaError::ArrayIndexOutOfBounds {
                    index: cache_slot as i32,
                    length: cache_length,
                })? = None;
            let names = state
                .texture_cache_names
                .as_mut()
                .ok_or(JavaError::NullPointer)?;
            let names_length = names.len() as i32;
            *names
                .get_mut(slot)
                .ok_or(JavaError::ArrayIndexOutOfBounds {
                    index: cache_slot as i32,
                    length: names_length,
                })? = Some(String::new());
        }
        scan = i2b(iadd(cache_slot as i32, 1));
    }
}

/// `initializeTextureCache()`.
pub fn initialize_texture_cache(state: &mut Z1MeshLoaderState) {
    state.texture_cache_insertion_index = 0;
    let capacity = z1_format::TEXTURE_CACHE_CAPACITY as usize;
    state.texture_cache_entry_reused = Some(vec![false; capacity]);
    state.texture_cache = Some(vec![None; capacity]);
    state.texture_cache_names = Some(vec![None; capacity]);
    // System.gc()
}

/// `findTextureCacheEntry(String)`.
///
/// The empty string never matches, because a freed slot is set to `""` rather
/// than `null` -- so blanking a slot also makes it unfindable while leaving it
/// addressable.
fn find_texture_cache_entry(state: &Z1MeshLoaderState, texture_name: &str) -> JavaResult<i8> {
    let mut scan_slot: i8 = 0;
    loop {
        let slot = scan_slot;
        if slot as i32 >= z1_format::TEXTURE_CACHE_CAPACITY {
            return Ok(-1);
        }
        // `textureName.equals(null)` is false, not a throw.
        let names = state
            .texture_cache_names
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        let cached = names
            .get(slot as usize)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: slot as i32,
                length: names.len() as i32,
            })?
            .as_deref();
        if cached == Some(texture_name) && !texture_name.is_empty() {
            return Ok(slot);
        }
        scan_slot = i2b(iadd(slot as i32, 1));
    }
}

/// `loadZ1Mesh(String)`.
///
/// Returns the `Mesh` node. Declared `throws IOException`; a missing resource
/// is a `NullPointerException` on the first read, because the original wraps
/// `getResourceAsStream`'s result without a null check. Either way the caller
/// -- `World.createRuntimeObject` -- catches it.
///
/// The mesh comes back scaled to `0.1` on all three axes; every caller then
/// multiplies that by the registry scale.
// The index loops below walk the Java arrays by index because the source and
// destination arrays are different lengths and the index itself is the value
// being decoded; rewriting them as iterators would change which array bounds
// the read is checked against.
#[allow(clippy::needless_range_loop)]
pub fn load_z1_mesh(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    resource_path: &str,
) -> JavaResult<NodeId> {
    let data = runtime
        .resources
        .open(resource_path)
        .ok_or(JavaError::NullPointer)?
        .to_vec();
    let mut input = DataInputStream::new(&data);

    input.read_int()?;
    let bounds_milli_x = input.read_int()?;
    let bounds_milli_y = input.read_int()?;
    let bounds_milli_z = input.read_int()?;
    let material_count = input.read_byte()? as i32;
    let material_count_usize = java_array_len(material_count)?;
    let mut material_texture_names: Vec<String> = vec![String::new(); material_count_usize];
    let mut material_alpha_threshold_percents: Vec<f32> = vec![0.0; material_count_usize];
    let mut material_blend_modes: Vec<i8> = vec![0; material_count_usize];
    let mut material_two_sided_flags: Vec<i8> = vec![0; material_count_usize];
    for material_index in 0..material_texture_names.len() {
        let name_length = input.read_byte()? as i32;
        let name_length_usize = java_array_len(name_length)?;
        let mut name_chars = String::with_capacity(name_length_usize);
        for _ in 0..name_length {
            // `(char) input.readByte()` sign-extends to int and then narrows to
            // a 16-bit char, so a byte above 0x7f becomes U+FFxx.
            let raw = input.read_byte()? as i32;
            name_chars.push(char::from_u32((raw as u32) & 0xFFFF).unwrap_or('\u{fffd}'));
        }
        material_texture_names[material_index] = name_chars;
        material_alpha_threshold_percents[material_index] = input.read_byte()? as f32;
        material_blend_modes[material_index] = input.read_byte()?;
        material_two_sided_flags[material_index] = input.read_byte()?;
    }

    runtime.z1.source_position_count = input.read_short()?;
    let position_component_count = imul(
        runtime.z1.source_position_count as i32,
        z1_format::COMPONENTS_PER_VECTOR,
    );
    runtime.z1.source_positions = Some(vec![0; java_array_len(position_component_count)?]);
    let source_position_length = runtime.z1.source_positions.as_ref().unwrap().len();
    for index in 0..source_position_length {
        runtime.z1.source_positions.as_mut().unwrap()[index] = input.read_byte()? as i16;
    }
    let normal_count = input.read_short()? as i32;
    let normal_component_count = imul(normal_count, z1_format::COMPONENTS_PER_VECTOR);
    runtime.z1.source_normals = Some(vec![0; java_array_len(normal_component_count)?]);
    let source_normal_length = runtime.z1.source_normals.as_ref().unwrap().len();
    for index in 0..source_normal_length {
        runtime.z1.source_normals.as_mut().unwrap()[index] = input.read_byte()? as i16;
    }

    let tex_coord_origin_u = input.read_int()?;
    let tex_coord_origin_v = input.read_int()?;
    let tex_coord_scale_micro = input.read_int()?;
    let tex_coord_count = input.read_short()? as i32;
    let tex_coord_component_count = imul(tex_coord_count, 2);
    runtime.z1.source_tex_coords = Some(vec![0; java_array_len(tex_coord_component_count)?]);
    let source_tex_coord_length = runtime.z1.source_tex_coords.as_ref().unwrap().len();
    for index in 0..source_tex_coord_length {
        runtime.z1.source_tex_coords.as_mut().unwrap()[index] = if index % 2 == 1 {
            i2s(iadd(input.read_unsigned_byte()?, tex_coord_origin_v))
        } else {
            i2s(iadd(input.read_unsigned_byte()?, tex_coord_origin_u))
        };
    }

    let triangle_count = input.read_short()? as i32;
    let vertex_slot_count = imul(triangle_count, z1_format::VERTICES_PER_TRIANGLE);
    let vertex_slots = java_array_len(vertex_slot_count)?;
    let mut triangle_position_indices: Vec<i32> = vec![0; vertex_slots];
    let mut triangle_normal_indices: Vec<i32> = vec![0; vertex_slots];
    let mut triangle_tex_coord_indices: Vec<i16> = vec![0; vertex_slots];
    let triangle_count_usize = java_array_len(triangle_count)?;
    let mut triangle_material_indices: Vec<i16> = vec![0; triangle_count_usize];
    // Named `triangleRenderFlags` in the canonical tree, but the analysis
    // parser calls the same byte `strip_length`, every corpus value is 3, and
    // it is handed straight to `TriangleStripArray` as a strip length --
    // which is what it has to be. Reported as a naming defect in the
    // preservation tree; the spelling is kept here for traceability.
    let mut triangle_render_flags: Vec<i8> = vec![0; triangle_count_usize];
    for triangle_index in 0..triangle_count_usize {
        triangle_material_indices[triangle_index] = input.read_byte()? as i16;
        triangle_render_flags[triangle_index] = input.read_byte()?;
    }
    for slot in 0..vertex_slots {
        triangle_position_indices[slot] = input.read_short()? as i32;
    }
    for slot in 0..vertex_slots {
        triangle_normal_indices[slot] = input.read_short()? as i32;
    }
    for slot in 0..vertex_slots {
        triangle_tex_coord_indices[slot] = input.read_short()?;
    }

    let expanded_length = imul(
        imul(triangle_count, z1_format::VERTICES_PER_TRIANGLE),
        z1_format::COMPONENTS_PER_VECTOR,
    );
    let expanded_length = java_array_len(expanded_length)?;
    let mut expanded_positions: Vec<i16> = vec![0; expanded_length];
    let mut expanded_normals: Vec<i16> = vec![0; expanded_length];
    for expanded_vertex_index in 0..vertex_slots {
        let source_position_index = triangle_position_indices[expanded_vertex_index];
        let source_normal_index = triangle_normal_indices[expanded_vertex_index];
        for component_index in 0..z1_format::COMPONENTS_PER_VECTOR as usize {
            let destination = expanded_vertex_index * 3 + component_index;
            let position_slot = iadd(imul(source_position_index, 3), component_index as i32);
            let normal_slot = iadd(imul(source_normal_index, 3), component_index as i32);
            let source_positions = runtime
                .z1
                .source_positions
                .as_ref()
                .ok_or(JavaError::NullPointer)?;
            expanded_positions[destination] = *source_positions.get(position_slot as usize).ok_or(
                JavaError::ArrayIndexOutOfBounds {
                    index: position_slot,
                    length: source_positions.len() as i32,
                },
            )?;
            let source_normals = runtime
                .z1
                .source_normals
                .as_ref()
                .ok_or(JavaError::NullPointer)?;
            expanded_normals[destination] = *source_normals.get(normal_slot as usize).ok_or(
                JavaError::ArrayIndexOutOfBounds {
                    index: normal_slot,
                    length: source_normals.len() as i32,
                },
            )?;
        }
    }

    // A `Vector` of boxed `Short`, trimmed to size before being copied out, so
    // `capacity()` is the element count and not the growth capacity.
    let mut tex_coord_values: Vec<i16> = Vec::new();
    for tex_coord_vertex_index in 0..vertex_slots {
        let tex_coord_index = triangle_tex_coord_indices[tex_coord_vertex_index] as i32;
        let first = imul(tex_coord_index, 2);
        let source_tex_coords = runtime
            .z1
            .source_tex_coords
            .as_ref()
            .ok_or(JavaError::NullPointer)?;
        tex_coord_values.push(*source_tex_coords.get(first as usize).ok_or(
            JavaError::ArrayIndexOutOfBounds {
                index: first,
                length: source_tex_coords.len() as i32,
            },
        )?);
        let second = iadd(first, 1);
        tex_coord_values.push(*source_tex_coords.get(second as usize).ok_or(
            JavaError::ArrayIndexOutOfBounds {
                index: second,
                length: source_tex_coords.len() as i32,
            },
        )?);
    }

    let vertex_count =
        (expanded_positions.len() / z1_format::COMPONENTS_PER_VECTOR as usize) as i32;
    runtime.z1.position_vertex_array = Some(world.scene.create_vertex_array(
        vertex_count,
        z1_format::COMPONENTS_PER_VECTOR,
        z1_format::VERTEX_COMPONENT_BYTES,
    ));
    runtime.z1.normal_vertex_array = Some(world.scene.create_vertex_array(
        vertex_count,
        z1_format::COMPONENTS_PER_VECTOR,
        z1_format::VERTEX_COMPONENT_BYTES,
    ));
    let tex_coords = tex_coord_values;
    let tex_coord_vertex_count = (tex_coords.len() / 2) as i32;
    let tex_coord_vertex_array = world
        .scene
        .create_vertex_array(tex_coord_vertex_count, 2, 2);
    world.scene.vertex_array_mut(tex_coord_vertex_array).set(
        0,
        tex_coord_vertex_count,
        &tex_coords,
    );
    let position_array = runtime.z1.position_vertex_array.expect("just created");
    let normal_array = runtime.z1.normal_vertex_array.expect("just created");
    world
        .scene
        .vertex_array_mut(position_array)
        .set(0, vertex_count, &expanded_positions);
    world
        .scene
        .vertex_array_mut(normal_array)
        .set(0, vertex_count, &expanded_normals);
    // input.close()

    let vertex_buffer = world.scene.create_vertex_buffer();
    runtime.z1.vertex_buffer = Some(vertex_buffer);
    // Z1MeshLoader.java:198 -- built from the header bounds and never read.
    // Preserved defect.
    let _unused_bounds_scale: [f32; 3] = [
        bounds_milli_x as f32 / 1000.0,
        bounds_milli_y as f32 / 1000.0,
        bounds_milli_z as f32 / 1000.0,
    ];
    {
        let buffer = world.scene.vertex_buffer_mut(vertex_buffer);
        buffer.positions = Some(VertexAttribute {
            array: position_array,
            scale: 1.0,
            bias: [0.0; 3],
        });
        buffer.normals = Some(normal_array);
        buffer.tex_coords[0] = Some(VertexAttribute {
            array: tex_coord_vertex_array,
            scale: tex_coord_scale_micro as f32 / 1_000_000.0,
            bias: [0.0; 3],
        });
    }

    // The Java static is assigned as soon as the array allocation succeeds,
    // before any submesh is built. Populate that same published array in
    // place so an exception leaves the same partial state behind.
    runtime.z1.submesh_index_buffers = Some(vec![None; material_count_usize]);
    let mut submesh_appearances = vec![None; material_count_usize];
    for submesh_index in 0..material_count_usize {
        let mut submesh_vertex_indices: Vec<i16> = Vec::new();
        let mut submesh_render_flags: Vec<i16> = Vec::new();
        let mut scan_triangle: i16 = 0;
        loop {
            let scan_triangle_index = scan_triangle;
            if scan_triangle_index as i32 >= triangle_count {
                break;
            }
            if submesh_index as i32
                == triangle_material_indices[scan_triangle_index as usize] as i32
            {
                let base = imul(scan_triangle_index as i32, z1_format::VERTICES_PER_TRIANGLE);
                submesh_vertex_indices.push(i2s(iadd(base, 0)));
                submesh_vertex_indices.push(i2s(iadd(base, 1)));
                submesh_vertex_indices.push(i2s(iadd(base, 2)));
                submesh_render_flags
                    .push(triangle_render_flags[scan_triangle_index as usize] as i16);
            }
            scan_triangle = i2s(iadd(scan_triangle_index as i32, 1));
        }
        runtime.z1.submesh_vertex_indices_scratch = Some(
            submesh_vertex_indices
                .iter()
                .map(|value| *value as i32)
                .collect(),
        );
        let submesh_render_flag_values: Vec<i32> = submesh_render_flags
            .iter()
            .map(|value| *value as i32)
            .collect();

        let appearance = world.scene.create_appearance();
        let compositing_mode = world.scene.create_compositing_mode();
        let material = world.scene.create_material();
        world.scene.appearance_mut(appearance).material = Some(material);
        if material_alpha_threshold_percents[submesh_index] == 0.0 {
            world
                .scene
                .set_material_color(material, material_target::EMISSIVE, 16_777_215);
        } else {
            world
                .scene
                .compositing_mode_mut(compositing_mode)
                .alpha_threshold = material_alpha_threshold_percents[submesh_index] / 100.0;
        }
        if material_blend_modes[submesh_index] != 0 {
            world.scene.compositing_mode_mut(compositing_mode).blending =
                material_blend_modes[submesh_index] as i32;
        }
        world.scene.appearance_mut(appearance).compositing_mode = Some(compositing_mode);
        submesh_appearances[submesh_index] = Some(appearance);
        let indices = runtime
            .z1
            .submesh_vertex_indices_scratch
            .as_ref()
            .ok_or(JavaError::NullPointer)?
            .clone();
        runtime.z1.submesh_index_buffers.as_mut().unwrap()[submesh_index] = Some(
            world
                .scene
                .create_triangle_strip_array(indices, submesh_render_flag_values),
        );
    }

    let submesh_index_buffers = runtime
        .z1
        .submesh_index_buffers
        .as_ref()
        .ok_or(JavaError::NullPointer)?;
    let mesh = world
        .scene
        .create_mesh(vertex_buffer, submesh_index_buffers, &submesh_appearances);

    // Guarded: a texture that fails to load leaves the remaining materials
    // untextured and the mesh otherwise intact.
    for texture_material_index in 0..material_count_usize {
        let material_texture_name = material_texture_names[texture_material_index].clone();
        if !material_texture_name.is_empty() {
            let texture = load_texture_2d(runtime, world, &material_texture_name);
            if let Some(appearance) = world.scene.mesh_appearance(mesh, texture_material_index) {
                world.scene.appearance_mut(appearance).textures[0] = texture;
            }
            // System.gc()
        }
    }

    let polygon_mode = world.scene.create_polygon_mode();
    world
        .scene
        .polygon_mode_mut(polygon_mode)
        .perspective_correction_enabled = true;
    // Flag 1 is JSR-184 CULL_NONE plus two-sided lighting, not a separate
    // boolean; the culling decision reads material 0 only.
    let first_two_sided_flag =
        *material_two_sided_flags
            .first()
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: 0,
                length: material_two_sided_flags.len() as i32,
            })?;
    let culling_mode = if first_two_sided_flag == 1 {
        polygon::CULL_NONE
    } else {
        polygon::CULL_BACK
    };
    world.scene.polygon_mode_mut(polygon_mode).culling = culling_mode;
    let mut two_sided_scan: i8 = 0;
    loop {
        let two_sided_scan_index = two_sided_scan;
        if two_sided_scan_index as i32 >= material_count {
            break;
        }
        if material_two_sided_flags[two_sided_scan_index as usize] == 1 {
            world
                .scene
                .polygon_mode_mut(polygon_mode)
                .two_sided_lighting_enabled = true;
            break;
        }
        two_sided_scan = i2b(iadd(two_sided_scan_index as i32, 1));
    }
    // One shared `PolygonMode` across every submesh, including the ones whose
    // own flag is 0.
    for polygon_mode_index in 0..material_count_usize {
        if let Some(appearance) = world.scene.mesh_appearance(mesh, polygon_mode_index) {
            world.scene.appearance_mut(appearance).polygon_mode = Some(polygon_mode);
        }
    }
    world.scene.set_scale(mesh, 0.1, 0.1, 0.1);
    Ok(mesh)
}

/// `loadTexture2D(String)`.
///
/// **Returns `texture`, not `result`.** The two track the same object until the
/// final `setFiltering` call, so on the exception path the method still hands
/// back a texture whose filtering was never set. Preserved.
pub fn load_texture_2d(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    texture_name: &str,
) -> Option<Texture2dId> {
    let mut texture: Option<Texture2dId> = None;
    let guarded = (|| -> JavaResult<Option<Texture2dId>> {
        let cache_slot = find_texture_cache_entry(&runtime.z1, texture_name)?;
        if cache_slot != -1 {
            let slot = cache_slot as usize;
            let cache = runtime
                .z1
                .texture_cache
                .as_ref()
                .ok_or(JavaError::NullPointer)?;
            let cached = *cache.get(slot).ok_or(JavaError::ArrayIndexOutOfBounds {
                index: cache_slot as i32,
                length: cache.len() as i32,
            })?;
            let reused = runtime
                .z1
                .texture_cache_entry_reused
                .as_mut()
                .ok_or(JavaError::NullPointer)?;
            let reused_length = reused.len() as i32;
            *reused
                .get_mut(slot)
                .ok_or(JavaError::ArrayIndexOutOfBounds {
                    index: cache_slot as i32,
                    length: reused_length,
                })? = true;
            return Ok(cached);
        }
        let path = format!("/{texture_name}");
        let image = runtime.create_image2d(&mut world.scene, image_format::RGBA, &path)?;
        let loaded = world.scene.create_texture2d(Some(image));
        // Java assigns the local before writing either cache array. If the
        // cursor is out of bounds, the catch still returns this unconfigured
        // texture rather than null.
        texture = Some(loaded);
        let insertion = runtime.z1.texture_cache_insertion_index;
        let slot = insertion as usize;
        let names = runtime
            .z1
            .texture_cache_names
            .as_mut()
            .ok_or(JavaError::NullPointer)?;
        let names_length = names.len() as i32;
        *names
            .get_mut(slot)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: insertion as i32,
                length: names_length,
            })? = Some(texture_name.to_string());
        let cache = runtime
            .z1
            .texture_cache
            .as_mut()
            .ok_or(JavaError::NullPointer)?;
        let cache_length = cache.len() as i32;
        *cache
            .get_mut(slot)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: insertion as i32,
                length: cache_length,
            })? = Some(loaded);
        runtime.z1.texture_cache_insertion_index = i2b(iadd(insertion as i32, 1));
        Ok(texture)
    })();
    match guarded {
        Ok(resolved) => {
            texture = resolved;
            let Some(id) = texture else {
                // `texture.setBlending(...)` on null throws and the catch block
                // swallows it; the null is still returned.
                runtime
                    .log
                    .push("Z1MeshLoader.loadTexture2D: NullPointerException".to_string());
                return None;
            };
            world.scene.texture2d_mut(id).blending = texture_const::FUNC_MODULATE;
            world.scene.texture2d_mut(id).blend_color = 0;
            // Z1 filtering is nearest, at the base level only.
            world.scene.texture2d_mut(id).level_filter = texture_const::FILTER_BASE_LEVEL;
            world.scene.texture2d_mut(id).image_filter = texture_const::FILTER_NEAREST;
        }
        Err(error) => {
            runtime
                .log
                .push(format!("Z1MeshLoader.loadTexture2D: {error:?}"));
        }
    }
    texture
}

/// `createSprite(int)`.
///
/// Three selector families: a registry object id, the blood decal `-100`, and
/// the muzzle flash `-101`. Only the muzzle flash bypasses the texture cache,
/// because its image comes from `Hud.muzzleFlashImage` rather than a named
/// resource -- and its blank name could never match a cache entry anyway.
pub fn create_sprite(
    runtime: &mut Runtime<'_>,
    world: &mut World,
    sprite_selector: i32,
    muzzle_flash_image: Option<&crate::hud::HudImage>,
) -> JavaResult<NodeId> {
    let mut image = None;
    let mut texture: Option<Texture2dId> = None;
    let mut texture_name = if sprite_selector > z1_format::SPRITE_SENTINEL_MAX {
        world
            .object_texture_paths
            .get(sprite_selector as usize)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: sprite_selector,
                length: world.object_texture_paths.len() as i32,
            })?
            .clone()
            .ok_or(JavaError::NullPointer)?
    } else {
        "blood.png".to_string()
    };
    if sprite_selector == z1_format::SPRITE_MUZZLE_FLASH {
        texture_name = String::new();
    }
    // This lookup is outside `createSprite`'s inner try/catch in Java, so an
    // uninitialized cache propagates to the caller.
    let cache_slot = find_texture_cache_entry(&runtime.z1, &texture_name)?;

    let guarded = (|| -> JavaResult<()> {
        if cache_slot != -1 {
            let slot = cache_slot as usize;
            let cache = runtime
                .z1
                .texture_cache
                .as_ref()
                .ok_or(JavaError::NullPointer)?;
            let cached_texture = *cache.get(slot).ok_or(JavaError::ArrayIndexOutOfBounds {
                index: cache_slot as i32,
                length: cache.len() as i32,
            })?;
            texture = cached_texture;
            // `cachedTexture.getImage()` dereferences before the reused
            // flag assignment. A null texture therefore throws here and
            // does not mark the slot.
            let cached_texture = cached_texture.ok_or(JavaError::NullPointer)?;
            image = world.scene.texture2d(cached_texture).image;
            let reused = runtime
                .z1
                .texture_cache_entry_reused
                .as_mut()
                .ok_or(JavaError::NullPointer)?;
            let reused_length = reused.len() as i32;
            *reused
                .get_mut(slot)
                .ok_or(JavaError::ArrayIndexOutOfBounds {
                    index: cache_slot as i32,
                    length: reused_length,
                })? = true;
        } else if sprite_selector == z1_format::SPRITE_MUZZLE_FLASH {
            let muzzle = muzzle_flash_image.ok_or(JavaError::NullPointer)?;
            image = Some(world.scene.create_image2d(
                image_format::RGBA,
                &muzzle.label,
                muzzle.width,
                muzzle.height,
            ));
            texture = Some(world.scene.create_texture2d(image));
        } else {
            let path = format!("/{texture_name}");
            image = Some(runtime.create_image2d(&mut world.scene, image_format::RGBA, &path)?);
            let loaded = world.scene.create_texture2d(image);
            // As in `loadTexture2D`, the local survives a following cache
            // insertion failure and is used after the catch.
            texture = Some(loaded);
            let insertion = runtime.z1.texture_cache_insertion_index;
            let slot = insertion as usize;
            let names = runtime
                .z1
                .texture_cache_names
                .as_mut()
                .ok_or(JavaError::NullPointer)?;
            let names_length = names.len() as i32;
            *names
                .get_mut(slot)
                .ok_or(JavaError::ArrayIndexOutOfBounds {
                    index: insertion as i32,
                    length: names_length,
                })? = Some(texture_name.clone());
            let cache = runtime
                .z1
                .texture_cache
                .as_mut()
                .ok_or(JavaError::NullPointer)?;
            let cache_length = cache.len() as i32;
            *cache
                .get_mut(slot)
                .ok_or(JavaError::ArrayIndexOutOfBounds {
                    index: insertion as i32,
                    length: cache_length,
                })? = Some(loaded);
            runtime.z1.texture_cache_insertion_index = i2b(iadd(insertion as i32, 1));
        }
        Ok(())
    })();
    if let Err(error) = guarded {
        runtime
            .log
            .push(format!("Z1MeshLoader.createSprite: {error:?}"));
    }
    // Both the success and the failure path assign `resolvedTexture = texture`.
    let resolved_texture = texture;

    let compositing_mode = world.scene.create_compositing_mode();
    let blending_mode = if sprite_selector == z1_format::SPRITE_BLOOD {
        blending::ALPHA
    } else if sprite_selector == z1_format::SPRITE_MUZZLE_FLASH {
        blending::ALPHA_ADD
    } else {
        *world
            .object_render_modes
            .get(sprite_selector as usize)
            .ok_or(JavaError::ArrayIndexOutOfBounds {
                index: sprite_selector,
                length: world.object_render_modes.len() as i32,
            })? as i32
    };
    let alpha_threshold = if sprite_selector != z1_format::SPRITE_MUZZLE_FLASH {
        1.0
    } else {
        0.6
    };
    world.scene.compositing_mode_mut(compositing_mode).blending = blending_mode;
    world
        .scene
        .compositing_mode_mut(compositing_mode)
        .alpha_threshold = alpha_threshold;
    let appearance = world.scene.create_appearance();
    world.scene.appearance_mut(appearance).compositing_mode = Some(compositing_mode);
    world.scene.appearance_mut(appearance).textures[0] = resolved_texture;
    // `Sprite3D(true, image, appearance)` is outside the guarded texture-load
    // block; a failed load leaves `image == null` and the constructor throws.
    let sprite_image = image.ok_or(JavaError::NullPointer)?;
    let sprite = world
        .scene
        .create_sprite3d(true, Some(sprite_image), Some(appearance));
    if sprite_selector != z1_format::SPRITE_BLOOD {
        let width_texture =
            world.scene.appearance(appearance).textures[0].ok_or(JavaError::NullPointer)?;
        let width_image = world
            .scene
            .texture2d(width_texture)
            .image
            .ok_or(JavaError::NullPointer)?;
        runtime.z1.last_sprite_width = world.scene.image2d(width_image).width;
        // Java repeats Appearance.getTexture(0) and Texture2D.getImage()
        // after publishing the width; do not cache that first read across the
        // second static assignment.
        let height_texture =
            world.scene.appearance(appearance).textures[0].ok_or(JavaError::NullPointer)?;
        let height_image = world
            .scene
            .texture2d(height_texture)
            .image
            .ok_or(JavaError::NullPointer)?;
        runtime.z1.last_sprite_height = world.scene.image2d(height_image).height;
    }
    // System.gc()
    Ok(sprite)
}

/// `getLastSpriteWidth()`.
pub fn get_last_sprite_width(state: &Z1MeshLoaderState) -> i32 {
    state.last_sprite_width
}

/// `getLastSpriteHeight()`.
pub fn get_last_sprite_height(state: &Z1MeshLoaderState) -> i32 {
    state.last_sprite_height
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_empty_name_never_matches_a_cache_slot() {
        let mut state = Z1MeshLoaderState::class_init();
        initialize_texture_cache(&mut state);
        state.texture_cache_names.as_mut().unwrap()[0] = Some(String::new());
        assert_eq!(find_texture_cache_entry(&state, ""), Ok(-1));
        state.texture_cache_names.as_mut().unwrap()[3] = Some("wall.png".to_string());
        assert_eq!(find_texture_cache_entry(&state, "wall.png"), Ok(3));
        assert_eq!(find_texture_cache_entry(&state, "missing.png"), Ok(-1));
    }

    /// A null slot is not a throw: `String.equals(null)` is false.
    #[test]
    fn an_unset_slot_compares_false() {
        let mut state = Z1MeshLoaderState::class_init();
        initialize_texture_cache(&mut state);
        assert_eq!(find_texture_cache_entry(&state, "wall.png"), Ok(-1));
    }

    /// The pass drops unmarked slots and resets the cursor, but leaves the
    /// marks alone.
    #[test]
    fn finishing_a_pass_keeps_only_the_reused_slots() {
        let mut state = Z1MeshLoaderState::class_init();
        initialize_texture_cache(&mut state);
        state.texture_cache_names.as_mut().unwrap()[0] = Some("kept.png".to_string());
        state.texture_cache_names.as_mut().unwrap()[1] = Some("dropped.png".to_string());
        state.texture_cache_entry_reused.as_mut().unwrap()[0] = true;
        state.texture_cache_insertion_index = 2;
        finish_texture_cache_pass(&mut state).unwrap();
        assert_eq!(
            state.texture_cache_names.as_ref().unwrap()[0].as_deref(),
            Some("kept.png")
        );
        assert_eq!(
            state.texture_cache_names.as_ref().unwrap()[1].as_deref(),
            Some("")
        );
        assert_eq!(state.texture_cache_insertion_index, 0);
        assert!(
            state.texture_cache_entry_reused.as_ref().unwrap()[0],
            "marks are not cleared"
        );
    }
}
