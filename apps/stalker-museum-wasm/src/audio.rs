//! WebAudio endpoint for the shared audio director.
//!
//! Policy lives in `stalker_audio::director`; this module executes
//! [`SinkOp`]s against one `AudioContext` and reports honestly what it can
//! and cannot sound:
//!
//! - **Every sound** reaches the browser as an Ogg Opus derivative produced
//!   by `stalker-play-export`. MIDI synthesis, AMR decoding, and authored WAV
//!   parsing happen once at site-build time; WebAudio asynchronously decodes
//!   every resulting member through this one runtime path.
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

use stalker_audio::browser::{
    effect_audio_member, select_menu_variant, DEATH_MUSIC_AUDIO_MEMBER, EASTER_EGG_AUDIO_MEMBER,
    GEIGER_CLICK_AUDIO_MEMBER, MENU_AUDIO_MEMBERS, ZONE_BUZZ_AUDIO_MEMBER,
};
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

enum EncodedBufferState {
    Decoding,
    Ready(AudioBuffer),
    Failed(String),
}

struct EncodedAudioState {
    variant: String,
    tracks: [EncodedBufferState; 6],
    easter_egg: EncodedBufferState,
    death_music: EncodedBufferState,
    zone_buzz: EncodedBufferState,
    geiger_click: EncodedBufferState,
    menu_request: Option<(f32, bool)>,
    death_music_request: Option<(f32, u32)>,
    zone_buzz_request: Option<f32>,
    geiger_click_request: Option<f32>,
    current_track: Option<TrackId>,
    current_source: Option<AudioBufferSourceNode>,
    death_music_source: Option<AudioBufferSourceNode>,
    zone_buzz_source: Option<AudioBufferSourceNode>,
    geiger_click_source: Option<AudioBufferSourceNode>,
    scheduled: Vec<AudioBufferSourceNode>,
    /// Live overlay effect voices, one per track (a retrigger stops and
    /// replaces the same track's source — see [`SinkOp::StartEffect`]).
    /// Ended sources linger until replaced or drained by a stop; stopping an
    /// ended source is a no-op, so no ended-callback bookkeeping is needed.
    effect_sources: Vec<(TrackId, AudioBufferSourceNode)>,
    easter_egg_requests: Vec<(f32, u32)>,
}

#[derive(Clone, Copy)]
enum EncodedPart {
    Track(TrackId),
    EasterEgg,
    DeathMusic,
    ZoneBuzz,
    GeigerClick,
}

struct EncodedAudio {
    state: Rc<RefCell<EncodedAudioState>>,
}

/// The browser playback endpoint.
pub struct WebAudioSink {
    context: Option<AudioContext>,
    encoded: Option<EncodedAudio>,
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
    /// Whether the decoded menu loop has a live WebAudio source node.
    /// A decoded/buffered track alone can still be silent when its start
    /// request was lost before reaching the sink.
    pub menu_source_active: bool,
    /// Per engine asset name: `ready: <samples> at <rate> Hz`, or
    /// `failed: ...`.
    ///
    /// The sample count is reported rather than a bare `ready` so a browser
    /// test can check that WebAudio decoded a non-empty derivative.
    pub tracks: std::collections::BTreeMap<String, String>,
    /// Engine asset names whose decoded PCM has been uploaded into a
    /// WebAudio buffer.
    ///
    /// The track table above proves that the common Ogg decoder produced
    /// samples; this identifies every buffer available to the audio graph.
    pub buffered: Vec<String>,
    /// Preparation state for the hidden main-menu excerpt.
    pub easter_egg: String,
    /// Preparation state for the optional first-camp loop.
    pub death_music: String,
    /// Preparation and source state for the SoC environmental layer.
    pub zone_buzz: String,
    pub geiger_click: String,
    pub hazard_source_active: bool,
    pub vibrations_attempted: u32,
    pub vibrations_delivered: u32,
}

fn log_warn(message: &str) {
    web_sys::console::warn_1(&JsValue::from_str(message));
}

