//! The shared host playback policy.
//!
//! Both hosts drain the engine's `PlayAudio`/`StopAudio`/`Vibrate` host
//! commands into one [`AudioDirector`], which applies the recovered
//! `AudioManager` policy — a single channel where every start interrupts the
//! active track, sound/vibration enable gates, and the menu-music trigger
//! that lives in screen flow rather than in the engine — and emits platform
//! [`SinkOp`]s plus honest counters. The platform sinks (WebAudio, external
//! decoder processes, or the counting sink the headless tests use) only
//! execute operations; policy never lives in a sink.
//!
//! Menu music: the recovered `MainMenuContext.SHOW_WITH_MUSIC` arms cover
//! every recovered entry into the main menu (boot, name entry, and the
//! death/ending return), so the director starts track 0 on the edge into
//! the menu screen. The original stops it via `setWorldMode(LOAD_LOCATION)`
//! when a campaign starts loading; the modern engine does not emit that
//! stop yet, so the director stops the channel on the edge that leaves the
//! menu — the same audible result for every recovered flow.
//!
//! [`AudioDirector::continuous_menu_music`] is this crate's one **deliberate
//! divergence** from that recovered policy, and it is a modernization rather
//! than a recovery: see the field's own note.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::death_music::{DURATION_MILLIS, FADE_IN_SECONDS};
use crate::tracks::{gain_for_level, TrackId, MENU_MUSIC_LEVEL};

/// The chrome screen the host currently shows, for the menu-music edge.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenKind {
    MainMenu,
    Narrative,
    Playing,
    List,
    /// The first-boot ENABLE_SOUND confirmation; silent, and reached before
    /// the menu music's first edge.
    SoundConfirm,
    /// The recovered settings screen. Entering it from the menu keeps the
    /// music playing (the original only stops it there through the sound
    /// toggle itself), and the back route re-enters the menu through
    /// `MainMenuWithMusic`, which restarts the track — the ordinary menu
    /// edge already models that.
    Settings,
    /// The recovered InformationScreen (Help/About). Reached only from the
    /// main menu, whose music it keeps playing — the recovered route has no
    /// stop call — and left through the same `MainMenuWithMusic` restart.
    Information,
}

/// One operation for a platform sink.
#[derive(Debug, Clone, PartialEq)]
pub enum SinkOp {
    /// Stop and rewind whatever is sounding (the `stop()` half of the
    /// recovered `play`, and every explicit stop).
    StopActive,
    /// Start one track from its beginning at a linear gain, looping it
    /// forever when `repeat` is set. Nothing recovered ever repeats: the
    /// original calls `Player.start()` without `setLoopCount`, so every
    /// track — the menu MIDI included — plays exactly once.
    Start {
        track: TrackId,
        gain: f32,
        repeat: bool,
    },
    /// Start the hidden menu excerpt after an exact silent delay. The
    /// preceding [`SinkOp::StopActive`] begins that silence immediately.
    StartMenuEasterEgg { gain: f32, delay_seconds: u32 },
    /// Start the optional first-death background loop. It has its own channel
    /// so recovered one-shot effects can interrupt one another without
    /// permanently silencing the death music.
    StartDeathMusic { gain: f32, fade_in_seconds: u32 },
    /// Stop and rewind only the optional first-death background loop.
    StopDeathMusic,
    /// Vibrate for the given duration.
    Vibrate { millis: u32 },
}

/// A presentation event whose timing is owned by the audio director rather
/// than by a platform sink.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AudioDirectorEvent {
    /// The complete first-camp excerpt reached its final sample.
    DeathMusicFinished,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum DeathMusicState {
    #[default]
    Inactive,
    Playing {
        started_at_millis: u64,
    },
    Finished,
}

/// What a platform endpoint actually did with the vibration requests the
/// director handed it, as opposed to what the recovered gates let through.
///
/// The director's own counters answer "did the game ask?"; this answers "did
/// anything happen?", and the two are different questions on every machine
/// without a vibrator. Keeping them apart is what stops a silent endpoint
/// looking like a working one.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VibrationReport {
    /// The endpoint in words: a device path, or `none`.
    pub endpoint: String,
    /// Requests handed to this endpoint -- already past the recovered
    /// `vibrationEnabled` and zero-duration gates.
    pub requested: u32,
    /// Requests a real vibrator executed.
    pub delivered: u32,
    /// Requests the endpoint could not execute.
    pub refused: u32,
    /// Total duration asked for, whether or not it was delivered.
    pub requested_millis: u64,
    /// Why the endpoint refuses, when it does.
    pub refusal: Option<String>,
}

