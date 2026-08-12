//! Packed PNG collection stored in the `g2d` resource.

use crate::cursor::Cursor;
use crate::writer::Writer;
use crate::{PackedPng, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct G2d {
    pub images: Vec<PackedPng>,
}

pub fn parse(data: &[u8]) -> Result<G2d> {
    let mut cursor = Cursor::new(data);
    let mut images = Vec::new();
    while !cursor.is_empty() {
        images.push(PackedPng::read(&mut cursor)?);
    }
    cursor.finish()?;
    Ok(G2d { images })
}

/// Re-encodes a pack. `write(&parse(blob)?)` must equal `blob` byte for byte.
///
/// The pack has no image count: images run to the end of the resource, so the
/// writer simply concatenates them.
pub fn write(pack: &G2d) -> Vec<u8> {
    let mut writer = Writer::new();
    for image in &pack.images {
        image.write(&mut writer);
    }
    writer.into_bytes()
}
