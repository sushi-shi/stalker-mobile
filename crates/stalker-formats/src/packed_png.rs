use crate::cursor::Cursor;
use crate::writer::Writer;
use crate::Result;

const PNG_SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";
const CHUNK_TYPES: [&[u8; 4]; 4] = [b"IHDR", b"PLTE", b"tRNS", b"IDAT"];
const IEND: &[u8] = b"\x00\x00\x00\x00IEND\xaeB`\x82";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackedPng {
    /// Chunk payload followed by the original four-byte CRC, or `None` when the
    /// stream stores a Java short value of -1 for an omitted optional chunk.
    pub chunks_with_crc: [Option<Vec<u8>>; 4],
}

impl PackedPng {
    pub(crate) fn read(cursor: &mut Cursor<'_>) -> Result<Self> {
        let mut chunks_with_crc: [Option<Vec<u8>>; 4] = [None, None, None, None];
        for (index, slot) in chunks_with_crc.iter_mut().enumerate() {
            if let Some(length) = cursor.optional_short_length("PNG chunk")? {
                *slot = Some(cursor.bytes(length + 4)?.to_vec());
            }
            debug_assert!(index < CHUNK_TYPES.len());
        }
        Ok(Self { chunks_with_crc })
    }

    /// Appends the packed form: one signed short per fixed chunk slot, `-1`
    /// for an omitted optional chunk, otherwise the payload length followed by
    /// the payload and its original four-byte CRC. The chunk type is implied
    /// by the slot, which is why it is never stored.
    pub(crate) fn write(&self, writer: &mut Writer) {
        for chunk in &self.chunks_with_crc {
            match chunk {
                Some(payload_and_crc) => {
                    writer.i16((payload_and_crc.len() - 4) as i16);
                    writer.bytes(payload_and_crc);
                }
                None => {
                    writer.i16(-1);
                }
            }
        }
    }

    pub fn to_png(&self) -> Vec<u8> {
        let capacity = PNG_SIGNATURE.len()
            + IEND.len()
            + self
                .chunks_with_crc
                .iter()
                .flatten()
                .map(|chunk| chunk.len() + 8)
                .sum::<usize>();
        let mut output = Vec::with_capacity(capacity);
        output.extend_from_slice(PNG_SIGNATURE);
        for (kind, chunk) in CHUNK_TYPES.iter().zip(&self.chunks_with_crc) {
            let Some(payload_and_crc) = chunk else {
                continue;
            };
            let payload_length = payload_and_crc.len() - 4;
            output.extend_from_slice(&(payload_length as u32).to_be_bytes());
            output.extend_from_slice(*kind);
            output.extend_from_slice(payload_and_crc);
        }
        output.extend_from_slice(IEND);
        output
    }
}