impl WebAudioSink {
    /// Starts asynchronous WebAudio decoding for the browser-ready set. Track
    /// failures degrade per member; no original MIDI/AMR decoder exists here.
    pub fn new(content: &ContentDatabase) -> Self {
        Self::from_encoded_bytes(|name| content.asset(name).map(|record| record.bytes().to_vec()))
    }

    /// Constructs the same sink from the priority members owned by
    /// [`crate::game::PlayBoot`]. Audio files are part of that small tree, so
    /// accepting the sound prompt can begin playback while levels continue to
    /// download rather than waiting for a complete [`ContentDatabase`].
    pub fn from_members(files: &BTreeMap<String, Vec<u8>>) -> Self {
        Self::from_encoded_bytes(|name| files.get(name).cloned())
    }

    /// Adds the one non-boot audio member after the complete play tree arrives.
    /// The seven-minute ending track stays out of the menu's critical fetch,
    /// but enters the exact same Ogg/WebAudio pipeline before gameplay begins.
    pub fn add_background_content(&mut self, content: &ContentDatabase) {
        let (Some(context), Some(encoded), Some(record)) = (
            self.context.clone(),
            self.encoded.as_ref(),
            content.asset(DEATH_MUSIC_AUDIO_MEMBER),
        ) else {
            return;
        };
        let state = Rc::clone(&encoded.state);
        {
            let mut state_ref = state.borrow_mut();
            if !matches!(state_ref.death_music, EncodedBufferState::Failed(_)) {
                return;
            }
            state_ref.death_music = EncodedBufferState::Decoding;
        }
        decode_encoded_audio(
            context,
            record.bytes().to_vec(),
            state,
            EncodedPart::DeathMusic,
        );
    }

