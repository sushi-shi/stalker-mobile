//! Typed decoding for the JSR-184 objects used by the game corpus.

use crate::m3g::{File, ObjectType};
use crate::{Error, Result};
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq)]
pub struct UserParameter {
    pub id: u32,
    pub value: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Object3d {
    pub user_id: u32,
    pub animation_tracks: Vec<u32>,
    pub user_parameters: Vec<UserParameter>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnimationController {
    pub object: Object3d,
    pub speed: f32,
    pub weight: f32,
    pub active_interval_start: i32,
    pub active_interval_end: i32,
    pub reference_sequence_time: f32,
    pub reference_world_time: i32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnimationTrack {
    pub object: Object3d,
    pub keyframe_sequence: u32,
    pub animation_controller: u32,
    pub property_id: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Keyframe {
    pub time: u32,
    pub value: Vec<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct KeyframeSequence {
    pub object: Object3d,
    pub interpolation: u8,
    pub repeat_mode: u8,
    pub encoding: u8,
    pub duration: u32,
    pub valid_range_first: u32,
    pub valid_range_last: u32,
    pub component_count: u32,
    pub keyframes: Vec<Keyframe>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ComponentTransform {
    pub translation: [f32; 3],
    pub scale: [f32; 3],
    pub orientation_angle_degrees: f32,
    pub orientation_axis: [f32; 3],
}

#[derive(Clone, Debug, PartialEq)]
pub struct Transformable {
    pub object: Object3d,
    pub component: Option<ComponentTransform>,
    /// Row-major, matching `javax.microedition.m3g.Transform.get`.
    pub general_matrix: Option<[f32; 16]>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Alignment {
    pub z_target: u8,
    pub y_target: u8,
    pub z_reference: u32,
    pub y_reference: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub transformable: Transformable,
    pub rendering_enabled: bool,
    pub picking_enabled: bool,
    pub alpha_factor: u8,
    pub scope: u32,
    pub alignment: Option<Alignment>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Appearance {
    pub object: Object3d,
    pub layer: u8,
    pub compositing_mode: u32,
    pub fog: u32,
    pub polygon_mode: u32,
    pub material: u32,
    pub textures: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct CompositingMode {
    pub object: Object3d,
    pub depth_test_enabled: bool,
    pub depth_write_enabled: bool,
    pub color_write_enabled: bool,
    pub alpha_write_enabled: bool,
    pub blending: u8,
    pub alpha_threshold: u8,
    pub depth_offset_factor: f32,
    pub depth_offset_units: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PolygonMode {
    pub object: Object3d,
    pub culling: u8,
    pub shading: u8,
    pub winding: u8,
    pub two_sided_lighting_enabled: bool,
    pub local_camera_lighting_enabled: bool,
    pub perspective_correction_enabled: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Material {
    pub object: Object3d,
    pub ambient_color: [u8; 3],
    pub diffuse_color: [u8; 4],
    pub emissive_color: [u8; 3],
    pub specular_color: [u8; 3],
    pub shininess: f32,
    pub vertex_color_tracking_enabled: bool,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Texture2d {
    pub transformable: Transformable,
    pub image: u32,
    pub blend_color: [u8; 3],
    pub blending: u8,
    pub wrapping_s: u8,
    pub wrapping_t: u8,
    pub level_filter: u8,
    pub image_filter: u8,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VertexArray {
    pub object: Object3d,
    pub component_size: u8,
    pub component_count: u8,
    pub encoding: u8,
    pub vertex_count: u16,
    /// Signed component values after delta decoding, in vertex-major order.
    pub components: Vec<i16>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TexCoordArray {
    pub tex_coords: u32,
    pub bias: [f32; 3],
    pub scale: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VertexBuffer {
    pub object: Object3d,
    pub default_color: [u8; 4],
    pub positions: u32,
    pub position_bias: [f32; 3],
    pub position_scale: f32,
    pub normals: u32,
    pub colors: u32,
    pub texcoord_arrays: Vec<TexCoordArray>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct TriangleStripArray {
    pub object: Object3d,
    pub encoding: u8,
    pub indices: Vec<u32>,
    pub strip_lengths: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Submesh {
    pub index_buffer: u32,
    pub appearance: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Mesh {
    pub node: Node,
    pub vertex_buffer: u32,
    pub submeshes: Vec<Submesh>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Group {
    pub node: Node,
    pub children: Vec<u32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Light {
    pub node: Node,
    pub attenuation: [f32; 3],
    pub color: [u8; 3],
    pub mode: u8,
    pub intensity: f32,
    pub spot_angle_degrees: f32,
    pub spot_exponent: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct World {
    pub group: Group,
    pub active_camera: u32,
    pub background: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub enum DecodedObject {
    Header,
    ExternalReference(String),
    AnimationController(AnimationController),
    AnimationTrack(AnimationTrack),
    Appearance(Appearance),
    CompositingMode(CompositingMode),
    PolygonMode(PolygonMode),
    Material(Material),
    Texture2d(Texture2d),
    KeyframeSequence(KeyframeSequence),
    VertexArray(VertexArray),
    VertexBuffer(VertexBuffer),
    TriangleStripArray(TriangleStripArray),
    Mesh(Mesh),
    Light(Light),
    Group(Group),
    World(World),
    Raw(ObjectType),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Graph {
    /// File objects in index order. Element zero has M3G object index 1.
    pub objects: Vec<DecodedObject>,
}

impl Graph {
    pub fn get(&self, reference: u32) -> Option<&DecodedObject> {
        reference
            .checked_sub(1)
            .and_then(|index| self.objects.get(index as usize))
    }

    pub fn count(&self, object_type: ObjectType) -> usize {
        self.objects
            .iter()
            .filter(|object| object.object_type() == object_type)
            .count()
    }
}

impl DecodedObject {
    pub fn object_type(&self) -> ObjectType {
        match self {
            Self::Header => ObjectType::Header,
            Self::ExternalReference(_) => ObjectType::ExternalReference,
            Self::AnimationController(_) => ObjectType::AnimationController,
            Self::AnimationTrack(_) => ObjectType::AnimationTrack,
            Self::Appearance(_) => ObjectType::Appearance,
            Self::CompositingMode(_) => ObjectType::CompositingMode,
            Self::PolygonMode(_) => ObjectType::PolygonMode,
            Self::Material(_) => ObjectType::Material,
            Self::Texture2d(_) => ObjectType::Texture2D,
            Self::KeyframeSequence(_) => ObjectType::KeyframeSequence,
            Self::VertexArray(_) => ObjectType::VertexArray,
            Self::VertexBuffer(_) => ObjectType::VertexBuffer,
            Self::TriangleStripArray(_) => ObjectType::TriangleStripArray,
            Self::Mesh(_) => ObjectType::Mesh,
            Self::Light(_) => ObjectType::Light,
            Self::Group(_) => ObjectType::Group,
            Self::World(_) => ObjectType::World,
            Self::Raw(object_type) => *object_type,
        }
    }
}

struct Cursor<'a> {
    data: &'a [u8],
    offset: usize,
    object_index: u32,
}

impl<'a> Cursor<'a> {
    fn new(data: &'a [u8], object_index: u32) -> Self {
        Self {
            data,
            offset: 0,
            object_index,
        }
    }

    fn bytes(&mut self, length: usize) -> Result<&'a [u8]> {
        let remaining = self.data.len().saturating_sub(self.offset);
        if remaining < length {
            return Err(Error::UnexpectedEof {
                offset: self.offset,
                needed: length,
                remaining,
            });
        }
        let start = self.offset;
        self.offset += length;
        Ok(&self.data[start..self.offset])
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.bytes(1)?[0])
    }

    fn boolean(&mut self, field: &'static str) -> Result<bool> {
        let offset = self.offset;
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            value => Err(Error::InvalidValue {
                offset,
                field,
                value: u64::from(value),
            }),
        }
    }

    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(
            self.bytes(2)?.try_into().expect("two bytes"),
        ))
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(
            self.bytes(4)?.try_into().expect("four bytes"),
        ))
    }

    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(
            self.bytes(4)?.try_into().expect("four bytes"),
        ))
    }

    fn float(&mut self, field: &'static str) -> Result<f32> {
        let offset = self.offset;
        let bits = self.u32()?;
        let value = f32::from_bits(bits);
        if !value.is_finite() || bits == 0x8000_0000 {
            return Err(Error::InvalidValue {
                offset,
                field,
                value: u64::from(bits),
            });
        }
        Ok(value)
    }

    fn vec3(&mut self, field: &'static str) -> Result<[f32; 3]> {
        Ok([self.float(field)?, self.float(field)?, self.float(field)?])
    }

    fn matrix(&mut self) -> Result<[f32; 16]> {
        let mut matrix = [0.0; 16];
        for value in &mut matrix {
            *value = self.float("M3G matrix element")?;
        }
        Ok(matrix)
    }

    fn reference(&mut self, field: &'static str) -> Result<u32> {
        let offset = self.offset;
        let reference = self.u32()?;
        if reference > self.object_index {
            return Err(Error::InvalidValue {
                offset,
                field,
                value: u64::from(reference),
            });
        }
        Ok(reference)
    }

    fn count(&mut self, field: &'static str) -> Result<usize> {
        let offset = self.offset;
        usize::try_from(self.u32()?).map_err(|_| Error::InvalidValue {
            offset,
            field,
            value: u64::MAX,
        })
    }

    fn references(&mut self, field: &'static str) -> Result<Vec<u32>> {
        let count = self.count(field)?;
        (0..count).map(|_| self.reference(field)).collect()
    }

    fn u32_array(&mut self, field: &'static str) -> Result<Vec<u32>> {
        let count = self.count(field)?;
        (0..count).map(|_| self.u32()).collect()
    }

    fn finish(self) -> Result<()> {
        if self.offset == self.data.len() {
            Ok(())
        } else {
            Err(Error::TrailingBytes {
                offset: self.offset,
                remaining: self.data.len() - self.offset,
            })
        }
    }
}

fn object3d(cursor: &mut Cursor<'_>) -> Result<Object3d> {
    let user_id = cursor.u32()?;
    let animation_tracks = cursor.references("M3G animation tracks")?;
    let parameter_count = cursor.count("M3G user parameter count")?;
    let mut seen = BTreeSet::new();
    let mut user_parameters = Vec::with_capacity(parameter_count);
    for _ in 0..parameter_count {
        let offset = cursor.offset;
        let id = cursor.u32()?;
        if !seen.insert(id) {
            return Err(Error::InvalidValue {
                offset,
                field: "duplicate M3G user parameter ID",
                value: u64::from(id),
            });
        }
        let length = cursor.count("M3G user parameter length")?;
        user_parameters.push(UserParameter {
            id,
            value: cursor.bytes(length)?.to_vec(),
        });
    }
    Ok(Object3d {
        user_id,
        animation_tracks,
        user_parameters,
    })
}

fn animation_controller(cursor: &mut Cursor<'_>) -> Result<AnimationController> {
    let object = object3d(cursor)?;
    let speed = cursor.float("M3G animation speed")?;
    let weight = cursor.float("M3G animation weight")?;
    if weight < 0.0 {
        return Err(Error::InvalidValue {
            offset: cursor.offset - 4,
            field: "M3G animation weight",
            value: u64::from(weight.to_bits()),
        });
    }
    let active_interval_start = cursor.i32()?;
    let active_interval_end = cursor.i32()?;
    if active_interval_start > active_interval_end {
        return Err(Error::InvalidValue {
            offset: cursor.offset - 4,
            field: "M3G animation active interval",
            value: active_interval_end as u32 as u64,
        });
    }
    Ok(AnimationController {
        object,
        speed,
        weight,
        active_interval_start,
        active_interval_end,
        reference_sequence_time: cursor.float("M3G reference sequence time")?,
        reference_world_time: cursor.i32()?,
    })
}

fn animation_track(cursor: &mut Cursor<'_>) -> Result<AnimationTrack> {
    let object = object3d(cursor)?;
    let keyframe_sequence = cursor.reference("M3G keyframe sequence")?;
    let animation_controller = cursor.reference("M3G animation controller")?;
    let offset = cursor.offset;
    let property_id = cursor.u32()?;
    if !(256..=276).contains(&property_id) {
        return Err(Error::InvalidValue {
            offset,
            field: "M3G animation property",
            value: u64::from(property_id),
        });
    }
    Ok(AnimationTrack {
        object,
        keyframe_sequence,
        animation_controller,
        property_id,
    })
}

fn keyframe_sequence(cursor: &mut Cursor<'_>) -> Result<KeyframeSequence> {
    let object = object3d(cursor)?;
    let interpolation_offset = cursor.offset;
    let interpolation = cursor.u8()?;
    if !matches!(interpolation, 176..=180) {
        return Err(Error::InvalidValue {
            offset: interpolation_offset,
            field: "M3G keyframe interpolation",
            value: u64::from(interpolation),
        });
    }
    let repeat_offset = cursor.offset;
    let repeat_mode = cursor.u8()?;
    if !matches!(repeat_mode, 192 | 193) {
        return Err(Error::InvalidValue {
            offset: repeat_offset,
            field: "M3G keyframe repeat mode",
            value: u64::from(repeat_mode),
        });
    }
    let encoding_offset = cursor.offset;
    let encoding = cursor.u8()?;
    if encoding > 2 {
        return Err(Error::InvalidValue {
            offset: encoding_offset,
            field: "M3G keyframe encoding",
            value: u64::from(encoding),
        });
    }
    let duration = cursor.u32()?;
    let valid_range_first = cursor.u32()?;
    let valid_range_last = cursor.u32()?;
    let component_count = cursor.u32()?;
    let keyframe_count = cursor.count("M3G keyframe count")?;
    if component_count == 0 || keyframe_count == 0 {
        return Err(Error::InvalidValue {
            offset: cursor.offset - 8,
            field: "M3G keyframe dimensions",
            value: 0,
        });
    }
    if matches!(interpolation, 177 | 179) && component_count != 4 {
        return Err(Error::InvalidValue {
            offset: interpolation_offset,
            field: "M3G quaternion keyframe component count",
            value: u64::from(component_count),
        });
    }
    if valid_range_first as usize >= keyframe_count || valid_range_last as usize >= keyframe_count {
        return Err(Error::InvalidValue {
            offset: cursor.offset - 16,
            field: "M3G keyframe valid range",
            value: u64::from(valid_range_last.max(valid_range_first)),
        });
    }
    let component_count_usize =
        usize::try_from(component_count).map_err(|_| Error::InvalidValue {
            offset: cursor.offset - 8,
            field: "M3G keyframe component count",
            value: u64::from(component_count),
        })?;
    let (bias, scale) = if encoding == 0 {
        (Vec::new(), Vec::new())
    } else {
        (
            (0..component_count_usize)
                .map(|_| cursor.float("M3G keyframe bias"))
                .collect::<Result<Vec<_>>>()?,
            (0..component_count_usize)
                .map(|_| cursor.float("M3G keyframe scale"))
                .collect::<Result<Vec<_>>>()?,
        )
    };
    let mut keyframes = Vec::with_capacity(keyframe_count);
    for _ in 0..keyframe_count {
        let time = cursor.u32()?;
        let value = match encoding {
            0 => (0..component_count_usize)
                .map(|_| cursor.float("M3G keyframe value"))
                .collect::<Result<Vec<_>>>()?,
            1 => (0..component_count_usize)
                .map(|component| {
                    Ok(bias[component] + scale[component] * (f32::from(cursor.u8()?) / 255.0))
                })
                .collect::<Result<Vec<_>>>()?,
            2 => (0..component_count_usize)
                .map(|component| {
                    Ok(bias[component] + scale[component] * (f32::from(cursor.u16()?) / 65_535.0))
                })
                .collect::<Result<Vec<_>>>()?,
            _ => unreachable!("encoding was validated"),
        };
        keyframes.push(Keyframe { time, value });
    }
    Ok(KeyframeSequence {
        object,
        interpolation,
        repeat_mode,
        encoding,
        duration,
        valid_range_first,
        valid_range_last,
        component_count,
        keyframes,
    })
}

fn transformable(cursor: &mut Cursor<'_>) -> Result<Transformable> {
    let object = object3d(cursor)?;
    let component = cursor
        .boolean("M3G component-transform flag")?
        .then(|| {
            Ok(ComponentTransform {
                translation: cursor.vec3("M3G translation")?,
                scale: cursor.vec3("M3G scale")?,
                orientation_angle_degrees: cursor.float("M3G orientation angle")?,
                orientation_axis: cursor.vec3("M3G orientation axis")?,
            })
        })
        .transpose()?;
    let general_matrix = cursor
        .boolean("M3G general-transform flag")?
        .then(|| cursor.matrix())
        .transpose()?;
    Ok(Transformable {
        object,
        component,
        general_matrix,
    })
}

fn node(cursor: &mut Cursor<'_>) -> Result<Node> {
    let transformable = transformable(cursor)?;
    let rendering_enabled = cursor.boolean("M3G rendering flag")?;
    let picking_enabled = cursor.boolean("M3G picking flag")?;
    let alpha_factor = cursor.u8()?;
    let scope = cursor.u32()?;
    let alignment = cursor
        .boolean("M3G alignment flag")?
        .then(|| {
            Ok(Alignment {
                z_target: cursor.u8()?,
                y_target: cursor.u8()?,
                z_reference: cursor.reference("M3G Z alignment reference")?,
                y_reference: cursor.reference("M3G Y alignment reference")?,
            })
        })
        .transpose()?;
    Ok(Node {
        transformable,
        rendering_enabled,
        picking_enabled,
        alpha_factor,
        scope,
        alignment,
    })
}

fn appearance(cursor: &mut Cursor<'_>) -> Result<Appearance> {
    Ok(Appearance {
        object: object3d(cursor)?,
        layer: cursor.u8()?,
        compositing_mode: cursor.reference("M3G compositing mode")?,
        fog: cursor.reference("M3G fog")?,
        polygon_mode: cursor.reference("M3G polygon mode")?,
        material: cursor.reference("M3G material")?,
        textures: cursor.references("M3G textures")?,
    })
}

fn compositing_mode(cursor: &mut Cursor<'_>) -> Result<CompositingMode> {
    Ok(CompositingMode {
        object: object3d(cursor)?,
        depth_test_enabled: cursor.boolean("M3G depth-test flag")?,
        depth_write_enabled: cursor.boolean("M3G depth-write flag")?,
        color_write_enabled: cursor.boolean("M3G color-write flag")?,
        alpha_write_enabled: cursor.boolean("M3G alpha-write flag")?,
        blending: cursor.u8()?,
        alpha_threshold: cursor.u8()?,
        depth_offset_factor: cursor.float("M3G depth offset factor")?,
        depth_offset_units: cursor.float("M3G depth offset units")?,
    })
}

fn polygon_mode(cursor: &mut Cursor<'_>) -> Result<PolygonMode> {
    Ok(PolygonMode {
        object: object3d(cursor)?,
        culling: cursor.u8()?,
        shading: cursor.u8()?,
        winding: cursor.u8()?,
        two_sided_lighting_enabled: cursor.boolean("M3G two-sided-lighting flag")?,
        local_camera_lighting_enabled: cursor.boolean("M3G local-camera-lighting flag")?,
        perspective_correction_enabled: cursor.boolean("M3G perspective-correction flag")?,
    })
}

fn material(cursor: &mut Cursor<'_>) -> Result<Material> {
    Ok(Material {
        object: object3d(cursor)?,
        ambient_color: cursor.bytes(3)?.try_into().expect("three bytes"),
        diffuse_color: cursor.bytes(4)?.try_into().expect("four bytes"),
        emissive_color: cursor.bytes(3)?.try_into().expect("three bytes"),
        specular_color: cursor.bytes(3)?.try_into().expect("three bytes"),
        shininess: cursor.float("M3G material shininess")?,
        vertex_color_tracking_enabled: cursor.boolean("M3G vertex-color-tracking flag")?,
    })
}

fn texture2d(cursor: &mut Cursor<'_>) -> Result<Texture2d> {
    Ok(Texture2d {
        transformable: transformable(cursor)?,
        image: cursor.reference("M3G texture image")?,
        blend_color: cursor.bytes(3)?.try_into().expect("three bytes"),
        blending: cursor.u8()?,
        wrapping_s: cursor.u8()?,
        wrapping_t: cursor.u8()?,
        level_filter: cursor.u8()?,
        image_filter: cursor.u8()?,
    })
}

fn vertex_array(cursor: &mut Cursor<'_>) -> Result<VertexArray> {
    let object = object3d(cursor)?;
    let component_size = cursor.u8()?;
    let component_count = cursor.u8()?;
    let encoding = cursor.u8()?;
    let vertex_count = cursor.u16()?;
    if !matches!(component_size, 1 | 2) {
        return Err(Error::InvalidValue {
            offset: cursor.offset - 5,
            field: "M3G vertex component size",
            value: u64::from(component_size),
        });
    }
    if !matches!(component_count, 2..=4) {
        return Err(Error::InvalidValue {
            offset: cursor.offset - 4,
            field: "M3G vertex component count",
            value: u64::from(component_count),
        });
    }
    if !matches!(encoding, 0 | 1) {
        return Err(Error::InvalidValue {
            offset: cursor.offset - 3,
            field: "M3G vertex encoding",
            value: u64::from(encoding),
        });
    }
    let value_count = usize::from(vertex_count) * usize::from(component_count);
    let mut components = Vec::with_capacity(value_count);
    if component_size == 1 {
        let mut accumulators = vec![0u8; component_count as usize];
        for index in 0..value_count {
            let raw = cursor.u8()?;
            let component = index % component_count as usize;
            let value = if encoding == 1 {
                accumulators[component] = accumulators[component].wrapping_add(raw);
                accumulators[component]
            } else {
                raw
            };
            components.push(i16::from(value as i8));
        }
    } else {
        let mut accumulators = vec![0u16; component_count as usize];
        for index in 0..value_count {
            let raw = cursor.u16()?;
            let component = index % component_count as usize;
            let value = if encoding == 1 {
                accumulators[component] = accumulators[component].wrapping_add(raw);
                accumulators[component]
            } else {
                raw
            };
            components.push(value as i16);
        }
    }
    Ok(VertexArray {
        object,
        component_size,
        component_count,
        encoding,
        vertex_count,
        components,
    })
}

fn vertex_buffer(cursor: &mut Cursor<'_>) -> Result<VertexBuffer> {
    let object = object3d(cursor)?;
    let default_color = cursor.bytes(4)?.try_into().expect("four bytes");
    let positions = cursor.reference("M3G positions")?;
    let position_bias = cursor.vec3("M3G position bias")?;
    let position_scale = cursor.float("M3G position scale")?;
    let normals = cursor.reference("M3G normals")?;
    let colors = cursor.reference("M3G colors")?;
    let texcoord_count = cursor.count("M3G texture-coordinate array count")?;
    let mut texcoord_arrays = Vec::with_capacity(texcoord_count);
    for _ in 0..texcoord_count {
        texcoord_arrays.push(TexCoordArray {
            tex_coords: cursor.reference("M3G texture coordinates")?,
            bias: cursor.vec3("M3G texture-coordinate bias")?,
            scale: cursor.float("M3G texture-coordinate scale")?,
        });
    }
    Ok(VertexBuffer {
        object,
        default_color,
        positions,
        position_bias,
        position_scale,
        normals,
        colors,
        texcoord_arrays,
    })
}

fn triangle_strip_array(cursor: &mut Cursor<'_>) -> Result<TriangleStripArray> {
    let object = object3d(cursor)?;
    let encoding = cursor.u8()?;
    let (start_index, mut indices) = match encoding {
        0 => (Some(cursor.u32()?), Vec::new()),
        1 => (Some(u32::from(cursor.u8()?)), Vec::new()),
        2 => (Some(u32::from(cursor.u16()?)), Vec::new()),
        128 => (None, cursor.u32_array("M3G explicit indices")?),
        129 => {
            let count = cursor.count("M3G explicit indices")?;
            (
                None,
                (0..count)
                    .map(|_| cursor.u8().map(u32::from))
                    .collect::<Result<_>>()?,
            )
        }
        130 => {
            let count = cursor.count("M3G explicit indices")?;
            (
                None,
                (0..count)
                    .map(|_| cursor.u16().map(u32::from))
                    .collect::<Result<_>>()?,
            )
        }
        value => {
            return Err(Error::InvalidValue {
                offset: cursor.offset - 1,
                field: "M3G triangle-strip encoding",
                value: u64::from(value),
            });
        }
    };
    let strip_lengths = cursor.u32_array("M3G strip lengths")?;
    let index_count = strip_lengths.iter().try_fold(0usize, |total, length| {
        total
            .checked_add(*length as usize)
            .ok_or(Error::InvalidValue {
                offset: cursor.offset,
                field: "M3G total strip length",
                value: u64::MAX,
            })
    })?;
    if let Some(start) = start_index {
        indices = (0..index_count)
            .map(|index| {
                start.checked_add(index as u32).ok_or(Error::InvalidValue {
                    offset: cursor.offset,
                    field: "M3G implicit triangle index",
                    value: u64::MAX,
                })
            })
            .collect::<Result<_>>()?;
    } else if indices.len() != index_count {
        return Err(Error::LengthMismatch {
            declared: index_count,
            actual: indices.len(),
        });
    }
    Ok(TriangleStripArray {
        object,
        encoding,
        indices,
        strip_lengths,
    })
}

fn mesh(cursor: &mut Cursor<'_>) -> Result<Mesh> {
    let node = node(cursor)?;
    let vertex_buffer = cursor.reference("M3G mesh vertex buffer")?;
    let submesh_count = cursor.count("M3G submesh count")?;
    let mut submeshes = Vec::with_capacity(submesh_count);
    for _ in 0..submesh_count {
        submeshes.push(Submesh {
            index_buffer: cursor.reference("M3G mesh index buffer")?,
            appearance: cursor.reference("M3G mesh appearance")?,
        });
    }
    Ok(Mesh {
        node,
        vertex_buffer,
        submeshes,
    })
}

fn group(cursor: &mut Cursor<'_>) -> Result<Group> {
    Ok(Group {
        node: node(cursor)?,
        children: cursor.references("M3G group children")?,
    })
}

fn light(cursor: &mut Cursor<'_>) -> Result<Light> {
    let node = node(cursor)?;
    let attenuation = [
        cursor.float("M3G light constant attenuation")?,
        cursor.float("M3G light linear attenuation")?,
        cursor.float("M3G light quadratic attenuation")?,
    ];
    if attenuation.iter().any(|value| *value < 0.0) || attenuation.iter().all(|value| *value == 0.0)
    {
        return Err(Error::InvalidValue {
            offset: cursor.offset - 12,
            field: "M3G light attenuation",
            value: u64::from(attenuation[0].to_bits()),
        });
    }
    let color = cursor.bytes(3)?.try_into().expect("three bytes");
    let mode_offset = cursor.offset;
    let mode = cursor.u8()?;
    if !matches!(mode, 128..=131) {
        return Err(Error::InvalidValue {
            offset: mode_offset,
            field: "M3G light mode",
            value: u64::from(mode),
        });
    }
    let intensity = cursor.float("M3G light intensity")?;
    if intensity < 0.0 {
        return Err(Error::InvalidValue {
            offset: cursor.offset - 4,
            field: "M3G light intensity",
            value: u64::from(intensity.to_bits()),
        });
    }
    let spot_angle_degrees = cursor.float("M3G light spot angle")?;
    if !(0.0..=90.0).contains(&spot_angle_degrees) {
        return Err(Error::InvalidValue {
            offset: cursor.offset - 4,
            field: "M3G light spot angle",
            value: u64::from(spot_angle_degrees.to_bits()),
        });
    }
    let spot_exponent = cursor.float("M3G light spot exponent")?;
    if !(0.0..=128.0).contains(&spot_exponent) {
        return Err(Error::InvalidValue {
            offset: cursor.offset - 4,
            field: "M3G light spot exponent",
            value: u64::from(spot_exponent.to_bits()),
        });
    }
    Ok(Light {
        node,
        attenuation,
        color,
        mode,
        intensity,
        spot_angle_degrees,
        spot_exponent,
    })
}

fn world(cursor: &mut Cursor<'_>) -> Result<World> {
    Ok(World {
        group: group(cursor)?,
        active_camera: cursor.reference("M3G active camera")?,
        background: cursor.reference("M3G world background")?,
    })
}

pub fn decode(file: &File) -> Result<Graph> {
    let flattened = file
        .sections
        .iter()
        .flat_map(|section| &section.objects)
        .collect::<Vec<_>>();
    let mut objects = Vec::with_capacity(flattened.len());
    for (zero_index, object) in flattened.into_iter().enumerate() {
        let object_index = zero_index as u32 + 1;
        let mut cursor = Cursor::new(&object.payload, object_index);
        let decoded = match object.object_type {
            ObjectType::Header => DecodedObject::Header,
            ObjectType::ExternalReference => DecodedObject::ExternalReference(
                String::from_utf8(object.payload[..object.payload.len() - 1].to_vec()).map_err(
                    |_| Error::InvalidUtf8 {
                        offset: 0,
                        field: "M3G external reference",
                    },
                )?,
            ),
            ObjectType::AnimationController => {
                DecodedObject::AnimationController(animation_controller(&mut cursor)?)
            }
            ObjectType::AnimationTrack => {
                DecodedObject::AnimationTrack(animation_track(&mut cursor)?)
            }
            ObjectType::Appearance => DecodedObject::Appearance(appearance(&mut cursor)?),
            ObjectType::CompositingMode => {
                DecodedObject::CompositingMode(compositing_mode(&mut cursor)?)
            }
            ObjectType::PolygonMode => DecodedObject::PolygonMode(polygon_mode(&mut cursor)?),
            ObjectType::Material => DecodedObject::Material(material(&mut cursor)?),
            ObjectType::Texture2D => DecodedObject::Texture2d(texture2d(&mut cursor)?),
            ObjectType::KeyframeSequence => {
                DecodedObject::KeyframeSequence(keyframe_sequence(&mut cursor)?)
            }
            ObjectType::VertexArray => DecodedObject::VertexArray(vertex_array(&mut cursor)?),
            ObjectType::VertexBuffer => DecodedObject::VertexBuffer(vertex_buffer(&mut cursor)?),
            ObjectType::TriangleStripArray => {
                DecodedObject::TriangleStripArray(triangle_strip_array(&mut cursor)?)
            }
            ObjectType::Mesh => DecodedObject::Mesh(mesh(&mut cursor)?),
            ObjectType::Light => DecodedObject::Light(light(&mut cursor)?),
            ObjectType::Group => DecodedObject::Group(group(&mut cursor)?),
            ObjectType::World => DecodedObject::World(world(&mut cursor)?),
            object_type => DecodedObject::Raw(object_type),
        };
        if !matches!(
            decoded,
            DecodedObject::Header | DecodedObject::ExternalReference(_) | DecodedObject::Raw(_)
        ) {
            cursor.finish()?;
        }
        objects.push(decoded);
    }
    Ok(Graph { objects })
}
