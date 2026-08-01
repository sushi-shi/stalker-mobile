//! Parser for the shared `objects` model/texture registry.

use crate::cursor::length_prefixed;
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
