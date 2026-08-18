//! WebAudio endpoint for the shared audio director.
//!
//! Policy lives in `stalker_audio::director`; this module executes
//! [`SinkOp`]s against one `AudioContext` and reports honestly what it can
//! and cannot sound:
//!
//! - **Menu music** (`0.mid`) plays for real: the shared placeholder
//!   synthesizer renders the parsed SMF once at import (exact notes and
//!   timing, documented approximate timbre) into an `AudioBuffer`.
//! - **The five AMR effects** decode for real, through the shared 3GPP
//!   decoder in `stalker_audio::amr`. No browser API decodes AMR-NB, so
//!   this is the port's own decoder — the same integer code the desktop
//!   host runs, producing the same samples — handed to WebAudio as an 8 kHz
//!   `AudioBuffer` for the browser to resample on playback.
//! - **Autoplay**: the context starts suspended until a user gesture. The
//!   page routes its first gesture to [`WebAudioSink::resume_from_gesture`];
//!   a menu-music start that arrives while suspended is retained and
//!   scheduled on that gesture, while one-shot effects would be stale and
//!   are dropped (still counted by the director).
//! - **Vibration** goes through `navigator.vibrate` when the browser has it
//!   at all. Desktop Firefox and Safari do not implement the Vibration API,
//!   so the method is undefined rather than ineffective and calling it
//!   throws; see [`vibrate_through_navigator`] for why an unguarded call is
//!   fatal to the whole page. The stats keep the outcome visible as
//!   attempted-versus-delivered.

use std::collections::BTreeSet;

use serde::Serialize;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{AudioBuffer, AudioBufferSourceNode, AudioContext, AudioContextState};

use stalker_audio::director::{AudioDirector, AudioSink, SinkOp};
use stalker_audio::tracks::TrackId;
use stalker_content::ContentDatabase;

/// `navigator.vibrate(milliseconds)`, called only if the browser has it and
/// never allowed to throw.
///
/// The Vibration API is *absent* on desktop Firefox and Safari, not merely
/// ineffective: `navigator.vibrate` is undefined there. The generated
/// `web_sys` shim for `vibrate_with_duration` is an unguarded
/// `navigator.vibrate(ms)`, so on those browsers it raises a `TypeError` —
/// and a JavaScript exception thrown inside a wasm import traps the module
/// where it stands. That trap unwinds no Rust destructor, so any `RefCell`
/// guard the frame was holding stays taken for the rest of the page's life
/// and the animation-frame loop is never rescheduled: the canvas keeps its
/// last frame and every later entry point panics. The recovered game asks
/// for a pulse on the first hit the player takes, and `l0s1` holds the
/// campaign's first enemies, which is why the whole game died seconds after
/// the walk from `l0s0` finished loading.
///
/// Reflection keeps the call honest without depending on the shim: a missing
/// method is a refusal, a throwing one is a refusal, and only a real `true`
/// counts as delivered.
fn vibrate_through_navigator(millis: u32) -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let navigator = window.navigator();
    let Ok(property) = js_sys::Reflect::get(&navigator, &JsValue::from_str("vibrate")) else {
        return false;
    };
    let Ok(vibrate) = property.dyn_into::<js_sys::Function>() else {
        return false;
    };
    match vibrate.call1(&navigator, &JsValue::from_f64(f64::from(millis))) {
        Ok(answer) => answer.as_bool().unwrap_or(false),
        Err(_) => false,
    }
}

enum TrackSource {
    /// Rendered PCM waiting for (or already uploaded to) an `AudioBuffer`.
    Pcm {
        samples: Vec<f32>,
        sample_rate: u32,
        buffer: Option<AudioBuffer>,
    },
    /// The asset is absent or failed its parser.
    Failed { reason: String },
}

/// The browser playback endpoint.
pub struct WebAudioSink {
    context: Option<AudioContext>,
    tracks: [TrackSource; 6],
    active: Option<AudioBufferSourceNode>,
    /// A music start retained while the context is suspended.
    pending_music: Option<(TrackId, f32, bool)>,
    logged: BTreeSet<String>,
    vibrations_attempted: u32,
    vibrations_delivered: u32,
    vibration_millis: u64,
}

/// The sink half of the stats surface (the director half carries the
/// counters).
#[derive(Debug, Serialize)]
pub struct SinkStats {
    /// `running` / `suspended` / `closed`, or `unavailable` when the
    /// context could not be created.
    pub context: String,
    /// Per engine asset name: `ready: <samples> at <rate> Hz`, or
    /// `failed: ...`.
    ///
    /// The sample count is reported rather than a bare `ready` so a browser
    /// test can check that the shared decoders actually ran in the browser
    /// and produced the expected amount of PCM. `ready` alone would still be
    /// printed by a sink that prepared an empty buffer.
    pub tracks: std::collections::BTreeMap<String, String>,
    /// Engine asset names whose decoded PCM has been uploaded into a
    /// WebAudio buffer.
    ///
    /// This is the browser's equivalent of hearing the sink. The track table
    /// above proves the shared decoders ran and produced the expected number
    /// of samples; this proves those samples reached the audio graph, which
    /// is the step between "decoded" and "audible" that nothing else here
    /// can observe from outside the page.
    pub buffered: Vec<String>,
    pub vibrations_attempted: u32,
    pub vibrations_delivered: u32,
    /// Whether a menu-music start is parked awaiting the first gesture.
    pub pending_music: bool,
}

