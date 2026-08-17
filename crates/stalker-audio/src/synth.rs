//! A small band-limited synthesizer for the shipped MIDI music.
//!
//! The original device rendered `0.mid` through its built-in General MIDI
//! synthesizer, which no build carries with it. This renderer keeps what the
//! file itself pins — note starts, durations, keys, velocities, programs,
//! tempo — and substitutes a voice per GM program family. It is
//! deterministic: the same song renders to the same samples on every host,
//! which is what the host-side tests assert. **The timbre is an
//! approximation and is documented as such wherever it is audible.**
//!
//! Two properties matter for it to sound like music rather than like a
//! buzzer, and the first version of this file had neither.
//!
//! *Band limiting.* Naive square and sawtooth waves carry harmonics forever,
//! so every partial above Nyquist folds back down as an inharmonic tone that
//! tracks the melody without belonging to it. The recovered menu track's top
//! note is 1397 Hz, which leaves room for only a handful of harmonics at the
//! old 22.05 kHz rate — the rest were aliasing. The oscillators here are
//! corrected with PolyBLEP at both discontinuities, and the render rate is
//! 44.1 kHz, which moves the residue further out of the way.
//!
//! *Envelopes that match the family.* A plucked string held at full
//! amplitude for the note's whole written duration is the sound of a doorbell,
//! not of a koto. Each family carries its own attack, decay, sustain level and
//! release, so the two guitar parts and the koto lead decay while the string
//! ensemble sustains.
//!
//! The recovered `0.mid` is scored for koto (GM 107), synth and string
//! ensembles (51, 49), synth bass (38), flutes (73), muted and overdriven
//! guitars (29, 30) and a drum kit — which is what the families below cover.
//! Anything outside them falls back to the soft lead.

use crate::midi::MidiSong;

/// The fixed render rate. 44.1 kHz keeps the band-limited oscillators' residue
/// well above the music and costs about 5 MB of f32 samples for the 29-second
/// menu track.
pub const SAMPLE_RATE: u32 = 44_100;

/// The loudness every rendered song is normalized to, as RMS over the whole
/// render.
///
/// Peak normalization — what this renderer used to do — says nothing about how
/// loud a track sounds, because one stray transient sets the peak for the
/// entire song. Average energy is what a listener hears, and it is what the
/// corpus test pins. The recovered `VolumeControl` level then scales this: the
/// menu plays at level 80, so a listener hears `TARGET_RMS * 0.8`.
const TARGET_RMS: f32 = 0.16;

/// The absolute ceiling after normalization, leaving headroom under full
/// scale so that no host's resampling can push a sample into clipping.
const PEAK_CEILING: f32 = 0.9;

/// The waveform an oscillator produces, before the envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wave {
    Sine,
    Triangle,
    Sawtooth,
    Square,
}

/// One voice: an oscillator pair and the envelope the family plays with.
#[derive(Debug, Clone, Copy)]
struct Voice {
    wave: Wave,
    /// A second oscillator, detuned in cents, mixed in at `blend`. Two
    /// slightly detuned saws are what makes an ensemble sound like more than
    /// one player; a single oscillator sounds synthetic in exactly the way the
    /// old placeholder did.
    second: Option<(Wave, f32)>,
    blend: f32,
    /// Seconds to full amplitude.
    attack: f32,
    /// Seconds from full amplitude down to `sustain`.
    decay: f32,
    /// Held level, 0..=1. Zero means a plucked or struck note that dies on its
    /// own regardless of how long the score holds it.
    sustain: f32,
    /// Seconds to fade after the written duration ends.
    release: f32,
    /// Per-family output level, balancing families that carry many notes
    /// against families that carry few.
    level: f32,
}

/// The percussion voices, chosen by GM drum key.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Drum {
    Kick,
    Snare,
    ClosedHat,
    OpenHat,
    Cymbal,
    Tom,
}

const LEAD: Voice = Voice {
    wave: Wave::Square,
    second: Some((Wave::Sawtooth, 7.0)),
    blend: 0.35,
    attack: 0.004,
    decay: 0.25,
    sustain: 0.45,
    release: 0.10,
    level: 0.85,
};

