//! Differential **menu-audio decision** oracle between the modern host
//! chrome and the strict transliteration.
//!
//! The frame-differential gameplay oracle in this crate's body compares the
//! reference's live MMAPI trace against the modern `GameSession`'s host
//! commands. That covers everything the *engine* decides, and covers nothing
//! the *host* decides — and the menu track is entirely host-side: the
//! recovered trigger is `MainMenuScreen.activate(MainMenuContext.
//! SHOW_WITH_MUSIC)`, a screen activation, and the modern game reproduces it
//! in [`AudioDirector::observe_screen`] rather than in the engine. This
//! module is the oracle for that half.
//!
//! **Decisions, not waveforms.** The comparable layer is which track is
//! asked to stop, rewind, take a volume level, and start — not the samples
//! that come out. The reference plays the menu MIDI by handing `/0.mid` to
//! `timidity` (`stalker-xlat-runner`'s `audio` module); the audible result is
//! a property of whatever patch set is installed on the machine running the
//! test, and no surviving build ships a synthesizer, so there is no recovered
//! rendering to be faithful to. A PCM comparison against that would go red on
//! a different soundfont and green on a wrong melody. The gap is deliberate:
//! nothing below is evidence about how the menu music *sounds*.
//!
//! **The shared vocabulary.** The reference speaks MMAPI player indices and
//! `AudioEvent`s; the modern side speaks [`TrackId`] and [`SinkOp`]. Neither
//! is weakened to meet the other: both are translated into
//! [`MenuAudioDecision`] at the boundary, using `TrackId::index()` — the
//! recovered player-array index — as the bridge.

use stalker_audio::director::{AudioDirector, ScreenKind, SinkOp};
use stalker_audio::tracks::TrackId;
use stalker_game_xlat::screens::ScreenRef;
use stalker_linux::input::HostKey;
use stalker_linux::session::Session;
use stalker_platform::AudioEvent;
use stalker_present::hud::DialogueChromeState;
use stalker_present::screens::{ChromeAction, ChromeInput, ChromeScreen, PlayChrome};

use crate::{jar_path, scratch, Cleanup, N70_CANVAS};

/// One comparable audio decision.
///
/// `StopAndRewind` is the whole of `AudioManager.stop()` — `Player.stop()`
/// followed by `setMediaTime(0)`, which the reference backend reports as the
/// `Stopped`/`Rewound` pair. `Level` is `VolumeControl.setLevel`, and
/// `Start` is `Player.start()`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuAudioDecision {
    StopAndRewind {
        track: TrackId,
    },
    Level {
        track: TrackId,
        level: i32,
    },
    /// `looping` is the modern [`SinkOp::Start::repeat`] flag. The reference
    /// side is always `false`: MMAPI's default loop count is one playthrough
    /// and no recovered call site calls `setLoopCount`, which
    /// [`the_recovered_start_cannot_loop`] proves against the named Java
    /// specification rather than assuming.
    Start {
        track: TrackId,
        looping: bool,
    },
}

impl std::fmt::Display for MenuAudioDecision {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MenuAudioDecision::StopAndRewind { track } => {
                write!(formatter, "stop+rewind player {}", track.index())
            }
            MenuAudioDecision::Level { track, level } => {
                write!(formatter, "level {level} on player {}", track.index())
            }
            MenuAudioDecision::Start { track, looping } => write!(
                formatter,
                "start player {}{}",
                track.index(),
                if *looping { " looping" } else { "" }
            ),
        }
    }
}

/// The screen both sides must stand on at the end of a route step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waypoint {
    /// The first-boot ENABLE_SOUND confirmation.
    SoundConfirm,
    MainMenu,
    Settings,
}

/// One step of the compared route: the input, where it lands, and every
/// audio decision it produced.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub label: &'static str,
    pub waypoint: Waypoint,
    pub decisions: Vec<MenuAudioDecision>,
}

/// A whole route's decision trace.
#[derive(Debug, Clone, PartialEq)]
pub struct MenuAudioTrace {
    pub steps: Vec<Step>,
}