impl VibrationReport {
    /// One line for a host status print.
    pub fn summary(&self) -> String {
        match &self.refusal {
            Some(reason) => format!(
                "haptics: {} -- {} requested ({} ms), {} delivered, {} refused: {reason}",
                self.endpoint, self.requested, self.requested_millis, self.delivered, self.refused,
            ),
            None => format!(
                "haptics: {} -- {} requested ({} ms), {} delivered, {} refused",
                self.endpoint, self.requested, self.requested_millis, self.delivered, self.refused,
            ),
        }
    }
}

/// A platform playback endpoint.
pub trait AudioSink {
    fn apply(&mut self, op: &SinkOp);

    /// What this endpoint does with vibration requests, when it has an
    /// answer worth surfacing. The default is `None`: an endpoint that only
    /// counts has nothing the director's own counters do not already say.
    fn vibration_report(&self) -> Option<VibrationReport> {
        None
    }
}

/// The sink for headless tests and hosts without an audio device: counts
/// every operation and keeps the last started track.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct CountingSink {
    pub starts: BTreeMap<TrackId, u32>,
    pub stops: u32,
    pub vibrations: u32,
    pub vibration_millis: u64,
    pub last_started: Option<TrackId>,
    pub menu_easter_eggs: u32,
    pub death_music_starts: u32,
    pub death_music_stops: u32,
}

impl AudioSink for CountingSink {
    fn apply(&mut self, op: &SinkOp) {
        match op {
            SinkOp::StopActive => self.stops += 1,
            SinkOp::Start { track, .. } => {
                *self.starts.entry(*track).or_default() += 1;
                self.last_started = Some(*track);
            }
            SinkOp::StartMenuEasterEgg { .. } => self.menu_easter_eggs += 1,
            SinkOp::StartDeathMusic { .. } => self.death_music_starts += 1,
            SinkOp::StopDeathMusic => self.death_music_stops += 1,
            SinkOp::Vibrate { millis } => {
                self.vibrations += 1;
                self.vibration_millis += u64::from(*millis);
            }
        }
    }
}

/// Honest counters for pages, titles, and Playwright hooks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct AudioStats {
    /// Starts per engine asset name.
    pub started: BTreeMap<String, u32>,
    /// The track currently holding the single channel.
    pub active: Option<String>,
    /// Explicit stop commands (excluding the implicit stop-before-start).
    pub stop_commands: u32,
    /// Vibrations that passed the enable/zero gates.
    pub vibrations: u32,
    pub vibration_millis: u64,
    /// `PlayAudio` asset names that resolve to no recovered track.
    pub unknown_assets: BTreeMap<String, u32>,
    /// Plays refused because sound is disabled.
    pub suppressed_plays: u32,
    /// Vibrations refused by the enable/zero gates.
    pub suppressed_vibrations: u32,
    /// The hidden main-menu code's pending one-shot camp request.
    pub letov_easter_egg: bool,
    /// Whether the optional first-death background channel is sounding.
    pub death_music: bool,
}

/// The shared playback policy state.
#[derive(Debug, Clone)]
pub struct AudioDirector {
    /// `AudioManager.soundEnabled`, default enabled.
    pub sound_enabled: bool,
    /// `AudioManager.vibrationEnabled`, default enabled.
    pub vibration_enabled: bool,
    /// **Deliberate divergence, on by default.** The recovered menu track
    /// plays once and is rewound by every entry into the menu, because
    /// `MainMenuContext.SHOW_WITH_MUSIC` calls `AudioManager.play`, whose
    /// first act is `stop()` — `Player.stop()` plus `setMediaTime(0)`. So
    /// stepping into the settings or help screen and back cuts the music
    /// off mid-phrase and starts it again from the top, and after its ~29
    /// seconds elapse the menu is silent until some screen edge replays it.
    ///
    /// With this set, a re-entry into the menu leaves its playback sounding
    /// and the platform sink loops the recovered menu track forever. The
    /// hidden excerpt is triggered only by typing `letov`; elapsed loops have
    /// no presentation meaning. Clear this to restore the recovered behavior
    /// exactly.
    pub continuous_menu_music: bool,
    active: Option<TrackId>,
    screen: Option<ScreenKind>,
    started: BTreeMap<String, u32>,
    stop_commands: u32,
    vibrations: u32,
    vibration_millis: u64,
    unknown_assets: BTreeMap<String, u32>,
    suppressed_plays: u32,
    suppressed_vibrations: u32,
    menu_code_position: usize,
    letov_easter_egg: bool,
    death_music: DeathMusicState,
}