/// Plucked and struck strings (the koto lead): immediate attack, no sustain.
const PLUCK: Voice = Voice {
    wave: Wave::Sawtooth,
    second: Some((Wave::Square, 12.0)),
    blend: 0.3,
    attack: 0.002,
    decay: 0.55,
    sustain: 0.0,
    release: 0.12,
    level: 1.0,
};

/// Guitars: a plucked envelope with a little more body than the koto.
const GUITAR: Voice = Voice {
    wave: Wave::Sawtooth,
    second: Some((Wave::Square, -9.0)),
    blend: 0.45,
    attack: 0.003,
    decay: 0.7,
    sustain: 0.12,
    release: 0.14,
    level: 0.9,
};

/// Basses: a triangle carries the fundamental without the buzz a saw adds
/// down low.
const BASS: Voice = Voice {
    wave: Wave::Triangle,
    second: Some((Wave::Sine, 0.0)),
    blend: 0.5,
    attack: 0.006,
    decay: 0.35,
    sustain: 0.75,
    release: 0.09,
    level: 1.15,
};

/// String and pad ensembles: slow in, full sustain, slow out.
const STRINGS: Voice = Voice {
    wave: Wave::Sawtooth,
    second: Some((Wave::Sawtooth, 9.0)),
    blend: 0.5,
    attack: 0.09,
    decay: 0.20,
    sustain: 0.85,
    release: 0.22,
    level: 0.7,
};

/// Pipes and flutes: nearly a sine, with a breath of the octave above.
const FLUTE: Voice = Voice {
    wave: Wave::Sine,
    second: Some((Wave::Triangle, 1200.0)),
    blend: 0.18,
    attack: 0.05,
    decay: 0.15,
    sustain: 0.9,
    release: 0.13,
    level: 0.8,
};

fn voice_for(program: u8) -> Voice {
    match program {
        24..=31 => GUITAR,
        32..=39 => BASS,
        40..=55 => STRINGS,
        72..=79 => FLUTE,
        // GM's ethnic block, which is where the recovered koto lead lives,
        // plus the chromatic percussion block above the pianos.
        8..=15 | 104..=111 => PLUCK,
        _ => LEAD,
    }
}

/// The GM drum map, to the extent this renderer distinguishes it.
fn drum_for(key: u8) -> Drum {
    match key {
        35 | 36 => Drum::Kick,
        38 | 40 => Drum::Snare,
        37 | 39 => Drum::Snare,
        42 | 44 => Drum::ClosedHat,
        46 => Drum::OpenHat,
        49 | 51 | 52 | 55 | 57 | 59 => Drum::Cymbal,
        41 | 43 | 45 | 47 | 48 | 50 => Drum::Tom,
        _ => Drum::ClosedHat,
    }
}

fn key_frequency(key: u8) -> f32 {
    440.0 * ((f32::from(key) - 69.0) / 12.0).exp2()
}

fn detune(frequency: f32, cents: f32) -> f32 {
    frequency * (cents / 1200.0).exp2()
}

/// The PolyBLEP correction at a waveform discontinuity.
///
/// `phase` is the position in the cycle, `step` the phase advanced per sample.
/// Within one step of a jump the polynomial replaces the naive edge with a
/// band-limited one; elsewhere it contributes nothing.
fn poly_blep(phase: f32, step: f32) -> f32 {
    if phase < step {
        let t = phase / step;
        2.0 * t - t * t - 1.0
    } else if phase > 1.0 - step {
        let t = (phase - 1.0) / step;
        t * t + 2.0 * t + 1.0
    } else {
        0.0
    }
}

/// One band-limited oscillator sample.
///
/// The triangle is the integral of the corrected square, which is why it
/// carries state: integrating is what gives it a band-limited slope instead of
/// a naive ramp. The leak keeps the integrator from drifting.
fn oscillator(wave: Wave, phase: f32, step: f32, triangle_state: &mut f32) -> f32 {
    match wave {
        Wave::Sine => (phase * std::f32::consts::TAU).sin(),
        Wave::Sawtooth => 2.0 * phase - 1.0 - poly_blep(phase, step),
        Wave::Square => {
            let naive = if phase < 0.5 { 1.0 } else { -1.0 };
            let half = if phase < 0.5 {
                phase + 0.5
            } else {
                phase - 0.5
            };
            naive + poly_blep(phase, step) - poly_blep(half, step)
        }
        Wave::Triangle => {
            let naive = if phase < 0.5 { 1.0 } else { -1.0 };
            let half = if phase < 0.5 {
                phase + 0.5
            } else {
                phase - 0.5
            };
            let square = naive + poly_blep(phase, step) - poly_blep(half, step);
            *triangle_state = (1.0 - 0.002) * *triangle_state + step * square;
            *triangle_state * 4.0
        }
    }
}