fn log_warn(message: &str) {
    web_sys::console::warn_1(&JsValue::from_str(message));
}

impl WebAudioSink {
    /// Prepares the six recovered tracks from the imported archive. Track
    /// failures degrade per-track; a missing WebAudio API degrades to
    /// counting-only.
    pub fn new(content: &ContentDatabase) -> Self {
        let context = match AudioContext::new() {
            Ok(context) => Some(context),
            Err(error) => {
                log_warn(&format!(
                    "audio: AudioContext is unavailable, playback is counted but silent: {error:?}"
                ));
                None
            }
        };
        let tracks = TrackId::ALL.map(|track| Self::prepare(content, track));
        Self {
            context,
            tracks,
            active: None,
            pending_music: None,
            logged: BTreeSet::new(),
            vibrations_attempted: 0,
            vibrations_delivered: 0,
            vibration_millis: 0,
        }
    }

    fn prepare(content: &ContentDatabase, track: TrackId) -> TrackSource {
        let name = track.archive_asset();
        let Some(record) = content.asset(name) else {
            return TrackSource::Failed {
                reason: format!("archive asset {name} is absent"),
            };
        };
        let bytes = record.bytes();
        if track.is_midi() {
            match stalker_audio::midi::parse(bytes) {
                Ok(song) => TrackSource::Pcm {
                    samples: stalker_audio::synth::render(&song),
                    sample_rate: stalker_audio::synth::SAMPLE_RATE,
                    buffer: None,
                },
                Err(error) => TrackSource::Failed {
                    reason: error.to_string(),
                },
            }
        } else {
            // AMR-NB decodes at 8 kHz; WebAudio accepts that rate directly
            // and resamples on playback, so the host does no conversion of
            // its own.
            match stalker_audio::amr::parse(bytes).and_then(|parsed| parsed.decode_f32()) {
                Ok(samples) => TrackSource::Pcm {
                    samples,
                    sample_rate: stalker_audio::amr::SAMPLE_RATE,
                    buffer: None,
                },
                Err(error) => TrackSource::Failed {
                    reason: error.to_string(),
                },
            }
        }
    }

    fn warn_once(&mut self, key: String) {
        if self.logged.insert(key.clone()) {
            log_warn(&key);
        }
    }

    fn suspended(&self) -> bool {
        self.context
            .as_ref()
            .is_some_and(|context| context.state() == AudioContextState::Suspended)
    }

    /// Routes a user gesture: resumes the context and schedules any parked
    /// menu-music start (sources scheduled during the resume transition
    /// begin as soon as the context runs).
    pub fn resume_from_gesture(&mut self) {
        if let Some(context) = &self.context {
            if context.state() == AudioContextState::Suspended {
                let _ = context.resume();
            }
        }
        if let Some((track, gain, repeat)) = self.pending_music.take() {
            self.start(track, gain, repeat);
        }
    }

    fn stop_active(&mut self) {
        self.pending_music = None;
        if let Some(source) = self.active.take() {
            // The subclass duplicates of `stop` are deprecated in web-sys;
            // the base `AudioScheduledSourceNode::stop` is the live binding.
            let scheduled: &web_sys::AudioScheduledSourceNode = source.as_ref();
            let _ = scheduled.stop();
        }
    }

