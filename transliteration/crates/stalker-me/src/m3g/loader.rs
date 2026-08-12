//! `javax.microedition.m3g.Loader`.
//!
//! The recovered game calls `Loader.load(String)` in three places -- the
//! character template `/pers.m3g`, the per-object `Lights.m3g` light
//! containers, and the `ForestDecors.m3g` prop meshes -- and then pulls
//! individual nodes back out with `World.find(userID)`. That means the load
//! path cannot be exercised at all without a real container reader, so one
//! lives here in the device runtime, where JSR-184 puts it.
//!
//! **Scope.** Every object class the corpus contains that a `Mesh` needs in
//! order to draw is materialised into [`Scene`]'s arenas: `VertexArray`,
//! `VertexBuffer`, `TriangleStripArray`, `Appearance`, `Material`,
//! `CompositingMode`, `PolygonMode` and `Texture2D`, alongside the `Node`
//! subclasses `World`, `Group`, `Mesh`, `Light`, `Camera` and `Sprite3D`.
//! `AnimationController`, `AnimationTrack` and `KeyframeSequence` are
//! materialised too -- `Object3D.animate` evaluates them -- with keyframe
//! values dequantised at load exactly as `stalker-formats` does. `Background`
//! and `Fog` are framed and skipped; their object indices are still consumed
//! so that every reference stays aligned.
//!
//! **External references.** The corpus never stores an `Image2D` inline: a
//! `Texture2D` names a PNG through an `ExternalReference`, whose payload is a
//! NUL-terminated URI. A JSR-184 `Loader` resolves that by loading the named
//! file; `load(byte[], int)` has no resource handle, so the reference is
//! materialised as an `Image2D` carrying the URI as its label and zero
//! dimensions. The label is what the game and the renderers key a texture on.
//!
//! `stalker-formats::m3g` remains the analysis-side parser that decodes
//! everything, and it is deliberately a *second, independent* decoder rather
//! than a shared one: `tests/m3g_differential.rs` requires the two to agree on
//! every object of every corpus blob. One implementation used twice cannot
//! find the bug that two agreeing implementations can.
//!
//! `load` returns every decoded object in file order rather than only the
//! root-level ones. The recovered callers all do the same thing with the
//! result -- scan for the single `instanceof World` -- so the distinction is
//! not observable, and returning everything keeps the index numbering that the
//! internal references use.

use super::resources::{
    image_format, AnimationController, AnimationControllerId, AnimationTrack, AnimationTrackId,
    AppearanceId, CompositingModeId, Image2dId, IndexBufferId, Keyframe, KeyframeSequence,
    KeyframeSequenceId, MaterialId, PolygonModeId, Submesh, Texture2dId, VertexArrayId,
    VertexAttribute, VertexBufferId,
};
use super::{NodeId, NodeKind, Scene};
use flate2::read::ZlibDecoder;
use stalker_jvm::{JavaError, JavaResult};
use std::io::Read;

/// `\xABJSR184\xBB\r\n\x1A\n`.
pub const SIGNATURE: &[u8; 12] = b"\xABJSR184\xBB\r\n\x1A\n";

/// One entry of the `Object3D[]` a load returns.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadedObject {
    /// A `javax.microedition.m3g.World`. The only case the game tests for.
    World(NodeId),
    /// Some other `Node` subclass, materialised in the scene.
    Node(NodeId),
    /// An object this runtime frames but does not materialise as a node.
    Other,
}

impl LoadedObject {
    /// `instanceof javax.microedition.m3g.World`.
    pub fn as_world(self) -> Option<NodeId> {
        match self {
            Self::World(id) => Some(id),
            _ => None,
        }
    }
}

/// M3G object type ids, as the file format numbers them.
mod object_type {
    pub const HEADER: u8 = 0;
    pub const ANIMATION_CONTROLLER: u8 = 1;
    pub const ANIMATION_TRACK: u8 = 2;
    pub const APPEARANCE: u8 = 3;
    pub const CAMERA: u8 = 5;
    pub const COMPOSITING_MODE: u8 = 6;
    pub const POLYGON_MODE: u8 = 8;
    pub const GROUP: u8 = 9;
    pub const TRIANGLE_STRIP_ARRAY: u8 = 11;
    pub const LIGHT: u8 = 12;
    pub const MATERIAL: u8 = 13;
    pub const MESH: u8 = 14;
    pub const MORPHING_MESH: u8 = 15;
    pub const SKINNED_MESH: u8 = 16;
    pub const TEXTURE2D: u8 = 17;
    pub const SPRITE3D: u8 = 18;
    pub const KEYFRAME_SEQUENCE: u8 = 19;
    pub const VERTEX_ARRAY: u8 = 20;
    pub const VERTEX_BUFFER: u8 = 21;
    pub const WORLD: u8 = 22;
    pub const EXTERNAL_REFERENCE: u8 = 255;
}