/// The envelope level at `index` samples into a note held for `held` samples.
fn envelope(voice: &Voice, rate: f32, index: usize, held: usize) -> f32 {
    let seconds = index as f32 / rate;
    let held_seconds = held as f32 / rate;
    let attack_decay = |seconds: f32| -> f32 {
        if seconds < voice.attack {
            seconds / voice.attack.max(f32::EPSILON)
        } else {
            let into_decay = seconds - voice.attack;
            // Exponential rather than linear: a decaying string loses most of
            // its energy early, which is what makes a pluck read as a pluck.
            let decayed = (-3.0 * into_decay / voice.decay.max(f32::EPSILON)).exp();
            voice.sustain + (1.0 - voice.sustain) * decayed
        }
    };
    if seconds < held_seconds {
        attack_decay(seconds)
    } else {
        let into_release = seconds - held_seconds;
        let fade = (-4.0 * into_release / voice.release.max(f32::EPSILON)).exp();
        attack_decay(held_seconds) * fade
    }
}

/// Renders one parsed song to mono f32 PCM at [`SAMPLE_RATE`], normalized to
/// [`TARGET_RMS`] and bounded by [`PEAK_CEILING`].
pub fn render(song: &MidiSong) -> Vec<f32> {
    let rate = SAMPLE_RATE as f32;
    let length_samples = ((song.duration_us as f64 / 1_000_000.0) * f64::from(SAMPLE_RATE)).ceil()
        as usize
        + SAMPLE_RATE as usize / 2;
    let mut mix = vec![0.0f32; length_samples];
    for note in &song.notes {
        let start = ((note.start_us as f64 / 1_000_000.0) * f64::from(SAMPLE_RATE)) as usize;
        let held = ((note.duration_us as f64 / 1_000_000.0) * f64::from(SAMPLE_RATE)) as usize;
        let velocity = f32::from(note.velocity) / 127.0;
        if note.channel == 9 {
            render_drum(&mut mix, start, drum_for(note.key), velocity, rate);
            continue;
        }
        render_pitched(&mut mix, start, held, &voice_for(note.program), note, rate);
    }
    normalize(&mut mix);
    mix
}

fn render_pitched(
    mix: &mut [f32],
    start: usize,
    held: usize,
    voice: &Voice,
    note: &crate::midi::MidiNote,
    rate: f32,
) {
    // A note stops when its envelope is inaudible, not when the score says so:
    // a plucked note with no sustain has already died long before a whole-bar
    // duration elapses, and a sustained one still needs its release.
    let tail = (rate * (voice.release * 2.0 + 0.05)) as usize;
    let natural = if voice.sustain <= f32::EPSILON {
        (rate * voice.decay * 2.5) as usize
    } else {
        usize::MAX - held.max(1)
    };
    let total = held.min(natural) + tail;
    if total == 0 {
        return;
    }
    let amplitude = 0.09 * voice.level * (0.25 + 0.75 * (f32::from(note.velocity) / 127.0));
    let frequency = key_frequency(note.key);
    let step = frequency / rate;
    let second = voice
        .second
        .map(|(wave, cents)| (wave, detune(frequency, cents) / rate));
    let mut phase = 0.0f32;
    let mut second_phase = 0.0f32;
    let mut triangle_state = 0.0f32;
    let mut second_triangle_state = 0.0f32;
    for index in 0..total {
        let Some(slot) = mix.get_mut(start + index) else {
            break;
        };
        let level = envelope(voice, rate, index, held);
        if level <= 0.0001 && index > held {
            break;
        }
        let mut sample = oscillator(voice.wave, phase, step, &mut triangle_state);
        if let Some((wave, second_step)) = second {
            let blended = oscillator(wave, second_phase, second_step, &mut second_triangle_state);
            sample = sample * (1.0 - voice.blend) + blended * voice.blend;
            second_phase += second_step;
            if second_phase >= 1.0 {
                second_phase -= 1.0;
            }
        }
        *slot += sample * amplitude * level;
        phase += step;
        if phase >= 1.0 {
            phase -= 1.0;
        }
    }
}

