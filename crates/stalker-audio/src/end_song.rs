//! The campaign-completion song.
//!
//! A locally supplied guitar excerpt played once, in place of the menu MIDI,
//! on the main menu the game returns to after the campaign is finished. The
//! clip file keeps its historical `menu-easter-egg` name from the removed
//! main-menu easter egg it was first authored for; only its role has moved.

/// Fade applied to the tail of the extracted recording so its cut does not
/// produce an abrupt musical stop.
pub const CLIP_FADE_OUT_SECONDS: u32 = 2;

const CLIP_WAV: &[u8] = include_bytes!("../assets/menu-easter-egg.wav");

/// Decodes the fetched PCM WAV excerpt to mono normalized samples.
///
/// The parser is intentionally narrow: this is a build-owned asset, so a
/// format change should fail visibly instead of silently acquiring a second
/// general-purpose audio decoder.
pub fn clip_samples() -> Result<(Vec<f32>, u32), String> {
    let (mut samples, sample_rate) = crate::wav::decode_pcm16_mono(CLIP_WAV, "end-song asset")?;
    fade_out(&mut samples, sample_rate, CLIP_FADE_OUT_SECONDS);
    Ok((samples, sample_rate))
}

fn fade_out(samples: &mut [f32], sample_rate: u32, seconds: u32) {
    let requested = sample_rate.saturating_mul(seconds) as usize;
    let fade_samples = requested.min(samples.len());
    if fade_samples == 0 {
        return;
    }
    let denominator = fade_samples.saturating_sub(1).max(1) as f32;
    let fade_start = samples.len() - fade_samples;
    for (offset, sample) in samples[fade_start..].iter_mut().enumerate() {
        let remaining = fade_samples - 1 - offset;
        *sample *= remaining as f32 / denominator;
    }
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
        assert_eq!(samples.last(), Some(&0.0));
    }

    #[test]
    fn fade_preserves_the_clip_length_and_reaches_silence() {
        let mut samples = vec![1.0; 8];
        fade_out(&mut samples, 2, 2);
        assert_eq!(
            samples,
            vec![1.0, 1.0, 1.0, 1.0, 1.0, 2.0 / 3.0, 1.0 / 3.0, 0.0]
        );
    }
}