    fn start(&mut self, track: TrackId, gain: f32, repeat: bool) {
        let Some(context) = self.context.clone() else {
            self.warn_once("audio: no AudioContext; starts are counted but silent".into());
            return;
        };
        match &self.tracks[track.index()] {
            TrackSource::Failed { reason } => {
                let reason = reason.clone();
                self.warn_once(format!(
                    "audio: {} failed to prepare: {reason}",
                    track.engine_asset()
                ));
                return;
            }
            TrackSource::Pcm { .. } => {}
        }
        if self.suspended() {
            // Autoplay policy: effects would be stale after the gesture;
            // only the music is worth parking.
            if track.is_midi() {
                self.pending_music = Some((track, gain, repeat));
                self.warn_once(
                    "audio: context is suspended until the first input; menu music is parked"
                        .into(),
                );
            }
            return;
        }
        let TrackSource::Pcm {
            samples,
            sample_rate,
            buffer,
        } = &mut self.tracks[track.index()]
        else {
            unreachable!("non-PCM sources returned above");
        };
        if buffer.is_none() {
            let created = context
                .create_buffer(1, samples.len() as u32, *sample_rate as f32)
                .ok()
                .and_then(|created| {
                    created.copy_to_channel(samples, 0).ok()?;
                    Some(created)
                });
            match created {
                Some(created) => *buffer = Some(created),
                None => {
                    self.warn_once(format!(
                        "audio: {} AudioBuffer creation failed",
                        track.engine_asset()
                    ));
                    return;
                }
            }
        }
        let buffer = buffer.clone().expect("filled above");
        let started = (|| -> Result<AudioBufferSourceNode, JsValue> {
            let source = context.create_buffer_source()?;
            source.set_buffer(Some(&buffer));
            // A repeating track runs until something stops it, which is
            // what keeps the modernized menu music sounding.
            source.set_loop(repeat);
            let gain_node = context.create_gain()?;
            gain_node.gain().set_value(gain.clamp(0.0, 1.0));
            source.connect_with_audio_node(&gain_node)?;
            gain_node.connect_with_audio_node(&context.destination())?;
            source.start()?;
            Ok(source)
        })();
        match started {
            Ok(source) => self.active = Some(source),
            Err(error) => self.warn_once(format!(
                "audio: starting {} failed: {error:?}",
                track.engine_asset()
            )),
        }
    }

    fn vibrate(&mut self, millis: u32) {
        self.vibrations_attempted += 1;
        self.vibration_millis += u64::from(millis);
        if vibrate_through_navigator(millis) {
            self.vibrations_delivered += 1;
        }
    }

    pub fn stats(&self) -> SinkStats {
        let context = match &self.context {
            None => "unavailable".to_owned(),
            Some(context) => match context.state() {
                AudioContextState::Suspended => "suspended".to_owned(),
                AudioContextState::Running => "running".to_owned(),
                AudioContextState::Closed => "closed".to_owned(),
                _ => "unknown".to_owned(),
            },
        };
        let tracks = TrackId::ALL
            .into_iter()
            .map(|track| {
                let state = match &self.tracks[track.index()] {
                    TrackSource::Pcm {
                        samples,
                        sample_rate,
                        ..
                    } => format!("ready: {} at {sample_rate} Hz", samples.len()),
                    TrackSource::Failed { reason } => format!("failed: {reason}"),
                };
                (track.engine_asset().to_owned(), state)
            })
            .collect();
        let buffered = TrackId::ALL
            .into_iter()
            .filter(|track| {
                matches!(
                    &self.tracks[track.index()],
                    TrackSource::Pcm {
                        buffer: Some(_),
                        ..
                    }
                )
            })
            .map(|track| track.engine_asset().to_owned())
            .collect();
        SinkStats {
            context,
            tracks,
            buffered,
            vibrations_attempted: self.vibrations_attempted,
            vibrations_delivered: self.vibrations_delivered,
            pending_music: self.pending_music.is_some(),
        }
    }
}

impl AudioSink for WebAudioSink {
    /// The same question the native endpoint answers, answered the same way:
    /// what the browser did with the requests the recovered gates passed.
    /// A browser with no Vibration API refuses every one of them and says so.
    fn vibration_report(&self) -> Option<stalker_audio::director::VibrationReport> {
        let refused = self
            .vibrations_attempted
            .saturating_sub(self.vibrations_delivered);
        Some(stalker_audio::director::VibrationReport {
            endpoint: if self.vibrations_delivered > 0 {
                "navigator.vibrate".to_owned()
            } else {
                "navigator.vibrate (unanswered)".to_owned()
            },
            requested: self.vibrations_attempted,
            delivered: self.vibrations_delivered,
            refused,
            requested_millis: self.vibration_millis,
            refusal: (refused > 0)
                .then(|| "navigator.vibrate is absent or refused the request".to_owned()),
        })
    }

    fn apply(&mut self, op: &SinkOp) {
        match op {
            SinkOp::StopActive => self.stop_active(),
            SinkOp::Start {
                track,
                gain,
                repeat,
            } => self.start(*track, *gain, *repeat),
            SinkOp::Vibrate { millis } => self.vibrate(*millis),
        }
    }
}

/// The director plus its browser sink, shared between the `ModernGame`
/// handle (input/stats) and the render loop's driver (frame draining).
pub struct PlayAudio {
    pub director: AudioDirector,
    pub sink: WebAudioSink,
}

impl PlayAudio {
    pub fn new(content: &ContentDatabase) -> Self {
        Self {
            director: AudioDirector::default(),
            sink: WebAudioSink::new(content),
        }
    }

    pub fn apply(&mut self, ops: &[SinkOp]) {
        for op in ops {
            self.sink.apply(op);
        }
    }
}
