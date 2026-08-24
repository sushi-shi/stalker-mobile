//! Audible native endpoint for the shared audio director.
//!
//! Policy (which track, when, at what gain) lives in
//! `stalker_audio::director`; this module only executes [`SinkOp`]s.
//!
//! # Native decoding
//!
//! Every native track is PCM this project produced: the five AMR effects come
//! from the shared 3GPP decoder in `stalker_audio::amr`, and the menu music
//! from the shared synthesizer. This host hands that PCM to the sound card.
//! Nothing is shelled out to, so there is no external player to be missing.
//! The packaged browser build instead receives compact Ogg derivatives made
//! from the same reviewed decoders at site-build time, then lets WebAudio
//! decode them asynchronously without blocking its UI thread.
//!
//! Preparation resamples each track to the device's rate once, up front,
//! through `stalker_audio::resample`. The audio callback then only reads,
//! scales, and advances: no allocation, no decoding, no file I/O.
//!
//! # The recovered single channel
//!
//! `AudioManager.play` stops whatever was playing before it starts anything,
//! so at most one track sounds at a time. That is enforced here by the shape
//! of the shared state: there is one active buffer, and starting a track
//! replaces it. The director decides *when*; this only obeys.
//!
//! Vibration goes to a real Linux evdev force-feedback device when the
//! machine has one and this login may open it (see [`crate::haptics`]), and
//! is otherwise a *counted, explained* refusal rather than silence. Either
//! way the endpoint's own [`VibrationReport`] says what happened, beside the
//! director's count of what the recovered gates let through. Playback and
//! haptics fail independently: a machine with no sound card still vibrates,
//! and a machine whose login cannot open an event device still plays.
//!
//! A missing or unopenable audio device degrades to counted-but-silent with
//! a one-time warning, so the director's statistics stay honest on a machine
//! with neither.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use stalker_audio::director::{AudioSink, SinkOp, VibrationReport};
use stalker_audio::tracks::TrackId;
use stalker_content::ContentDatabase;

/// The rate tracks are prepared at when no device could be opened.
///
/// Nothing plays in that case; the rate only has to be a legal divisor for
/// the reported durations.
const SILENT_RATE: u32 = 44_100;

struct PreparedTrack {
    /// Samples at the output device's rate, shared with the audio callback.
    samples: Arc<[f32]>,
    duration_millis: u32,
}

enum ActivePlayback {
    Track {
        samples: Arc<[f32]>,
        position: usize,
        repeat: bool,
    },
    DelayedClip {
        clip: Arc<[f32]>,
        silence_samples_left: usize,
        position: usize,
    },
}

struct BackgroundPlayback {
    samples: Arc<[f32]>,
    position: usize,
    played_samples: usize,
    fade_samples: usize,
    gain: f32,
}

/// One overlaid one-shot effect with its own gain. Voices never repeat, and
/// each track owns at most one — a retrigger rewinds it (see
/// [`SinkOp::StartEffect`]).
struct EffectVoice {
    track: TrackId,
    samples: Arc<[f32]>,
    position: usize,
    gain: f32,
}

/// What the audio callback reads. Locked briefly; never allocated in.
#[derive(Default)]
struct Playback {
    active: Option<ActivePlayback>,
    effects: Vec<EffectVoice>,
    background: Option<BackgroundPlayback>,
    hazard_loop: Option<ActivePlayback>,
    hazard_click: Option<ActivePlayback>,
    gain: f32,
    hazard_gain: f32,
    geiger_gain: f32,
}

/// The desktop playback endpoint.
pub struct NativeAudioSink {
    tracks: [Option<PreparedTrack>; 6],
    easter_egg: Option<PreparedTrack>,
    death_music: Option<PreparedTrack>,
    zone_buzz: Option<PreparedTrack>,
    geiger_click: Option<PreparedTrack>,
    playback: Arc<Mutex<Playback>>,
    /// Held only to keep the device open; dropping it stops playback.
    stream: Option<cpal::Stream>,
    output_rate: u32,
    warned: BTreeSet<String>,
    /// The force-feedback endpoint, or the reason there is none.
    vibrator: crate::haptics::Vibrator,
    vibration: VibrationReport,
}

