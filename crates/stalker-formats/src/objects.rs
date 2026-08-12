//! Parser for the shared `objects` model/texture registry.

use crate::cursor::length_prefixed;
use crate::writer::Writer;
use crate::Result;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectDefinition {
    pub object_type: i8,
    pub subtype: i8,
    pub model: String,
    pub texture: String,
    pub render_mode: i8,
    pub flags: i8,
    pub scale_fixed_100: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectTable {
    pub objects: Vec<ObjectDefinition>,
}

pub fn parse(data: &[u8]) -> Result<ObjectTable> {
    let mut cursor = length_prefixed(data)?;
    let count = cursor.signed_byte_count("object")?;
    let mut objects = Vec::with_capacity(count);
    for _ in 0..count {
        objects.push(ObjectDefinition {
            object_type: cursor.i8()?,
            subtype: cursor.i8()?,
            model: cursor.java_string("model name")?,
            texture: cursor.java_string("texture name")?,
            render_mode: cursor.i8()?,
            flags: cursor.i8()?,
            scale_fixed_100: cursor.i32()?,
        });
    }
    cursor.finish()?;
    Ok(ObjectTable { objects })
}

/// Re-encodes a registry. `write(&parse(blob)?)` must equal `blob` byte for
/// byte.
pub fn write(table: &ObjectTable) -> Vec<u8> {
    let mut body = Writer::new();
    body.i8(table.objects.len() as i8);
    for object in &table.objects {
        body.i8(object.object_type)
            .i8(object.subtype)
            .java_string(&object.model)
            .java_string(&object.texture)
            .i8(object.render_mode)
            .i8(object.flags)
            .i32(object.scale_fixed_100);
    }
    let body = body.into_bytes();
    let mut writer = Writer::with_capacity(body.len() + 2);
    writer.u16(body.len() as u16).bytes(&body);
    writer.into_bytes()
}
