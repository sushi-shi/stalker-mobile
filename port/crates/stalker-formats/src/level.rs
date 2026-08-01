//! Structural parser for the shared `l0`-`l16` level files.
//!
//! Field meanings are intentionally conservative. The parser mirrors the read
//! order in the M3G and Mascot Capsule loaders and preserves fixed-point values.

use crate::cursor::length_prefixed;
use crate::Result;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Header {
    pub version: u8,
    pub field_a_1_based: i8,
    pub field_b_1_based: i8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SectionHeader {
    pub fixed_100_0_to_3: [i32; 4],
    pub tag_4: i8,
    pub raw_i32_5_to_7: [i32; 3],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordA {
    pub fixed_100_0_to_2: [i32; 3],
    pub signed_3: i8,
    pub signed_4: i8,
    pub unsigned_5: u8,
    pub unsigned_6: u8,
    pub signed_7: i8,
    pub optional_index: Option<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordB {
    pub first_pair: [i8; 2],
    pub fixed_100_1_to_2: [i32; 2],
    pub signed_3_to_4: [i8; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordC {
    pub fixed_100_0_to_3: [i32; 4],
    pub signed_4: i8,
    pub fixed_100_5: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordD {
    pub fixed_100_0_to_3: [i32; 4],
    pub signed_4: i8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordE {
    pub fixed_100_0_to_5: [i32; 6],
    pub signed_6: i8,
    pub fixed_100_7: i32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordF {
    pub fixed_100_0_to_5: [i32; 6],
    pub unsigned_6_to_7: [u8; 2],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordG {
    pub fixed_100_0_to_7: [i32; 8],
    pub signed_8_to_14: [i8; 7],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Section {
    pub header: SectionHeader,
    pub records_a: Vec<RecordA>,
    pub records_b: Vec<RecordB>,
    pub records_c: Vec<RecordC>,
    pub records_d: Vec<RecordD>,
    pub records_e: Vec<RecordE>,
    pub records_f: Vec<RecordF>,
    pub records_g: Vec<RecordG>,
    pub indices: Vec<u8>,
    pub link: Option<(u8, i8)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Level {
    pub header: Header,
    pub sections: Vec<Section>,
}

fn i32_array<const N: usize>(cursor: &mut crate::cursor::Cursor<'_>) -> Result<[i32; N]> {
    let mut values = [0; N];
    for value in &mut values {
        *value = cursor.i32()?;
    }
    Ok(values)
}

fn i8_array<const N: usize>(cursor: &mut crate::cursor::Cursor<'_>) -> Result<[i8; N]> {
    let mut values = [0; N];
    for value in &mut values {
        *value = cursor.i8()?;
    }
    Ok(values)
}

pub fn parse(data: &[u8]) -> Result<Level> {
    let mut cursor = length_prefixed(data)?;
    let header = Header {
        version: cursor.u8()?,
        field_a_1_based: cursor.i8()?,
        field_b_1_based: cursor.i8()?,
    };
    let section_count = cursor.signed_byte_count("section")?;
    let mut sections = Vec::with_capacity(section_count);

    for _ in 0..section_count {
        let section_header = SectionHeader {
            fixed_100_0_to_3: i32_array(&mut cursor)?,
            tag_4: cursor.i8()?,
            raw_i32_5_to_7: i32_array(&mut cursor)?,
        };

        let count_a = cursor.signed_byte_count("record A")?;
        let mut records_a = Vec::with_capacity(count_a);
        for _ in 0..count_a {
            let fixed_100_0_to_2 = i32_array(&mut cursor)?;
            let signed_3 = cursor.i8()?;
            let signed_4 = cursor.i8()?;
            let unsigned_5 = cursor.u8()?;
            let unsigned_6 = cursor.u8()?;
            let signed_7 = cursor.i8()?;
            let optional_index = (signed_7 != 0).then(|| cursor.u8()).transpose()?;
            records_a.push(RecordA {
                fixed_100_0_to_2,
                signed_3,
                signed_4,
                unsigned_5,
                unsigned_6,
                signed_7,
                optional_index,
            });
        }

        let count_b = cursor.signed_byte_count("record B")?;
        let mut records_b = Vec::with_capacity(count_b);
        for _ in 0..count_b {
            records_b.push(RecordB {
                first_pair: i8_array(&mut cursor)?,
                fixed_100_1_to_2: i32_array(&mut cursor)?,
                signed_3_to_4: i8_array(&mut cursor)?,
            });
        }

        let count_c = cursor.signed_byte_count("record C")?;
        let mut records_c = Vec::with_capacity(count_c);
        for _ in 0..count_c {
            records_c.push(RecordC {
                fixed_100_0_to_3: i32_array(&mut cursor)?,
                signed_4: cursor.i8()?,
                fixed_100_5: cursor.i32()?,
            });
        }

        let count_d = cursor.signed_byte_count("record D")?;
        let mut records_d = Vec::with_capacity(count_d);
        for _ in 0..count_d {
            records_d.push(RecordD {
                fixed_100_0_to_3: i32_array(&mut cursor)?,
                signed_4: cursor.i8()?,
            });
        }

        let count_e = cursor.signed_byte_count("record E")?;
        let mut records_e = Vec::with_capacity(count_e);
        for _ in 0..count_e {
            records_e.push(RecordE {
                fixed_100_0_to_5: i32_array(&mut cursor)?,
                signed_6: cursor.i8()?,
                fixed_100_7: cursor.i32()?,
            });
        }

        let count_f = cursor.signed_byte_count("record F")?;
        let mut records_f = Vec::with_capacity(count_f);
        for _ in 0..count_f {
            records_f.push(RecordF {
                fixed_100_0_to_5: i32_array(&mut cursor)?,
                unsigned_6_to_7: [cursor.u8()?, cursor.u8()?],
            });
        }

        let count_g = cursor.signed_byte_count("record G")?;
        let mut records_g = Vec::with_capacity(count_g);
        for _ in 0..count_g {
            records_g.push(RecordG {
                fixed_100_0_to_7: i32_array(&mut cursor)?,
                signed_8_to_14: i8_array(&mut cursor)?,
            });
        }

        let index_count = cursor.signed_byte_count("section index")?;
        let indices = cursor.bytes(index_count)?.to_vec();
        let has_link = cursor.i8()? != 0;
        let link = has_link
            .then(|| Ok((cursor.u8()?, cursor.i8()?)))
            .transpose()?;
        sections.push(Section {
            header: section_header,
            records_a,
            records_b,
            records_c,
            records_d,
            records_e,
            records_f,
            records_g,
            indices,
            link,
        });
    }

    cursor.finish()?;
    Ok(Level { header, sections })
}
