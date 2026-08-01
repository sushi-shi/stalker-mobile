//! Bounded parser for Mascot Capsule Micro3D version 3 `*.mbac` model and
//! `*.mtra` action-table resources.
//!
//! HI Corporation's public tooling guide identifies these as the final runtime
//! formats but does not publish their binary layout. Field interpretation was
//! cross-checked against the Apache-2.0 JL-Mod `Loader.java` implementation by
//! Yury Kharchenko and then validated against every matching game resource.
//! The unexplained 20-byte version-5 footer is deliberately preserved verbatim.

use crate::{Error, Result};

const FORMAT_VERSION: u8 = 5;
const FOOTER_LENGTH: usize = 20;
const VERTEX_COMPONENT_BITS: [u8; 4] = [8, 10, 13, 16];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Model {
    pub version: u8,
    pub vertex_format: u8,
    pub normal_format: u8,
    pub polygon_format: u8,
    pub bone_format: u8,
    pub texture_count: u16,
    pub color_count: u16,
    pub patterns: Vec<Pattern>,
    pub vertices: Vec<[i16; 3]>,
    pub normals: Vec<[i16; 3]>,
    pub colored_polygons: Vec<ColoredPolygon>,
    pub textured_polygons: Vec<TexturedPolygon>,
    pub bones: Vec<Bone>,
    pub footer: [u8; FOOTER_LENGTH],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pattern {
    pub colored_triangles: u16,
    pub colored_quads: u16,
    pub textures: Vec<PatternTexture>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PatternTexture {
    pub triangles: u16,
    pub quads: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColoredPolygon {
    pub material: u16,
    pub indices: Vec<u16>,
    pub color: [u16; 3],
    pub pattern_index: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TexturedPolygon {
    pub material: u16,
    pub indices: Vec<u16>,
    pub texcoords: Vec<[u16; 2]>,
    pub pattern_index: u16,
    pub texture_index: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bone {
    pub vertex_count: u16,
    pub parent_index: i16,
    /// Row-major 3x4 affine matrix in the format's native fixed-point units.
    pub transform: [i16; 12],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionTable {
    pub version: u8,
    pub bone_count: u16,
    pub transform_type_counts: [u16; 8],
    pub declared_data_size: u32,
    pub actions: Vec<Action>,
    pub footer: [u8; FOOTER_LENGTH],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Action {
    pub frame_count: u16,
    pub bones: Vec<BoneAction>,
    pub dynamic_patterns: Vec<DynamicPattern>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keyframe3 {
    pub frame: u16,
    pub value: [i16; 3],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Keyframe1 {
    pub frame: u16,
    pub value: i16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoneAction {
    Matrix([i16; 12]),
    Identity,
    TranslateScaleDirectionRoll {
        translation: Vec<Keyframe3>,
        scale: Vec<Keyframe3>,
        direction: Vec<Keyframe3>,
        roll: Vec<Keyframe1>,
    },
    StaticTranslateDirectionStaticRoll {
        translation: [i16; 3],
        direction: Vec<Keyframe3>,
        roll: i16,
    },
    DirectionRoll {
        direction: Vec<Keyframe3>,
        roll: Vec<Keyframe1>,
    },
    Direction {
        direction: Vec<Keyframe3>,
    },
    TranslateDirectionRoll {
        translation: Vec<Keyframe3>,
        direction: Vec<Keyframe3>,
        roll: Vec<Keyframe1>,
    },
}

impl BoneAction {
    pub fn transform_type(&self) -> u8 {
        match self {
            Self::Matrix(_) => 0,
            Self::Identity => 1,
            Self::TranslateScaleDirectionRoll { .. } => 2,
            Self::StaticTranslateDirectionStaticRoll { .. } => 3,
            Self::DirectionRoll { .. } => 4,
            Self::Direction { .. } => 5,
            Self::TranslateDirectionRoll { .. } => 6,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DynamicPattern {
    pub frame: u16,
    pub pattern_mask: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    /// Top-to-bottom RGBA8 pixels. Palette index zero is transparent because
    /// every game texture is constructed with `new Texture(path, true)`.
    pub rgba: Vec<u8>,
}

struct Reader<'a> {
    data: &'a [u8],
    offset: usize,
    bit_cache: u64,
    cached_bits: u8,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            offset: 0,
            bit_cache: 0,
            cached_bits: 0,
        }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.offset)
    }

    fn bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        let remaining = self.remaining();
        if remaining < count {
            return Err(Error::UnexpectedEof {
                offset: self.offset,
                needed: count,
                remaining,
            });
        }
        let start = self.offset;
        self.offset += count;
        Ok(&self.data[start..self.offset])
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.bytes(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_le_bytes(self.bytes(2)?.try_into().unwrap()))
    }

    fn i16(&mut self) -> Result<i16> {
        Ok(i16::from_le_bytes(self.bytes(2)?.try_into().unwrap()))
    }

    fn u32(&mut self) -> Result<u32> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }

    fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }

    fn bits(&mut self, count: u8, field: &'static str) -> Result<u32> {
        if count == 0 || count > 25 {
            return Err(Error::InvalidValue {
                offset: self.offset,
                field,
                value: u64::from(count),
            });
        }
        while self.cached_bits < count {
            self.bit_cache |= u64::from(self.u8()?) << self.cached_bits;
            self.cached_bits += 8;
        }
        let mask = (1_u64 << count) - 1;
        let value = (self.bit_cache & mask) as u32;
        self.bit_cache >>= count;
        self.cached_bits -= count;
        Ok(value)
    }

    fn signed_bits(&mut self, count: u8, field: &'static str) -> Result<i16> {
        let value = self.bits(count, field)?;
        let shift = 32 - u32::from(count);
        let signed = ((value << shift) as i32) >> shift;
        i16::try_from(signed).map_err(|_| Error::InvalidValue {
            offset: self.offset,
            field,
            value: u64::from(value),
        })
    }

    fn align(&mut self) {
        self.bit_cache = 0;
        self.cached_bits = 0;
    }

    fn finish(&self) -> Result<()> {
        let remaining = self.remaining();
        if remaining == 0 {
            Ok(())
        } else {
            Err(Error::TrailingBytes {
                offset: self.offset,
                remaining,
            })
        }
    }
}

fn invalid(offset: usize, field: &'static str, value: impl Into<u64>) -> Error {
    Error::InvalidValue {
        offset,
        field,
        value: value.into(),
    }
}

fn checked_total(a: u16, b: u16, offset: usize, field: &'static str) -> Result<usize> {
    usize::from(a)
        .checked_add(usize::from(b))
        .ok_or_else(|| invalid(offset, field, u64::MAX))
}

fn read_vertices(reader: &mut Reader<'_>, format: u8, count: u16) -> Result<Vec<[i16; 3]>> {
    let count = usize::from(count);
    let mut vertices = Vec::with_capacity(count);
    match format {
        1 => {
            for _ in 0..count {
                vertices.push([reader.i16()?, reader.i16()?, reader.i16()?]);
            }
        }
        2 => {
            while vertices.len() < count {
                let chunk = reader.bits(8, "vertex chunk")? as u8;
                let component_bits = VERTEX_COMPONENT_BITS[usize::from(chunk >> 6)];
                let chunk_count = usize::from(chunk & 0x3f) + 1;
                if chunk_count > count - vertices.len() {
                    return Err(invalid(
                        reader.offset,
                        "vertex chunk count",
                        chunk_count as u64,
                    ));
                }
                for _ in 0..chunk_count {
                    vertices.push([
                        reader.signed_bits(component_bits, "vertex x")?,
                        reader.signed_bits(component_bits, "vertex y")?,
                        reader.signed_bits(component_bits, "vertex z")?,
                    ]);
                }
            }
        }
        _ => return Err(invalid(4, "vertex format", format)),
    }
    reader.align();
    Ok(vertices)
}

fn read_normals(reader: &mut Reader<'_>, format: u8, count: u16) -> Result<Vec<[i16; 3]>> {
    let count = usize::from(count);
    let mut normals = Vec::with_capacity(count);
    match format {
        0 => {}
        1 => {
            for _ in 0..count {
                normals.push([reader.i16()?, reader.i16()?, reader.i16()?]);
            }
        }
        2 => {
            const AXES: [[i16; 3]; 6] = [
                [4096, 0, 0],
                [0, 4096, 0],
                [0, 0, 4096],
                [-4096, 0, 0],
                [0, -4096, 0],
                [0, 0, -4096],
            ];
            for _ in 0..count {
                let x_code = reader.bits(7, "normal x")?;
                if x_code == 64 {
                    let axis = reader.bits(3, "normal axis")? as usize;
                    let normal = AXES
                        .get(axis)
                        .copied()
                        .ok_or_else(|| invalid(reader.offset, "normal axis", axis as u64))?;
                    normals.push(normal);
                } else {
                    let sign_extend = |value: u32| ((value << 25) as i32 >> 25) * 64;
                    let x = sign_extend(x_code);
                    let y = sign_extend(reader.bits(7, "normal y")?);
                    let negative_z = reader.bits(1, "normal z sign")? != 0;
                    let squared = 4096_i32 * 4096 - x * x - y * y;
                    let mut z = if squared > 0 {
                        (f64::from(squared).sqrt().round()) as i32
                    } else {
                        0
                    };
                    if negative_z {
                        z = -z;
                    }
                    normals.push([x as i16, y as i16, z as i16]);
                }
            }
        }
        _ => return Err(invalid(5, "normal format", format)),
    }
    reader.align();
    Ok(normals)
}

fn read_indices(
    reader: &mut Reader<'_>,
    count: usize,
    bits: u8,
    vertex_count: u16,
) -> Result<Vec<u16>> {
    let mut indices = Vec::with_capacity(count);
    for _ in 0..count {
        let index = reader.bits(bits, "polygon vertex index")?;
        if index >= u32::from(vertex_count) {
            return Err(invalid(reader.offset, "polygon vertex index", index));
        }
        indices.push(index as u16);
    }
    Ok(indices)
}

fn read_colored_polygons(
    reader: &mut Reader<'_>,
    vertex_count: u16,
    color_count: u16,
    triangle_count: u16,
    quad_count: u16,
) -> Result<Vec<ColoredPolygon>> {
    if triangle_count == 0 && quad_count == 0 {
        return Ok(Vec::new());
    }
    let material_bits = reader.u8()?;
    let index_bits = reader.u8()?;
    let color_bits = reader.u8()?;
    let color_index_bits = reader.u8()?;
    let reserved = reader.u8()?;
    if reserved != 0 {
        return Err(invalid(
            reader.offset - 1,
            "colored polygon reserved byte",
            reserved,
        ));
    }
    let mut colors = Vec::with_capacity(usize::from(color_count));
    for _ in 0..color_count {
        colors.push([
            reader.bits(color_bits, "polygon color red")? as u16,
            reader.bits(color_bits, "polygon color green")? as u16,
            reader.bits(color_bits, "polygon color blue")? as u16,
        ]);
    }
    let total = checked_total(
        triangle_count,
        quad_count,
        reader.offset,
        "colored polygon count",
    )?;
    let mut polygons = Vec::with_capacity(total);
    for polygon_index in 0..total {
        let material = (reader.bits(material_bits, "colored polygon material")? as u16) << 1;
        if material & 0xfc09 != 0 {
            return Err(invalid(reader.offset, "colored polygon material", material));
        }
        let corners = if polygon_index < usize::from(triangle_count) {
            3
        } else {
            4
        };
        let indices = read_indices(reader, corners, index_bits, vertex_count)?;
        let color_index = reader.bits(color_index_bits, "polygon color index")? as usize;
        let color = colors
            .get(color_index)
            .copied()
            .ok_or_else(|| invalid(reader.offset, "polygon color index", color_index as u64))?;
        polygons.push(ColoredPolygon {
            material,
            indices,
            color,
            pattern_index: 0,
        });
    }
    Ok(polygons)
}

fn read_textured_polygons_v3(
    reader: &mut Reader<'_>,
    vertex_count: u16,
    triangle_count: u16,
    quad_count: u16,
) -> Result<Vec<TexturedPolygon>> {
    if triangle_count == 0 && quad_count == 0 {
        return Ok(Vec::new());
    }
    let material_bits = reader.u8()?;
    let index_bits = reader.u8()?;
    let uv_bits = reader.u8()?;
    let reserved = reader.u8()?;
    if reserved != 0 {
        return Err(invalid(
            reader.offset - 1,
            "textured polygon reserved byte",
            reserved,
        ));
    }
    let total = checked_total(
        triangle_count,
        quad_count,
        reader.offset,
        "textured polygon count",
    )?;
    let mut polygons = Vec::with_capacity(total);
    for polygon_index in 0..total {
        let material = reader.bits(material_bits, "textured polygon material")? as u16;
        if material & 0xfc08 != 0 {
            return Err(invalid(
                reader.offset,
                "textured polygon material",
                material,
            ));
        }
        let corners = if polygon_index < usize::from(triangle_count) {
            3
        } else {
            4
        };
        let indices = read_indices(reader, corners, index_bits, vertex_count)?;
        let mut texcoords = Vec::with_capacity(corners);
        for _ in 0..corners {
            texcoords.push([
                reader.bits(uv_bits, "texture coordinate u")? as u16,
                reader.bits(uv_bits, "texture coordinate v")? as u16,
            ]);
        }
        polygons.push(TexturedPolygon {
            material,
            indices,
            texcoords,
            pattern_index: 0,
            texture_index: 0,
        });
    }
    Ok(polygons)
}

fn assign_patterns(
    patterns: &[Pattern],
    triangle_counts: (u16, u16),
    colored: &mut [ColoredPolygon],
    textured: &mut [TexturedPolygon],
) -> Result<()> {
    let mut colored_triangle = 0usize;
    let mut colored_quad = usize::from(triangle_counts.0);
    let mut textured_triangle = 0usize;
    let mut textured_quad = usize::from(triangle_counts.1);
    for (pattern_index, pattern) in patterns.iter().enumerate() {
        for _ in 0..pattern.colored_triangles {
            let polygon = colored.get_mut(colored_triangle).ok_or_else(|| {
                invalid(0, "pattern colored triangle total", colored_triangle as u64)
            })?;
            polygon.pattern_index = pattern_index as u16;
            colored_triangle += 1;
        }
        for _ in 0..pattern.colored_quads {
            let polygon = colored
                .get_mut(colored_quad)
                .ok_or_else(|| invalid(0, "pattern colored quad total", colored_quad as u64))?;
            polygon.pattern_index = pattern_index as u16;
            colored_quad += 1;
        }
        for (texture_index, texture) in pattern.textures.iter().enumerate() {
            for _ in 0..texture.triangles {
                let polygon = textured.get_mut(textured_triangle).ok_or_else(|| {
                    invalid(
                        0,
                        "pattern textured triangle total",
                        textured_triangle as u64,
                    )
                })?;
                polygon.pattern_index = pattern_index as u16;
                polygon.texture_index = texture_index as u16;
                textured_triangle += 1;
            }
            for _ in 0..texture.quads {
                let polygon = textured.get_mut(textured_quad).ok_or_else(|| {
                    invalid(0, "pattern textured quad total", textured_quad as u64)
                })?;
                polygon.pattern_index = pattern_index as u16;
                polygon.texture_index = texture_index as u16;
                textured_quad += 1;
            }
        }
    }
    if colored_triangle != usize::from(triangle_counts.0)
        || colored_quad != colored.len()
        || textured_triangle != usize::from(triangle_counts.1)
        || textured_quad != textured.len()
    {
        return Err(invalid(0, "pattern polygon totals", u64::MAX));
    }
    Ok(())
}

fn read_footer(reader: &mut Reader<'_>) -> Result<[u8; FOOTER_LENGTH]> {
    let footer = reader.bytes(FOOTER_LENGTH)?.try_into().unwrap();
    reader.finish()?;
    Ok(footer)
}

pub fn parse_model(data: &[u8]) -> Result<Model> {
    let mut reader = Reader::new(data);
    if reader.bytes(2)? != b"MB" {
        return Err(Error::InvalidMagic { format: "MBAC" });
    }
    let version = reader.u8()?;
    if reader.u8()? != 0 || version != FORMAT_VERSION {
        return Err(invalid(2, "MBAC version", version));
    }
    let vertex_format = reader.u8()?;
    let normal_format = reader.u8()?;
    let polygon_format = reader.u8()?;
    let bone_format = reader.u8()?;
    if !matches!(vertex_format, 1 | 2) {
        return Err(invalid(4, "vertex format", vertex_format));
    }
    if normal_format > 2 {
        return Err(invalid(5, "normal format", normal_format));
    }
    if polygon_format != 3 {
        return Err(invalid(6, "polygon format", polygon_format));
    }
    if bone_format != 1 {
        return Err(invalid(7, "bone format", bone_format));
    }

    let vertex_count = reader.u16()?;
    let textured_triangle_count = reader.u16()?;
    let textured_quad_count = reader.u16()?;
    let bone_count = reader.u16()?;
    let colored_triangle_count = reader.u16()?;
    let colored_quad_count = reader.u16()?;
    let texture_count = reader.u16()?;
    let pattern_count = reader.u16()?;
    let color_count = reader.u16()?;
    if vertex_count > 21_845 {
        return Err(invalid(8, "vertex count", vertex_count));
    }
    if texture_count > 16 {
        return Err(invalid(20, "texture count", texture_count));
    }
    if pattern_count == 0 || pattern_count > 33 {
        return Err(invalid(22, "pattern count", pattern_count));
    }
    if color_count > 256 {
        return Err(invalid(24, "color count", color_count));
    }

    let mut patterns = Vec::with_capacity(usize::from(pattern_count));
    for _ in 0..pattern_count {
        let colored_triangles = reader.u16()?;
        let colored_quads = reader.u16()?;
        let mut textures = Vec::with_capacity(usize::from(texture_count));
        for _ in 0..texture_count {
            textures.push(PatternTexture {
                triangles: reader.u16()?,
                quads: reader.u16()?,
            });
        }
        patterns.push(Pattern {
            colored_triangles,
            colored_quads,
            textures,
        });
    }

    let vertices = read_vertices(&mut reader, vertex_format, vertex_count)?;
    let normals = read_normals(&mut reader, normal_format, vertex_count)?;
    let mut colored_polygons = read_colored_polygons(
        &mut reader,
        vertex_count,
        color_count,
        colored_triangle_count,
        colored_quad_count,
    )?;
    let mut textured_polygons = read_textured_polygons_v3(
        &mut reader,
        vertex_count,
        textured_triangle_count,
        textured_quad_count,
    )?;
    reader.align();
    assign_patterns(
        &patterns,
        (colored_triangle_count, textured_triangle_count),
        &mut colored_polygons,
        &mut textured_polygons,
    )?;

    let mut bones = Vec::with_capacity(usize::from(bone_count));
    let mut assigned_vertices = 0usize;
    for _ in 0..bone_count {
        let bone_vertex_count = reader.u16()?;
        let parent_index = reader.i16()?;
        if parent_index < -1 || parent_index >= bone_count as i16 {
            return Err(invalid(
                reader.offset - 2,
                "bone parent index",
                parent_index as u16,
            ));
        }
        let mut transform = [0i16; 12];
        for component in &mut transform {
            *component = reader.i16()?;
        }
        assigned_vertices += usize::from(bone_vertex_count);
        bones.push(Bone {
            vertex_count: bone_vertex_count,
            parent_index,
            transform,
        });
    }
    if assigned_vertices != usize::from(vertex_count) {
        return Err(invalid(
            reader.offset,
            "bone vertex total",
            assigned_vertices as u64,
        ));
    }
    let footer = read_footer(&mut reader)?;
    Ok(Model {
        version,
        vertex_format,
        normal_format,
        polygon_format,
        bone_format,
        texture_count,
        color_count,
        patterns,
        vertices,
        normals,
        colored_polygons,
        textured_polygons,
        bones,
        footer,
    })
}

fn read_keyframes3(reader: &mut Reader<'_>, field: &'static str) -> Result<Vec<Keyframe3>> {
    let count = reader.u16()?;
    if usize::from(count) > reader.remaining() / 8 {
        return Err(invalid(reader.offset - 2, field, count));
    }
    let mut keyframes = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        keyframes.push(Keyframe3 {
            frame: reader.u16()?,
            value: [reader.i16()?, reader.i16()?, reader.i16()?],
        });
    }
    Ok(keyframes)
}

fn read_keyframes1(reader: &mut Reader<'_>, field: &'static str) -> Result<Vec<Keyframe1>> {
    let count = reader.u16()?;
    if usize::from(count) > reader.remaining() / 4 {
        return Err(invalid(reader.offset - 2, field, count));
    }
    let mut keyframes = Vec::with_capacity(usize::from(count));
    for _ in 0..count {
        keyframes.push(Keyframe1 {
            frame: reader.u16()?,
            value: reader.i16()?,
        });
    }
    Ok(keyframes)
}

fn read_bone_action(reader: &mut Reader<'_>) -> Result<BoneAction> {
    let offset = reader.offset;
    match reader.u8()? {
        0 => {
            let mut matrix = [0i16; 12];
            for component in &mut matrix {
                *component = reader.i16()?;
            }
            Ok(BoneAction::Matrix(matrix))
        }
        1 => Ok(BoneAction::Identity),
        2 => Ok(BoneAction::TranslateScaleDirectionRoll {
            translation: read_keyframes3(reader, "translation keyframe count")?,
            scale: read_keyframes3(reader, "scale keyframe count")?,
            direction: read_keyframes3(reader, "direction keyframe count")?,
            roll: read_keyframes1(reader, "roll keyframe count")?,
        }),
        3 => Ok(BoneAction::StaticTranslateDirectionStaticRoll {
            translation: [reader.i16()?, reader.i16()?, reader.i16()?],
            direction: read_keyframes3(reader, "direction keyframe count")?,
            roll: reader.i16()?,
        }),
        4 => Ok(BoneAction::DirectionRoll {
            direction: read_keyframes3(reader, "direction keyframe count")?,
            roll: read_keyframes1(reader, "roll keyframe count")?,
        }),
        5 => Ok(BoneAction::Direction {
            direction: read_keyframes3(reader, "direction keyframe count")?,
        }),
        6 => Ok(BoneAction::TranslateDirectionRoll {
            translation: read_keyframes3(reader, "translation keyframe count")?,
            direction: read_keyframes3(reader, "direction keyframe count")?,
            roll: read_keyframes1(reader, "roll keyframe count")?,
        }),
        value => Err(invalid(offset, "bone action transform type", value)),
    }
}

fn validate_action_keyframes(action: &Action) -> Result<()> {
    let valid = |frame: u16| frame <= action.frame_count;
    for bone in &action.bones {
        let (translation, scale, direction, roll): (
            &[Keyframe3],
            &[Keyframe3],
            &[Keyframe3],
            &[Keyframe1],
        ) = match bone {
            BoneAction::Matrix(_) | BoneAction::Identity => (&[], &[], &[], &[]),
            BoneAction::TranslateScaleDirectionRoll {
                translation,
                scale,
                direction,
                roll,
            } => (translation, scale, direction, roll),
            BoneAction::StaticTranslateDirectionStaticRoll { direction, .. }
            | BoneAction::Direction { direction } => (&[], &[], direction, &[]),
            BoneAction::DirectionRoll { direction, roll } => (&[], &[], direction, roll),
            BoneAction::TranslateDirectionRoll {
                translation,
                direction,
                roll,
            } => (translation, &[], direction, roll),
        };
        for frame in translation
            .iter()
            .chain(scale)
            .chain(direction)
            .map(|key| key.frame)
            .chain(roll.iter().map(|key| key.frame))
        {
            if !valid(frame) {
                return Err(invalid(0, "action keyframe", frame));
            }
        }
    }
    for dynamic in &action.dynamic_patterns {
        if !valid(dynamic.frame) {
            return Err(invalid(0, "dynamic pattern frame", dynamic.frame));
        }
    }
    Ok(())
}

pub fn parse_action_table(data: &[u8]) -> Result<ActionTable> {
    let mut reader = Reader::new(data);
    if reader.bytes(2)? != b"MT" {
        return Err(Error::InvalidMagic { format: "MTRA" });
    }
    let version = reader.u8()?;
    if reader.u8()? != 0 || version != FORMAT_VERSION {
        return Err(invalid(2, "MTRA version", version));
    }
    let action_count = reader.u16()?;
    let bone_count = reader.u16()?;
    let mut transform_type_counts = [0u16; 8];
    for count in &mut transform_type_counts {
        *count = reader.u16()?;
    }
    if transform_type_counts[7] != 0 {
        return Err(invalid(
            22,
            "transform type 7 count",
            transform_type_counts[7],
        ));
    }
    let declared_data_size = reader.u32()?;
    let mut actions = Vec::with_capacity(usize::from(action_count));
    let mut observed_type_counts = [0usize; 8];
    for _ in 0..action_count {
        let frame_count = reader.u16()?;
        let mut bones = Vec::with_capacity(usize::from(bone_count));
        for _ in 0..bone_count {
            let bone = read_bone_action(&mut reader)?;
            observed_type_counts[usize::from(bone.transform_type())] += 1;
            bones.push(bone);
        }
        let dynamic_count = reader.u16()?;
        if usize::from(dynamic_count) > reader.remaining() / 6 {
            return Err(invalid(
                reader.offset - 2,
                "dynamic pattern count",
                dynamic_count,
            ));
        }
        let mut dynamic_patterns = Vec::with_capacity(usize::from(dynamic_count));
        for _ in 0..dynamic_count {
            dynamic_patterns.push(DynamicPattern {
                frame: reader.u16()?,
                pattern_mask: reader.u32()?,
            });
        }
        let action = Action {
            frame_count,
            bones,
            dynamic_patterns,
        };
        validate_action_keyframes(&action)?;
        actions.push(action);
    }
    for (transform_type, (&declared, &observed)) in transform_type_counts
        .iter()
        .zip(&observed_type_counts)
        .enumerate()
    {
        if usize::from(declared) != observed {
            return Err(invalid(
                8 + transform_type * 2,
                "transform type count",
                observed as u64,
            ));
        }
    }
    let footer = read_footer(&mut reader)?;
    Ok(ActionTable {
        version,
        bone_count,
        transform_type_counts,
        declared_data_size,
        actions,
        footer,
    })
}

pub fn parse_texture(data: &[u8]) -> Result<Texture> {
    let mut reader = Reader::new(data);
    if reader.bytes(2)? != b"BM" {
        return Err(Error::InvalidMagic {
            format: "Mascot BMP texture",
        });
    }
    let declared_size = reader.u32()? as usize;
    if declared_size != data.len() {
        return Err(Error::LengthMismatch {
            declared: declared_size,
            actual: data.len(),
        });
    }
    let _reserved = reader.u32()?;
    let raster_offset = reader.u32()? as usize;
    let dib_size = reader.u32()?;
    let (width, signed_height, palette_entry_size, color_count) = match dib_size {
        12 => {
            let width = u32::from(reader.u16()?);
            let height = i32::from(reader.u16()?);
            let planes = reader.u16()?;
            let bits_per_pixel = reader.u16()?;
            if planes != 1 || bits_per_pixel != 8 {
                return Err(invalid(22, "Mascot BMP layout", bits_per_pixel));
            }
            (width, height, 3usize, 256usize)
        }
        40 => {
            let width = reader.i32()?;
            let height = reader.i32()?;
            let planes = reader.u16()?;
            let bits_per_pixel = reader.u16()?;
            let compression = reader.u32()?;
            let _image_size = reader.u32()?;
            let _x_pixels_per_meter = reader.i32()?;
            let _y_pixels_per_meter = reader.i32()?;
            let colors_used = reader.u32()?;
            let _important_colors = reader.u32()?;
            if width <= 0 || planes != 1 || bits_per_pixel != 8 || compression != 0 {
                return Err(invalid(18, "Mascot BMP layout", bits_per_pixel));
            }
            (
                width as u32,
                height,
                4usize,
                if colors_used == 0 {
                    256
                } else {
                    usize::try_from(colors_used.min(256)).unwrap()
                },
            )
        }
        value => return Err(invalid(14, "Mascot BMP DIB header size", value)),
    };
    if signed_height == 0 {
        return Err(invalid(22, "Mascot BMP height", 0u8));
    }
    let height = signed_height.unsigned_abs();
    let palette_offset = 14usize
        .checked_add(dib_size as usize)
        .ok_or_else(|| invalid(14, "Mascot BMP palette offset", u64::MAX))?;
    let palette_bytes = color_count
        .checked_mul(palette_entry_size)
        .ok_or_else(|| invalid(palette_offset, "Mascot BMP palette size", u64::MAX))?;
    let palette_end = palette_offset
        .checked_add(palette_bytes)
        .ok_or_else(|| invalid(palette_offset, "Mascot BMP palette end", u64::MAX))?;
    if raster_offset < palette_end || palette_end > data.len() {
        return Err(invalid(
            10,
            "Mascot BMP raster offset",
            raster_offset as u64,
        ));
    }
    let stride = usize::try_from((width + 3) & !3).unwrap();
    let raster_bytes = stride
        .checked_mul(height as usize)
        .ok_or_else(|| invalid(raster_offset, "Mascot BMP raster size", u64::MAX))?;
    if raster_offset
        .checked_add(raster_bytes)
        .is_none_or(|end| end > data.len())
    {
        return Err(Error::UnexpectedEof {
            offset: raster_offset,
            needed: raster_bytes,
            remaining: data.len().saturating_sub(raster_offset),
        });
    }
    let pixel_count = usize::try_from(width)
        .unwrap()
        .checked_mul(height as usize)
        .ok_or_else(|| invalid(raster_offset, "Mascot BMP pixel count", u64::MAX))?;
    let mut rgba = Vec::with_capacity(pixel_count * 4);
    for output_y in 0..height as usize {
        let source_y = if signed_height > 0 {
            height as usize - 1 - output_y
        } else {
            output_y
        };
        let row = raster_offset + source_y * stride;
        for x in 0..width as usize {
            let palette_index = usize::from(data[row + x]);
            if palette_index >= color_count {
                return Err(invalid(
                    row + x,
                    "Mascot BMP palette index",
                    palette_index as u64,
                ));
            }
            let palette = palette_offset + palette_index * palette_entry_size;
            rgba.extend_from_slice(&[
                data[palette + 2],
                data[palette + 1],
                data[palette],
                if palette_index == 0 { 0 } else { 255 },
            ]);
        }
    }
    Ok(Texture {
        width,
        height,
        rgba,
    })
}
