//! WebAudio endpoint for the shared audio director.
//!
//! Policy lives in `stalker_audio::director`; this module executes
//! [`SinkOp`]s against one `AudioContext` and reports honestly what it can
//! and cannot sound:
//!
//! - **Menu music** plays from one of two recovered compositions chosen per
//!   session. `stalker-play-export` renders their source MIDI with the shared
//!   placeholder synthesizer at site-build time; WebAudio decodes the compact
//!   Opus result asynchronously, so accepting the sound prompt never runs a
//!   1.3-million-sample synthesizer on the browser UI thread.
//! - **The five AMR effects** decode for real, through the shared 3GPP
//!   decoder in `stalker_audio::amr`. No browser API decodes AMR-NB, so
//!   this is the port's own decoder — the same integer code the desktop
//!   host runs, producing the same samples — handed to WebAudio as an 8 kHz
//!   `AudioBuffer` for the browser to resample on playback.
//! - **Autoplay**: menu music is scheduled immediately and the context asks
//!   to resume at boot. If browser policy keeps it suspended, the scheduled
//!   source waits on the audio clock and the page's first gesture resumes
//!   that same source; one-shot effects are dropped while suspended because
//!   they would be stale by then.
//! - **Vibration** goes through `navigator.vibrate` when the browser has it
//!   at all. Desktop Firefox and Safari do not implement the Vibration API,
//!   so the method is undefined rather than ineffective and calling it
//!   throws; see [`vibrate_through_navigator`] for why an unguarded call is
//!   fatal to the whole page. The stats keep the outcome visible as
//!   attempted-versus-delivered.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use serde::Serialize;
use wasm_bindgen::{JsCast, JsValue};
use wasm_bindgen_futures::{spawn_local, JsFuture};
use web_sys::{AudioBuffer, AudioBufferSourceNode, AudioContext, AudioContextState};

use stalker_audio::browser::{select_menu_variant, EASTER_EGG_AUDIO_MEMBER, MENU_AUDIO_MEMBERS};
use stalker_audio::director::{AudioDirector, AudioSink, SinkOp};
use stalker_audio::easter_egg::CLIP_FADE_OUT_SECONDS;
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
    /// Original bytes retained until this track is first requested. Keeping
    /// the expensive MIDI synthesis and PCM conversion out of game
    /// construction lets the recovered menu become interactive first.
    PendingTrack { track: TrackId, bytes: Vec<u8> },
    /// The bundled hidden excerpt is likewise decoded only if its menu
    /// sequence actually starts.
    PendingEasterEgg,
    /// Rendered PCM waiting for (or already uploaded to) an `AudioBuffer`.
    Pcm {
        samples: Vec<f32>,
        sample_rate: u32,
        buffer: Option<AudioBuffer>,
    },
    /// The asset is absent or failed its parser.
    Failed { reason: String },
}

enum EncodedBufferState {
    Decoding,
    Ready(AudioBuffer),
    Failed(String),
}

struct AsyncMenuState {
    variant: String,
    menu: EncodedBufferState,
    easter_egg: EncodedBufferState,
    requested_gain: Option<f32>,
    menu_source: Option<AudioBufferSourceNode>,
    scheduled: Vec<AudioBufferSourceNode>,
    easter_egg_requests: Vec<(f32, u32)>,
}

#[derive(Clone, Copy)]
enum EncodedPart {
    Menu,
    EasterEgg,
}

struct AsyncMenuAudio {
    state: Rc<RefCell<AsyncMenuState>>,
}

/// The browser playback endpoint.
pub struct WebAudioSink {
    context: Option<AudioContext>,
    tracks: [TrackSource; 6],
    easter_egg: TrackSource,
    async_menu: Option<AsyncMenuAudio>,
    /// Lazily decoded: an undiscovered easter egg must not tax ordinary page
    /// startup with seven minutes of PCM allocation.
    death_music: Option<TrackSource>,
    /// Includes explicitly delayed hidden excerpts.
    active: Vec<AudioBufferSourceNode>,
    death_music_source: Option<AudioBufferSourceNode>,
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
    /// Which recovered menu composition this game session chose.
    pub menu_variant: Option<String>,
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
    /// Preparation state for the hidden main-menu excerpt.
    pub easter_egg: String,
    /// Preparation state for the optional first-camp loop.
    pub death_music: String,
    pub vibrations_attempted: u32,
    pub vibrations_delivered: u32,
}

