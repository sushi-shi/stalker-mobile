//! Packed PNG collection stored in the `g2d` resource.

use crate::cursor::Cursor;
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
