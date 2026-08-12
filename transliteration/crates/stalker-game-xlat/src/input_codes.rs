//! The N70 build's two input-code namespaces.
//!
//! These are the single Rust owners of the original `KeyCode` and
//! `ScreenAction` class constants. Modules that transliterate consumers may
//! re-export these namespaces, but must not mirror their values locally.

/// Raw device codes delivered by LCDUI `Canvas.keyPressed`/`keyReleased`.
pub mod key_code {
    pub const NAV_UP: i32 = -1;
    pub const NAV_DOWN: i32 = -2;
    pub const NAV_LEFT: i32 = -3;
    pub const NAV_RIGHT: i32 = -4;
    pub const NAV_FIRE: i32 = -5;
    pub const SOFT_LEFT: i32 = -6;
    pub const SOFT_RIGHT: i32 = -7;
    pub const POUND: i32 = 35;
    pub const STAR: i32 = 42;
    pub const DIGIT_0: i32 = 48;
    pub const DIGIT_1: i32 = 49;
    pub const DIGIT_2: i32 = 50;
    pub const DIGIT_3: i32 = 51;
    pub const DIGIT_4: i32 = 52;
    pub const DIGIT_5: i32 = 53;
    pub const DIGIT_6: i32 = 54;
    pub const DIGIT_7: i32 = 55;
    pub const DIGIT_8: i32 = 56;
    pub const DIGIT_9: i32 = 57;
}

/// Normalized LCDUI game actions plus the two build-specific soft-key values.
pub mod screen_action {
    pub const NONE: i32 = 0;
    pub const UP: i32 = 1;
    pub const LEFT: i32 = 2;
    pub const SOFT_RIGHT: i32 = 3;
    pub const SOFT_LEFT: i32 = 4;
    pub const RIGHT: i32 = 5;
    pub const DOWN: i32 = 6;
    pub const FIRE: i32 = 8;
}
