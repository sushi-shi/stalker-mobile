//! Big-endian byte writer, the inverse of [`crate::cursor::Cursor`].
//!
//! Writers exist so every parser can be proved lossless: `write(parse(blob))`
//! must equal `blob` for every unique blob in the catalog. That turns "it
//! parses" into "we account for every byte, including the ones still named
//! `field_04`", and it is the strongest guard against a parser that silently
//! drops information.

/// Accumulates big-endian values, matching `java.io.DataOutputStream`.
///
/// Some accessors are unused until the remaining format writers land; they are
/// kept so the API is symmetric with `Cursor` rather than growing one method at
/// a time as each writer is added.
#[derive(Debug, Default, Clone)]
pub struct Writer {
    data: Vec<u8>,
}

#[allow(dead_code)]
impl Writer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            data: Vec::with_capacity(capacity),
        }
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    pub fn u8(&mut self, value: u8) -> &mut Self {
        self.data.push(value);
        self
    }

    pub fn i8(&mut self, value: i8) -> &mut Self {
        self.data.push(value as u8);
        self
    }

    pub fn u16(&mut self, value: u16) -> &mut Self {
        self.data.extend_from_slice(&value.to_be_bytes());
        self
    }

    pub fn i16(&mut self, value: i16) -> &mut Self {
        self.data.extend_from_slice(&value.to_be_bytes());
        self
    }

    pub fn i32(&mut self, value: i32) -> &mut Self {
        self.data.extend_from_slice(&value.to_be_bytes());
        self
    }

    pub fn u32(&mut self, value: u32) -> &mut Self {
        self.data.extend_from_slice(&value.to_be_bytes());
        self
    }

    pub fn bytes(&mut self, value: &[u8]) -> &mut Self {
        self.data.extend_from_slice(value);
        self
    }

    /// A length-prefixed string, matching `Cursor::java_string`: one signed
    /// byte of length followed by that many raw bytes.
    pub fn java_string(&mut self, value: &str) -> &mut Self {
        self.i8(value.len() as i8);
        self.bytes(value.as_bytes());
        self
    }

    // The JSR-184 container and the Mascot Capsule resources are little-endian
    // even though every Qplaze-authored format is big-endian, so both orders
    // live on the same writer rather than in two nearly identical types.

    pub fn u16_le(&mut self, value: u16) -> &mut Self {
        self.data.extend_from_slice(&value.to_le_bytes());
        self
    }

    pub fn i16_le(&mut self, value: i16) -> &mut Self {
        self.data.extend_from_slice(&value.to_le_bytes());
        self
    }

    pub fn u32_le(&mut self, value: u32) -> &mut Self {
        self.data.extend_from_slice(&value.to_le_bytes());
        self
    }

    pub fn i32_le(&mut self, value: i32) -> &mut Self {
        self.data.extend_from_slice(&value.to_le_bytes());
        self
    }

    /// Writes the IEEE-754 bit pattern little-endian. `Cursor`'s M3G reader
    /// rejects non-finite values and negative zero, so every float a parser can
    /// produce survives this unchanged.
    pub fn f32_le(&mut self, value: f32) -> &mut Self {
        self.u32_le(value.to_bits())
    }

    /// Emits a NUL-terminated string, the M3G container's string convention.
    pub fn nul_string(&mut self, value: &str) -> &mut Self {
        self.bytes(value.as_bytes());
        self.u8(0)
    }
}

/// Least-significant-bit-first bit packer, the inverse of the Mascot Capsule
/// reader in [`crate::mascot`].
///
/// Mascot bit regions start byte aligned and end with up to seven padding bits
/// in the final byte. Those padding bits are supplied by the caller rather than
/// assumed to be zero, because the parser records what the file actually
/// stores.
#[derive(Debug, Default, Clone)]
pub struct BitWriter {
    data: Vec<u8>,
    cache: u64,
    cached_bits: u8,
}

#[allow(dead_code)]
impl BitWriter {
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of bits still short of a whole byte.
    pub fn padding_bits(&self) -> u8 {
        (8 - self.cached_bits % 8) % 8
    }

    pub fn bits(&mut self, count: u8, value: u32) {
        debug_assert!(count > 0 && count <= 25);
        let mask = (1_u64 << count) - 1;
        self.cache |= (u64::from(value) & mask) << self.cached_bits;
        self.cached_bits += count;
        while self.cached_bits >= 8 {
            self.data.push((self.cache & 0xff) as u8);
            self.cache >>= 8;
            self.cached_bits -= 8;
        }
    }

    /// Closes the current bit region, emitting `padding` in the unused high
    /// bits of the final byte.
    pub fn align(&mut self, padding: u8) {
        if self.cached_bits > 0 {
            let byte = (self.cache & 0xff) as u8 | (padding << self.cached_bits);
            self.data.push(byte);
        }
        self.cache = 0;
        self.cached_bits = 0;
    }

    /// Appends whole bytes. Only valid on a byte boundary.
    pub fn bytes(&mut self, value: &[u8]) {
        debug_assert_eq!(self.cached_bits, 0);
        self.data.extend_from_slice(value);
    }

    pub fn u8(&mut self, value: u8) {
        self.bytes(&[value]);
    }

    pub fn u16_le(&mut self, value: u16) {
        self.bytes(&value.to_le_bytes());
    }

    pub fn i16_le(&mut self, value: i16) {
        self.bytes(&value.to_le_bytes());
    }

    pub fn u32_le(&mut self, value: u32) {
        self.bytes(&value.to_le_bytes());
    }

    pub fn len(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn into_bytes(self) -> Vec<u8> {
        debug_assert_eq!(self.cached_bits, 0);
        self.data
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cursor::Cursor;

    #[test]
    fn bit_writer_mirrors_the_mascot_bit_order() {
        let mut writer = BitWriter::new();
        writer.bits(8, 0b1000_0011);
        writer.bits(13, 0x1234);
        writer.align(0b101);
        let bytes = writer.into_bytes();
        assert_eq!(bytes.len(), 3);
        assert_eq!(bytes[0], 0b1000_0011);
        // 13 bits of 0x1234 followed by three padding bits in the high nibble.
        assert_eq!(bytes[1], 0x34);
        assert_eq!(bytes[2], 0b1011_0010);
    }

    #[test]
    fn round_trips_through_the_cursor() {
        let mut writer = Writer::new();
        writer
            .i32(-1)
            .i16(-32768)
            .u8(255)
            .i8(-128)
            .java_string("texobj1.png");
        let bytes = writer.into_bytes();

        let mut cursor = Cursor::new(&bytes);
        assert_eq!(cursor.i32().unwrap(), -1);
        assert_eq!(cursor.i16().unwrap(), -32768);
        assert_eq!(cursor.u8().unwrap(), 255);
        assert_eq!(cursor.i8().unwrap(), -128);
        assert_eq!(cursor.java_string("name").unwrap(), "texobj1.png");
        assert!(cursor.finish().is_ok());
    }
}
