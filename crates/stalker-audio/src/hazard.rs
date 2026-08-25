//! Environmental sounds borrowed from the installed PC Shadow of Chernobyl.
//!
//! These are the original `sounds/anomaly/buzz_idle.ogg` and
//! `sounds/detectors/geiger_click3.ogg` assets, decoded once from the user's
//! installed 1.0006 data archives as deterministic PCM16 WAV, shipped from the
//! private resources repository (`crates/stalker-audio/assets/` is fetched,
//! never committed here).
//! Their source Ogg SHA-256 digests are, respectively,
//! `ffa056afcdd35752d0604e1cdf41bc51853c0808c8fb0ceb7c4b701d3609dcc6`
//! and `62631fc35a710db6651393d1cbf4245fd84bd6e2a267942382cd5058403bd549`.

const ZONE_BUZZ_WAV: &[u8] = include_bytes!("../assets/zone-buzz.wav");
const GEIGER_CLICK_WAV: &[u8] = include_bytes!("../assets/geiger-click.wav");

/// The anomaly's quiet continuous hiss.
pub fn zone_buzz_samples() -> Result<(Vec<f32>, u32), String> {
    crate::wav::decode_pcm16_mono(ZONE_BUZZ_WAV, "zone buzz")
}

/// One short Geiger-counter click.
pub fn geiger_click_samples() -> Result<(Vec<f32>, u32), String> {
    crate::wav::decode_pcm16_mono(GEIGER_CLICK_WAV, "Geiger click")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_soc_hazard_sounds_decode() {
        let (buzz, buzz_rate) = zone_buzz_samples().expect("zone buzz decodes");
        let (click, click_rate) = geiger_click_samples().expect("Geiger click decodes");
        assert_eq!((buzz_rate, click_rate), (44_100, 44_100));
        assert_eq!(buzz.len(), 234_901);
        assert_eq!(click.len(), 4_696);
        assert!(buzz.iter().any(|sample| sample.abs() > 0.01));
        assert!(click.iter().any(|sample| sample.abs() > 0.01));
    }
}
