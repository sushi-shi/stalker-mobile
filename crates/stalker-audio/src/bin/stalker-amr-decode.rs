//! Decodes an AMR-NB storage blob to headerless 8 kHz signed 16-bit PCM.
//!
//! This exists so the reference comparison in `tools/audio/` can drive the
//! *shipped* decoder rather than a copy of it: the oracle gate must exercise
//! the production path, and a second implementation written for testing
//! would prove nothing about what the game plays.

use std::env;
use std::fs;
use std::process::ExitCode;

fn main() -> ExitCode {
    let arguments: Vec<String> = env::args().skip(1).collect();
    let [input, output] = arguments.as_slice() else {
        eprintln!("usage: stalker-amr-decode <input.amr> <output.pcm>");
        eprintln!("writes little-endian signed 16-bit mono samples at 8 kHz");
        return ExitCode::from(2);
    };

    let bytes = match fs::read(input) {
        Ok(bytes) => bytes,
        Err(error) => {
            eprintln!("stalker-amr-decode: {input}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let track = match stalker_audio::amr::parse(&bytes) {
        Ok(track) => track,
        Err(error) => {
            eprintln!("stalker-amr-decode: {input}: {error}");
            return ExitCode::FAILURE;
        }
    };
    let samples = match track.decode() {
        Ok(samples) => samples,
        Err(error) => {
            eprintln!("stalker-amr-decode: {input}: {error}");
            return ExitCode::FAILURE;
        }
    };

    let mut octets = Vec::with_capacity(samples.len() * 2);
    for sample in &samples {
        octets.extend_from_slice(&sample.to_le_bytes());
    }
    if let Err(error) = fs::write(output, &octets) {
        eprintln!("stalker-amr-decode: {output}: {error}");
        return ExitCode::FAILURE;
    }
    eprintln!(
        "{input}: {} frames, {} samples, {} ms",
        track.frames.len(),
        samples.len(),
        track.duration_millis()
    );
    ExitCode::SUCCESS
}
