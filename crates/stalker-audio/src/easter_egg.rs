//! The deliberately hidden main-menu music sequence.
//!
//! The recovered menu MIDI remains the ordinary soundtrack. If one menu
//! session lasts long enough, both hosts play the same sequence around a
//! locally supplied guitar excerpt, then return to the MIDI forever.

/// Complete plays of the original menu track before the hidden sequence.
pub const INTRO_MENU_LOOPS: u32 = 10;
/// Silence between the tenth menu-track play and the guitar excerpt.
pub const SILENCE_BEFORE_SECONDS: u32 = 20;
/// Silence between the excerpt and the final uninterrupted menu loop.
pub const SILENCE_AFTER_SECONDS: u32 = 30;

const CLIP_WAV: &[u8] = include_bytes!("../assets/menu-easter-egg.wav");

/// Decodes the repository's PCM WAV excerpt to mono normalized samples.
///
/// The parser is intentionally narrow: this is a build-owned asset, so a
/// format change should fail visibly instead of silently acquiring a second
/// general-purpose audio decoder.
pub fn clip_samples() -> Result<(Vec<f32>, u32), String> {
    decode_pcm16_mono_wav(CLIP_WAV)
}

fn decode_pcm16_mono_wav(bytes: &[u8]) -> Result<(Vec<f32>, u32), String> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("easter-egg asset is not a RIFF/WAVE file".to_owned());
    }

    let mut cursor = 12usize;
    let mut format = None;
    let mut data = None;
    while cursor.checked_add(8).is_some_and(|end| end <= bytes.len()) {
        let id = &bytes[cursor..cursor + 4];
        let size = u32::from_le_bytes(
            bytes[cursor + 4..cursor + 8]
                .try_into()
                .expect("four-byte chunk size"),
        ) as usize;
        let start = cursor + 8;
        let end = start
            .checked_add(size)
            .ok_or_else(|| "easter-egg WAV chunk size overflows".to_owned())?;
        if end > bytes.len() {
            return Err("easter-egg WAV chunk is truncated".to_owned());
        }
        match id {
            b"fmt " => {
                if size < 16 {
                    return Err("easter-egg WAV fmt chunk is truncated".to_owned());
                }
                let u16_at = |offset: usize| {
                    u16::from_le_bytes(
                        bytes[start + offset..start + offset + 2]
                            .try_into()
                            .expect("two-byte WAV field"),
                    )
                };
                let sample_rate = u32::from_le_bytes(
                    bytes[start + 4..start + 8]
                        .try_into()
                        .expect("four-byte sample rate"),
                );
                format = Some((u16_at(0), u16_at(2), sample_rate, u16_at(14)));
            }
            b"data" => data = Some(&bytes[start..end]),
            _ => {}
        }
        cursor = end + (size & 1);
    }

    let Some((encoding, channels, sample_rate, bits_per_sample)) = format else {
        return Err("easter-egg WAV has no fmt chunk".to_owned());
    };
    if (encoding, channels, bits_per_sample) != (1, 1, 16) || sample_rate == 0 {
        return Err(format!(
            "easter-egg WAV must be mono PCM16, got encoding {encoding}, channels {channels}, {bits_per_sample} bits"
        ));
    }
    let data = data.ok_or_else(|| "easter-egg WAV has no data chunk".to_owned())?;
    if data.len() % 2 != 0 {
        return Err("easter-egg WAV data has a partial PCM16 sample".to_owned());
    }
    let samples = data
        .chunks_exact(2)
        .map(|sample| f32::from(i16::from_le_bytes([sample[0], sample[1]])) / 32_768.0)
        .collect();
    Ok((samples, sample_rate))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_clip_is_the_requested_segment() {
        let (samples, sample_rate) = clip_samples().expect("bundled WAV decodes");
        assert_eq!(sample_rate, 22_050);
        assert_eq!(samples.len(), 33 * sample_rate as usize);
        assert!(samples.iter().any(|sample| sample.abs() > 0.01));
    }

    #[test]
    fn malformed_wav_is_rejected() {
        assert!(decode_pcm16_mono_wav(b"not a wave").is_err());
    }
}
