//! The optional first-death music unlocked by the main-menu `letov` code.
//!
//! This is deliberately presentation content rather than a recovered N70
//! track. The excerpt (fetched from the private resources repository) is IMA
//! ADPCM so the seven-minute loop
//! does not add a large uncompressed PCM blob to every native and WASM build;
//! both hosts decode these exact samples through this small shared decoder.

/// The gain ramp used each time the player enters the camp.
pub const FADE_IN_SECONDS: u32 = 3;
/// Exact decoded duration of the 7:40-to-end excerpt, rounded up so the
/// terminal event cannot precede its final sample.
pub const DURATION_MILLIS: u64 = 432_459;

const DEATH_MUSIC_WAV: &[u8] = include_bytes!("../assets/death_music.wav");

/// Decodes the bundled mono IMA ADPCM WAV into normalized samples.
pub fn samples() -> Result<(Vec<f32>, u32), String> {
    decode_ima_adpcm_mono_wav(DEATH_MUSIC_WAV)
}

fn decode_ima_adpcm_mono_wav(bytes: &[u8]) -> Result<(Vec<f32>, u32), String> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("death music is not a RIFF/WAVE file".to_owned());
    }

    let mut cursor = 12usize;
    let mut format = None;
    let mut sample_count = None;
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
            .ok_or_else(|| "death-music WAV chunk size overflows".to_owned())?;
        if end > bytes.len() {
            return Err("death-music WAV chunk is truncated".to_owned());
        }
        match id {
            b"fmt " => {
                if size < 20 {
                    return Err("death-music WAV fmt chunk is truncated".to_owned());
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
                format = Some((
                    u16_at(0),
                    u16_at(2),
                    sample_rate,
                    u16_at(12),
                    u16_at(14),
                    u16_at(18),
                ));
            }
            b"fact" if size >= 4 => {
                sample_count = Some(u32::from_le_bytes(
                    bytes[start..start + 4]
                        .try_into()
                        .expect("four-byte sample count"),
                ) as usize);
            }
            b"data" => data = Some(&bytes[start..end]),
            _ => {}
        }
        cursor = end + (size & 1);
    }

    let Some((encoding, channels, sample_rate, block_align, bits, samples_per_block)) = format
    else {
        return Err("death-music WAV has no fmt chunk".to_owned());
    };
    if encoding != 0x11 || channels != 1 || bits != 4 || sample_rate == 0 {
        return Err(format!(
            "death-music WAV must be mono IMA ADPCM, got encoding {encoding}, channels {channels}, {bits} bits"
        ));
    }
    let block_align = usize::from(block_align);
    let samples_per_block = usize::from(samples_per_block);
    if block_align < 4 || samples_per_block != (block_align - 4) * 2 + 1 {
        return Err("death-music WAV has inconsistent IMA block geometry".to_owned());
    }
    let expected = sample_count.ok_or_else(|| "death-music WAV has no fact chunk".to_owned())?;
    let data = data.ok_or_else(|| "death-music WAV has no data chunk".to_owned())?;

    let mut decoded = Vec::with_capacity(expected);
    for block in data.chunks(block_align) {
        if decoded.len() == expected {
            break;
        }
        if block.len() < 4 {
            return Err("death-music WAV has a partial IMA block header".to_owned());
        }
        let mut predictor = i32::from(i16::from_le_bytes([block[0], block[1]]));
        let mut step_index = usize::from(block[2]);
        if step_index >= STEP_TABLE.len() {
            return Err("death-music WAV has an invalid IMA step index".to_owned());
        }
        decoded.push(predictor as f32 / 32_768.0);
        let block_end = (decoded.len() - 1 + samples_per_block).min(expected);
        for &byte in &block[4..] {
            for nibble in [byte & 0x0f, byte >> 4] {
                if decoded.len() == block_end {
                    break;
                }
                let step = STEP_TABLE[step_index];
                let mut difference = step >> 3;
                if nibble & 1 != 0 {
                    difference += step >> 2;
                }
                if nibble & 2 != 0 {
                    difference += step >> 1;
                }
                if nibble & 4 != 0 {
                    difference += step;
                }
                if nibble & 8 != 0 {
                    predictor -= difference;
                } else {
                    predictor += difference;
                }
                predictor = predictor.clamp(i32::from(i16::MIN), i32::from(i16::MAX));
                step_index = (step_index as i32 + INDEX_TABLE[usize::from(nibble)])
                    .clamp(0, (STEP_TABLE.len() - 1) as i32) as usize;
                decoded.push(predictor as f32 / 32_768.0);
            }
        }
        if decoded.len() != block_end {
            return Err("death-music WAV has a truncated IMA block".to_owned());
        }
    }
    if decoded.len() != expected {
        return Err(format!(
            "death-music WAV declares {expected} samples but decodes {}",
            decoded.len()
        ));
    }
    Ok((decoded, sample_rate))
}

const INDEX_TABLE: [i32; 16] = [-1, -1, -1, -1, 2, 4, 6, 8, -1, -1, -1, -1, 2, 4, 6, 8];

const STEP_TABLE: [i32; 89] = [
    7, 8, 9, 10, 11, 12, 13, 14, 16, 17, 19, 21, 23, 25, 28, 31, 34, 37, 41, 45, 50, 55, 60, 66,
    73, 80, 88, 97, 107, 118, 130, 143, 157, 173, 190, 209, 230, 253, 279, 307, 337, 371, 408, 449,
    494, 544, 598, 658, 724, 796, 876, 963, 1060, 1166, 1282, 1411, 1552, 1707, 1878, 2066, 2272,
    2499, 2749, 3024, 3327, 3660, 4026, 4428, 4871, 5358, 5894, 6484, 7132, 7845, 8630, 9493,
    10442, 11487, 12635, 13899, 15289, 16818, 18500, 20350, 22385, 24623, 27086, 29794, 32767,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_excerpt_is_the_requested_tail() {
        let (samples, sample_rate) = samples().expect("bundled death music decodes");
        assert_eq!(sample_rate, 22_050);
        assert_eq!(samples.len(), 9_535_720);
        assert!(samples.iter().any(|sample| sample.abs() > 0.01));
    }

    #[test]
    fn malformed_wav_is_rejected() {
        assert!(decode_ima_adpcm_mono_wav(b"not a wave").is_err());
    }
}
