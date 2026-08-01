//! Parser for the custom `*.z1` mesh format used by the JSR-184 build.

use crate::cursor::Cursor;
use crate::Result;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Material {
    pub texture: String,
    pub alpha_threshold_percent: i8,
    pub blending_mode: i8,
    pub flags: i8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Triangle {
    pub material_index: i8,
    pub strip_length: i8,
    pub position_indices: [i16; 3],
    pub normal_indices: [i16; 3],
    pub texcoord_indices: [i16; 3],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mesh {
    pub header: i32,
    pub position_bias: [i32; 3],
    pub materials: Vec<Material>,
    pub positions: Vec<[i8; 3]>,
    pub normals: Vec<[i8; 3]>,
    pub texcoord_bias: [i32; 2],
    pub texcoord_scale: i32,
    pub texcoords: Vec<[u8; 2]>,
    pub triangles: Vec<Triangle>,
}

fn i8_triplet(cursor: &mut Cursor<'_>) -> Result<[i8; 3]> {
    Ok([cursor.i8()?, cursor.i8()?, cursor.i8()?])
}

fn i16_triplet(cursor: &mut Cursor<'_>) -> Result<[i16; 3]> {
    Ok([cursor.i16()?, cursor.i16()?, cursor.i16()?])
}

pub fn parse(data: &[u8]) -> Result<Mesh> {
    let mut cursor = Cursor::new(data);
    let header = cursor.i32()?;
    let position_bias = [cursor.i32()?, cursor.i32()?, cursor.i32()?];

    let material_count = cursor.signed_byte_count("material")?;
    let mut materials = Vec::with_capacity(material_count);
    for _ in 0..material_count {
        materials.push(Material {
            texture: cursor.java_string("texture name")?,
            alpha_threshold_percent: cursor.i8()?,
            blending_mode: cursor.i8()?,
            flags: cursor.i8()?,
        });
    }

    let position_count = cursor.signed_short_count("position")?;
    let mut positions = Vec::with_capacity(position_count);
    for _ in 0..position_count {
        positions.push(i8_triplet(&mut cursor)?);
    }

    let normal_count = cursor.signed_short_count("normal")?;
    let mut normals = Vec::with_capacity(normal_count);
    for _ in 0..normal_count {
        normals.push(i8_triplet(&mut cursor)?);
    }

    let texcoord_bias = [cursor.i32()?, cursor.i32()?];
    let texcoord_scale = cursor.i32()?;
    let texcoord_count = cursor.signed_short_count("texture coordinate")?;
    let mut texcoords = Vec::with_capacity(texcoord_count);
    for _ in 0..texcoord_count {
        texcoords.push([cursor.u8()?, cursor.u8()?]);
    }

    let triangle_count = cursor.signed_short_count("triangle")?;
    let mut material_indices = Vec::with_capacity(triangle_count);
    let mut strip_lengths = Vec::with_capacity(triangle_count);
    for _ in 0..triangle_count {
        material_indices.push(cursor.i8()?);
        strip_lengths.push(cursor.i8()?);
    }
    let mut position_indices = Vec::with_capacity(triangle_count);
    for _ in 0..triangle_count {
        position_indices.push(i16_triplet(&mut cursor)?);
    }
    let mut normal_indices = Vec::with_capacity(triangle_count);
    for _ in 0..triangle_count {
        normal_indices.push(i16_triplet(&mut cursor)?);
    }
    let mut texcoord_indices = Vec::with_capacity(triangle_count);
    for _ in 0..triangle_count {
        texcoord_indices.push(i16_triplet(&mut cursor)?);
    }
    let triangles = (0..triangle_count)
        .map(|index| Triangle {
            material_index: material_indices[index],
            strip_length: strip_lengths[index],
            position_indices: position_indices[index],
            normal_indices: normal_indices[index],
            texcoord_indices: texcoord_indices[index],
        })
        .collect();

    cursor.finish()?;
    Ok(Mesh {
        header,
        position_bias,
        materials,
        positions,
        normals,
        texcoord_bias,
        texcoord_scale,
        texcoords,
        triangles,
    })
}