/// Fills one output buffer from the active track.
///
/// Mono content is written to every channel. Running past the end clears the
/// active track, which is how a one-shot effect stops itself without the
/// host having to poll for it.
///
/// Nothing here allocates or frees. The `Arc` this drops when a one-shot
/// ends is never the last one — [`NativeAudioSink::tracks`] holds a
/// permanent handle to every prepared buffer — so the audio thread cannot
/// end up running a deallocator, which is the usual way a callback like this
/// acquires an unbounded pause.
fn fill(playback: &Arc<Mutex<Playback>>, output: &mut [f32], channels: usize) {
    let Ok(mut state) = playback.lock() else {
        output.fill(0.0);
        return;
    };
    let Playback {
        active,
        effects,
        background,
        hazard_loop,
        hazard_click,
        gain,
        hazard_gain,
        geiger_gain,
    } = &mut *state;
    for frame in output.chunks_mut(channels.max(1)) {
        let (sample, finished) = active.as_mut().map(next_sample).unwrap_or((0.0, false));
        if finished {
            *active = None;
        }
        let mut effect_sample = 0.0;
        for voice in effects.iter_mut() {
            if voice.position < voice.samples.len() {
                effect_sample += voice.samples[voice.position] * voice.gain;
                voice.position += 1;
            }
        }
        let background_sample = background
            .as_mut()
            .map(BackgroundPlayback::next_sample)
            .unwrap_or(0.0);
        let (hazard_sample, hazard_finished) = hazard_loop
            .as_mut()
            .map(next_sample)
            .unwrap_or((0.0, false));
        if hazard_finished {
            *hazard_loop = None;
        }
        let (geiger_sample, geiger_finished) = hazard_click
            .as_mut()
            .map(next_sample)
            .unwrap_or((0.0, false));
        if geiger_finished {
            *hazard_click = None;
        }
        // Clamped at the sink boundary. Nothing in the recovered content
        // reaches full scale even after the resampler's overshoot, and the
        // loudness test asserts that; this makes it impossible for anything
        // to leave here distorted regardless.
        frame.fill(
            (sample * *gain
                + effect_sample
                + background_sample
                + hazard_sample * *hazard_gain
                + geiger_sample * *geiger_gain)
                .clamp(-1.0, 1.0),
        );
    }
    // Finished voices contribute silence above; pruning once per buffer keeps
    // the loop free of per-frame shifting. `retain` neither allocates nor
    // runs a last-Arc deallocator — the prepared-track table keeps a
    // permanent handle to every buffer.
    effects.retain(|voice| voice.position < voice.samples.len());
}

impl BackgroundPlayback {
    fn next_sample(&mut self) -> f32 {
        if self.position == self.samples.len() {
            return 0.0;
        }
        let sample = self.samples[self.position];
        self.position += 1;
        let fade = if self.fade_samples == 0 {
            1.0
        } else {
            (self.played_samples as f32 / self.fade_samples as f32).min(1.0)
        };
        self.played_samples = self.played_samples.saturating_add(1);
        sample * self.gain * fade
    }
}

fn next_sample(active: &mut ActivePlayback) -> (f32, bool) {
    match active {
        ActivePlayback::Track {
            samples,
            position,
            repeat,
        } => {
            if samples.is_empty() {
                return (0.0, true);
            }
            let sample = samples[*position];
            *position += 1;
            let finished = *position == samples.len() && !*repeat;
            if *position == samples.len() && *repeat {
                *position = 0;
            }
            (sample, finished)
        }
        ActivePlayback::DelayedClip {
            clip,
            silence_samples_left,
            position,
        } => {
            if *silence_samples_left > 0 {
                *silence_samples_left -= 1;
                return (0.0, false);
            }
            if clip.is_empty() {
                return (0.0, true);
            }
            let sample = clip[*position];
            *position += 1;
            (sample, *position == clip.len())
        }
    }
}

