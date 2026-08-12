//! Structural parser for the JSR-184 Mobile 3D Graphics (`.m3g`) container.
//!
//! The object payloads remain byte-exact until the subset used by the game has
//! been decoded and checked against the Java ME runtime. This module still
//! validates the complete container: signature, section lengths, compression,
//! Adler-32 checksums, object framing, file header, and external references.

use crate::writer::Writer;
use crate::{Error, Result};
use flate2::read::ZlibDecoder;
use std::collections::BTreeMap;
use std::io::Read;

pub const SIGNATURE: &[u8; 12] = b"\xABJSR184\xBB\r\n\x1A\n";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Compression {
    Uncompressed,
    Zlib,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum ObjectType {
    Header,
    AnimationController,
    AnimationTrack,
    Appearance,
    Background,
    Camera,
    CompositingMode,
    Fog,
    PolygonMode,
    Group,
    Image2D,
    TriangleStripArray,
    Light,
    Material,
    Mesh,
    MorphingMesh,
    SkinnedMesh,
    Texture2D,
    Sprite3D,
    KeyframeSequence,
    VertexArray,
    VertexBuffer,
    World,
    ExternalReference,
    Unknown(u8),
}

impl ObjectType {
    pub fn from_id(id: u8) -> Self {
        match id {
            0 => Self::Header,
            1 => Self::AnimationController,
            2 => Self::AnimationTrack,
            3 => Self::Appearance,
            4 => Self::Background,
            5 => Self::Camera,
            6 => Self::CompositingMode,
            7 => Self::Fog,
            8 => Self::PolygonMode,
            9 => Self::Group,
            10 => Self::Image2D,
            11 => Self::TriangleStripArray,
            12 => Self::Light,
            13 => Self::Material,
            14 => Self::Mesh,
            15 => Self::MorphingMesh,
            16 => Self::SkinnedMesh,
            17 => Self::Texture2D,
            18 => Self::Sprite3D,
            19 => Self::KeyframeSequence,
            20 => Self::VertexArray,
            21 => Self::VertexBuffer,
            22 => Self::World,
            255 => Self::ExternalReference,
            value => Self::Unknown(value),
        }
    }

    pub fn id(self) -> u8 {
        match self {
            Self::Header => 0,
            Self::AnimationController => 1,
            Self::AnimationTrack => 2,
            Self::Appearance => 3,
            Self::Background => 4,
            Self::Camera => 5,
            Self::CompositingMode => 6,
            Self::Fog => 7,
            Self::PolygonMode => 8,
            Self::Group => 9,
            Self::Image2D => 10,
            Self::TriangleStripArray => 11,
            Self::Light => 12,
            Self::Material => 13,
            Self::Mesh => 14,
            Self::MorphingMesh => 15,
            Self::SkinnedMesh => 16,
            Self::Texture2D => 17,
            Self::Sprite3D => 18,
            Self::KeyframeSequence => 19,
            Self::VertexArray => 20,
            Self::VertexBuffer => 21,
            Self::World => 22,
            Self::ExternalReference => 255,
            Self::Unknown(value) => value,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Header => "Header",
            Self::AnimationController => "AnimationController",
            Self::AnimationTrack => "AnimationTrack",
            Self::Appearance => "Appearance",
            Self::Background => "Background",
            Self::Camera => "Camera",
            Self::CompositingMode => "CompositingMode",
            Self::Fog => "Fog",
            Self::PolygonMode => "PolygonMode",
            Self::Group => "Group",
            Self::Image2D => "Image2D",
            Self::TriangleStripArray => "TriangleStripArray",
            Self::Light => "Light",
            Self::Material => "Material",
            Self::Mesh => "Mesh",
            Self::MorphingMesh => "MorphingMesh",
            Self::SkinnedMesh => "SkinnedMesh",
            Self::Texture2D => "Texture2D",
            Self::Sprite3D => "Sprite3D",
            Self::KeyframeSequence => "KeyframeSequence",
            Self::VertexArray => "VertexArray",
            Self::VertexBuffer => "VertexBuffer",
            Self::World => "World",
            Self::ExternalReference => "ExternalReference",
            Self::Unknown(_) => "Unknown",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Object {
    pub uncompressed_offset: usize,
    pub object_type: ObjectType,
    pub payload: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub file_offset: usize,
    pub compression: Compression,
    pub total_length: u32,
    pub uncompressed_length: u32,
    pub stored_checksum: u32,
    pub compressed_payload_length: usize,
    /// The section payload exactly as stored. A zlib section cannot be
    /// re-deflated to the same bytes, so the original stream is retained
    /// verbatim and byte-exactness is proved on the uncompressed payload with
    /// [`Section::uncompressed_payload`] instead.
    pub compressed_payload: Vec<u8>,
    pub objects: Vec<Object>,
}

impl Section {
    /// Inflates the stored payload, or clones it for an uncompressed section.
    pub fn uncompressed_payload(&self) -> Result<Vec<u8>> {
        match self.compression {
            Compression::Uncompressed => Ok(self.compressed_payload.clone()),
            Compression::Zlib => {
                let mut decoded = Vec::with_capacity(self.uncompressed_length as usize);
                ZlibDecoder::new(self.compressed_payload.as_slice())
                    .read_to_end(&mut decoded)
                    .map_err(|_| Error::Decompression {
                        offset: self.file_offset + 9,
                    })?;
                Ok(decoded)
            }
        }
    }

    /// Re-encodes the section's object stream. This must equal
    /// [`Section::uncompressed_payload`] byte for byte.
    pub fn write_objects(&self) -> Vec<u8> {
        let mut writer = Writer::new();
        for object in &self.objects {
            writer
                .u8(object.object_type.id())
                .u32_le(object.payload.len() as u32)
                .bytes(&object.payload);
        }
        writer.into_bytes()
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Header {
    pub major_version: u8,
    pub minor_version: u8,
    pub has_external_references: bool,
    pub total_file_size: u32,
    pub approximate_content_size: u32,
    pub authoring_field: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct File {
    pub header: Header,
    pub sections: Vec<Section>,
    pub external_references: Vec<String>,
}

impl File {
    pub fn object_counts(&self) -> BTreeMap<ObjectType, usize> {
        let mut counts = BTreeMap::new();
        for object in self.sections.iter().flat_map(|section| &section.objects) {
            *counts.entry(object.object_type).or_insert(0) += 1;
        }
        counts
    }

    pub fn object_count(&self) -> usize {
        self.sections
            .iter()
            .map(|section| section.objects.len())
            .sum()
    }
}

fn read_u32(data: &[u8], offset: usize) -> Result<u32> {
    let bytes = data.get(offset..offset + 4).ok_or(Error::UnexpectedEof {
        offset,
        needed: 4,
        remaining: data.len().saturating_sub(offset),
    })?;
    Ok(u32::from_le_bytes(bytes.try_into().expect("four bytes")))
}

/// Adler-32 over a section's header and payload, matching the M3G file format.
pub fn section_checksum(data: &[u8]) -> u32 {
    adler32(data)
}

fn adler32(data: &[u8]) -> u32 {
    const MODULUS: u32 = 65_521;
    let mut low = 1u32;
    let mut high = 0u32;
    for byte in data {
        low = (low + u32::from(*byte)) % MODULUS;
        high = (high + low) % MODULUS;
    }
    (high << 16) | low
}

fn nul_string(data: &[u8], offset: usize, field: &'static str) -> Result<String> {
    let terminator = data
        .iter()
        .position(|byte| *byte == 0)
        .ok_or(Error::MissingTerminator { offset, field })?;
    if terminator + 1 != data.len() {
        return Err(Error::TrailingBytes {
            offset: offset + terminator + 1,
            remaining: data.len() - terminator - 1,
        });
    }
    String::from_utf8(data[..terminator].to_vec()).map_err(|_| Error::InvalidUtf8 { offset, field })
}

/// Decodes a Header object payload. The declared total file size is checked by
/// the caller, which is the only place the real length is known.
pub fn read_header_payload(payload: &[u8], payload_offset: usize) -> Result<Header> {
    if payload.len() < 12 {
        return Err(Error::UnexpectedEof {
            offset: payload_offset,
            needed: 12,
            remaining: payload.len(),
        });
    }
    let has_external_references = match payload[2] {
        0 => false,
        1 => true,
        value => {
            return Err(Error::InvalidValue {
                offset: payload_offset + 2,
                field: "M3G external-reference flag",
                value: u64::from(value),
            });
        }
    };
    Ok(Header {
        major_version: payload[0],
        minor_version: payload[1],
        has_external_references,
        total_file_size: read_u32(payload, 3)?,
        approximate_content_size: read_u32(payload, 7)?,
        authoring_field: nul_string(&payload[11..], payload_offset + 11, "M3G authoring field")?,
    })
}

fn parse_header(object: &Object, input_length: usize) -> Result<Header> {
    let header = read_header_payload(&object.payload, object.uncompressed_offset + 5)?;
    if header.total_file_size as usize != input_length {
        return Err(Error::LengthMismatch {
            declared: header.total_file_size as usize,
            actual: input_length,
        });
    }
    Ok(header)
}

fn parse_objects(data: &[u8]) -> Result<Vec<Object>> {
    let mut objects = Vec::new();
    let mut offset = 0usize;
    while offset < data.len() {
        let object_type = *data.get(offset).ok_or(Error::UnexpectedEof {
            offset,
            needed: 1,
            remaining: 0,
        })?;
        let payload_length = read_u32(data, offset + 1)? as usize;
        let payload_offset = offset + 5;
        let payload = data
            .get(payload_offset..payload_offset + payload_length)
            .ok_or(Error::UnexpectedEof {
                offset: payload_offset,
                needed: payload_length,
                remaining: data.len().saturating_sub(payload_offset),
            })?;
        objects.push(Object {
            uncompressed_offset: offset,
            object_type: ObjectType::from_id(object_type),
            payload: payload.to_vec(),
        });
        offset = payload_offset + payload_length;
    }
    Ok(objects)
}

pub fn parse(data: &[u8]) -> Result<File> {
    if !data.starts_with(SIGNATURE) {
        return Err(Error::InvalidMagic { format: "M3G" });
    }
    let mut sections = Vec::new();
    let mut offset = SIGNATURE.len();
    while offset < data.len() {
        if data.len() - offset < 13 {
            return Err(Error::UnexpectedEof {
                offset,
                needed: 13,
                remaining: data.len() - offset,
            });
        }
        let compression = match data[offset] {
            0 => Compression::Uncompressed,
            1 => Compression::Zlib,
            value => {
                return Err(Error::InvalidValue {
                    offset,
                    field: "M3G compression scheme",
                    value: u64::from(value),
                });
            }
        };
        let total_length = read_u32(data, offset + 1)?;
        if total_length < 13 {
            return Err(Error::InvalidValue {
                offset: offset + 1,
                field: "M3G section length",
                value: u64::from(total_length),
            });
        }
        let section_end = offset
            .checked_add(total_length as usize)
            .ok_or(Error::InvalidValue {
                offset: offset + 1,
                field: "M3G section length",
                value: u64::from(total_length),
            })?;
        if section_end > data.len() {
            return Err(Error::UnexpectedEof {
                offset,
                needed: total_length as usize,
                remaining: data.len() - offset,
            });
        }
        let uncompressed_length = read_u32(data, offset + 5)?;
        let checksum_offset = section_end - 4;
        let stored_checksum = read_u32(data, checksum_offset)?;
        let computed_checksum = adler32(&data[offset..checksum_offset]);
        if stored_checksum != computed_checksum {
            return Err(Error::ChecksumMismatch {
                offset: checksum_offset,
                stored: stored_checksum,
                computed: computed_checksum,
            });
        }
        let compressed_payload = &data[offset + 9..checksum_offset];
        let uncompressed = match compression {
            Compression::Uncompressed => compressed_payload.to_vec(),
            Compression::Zlib => {
                let mut decoded = Vec::with_capacity(uncompressed_length as usize);
                ZlibDecoder::new(compressed_payload)
                    .read_to_end(&mut decoded)
                    .map_err(|_| Error::Decompression { offset: offset + 9 })?;
                decoded
            }
        };
        if uncompressed.len() != uncompressed_length as usize {
            return Err(Error::LengthMismatch {
                declared: uncompressed_length as usize,
                actual: uncompressed.len(),
            });
        }
        sections.push(Section {
            file_offset: offset,
            compression,
            total_length,
            uncompressed_length,
            stored_checksum,
            compressed_payload_length: compressed_payload.len(),
            compressed_payload: compressed_payload.to_vec(),
            objects: parse_objects(&uncompressed)?,
        });
        offset = section_end;
    }

    let header_object = sections
        .first()
        .and_then(|section| section.objects.first())
        .filter(|object| object.object_type == ObjectType::Header)
        .ok_or(Error::InvalidValue {
            offset: SIGNATURE.len(),
            field: "M3G first object type",
            value: sections
                .first()
                .and_then(|section| section.objects.first())
                .map_or(u64::MAX, |object| u64::from(object.object_type.id())),
        })?;
    let header = parse_header(header_object, data.len())?;
    let external_references = sections
        .iter()
        .flat_map(|section| &section.objects)
        .filter(|object| object.object_type == ObjectType::ExternalReference)
        .map(|object| {
            nul_string(
                &object.payload,
                object.uncompressed_offset + 5,
                "M3G external reference",
            )
        })
        .collect::<Result<Vec<_>>>()?;
    if header.has_external_references != !external_references.is_empty() {
        return Err(Error::InvalidValue {
            offset: SIGNATURE.len(),
            field: "M3G external-reference declaration",
            value: external_references.len() as u64,
        });
    }
    Ok(File {
        header,
        sections,
        external_references,
    })
}

/// Re-encodes the header object's payload from the decoded [`Header`].
pub fn write_header_payload(header: &Header) -> Vec<u8> {
    let mut writer = Writer::new();
    writer
        .u8(header.major_version)
        .u8(header.minor_version)
        .u8(u8::from(header.has_external_references))
        .u32_le(header.total_file_size)
        .u32_le(header.approximate_content_size)
        .nul_string(&header.authoring_field);
    writer.into_bytes()
}

/// Re-encodes a container. `write(&parse(blob)?)` must equal `blob` byte for
/// byte.
///
/// Section payloads are emitted from [`Section::compressed_payload`] exactly as
/// stored. Deflate is not canonical, so re-compressing would produce a
/// different — though equally valid — file; proving the object stream is
/// understood is the job of [`Section::write_objects`], which reproduces the
/// *uncompressed* payload.
///
/// The declared section lengths and the Adler-32 trailer are written from the
/// parsed values rather than recomputed, so a byte-exact result also proves
/// they agree with the payload the writer emitted.
pub fn write(file: &File) -> Vec<u8> {
    let mut writer = Writer::new();
    writer.bytes(SIGNATURE);
    for section in &file.sections {
        writer
            .u8(match section.compression {
                Compression::Uncompressed => 0,
                Compression::Zlib => 1,
            })
            .u32_le(section.total_length)
            .u32_le(section.uncompressed_length)
            .bytes(&section.compressed_payload)
            .u32_le(section.stored_checksum);
    }
    writer.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;
    use flate2::write::ZlibEncoder;
    use flate2::Compression as ZlibCompression;
    use std::io::Write;

    fn object(kind: u8, payload: &[u8]) -> Vec<u8> {
        let mut result = vec![kind];
        result.extend_from_slice(&(payload.len() as u32).to_le_bytes());
        result.extend_from_slice(payload);
        result
    }

    fn section(scheme: Compression, uncompressed: &[u8]) -> Vec<u8> {
        let payload = match scheme {
            Compression::Uncompressed => uncompressed.to_vec(),
            Compression::Zlib => {
                let mut encoder = ZlibEncoder::new(Vec::new(), ZlibCompression::default());
                encoder.write_all(uncompressed).unwrap();
                encoder.finish().unwrap()
            }
        };
        let mut result = vec![match scheme {
            Compression::Uncompressed => 0,
            Compression::Zlib => 1,
        }];
        result.extend_from_slice(&((payload.len() + 13) as u32).to_le_bytes());
        result.extend_from_slice(&(uncompressed.len() as u32).to_le_bytes());
        result.extend_from_slice(&payload);
        result.extend_from_slice(&adler32(&result).to_le_bytes());
        result
    }

    #[test]
    fn parses_compressed_container_and_preserves_unknown_objects() {
        let external = section(Compression::Zlib, &object(255, b"other.m3g\0"));
        let file_size = SIGNATURE.len() + 55 + external.len();
        let mut header = vec![1, 0, 1];
        header.extend_from_slice(&(file_size as u32).to_le_bytes());
        header.extend_from_slice(&0u32.to_le_bytes());
        header.extend_from_slice(b"H3T Export Plugin Ver.1.2\0");
        let mut data = SIGNATURE.to_vec();
        data.extend_from_slice(&section(Compression::Uncompressed, &object(0, &header)));
        data.extend_from_slice(&external);

        let parsed = parse(&data).unwrap();
        assert_eq!(parsed.header.authoring_field, "H3T Export Plugin Ver.1.2");
        assert_eq!(parsed.external_references, ["other.m3g"]);
        assert_eq!(parsed.sections[1].compression, Compression::Zlib);
    }

    #[test]
    fn rejects_checksum_changes() {
        let mut header = vec![1, 0, 0];
        header.extend_from_slice(&55u32.to_le_bytes());
        header.extend_from_slice(&0u32.to_le_bytes());
        header.extend_from_slice(b"H3T Export Plugin Ver.1.2\0");
        let mut data = SIGNATURE.to_vec();
        data.extend_from_slice(&section(Compression::Uncompressed, &object(0, &header)));
        data[20] ^= 1;
        assert!(matches!(parse(&data), Err(Error::ChecksumMismatch { .. })));
    }
}
