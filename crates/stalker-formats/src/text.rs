//! Glyph-index text decoding.

use std::fmt::Write as _;

/// Glyphs 0-77 are stable across the inspected Latin-capable font atlases.
/// The compact font deliberately reuses lowercase `o` for digit `0` and
/// lowercase `s` for digit `5`, so those decimal digits have no distinct glyph.
pub const BASIC_GLYPHS: &[u8; 78] =
    b"o1234s6789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnpqrtuvwxyz=:.,!?+-#/\\'\"()$%&";

/// Decodes the shared basic glyph range and preserves unknown language-specific
/// glyphs as decimal `{NN}` tokens for subsequent code-page mapping.
pub fn decode_lossy(glyphs: &[u8]) -> String {
    let mut output = String::new();
    for &glyph in glyphs {
        match glyph {
            0..=77 => output.push(BASIC_GLYPHS[glyph as usize] as char),
            0xFE => output.push('\n'),
            0xFF => output.push(' '),
            unknown => {
                write!(output, "{{{unknown}}}").unwrap();
            }
        }
    }
    output
}

#[cfg(test)]
mod tests {
    use super::decode_lossy;

    #[test]
    fn decodes_basic_glyphs_and_controls() {
        assert_eq!(
            decode_lossy(&[17, 14, 21, 21, 24, 0xFF, 32, 24, 27, 21, 13, 64]),
            "HELLO WORLD!"
        );
        assert_eq!(decode_lossy(&[78, 0xFE, 77]), "{78}\n&");
    }
}