    fn from_encoded_bytes(mut load: impl FnMut(&str) -> Option<Vec<u8>>) -> Self {
        let context = match AudioContext::new() {
            // Deliberately *not* resumed here. Every browser's autoplay
            // policy blocks a resume that no gesture asked for, and the ones
            // that block it log a console warning on every load. The game
            // cannot start without a keypress or a click anyway, and
            // `resume_from_gesture` runs on the first of those, so resuming
            // here bought nothing and complained about it.
            Ok(context) => Some(context),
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
        let mut inputs: [Option<Vec<u8>>; 6] = std::array::from_fn(|_| None);
        inputs[TrackId::MenuMusic.index()] = selected_bytes;
        for track in TrackId::ALL.into_iter().skip(1) {
            inputs[track.index()] = effect_audio_member(track).and_then(&mut load);
        }
        let easter_egg = load(EASTER_EGG_AUDIO_MEMBER);
        let death_music = load(DEATH_MUSIC_AUDIO_MEMBER);
        let zone_buzz = load(ZONE_BUZZ_AUDIO_MEMBER);
        let geiger_click = load(GEIGER_CLICK_AUDIO_MEMBER);
        let encoded = context.as_ref().map(|context| {
            let state = Rc::new(RefCell::new(EncodedAudioState {
                variant: selected_variant.to_owned(),
                tracks: std::array::from_fn(|index| {
                    encoded_state(
                        &inputs[index],
                        track_member(TrackId::ALL[index], selected.member),
                    )
                }),
                easter_egg: encoded_state(&easter_egg, EASTER_EGG_AUDIO_MEMBER),
                death_music: encoded_state(&death_music, DEATH_MUSIC_AUDIO_MEMBER),
                zone_buzz: encoded_state(&zone_buzz, ZONE_BUZZ_AUDIO_MEMBER),
                geiger_click: encoded_state(&geiger_click, GEIGER_CLICK_AUDIO_MEMBER),
                menu_request: None,
                death_music_request: None,
                zone_buzz_request: None,
                geiger_click_request: None,
                current_track: None,
                current_source: None,
                death_music_source: None,
                zone_buzz_source: None,
                geiger_click_source: None,
                scheduled: Vec::new(),
                effect_sources: Vec::new(),
                easter_egg_requests: Vec::new(),
            }));
            for (index, bytes) in inputs.into_iter().enumerate() {
                if let Some(bytes) = bytes {
                    decode_encoded_audio(
                        context.clone(),
                        bytes,
                        Rc::clone(&state),
                        EncodedPart::Track(TrackId::ALL[index]),
                    );
                }
            }
            if let Some(bytes) = easter_egg {
                decode_encoded_audio(
                    context.clone(),
                    bytes,
                    Rc::clone(&state),
                    EncodedPart::EasterEgg,
                );
            }
            if let Some(bytes) = death_music {
                decode_encoded_audio(
                    context.clone(),
                    bytes,
                    Rc::clone(&state),
                    EncodedPart::DeathMusic,
                );
            }
            if let Some(bytes) = zone_buzz {
                decode_encoded_audio(
                    context.clone(),
                    bytes,
                    Rc::clone(&state),
                    EncodedPart::ZoneBuzz,
                );
            }
            if let Some(bytes) = geiger_click {
                decode_encoded_audio(
                    context.clone(),
                    bytes,
                    Rc::clone(&state),
                    EncodedPart::GeigerClick,
                );
            }
            EncodedAudio { state }
        });
        Self {
            context,
            encoded,
            logged: BTreeSet::new(),
            vibrations_attempted: 0,
            vibrations_delivered: 0,
            vibration_millis: 0,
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
        if let Some(encoded) = &self.encoded {
            stop_current(&mut encoded.state.borrow_mut());
        }
    }

    fn start(&mut self, track: TrackId, gain: f32, repeat: bool) {
        let Some(context) = self.context.clone() else {
            self.warn_once("audio: no AudioContext; starts are counted but silent".into());
            return;
        };
        if self.suspended() && track != TrackId::MenuMusic {
            // Effects describe an event that is happening now. Replaying one
            // later, after an autoplay gesture, would attach it to the wrong
            // event; the menu source is safe to schedule while decoding.
            return;
        }
        let Some(state) = self.encoded.as_ref().map(|audio| Rc::clone(&audio.state)) else {
            self.warn_once("audio: browser-ready audio set is unavailable".into());
            return;
        };
        let warning = start_encoded_track(&context, &mut state.borrow_mut(), track, gain, repeat)
            .err()
            .map(|error| format!("audio: starting {} failed: {error}", track.engine_asset()));
        if let Some(warning) = warning {
            self.warn_once(warning);
        }
    }

    fn start_effect(&mut self, track: TrackId, gain: f32) {
        let Some(context) = self.context.clone() else {
            self.warn_once("audio: no AudioContext; starts are counted but silent".into());
            return;
        };
        if self.suspended() {
            // Same policy as the channel path: an effect describes an event
            // happening now, so it is dropped rather than replayed later.
            return;
        }
        let Some(state) = self.encoded.as_ref().map(|audio| Rc::clone(&audio.state)) else {
            self.warn_once("audio: browser-ready audio set is unavailable".into());
            return;
        };
        let warning = start_encoded_effect(&context, &mut state.borrow_mut(), track, gain)
            .err()
            .map(|error| format!("audio: starting {} failed: {error}", track.engine_asset()));
        if let Some(warning) = warning {
            self.warn_once(warning);
        }
    }

    fn start_menu_easter_egg(&mut self, gain: f32, delay_seconds: u32) {
        let Some(context) = self.context.clone() else {
            self.warn_once("audio: no AudioContext; easter egg is silent".into());
            return;
        };
        if let Some(state) = self.encoded.as_ref().map(|audio| Rc::clone(&audio.state)) {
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
                            Err(error) => {
                                Some(format!("audio: starting menu easter egg failed: {error:?}"))
                            }
                        }
                    }
                    EncodedBufferState::Decoding => {
                        state.easter_egg_requests.push((gain, delay_seconds));
                        None
                    }
                    EncodedBufferState::Failed(reason) => {
                        Some(format!("audio: menu easter egg failed: {reason}"))
                    }
                }
            };
            if let Some(warning) = warning {
                self.warn_once(warning);
            }
            return;
        }
        self.warn_once("audio: browser-ready audio set is unavailable".into());
    }

    fn start_death_music(&mut self, gain: f32, fade_in_seconds: u32) {
        let Some(context) = self.context.clone() else {
            self.warn_once("audio: no AudioContext; first-death music is silent".into());
            return;
        };
        let Some(state) = self.encoded.as_ref().map(|audio| Rc::clone(&audio.state)) else {
            self.warn_once("audio: browser-ready audio set is unavailable".into());
            return;
        };
        let result = {
            let mut state = state.borrow_mut();
            start_encoded_death_music(&context, &mut state, gain, fade_in_seconds)
        };
        if let Err(error) = result {
            self.warn_once(format!("audio: starting first-death music failed: {error}"));
        }
    }

    fn stop_death_music(&mut self) {
        if let Some(encoded) = &self.encoded {
            stop_death_music(&mut encoded.state.borrow_mut());
        }
    }

    fn start_zone_buzz(&mut self, gain: f32) {
        let Some(context) = self.context.clone() else {
            self.warn_once("audio: no AudioContext; zone buzz is silent".into());
            return;
        };
        let Some(state) = self.encoded.as_ref().map(|audio| Rc::clone(&audio.state)) else {
            self.warn_once("audio: browser-ready audio set is unavailable".into());
            return;
        };
        let result = start_encoded_zone_buzz(&context, &mut state.borrow_mut(), gain);
        if let Err(error) = result {
            self.warn_once(format!("audio: starting zone buzz failed: {error}"));
        }
    }

    fn start_geiger_click(&mut self, gain: f32) {
        let Some(context) = self.context.clone() else {
            self.warn_once("audio: no AudioContext; Geiger click is silent".into());
            return;
        };
        let Some(state) = self.encoded.as_ref().map(|audio| Rc::clone(&audio.state)) else {
            self.warn_once("audio: browser-ready audio set is unavailable".into());
            return;
        };
        let result = start_encoded_geiger_click(&context, &mut state.borrow_mut(), gain);
        if let Err(error) = result {
            self.warn_once(format!("audio: starting Geiger click failed: {error}"));
        }
    }

    fn stop_hazard_audio(&mut self) {
        if let Some(encoded) = &self.encoded {
            stop_hazard_audio(&mut encoded.state.borrow_mut());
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
        let encoded = self.encoded.as_ref().map(|audio| audio.state.borrow());
        let tracks = TrackId::ALL
            .into_iter()
            .map(|track| {
                let state = encoded
                    .as_ref()
                    .map(|state| encoded_label(&state.tracks[track.index()]))
                    .unwrap_or_else(|| "failed: WebAudio unavailable".to_owned());
                (track.engine_asset().to_owned(), state)
            })
            .collect();
        let buffered = TrackId::ALL
            .into_iter()
            .filter(|track| {
                encoded.as_ref().is_some_and(|state| {
                    matches!(&state.tracks[track.index()], EncodedBufferState::Ready(_))
                })
            })
            .map(|track| track.engine_asset().to_owned())
            .collect();
        let easter_egg = encoded
            .as_ref()
            .map(|state| encoded_label(&state.easter_egg))
            .unwrap_or_else(|| "failed: WebAudio unavailable".to_owned());
        let death_music = encoded
            .as_ref()
            .map(|state| encoded_label(&state.death_music))
            .unwrap_or_else(|| "failed: WebAudio unavailable".to_owned());
        let zone_buzz = encoded
            .as_ref()
            .map(|state| encoded_label(&state.zone_buzz))
            .unwrap_or_else(|| "failed: WebAudio unavailable".to_owned());
        let geiger_click = encoded
            .as_ref()
            .map(|state| encoded_label(&state.geiger_click))
            .unwrap_or_else(|| "failed: WebAudio unavailable".to_owned());
        SinkStats {
            context,
            menu_variant: encoded.as_ref().map(|state| state.variant.clone()),
            menu_source_active: encoded.as_ref().is_some_and(|state| {
                state.current_track == Some(TrackId::MenuMusic) && state.current_source.is_some()
            }),
            tracks,
            buffered,
            easter_egg,
            death_music,
            zone_buzz,
            geiger_click,
            hazard_source_active: encoded
                .as_ref()
                .is_some_and(|state| state.zone_buzz_source.is_some()),
            vibrations_attempted: self.vibrations_attempted,
            vibrations_delivered: self.vibrations_delivered,
        }
    }
}