impl MenuAudioTrace {
    /// A readable rendering for a failing assertion, one line per step.
    pub fn render(&self) -> String {
        let mut out = String::new();
        for step in &self.steps {
            out.push_str(&format!("{} [{:?}]\n", step.label, step.waypoint));
            if step.decisions.is_empty() {
                out.push_str("    (nothing)\n");
            }
            for decision in &step.decisions {
                out.push_str(&format!("    {decision}\n"));
            }
        }
        out
    }

    /// The steps whose decisions differ, as `(label, reference, candidate)`.
    pub fn differences(&self, other: &MenuAudioTrace) -> Vec<(&'static str, String, String)> {
        assert_eq!(
            self.steps.len(),
            other.steps.len(),
            "the two routes have different lengths"
        );
        self.steps
            .iter()
            .zip(&other.steps)
            .filter(|(mine, theirs)| mine.decisions != theirs.decisions)
            .map(|(mine, theirs)| {
                assert_eq!(mine.label, theirs.label, "the routes stepped differently");
                let render = |decisions: &[MenuAudioDecision]| {
                    if decisions.is_empty() {
                        "nothing".to_owned()
                    } else {
                        decisions
                            .iter()
                            .map(MenuAudioDecision::to_string)
                            .collect::<Vec<_>>()
                            .join(", ")
                    }
                };
                (
                    mine.label,
                    render(&mine.decisions),
                    render(&theirs.decisions),
                )
            })
            .collect()
    }
}

/// The route both sides walk, as labels. Step zero is the alignment point
/// (both sides sit on the silent boot confirmation), so it carries no input.
pub const ROUTE: [&str; 5] = [
    "boot to the sound confirmation",
    "answer the sound confirmation with yes",
    "select the settings row",
    "open the settings screen",
    "leave the settings screen",
];

/// The recovered player index the whole route uses.
fn track_for_player(player: u32) -> TrackId {
    TrackId::ALL
        .into_iter()
        .find(|track| track.index() as u32 == player)
        .unwrap_or_else(|| panic!("player {player} is outside the recovered six-track array"))
}

/// Translates the reference's MMAPI backend events into decisions.
///
/// The `Stopped`/`Rewound` pair is one `AudioManager.stop()` and is folded
/// back into one decision; an unpaired half would mean the reference's stop
/// is no longer the recovered `stop()` + `setMediaTime(0)`, so it is a
/// failure rather than a tolerated shape.
pub fn reference_decisions(events: &[AudioEvent]) -> Vec<MenuAudioDecision> {
    let mut decisions = Vec::new();
    let mut index = 0;
    while index < events.len() {
        match &events[index] {
            AudioEvent::Stopped(player) => {
                assert_eq!(
                    events.get(index + 1),
                    Some(&AudioEvent::Rewound(*player)),
                    "AudioManager.stop() no longer rewinds the player it stopped"
                );
                decisions.push(MenuAudioDecision::StopAndRewind {
                    track: track_for_player(*player),
                });
                index += 2;
            }
            AudioEvent::Rewound(player) => {
                panic!("player {player} was rewound without being stopped")
            }
            AudioEvent::Volume { player, level } => {
                decisions.push(MenuAudioDecision::Level {
                    track: track_for_player(*player),
                    level: *level,
                });
                index += 1;
            }
            AudioEvent::Started(player) => {
                decisions.push(MenuAudioDecision::Start {
                    track: track_for_player(*player),
                    // `Player.start()` with no `setLoopCount`; see the enum.
                    looping: false,
                });
                index += 1;
            }
            AudioEvent::Created { player, path, .. } => panic!(
                "player {player} ({path}) was created after the alignment point; \
                 the boot cut is wrong"
            ),
        }
    }
    decisions
}

/// The strict transliteration walked through the route on a virtual clock.
pub struct ReferenceRun {
    pub session: Session,
    pub trace: MenuAudioTrace,
    _cleanup: Cleanup,
}

/// The MMAPI level a modern linear gain stands for (`gain_for_level`
/// inverted); the recovered levels are the only two values it ever sees.
fn level_for_gain(gain: f32) -> i32 {
    (gain * 100.0).round() as i32
}

