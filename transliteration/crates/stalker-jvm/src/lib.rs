//! Java language and core-library semantics for the transliterated port.
//!
//! The game is a strict transliteration of recovered Java (see
//! `docs/TRANSLITERATION.md`). Rust and Java disagree about several primitives,
//! and every disagreement is a silent behavioural difference:
//!
//! * Java integer arithmetic wraps; Rust panics in debug builds.
//! * Java masks shift counts to 5 bits (`int`) or 6 (`long`); Rust panics.
//! * `Integer.MIN_VALUE / -1` is `Integer.MIN_VALUE` in Java; Rust panics.
//! * Java promotes `byte`/`short` to `int` before arithmetic, so a cast back is
//!   a narrowing of an `int` result, not saturating byte arithmetic.
//!
//! This crate provides the operations that get those right, plus the pieces of
//! `java.io` and `java.util` the recovered code actually uses.

#![forbid(unsafe_code)]

pub mod io;
pub mod math;
pub mod random;

pub use io::{DataInputStream, DataOutputStream};
pub use random::Random;

/// The Java exceptions the recovered code can observe.
///
/// A method the original wraps in `try { } catch (Exception e) { ... }` returns
/// `Result<_, JavaError>` and its caller does exactly what the catch block did.
/// A method the original does not guard is allowed to panic: the MIDlet would
/// have died too.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JavaError {
    NullPointer,
    ArrayIndexOutOfBounds {
        index: i32,
        length: i32,
    },
    NegativeArraySize(i32),
    /// `/` or `%` by zero. Overflow is *not* an arithmetic exception in Java.
    Arithmetic,
    IllegalArgument(String),
    ClassCast,
    Io(String),
    RecordStore(String),
    Media(String),
}

impl core::fmt::Display for JavaError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::NullPointer => write!(formatter, "java.lang.NullPointerException"),
            Self::ArrayIndexOutOfBounds { index, length } => write!(
                formatter,
                "java.lang.ArrayIndexOutOfBoundsException: {index} (length {length})"
            ),
            Self::NegativeArraySize(length) => {
                write!(formatter, "java.lang.NegativeArraySizeException: {length}")
            }
            Self::Arithmetic => write!(formatter, "java.lang.ArithmeticException: / by zero"),
            Self::IllegalArgument(message) => {
                write!(formatter, "java.lang.IllegalArgumentException: {message}")
            }
            Self::ClassCast => write!(formatter, "java.lang.ClassCastException"),
            Self::Io(message) => write!(formatter, "java.io.IOException: {message}"),
            Self::RecordStore(message) => write!(
                formatter,
                "javax.microedition.rms.RecordStoreException: {message}"
            ),
            Self::Media(message) => write!(
                formatter,
                "javax.microedition.media.MediaException: {message}"
            ),
        }
    }
}

impl std::error::Error for JavaError {}

pub type JavaResult<T> = Result<T, JavaError>;

/// Converts a Java array length to the host allocation length.
///
/// Java accepts zero and throws `NegativeArraySizeException` for every
/// negative `int`, including a negative value produced by wrapping arithmetic.
/// Keeping this operation in the JVM layer prevents individual transliterations
/// from silently clamping malformed signed counts to empty Rust vectors.
pub fn java_array_len(length: i32) -> JavaResult<usize> {
    if length < 0 {
        Err(JavaError::NegativeArraySize(length))
    } else {
        Ok(length as usize)
    }
}

/// Borrows one array element with Java's signed-index exception semantics.
pub fn java_array_ref<T>(values: &[T], index: i32) -> JavaResult<&T> {
    if index < 0 || index >= values.len() as i32 {
        Err(JavaError::ArrayIndexOutOfBounds {
            index,
            length: values.len() as i32,
        })
    } else {
        Ok(&values[index as usize])
    }
}

/// Mutably borrows one array element with Java's signed-index semantics.
pub fn java_array_mut<T>(values: &mut [T], index: i32) -> JavaResult<&mut T> {
    let length = values.len() as i32;
    if index < 0 || index >= length {
        Err(JavaError::ArrayIndexOutOfBounds { index, length })
    } else {
        Ok(&mut values[index as usize])
    }
}

/// Copies one array element with Java's signed-index exception semantics.
pub fn java_array_get<T: Copy>(values: &[T], index: i32) -> JavaResult<T> {
    Ok(*java_array_ref(values, index)?)
}

/// Mutably borrows one element from a two-dimensional Java array, checking
/// the outer dimension before the inner one.
pub fn java_array_2d_mut<T>(values: &mut [Vec<T>], first: i32, second: i32) -> JavaResult<&mut T> {
    java_array_mut(java_array_mut(values, first)?, second)
}

/// Borrows one element from a three-dimensional Java array in JVM check order.
pub fn java_array_3d_ref<T>(
    values: &[Vec<Vec<T>>],
    first: i32,
    second: i32,
    third: i32,
) -> JavaResult<&T> {
    java_array_ref(
        java_array_ref(java_array_ref(values, first)?, second)?,
        third,
    )
}

/// Mutably borrows one element from a three-dimensional Java array in JVM
/// outer-to-inner check order.
pub fn java_array_3d_mut<T>(
    values: &mut [Vec<Vec<T>>],
    first: i32,
    second: i32,
    third: i32,
) -> JavaResult<&mut T> {
    java_array_mut(
        java_array_mut(java_array_mut(values, first)?, second)?,
        third,
    )
}

/// Indexes a slice with Java array semantics.
///
/// Use inside regions the original guards with `catch (Exception)`, so an
/// out-of-bounds access unwinds to the same handler rather than aborting the
/// process. Outside such a region, index directly and let Rust panic.
#[macro_export]
macro_rules! jget {
    ($array:expr, $index:expr) => {{
        let index: i32 = $index as i32;
        let array = &$array;
        let length = array.len() as i32;
        if index < 0 || index >= length {
            Err($crate::JavaError::ArrayIndexOutOfBounds { index, length })
        } else {
            Ok(array[index as usize])
        }
    }};
}

/// Assigns into a slice with Java array semantics. See [`jget!`].
#[macro_export]
macro_rules! jset {
    ($array:expr, $index:expr, $value:expr) => {{
        let index: i32 = $index as i32;
        let array = &mut $array;
        let length = array.len() as i32;
        if index < 0 || index >= length {
            Err($crate::JavaError::ArrayIndexOutOfBounds { index, length })
        } else {
            array[index as usize] = $value;
            Ok(())
        }
    }};
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jget_reports_java_bounds() {
        let values = [1i32, 2, 3];
        assert_eq!(jget!(values, 1), Ok(2));
        assert_eq!(
            jget!(values, 3),
            Err(JavaError::ArrayIndexOutOfBounds {
                index: 3,
                length: 3
            })
        );
        assert_eq!(
            jget!(values, -1),
            Err(JavaError::ArrayIndexOutOfBounds {
                index: -1,
                length: 3
            })
        );
    }

    #[test]
    fn jset_writes_and_reports() {
        let mut values = [0i32; 2];
        assert_eq!(jset!(values, 0, 7), Ok(()));
        assert_eq!(values[0], 7);
        assert!(jset!(values, 5, 1).is_err());
    }
}