fn log_warn(message: &str) {
    web_sys::console::warn_1(&JsValue::from_str(message));
}

impl WebAudioSink {
    /// Retains the six recovered sources for lazy preparation. Track failures
    /// degrade per-track; a missing WebAudio API degrades to counting-only.
    pub fn new(content: &ContentDatabase) -> Self {
        Self::from_track_bytes(|name| content.asset(name).map(|record| record.bytes().to_vec()))
    }

    /// Constructs the same sink from the priority members owned by
    /// [`crate::game::PlayBoot`]. Audio files are part of that small tree, so
    /// accepting the sound prompt can begin playback while levels continue to
    /// download rather than waiting for a complete [`ContentDatabase`].
    pub fn from_members(files: &BTreeMap<String, Vec<u8>>) -> Self {
        Self::from_track_bytes(|name| files.get(name).cloned())
    }

    fn from_track_bytes(mut load: impl FnMut(&str) -> Option<Vec<u8>>) -> Self {
        let context = match AudioContext::new() {
            Ok(context) => {
                // Do not manufacture an input requirement of our own. Some
                // browsers allow this immediately (or remember permission
                // for the site); stricter autoplay policies leave the
                // context suspended until resume_from_gesture.
                let _ = context.resume();
                Some(context)
            }
            Err(error) => {
                log_warn(&format!(
                    "audio: AudioContext is unavailable, playback is counted but silent: {error:?}"
                ));
                None
            }
        };
        let selected = select_menu_variant(js_sys::Math::random());
        let mut encoded_menu = MENU_AUDIO_MEMBERS.map(|member| load(member));
        let selected_index = usize::from(selected.member == MENU_AUDIO_MEMBERS[1]);
        let (selected_bytes, selected_variant) =
            if let Some(bytes) = encoded_menu[selected_index].take() {
                (Some(bytes), selected.label)
            } else if let Some(bytes) = encoded_menu[1 - selected_index].take() {
                (
                    Some(bytes),
                    if selected_index == 0 {
                        "Sony Ericsson/Samsung"
                    } else {
                        "Nokia N70"
                    },
                )
            } else {
                (None, selected.label)
            };
        let encoded_easter_egg = load(EASTER_EGG_AUDIO_MEMBER);
        let tracks = TrackId::ALL.map(|track| Self::defer(load(track.archive_asset()), track));
        let easter_egg = TrackSource::PendingEasterEgg;
        let async_menu = match (&context, selected_bytes) {
            (Some(context), Some(menu_bytes)) => {
                let state = Rc::new(RefCell::new(AsyncMenuState {
                    variant: selected_variant.to_owned(),
                    menu: EncodedBufferState::Decoding,
                    easter_egg: if encoded_easter_egg.is_some() {
                        EncodedBufferState::Decoding
                    } else {
                        EncodedBufferState::Failed(format!(
                            "archive asset {EASTER_EGG_AUDIO_MEMBER} is absent"
                        ))
                    },
                    requested_gain: None,
                    menu_source: None,
                    scheduled: Vec::new(),
                    easter_egg_requests: Vec::new(),
                }));
                decode_encoded_audio(
                    context.clone(),
                    menu_bytes,
                    Rc::clone(&state),
                    EncodedPart::Menu,
                );
                if let Some(bytes) = encoded_easter_egg {
                    decode_encoded_audio(
                        context.clone(),
                        bytes,
                        Rc::clone(&state),
                        EncodedPart::EasterEgg,
                    );
                }
                Some(AsyncMenuAudio { state })
            }
            _ => None,
        };
        Self {
            context,
            tracks,
            easter_egg,
            async_menu,
            death_music: None,
            active: Vec::new(),
            death_music_source: None,
            logged: BTreeSet::new(),
            vibrations_attempted: 0,
            vibrations_delivered: 0,
            vibration_millis: 0,
        }
    }

    fn defer(bytes: Option<Vec<u8>>, track: TrackId) -> TrackSource {
        let name = track.archive_asset();
        let Some(bytes) = bytes else {
            return TrackSource::Failed {
                reason: format!("archive asset {name} is absent"),
            };
        };
        TrackSource::PendingTrack { track, bytes }
    }