fn reference_waypoint(session: &Session) -> Waypoint {
    match session.active_screen() {
        Some(ScreenRef::ConfirmationDialog) => Waypoint::SoundConfirm,
        Some(ScreenRef::MainMenu) => Waypoint::MainMenu,
        Some(ScreenRef::Settings) => Waypoint::Settings,
        other => panic!("the route left the compared screens at {other:?}"),
    }
}

/// Drives the reference from a cold boot to the main menu, into the settings
/// screen, and back out, capturing the decision trace.
///
/// Returns `None` when `_originals/` is not present, exactly as the gameplay
/// oracle's [`crate::boot_reference`] does.
pub fn reference_menu_route(label: &str) -> Option<ReferenceRun> {
    let path = jar_path();
    if !path.exists() {
        return None;
    }
    let directory = scratch(label);
    let cleanup = Cleanup(directory.clone());
    let mut session =
        Session::open_with_storage(&path, N70_CANVAS, &directory).expect("the archive opens");
    session.use_virtual_clock(0);
    session.frame();
    session.frame();
    session.advance_clock(stalker_game_xlat::loading_screen::MINIMUM_SPLASH_MILLIS + 1);
    session.frame();
    assert_eq!(
        session.active_screen(),
        Some(ScreenRef::ConfirmationDialog),
        "the recovered boot asks the ENABLE_SOUND confirmation"
    );

    // The alignment point. Everything the reference has emitted so far is
    // `initializePlayers` building the six-entry `Player[]`: six
    // `Manager.createPlayer` calls and the constructor-time `setLevel(80)`
    // beside each. The modern host builds no players ahead of time, so those
    // are not decisions and are cut here — and the cut is only honest if
    // nothing has *sounded* yet, which is asserted rather than assumed.
    let boot = session.audio_events().to_vec();
    assert!(
        boot.iter().all(|event| matches!(
            event,
            AudioEvent::Created { .. } | AudioEvent::Volume { .. }
        )),
        "something sounded before the alignment point: {boot:?}"
    );
    let mut cursor = boot.len();
    let mut steps = vec![Step {
        label: ROUTE[0],
        waypoint: reference_waypoint(&session),
        decisions: Vec::new(),
    }];
    let capture = |session: &Session, label: &'static str, cursor: &mut usize| Step {
        label,
        waypoint: reference_waypoint(session),
        decisions: {
            let decisions = reference_decisions(&session.audio_events()[*cursor..]);
            *cursor = session.audio_events().len();
            decisions
        },
    };

    // The right soft key answers "yes": `ConfirmationDialog.keyPressed`'s
    // primary arm for ENABLE_SOUND, whose destination tables land on the
    // main menu with `MainMenuContext.SHOW_WITH_MUSIC`.
    session.set_key(HostKey::Escape, true);
    session.set_key(HostKey::Escape, false);
    steps.push(capture(&session, ROUTE[1], &mut cursor));
    session.frame();
    assert!(
        session.audio_events().len() == cursor,
        "a plain main-menu paint decided something"
    );

    // One row right of NEW GAME is SETTINGS, then fire opens it.
    session.set_key(HostKey::Right, true);
    session.set_key(HostKey::Right, false);
    steps.push(capture(&session, ROUTE[2], &mut cursor));
    session.frame();
    session.set_key(HostKey::Enter, true);
    session.set_key(HostKey::Enter, false);
    steps.push(capture(&session, ROUTE[3], &mut cursor));
    session.frame();
    assert!(
        session.audio_events().len() == cursor,
        "opening the settings screen decided something"
    );

    // The left soft key is `SettingsScreen.keyPressed`'s `i == 4` arm:
    // `showScreen(loadingScreen, LoadingContext.SAVE_SETTINGS)`. That screen
    // is a real interstitial — its TEXT_LOADING render is what runs
    // `saveSettings()` and then shows the return screen — so the route needs
    // the paint that completes it before the menu is back.
    session.set_key(HostKey::Backspace, true);
    session.set_key(HostKey::Backspace, false);
    assert_eq!(
        session.active_screen(),
        Some(ScreenRef::Loading),
        "the settings back key routes through LoadingScreen"
    );
    let mut frames = 0;
    while session.active_screen() != Some(ScreenRef::MainMenu) {
        session.frame();
        frames += 1;
        assert!(frames < 8, "the SAVE_SETTINGS interstitial never returned");
    }
    steps.push(capture(&session, ROUTE[4], &mut cursor));

    Some(ReferenceRun {
        session,
        trace: MenuAudioTrace { steps },
        _cleanup: cleanup,
    })
}