fn set_encoded_failure(state: &Rc<RefCell<EncodedAudioState>>, part: EncodedPart, reason: String) {
    let mut state = state.borrow_mut();
    match part {
        EncodedPart::Track(track) => {
            state.tracks[track.index()] = EncodedBufferState::Failed(reason)
        }
        EncodedPart::EasterEgg => state.easter_egg = EncodedBufferState::Failed(reason),
        EncodedPart::DeathMusic => state.death_music = EncodedBufferState::Failed(reason),
        EncodedPart::ZoneBuzz => state.zone_buzz = EncodedBufferState::Failed(reason),
        EncodedPart::GeigerClick => state.geiger_click = EncodedBufferState::Failed(reason),
    }
}

fn decode_encoded_audio(
    context: AudioContext,
    bytes: Vec<u8>,
    state: Rc<RefCell<EncodedAudioState>>,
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
                EncodedPart::Track(track) => {
                    state.tracks[track.index()] = EncodedBufferState::Ready(buffer);
                    if track == TrackId::MenuMusic {
                        if let Err(error) = schedule_menu_request(&context, &mut state) {
                            log_warn(&format!(
                                "audio: scheduling decoded menu loop failed: {error}"
                            ));
                        }
                    }
                }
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
                EncodedPart::DeathMusic => {
                    state.death_music = EncodedBufferState::Ready(buffer);
                    if let Err(error) = schedule_death_music_request(&context, &mut state) {
                        log_warn(&format!(
                            "audio: scheduling decoded death music failed: {error}"
                        ));
                    }
                }
                EncodedPart::ZoneBuzz => {
                    state.zone_buzz = EncodedBufferState::Ready(buffer);
                    if let Err(error) = schedule_zone_buzz_request(&context, &mut state) {
                        log_warn(&format!(
                            "audio: scheduling decoded zone buzz failed: {error}"
                        ));
                    }
                }
                EncodedPart::GeigerClick => {
                    state.geiger_click = EncodedBufferState::Ready(buffer);
                    if let Err(error) = schedule_geiger_click_request(&context, &mut state) {
                        log_warn(&format!(
                            "audio: scheduling decoded Geiger click failed: {error}"
                        ));
                    }
                }
            },
            Err(reason) => match part {
                EncodedPart::Track(track) => {
                    state.tracks[track.index()] = EncodedBufferState::Failed(reason)
                }
                EncodedPart::EasterEgg => state.easter_egg = EncodedBufferState::Failed(reason),
                EncodedPart::DeathMusic => state.death_music = EncodedBufferState::Failed(reason),
                EncodedPart::ZoneBuzz => state.zone_buzz = EncodedBufferState::Failed(reason),
                EncodedPart::GeigerClick => state.geiger_click = EncodedBufferState::Failed(reason),
            },
        }
    });
}