/// A bounded little-endian cursor over one object's payload.
struct Cursor<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0 }
    }

    fn bytes(&mut self, count: usize) -> JavaResult<&'a [u8]> {
        let end = self.offset.checked_add(count).ok_or_else(overrun)?;
        let slice = self.data.get(self.offset..end).ok_or_else(overrun)?;
        self.offset = end;
        Ok(slice)
    }

    fn u8(&mut self) -> JavaResult<u8> {
        Ok(self.bytes(1)?[0])
    }

    fn boolean(&mut self) -> JavaResult<bool> {
        Ok(self.u8()? != 0)
    }

    fn u16(&mut self) -> JavaResult<u16> {
        let bytes = self.bytes(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }

    fn u32(&mut self) -> JavaResult<u32> {
        let bytes = self.bytes(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    fn float(&mut self) -> JavaResult<f32> {
        Ok(f32::from_bits(self.u32()?))
    }

    fn vec3(&mut self) -> JavaResult<[f32; 3]> {
        Ok([self.float()?, self.float()?, self.float()?])
    }

    /// `ColorRGB`: three bytes, packed the way `setColor(int)` takes them.
    fn color_rgb(&mut self) -> JavaResult<i32> {
        let bytes = self.bytes(3)?;
        Ok((i32::from(bytes[0]) << 16) | (i32::from(bytes[1]) << 8) | i32::from(bytes[2]))
    }

    /// `ColorRGBA`: four bytes stored red-first, packed as `0xAARRGGBB`.
    fn color_rgba(&mut self) -> JavaResult<i32> {
        let bytes = self.bytes(4)?;
        let packed = (u32::from(bytes[3]) << 24)
            | (u32::from(bytes[0]) << 16)
            | (u32::from(bytes[1]) << 8)
            | u32::from(bytes[2]);
        Ok(packed as i32)
    }

    /// A count-prefixed reference array; the values are object indices.
    fn references(&mut self) -> JavaResult<Vec<u32>> {
        let count = self.u32()? as usize;
        let mut out = Vec::with_capacity(count.min(4096));
        for _ in 0..count {
            out.push(self.u32()?);
        }
        Ok(out)
    }
}

fn overrun() -> JavaError {
    JavaError::Io("M3G object payload overran".to_string())
}

/// What one framed object turned into.
///
/// Object index `n` in the file is entry `n` of the table, so a reference
/// resolves by plain indexing and JSR-184's null reference `0` lands on the
/// placeholder at slot zero.
enum Decoded {
    /// A node, plus the child object indices it claims.
    Node {
        id: NodeId,
        kind: NodeKind,
        children: Vec<u32>,
    },
    Appearance(AppearanceId),
    CompositingMode(CompositingModeId),
    PolygonMode(PolygonModeId),
    Material(MaterialId),
    Texture2d(Texture2dId),
    Image2d(Image2dId),
    VertexArray(VertexArrayId),
    VertexBuffer(VertexBufferId),
    IndexBuffer(IndexBufferId),
    AnimationController(AnimationControllerId),
    AnimationTrack(AnimationTrackId),
    KeyframeSequence(KeyframeSequenceId),
    Other,
}

/// The objects decoded so far, indexed by M3G object index.
///
/// A reference to an object of the wrong class, or to one this runtime does
/// not materialise, resolves to `None` rather than to a wrong handle: the
/// arenas are per-class, so a mistyped index would otherwise silently name
/// some unrelated object.
struct Table<'a>(&'a [Decoded]);

macro_rules! resolver {
    ($name:ident, $variant:ident, $id:ty) => {
        fn $name(&self, reference: u32) -> Option<$id> {
            match self.0.get(reference as usize) {
                Some(Decoded::$variant(id)) => Some(*id),
                _ => None,
            }
        }
    };
}

impl Table<'_> {
    resolver!(appearance, Appearance, AppearanceId);
    resolver!(compositing_mode, CompositingMode, CompositingModeId);
    resolver!(polygon_mode, PolygonMode, PolygonModeId);
    resolver!(material, Material, MaterialId);
    resolver!(texture2d, Texture2d, Texture2dId);
    resolver!(image2d, Image2d, Image2dId);
    resolver!(vertex_array, VertexArray, VertexArrayId);
    resolver!(vertex_buffer, VertexBuffer, VertexBufferId);
    resolver!(index_buffer, IndexBuffer, IndexBufferId);
    resolver!(
        animation_controller,
        AnimationController,
        AnimationControllerId
    );
    resolver!(animation_track, AnimationTrack, AnimationTrackId);
    resolver!(keyframe_sequence, KeyframeSequence, KeyframeSequenceId);
}

