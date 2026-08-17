//! Parsers for the game-specific binary resources used by Qplaze Stalker 1.1.0.
//!
//! Values with unknown semantics retain structural names. Java ME's
//! `DataInputStream` uses big-endian integers, which all parsers mirror here.

mod cursor;
mod error;
mod packed_png;
mod writer;

pub mod data_pack;
pub mod font_build;
pub mod g2d;
pub mod level;
pub mod m3g;
pub mod m3g_objects;
pub mod mascot;
pub mod objects;
pub mod smaf;
pub mod text;
pub mod z1;

pub use error::{Error, Result};
pub use packed_png::PackedPng;