impl NativeAudioSink {
    /// Prepares the six recovered tracks from an imported archive.
    ///
    /// Preparation failures are per-track warnings, not errors: the game
    /// keeps running with the remaining tracks (or none). A missing audio
    /// device is likewise a warning, so headless runs still exercise this
    /// path.
    pub fn new(content: &ContentDatabase) -> Result<Self, String> {
        let playback = Arc::new(Mutex::new(Playback::default()));
        let (stream, output_rate) = match open_output(&playback) {
            Ok((stream, rate)) => (Some(stream), rate),
            Err(error) => {
                eprintln!("warning: no audio output ({error}); tracks are counted but silent");
                (None, SILENT_RATE)
            }
        };
        Self::build(content, playback, stream, output_rate)
    }

    /// Prepares the same tracks for a stated *audio* output rate without
    /// opening a sound card.
    ///
    /// Tests use this so that pinned levels describe the decoders and the
    /// mixer rather than whatever sample rate the machine's sound card
    /// happens to default to: resampling 44.1 kHz music to 48 kHz shifts
    /// both peak and RMS by a few percent, which would make every pin
    /// machine-dependent. Everything downstream — preparation, resampling,
    /// [`Self::render`] — is the production path, and the haptics endpoint
    /// is opened exactly as it is for a real run, since the two are
    /// independent.
    pub fn without_device(content: &ContentDatabase, output_rate: u32) -> Result<Self, String> {
        let playback = Arc::new(Mutex::new(Playback::default()));
        Self::build(content, playback, None, output_rate.max(1))
    }

