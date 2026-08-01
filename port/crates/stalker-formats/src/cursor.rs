use crate::{Error, Result};

pub(crate) struct Cursor<'a> {
    data: &'a [u8],
    offset: usize,
}

impl<'a> Cursor<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self { data, offset: 0 }
    }

    pub(crate) fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.offset)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.remaining() == 0
    }

    pub(crate) fn bytes(&mut self, length: usize) -> Result<&'a [u8]> {
        let remaining = self.remaining();
        if remaining < length {
            return Err(Error::UnexpectedEof {
                offset: self.offset,
                needed: length,
                remaining,
            });
        }
        let start = self.offset;
        self.offset += length;
        Ok(&self.data[start..self.offset])
    }

    pub(crate) fn u8(&mut self) -> Result<u8> {
        Ok(self.bytes(1)?[0])
    }

    pub(crate) fn i8(&mut self) -> Result<i8> {
        Ok(self.u8()? as i8)
    }

    pub(crate) fn u16(&mut self) -> Result<u16> {
        Ok(u16::from_be_bytes(self.bytes(2)?.try_into().unwrap()))
    }

    pub(crate) fn i16(&mut self) -> Result<i16> {
        Ok(i16::from_be_bytes(self.bytes(2)?.try_into().unwrap()))
    }

    pub(crate) fn i32(&mut self) -> Result<i32> {
        Ok(i32::from_be_bytes(self.bytes(4)?.try_into().unwrap()))
    }

    pub(crate) fn signed_byte_count(&mut self, field: &'static str) -> Result<usize> {
        let offset = self.offset;
        let value = self.i8()?;
        if value < 0 {
            return Err(Error::NegativeCount {
                offset,
                field,
                value: i64::from(value),
            });
        }
        Ok(value as usize)
    }

    pub(crate) fn signed_short_count(&mut self, field: &'static str) -> Result<usize> {
        let offset = self.offset;
        let value = self.i16()?;
        if value < 0 {
            return Err(Error::NegativeCount {
                offset,
                field,
                value: i64::from(value),
            });
        }
        Ok(value as usize)
    }

    pub(crate) fn optional_short_length(&mut self, field: &'static str) -> Result<Option<usize>> {
        let offset = self.offset;
        let value = self.i16()?;
        if value == -1 {
            return Ok(None);
        }
        if value < 0 {
            return Err(Error::NegativeCount {
                offset,
                field,
                value: i64::from(value),
            });
        }
        Ok(Some(value as usize))
    }

    pub(crate) fn java_string(&mut self, field: &'static str) -> Result<String> {
        let length = self.signed_byte_count(field)?;
        let offset = self.offset;
        String::from_utf8(self.bytes(length)?.to_vec())
            .map_err(|_| Error::InvalidUtf8 { offset, field })
    }

    pub(crate) fn finish(self) -> Result<()> {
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

pub(crate) fn length_prefixed(data: &[u8]) -> Result<Cursor<'_>> {
    let mut cursor = Cursor::new(data);
    let declared = cursor.u16()? as usize;
    let actual = cursor.remaining();
    if declared != actual {
        return Err(Error::LengthMismatch { declared, actual });
    }
    Ok(cursor)
}