    fn decode_track(track: TrackId, bytes: &[u8]) -> TrackSource {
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

    /// Routes a user gesture to the audio context. Menu sources are already
    /// scheduled, so their audio-clock timing begins when the context runs.
    pub fn resume_from_gesture(&mut self) {
        if let Some(context) = &self.context {
            if context.state() == AudioContextState::Suspended {
                let _ = context.resume();
            }
        }
    }

    fn stop_active(&mut self) {
        for source in self.active.drain(..) {
            // The subclass duplicates of `stop` are deprecated in web-sys;
            // the base `AudioScheduledSourceNode::stop` is the live binding.
            let scheduled: &web_sys::AudioScheduledSourceNode = source.as_ref();
            let _ = scheduled.stop();
        }
        if let Some(menu) = &self.async_menu {
            stop_async_menu(&mut menu.state.borrow_mut());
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
            TrackSource::PendingTrack { .. }
            | TrackSource::PendingEasterEgg
            | TrackSource::Pcm { .. } => {}
        }
        if self.suspended() && !track.is_midi() {
            // Effects describe an event that is happening now. Replaying one
            // later, after an autoplay gesture, would attach it to the wrong
            // event; the looping menu source is safe to schedule below.
            return;
        }
        if track == TrackId::MenuMusic && repeat {
            if let Some(state) = self.async_menu.as_ref().map(|menu| Rc::clone(&menu.state)) {
                let result = {
                    let mut state = state.borrow_mut();
                    state.requested_gain = Some(gain);
                    schedule_async_menu(&context, &mut state)
                };
                if let Err(error) = result {
                    self.warn_once(format!("audio: preprocessed menu loop failed: {error:?}"));
                }
                return;
            }
            if let Err(error) = self.start_menu_sequence(&context, gain) {
                self.warn_once(format!("audio: menu loop failed: {error:?}"));
            }
            return;
        }
        let buffer = match ensure_buffer(&context, &mut self.tracks[track.index()]) {
            Ok(buffer) => buffer,
            Err(error) => {
                self.warn_once(format!(
                    "audio: {} AudioBuffer creation failed: {error:?}",
                    track.engine_asset()
                ));
                return;
            }
        };
        let started = start_source(&context, &buffer, gain, repeat, None, None);
        match started {
            Ok(source) => self.active.push(source),
            Err(error) => self.warn_once(format!(
                "audio: starting {} failed: {error:?}",
                track.engine_asset()
            )),
        }
    }

    fn start_menu_sequence(&mut self, context: &AudioContext, gain: f32) -> Result<(), JsValue> {
        let menu = ensure_buffer(context, &mut self.tracks[TrackId::MenuMusic.index()])?;
        self.active
            .push(start_source(context, &menu, gain, true, None, None)?);
        Ok(())
    }

    fn start_menu_easter_egg(&mut self, gain: f32, delay_seconds: u32) {
        let Some(context) = self.context.clone() else {
            self.warn_once("audio: no AudioContext; easter egg is silent".into());
            return;
        };
        if let Some(state) = self.async_menu.as_ref().map(|menu| Rc::clone(&menu.state)) {
            let warning = {
                let mut state = state.borrow_mut();
                match &state.easter_egg {
                    EncodedBufferState::Ready(buffer) => {
                        let buffer = buffer.clone();
                        let when = context.current_time() + f64::from(delay_seconds);
                        match start_faded_source(&context, &buffer, gain, when) {
                            Ok(source) => {
                                state.scheduled.push(source);
                                None
                            }
                            Err(error) => Some(format!(
                                "audio: starting preprocessed menu easter egg failed: {error:?}"
                            )),
                        }
                    }
                    EncodedBufferState::Decoding => {
                        state.easter_egg_requests.push((gain, delay_seconds));
                        None
                    }
                    EncodedBufferState::Failed(reason) => Some(format!(
                        "audio: preprocessed menu easter egg failed: {reason}"
                    )),
                }
            };
            if let Some(warning) = warning {
                self.warn_once(warning);
            }
            return;
        }
        let clip = match ensure_buffer(&context, &mut self.easter_egg) {
            Ok(buffer) => buffer,
            Err(error) => {
                self.warn_once(format!(
                    "audio: menu easter-egg AudioBuffer creation failed: {error:?}"
                ));
                return;
            }
        };
        let when = context.current_time() + f64::from(delay_seconds);
        match start_source(&context, &clip, gain, false, Some(when), None) {
            Ok(source) => self.active.push(source),
            Err(error) => {
                self.warn_once(format!("audio: starting menu easter egg failed: {error:?}"))
            }
        }
    }

    fn start_death_music(&mut self, gain: f32, fade_in_seconds: u32) {
        let Some(context) = self.context.clone() else {
            self.warn_once("audio: no AudioContext; first-death music is silent".into());
            return;
        };
        if self.death_music.is_none() {
            self.death_music = Some(match stalker_audio::death_music::samples() {
                Ok((samples, sample_rate)) => TrackSource::Pcm {
                    samples,
                    sample_rate,
                    buffer: None,
                },
                Err(reason) => TrackSource::Failed { reason },
            });
        }
        let buffer = match ensure_buffer(
            &context,
            self.death_music
                .as_mut()
                .expect("death music initialized above"),
        ) {
            Ok(buffer) => buffer,
            Err(error) => {
                self.warn_once(format!(
                    "audio: first-death music AudioBuffer creation failed: {error:?}"
                ));
                return;
            }
        };
        let result = (|| {
            let source = context.create_buffer_source()?;
            source.set_buffer(Some(&buffer));
            source.set_loop(false);
            let gain_node = context.create_gain()?;
            let now = context.current_time();
            gain_node.gain().set_value_at_time(0.0, now)?;
            gain_node.gain().linear_ramp_to_value_at_time(
                gain.clamp(0.0, 1.0),
                now + f64::from(fade_in_seconds),
            )?;
            source.connect_with_audio_node(&gain_node)?;
            gain_node.connect_with_audio_node(&context.destination())?;
            source.start()?;
            Ok::<_, JsValue>(source)
        })();
        match result {
            Ok(source) => self.death_music_source = Some(source),
            Err(error) => self.warn_once(format!(
                "audio: starting first-death music failed: {error:?}"
            )),
        }
    }

    fn stop_death_music(&mut self) {
        if let Some(source) = self.death_music_source.take() {
            let scheduled: &web_sys::AudioScheduledSourceNode = source.as_ref();
            let _ = scheduled.stop();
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
        let async_state = self.async_menu.as_ref().map(|menu| menu.state.borrow());
        let tracks = TrackId::ALL
            .into_iter()
            .map(|track| {
                let state = if track == TrackId::MenuMusic {
                    async_state.as_ref().map(|state| match &state.menu {
                        EncodedBufferState::Decoding => "pending".to_owned(),
                        EncodedBufferState::Ready(buffer) => {
                            format!("ready: {} at {} Hz", buffer.length(), buffer.sample_rate())
                        }
                        EncodedBufferState::Failed(reason) => format!("failed: {reason}"),
                    })
                } else {
                    None
                }
                .unwrap_or_else(|| match &self.tracks[track.index()] {
                    TrackSource::PendingTrack { .. } | TrackSource::PendingEasterEgg => {
                        "pending".to_owned()
                    }
                    TrackSource::Pcm {
                        samples,
                        sample_rate,
                        ..
                    } => format!("ready: {} at {sample_rate} Hz", samples.len()),
                    TrackSource::Failed { reason } => format!("failed: {reason}"),
                });
                (track.engine_asset().to_owned(), state)
            })
            .collect();
        let buffered = TrackId::ALL
            .into_iter()
            .filter(|track| {
                (*track == TrackId::MenuMusic
                    && async_state
                        .as_ref()
                        .is_some_and(|state| matches!(&state.menu, EncodedBufferState::Ready(_))))
                    || matches!(
                        &self.tracks[track.index()],
                        TrackSource::Pcm {
                            buffer: Some(_),
                            ..
                        }
                    )
            })
            .map(|track| track.engine_asset().to_owned())
            .collect();
        let easter_egg = async_state
            .as_ref()
            .map(|state| match &state.easter_egg {
                EncodedBufferState::Decoding => "pending".to_owned(),
                EncodedBufferState::Ready(buffer) => format!(
                    "ready: {} at {} Hz (buffered)",
                    buffer.length(),
                    buffer.sample_rate()
                ),
                EncodedBufferState::Failed(reason) => format!("failed: {reason}"),
            })
            .unwrap_or_else(|| match &self.easter_egg {
                TrackSource::PendingTrack { .. } | TrackSource::PendingEasterEgg => {
                    "pending".to_owned()
                }
                TrackSource::Pcm {
                    samples,
                    sample_rate,
                    buffer,
                } => format!(
                    "ready: {} at {sample_rate} Hz ({})",
                    samples.len(),
                    if buffer.is_some() {
                        "buffered"
                    } else {
                        "not buffered"
                    }
                ),
                TrackSource::Failed { reason } => format!("failed: {reason}"),
            });
        let death_music = match &self.death_music {
            None => "not decoded".to_owned(),
            Some(TrackSource::Pcm {
                samples,
                sample_rate,
                buffer,
            }) => format!(
                "ready: {} at {sample_rate} Hz ({})",
                samples.len(),
                if buffer.is_some() {
                    "buffered"
                } else {
                    "not buffered"
                }
            ),
            Some(TrackSource::Failed { reason }) => format!("failed: {reason}"),
            Some(TrackSource::PendingTrack { .. } | TrackSource::PendingEasterEgg) => {
                "pending".to_owned()
            }
        };
        SinkStats {
            context,
            menu_variant: async_state.as_ref().map(|state| state.variant.clone()),
            tracks,
            buffered,
            easter_egg,
            death_music,
            vibrations_attempted: self.vibrations_attempted,
            vibrations_delivered: self.vibrations_delivered,
        }
    }
}

fn set_encoded_failure(state: &Rc<RefCell<AsyncMenuState>>, part: EncodedPart, reason: String) {
    let mut state = state.borrow_mut();
    match part {
        EncodedPart::Menu => state.menu = EncodedBufferState::Failed(reason),
        EncodedPart::EasterEgg => state.easter_egg = EncodedBufferState::Failed(reason),
    }
}

fn decode_encoded_audio(
    context: AudioContext,
    bytes: Vec<u8>,
    state: Rc<RefCell<AsyncMenuState>>,
    part: EncodedPart,
) {
    let encoded = js_sys::Uint8Array::new_from_slice(&bytes).buffer();
    let promise = match context.decode_audio_data(&encoded) {
        Ok(promise) => promise,
        Err(error) => {
            set_encoded_failure(
                &state,
                part,
                format!("decodeAudioData refused the asset: {error:?}"),
            );
            return;
        }
    };
    spawn_local(async move {
        let decoded = JsFuture::from(promise)
            .await
            .map_err(|error| format!("decodeAudioData failed: {error:?}"))
            .and_then(|value| {
                value
                    .dyn_into::<AudioBuffer>()
                    .map_err(|_| "decodeAudioData returned no AudioBuffer".to_owned())
            });
        let mut state = state.borrow_mut();
        match decoded {
            Ok(buffer) => match part {
                EncodedPart::Menu => state.menu = EncodedBufferState::Ready(buffer),
                EncodedPart::EasterEgg => {
                    state.easter_egg = EncodedBufferState::Ready(buffer);
                    let requests = std::mem::take(&mut state.easter_egg_requests);
                    if let EncodedBufferState::Ready(buffer) = &state.easter_egg {
                        let buffer = buffer.clone();
                        for (gain, delay_seconds) in requests {
                            let when = context.current_time() + f64::from(delay_seconds);
                            match start_faded_source(&context, &buffer, gain, when) {
                                Ok(source) => state.scheduled.push(source),
                                Err(error) => log_warn(&format!(
                                    "audio: starting decoded menu easter egg failed: {error:?}"
                                )),
                            }
                        }
                    }
                }
            },
            Err(reason) => match part {
                EncodedPart::Menu => state.menu = EncodedBufferState::Failed(reason),
                EncodedPart::EasterEgg => state.easter_egg = EncodedBufferState::Failed(reason),
            },
        }
        if let Err(error) = schedule_async_menu(&context, &mut state) {
            log_warn(&format!(
                "audio: scheduling decoded menu loop failed: {error:?}"
            ));
        }
    });
}

fn schedule_async_menu(context: &AudioContext, state: &mut AsyncMenuState) -> Result<(), JsValue> {
    if state.menu_source.is_none() {
        let Some(gain) = state.requested_gain else {
            return Ok(());
        };
        let menu = match &state.menu {
            EncodedBufferState::Decoding => return Ok(()),
            EncodedBufferState::Failed(reason) => return Err(JsValue::from_str(reason)),
            EncodedBufferState::Ready(buffer) => buffer.clone(),
        };
        state.menu_source = Some(start_source(context, &menu, gain, true, None, None)?);
        state.requested_gain = None;
    }
    Ok(())
}

fn stop_async_menu(state: &mut AsyncMenuState) {
    if let Some(source) = state.menu_source.take() {
        let scheduled: &web_sys::AudioScheduledSourceNode = source.as_ref();
        let _ = scheduled.stop();
    }
    for source in state.scheduled.drain(..) {
        let scheduled: &web_sys::AudioScheduledSourceNode = source.as_ref();
        let _ = scheduled.stop();
    }
    state.requested_gain = None;
    state.easter_egg_requests.clear();
}

fn ensure_buffer(context: &AudioContext, source: &mut TrackSource) -> Result<AudioBuffer, JsValue> {
    let decoded = match source {
        TrackSource::PendingTrack { track, bytes } => {
            Some(WebAudioSink::decode_track(*track, bytes))
        }
        TrackSource::PendingEasterEgg => Some(match stalker_audio::easter_egg::clip_samples() {
            Ok((samples, sample_rate)) => TrackSource::Pcm {
                samples,
                sample_rate,
                buffer: None,
            },
            Err(reason) => TrackSource::Failed { reason },
        }),
        TrackSource::Pcm { .. } | TrackSource::Failed { .. } => None,
    };
    if let Some(decoded) = decoded {
        *source = decoded;
    }
    match source {
        TrackSource::PendingTrack { .. } | TrackSource::PendingEasterEgg => {
            unreachable!("pending audio decoded above")
        }
        TrackSource::Failed { reason } => Err(JsValue::from_str(reason)),
        TrackSource::Pcm {
            samples,
            sample_rate,
            buffer,
        } => {
            if buffer.is_none() {
                let created =
                    context.create_buffer(1, samples.len() as u32, *sample_rate as f32)?;
                created.copy_to_channel(samples, 0)?;
                *buffer = Some(created);
            }
            Ok(buffer.clone().expect("AudioBuffer filled above"))
        }
    }
}

fn start_source(
    context: &AudioContext,
    buffer: &AudioBuffer,
    gain: f32,
    repeat: bool,
    when: Option<f64>,
    stop_at: Option<f64>,
) -> Result<AudioBufferSourceNode, JsValue> {
    let source = context.create_buffer_source()?;
    source.set_buffer(Some(buffer));
    source.set_loop(repeat);
    let gain_node = context.create_gain()?;
    gain_node.gain().set_value(gain.clamp(0.0, 1.0));
    source.connect_with_audio_node(&gain_node)?;
    gain_node.connect_with_audio_node(&context.destination())?;
    match when {
        Some(when) => source.start_with_when(when)?,
        None => source.start()?,
    }
    if let Some(stop_at) = stop_at {
        let scheduled: &web_sys::AudioScheduledSourceNode = source.as_ref();
        scheduled.stop_with_when(stop_at)?;
    }
    Ok(source)
}

fn start_faded_source(
    context: &AudioContext,
    buffer: &AudioBuffer,
    gain: f32,
    when: f64,
) -> Result<AudioBufferSourceNode, JsValue> {
    let source = context.create_buffer_source()?;
    source.set_buffer(Some(buffer));
    source.set_loop(false);
    let gain_node = context.create_gain()?;
    let level = gain.clamp(0.0, 1.0);
    let end = when + buffer.duration();
    let fade_start = (end - f64::from(CLIP_FADE_OUT_SECONDS)).max(when);
    gain_node.gain().set_value_at_time(level, when)?;
    gain_node.gain().set_value_at_time(level, fade_start)?;
    gain_node.gain().linear_ramp_to_value_at_time(0.0, end)?;
    source.connect_with_audio_node(&gain_node)?;
    gain_node.connect_with_audio_node(&context.destination())?;
    source.start_with_when(when)?;
    Ok(source)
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
            SinkOp::StartMenuEasterEgg {
                gain,
                delay_seconds,
            } => self.start_menu_easter_egg(*gain, *delay_seconds),
            SinkOp::StartDeathMusic {
                gain,
                fade_in_seconds,
            } => self.start_death_music(*gain, *fade_in_seconds),
            SinkOp::StopDeathMusic => self.stop_death_music(),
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

    pub fn from_members(files: &BTreeMap<String, Vec<u8>>) -> Self {
        Self {
            director: AudioDirector::default(),
            sink: WebAudioSink::from_members(files),
        }
    }

    pub fn apply(&mut self, ops: &[SinkOp]) {
        for op in ops {
            self.sink.apply(op);
        }
    }
}
