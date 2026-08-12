//! `java.io.DataInputStream` / `DataOutputStream` over in-memory byte slices.
//!
//! Big-endian throughout, matching the JVM. The recovered code reads every
//! resource (`/d`, `/l0`, `*.z1`, `objects`) and writes every RMS save record
//! through these, so their exact behaviour at the end of a stream, and their
//! signedness, decide whether a byte-exact round trip is possible.
//!
//! Signedness is not cosmetic: `readByte` returns a signed `i8` and the game
//! compares glyph and sprite bytes against negative sentinels.

use crate::{JavaError, JavaResult};

/// `java.io.DataInputStream` wrapping a `ByteArrayInputStream`.
#[derive(Debug, Clone)]
pub struct DataInputStream<'a> {
    data: &'a [u8],
    position: usize,
}

impl<'a> DataInputStream<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, position: 0 }
    }

    /// Bytes consumed so far. Useful for reporting where a parse failed.
    pub fn position(&self) -> usize {
        self.position
    }

    /// `available()`.
    pub fn available(&self) -> usize {
        self.data.len().saturating_sub(self.position)
    }

    pub fn is_empty(&self) -> bool {
        self.available() == 0
    }

    fn take(&mut self, count: usize) -> JavaResult<&'a [u8]> {
        let end = self
            .position
            .checked_add(count)
            .ok_or_else(|| JavaError::Io("stream position overflow".to_string()))?;
        if end > self.data.len() {
            return Err(JavaError::Io("EOFException".to_string()));
        }
        let slice = &self.data[self.position..end];
        self.position = end;
        Ok(slice)
    }

    /// `readByte()` -- signed.
    pub fn read_byte(&mut self) -> JavaResult<i8> {
        Ok(self.take(1)?[0] as i8)
    }

    /// `readUnsignedByte()`.
    pub fn read_unsigned_byte(&mut self) -> JavaResult<i32> {
        Ok(self.take(1)?[0] as i32)
    }

    /// `readBoolean()` -- any non-zero byte is true.
    pub fn read_boolean(&mut self) -> JavaResult<bool> {
        Ok(self.take(1)?[0] != 0)
    }

    /// `readShort()` -- signed, big-endian.
    pub fn read_short(&mut self) -> JavaResult<i16> {
        let bytes = self.take(2)?;
        Ok(i16::from_be_bytes([bytes[0], bytes[1]]))
    }

    /// `readUnsignedShort()`.
    pub fn read_unsigned_short(&mut self) -> JavaResult<i32> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]) as i32)
    }

    /// `readChar()` -- UTF-16 code unit.
    pub fn read_char(&mut self) -> JavaResult<u16> {
        let bytes = self.take(2)?;
        Ok(u16::from_be_bytes([bytes[0], bytes[1]]))
    }

    /// `readInt()` -- signed, big-endian.
    pub fn read_int(&mut self) -> JavaResult<i32> {
        let bytes = self.take(4)?;
        Ok(i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }

    /// `readLong()` -- signed, big-endian.
    pub fn read_long(&mut self) -> JavaResult<i64> {
        let bytes = self.take(8)?;
        Ok(i64::from_be_bytes([
            bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
        ]))
    }

    /// `readFloat()` -- IEEE 754 bits, big-endian.
    pub fn read_float(&mut self) -> JavaResult<f32> {
        Ok(f32::from_bits(self.read_int()? as u32))
    }

    /// `readDouble()`.
    pub fn read_double(&mut self) -> JavaResult<f64> {
        Ok(f64::from_bits(self.read_long()? as u64))
    }

    /// `read(byte[])`: fills the buffer and returns how many bytes were read.
    ///
    /// Unlike `readFully`, a short read is not an error -- the recovered
    /// `PlatformUtil.writePngChunk` relies on this. A non-empty read at EOF
    /// returns `-1`; a zero-length read returns `0` even at EOF.
    pub fn read(&mut self, buffer: &mut [i8]) -> JavaResult<i32> {
        if buffer.is_empty() {
            return Ok(0);
        }
        let count = buffer.len().min(self.available());
        if count == 0 {
            return Ok(-1);
        }
        let bytes = self.take(count)?;
        for (slot, byte) in buffer.iter_mut().zip(bytes) {
            *slot = *byte as i8;
        }
        Ok(count as i32)
    }

    /// `readFully(byte[])`: errors unless the buffer can be filled completely.
    pub fn read_fully(&mut self, buffer: &mut [i8]) -> JavaResult<()> {
        let bytes = self.take(buffer.len())?;
        for (slot, byte) in buffer.iter_mut().zip(bytes) {
            *slot = *byte as i8;
        }
        Ok(())
    }

    /// Reads `count` signed bytes.
    pub fn read_bytes(&mut self, count: usize) -> JavaResult<Vec<i8>> {
        Ok(self.take(count)?.iter().map(|byte| *byte as i8).collect())
    }

    /// `skip(n)`.
    pub fn skip(&mut self, count: usize) -> JavaResult<usize> {
        let skipped = count.min(self.available());
        self.position += skipped;
        Ok(skipped)
    }
}

/// `java.io.DataOutputStream` over a `ByteArrayOutputStream`.
#[derive(Debug, Clone, Default)]
pub struct DataOutputStream {
    data: Vec<u8>,
}