impl Default for AudioDirector {
    fn default() -> Self {
        Self {
            sound_enabled: true,
            vibration_enabled: true,
            continuous_menu_music: true,
            active: None,
            screen: None,
            started: BTreeMap::new(),
            stop_commands: 0,
            vibrations: 0,
            vibration_millis: 0,
            unknown_assets: BTreeMap::new(),
            suppressed_plays: 0,
            suppressed_vibrations: 0,
            menu_code_position: 0,
            letov_easter_egg: false,
            death_music: DeathMusicState::Inactive,
        }
    }
}

impl AudioDirector {
    /// One engine `PlayAudio { asset, volume }`. Mirrors the recovered
    /// `play`: refused entirely when sound is off (no stop either), and a
    /// successful start always interrupts the active track first.
    pub fn play(&mut self, asset: &str, volume: f32, ops: &mut Vec<SinkOp>) {
        self.play_repeating(asset, volume, false, ops);
    }

    /// [`Self::play`], with the loop flag the menu edge needs. Every engine
    /// trigger goes through the non-repeating form; nothing recovered loops.
    fn play_repeating(&mut self, asset: &str, volume: f32, repeat: bool, ops: &mut Vec<SinkOp>) {
        if !self.sound_enabled {
            self.suppressed_plays += 1;
            return;
        }
        let Some(track) = TrackId::from_engine_asset(asset) else {
            *self.unknown_assets.entry(asset.to_owned()).or_default() += 1;
            return;
        };
        ops.push(SinkOp::StopActive);
        ops.push(SinkOp::Start {
            track,
            gain: volume.clamp(0.0, 1.0),
            repeat,
        });
        self.active = Some(track);
        *self
            .started
            .entry(track.engine_asset().to_owned())
            .or_default() += 1;
    }

    /// One engine `StopAudio` (or a host-level stop such as focus loss —
    /// the recovered `hideNotify`/`pauseApp` behavior).
    pub fn stop(&mut self, ops: &mut Vec<SinkOp>) {
        ops.push(SinkOp::StopActive);
        self.stop_commands += 1;
        self.active = None;
    }

    /// A host-level stop (`hideNotify`/`pauseApp`) silences both the
    /// recovered channel and the optional background channel.
    pub fn stop_all(&mut self, ops: &mut Vec<SinkOp>) {
        self.stop(ops);
        if matches!(self.death_music, DeathMusicState::Playing { .. }) {
            ops.push(SinkOp::StopDeathMusic);
            self.death_music = DeathMusicState::Inactive;
        }
    }

    /// One engine `Vibrate { milliseconds }`; the zero-duration and
    /// disabled gates are the recovered `vibrate` guards.
    pub fn vibrate(&mut self, millis: u32, ops: &mut Vec<SinkOp>) {
        if !self.vibration_enabled || millis == 0 {
            self.suppressed_vibrations += 1;
            return;
        }
        ops.push(SinkOp::Vibrate { millis });
        self.vibrations += 1;
        self.vibration_millis += u64::from(millis);
    }

    /// Observes the chrome screen once per host frame and drives the
    /// menu-music edges (see the module note).
    pub fn observe_screen(&mut self, screen: ScreenKind, ops: &mut Vec<SinkOp>) {
        let previous = self.screen.replace(screen);
        if screen != ScreenKind::MainMenu {
            self.menu_code_position = 0;
        }
        if previous == Some(screen) {
            return;
        }
        if screen == ScreenKind::MainMenu {
            // The modernized menu leaves a looping track sounding instead of
            // rewinding it, so returning from the settings or help screen no
            // longer restarts the music mid-phrase.
            if self.continuous_menu_music && self.active == Some(TrackId::MenuMusic) {
                return;
            }
            self.play_repeating(
                TrackId::MenuMusic.engine_asset(),
                gain_for_level(MENU_MUSIC_LEVEL),
                self.continuous_menu_music,
                ops,
            );
        } else if previous == Some(ScreenKind::MainMenu)
            && screen != ScreenKind::Settings
            && screen != ScreenKind::Information
        {
            // Opening the settings or information screens keeps the music:
            // the recovered routes carry no stop call, and only the sound
            // toggle itself silences the track.
            self.stop(ops);
        }
    }