/// The drum voices: a pitch-dropping sine for the kick, noise plus a body tone
/// for the snare and toms, and high-passed noise for the metal.
fn render_drum(mix: &mut [f32], start: usize, drum: Drum, velocity: f32, rate: f32) {
    let (seconds, amplitude) = match drum {
        Drum::Kick => (0.22, 0.5),
        Drum::Snare => (0.18, 0.32),
        Drum::ClosedHat => (0.05, 0.14),
        Drum::OpenHat => (0.24, 0.14),
        Drum::Cymbal => (0.55, 0.16),
        Drum::Tom => (0.25, 0.3),
    };
    let total = (rate * seconds) as usize;
    // A deterministic noise stream per hit: the position in the song seeds it,
    // so the render stays reproducible sample for sample.
    let mut noise_state: u32 = 0x9e37_79b9 ^ (start as u32).wrapping_mul(2_654_435_761);
    let mut previous_noise = 0.0f32;
    let mut phase = 0.0f32;
    for index in 0..total {
        let Some(slot) = mix.get_mut(start + index) else {
            break;
        };
        let progress = index as f32 / total as f32;
        noise_state = noise_state
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        let white = (noise_state >> 8) as f32 / 8_388_608.0 - 1.0;
        let sample = match drum {
            Drum::Kick => {
                // 110 Hz falling to 48 Hz over the first third of the hit.
                let frequency = 48.0 + 62.0 * (-6.0 * progress).exp();
                phase += frequency / rate;
                if phase >= 1.0 {
                    phase -= 1.0;
                }
                (phase * std::f32::consts::TAU).sin() + white * 0.15 * (-30.0 * progress).exp()
            }
            Drum::Snare | Drum::Tom => {
                let frequency = if drum == Drum::Snare { 185.0 } else { 110.0 };
                phase += frequency / rate;
                if phase >= 1.0 {
                    phase -= 1.0;
                }
                let body = (phase * std::f32::consts::TAU).sin();
                let noise_part = if drum == Drum::Snare { 0.7 } else { 0.35 };
                body * (1.0 - noise_part) + white * noise_part
            }
            Drum::ClosedHat | Drum::OpenHat | Drum::Cymbal => {
                // One-pole high pass: metal is the difference between
                // successive noise samples, not the noise itself.
                let filtered = white - previous_noise;
                previous_noise = white;
                filtered * 0.5
            }
        };
        let decay = match drum {
            Drum::Kick => (-5.0 * progress).exp(),
            Drum::Snare | Drum::Tom => (-7.0 * progress).exp(),
            Drum::ClosedHat => (-14.0 * progress).exp(),
            Drum::OpenHat | Drum::Cymbal => (-4.0 * progress).exp(),
        };
        *slot += sample * amplitude * decay * (0.35 + 0.65 * velocity);
    }
}

/// Where the soft knee begins. Below this, samples pass through untouched.
const KNEE: f32 = 0.6;