impl DataOutputStream {
    pub fn new() -> Self {
        Self::default()
    }

    /// `size()`.
    pub fn size(&self) -> usize {
        self.data.len()
    }

    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    /// `toByteArray()`.
    pub fn into_bytes(self) -> Vec<u8> {
        self.data
    }

    pub fn as_bytes(&self) -> &[u8] {
        &self.data
    }

    /// `writeByte(int)` -- writes the low eight bits.
    pub fn write_byte(&mut self, value: i32) {
        self.data.push(value as u8);
    }

    /// `writeBoolean(boolean)`.
    pub fn write_boolean(&mut self, value: bool) {
        self.data.push(u8::from(value));
    }

    /// `writeShort(int)` -- writes the low sixteen bits, big-endian.
    pub fn write_short(&mut self, value: i32) {
        self.data.extend_from_slice(&(value as i16).to_be_bytes());
    }

    /// `writeChar(int)`.
    pub fn write_char(&mut self, value: i32) {
        self.data.extend_from_slice(&(value as u16).to_be_bytes());
    }

    /// `writeInt(int)`.
    pub fn write_int(&mut self, value: i32) {
        self.data.extend_from_slice(&value.to_be_bytes());
    }

    /// `writeLong(long)`.
    pub fn write_long(&mut self, value: i64) {
        self.data.extend_from_slice(&value.to_be_bytes());
    }

    /// `writeFloat(float)`.
    pub fn write_float(&mut self, value: f32) {
        self.write_int(value.to_bits() as i32);
    }

    /// `writeDouble(double)`.
    pub fn write_double(&mut self, value: f64) {
        self.write_long(value.to_bits() as i64);
    }

    /// `write(byte[])`.
    pub fn write(&mut self, buffer: &[i8]) {
        self.data.extend(buffer.iter().map(|byte| *byte as u8));
    }

    /// `write(byte[], off, len)`.
    pub fn write_range(&mut self, buffer: &[i8], offset: usize, length: usize) {
        self.data
            .extend(buffer[offset..offset + length].iter().map(|b| *b as u8));
    }

    pub fn write_raw(&mut self, buffer: &[u8]) {
        self.data.extend_from_slice(buffer);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_big_endian_signed_values() {
        let bytes = [0xFF, 0xFF, 0x80, 0x00, 0x00, 0x00, 0x00, 0x01];
        let mut input = DataInputStream::new(&bytes);
        assert_eq!(input.read_short().unwrap(), -1);
        assert_eq!(input.read_short().unwrap(), -32768);
        assert_eq!(input.read_int().unwrap(), 1);
        assert!(input.is_empty());
    }

    #[test]
    fn signed_and_unsigned_byte_reads_differ() {
        let bytes = [0xFF, 0xFF];
        let mut input = DataInputStream::new(&bytes);
        assert_eq!(input.read_byte().unwrap(), -1);
        assert_eq!(input.read_unsigned_byte().unwrap(), 255);
    }

    #[test]
    fn reading_past_the_end_is_an_eof_not_a_panic() {
        let bytes = [0x01];
        let mut input = DataInputStream::new(&bytes);
        assert!(input.read_int().is_err());
        // The failed read must not consume anything.
        assert_eq!(input.available(), 1);
    }

    #[test]
    fn short_read_is_allowed_but_read_fully_is_not() {
        let bytes = [1u8, 2];
        let mut input = DataInputStream::new(&bytes);
        let mut buffer = [0i8; 4];
        assert_eq!(input.read(&mut buffer).unwrap(), 2);

        let mut input = DataInputStream::new(&bytes);
        let mut buffer = [0i8; 4];
        assert!(input.read_fully(&mut buffer).is_err());
    }

    #[test]
    fn read_distinguishes_eof_from_a_zero_length_request() {
        let bytes = [];
        let mut input = DataInputStream::new(&bytes);
        let mut non_empty = [7i8; 1];
        assert_eq!(input.read(&mut non_empty).unwrap(), -1);
        assert_eq!(non_empty, [7]);

        let mut empty = [];
        assert_eq!(input.read(&mut empty).unwrap(), 0);
    }

    #[test]
    fn output_round_trips_through_input() {
        let mut output = DataOutputStream::new();
        output.write_int(-1991225785);
        output.write_short(300);
        output.write_byte(-1);
        output.write_boolean(true);
        output.write_long(i64::MIN);
        output.write_float(0.846_153_86);
        let bytes = output.into_bytes();

        let mut input = DataInputStream::new(&bytes);
        assert_eq!(input.read_int().unwrap(), -1991225785);
        assert_eq!(input.read_short().unwrap(), 300);
        assert_eq!(input.read_byte().unwrap(), -1);
        assert!(input.read_boolean().unwrap());
        assert_eq!(input.read_long().unwrap(), i64::MIN);
        assert_eq!(input.read_float().unwrap(), 0.846_153_86);
        assert!(input.is_empty());
    }

    #[test]
    fn write_short_truncates_like_java() {
        // Java's writeShort takes an int and writes its low 16 bits.
        let mut output = DataOutputStream::new();
        output.write_short(0x1_2345);
        assert_eq!(output.as_bytes(), &[0x23, 0x45]);
    }
}
