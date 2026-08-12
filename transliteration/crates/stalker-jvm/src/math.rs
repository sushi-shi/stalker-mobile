//! Java arithmetic semantics.
//!
//! Rust's arithmetic operators are not Java's. These functions are, and
//! transliterated code must route every integer operation through them rather
//! than using `+`, `-`, `*`, `/`, `%`, `<<`, or `>>` directly.
//!
//! The rules, from JLS 15.17-15.19 and 4.2.2:
//!
//! * `+ - *` wrap silently on overflow. There is no exception.
//! * `/` and `%` throw `ArithmeticException` only on a zero divisor.
//!   `Integer.MIN_VALUE / -1` overflows to `Integer.MIN_VALUE`; Rust panics.
//! * Shift counts are masked: `& 0x1f` for `int`, `& 0x3f` for `long`. So
//!   `x << 33` is `x << 1`, where Rust panics or is UB.
//! * `>>` is arithmetic, `>>>` is logical.
//! * `byte` and `short` promote to `int` before any arithmetic; a cast back
//!   narrows the `int` result.

use crate::{JavaError, JavaResult};

// --- int -------------------------------------------------------------------

#[inline]
pub fn iadd(left: i32, right: i32) -> i32 {
    left.wrapping_add(right)
}

#[inline]
pub fn isub(left: i32, right: i32) -> i32 {
    left.wrapping_sub(right)
}

#[inline]
pub fn imul(left: i32, right: i32) -> i32 {
    left.wrapping_mul(right)
}

/// Java `int` division: truncates toward zero, wraps on `MIN_VALUE / -1`.
#[inline]
pub fn idiv(left: i32, right: i32) -> JavaResult<i32> {
    if right == 0 {
        return Err(JavaError::Arithmetic);
    }
    Ok(left.wrapping_div(right))
}

/// Java `int` remainder: sign follows the dividend.
#[inline]
pub fn irem(left: i32, right: i32) -> JavaResult<i32> {
    if right == 0 {
        return Err(JavaError::Arithmetic);
    }
    Ok(left.wrapping_rem(right))
}

#[inline]
pub fn ineg(value: i32) -> i32 {
    value.wrapping_neg()
}

#[inline]
pub fn ishl(value: i32, count: i32) -> i32 {
    value.wrapping_shl((count & 0x1f) as u32)
}

/// Arithmetic right shift (`>>`), sign preserving.
#[inline]
pub fn ishr(value: i32, count: i32) -> i32 {
    value.wrapping_shr((count & 0x1f) as u32)
}

/// Logical right shift (`>>>`), zero filling.
#[inline]
pub fn iushr(value: i32, count: i32) -> i32 {
    ((value as u32) >> ((count & 0x1f) as u32)) as i32
}

// --- long ------------------------------------------------------------------

#[inline]
pub fn ladd(left: i64, right: i64) -> i64 {
    left.wrapping_add(right)
}

#[inline]
pub fn lsub(left: i64, right: i64) -> i64 {
    left.wrapping_sub(right)
}

#[inline]
pub fn lmul(left: i64, right: i64) -> i64 {
    left.wrapping_mul(right)
}

#[inline]
pub fn ldiv(left: i64, right: i64) -> JavaResult<i64> {
    if right == 0 {
        return Err(JavaError::Arithmetic);
    }
    Ok(left.wrapping_div(right))
}

#[inline]
pub fn lrem(left: i64, right: i64) -> JavaResult<i64> {
    if right == 0 {
        return Err(JavaError::Arithmetic);
    }
    Ok(left.wrapping_rem(right))
}

#[inline]
pub fn lshl(value: i64, count: i32) -> i64 {
    value.wrapping_shl((count & 0x3f) as u32)
}

#[inline]
pub fn lshr(value: i64, count: i32) -> i64 {
    value.wrapping_shr((count & 0x3f) as u32)
}

#[inline]
pub fn lushr(value: i64, count: i32) -> i64 {
    ((value as u64) >> ((count & 0x3f) as u32)) as i64
}

// --- narrowing -------------------------------------------------------------
//
// `(byte) expr` and `(short) expr` in Java narrow an `int`. Rust's `as` does
// the same thing, but these names make the promote-then-narrow shape explicit
// at the call site, which is the single easiest rule to get wrong.

#[inline]
pub fn i2b(value: i32) -> i8 {
    value as i8
}