/// Normalizes to [`TARGET_RMS`], then rounds off whatever still pokes above
/// the knee.
///
/// The recovered menu track has one full-ensemble hit at 14.4 seconds where
/// eighteen notes land together — six ensemble strings, three muted guitars,
/// two flutes, bass, two overdriven guitars and four drums. Scaling the whole
/// song down to fit that one 23-millisecond transient under the ceiling costs
/// six decibels everywhere else, which is how a track ends up both quiet and
/// lifeless. Instead the transient itself is rounded off: everything below the
/// knee is untouched, and above it a `tanh` curve approaches the ceiling
/// without ever reaching it. The curve is continuous and has unit slope at the
/// knee, so nothing steps.
fn normalize(mix: &mut [f32]) {
    let sum_squares: f64 = mix
        .iter()
        .map(|&sample| f64::from(sample) * f64::from(sample))
        .sum();
    if sum_squares <= 0.0 {
        return;
    }
    let rms = (sum_squares / mix.len() as f64).sqrt() as f32;
    let scale = TARGET_RMS / rms;
    let range = PEAK_CEILING - KNEE;
    for sample in mix.iter_mut() {
        let scaled = *sample * scale;
        let magnitude = scaled.abs();
        *sample = if magnitude <= KNEE {
            scaled
        } else {
            scaled.signum() * (KNEE + range * ((magnitude - KNEE) / range).tanh())
        };
    }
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
            .all(|&sample| sample.abs() <= PEAK_CEILING + f32::EPSILON));
        // 250 ms of note plus the fixed 500 ms tail the buffer always carries.
        let rate = SAMPLE_RATE as usize;
        assert!((rate * 70 / 100..=rate * 80 / 100).contains(&first.len()));
    }

    #[test]
    fn every_voice_family_produces_signal() {
        for (channel, program) in [(0u8, 0u8), (0, 29), (0, 35), (0, 48), (0, 73), (0, 107)] {
            let rendered = render(&one_note_song(channel, program));
            assert!(
                rendered.iter().any(|&sample| sample.abs() > 0.01),
                "voice for channel {channel} program {program} is silent"
            );
        }
    }

    #[test]
    fn every_drum_voice_produces_signal() {
        for key in [36u8, 38, 42, 46, 49, 45] {
            let mut song = one_note_song(9, 0);
            song.notes[0].key = key;
            let rendered = render(&song);
            assert!(
                rendered.iter().any(|&sample| sample.abs() > 0.01),
                "drum key {key} is silent"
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

    /// The point of the PolyBLEP correction: a naive sawtooth run well up the
    /// keyboard folds its harmonics back down as tones that were never in the
    /// score. Measured as energy below the fundamental, where a band-limited
    /// oscillator has nothing to put.
    #[test]
    fn the_oscillators_are_band_limited() {
        let rate = SAMPLE_RATE as f32;
        // 3 kHz: only three harmonics fit under Nyquist, so a naive saw aliases
        // heavily.
        let frequency = 3_000.0;
        let step = frequency / rate;
        let samples = 8_192;
        let mut corrected = Vec::with_capacity(samples);
        let mut naive = Vec::with_capacity(samples);
        let mut phase = 0.0f32;
        let mut unused = 0.0f32;
        for _ in 0..samples {
            corrected.push(oscillator(Wave::Sawtooth, phase, step, &mut unused));
            naive.push(2.0 * phase - 1.0);
            phase += step;
            if phase >= 1.0 {
                phase -= 1.0;
            }
        }
        // Energy in the band below the fundamental, by direct correlation at a
        // few frequencies that no harmonic of 3 kHz occupies.
        let sub_band_energy = |signal: &[f32]| -> f32 {
            [220.0f32, 440.0, 880.0, 1_500.0]
                .iter()
                .map(|&probe| {
                    let (mut real, mut imaginary) = (0.0f32, 0.0f32);
                    for (index, &sample) in signal.iter().enumerate() {
                        let angle = std::f32::consts::TAU * probe * index as f32 / rate;
                        real += sample * angle.cos();
                        imaginary += sample * angle.sin();
                    }
                    (real * real + imaginary * imaginary) / (signal.len() as f32).powi(2)
                })
                .sum()
        };
        let corrected_alias = sub_band_energy(&corrected);
        let naive_alias = sub_band_energy(&naive);
        assert!(
            corrected_alias < naive_alias * 0.5,
            "PolyBLEP left {corrected_alias:.6} of aliasing against the naive {naive_alias:.6}"
        );
    }

    /// Every render lands on the same loudness, whatever the song's own
    /// levels: the museum plays 21 different MIDI payloads and they should not
    /// each need their own volume knob.
    #[test]
    fn renders_are_normalized_to_the_target_loudness() {
        let mut quiet = one_note_song(0, 48);
        quiet.notes[0].velocity = 20;
        let mut loud = one_note_song(0, 48);
        loud.notes[0].velocity = 127;
        let rms = |samples: &[f32]| -> f32 {
            (samples
                .iter()
                .map(|&sample| f64::from(sample) * f64::from(sample))
                .sum::<f64>()
                / samples.len() as f64)
                .sqrt() as f32
        };
        let quiet_rms = rms(&render(&quiet));
        let loud_rms = rms(&render(&loud));
        assert!((quiet_rms - TARGET_RMS).abs() < 0.001, "quiet: {quiet_rms}");
        assert!((loud_rms - TARGET_RMS).abs() < 0.001, "loud: {loud_rms}");
    }
}
