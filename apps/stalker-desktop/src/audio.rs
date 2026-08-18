//! Audible native endpoint for the shared audio director.
//!
//! Policy (which track, when, at what gain) lives in
//! `stalker_audio::director`; this module only executes [`SinkOp`]s. The
//! dev shell provides no ALSA pkg-config for an in-process cpal/rodio
//! output, so playback follows the pattern the transliteration runner
//! established: one external `ffplay` process per start, killed by the next
//! start or stop — exactly the recovered stop-before-start single channel.
//!
//! Per track:
//! - the five AMR effects are validated by the shared RFC 4867 parser and
//!   extracted byte-exact; `ffplay` (the dev shell's ffmpeg lineage)
//!   carries the proven AMR-NB ACELP decoder;
//! - the MIDI menu track is rendered by the shared placeholder synthesizer
//!   to a WAV once at load, so both hosts sound the same documented
//!   approximation (exact notes and timing, placeholder timbre).
//!
//! Vibration goes to a real Linux evdev force-feedback device when the
//! machine has one and this login may open it (see [`crate::haptics`]), and
//! is otherwise a *counted, explained* refusal rather than silence. Either
//! way the endpoint's own [`VibrationReport`] says what happened, beside the
//! director's count of what the recovered gates let through.
//!
//! Any preparation or spawn failure degrades to counted-but-silent with a
//! one-time warning; the director's stats stay honest either way.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};

use stalker_audio::director::{AudioSink, SinkOp, VibrationReport};
use stalker_audio::tracks::TrackId;
use stalker_content::ContentDatabase;

static NEXT_AUDIO_DIRECTORY: AtomicU64 = AtomicU64::new(0);

struct PreparedTrack {
    file: PathBuf,
    duration_millis: u32,
}

/// The desktop playback endpoint.
pub struct NativeAudioSink {
    directory: PathBuf,
    tracks: [Option<PreparedTrack>; 6],
    active: Option<Child>,
    warned: BTreeSet<String>,
    /// The force-feedback endpoint, or the reason there is none.
    vibrator: crate::haptics::Vibrator,
    vibration: VibrationReport,
}

/// Minimal RIFF/WAVE wrapper for mono 16-bit PCM.
fn wav_bytes(samples: &[f32], sample_rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut bytes = Vec::with_capacity(44 + samples.len() * 2);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_len).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_len.to_le_bytes());
    for &sample in samples {
        let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    bytes
}

impl NativeAudioSink {
    /// Prepares the six recovered tracks from an imported archive.
    /// Preparation failures are per-track warnings, not errors: the game
    /// keeps running with the remaining tracks (or none).
    pub fn new(content: &ContentDatabase) -> Result<Self, String> {
        let serial = NEXT_AUDIO_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        let directory = std::env::temp_dir().join(format!(
            "stalker-play-audio-{}-{serial}",
            std::process::id()
        ));
        std::fs::create_dir_all(&directory)
            .map_err(|error| format!("{}: {error}", directory.display()))?;
        let vibrator = crate::haptics::Vibrator::open();
        let vibration = VibrationReport {
            endpoint: vibrator.endpoint().to_owned(),
            refusal: vibrator.refusal().map(ToOwned::to_owned),
            ..VibrationReport::default()
        };
        eprintln!("{}", vibration.summary());
        let mut sink = Self {
            directory,
            tracks: Default::default(),
            active: None,
            warned: BTreeSet::new(),
            vibrator,
            vibration,
        };
        for track in TrackId::ALL {
            match sink.prepare(content, track) {
                Ok(prepared) => sink.tracks[track.index()] = Some(prepared),
                Err(error) => eprintln!(
                    "warning: audio track {} ({}) is silent: {error}",
                    track.index(),
                    track.engine_asset()
                ),
            }
        }
        Ok(sink)
    }

    fn prepare(&self, content: &ContentDatabase, track: TrackId) -> Result<PreparedTrack, String> {
        let name = track.archive_asset();
        let bytes = content
            .asset(name)
            .ok_or_else(|| format!("archive asset {name} is absent"))?
            .bytes();
        if track.is_midi() {
            let song = stalker_audio::midi::parse(bytes).map_err(|error| error.to_string())?;
            let rendered = stalker_audio::synth::render(&song);
            let file = self.directory.join(format!("{}.wav", track.index()));
            std::fs::write(
                &file,
                wav_bytes(&rendered, stalker_audio::synth::SAMPLE_RATE),
            )
            .map_err(|error| format!("{}: {error}", file.display()))?;
            Ok(PreparedTrack {
                file,
                duration_millis: (song.duration_us / 1_000) as u32,
            })
        } else {
            let parsed = stalker_audio::amr::parse(bytes).map_err(|error| error.to_string())?;
            let file = self.directory.join(name);
            std::fs::write(&file, bytes).map_err(|error| format!("{}: {error}", file.display()))?;
            Ok(PreparedTrack {
                file,
                duration_millis: parsed.duration_millis(),
            })
        }
    }

    /// What this endpoint did with the vibration requests it was handed.
    pub fn vibration(&self) -> &VibrationReport {
        &self.vibration
    }

    /// The prepared duration of one track, when it prepared.
    pub fn track_duration_millis(&self, track: TrackId) -> Option<u32> {
        self.tracks[track.index()]
            .as_ref()
            .map(|prepared| prepared.duration_millis)
    }

    fn warn_once(&mut self, key: String) {
        if self.warned.insert(key.clone()) {
            eprintln!("warning: {key}");
        }
    }

    fn stop_active(&mut self) {
        if let Some(mut child) = self.active.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }

    fn start(&mut self, track: TrackId, gain: f32, repeat: bool) {
        self.stop_active();
        let Some(prepared) = &self.tracks[track.index()] else {
            self.warn_once(format!(
                "audio track {} was not prepared; playing silently",
                track.engine_asset()
            ));
            return;
        };
        let volume = (gain.clamp(0.0, 1.0) * 100.0).round() as i32;
        match Command::new("ffplay")
            .args([
                "-nodisp",
                "-autoexit",
                "-loglevel",
                "quiet",
                "-volume",
                &volume.to_string(),
            ])
            // ffplay's `-loop 0` is its forever loop.
            .args(if repeat { &["-loop", "0"][..] } else { &[][..] })
            .arg(&prepared.file)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
        {
            Ok(child) => self.active = Some(child),
            Err(error) => self.warn_once(format!("ffplay unavailable, audio is silent: {error}")),
        }
    }
}

impl AudioSink for NativeAudioSink {
    fn vibration_report(&self) -> Option<VibrationReport> {
        Some(self.vibration.clone())
    }

    fn apply(&mut self, op: &SinkOp) {
        match op {
            SinkOp::StopActive => self.stop_active(),
            SinkOp::Start {
                track,
                gain,
                repeat,
            } => self.start(*track, *gain, *repeat),
            SinkOp::Vibrate { millis } => {
                self.vibration.requested += 1;
                self.vibration.requested_millis += u64::from(*millis);
                match self.vibrator.play(*millis) {
                    Ok(()) => self.vibration.delivered += 1,
                    Err(error) => {
                        self.vibration.refused += 1;
                        // The reason is kept every time -- a device that
                        // starts refusing mid-session must not keep reporting
                        // the reason it gave at boot -- but only said once.
                        self.vibration.refusal = Some(error.clone());
                        self.warn_once(format!("vibration is unavailable: {error}"));
                    }
                }
            }
        }
    }
}

impl Drop for NativeAudioSink {
    fn drop(&mut self) {
        self.stop_active();
        let _ = std::fs::remove_dir_all(&self.directory);
    }
}
