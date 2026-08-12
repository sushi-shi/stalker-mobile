//! Parser for the monolithic `d` bootstrap resource.
//!
//! The pack contains two bitmap-font atlases, encoded text tables, and sprite
//! atlas/composition metadata. User-facing text is represented as glyph indices.

use crate::cursor::Cursor;
use crate::writer::Writer;
use crate::{PackedPng, Result};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BitmapFont {
    pub glyph_x: Vec<i8>,
    pub glyph_y: Vec<i8>,
    pub glyph_width: Vec<i8>,
    pub height: i8,
    pub fallback_width: i8,
    pub spacing: i8,
    pub atlas: PackedPng,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextTable {
    pub offsets: Vec<i16>,
    pub glyph_indices: Vec<u8>,
}

impl TextTable {
    pub fn entry(&self, index: usize) -> Option<&[u8]> {
        let start = usize::try_from(*self.offsets.get(index)?).ok()?;
        let end = usize::try_from(*self.offsets.get(index + 1)?).ok()?;
        self.glyph_indices.get(start..end)
    }

    pub fn entry_count(&self) -> usize {
        self.offsets.len().saturating_sub(1)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteTable {
    pub image_indices: Vec<i8>,
    pub source_x: Vec<i16>,
    pub source_y: Vec<i16>,
    pub width: Vec<i16>,
    pub height: Vec<i16>,
    pub transforms: Vec<i8>,
    pub group_offsets: Vec<i16>,
    pub composition_sprite: Vec<i16>,
    pub composition_x: Vec<i16>,
    pub composition_y: Vec<i16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataPack {
    pub fonts: Vec<BitmapFont>,
    pub text: TextTable,
    pub sprites: SpriteTable,
}

fn i8_vec(cursor: &mut Cursor<'_>, length: usize) -> Result<Vec<i8>> {
    (0..length).map(|_| cursor.i8()).collect()
}

fn i16_vec(cursor: &mut Cursor<'_>, length: usize) -> Result<Vec<i16>> {
    (0..length).map(|_| cursor.i16()).collect()
}

fn font(cursor: &mut Cursor<'_>) -> Result<BitmapFont> {
    let glyph_count = cursor.u8()? as usize;
    Ok(BitmapFont {
        glyph_x: i8_vec(cursor, glyph_count)?,
        glyph_y: i8_vec(cursor, glyph_count)?,
        glyph_width: i8_vec(cursor, glyph_count)?,
        height: cursor.i8()?,
        fallback_width: cursor.i8()?,
        spacing: cursor.i8()?,
        atlas: PackedPng::read(cursor)?,
    })
}

fn parse_with_font_count(data: &[u8], font_count: usize) -> Result<DataPack> {
    let mut cursor = Cursor::new(data);
    let mut fonts = Vec::with_capacity(font_count);
    for _ in 0..font_count {
        fonts.push(font(&mut cursor)?);
    }

    let offset_count = cursor.u16()? as usize;
    let offsets = i16_vec(&mut cursor, offset_count)?;
    let glyph_count = cursor.u16()? as usize;
    let glyph_indices = cursor.bytes(glyph_count)?.to_vec();
    let text = TextTable {
        offsets,
        glyph_indices,
    };

    let sprite_count = cursor.signed_short_count("sprite")?;
    let image_indices = i8_vec(&mut cursor, sprite_count)?;
    let source_x = i16_vec(&mut cursor, sprite_count)?;
    let source_y = i16_vec(&mut cursor, sprite_count)?;
    let width = i16_vec(&mut cursor, sprite_count)?;
    let height = i16_vec(&mut cursor, sprite_count)?;
    let transforms = i8_vec(&mut cursor, sprite_count)?;
    let group_offset_count = cursor.signed_short_count("sprite group offset")?;
    let group_offsets = i16_vec(&mut cursor, group_offset_count)?;
    let composition_count = cursor.signed_short_count("sprite composition")?;
    let composition_sprite = i16_vec(&mut cursor, composition_count)?;
    let composition_x = i16_vec(&mut cursor, composition_count)?;
    let composition_y = i16_vec(&mut cursor, composition_count)?;
    let sprites = SpriteTable {
        image_indices,
        source_x,
        source_y,
        width,
        height,
        transforms,
        group_offsets,
        composition_sprite,
        composition_x,
        composition_y,
    };

    cursor.finish()?;
    Ok(DataPack {
        fonts,
        text,
        sprites,
    })
}

/// Parses both known layouts. Normal/high-end builds store two fonts; the
/// Motorola L6 branch stores one and begins the text table immediately after it.
pub fn parse(data: &[u8]) -> Result<DataPack> {
    parse_with_font_count(data, 2).or_else(|_| parse_with_font_count(data, 1))
}

fn i8_slice(writer: &mut Writer, values: &[i8]) {
    for value in values {
        writer.i8(*value);
    }
}

fn i16_slice(writer: &mut Writer, values: &[i16]) {
    for value in values {
        writer.i16(*value);
    }
}

/// Re-encodes a pack. `write(&parse(blob)?)` must equal `blob` byte for byte.
///
/// The font count is not stored in the file; it is the layout difference
/// between the two known branches, so the writer takes it from `fonts.len()`.
pub fn write(pack: &DataPack) -> Vec<u8> {
    let mut writer = Writer::new();
    for font in &pack.fonts {
        writer.u8(font.glyph_x.len() as u8);
        i8_slice(&mut writer, &font.glyph_x);
        i8_slice(&mut writer, &font.glyph_y);
        i8_slice(&mut writer, &font.glyph_width);
        writer
            .i8(font.height)
            .i8(font.fallback_width)
            .i8(font.spacing);
        font.atlas.write(&mut writer);
    }

    writer.u16(pack.text.offsets.len() as u16);
    i16_slice(&mut writer, &pack.text.offsets);
    writer
        .u16(pack.text.glyph_indices.len() as u16)
        .bytes(&pack.text.glyph_indices);

    let sprites = &pack.sprites;
    writer.i16(sprites.image_indices.len() as i16);
    i8_slice(&mut writer, &sprites.image_indices);
    i16_slice(&mut writer, &sprites.source_x);
    i16_slice(&mut writer, &sprites.source_y);
    i16_slice(&mut writer, &sprites.width);
    i16_slice(&mut writer, &sprites.height);
    i8_slice(&mut writer, &sprites.transforms);
    writer.i16(sprites.group_offsets.len() as i16);
    i16_slice(&mut writer, &sprites.group_offsets);
    writer.i16(sprites.composition_sprite.len() as i16);
    i16_slice(&mut writer, &sprites.composition_sprite);
    i16_slice(&mut writer, &sprites.composition_x);
    i16_slice(&mut writer, &sprites.composition_y);
    writer.into_bytes()
}