    /// Observes the complete presentation context. Death music is a derived
    /// view of the one `letov` latch, the current screen, and whether the
    /// dedicated `l1s4` scene is resident; no parallel activation flag is
    /// persisted in a save.
    pub fn observe_context(
        &mut self,
        screen: ScreenKind,
        autumn_camp_visible: bool,
        now_millis: u64,
        ops: &mut Vec<SinkOp>,
    ) -> Option<AudioDirectorEvent> {
        self.observe_screen(screen, ops);
        let campaign_visible = matches!(
            screen,
            ScreenKind::Narrative | ScreenKind::Playing | ScreenKind::List
        );
        // The code is a one-shot request to stage the next l1 resident scene,
        // not campaign state. A browser may assemble that scene behind the
        // main menu while its previous campaign is still parked in l1; that
        // is preparation, not entry. Consume the request only once an active
        // campaign actually presents the autumn camp. The resident identity
        // then continues to drive labels, terminal controls, and death music.
        if campaign_visible && autumn_camp_visible && self.letov_easter_egg {
            self.letov_easter_egg = false;
            self.menu_code_position = 0;
        }
        if screen == ScreenKind::MainMenu && matches!(self.death_music, DeathMusicState::Finished) {
            self.death_music = DeathMusicState::Inactive;
        }
        let should_play = self.sound_enabled && campaign_visible && autumn_camp_visible;
        match (self.death_music, should_play) {
            (DeathMusicState::Inactive, true) => {
                ops.push(SinkOp::StartDeathMusic {
                    gain: gain_for_level(MENU_MUSIC_LEVEL),
                    fade_in_seconds: FADE_IN_SECONDS,
                });
                self.death_music = DeathMusicState::Playing {
                    started_at_millis: now_millis,
                };
                *self.started.entry("death_music".to_owned()).or_default() += 1;
            }
            (DeathMusicState::Playing { .. }, false) => {
                ops.push(SinkOp::StopDeathMusic);
                self.death_music = DeathMusicState::Inactive;
            }
            (DeathMusicState::Playing { started_at_millis }, true)
                if now_millis.saturating_sub(started_at_millis) >= DURATION_MILLIS =>
            {
                ops.push(SinkOp::StopDeathMusic);
                self.death_music = DeathMusicState::Finished;
                return Some(AudioDirectorEvent::DeathMusicFinished);
            }
            _ => {}
        }
        None
    }

    /// Feeds text typed while the actual main menu is active into the hidden
    /// `letov` trigger. A matching prefix is consumed so its `e` cannot also
    /// act as the ordinary right soft key and leave the menu.
    pub fn menu_text_input(&mut self, text: &str, ops: &mut Vec<SinkOp>) -> bool {
        if self.screen != Some(ScreenKind::MainMenu) {
            self.menu_code_position = 0;
            return false;
        }
        let mut consumed = false;
        for character in text.chars() {
            let character = character.to_ascii_lowercase();
            let expected = "letov"
                .as_bytes()
                .get(self.menu_code_position)
                .copied()
                .map(char::from);
            if expected == Some(character) {
                self.menu_code_position += 1;
                consumed = true;
            } else if character == 'l' {
                self.menu_code_position = 1;
                consumed = true;
            } else {
                self.menu_code_position = 0;
                consumed = false;
            }

            if self.menu_code_position == "letov".len() {
                self.menu_code_position = 0;
                self.letov_easter_egg = true;
                if self.sound_enabled {
                    ops.push(SinkOp::StopActive);
                    ops.push(SinkOp::StartMenuEasterEgg {
                        gain: gain_for_level(MENU_MUSIC_LEVEL),
                        delay_seconds: 3,
                    });
                    *self
                        .started
                        .entry("menu-easter-egg".to_owned())
                        .or_default() += 1;
                    self.active = Some(TrackId::MenuMusic);
                } else {
                    self.suppressed_plays += 1;
                }
                consumed = true;
            }
        }
        consumed
    }

