//! The Java ME device runtime the recovered game targets.
//!
//! The game is written against MIDP/LCDUI, JSR-184 (M3G), RMS, and MMAPI. This
//! crate reimplements those contracts in Rust so the transliterated game can
//! run unchanged; it is the "engine" half of the port, and the part that has to
//! behave like a 2007 device rather than like good Rust.
//!
//! Backend-agnostic by construction: it depends on `stalker-platform` traits
//! and never on winit, wgpu, or the DOM.

#![forbid(unsafe_code)]

pub mod lcdui;
pub mod m3g;
pub mod media;
pub mod rms;