/// `Loader.load(byte[] data, int offset)`.
///
/// Builds the file's nodes into `scene` and returns the object array. The
/// nodes come back **unparented**: the file's own `Group` links are applied,
/// but the returned `World` has no parent until a caller adds it to one.
pub fn load(scene: &mut Scene, data: &[u8]) -> JavaResult<Vec<LoadedObject>> {
    if data.len() < SIGNATURE.len() || &data[..SIGNATURE.len()] != SIGNATURE {
        return Err(JavaError::Io("not an M3G file".to_string()));
    }
    let mut offset = SIGNATURE.len();
    // Object index 1 is the first object in the file, which is the Header.
    let mut decoded: Vec<Decoded> = vec![Decoded::Other];
    let mut objects: Vec<LoadedObject> = vec![LoadedObject::Other];

    while offset < data.len() {
        let compression = *data
            .get(offset)
            .ok_or_else(|| JavaError::Io("truncated M3G section".to_string()))?;
        let total_length = read_u32(data, offset + 1)? as usize;
        if total_length < 13 || offset + total_length > data.len() {
            return Err(JavaError::Io("bad M3G section length".to_string()));
        }
        let uncompressed_length = read_u32(data, offset + 5)? as usize;
        let payload = &data[offset + 9..offset + total_length - 4];
        let plain: Vec<u8> = match compression {
            0 => payload.to_vec(),
            1 => {
                let mut out = Vec::with_capacity(uncompressed_length);
                ZlibDecoder::new(payload)
                    .read_to_end(&mut out)
                    .map_err(|error| JavaError::Io(format!("M3G inflate: {error}")))?;
                out
            }
            other => {
                return Err(JavaError::Io(format!(
                    "unknown M3G compression scheme {other}"
                )))
            }
        };

        let mut cursor = 0usize;
        while cursor + 5 <= plain.len() {
            let type_id = plain[cursor];
            let length = read_u32(&plain, cursor + 1)? as usize;
            let start = cursor + 5;
            let end = start
                .checked_add(length)
                .filter(|end| *end <= plain.len())
                .ok_or_else(|| JavaError::Io("bad M3G object length".to_string()))?;
            // Every reference in the format points backwards, so the table of
            // already-decoded objects is enough to resolve this one.
            let object = decode_object(scene, &Table(&decoded), type_id, &plain[start..end])?;
            objects.push(match &object {
                Decoded::Node {
                    id,
                    kind: NodeKind::World,
                    ..
                } => LoadedObject::World(*id),
                Decoded::Node { id, .. } => LoadedObject::Node(*id),
                _ => LoadedObject::Other,
            });
            decoded.push(object);
            cursor = end;
        }
        offset += total_length;
    }

    // Second pass: apply the group links now that every index resolves.
    for entry in &decoded {
        if let Decoded::Node { id, children, .. } = entry {
            for child in children {
                if let Some(Decoded::Node { id: child_id, .. }) = decoded.get(*child as usize) {
                    scene.add_child(*id, *child_id);
                }
            }
        }
    }
    Ok(objects)
}