    /// The recovered settings application (`SettingsScreen.keyPressed`'s
    /// toggle arm and the boot confirm's DISABLE_SOUND arm): both gates are
    /// written, and turning sound off stops the channel — the one place a
    /// running menu track can be silenced.
    pub fn apply_settings(&mut self, sound: bool, vibration: bool, ops: &mut Vec<SinkOp>) {
        self.sound_enabled = sound;
        self.vibration_enabled = vibration;
        if !sound {
            self.stop_all(ops);
        }
    }

    /// The track currently holding the single channel.
    pub fn active(&self) -> Option<TrackId> {
        self.active
    }

    /// Whether the main-menu hidden code has requested an autumn camp that is
    /// not resident yet. Entering that camp consumes the request; it is never
    /// save-game state.
    pub fn letov_easter_egg_active(&self) -> bool {
        self.letov_easter_egg
    }

    pub fn stats(&self) -> AudioStats {
        AudioStats {
            started: self.started.clone(),
            active: self.active.map(|track| track.engine_asset().to_owned()),
            stop_commands: self.stop_commands,
            vibrations: self.vibrations,
            vibration_millis: self.vibration_millis,
            unknown_assets: self.unknown_assets.clone(),
            suppressed_plays: self.suppressed_plays,
            suppressed_vibrations: self.suppressed_vibrations,
            letov_easter_egg: self.letov_easter_egg,
            death_music: matches!(self.death_music, DeathMusicState::Playing { .. }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The complete engine-emission table the modern engine sends today,
    /// plus the two recovered names it does not emit yet (footstep, menu
    /// music): every name resolves to its recovered track.
    #[test]
    fn the_engine_trigger_table_resolves_to_the_recovered_tracks() {
        for (asset, expected) in [
            ("rifle-fire", TrackId::RifleFire),
            ("pistol-fire", TrackId::PistolFire),
            ("weapon-reload", TrackId::WeaponReload),
            ("weapon-switch", TrackId::WeaponSwitch),
            ("footstep", TrackId::Footstep),
            ("menu-music", TrackId::MenuMusic),
        ] {
            let mut director = AudioDirector::default();
            let mut ops = Vec::new();
            director.play(asset, 1.0, &mut ops);
            assert_eq!(
                ops,
                vec![
                    SinkOp::StopActive,
                    SinkOp::Start {
                        track: expected,
                        gain: 1.0,
                        repeat: false
                    }
                ],
                "{asset}"
            );
            assert_eq!(director.active(), Some(expected));
        }
    }

    #[test]
    fn every_start_interrupts_the_active_track_first() {
        let mut director = AudioDirector::default();
        let mut sink = CountingSink::default();
        let mut ops = Vec::new();
        director.play("pistol-fire", 0.8, &mut ops);
        director.play("footstep", 0.5, &mut ops);
        for op in &ops {
            sink.apply(op);
        }
        assert_eq!(sink.stops, 2, "each play stopped the channel first");
        assert_eq!(sink.starts.get(&TrackId::PistolFire), Some(&1));
        assert_eq!(sink.starts.get(&TrackId::Footstep), Some(&1));
        assert_eq!(sink.last_started, Some(TrackId::Footstep));
        assert_eq!(director.active(), Some(TrackId::Footstep));
    }

    #[test]
    fn disabled_sound_refuses_plays_without_stopping_the_channel() {
        let mut director = AudioDirector {
            sound_enabled: false,
            ..Default::default()
        };
        let mut ops = Vec::new();
        director.play("rifle-fire", 1.0, &mut ops);
        assert!(ops.is_empty(), "the recovered play refuses outright");
        assert_eq!(director.stats().suppressed_plays, 1);
        assert_eq!(director.active(), None);
    }

    #[test]
    fn unknown_assets_are_counted_not_guessed() {
        let mut director = AudioDirector::default();
        let mut ops = Vec::new();
        director.play("radio-static", 1.0, &mut ops);
        assert!(ops.is_empty());
        assert_eq!(
            director.stats().unknown_assets.get("radio-static"),
            Some(&1)
        );
    }

    #[test]
    fn the_vibration_gates_are_the_recovered_guards() {
        let mut director = AudioDirector::default();
        let mut ops = Vec::new();
        director.vibrate(0, &mut ops);
        assert!(ops.is_empty(), "zero duration is refused");
        director.vibrate(100, &mut ops);
        assert_eq!(ops, vec![SinkOp::Vibrate { millis: 100 }]);
        director.vibration_enabled = false;
        director.vibrate(100, &mut ops);
        assert_eq!(ops.len(), 1, "disabled vibration is refused");
        let stats = director.stats();
        assert_eq!(stats.vibrations, 1);
        assert_eq!(stats.vibration_millis, 100);
        assert_eq!(stats.suppressed_vibrations, 2);
    }

    #[test]
    fn menu_music_starts_on_the_menu_edge_and_stops_on_leaving() {
        let mut director = AudioDirector::default();
        let mut ops = Vec::new();
        director.observe_screen(ScreenKind::MainMenu, &mut ops);
        assert_eq!(
            ops,
            vec![
                SinkOp::StopActive,
                SinkOp::Start {
                    track: TrackId::MenuMusic,
                    gain: 0.6,
                    repeat: true
                }
            ]
        );
        ops.clear();
        // Staying on the menu re-triggers nothing.
        director.observe_screen(ScreenKind::MainMenu, &mut ops);
        assert!(ops.is_empty());
        // Leaving into the narrative stops the channel (the recovered
        // LOAD_LOCATION stop of the new-game path).
        director.observe_screen(ScreenKind::Narrative, &mut ops);
        assert_eq!(ops, vec![SinkOp::StopActive]);
        ops.clear();
        // Playing -> menu (the death/ending return) starts it again.
        director.observe_screen(ScreenKind::Playing, &mut ops);
        assert!(ops.is_empty());
        director.observe_screen(ScreenKind::MainMenu, &mut ops);
        assert_eq!(director.stats().started.get("menu-music"), Some(&2));
    }

    /// The modernization: stepping into the settings or help screen and
    /// back leaves the looping menu track sounding where the original
    /// rewound it.
    #[test]
    fn returning_to_the_menu_leaves_the_looping_track_sounding() {
        for detour in [ScreenKind::Settings, ScreenKind::Information] {
            let mut director = AudioDirector::default();
            let mut ops = Vec::new();
            director.observe_screen(ScreenKind::MainMenu, &mut ops);
            assert_eq!(
                ops.last(),
                Some(&SinkOp::Start {
                    track: TrackId::MenuMusic,
                    gain: 0.6,
                    repeat: true,
                }),
                "the modernized menu track loops"
            );
            ops.clear();
            director.observe_screen(detour, &mut ops);
            director.observe_screen(ScreenKind::MainMenu, &mut ops);
            assert!(ops.is_empty(), "{detour:?}: the return edge replayed it");
            assert_eq!(director.stats().started.get("menu-music"), Some(&1));
            assert_eq!(director.active(), Some(TrackId::MenuMusic));
        }
    }

    /// The same route with the modernization cleared, which is what makes
    /// the test above mean something: the recovered policy rewinds.
    #[test]
    fn clearing_the_modernization_restores_the_recovered_rewind() {
        let mut director = AudioDirector {
            continuous_menu_music: false,
            ..Default::default()
        };
        let mut ops = Vec::new();
        director.observe_screen(ScreenKind::MainMenu, &mut ops);
        assert_eq!(
            ops.last(),
            Some(&SinkOp::Start {
                track: TrackId::MenuMusic,
                gain: 0.6,
                repeat: false,
            }),
            "the recovered track plays once"
        );
        ops.clear();
        director.observe_screen(ScreenKind::Settings, &mut ops);
        director.observe_screen(ScreenKind::MainMenu, &mut ops);
        assert_eq!(
            ops,
            vec![
                SinkOp::StopActive,
                SinkOp::Start {
                    track: TrackId::MenuMusic,
                    gain: 0.6,
                    repeat: false,
                }
            ],
            "the recovered return edge stops and rewinds"
        );
        assert_eq!(director.stats().started.get("menu-music"), Some(&2));
    }

    #[test]
    fn disabled_sound_also_silences_the_menu_edge() {
        let mut director = AudioDirector {
            sound_enabled: false,
            ..Default::default()
        };
        let mut ops = Vec::new();
        director.observe_screen(ScreenKind::MainMenu, &mut ops);
        assert!(ops.is_empty());
    }

    #[test]
    fn typing_letov_on_the_main_menu_stops_then_delays_the_excerpt() {
        let mut director = AudioDirector::default();
        let mut ops = Vec::new();
        director.observe_screen(ScreenKind::MainMenu, &mut ops);
        ops.clear();

        for character in ["l", "e", "t", "o"] {
            assert!(director.menu_text_input(character, &mut ops));
            assert!(ops.is_empty());
        }
        assert!(director.menu_text_input("v", &mut ops));
        assert_eq!(
            ops,
            [
                SinkOp::StopActive,
                SinkOp::StartMenuEasterEgg {
                    gain: 0.6,
                    delay_seconds: 3,
                },
            ]
        );
        assert_eq!(director.stats().started.get("menu-easter-egg"), Some(&1));
        assert!(director.letov_easter_egg_active());

        ops.clear();
        director.observe_screen(ScreenKind::Settings, &mut ops);
        assert!(!director.menu_text_input("letov", &mut ops));
        assert!(ops.is_empty());
    }

    #[test]
    fn disabled_sound_still_activates_the_letov_presentation() {
        let mut director = AudioDirector {
            sound_enabled: false,
            ..Default::default()
        };
        let mut ops = Vec::new();
        director.observe_screen(ScreenKind::MainMenu, &mut ops);
        assert!(director.menu_text_input("letov", &mut ops));
        assert!(ops.is_empty());
        assert!(director.letov_easter_egg_active());
    }

    #[test]
    fn death_music_is_specific_to_the_resident_autumn_camp_scene() {
        let mut director = AudioDirector::default();
        let mut ops = Vec::new();
        director.observe_context(ScreenKind::MainMenu, false, 0, &mut ops);
        ops.clear();
        assert!(director.menu_text_input("letov", &mut ops));
        ops.clear();

        director.observe_context(ScreenKind::Playing, true, 100, &mut ops);
        assert!(
            !director.letov_easter_egg_active(),
            "entering the staged camp consumes the one-shot request"
        );
        assert_eq!(
            ops,
            [
                SinkOp::StopActive,
                SinkOp::StartDeathMusic {
                    gain: 0.6,
                    fade_in_seconds: 3,
                },
            ]
        );
        assert!(director.stats().death_music);

        ops.clear();
        director.observe_context(ScreenKind::List, true, 200, &mut ops);
        assert!(ops.is_empty(), "a camp menu must not restart the loop");
        director.play("pistol-fire", 0.8, &mut ops);
        assert_eq!(ops.len(), 2, "effects use only the recovered channel");
        assert!(director.stats().death_music);

        ops.clear();
        director.observe_context(ScreenKind::Playing, false, 300, &mut ops);
        assert_eq!(ops, [SinkOp::StopDeathMusic]);
        assert!(!director.stats().death_music);

        ops.clear();
        director.observe_context(ScreenKind::Playing, true, 400, &mut ops);
        assert!(matches!(ops.as_slice(), [SinkOp::StartDeathMusic { .. }]));
        ops.clear();
        director.apply_settings(false, true, &mut ops);
        assert_eq!(ops, [SinkOp::StopActive, SinkOp::StopDeathMusic]);
    }

    #[test]
    fn leaving_the_camp_through_the_main_menu_cannot_stage_it_again() {
        let mut director = AudioDirector::default();
        let mut ops = Vec::new();
        director.observe_context(ScreenKind::MainMenu, false, 0, &mut ops);
        ops.clear();
        assert!(director.menu_text_input("letov", &mut ops));
        ops.clear();

        director.observe_context(ScreenKind::Playing, true, 100, &mut ops);
        assert!(!director.letov_easter_egg_active());
        ops.clear();
        director.observe_context(ScreenKind::MainMenu, false, 200, &mut ops);
        assert!(ops.iter().any(|op| matches!(op, SinkOp::StopDeathMusic)));
        ops.clear();

        director.observe_context(ScreenKind::Playing, false, 300, &mut ops);
        assert!(!director.letov_easter_egg_active());
        assert!(
            !ops.iter()
                .any(|op| matches!(op, SinkOp::StartDeathMusic { .. })),
            "an ordinary later camp must remain ordinary"
        );
    }

    #[test]
    fn a_camp_prepared_behind_the_main_menu_does_not_consume_the_request() {
        let mut director = AudioDirector::default();
        let mut ops = Vec::new();
        director.observe_context(ScreenKind::MainMenu, false, 0, &mut ops);
        ops.clear();
        assert!(director.menu_text_input("letov", &mut ops));
        ops.clear();

        director.observe_context(ScreenKind::MainMenu, true, 100, &mut ops);
        assert!(
            director.letov_easter_egg_active(),
            "preloading a previous campaign's l1 scene behind the menu is not entry"
        );
        assert!(
            ops.is_empty(),
            "hidden camp music cannot start behind the menu"
        );

        director.observe_context(ScreenKind::Playing, false, 200, &mut ops);
        assert!(
            director.letov_easter_egg_active(),
            "starting a new campaign keeps the request for its future l1 arrival"
        );
        ops.clear();
        director.observe_context(ScreenKind::Playing, true, 300, &mut ops);
        assert!(
            !director.letov_easter_egg_active(),
            "the request is consumed when the new campaign enters l1s4"
        );
        assert!(matches!(
            ops.as_slice(),
            [SinkOp::StartDeathMusic { .. }] | [SinkOp::StopActive, SinkOp::StartDeathMusic { .. }]
        ));
    }

    #[test]
    fn autumn_camp_music_finishes_once_at_the_asset_boundary() {
        let mut director = AudioDirector::default();
        let mut ops = Vec::new();
        director.observe_context(ScreenKind::MainMenu, false, 0, &mut ops);
        ops.clear();
        assert!(director.menu_text_input("letov", &mut ops));
        ops.clear();
        assert_eq!(
            director.observe_context(ScreenKind::Playing, true, 1_000, &mut ops),
            None
        );
        ops.clear();
        assert_eq!(
            director.observe_context(
                ScreenKind::Playing,
                true,
                1_000 + DURATION_MILLIS - 1,
                &mut ops,
            ),
            None
        );
        assert!(ops.is_empty());
        assert_eq!(
            director.observe_context(ScreenKind::Playing, true, 1_000 + DURATION_MILLIS, &mut ops,),
            Some(AudioDirectorEvent::DeathMusicFinished)
        );
        assert_eq!(ops, [SinkOp::StopDeathMusic]);
        ops.clear();
        assert_eq!(
            director.observe_context(ScreenKind::Playing, true, 1_001 + DURATION_MILLIS, &mut ops,),
            None
        );
        assert!(ops.is_empty(), "the terminal event is one-shot");

        ops.clear();
        director.observe_context(
            ScreenKind::MainMenu,
            true,
            2_000 + DURATION_MILLIS,
            &mut ops,
        );
        assert!(
            !director.letov_easter_egg_active(),
            "the completed hidden campaign must not leak into a new game"
        );
        assert!(!director.stats().death_music);
    }

    /// The recovered settings application: turning sound off stops the
    /// channel (the one place a running menu track can be silenced), and
    /// entering the settings screen from the menu keeps the music while the
    /// return edge replays it (`MainMenuWithMusic`).
    #[test]
    fn settings_follow_the_recovered_toggle_and_screen_edges() {
        let mut director = AudioDirector::default();
        let mut ops = Vec::new();
        director.observe_screen(ScreenKind::MainMenu, &mut ops);
        assert_eq!(director.active(), Some(TrackId::MenuMusic));
        ops.clear();
        director.observe_screen(ScreenKind::Settings, &mut ops);
        assert!(ops.is_empty(), "opening the settings keeps the music");
        director.apply_settings(false, true, &mut ops);
        assert_eq!(ops, vec![SinkOp::StopActive]);
        assert!(!director.sound_enabled);
        assert!(director.vibration_enabled);
        ops.clear();
        // Back to the menu: the edge would replay, but the disabled gate
        // refuses, exactly as the recovered play() does.
        director.observe_screen(ScreenKind::MainMenu, &mut ops);
        assert!(ops.is_empty());
        // Re-enabling in the settings screen and returning replays it.
        director.observe_screen(ScreenKind::Settings, &mut ops);
        director.apply_settings(true, true, &mut ops);
        ops.clear();
        director.observe_screen(ScreenKind::MainMenu, &mut ops);
        assert_eq!(ops.len(), 2, "stop+start on the replay edge");
    }
}
