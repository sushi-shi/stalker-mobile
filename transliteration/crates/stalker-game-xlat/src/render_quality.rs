//! Constants recovered from `RenderQuality.java`.

/// Shared enemy-capacity and low-frame-rate threshold.
///
/// Java declares this as one `int` and uses the same owner both as an array
/// length and as an FPS comparison. Keep it `i32`; native array boundaries
/// perform the only `usize` conversion.
pub const MIN_FPS_FOR_WEAPON_RECOIL: i32 = 10;