fn read_u32(data: &[u8], offset: usize) -> JavaResult<u32> {
    let bytes = data
        .get(offset..offset + 4)
        .ok_or_else(|| JavaError::Io("truncated M3G integer".to_string()))?;
    Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

fn decode_object(
    scene: &mut Scene,
    table: &Table<'_>,
    type_id: u8,
    payload: &[u8],
) -> JavaResult<Decoded> {
    match type_id {
        object_type::HEADER => Ok(Decoded::Other),
        object_type::EXTERNAL_REFERENCE => {
            // A NUL-terminated URI. JSR-184 loads the named file and
            // substitutes the object it produces; every corpus reference names
            // a PNG that a `Texture2D` binds, so the reference materialises as
            // the `Image2D` that load would have produced -- carrying the URI,
            // which is what a texture is keyed on, and no pixels, because this
            // entry point has no resource handle to read them through.
            let text = payload.strip_suffix(&[0]).unwrap_or(payload);
            let uri = std::str::from_utf8(text)
                .map_err(|_| JavaError::Io("M3G external reference is not UTF-8".to_string()))?;
            Ok(Decoded::Image2d(scene.create_image2d(
                image_format::RGBA,
                uri,
                0,
                0,
            )))
        }
        object_type::GROUP | object_type::WORLD => {
            let kind = if type_id == object_type::WORLD {
                NodeKind::World
            } else {
                NodeKind::Group
            };
            let id = scene.create(kind);
            let mut cursor = Cursor::new(payload);
            read_node(scene, table, id, &mut cursor)?;
            let children = cursor.references()?;
            if type_id == object_type::WORLD {
                // activeCamera and background references; not resolved here,
                // because the game overwrites both on every section load.
                let _active_camera = cursor.u32()?;
                let _background = cursor.u32()?;
            }
            Ok(Decoded::Node { id, kind, children })
        }
        object_type::MESH | object_type::MORPHING_MESH | object_type::SKINNED_MESH => {
            let id = scene.create(NodeKind::Mesh);
            let mut cursor = Cursor::new(payload);
            read_node(scene, table, id, &mut cursor)?;
            let vertex_buffer = cursor.u32()?;
            let submesh_count = cursor.u32()? as usize;
            let mut submeshes = Vec::with_capacity(submesh_count.min(1024));
            for _ in 0..submesh_count {
                let index_buffer = cursor.u32()?;
                let appearance = cursor.u32()?;
                submeshes.push(Submesh {
                    index_buffer: table.index_buffer(index_buffer),
                    appearance: table.appearance(appearance),
                });
            }
            // A `MorphingMesh` or `SkinnedMesh` carries further fields after
            // this point; the corpus has neither, and the payload is not
            // required to be fully consumed, so the shared prefix is read and
            // the rest left framed.
            let node = scene.get_mut(id);
            node.vertex_buffer = table.vertex_buffer(vertex_buffer);
            node.submeshes = submeshes;
            Ok(Decoded::Node {
                id,
                kind: NodeKind::Mesh,
                children: Vec::new(),
            })
        }
        object_type::LIGHT => {
            let id = scene.create(NodeKind::Light);
            let mut cursor = Cursor::new(payload);
            read_node(scene, table, id, &mut cursor)?;
            let attenuation = cursor.vec3()?;
            let color = cursor.bytes(3)?;
            let mode = cursor.u8()?;
            let intensity = cursor.float()?;
            let spot_angle = cursor.float()?;
            let spot_exponent = cursor.float()?;
            let node = scene.get_mut(id);
            node.light_attenuation = attenuation;
            let argb =
                (i32::from(color[0]) << 16) | (i32::from(color[1]) << 8) | i32::from(color[2]);
            node.light_color_argb = argb;
            node.light_color = [
                f32::from(color[0]) / 255.0,
                f32::from(color[1]) / 255.0,
                f32::from(color[2]) / 255.0,
            ];
            node.light_mode = mode;
            node.light_intensity = intensity;
            node.light_spot_angle = spot_angle;
            node.light_spot_exponent = spot_exponent;
            Ok(Decoded::Node {
                id,
                kind: NodeKind::Light,
                children: Vec::new(),
            })
        }
        object_type::CAMERA => {
            let id = scene.create(NodeKind::Camera);
            let mut cursor = Cursor::new(payload);
            read_node(scene, table, id, &mut cursor)?;
            Ok(Decoded::Node {
                id,
                kind: NodeKind::Camera,
                children: Vec::new(),
            })
        }
        object_type::SPRITE3D => {
            let id = scene.create(NodeKind::Sprite3D);
            let mut cursor = Cursor::new(payload);
            read_node(scene, table, id, &mut cursor)?;
            let image = cursor.u32()?;
            let appearance = cursor.u32()?;
            let scaled = cursor.boolean()?;
            let node = scene.get_mut(id);
            node.sprite_image = table.image2d(image);
            node.sprite_appearance = table.appearance(appearance);
            node.sprite_scaled = scaled;
            Ok(Decoded::Node {
                id,
                kind: NodeKind::Sprite3D,
                children: Vec::new(),
            })
        }
        object_type::APPEARANCE => {
            let mut cursor = Cursor::new(payload);
            read_object3d(&mut cursor)?;
            // `Appearance.setLayer` takes a signed byte.
            let layer = cursor.u8()? as i8;
            let compositing_mode = cursor.u32()?;
            let _fog = cursor.u32()?;
            let polygon_mode = cursor.u32()?;
            let material = cursor.u32()?;
            let textures = cursor.references()?;
            let id = scene.create_appearance();
            let appearance = scene.appearance_mut(id);
            appearance.layer = i32::from(layer);
            appearance.compositing_mode = table.compositing_mode(compositing_mode);
            appearance.polygon_mode = table.polygon_mode(polygon_mode);
            appearance.material = table.material(material);
            for (unit, reference) in textures.iter().enumerate().take(2) {
                appearance.textures[unit] = table.texture2d(*reference);
            }
            Ok(Decoded::Appearance(id))
        }
        object_type::COMPOSITING_MODE => {
            let mut cursor = Cursor::new(payload);
            read_object3d(&mut cursor)?;
            let depth_test_enabled = cursor.boolean()?;
            let depth_write_enabled = cursor.boolean()?;
            let color_write_enabled = cursor.boolean()?;
            let alpha_write_enabled = cursor.boolean()?;
            let blending = cursor.u8()?;
            // The file stores the threshold as a byte over the full 0-255
            // range; `setAlphaThreshold` takes 0.0-1.0.
            let alpha_threshold = f32::from(cursor.u8()?) / 255.0;
            let depth_offset_factor = cursor.float()?;
            let depth_offset_units = cursor.float()?;
            let id = scene.create_compositing_mode();
            let mode = scene.compositing_mode_mut(id);
            mode.depth_test_enabled = depth_test_enabled;
            mode.depth_write_enabled = depth_write_enabled;
            mode.color_write_enabled = color_write_enabled;
            mode.alpha_write_enabled = alpha_write_enabled;
            mode.blending = i32::from(blending);
            mode.alpha_threshold = alpha_threshold;
            mode.depth_offset_factor = depth_offset_factor;
            mode.depth_offset_units = depth_offset_units;
            Ok(Decoded::CompositingMode(id))
        }
        object_type::POLYGON_MODE => {
            let mut cursor = Cursor::new(payload);
            read_object3d(&mut cursor)?;
            let culling = cursor.u8()?;
            let shading = cursor.u8()?;
            let winding = cursor.u8()?;
            let two_sided_lighting_enabled = cursor.boolean()?;
            let local_camera_lighting_enabled = cursor.boolean()?;
            let perspective_correction_enabled = cursor.boolean()?;
            let id = scene.create_polygon_mode();
            let mode = scene.polygon_mode_mut(id);
            mode.culling = i32::from(culling);
            mode.shading = i32::from(shading);
            mode.winding = i32::from(winding);
            mode.two_sided_lighting_enabled = two_sided_lighting_enabled;
            mode.local_camera_lighting_enabled = local_camera_lighting_enabled;
            mode.perspective_correction_enabled = perspective_correction_enabled;
            Ok(Decoded::PolygonMode(id))
        }
        object_type::MATERIAL => {
            let mut cursor = Cursor::new(payload);
            read_object3d(&mut cursor)?;
            let ambient = cursor.color_rgb()?;
            let diffuse = cursor.color_rgba()?;
            let emissive = cursor.color_rgb()?;
            let specular = cursor.color_rgb()?;
            let shininess = cursor.float()?;
            let vertex_color_tracking_enabled = cursor.boolean()?;
            let id = scene.create_material();
            use super::resources::material_target;
            scene.set_material_color(id, material_target::AMBIENT, ambient);
            scene.set_material_color(id, material_target::DIFFUSE, diffuse);
            scene.set_material_color(id, material_target::EMISSIVE, emissive);
            scene.set_material_color(id, material_target::SPECULAR, specular);
            let material = scene.material_mut(id);
            material.shininess = shininess;
            material.vertex_color_tracking_enabled = vertex_color_tracking_enabled;
            Ok(Decoded::Material(id))
        }
        object_type::TEXTURE2D => {
            let mut cursor = Cursor::new(payload);
            // `Texture2D` is a `Transformable`: it carries the texture-matrix
            // that `setTransform` sets. `Texture2d` has no transform field, so
            // this is framed and dropped -- guarded by a corpus test that
            // requires no corpus texture to declare one.
            read_transformable(&mut cursor)?;
            let image = cursor.u32()?;
            let blend_color = cursor.color_rgb()?;
            let blending = cursor.u8()?;
            let wrapping_s = cursor.u8()?;
            let wrapping_t = cursor.u8()?;
            let level_filter = cursor.u8()?;
            let image_filter = cursor.u8()?;
            let id = scene.create_texture2d(table.image2d(image));
            let texture = scene.texture2d_mut(id);
            texture.blend_color = blend_color;
            texture.blending = i32::from(blending);
            texture.wrapping_s = i32::from(wrapping_s);
            texture.wrapping_t = i32::from(wrapping_t);
            texture.level_filter = i32::from(level_filter);
            texture.image_filter = i32::from(image_filter);
            Ok(Decoded::Texture2d(id))
        }
        object_type::VERTEX_ARRAY => {
            let mut cursor = Cursor::new(payload);
            read_object3d(&mut cursor)?;
            let component_size = cursor.u8()?;
            let component_count = cursor.u8()?;
            let encoding = cursor.u8()?;
            let vertex_count = cursor.u16()?;
            if !matches!(component_size, 1 | 2) {
                return Err(JavaError::Io(format!(
                    "M3G vertex component size {component_size}"
                )));
            }
            if !matches!(encoding, 0 | 1) {
                return Err(JavaError::Io(format!("M3G vertex encoding {encoding}")));
            }
            if component_count == 0 {
                return Err(JavaError::Io("M3G vertex component count 0".to_string()));
            }
            let id = scene.create_vertex_array(
                i32::from(vertex_count),
                i32::from(component_count),
                i32::from(component_size),
            );
            // Encoding 1 stores each component as a delta from the previous
            // vertex's same component; the running total wraps at the stored
            // width, so it is accumulated unsigned and reinterpreted after.
            let stride = usize::from(component_count);
            let mut components = Vec::with_capacity(stride * usize::from(vertex_count));
            let mut running = vec![0u16; stride];
            for index in 0..stride * usize::from(vertex_count) {
                let slot = index % stride;
                let raw = if component_size == 1 {
                    u16::from(cursor.u8()?)
                } else {
                    cursor.u16()?
                };
                let value = if encoding == 1 {
                    running[slot] = if component_size == 1 {
                        u16::from((running[slot] as u8).wrapping_add(raw as u8))
                    } else {
                        running[slot].wrapping_add(raw)
                    };
                    running[slot]
                } else {
                    raw
                };
                components.push(if component_size == 1 {
                    i16::from(value as u8 as i8)
                } else {
                    value as i16
                });
            }
            scene.vertex_array_mut(id).components = components;
            Ok(Decoded::VertexArray(id))
        }
        object_type::VERTEX_BUFFER => {
            let mut cursor = Cursor::new(payload);
            read_object3d(&mut cursor)?;
            let default_color = cursor.color_rgba()?;
            let positions = cursor.u32()?;
            let position_bias = cursor.vec3()?;
            let position_scale = cursor.float()?;
            let normals = cursor.u32()?;
            let colors = cursor.u32()?;
            let texcoord_count = cursor.u32()? as usize;
            let mut tex_coords: [Option<VertexAttribute>; 2] = [None, None];
            for unit in 0..texcoord_count {
                let array = cursor.u32()?;
                let bias = cursor.vec3()?;
                let scale = cursor.float()?;
                if unit < tex_coords.len() {
                    tex_coords[unit] = table.vertex_array(array).map(|array| VertexAttribute {
                        array,
                        scale,
                        bias,
                    });
                }
            }
            let id = scene.create_vertex_buffer();
            let buffer = scene.vertex_buffer_mut(id);
            buffer.default_color = default_color;
            buffer.positions = table.vertex_array(positions).map(|array| VertexAttribute {
                array,
                scale: position_scale,
                bias: position_bias,
            });
            buffer.normals = table.vertex_array(normals);
            buffer.colors = table.vertex_array(colors);
            buffer.tex_coords = tex_coords;
            Ok(Decoded::VertexBuffer(id))
        }
        object_type::TRIANGLE_STRIP_ARRAY => {
            let mut cursor = Cursor::new(payload);
            read_object3d(&mut cursor)?;
            let encoding = cursor.u8()?;
            // Encodings 0-2 store only the first index of an implicit
            // ascending run, which is `TriangleStripArray(int, int[])`;
            // 128-130 store every index, which is the `int[]` constructor.
            let mut explicit: Option<Vec<i32>> = None;
            let mut first: i32 = 0;
            match encoding {
                0 => first = cursor.u32()? as i32,
                1 => first = i32::from(cursor.u8()?),
                2 => first = i32::from(cursor.u16()?),
                128..=130 => {
                    let count = cursor.u32()? as usize;
                    let mut indices = Vec::with_capacity(count.min(1 << 16));
                    for _ in 0..count {
                        indices.push(match encoding {
                            128 => cursor.u32()? as i32,
                            129 => i32::from(cursor.u8()?),
                            _ => i32::from(cursor.u16()?),
                        });
                    }
                    explicit = Some(indices);
                }
                other => {
                    return Err(JavaError::Io(format!(
                        "M3G triangle-strip encoding {other}"
                    )))
                }
            }
            let strip_lengths: Vec<i32> =
                cursor.references()?.into_iter().map(|v| v as i32).collect();
            let total: usize = strip_lengths
                .iter()
                .map(|length| (*length).max(0) as usize)
                .sum();
            let indices = match explicit {
                Some(indices) => {
                    if indices.len() != total {
                        return Err(JavaError::Io(format!(
                            "M3G strip lengths total {total} but {} indices",
                            indices.len()
                        )));
                    }
                    indices
                }
                None => (0..total)
                    .map(|step| first.wrapping_add(step as i32))
                    .collect(),
            };
            Ok(Decoded::IndexBuffer(
                scene.create_triangle_strip_array(indices, strip_lengths),
            ))
        }
        object_type::ANIMATION_CONTROLLER => {
            let mut cursor = Cursor::new(payload);
            let _prefix = read_object3d(&mut cursor)?;
            let speed = cursor.float()?;
            let weight = cursor.float()?;
            if weight < 0.0 {
                return Err(JavaError::Io("M3G animation weight negative".to_string()));
            }
            let active_interval_start = cursor.u32()? as i32;
            let active_interval_end = cursor.u32()? as i32;
            if active_interval_start > active_interval_end {
                return Err(JavaError::Io(
                    "M3G animation active interval inverted".to_string(),
                ));
            }
            let reference_sequence_time = cursor.float()?;
            let reference_world_time = cursor.u32()? as i32;
            Ok(Decoded::AnimationController(
                scene.create_animation_controller(AnimationController {
                    speed,
                    weight,
                    active_interval_start,
                    active_interval_end,
                    reference_sequence_time,
                    reference_world_time,
                }),
            ))
        }
        object_type::ANIMATION_TRACK => {
            let mut cursor = Cursor::new(payload);
            let _prefix = read_object3d(&mut cursor)?;
            let sequence_reference = cursor.u32()?;
            let controller_reference = cursor.u32()?;
            let property = cursor.u32()?;
            if !(256..=276).contains(&property) {
                return Err(JavaError::Io(format!(
                    "M3G animation property {property} out of range"
                )));
            }
            Ok(Decoded::AnimationTrack(scene.create_animation_track(
                AnimationTrack {
                    sequence: table.keyframe_sequence(sequence_reference),
                    controller: table.animation_controller(controller_reference),
                    property,
                },
            )))
        }
        object_type::KEYFRAME_SEQUENCE => {
            let mut cursor = Cursor::new(payload);
            let _prefix = read_object3d(&mut cursor)?;
            let interpolation = cursor.u8()?;
            if !(176..=180).contains(&interpolation) {
                return Err(JavaError::Io(format!(
                    "M3G keyframe interpolation {interpolation}"
                )));
            }
            let repeat_mode = cursor.u8()?;
            if !matches!(repeat_mode, 192 | 193) {
                return Err(JavaError::Io(format!(
                    "M3G keyframe repeat mode {repeat_mode}"
                )));
            }
            let encoding = cursor.u8()?;
            if encoding > 2 {
                return Err(JavaError::Io(format!("M3G keyframe encoding {encoding}")));
            }
            let duration = cursor.u32()? as i32;
            let valid_range_first = cursor.u32()? as usize;
            let valid_range_last = cursor.u32()? as usize;
            let component_count = cursor.u32()? as usize;
            let keyframe_count = cursor.u32()? as usize;
            if component_count == 0 || keyframe_count == 0 {
                return Err(JavaError::Io("M3G keyframe dimensions zero".to_string()));
            }
            if valid_range_first >= keyframe_count || valid_range_last >= keyframe_count {
                return Err(JavaError::Io("M3G keyframe valid range".to_string()));
            }
            // Encodings 1 and 2 store per-component bias and scale, and the
            // values dequantise at load -- byte or short over its full range.
            let (bias, scale) = if encoding == 0 {
                (Vec::new(), Vec::new())
            } else {
                let mut bias = Vec::with_capacity(component_count);
                for _ in 0..component_count {
                    bias.push(cursor.float()?);
                }
                let mut scale = Vec::with_capacity(component_count);
                for _ in 0..component_count {
                    scale.push(cursor.float()?);
                }
                (bias, scale)
            };
            let mut keyframes = Vec::with_capacity(keyframe_count.min(4096));
            for _ in 0..keyframe_count {
                let time = cursor.u32()? as i32;
                let mut value = Vec::with_capacity(component_count);
                for component in 0..component_count {
                    value.push(match encoding {
                        0 => cursor.float()?,
                        1 => bias[component] + scale[component] * (f32::from(cursor.u8()?) / 255.0),
                        _ => {
                            bias[component]
                                + scale[component] * (f32::from(cursor.u16()?) / 65_535.0)
                        }
                    });
                }
                keyframes.push(Keyframe { time, value });
            }
            Ok(Decoded::KeyframeSequence(scene.create_keyframe_sequence(
                KeyframeSequence {
                    interpolation,
                    repeat_mode,
                    duration,
                    valid_range_first,
                    valid_range_last,
                    component_count,
                    keyframes,
                },
            )))
        }
        _ => Ok(Decoded::Other),
    }
}

/// `Object3D`, in the format's field order. Returns the user ID and the
/// object indices of the animation tracks the object claims.
fn read_object3d(cursor: &mut Cursor<'_>) -> JavaResult<(u32, Vec<u32>)> {
    let user_id = cursor.u32()?;
    let animation_tracks = cursor.references()?;
    let parameter_count = cursor.u32()? as usize;
    for _ in 0..parameter_count {
        let _parameter_id = cursor.u32()?;
        let length = cursor.u32()? as usize;
        cursor.bytes(length)?;
    }
    Ok((user_id, animation_tracks))
}

/// A component transform: translation, scale, orientation angle and axis.
type ComponentTransform = ([f32; 3], [f32; 3], f32, [f32; 3]);

/// One `Transformable`, after its `Object3D` prefix.
struct Transformable {
    user_id: u32,
    /// The file-order object indices of the tracks the object claims.
    animation_tracks: Vec<u32>,
    /// `setTranslation`, `setScale` and `setOrientation`, if the file stores a
    /// component transform for this object.
    component: Option<ComponentTransform>,
    /// `setTransform`, if the file stores a generic matrix.
    general: Option<super::Transform>,
}

/// `Object3D` then `Transformable`, in the format's field order.
fn read_transformable(cursor: &mut Cursor<'_>) -> JavaResult<Transformable> {
    let (user_id, animation_tracks) = read_object3d(cursor)?;
    let component = if cursor.boolean()? {
        let translation = cursor.vec3()?;
        let scale = cursor.vec3()?;
        let angle = cursor.float()?;
        let axis = cursor.vec3()?;
        Some((translation, scale, angle, axis))
    } else {
        None
    };
    let general = if cursor.boolean()? {
        let mut values = [0.0f32; 16];
        for value in values.iter_mut() {
            *value = cursor.float()?;
        }
        Some(super::Transform::from_array(values))
    } else {
        None
    };
    Ok(Transformable {
        user_id,
        animation_tracks,
        component,
        general,
    })
}

/// `Object3D` then `Transformable` then `Node`, in the format's field order.
///
/// Every reference in the format points backwards, so the tracks a node
/// claims are already decoded and resolve through `table` immediately.
fn read_node(
    scene: &mut Scene,
    table: &Table<'_>,
    id: NodeId,
    cursor: &mut Cursor<'_>,
) -> JavaResult<()> {
    let Transformable {
        user_id,
        animation_tracks,
        component,
        general,
    } = read_transformable(cursor)?;
    // Node
    let rendering_enabled = cursor.boolean()?;
    let _picking_enabled = cursor.boolean()?;
    let _alpha_factor = cursor.u8()?;
    let scope = cursor.u32()?;
    if cursor.boolean()? {
        let _z_target = cursor.u8()?;
        let _y_target = cursor.u8()?;
        let _z_reference = cursor.u32()?;
        let _y_reference = cursor.u32()?;
    }

    let resolved_tracks: Vec<AnimationTrackId> = animation_tracks
        .iter()
        .filter_map(|reference| table.animation_track(*reference))
        .collect();
    let node = scene.get_mut(id);
    node.user_id = user_id;
    node.animation_track_count = animation_tracks.len() as i32;
    node.animation_tracks = resolved_tracks;
    node.rendering_enabled = rendering_enabled;
    node.scope = scope;
    if let Some((translation, scale, angle, axis)) = component {
        node.translation = translation;
        node.scale = scale;
        node.orientation = super::scene::axis_angle_to_quaternion(angle, axis[0], axis[1], axis[2]);
        node.orientation_ops.clear();
        node.orientation_ops.push(super::OrientationOp {
            kind: 0,
            angle_degrees: angle,
            axis,
        });
    }
    if let Some(matrix) = general {
        node.general = matrix;
    }
    Ok(())
}