/// The modern host chrome plus the shared [`AudioDirector`], driven with the
/// same call order both real hosts use.
pub struct CandidateRun {
    pub chrome: PlayChrome,
    pub director: AudioDirector,
    dialogue: DialogueChromeState,
    /// The candidate-side mirror of `AudioManager.activePlayerIndex`: set by
    /// every start, and — unlike [`AudioDirector::active`] — never cleared by
    /// a stop, because the recovered field is not cleared either.
    latched: Option<TrackId>,
    steps: Vec<Step>,
}

fn candidate_waypoint(chrome: &PlayChrome) -> Waypoint {
    match &chrome.screen {
        ChromeScreen::SoundConfirm => Waypoint::SoundConfirm,
        ChromeScreen::MainMenu(_) => Waypoint::MainMenu,
        ChromeScreen::Settings(_) => Waypoint::Settings,
        other => panic!("the route left the compared screens at {other:?}"),
    }
}

impl CandidateRun {
    /// Opens the modern flow on the same boot screen the reference reaches,
    /// with the recovered sound and vibration settings both enabled.
    pub fn open(continuous_menu_music: bool) -> Self {
        let mut chrome = PlayChrome::new();
        chrome.set_settings(true, true, true, false, true, false);
        let mut director = AudioDirector::default();
        director.continuous_menu_music = continuous_menu_music;
        // `PlayApp::set_settings`: the host seeds the director's gates from
        // the persisted record before the first frame.
        let mut ops = Vec::new();
        director.apply_settings(true, true, &mut ops);
        assert!(ops.is_empty(), "seeding enabled settings decided something");
        let mut run = Self {
            chrome,
            director,
            dialogue: DialogueChromeState::default(),
            latched: None,
            steps: Vec::new(),
        };
        let waypoint = candidate_waypoint(&run.chrome);
        run.steps.push(Step {
            label: ROUTE[0],
            waypoint,
            decisions: Vec::new(),
        });
        run
    }

    /// Translates one batch of sink operations into decisions.
    fn decisions(&mut self, ops: &[SinkOp]) -> Vec<MenuAudioDecision> {
        let mut decisions = Vec::new();
        for op in ops {
            match op {
                // `AudioManager.stop()` indexes `players[activePlayerIndex]`
                // unguarded inside its own catch, so while the boot -1
                // sentinel stands the call reaches no device at all.
                SinkOp::StopActive => {
                    if let Some(track) = self.latched {
                        decisions.push(MenuAudioDecision::StopAndRewind { track });
                    }
                }
                SinkOp::Start {
                    track,
                    gain,
                    repeat,
                } => {
                    decisions.push(MenuAudioDecision::Level {
                        track: *track,
                        level: level_for_gain(*gain),
                    });
                    decisions.push(MenuAudioDecision::Start {
                        track: *track,
                        looping: *repeat,
                    });
                    self.latched = Some(*track);
                }
                SinkOp::StartMenuEasterEgg { .. } => {
                    panic!("the recovered menu route triggered the modern hidden track")
                }
                SinkOp::StartDeathMusic { .. } | SinkOp::StopDeathMusic => {
                    panic!("the recovered menu route changed the modern first-camp track")
                }
                SinkOp::StartZoneBuzz { .. }
                | SinkOp::StopHazardAudio
                | SinkOp::StartGeigerClick { .. } => {
                    panic!("the recovered menu route changed the modern hazard layer")
                }
                SinkOp::StartEffect { .. } => {
                    panic!("the recovered menu route emitted a gameplay effect overlay")
                }
                SinkOp::Vibrate { millis } => {
                    panic!("the menu route asked for a {millis} ms vibration")
                }
            }
        }
        decisions
    }

