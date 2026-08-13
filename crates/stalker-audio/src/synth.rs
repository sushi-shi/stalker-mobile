//! A deliberately small placeholder synthesizer for the shipped menu music.
//!
//! The original device rendered `0.mid` through its built-in General MIDI
//! synthesizer, which no build carries with it. This renderer keeps what the
//! file itself pins — note starts, durations, keys, velocities, tempo — and
//! substitutes an honest placeholder voice per GM program family (and a
//! noise voice for percussion channel 9). It is deterministic: the same
//! song renders to the same samples on every host, which is what the
//! host-side tests assert. **The timbre is an approximation and is
//! documented as such wherever it is audible.**

use crate::midi::MidiSong;

/// The fixed render rate. 22.05 kHz mono keeps the 29-second menu track
/// around 2.5 MB of f32 samples while staying comfortably above the
/// placeholder voices' harmonic content.
pub const SAMPLE_RATE: u32 = 22_050;

/// The waveform families the placeholder voices use.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Voice {
    /// Percussion channel 9: a decaying noise burst.
    Noise,
    /// GM basses (32..=39): triangle.
    Triangle,
    /// GM strings/ensembles (40..=55): soft sawtooth, slow attack.
    Sawtooth,
    /// GM pipes (72..=79): sine.
    Sine,
    /// Everything else (the guitars and the koto lead here): square.
    Square,
}

fn voice_for(channel: u8, program: u8) -> Voice {
    if channel == 9 {
        Voice::Noise
    } else {
        match program {
            32..=39 => Voice::Triangle,
            40..=55 => Voice::Sawtooth,
            72..=79 => Voice::Sine,
            _ => Voice::Square,
        }
    }
}

fn key_frequency(key: u8) -> f32 {
    440.0 * ((f32::from(key) - 69.0) / 12.0).exp2()
}

/// Renders one parsed song to mono f32 PCM at [`SAMPLE_RATE`], peak-limited
/// to 0.9.
pub fn render(song: &MidiSong) -> Vec<f32> {
    let rate = SAMPLE_RATE as f32;
    let length_samples = ((song.duration_us as f64 / 1_000_000.0) * f64::from(SAMPLE_RATE)).ceil()
        as usize
        + SAMPLE_RATE as usize / 10;
    let mut mix = vec![0.0f32; length_samples];
    for note in &song.notes {
        let voice = voice_for(note.channel, note.program);
        let start = ((note.start_us as f64 / 1_000_000.0) * f64::from(SAMPLE_RATE)) as usize;
        let held = ((note.duration_us as f64 / 1_000_000.0) * f64::from(SAMPLE_RATE)) as usize;
        let release = (rate * 0.06) as usize;
        let total = match voice {
            // Percussion ignores the held length beyond a short decay.
            Voice::Noise => (rate * 0.12) as usize,
            _ => held + release,
        };
        if total == 0 {
            continue;
        }
        let amplitude = 0.12 * f32::from(note.velocity) / 127.0;
        let attack = match voice {
            Voice::Sawtooth => (rate * 0.04) as usize,
            _ => (rate * 0.005) as usize,
        }
        .max(1);
        let frequency = key_frequency(note.key);
        // Deterministic per-note noise stream.
        let mut noise_state: u32 =
            0x9e37_79b9 ^ (u32::from(note.key) << 8) ^ (note.start_us as u32);
        let mut phase: f32 = 0.0;
        let phase_step = frequency / rate;
        for index in 0..total {
            let Some(slot) = mix.get_mut(start + index) else {
                break;
            };
            let envelope = {
                let rise = (index as f32 / attack as f32).min(1.0);
                let fall = match voice {
                    Voice::Noise => 1.0 - index as f32 / total as f32,
                    _ => {
                        if index < held {
                            1.0
                        } else {
                            1.0 - (index - held) as f32 / release as f32
                        }
                    }
                };
                rise * fall.max(0.0)
            };
            let sample = match voice {
                Voice::Sine => (phase * std::f32::consts::TAU).sin(),
                Voice::Square => {
                    if phase < 0.5 {
                        1.0
                    } else {
                        -1.0
                    }
                }
                Voice::Triangle => 4.0 * (phase - 0.5).abs() - 1.0,
                Voice::Sawtooth => 2.0 * phase - 1.0,
                Voice::Noise => {
                    noise_state = noise_state
                        .wrapping_mul(1_664_525)
                        .wrapping_add(1_013_904_223);
                    (noise_state >> 8) as f32 / f32::from(u16::MAX) / 128.0 - 1.0
                }
            };
            *slot += sample * amplitude * envelope;
            phase += phase_step;
            if phase >= 1.0 {
                phase -= 1.0;
            }
        }
    }
    let peak = mix
        .iter()
        .fold(0.0f32, |peak, &sample| peak.max(sample.abs()));
    if peak > 0.9 {
        let scale = 0.9 / peak;
        for sample in &mut mix {
            *sample *= scale;
        }
    }
    mix
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midi::MidiNote;

    fn one_note_song(channel: u8, program: u8) -> MidiSong {
        MidiSong {
            format: 0,
            track_count: 1,
            ticks_per_quarter: 96,
            notes: vec![MidiNote {
                start_us: 0,
                duration_us: 250_000,
                channel,
                key: 69,
                velocity: 100,
                program,
            }],
            duration_us: 250_000,
        }
    }

    #[test]
    fn rendering_is_deterministic_and_bounded() {
        let song = one_note_song(0, 0);
        let first = render(&song);
        let second = render(&song);
        assert_eq!(first, second);
        assert!(first.iter().any(|&sample| sample != 0.0));
        assert!(first
            .iter()
            .all(|&sample| sample.abs() <= 0.9 + f32::EPSILON));
        // 250 ms note + 60 ms release fit inside the ~350 ms buffer
        // (duration plus the fixed 100 ms tail).
        let rate = SAMPLE_RATE as usize;
        assert!((rate * 31 / 100..=rate * 36 / 100).contains(&first.len()));
    }

    #[test]
    fn every_voice_family_produces_signal() {
        for (channel, program) in [(0u8, 0u8), (0, 35), (0, 48), (0, 73), (9, 0)] {
            let rendered = render(&one_note_song(channel, program));
            assert!(
                rendered.iter().any(|&sample| sample.abs() > 0.01),
                "voice for channel {channel} program {program} is silent"
            );
        }
    }

    #[test]
    fn an_empty_song_renders_leading_silence_only() {
        let song = MidiSong {
            format: 0,
            track_count: 0,
            ticks_per_quarter: 96,
            notes: Vec::new(),
            duration_us: 0,
        };
        let rendered = render(&song);
        assert!(rendered.iter().all(|&sample| sample == 0.0));
    }
}