fn encoded_state(bytes: &Option<Vec<u8>>, member: &str) -> EncodedBufferState {
    if bytes.is_some() {
        EncodedBufferState::Decoding
    } else {
        EncodedBufferState::Failed(format!("browser audio member {member} is absent"))
    }
}

fn track_member(track: TrackId, selected_menu: &'static str) -> &'static str {
    if track == TrackId::MenuMusic {
        selected_menu
    } else {
        effect_audio_member(track).expect("every non-menu track has a browser derivative")
    }
}

fn encoded_label(state: &EncodedBufferState) -> String {
    match state {
        EncodedBufferState::Decoding => "pending".to_owned(),
        EncodedBufferState::Ready(buffer) => {
            format!("ready: {} at {} Hz", buffer.length(), buffer.sample_rate())
        }
        EncodedBufferState::Failed(reason) => format!("failed: {reason}"),
    }
}

fn start_encoded_track(
    context: &AudioContext,
    state: &mut EncodedAudioState,
    track: TrackId,
    gain: f32,
    repeat: bool,
) -> Result<(), String> {
    let buffer = match &state.tracks[track.index()] {
        EncodedBufferState::Decoding if track == TrackId::MenuMusic => {
            state.menu_request = Some((gain, repeat));
            return Ok(());
        }
        EncodedBufferState::Decoding => return Ok(()),
        EncodedBufferState::Ready(buffer) => buffer.clone(),
        EncodedBufferState::Failed(reason) => return Err(reason.clone()),
    };
    let source = start_source(context, &buffer, gain, repeat, None, None)
        .map_err(|error| format!("{error:?}"))?;
    state.menu_request = None;
    state.current_track = Some(track);
    state.current_source = Some(source);
    Ok(())
}

fn schedule_menu_request(
    context: &AudioContext,
    state: &mut EncodedAudioState,
) -> Result<(), String> {
    let Some((gain, repeat)) = state.menu_request else {
        return Ok(());
    };
    start_encoded_track(context, state, TrackId::MenuMusic, gain, repeat)
}

fn stop_current(state: &mut EncodedAudioState) {
    if let Some(source) = state.current_source.take() {
        let scheduled: &web_sys::AudioScheduledSourceNode = source.as_ref();
        let _ = scheduled.stop();
    }
    for source in state.scheduled.drain(..) {
        let scheduled: &web_sys::AudioScheduledSourceNode = source.as_ref();
        let _ = scheduled.stop();
    }
    // "Whatever is sounding": overlay voices fall silent with the channel.
    for (_, source) in state.effect_sources.drain(..) {
        let scheduled: &web_sys::AudioScheduledSourceNode = source.as_ref();
        let _ = scheduled.stop();
    }
    state.current_track = None;
    state.menu_request = None;
    state.easter_egg_requests.clear();
}

fn start_encoded_effect(
    context: &AudioContext,
    state: &mut EncodedAudioState,
    track: TrackId,
    gain: f32,
) -> Result<(), String> {
    let buffer = match &state.tracks[track.index()] {
        // An effect mid-decode describes an event already over; drop it.
        EncodedBufferState::Decoding => return Ok(()),
        EncodedBufferState::Ready(buffer) => buffer.clone(),
        EncodedBufferState::Failed(reason) => return Err(reason.clone()),
    };
    let source = start_source(context, &buffer, gain, false, None, None)
        .map_err(|error| format!("{error:?}"))?;
    // One voice per track: a retrigger stops and replaces its own source, so
    // the walk cycle restarts the recovered way instead of layering copies.
    if let Some(index) = state.effect_sources.iter().position(|(t, _)| *t == track) {
        let (_, previous) = state.effect_sources.remove(index);
        let scheduled: &web_sys::AudioScheduledSourceNode = previous.as_ref();
        let _ = scheduled.stop();
    }
    state.effect_sources.push((track, source));
    Ok(())
}

fn start_encoded_death_music(
    context: &AudioContext,
    state: &mut EncodedAudioState,
    gain: f32,
    fade_in_seconds: u32,
) -> Result<(), String> {
    let buffer = match &state.death_music {
        EncodedBufferState::Decoding => {
            state.death_music_request = Some((gain, fade_in_seconds));
            return Ok(());
        }
        EncodedBufferState::Ready(buffer) => buffer.clone(),
        EncodedBufferState::Failed(reason) => return Err(reason.clone()),
    };
    let source = start_rising_source(context, &buffer, gain, fade_in_seconds)
        .map_err(|error| format!("{error:?}"))?;
    state.death_music_request = None;
    state.death_music_source = Some(source);
    Ok(())
}

fn schedule_death_music_request(
    context: &AudioContext,
    state: &mut EncodedAudioState,
) -> Result<(), String> {
    let Some((gain, fade_in_seconds)) = state.death_music_request else {
        return Ok(());
    };
    start_encoded_death_music(context, state, gain, fade_in_seconds)
}

fn stop_death_music(state: &mut EncodedAudioState) {
    if let Some(source) = state.death_music_source.take() {
        let scheduled: &web_sys::AudioScheduledSourceNode = source.as_ref();
        let _ = scheduled.stop();
    }
    state.death_music_request = None;
}

fn start_encoded_zone_buzz(
    context: &AudioContext,
    state: &mut EncodedAudioState,
    gain: f32,
) -> Result<(), String> {
    let buffer = match &state.zone_buzz {
        EncodedBufferState::Decoding => {
            state.zone_buzz_request = Some(gain);
            return Ok(());
        }
        EncodedBufferState::Ready(buffer) => buffer.clone(),
        EncodedBufferState::Failed(reason) => return Err(reason.clone()),
    };
    if let Some(source) = state.zone_buzz_source.take() {
        let scheduled: &web_sys::AudioScheduledSourceNode = source.as_ref();
        let _ = scheduled.stop();
    }
    let source = start_source(context, &buffer, gain, true, None, None)
        .map_err(|error| format!("{error:?}"))?;
    state.zone_buzz_request = None;
    state.zone_buzz_source = Some(source);
    Ok(())
}

fn schedule_zone_buzz_request(
    context: &AudioContext,
    state: &mut EncodedAudioState,
) -> Result<(), String> {
    let Some(gain) = state.zone_buzz_request else {
        return Ok(());
    };
    start_encoded_zone_buzz(context, state, gain)
}

fn start_encoded_geiger_click(
    context: &AudioContext,
    state: &mut EncodedAudioState,
    gain: f32,
) -> Result<(), String> {
    let buffer = match &state.geiger_click {
        EncodedBufferState::Decoding => {
            state.geiger_click_request = Some(gain);
            return Ok(());
        }
        EncodedBufferState::Ready(buffer) => buffer.clone(),
        EncodedBufferState::Failed(reason) => return Err(reason.clone()),
    };
    if let Some(source) = state.geiger_click_source.take() {
        let scheduled: &web_sys::AudioScheduledSourceNode = source.as_ref();
        let _ = scheduled.stop();
    }
    let source = start_source(context, &buffer, gain, false, None, None)
        .map_err(|error| format!("{error:?}"))?;
    state.geiger_click_request = None;
    state.geiger_click_source = Some(source);
    Ok(())
}

fn schedule_geiger_click_request(
    context: &AudioContext,
    state: &mut EncodedAudioState,
) -> Result<(), String> {
    let Some(gain) = state.geiger_click_request else {
        return Ok(());
    };
    start_encoded_geiger_click(context, state, gain)
}

fn stop_hazard_audio(state: &mut EncodedAudioState) {
    for source in [
        state.zone_buzz_source.take(),
        state.geiger_click_source.take(),
    ]
    .into_iter()
    .flatten()
    {
        let scheduled: &web_sys::AudioScheduledSourceNode = source.as_ref();
        let _ = scheduled.stop();
    }
    state.zone_buzz_request = None;
    state.geiger_click_request = None;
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

fn start_rising_source(
    context: &AudioContext,
    buffer: &AudioBuffer,
    gain: f32,
    fade_in_seconds: u32,
) -> Result<AudioBufferSourceNode, JsValue> {
    let source = context.create_buffer_source()?;
    source.set_buffer(Some(buffer));
    source.set_loop(false);
    let gain_node = context.create_gain()?;
    let now = context.current_time();
    gain_node.gain().set_value_at_time(0.0, now)?;
    gain_node
        .gain()
        .linear_ramp_to_value_at_time(gain.clamp(0.0, 1.0), now + f64::from(fade_in_seconds))?;
    source.connect_with_audio_node(&gain_node)?;
    gain_node.connect_with_audio_node(&context.destination())?;
    source.start()?;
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
            SinkOp::StartZoneBuzz { gain } => self.start_zone_buzz(*gain),
            SinkOp::StopHazardAudio => self.stop_hazard_audio(),
            SinkOp::StartGeigerClick { gain } => self.start_geiger_click(*gain),
            SinkOp::StartEffect { track, gain } => self.start_effect(*track, *gain),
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

    pub fn add_background_content(&mut self, content: &ContentDatabase) {
        self.sink.add_background_content(content);
    }
}