    /// One chrome input, routed exactly as `PlayApp::chrome_input` does:
    /// the flow handles the key, the settings actions reach the director,
    /// and the screen edge is observed afterwards.
    pub fn input(&mut self, input: ChromeInput, label: &'static str) {
        let mut ops = Vec::new();
        // `pack` and `snapshot` are `None`: the menu route needs neither the
        // recovered font metrics (only the Help/About scroll does) nor a
        // loaded session (only the list and exchange screens do). The hosts'
        // `Canvas.serviceRepaints()` step is skipped for the same reason —
        // there is nothing to paint into — and it changes nothing here: the
        // ordering it protects is `ItemCarousel.context`, which only the
        // equipment screen assigns, and no screen on this route reads it.
        let actions = self
            .chrome
            .handle_input(input, None, None, &mut self.dialogue, 0);
        for action in actions {
            match action {
                // The language rides along with the recovered two settings but
                // is not an audio decision, so this route ignores it: the
                // menu music is the same track in every language.
                ChromeAction::ApplySettings {
                    sound, vibration, ..
                }
                | ChromeAction::PersistSettings {
                    sound, vibration, ..
                } => self.director.apply_settings(sound, vibration, &mut ops),
                other => panic!("the menu route produced {other:?}"),
            }
        }
        self.director
            .observe_screen(self.chrome.screen.audio_kind(), &mut ops);
        let decisions = self.decisions(&ops);
        let waypoint = candidate_waypoint(&self.chrome);
        self.steps.push(Step {
            label,
            waypoint,
            decisions,
        });
    }

    /// One host frame's screen observation (`PlayApp::advance`'s edge call),
    /// which must decide nothing when the screen has not changed.
    pub fn frame(&mut self) {
        let mut ops = Vec::new();
        self.director
            .observe_screen(self.chrome.screen.audio_kind(), &mut ops);
        let decisions = self.decisions(&ops);
        assert!(
            decisions.is_empty(),
            "a plain frame on the same screen decided {decisions:?}"
        );
    }

    pub fn trace(self) -> MenuAudioTrace {
        MenuAudioTrace { steps: self.steps }
    }
}

/// Drives the modern chrome through the same route the reference walks.
pub fn candidate_menu_route(continuous_menu_music: bool) -> MenuAudioTrace {
    let mut run = CandidateRun::open(continuous_menu_music);
    assert_eq!(run.chrome.screen.audio_kind(), ScreenKind::SoundConfirm);
    run.frame();
    // "Yes" on the ENABLE_SOUND confirmation.
    run.input(ChromeInput::SoftRight, ROUTE[1]);
    run.frame();
    // One row right of "New game" is "Settings".
    run.input(ChromeInput::Right, ROUTE[2]);
    run.frame();
    run.input(ChromeInput::Fire, ROUTE[3]);
    run.frame();
    // The recovered SAVE_SETTINGS back key.
    run.input(ChromeInput::SoftLeft, ROUTE[4]);
    run.trace()
}

/// Proves the reference's `looping: false` rather than assuming it.
///
/// [`MenuAudioDecision::Start`] carries a loop flag because the modern side
/// has one; the reference side is translated as never looping. MMAPI's
/// default loop count is a single playthrough, so that holds exactly as long
/// as no recovered call site calls `setLoopCount` — which this reads out of
/// the named Java specification, the reviewed authority for behavior.
pub fn the_recovered_start_cannot_loop() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../java/src/main/java");
    let mut checked = 0;
    let mut pending = vec![root.clone()];
    while let Some(directory) = pending.pop() {
        for entry in std::fs::read_dir(&directory).expect("the named Java tree is checked in") {
            let path = entry.expect("a readable directory entry").path();
            if path.is_dir() {
                pending.push(path);
                continue;
            }
            if path.extension().and_then(|extension| extension.to_str()) != Some("java") {
                continue;
            }
            let source = std::fs::read_to_string(&path).expect("a readable Java source");
            assert!(
                !source.contains("setLoopCount"),
                "{} calls setLoopCount; the reference can loop after all",
                path.display()
            );
            checked += 1;
        }
    }
    assert!(
        checked > 50,
        "only {checked} Java sources were scanned under {}; the check is stale",
        root.display()
    );
}