#[inline]
pub fn i2s(value: i32) -> i16 {
    value as i16
}

#[inline]
pub fn i2c(value: i32) -> u16 {
    value as u16
}

#[inline]
pub fn i2l(value: i32) -> i64 {
    value as i64
}

#[inline]
pub fn i2f(value: i32) -> f32 {
    value as f32
}

#[inline]
pub fn l2i(value: i64) -> i32 {
    value as i32
}

/// Java `(int)` on a float: truncates toward zero, NaN becomes 0, and
/// out-of-range values saturate. Rust's `as` matches on all three, unlike C.
#[inline]
pub fn f2i(value: f32) -> i32 {
    value as i32
}

#[inline]
pub fn f2l(value: f32) -> i64 {
    value as i64
}

#[inline]
pub fn d2f(value: f64) -> f32 {
    value as f32
}

/// `(float) Math.sqrt(x)`: Java widens to `double`, takes the root, narrows.
#[inline]
pub fn fsqrt_via_double(value: f32) -> f32 {
    (value as f64).sqrt() as f32
}

/// `Math.max(int, int)`.
#[inline]
pub fn imax(left: i32, right: i32) -> i32 {
    if left >= right {
        left
    } else {
        right
    }
}

/// `Math.min(int, int)`.
#[inline]
pub fn imin(left: i32, right: i32) -> i32 {
    if left <= right {
        left
    } else {
        right
    }
}

/// `Math.abs(int)`. `Math.abs(Integer.MIN_VALUE)` is `Integer.MIN_VALUE`.
#[inline]
pub fn iabs(value: i32) -> i32 {
    if value >= 0 {
        value
    } else {
        value.wrapping_neg()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integer_arithmetic_wraps_like_java() {
        assert_eq!(iadd(i32::MAX, 1), i32::MIN);
        assert_eq!(isub(i32::MIN, 1), i32::MAX);
        assert_eq!(imul(i32::MAX, 2), -2);
        assert_eq!(ineg(i32::MIN), i32::MIN);
        assert_eq!(iabs(i32::MIN), i32::MIN);
    }

    #[test]
    fn division_matches_java_edge_cases() {
        // Java: Integer.MIN_VALUE / -1 == Integer.MIN_VALUE (no exception).
        assert_eq!(idiv(i32::MIN, -1), Ok(i32::MIN));
        assert_eq!(irem(i32::MIN, -1), Ok(0));
        // Java truncates toward zero, so a negative quotient rounds up.
        assert_eq!(idiv(-7, 2), Ok(-3));
        assert_eq!(irem(-7, 2), Ok(-1));
        assert_eq!(irem(7, -2), Ok(1));
        assert_eq!(idiv(1, 0), Err(JavaError::Arithmetic));
    }

    #[test]
    fn shift_counts_are_masked() {
        // Java masks to 5 bits, so a shift of 33 is a shift of 1.
        assert_eq!(ishl(1, 33), 2);
        assert_eq!(ishl(1, 32), 1);
        assert_eq!(ishr(-8, 1), -4);
        assert_eq!(iushr(-8, 1), 0x7fff_fffc);
        assert_eq!(iushr(-1, 28), 15);
        // long masks to 6 bits.
        assert_eq!(lshl(1, 65), 2);
        assert_eq!(lshl(1, 64), 1);
    }

    #[test]
    fn narrowing_matches_java_casts() {
        assert_eq!(i2b(255), -1);
        assert_eq!(i2b(128), -128);
        assert_eq!(i2s(65535), -1);
        assert_eq!(i2s(32768), -32768);
        assert_eq!(l2i(0x1_0000_0001i64), 1);
    }

    #[test]
    fn float_to_int_saturates_like_java() {
        assert_eq!(f2i(f32::NAN), 0);
        assert_eq!(f2i(f32::INFINITY), i32::MAX);
        assert_eq!(f2i(f32::NEG_INFINITY), i32::MIN);
        assert_eq!(f2i(-2.9), -2);
        assert_eq!(f2i(2.9), 2);
    }

    #[test]
    fn the_recovered_camera_aspect_ratio_is_a_float_division() {
        // The reconstruction defect this crate exists to make impossible: the
        // original widens each operand before dividing.
        let width = 176i32;
        let height = 208i32;
        assert_eq!(idiv(width, height), Ok(0)); // what int division gives
        assert!((i2f(width) / i2f(height) - 0.846_153_86).abs() < 1e-6);
    }
}