    /// The one place a sink is constructed, so both entry points get the
    /// same haptics endpoint and the same preparation.
    fn build(
        content: &ContentDatabase,
        playback: Arc<Mutex<Playback>>,
        stream: Option<cpal::Stream>,
        output_rate: u32,
    ) -> Result<Self, String> {
        let vibrator = crate::haptics::Vibrator::open();
        let vibration = VibrationReport {
            endpoint: vibrator.endpoint().to_owned(),
            refusal: vibrator.refusal().map(ToOwned::to_owned),
            ..VibrationReport::default()
        };
        eprintln!("{}", vibration.summary());
        let mut sink = Self {
            tracks: Default::default(),
            easter_egg: None,
            death_music: None,
            zone_buzz: None,
            geiger_click: None,
            playback,
            stream,
            output_rate,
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
        match stalker_audio::easter_egg::clip_samples() {
            Ok((samples, source_rate)) => {
                let samples =
                    stalker_audio::resample::to_rate(&samples, source_rate, output_rate).into();
                sink.easter_egg = Some(PreparedTrack {
                    samples,
                    duration_millis: 33_000,
                });
            }
            Err(error) => eprintln!("warning: menu easter-egg clip is silent: {error}"),
        }
        for (slot, decoded, label) in [
            (
                &mut sink.zone_buzz,
                stalker_audio::hazard::zone_buzz_samples(),
                "zone buzz",
            ),
            (
                &mut sink.geiger_click,
                stalker_audio::hazard::geiger_click_samples(),
                "Geiger click",
            ),
        ] {
            match decoded {
                Ok((samples, source_rate)) => {
                    let duration_millis =
                        (samples.len() as u64 * 1_000 / u64::from(source_rate)) as u32;
                    let samples =
                        stalker_audio::resample::to_rate(&samples, source_rate, output_rate).into();
                    *slot = Some(PreparedTrack {
                        samples,
                        duration_millis,
                    });
                }
                Err(error) => eprintln!("warning: {label} is silent: {error}"),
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
        let (samples, source_rate, duration_millis) = if track.is_midi() {
            let song = stalker_audio::midi::parse(bytes).map_err(|error| error.to_string())?;
            let rendered = stalker_audio::synth::render(&song);
            let duration = (song.duration_us / 1_000) as u32;
            (rendered, stalker_audio::synth::SAMPLE_RATE, duration)
        } else {
            let parsed = stalker_audio::amr::parse(bytes).map_err(|error| error.to_string())?;
            let duration = parsed.duration_millis();
            let decoded = parsed.decode_f32().map_err(|error| error.to_string())?;
            (decoded, stalker_audio::amr::SAMPLE_RATE, duration)
        };
        let resampled = stalker_audio::resample::to_rate(&samples, source_rate, self.output_rate);
        Ok(PreparedTrack {
            samples: resampled.into(),
            duration_millis,
        })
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

    /// The rate tracks were prepared at: the device's, or [`SILENT_RATE`].
    pub fn output_rate(&self) -> u32 {
        self.output_rate
    }

    /// Whether a real output device is open.
    pub fn is_audible(&self) -> bool {
        self.stream.is_some()
    }

    /// Renders `frames` of interleaved output through the audio callback's
    /// own mixer.
    ///
    /// This is not a test double: it calls the same [`fill`] the device
    /// callback calls, against the same shared state, so a headless test
    /// hears exactly what a sound card would. Without it nothing could
    /// distinguish "the sink played the shot" from "the sink counted the
    /// shot and stayed silent", which is the defect this host used to have.
    pub fn render(&self, frames: usize, channels: usize) -> Vec<f32> {
        let channels = channels.max(1);
        let mut output = vec![0.0f32; frames * channels];
        fill(&self.playback, &mut output, channels);
        output
    }

    fn warn_once(&mut self, key: String) {
        if self.warned.insert(key.clone()) {
            eprintln!("warning: {key}");
        }
    }

    fn stop_active(&mut self) {
        if let Ok(mut state) = self.playback.lock() {
            state.active = None;
            // "Whatever is sounding": an explicit stop silences the overlay
            // voices together with the channel.
            state.effects.clear();
        }
    }

    fn start_effect(&mut self, track: TrackId, gain: f32) {
        let Some(prepared) = &self.tracks[track.index()] else {
            self.warn_once(format!(
                "audio track {} was not prepared; playing silently",
                track.engine_asset()
            ));
            return;
        };
        let samples = Arc::clone(&prepared.samples);
        let gain = gain.clamp(0.0, 1.0);
        if let Ok(mut state) = self.playback.lock() {
            // One voice per track: a retrigger rewinds rather than stacks,
            // so the walk cycle restarts the recovered way instead of
            // layering phasing copies of itself.
            state.effects.retain(|voice| voice.track != track);
            state.effects.push(EffectVoice {
                track,
                samples,
                position: 0,
                gain,
            });
        }
    }

    fn start(&mut self, track: TrackId, gain: f32, repeat: bool) {
        let Some(prepared) = &self.tracks[track.index()] else {
            self.stop_active();
            self.warn_once(format!(
                "audio track {} was not prepared; playing silently",
                track.engine_asset()
            ));
            return;
        };
        let samples = Arc::clone(&prepared.samples);
        let gain = gain.clamp(0.0, 1.0);
        if let Ok(mut state) = self.playback.lock() {
            // Replacing the buffer *is* the recovered stop-before-start: the
            // previous track cannot keep sounding once this returns.
            state.active = Some(ActivePlayback::Track {
                samples,
                position: 0,
                repeat,
            });
            state.gain = gain;
        }
    }

    fn start_menu_easter_egg(&mut self, gain: f32, delay_seconds: u32) {
        let Some(clip) = self
            .easter_egg
            .as_ref()
            .map(|track| Arc::clone(&track.samples))
        else {
            self.stop_active();
            self.warn_once("menu easter-egg clip was not prepared; playing silently".to_owned());
            return;
        };
        if let Ok(mut state) = self.playback.lock() {
            state.active = Some(ActivePlayback::DelayedClip {
                clip,
                silence_samples_left: self.output_rate as usize * delay_seconds as usize,
                position: 0,
            });
            state.gain = gain.clamp(0.0, 1.0);
        }
    }

    fn start_death_music(&mut self, gain: f32, fade_in_seconds: u32) {
        if self.death_music.is_none() {
            match stalker_audio::death_music::samples() {
                Ok((samples, source_rate)) => {
                    let duration_millis =
                        (samples.len() as u64 * 1_000 / u64::from(source_rate)) as u32;
                    let samples =
                        stalker_audio::resample::to_rate(&samples, source_rate, self.output_rate)
                            .into();
                    self.death_music = Some(PreparedTrack {
                        samples,
                        duration_millis,
                    });
                }
                Err(error) => {
                    self.warn_once(format!("first-death music is silent: {error}"));
                    return;
                }
            }
        }
        let Some(samples) = self
            .death_music
            .as_ref()
            .map(|track| Arc::clone(&track.samples))
        else {
            self.warn_once("first-death music was not prepared; playing silently".to_owned());
            return;
        };
        if let Ok(mut state) = self.playback.lock() {
            state.background = Some(BackgroundPlayback {
                samples,
                position: 0,
                played_samples: 0,
                fade_samples: self.output_rate as usize * fade_in_seconds as usize,
                gain: gain.clamp(0.0, 1.0),
            });
        }
    }

    fn stop_death_music(&mut self) {
        if let Ok(mut state) = self.playback.lock() {
            state.background = None;
        }
    }

    fn start_zone_buzz(&mut self, gain: f32) {
        let Some(samples) = self
            .zone_buzz
            .as_ref()
            .map(|track| Arc::clone(&track.samples))
        else {
            self.warn_once("zone buzz was not prepared; playing silently".to_owned());
            return;
        };
        if let Ok(mut state) = self.playback.lock() {
            state.hazard_loop = Some(ActivePlayback::Track {
                samples,
                position: 0,
                repeat: true,
            });
            state.hazard_gain = gain.clamp(0.0, 1.0);
        }
    }

    fn start_geiger_click(&mut self, gain: f32) {
        let Some(samples) = self
            .geiger_click
            .as_ref()
            .map(|track| Arc::clone(&track.samples))
        else {
            self.warn_once("Geiger click was not prepared; playing silently".to_owned());
            return;
        };
        if let Ok(mut state) = self.playback.lock() {
            state.hazard_click = Some(ActivePlayback::Track {
                samples,
                position: 0,
                repeat: false,
            });
            state.geiger_gain = gain.clamp(0.0, 1.0);
        }
    }

    fn stop_hazard_audio(&mut self) {
        if let Ok(mut state) = self.playback.lock() {
            state.hazard_loop = None;
            state.hazard_click = None;
        }
    }
}

/// Opens the default output device and starts its stream.
fn open_output(playback: &Arc<Mutex<Playback>>) -> Result<(cpal::Stream, u32), String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "no default output device".to_string())?;
    let config = device
        .default_output_config()
        .map_err(|error| error.to_string())?;
    let rate = config.sample_rate();
    let channels = config.channels() as usize;
    let format = config.sample_format();
    let stream_config: cpal::StreamConfig = config.into();

    let error_callback = |error| eprintln!("warning: audio stream error: {error}");
    let shared = Arc::clone(playback);
    let stream = match format {
        cpal::SampleFormat::F32 => device.build_output_stream(
            stream_config,
            move |output: &mut [f32], _| fill(&shared, output, channels),
            error_callback,
            None,
        ),
        cpal::SampleFormat::I16 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                stream_config,
                move |output: &mut [i16], _| {
                    scratch.resize(output.len(), 0.0);
                    fill(&shared, &mut scratch, channels);
                    for (slot, &value) in output.iter_mut().zip(scratch.iter()) {
                        *slot = (value.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16;
                    }
                },
                error_callback,
                None,
            )
        }
        cpal::SampleFormat::U16 => {
            let mut scratch = Vec::new();
            device.build_output_stream(
                stream_config,
                move |output: &mut [u16], _| {
                    scratch.resize(output.len(), 0.0);
                    fill(&shared, &mut scratch, channels);
                    for (slot, &value) in output.iter_mut().zip(scratch.iter()) {
                        let scaled = (value.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i32;
                        *slot = (scaled + 32768) as u16;
                    }
                },
                error_callback,
                None,
            )
        }
        other => return Err(format!("unsupported sample format {other}")),
    }
    .map_err(|error| error.to_string())?;
    stream.play().map_err(|error| error.to_string())?;
    Ok((stream, rate))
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
            SinkOp::StartMenuEasterEgg {
                gain,
                delay_seconds,
            } => self.start_menu_easter_egg(*gain, *delay_seconds),
            SinkOp::StartDeathMusic {
                gain,
                fade_in_seconds,
            } => self.start_death_music(*gain, *fade_in_seconds),
            SinkOp::StopDeathMusic => self.stop_death_music(),
            SinkOp::StartZoneBuzz { gain } => self.start_zone_buzz(*gain),
            SinkOp::StopHazardAudio => self.stop_hazard_audio(),
            SinkOp::StartGeigerClick { gain } => self.start_geiger_click(*gain),
            SinkOp::StartEffect { track, gain } => self.start_effect(*track, *gain),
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
        self.stop_death_music();
        self.stop_hazard_audio();
        // Dropping the stream closes the device; do it before the buffers
        // it reads from go away.
        self.stream = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn direct_easter_egg_waits_before_playing_once() {
        let playback = Arc::new(Mutex::new(Playback {
            active: Some(ActivePlayback::DelayedClip {
                clip: Arc::from([0.3, 0.4]),
                silence_samples_left: 3,
                position: 0,
            }),
            background: None,
            gain: 1.0,
            ..Playback::default()
        }));
        let mut output = [9.0; 6];
        fill(&playback, &mut output, 1);
        assert_eq!(output, [0.0, 0.0, 0.0, 0.3, 0.4, 0.0]);
        assert!(playback.lock().unwrap().active.is_none());
    }

    #[test]
    fn camp_background_fades_once_then_ends() {
        let playback = Arc::new(Mutex::new(Playback {
            active: None,
            background: Some(BackgroundPlayback {
                samples: Arc::from([1.0, 1.0]),
                position: 0,
                played_samples: 0,
                fade_samples: 2,
                gain: 0.5,
            }),
            gain: 1.0,
            ..Playback::default()
        }));
        let mut output = [9.0; 5];
        fill(&playback, &mut output, 1);
        assert_eq!(output, [0.0, 0.25, 0.0, 0.0, 0.0]);
    }

    #[test]
    fn hazard_layers_mix_without_replacing_the_recovered_channel() {
        let playback = Arc::new(Mutex::new(Playback {
            active: Some(ActivePlayback::Track {
                samples: Arc::from([0.2, 0.2]),
                position: 0,
                repeat: false,
            }),
            hazard_loop: Some(ActivePlayback::Track {
                samples: Arc::from([0.1]),
                position: 0,
                repeat: true,
            }),
            hazard_click: Some(ActivePlayback::Track {
                samples: Arc::from([0.3]),
                position: 0,
                repeat: false,
            }),
            gain: 1.0,
            hazard_gain: 0.5,
            geiger_gain: 0.5,
            ..Playback::default()
        }));
        let mut output = [0.0; 3];
        fill(&playback, &mut output, 1);
        assert_eq!(output, [0.4, 0.25, 0.05]);
    }
}
