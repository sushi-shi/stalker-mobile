//! The menu-audio decision oracle: the modern host's menu-music decisions
//! against the strict transliteration's live MMAPI trace, over the route
//! main menu -> settings -> main menu.
//!
//! Why this exists beside `n70_gameplay_oracle.rs`: that harness drives the
//! modern `GameSession`, and the menu track is not an engine decision at
//! all. The recovered trigger is `MainMenuScreen.activate` under
//! `MainMenuContext.SHOW_WITH_MUSIC`, reached here through
//! `SettingsScreen.keyPressed`'s `i == 4` arm ->
//! `LoadingScreen`/`LoadingContext.SAVE_SETTINGS` -> the return tables. The
//! modern game reproduces that in `AudioDirector::observe_screen`, which the
//! engine oracle never touches, so the whole main-menu route had no oracle
//! over it until this one.
//!
//! **This compares decisions, never waveforms.** See the module note on
//! `stalker_gameplay_oracle::menu_audio` for why: the reference synthesizes
//! `/0.mid` with whatever `timidity` patch set the machine has, no surviving
//! build ships a synthesizer, and so a PCM comparison would fail on a
//! different soundfont and pass on a wrong melody. The absence of an audio
//! comparison below is a stated limit, not an oversight.

use stalker_audio::tracks::{gain_for_level, TrackId, MENU_MUSIC_LEVEL, NORMAL_LEVEL};
use stalker_gameplay_oracle::menu_audio::{
    candidate_menu_route, reference_menu_route, the_recovered_start_cannot_loop, MenuAudioDecision,
    Waypoint,
};

/// The recovered volume every menu start writes: `setLevel(80)`, which the
/// modern side carries as the linear gain 0.8.
const MENU_LEVEL: i32 = NORMAL_LEVEL;

fn level(track: TrackId, level: i32) -> MenuAudioDecision {
    MenuAudioDecision::Level { track, level }
}

fn start(track: TrackId, looping: bool) -> MenuAudioDecision {
    MenuAudioDecision::Start { track, looping }
}

fn stop_and_rewind(track: TrackId) -> MenuAudioDecision {
    MenuAudioDecision::StopAndRewind { track }
}

/// The modern sink's level 60 is a reviewed output-balance policy, not a
/// different MMAPI decision. Lift it back to the recovered level only while
/// comparing the structural route; separate assertions below pin both raw
/// values so this normalization cannot hide another change.
fn normalize_host_menu_gain(
    mut trace: stalker_gameplay_oracle::menu_audio::MenuAudioTrace,
) -> stalker_gameplay_oracle::menu_audio::MenuAudioTrace {
    for decision in trace.steps.iter_mut().flat_map(|step| &mut step.decisions) {
        if let MenuAudioDecision::Level { track, level } = decision {
            if *track == TrackId::MenuMusic && *level == MENU_MUSIC_LEVEL {
                *level = MENU_LEVEL;
            }
        }
    }
    trace
}

/// With the looping modernization cleared, every structural decision on the
/// route agrees with the reference. The reviewed host-only menu balance is
/// normalized at the comparison boundary and pinned independently.
#[test]
fn the_recovered_menu_route_decides_exactly_what_the_reference_decides() {
    the_recovered_start_cannot_loop();
    let Some(reference) = reference_menu_route("menu-audio-recovered") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    let candidate = candidate_menu_route(false);

    // The route itself must be the same route: both sides step through the
    // same screens in the same order, or the traces are not comparable.
    let reference_waypoints: Vec<Waypoint> = reference
        .trace
        .steps
        .iter()
        .map(|step| step.waypoint)
        .collect();
    let candidate_waypoints: Vec<Waypoint> =
        candidate.steps.iter().map(|step| step.waypoint).collect();
    assert_eq!(
        reference_waypoints,
        vec![
            Waypoint::SoundConfirm,
            Waypoint::MainMenu,
            Waypoint::MainMenu,
            Waypoint::Settings,
            Waypoint::MainMenu,
        ],
        "the reference did not walk the intended route"
    );
    assert_eq!(
        candidate_waypoints, reference_waypoints,
        "the two sides walked different screen routes"
    );

    assert_eq!(
        normalize_host_menu_gain(candidate.clone()),
        reference.trace,
        "the normalized menu-audio decision traces diverged\n\
         --- reference (transliteration) ---\n{}\
         --- candidate (AudioDirector) ---\n{}",
        reference.trace.render(),
        candidate.render(),
    );

    // And the trace is the recovered one, spelled out, so that "they agree"
    // cannot be satisfied by both sides deciding nothing.
    let expected = vec![
        Vec::new(),
        // `MainMenuContext.SHOW_WITH_MUSIC` -> `AudioManager.play(0)`.
        // `stop()` reaches no device: `activePlayerIndex` still holds the
        // boot -1 sentinel.
        vec![
            level(TrackId::MenuMusic, MENU_LEVEL),
            start(TrackId::MenuMusic, false),
        ],
        Vec::new(),
        Vec::new(),
        // The SAVE_SETTINGS return: `play(0)` again, and this time `stop()`
        // finds track 0 latched, so the music is cut and rewound mid-phrase.
        vec![
            stop_and_rewind(TrackId::MenuMusic),
            level(TrackId::MenuMusic, MENU_LEVEL),
            start(TrackId::MenuMusic, false),
        ],
    ];
    let actual: Vec<Vec<MenuAudioDecision>> = reference
        .trace
        .steps
        .iter()
        .map(|step| step.decisions.clone())
        .collect();
    assert_eq!(
        actual,
        expected,
        "the recovered route is no longer the recovered route\n{}",
        reference.trace.render()
    );

    // The volume bridge, pinned in both directions: the reference writes the
    // MMAPI level and the modern side carries the linear gain.
    assert_eq!(MENU_LEVEL, 80);
    assert_eq!(gain_for_level(MENU_LEVEL), 0.8);
    assert_eq!(MENU_MUSIC_LEVEL, 60);
    assert_eq!(gain_for_level(MENU_MUSIC_LEVEL), 0.6);
    assert_eq!(
        candidate
            .steps
            .iter()
            .flat_map(|step| &step.decisions)
            .filter(|decision| matches!(
                decision,
                MenuAudioDecision::Level {
                    track: TrackId::MenuMusic,
                    level: MENU_MUSIC_LEVEL
                }
            ))
            .count(),
        2,
        "both non-looping menu starts must carry the reviewed host balance"
    );
}

/// With the modernization set — the shipped default — the trace differs in
/// exactly three documented policies on two route edges and in no other.
///
/// The synthesized menu track uses the reviewed host level 60, loops, and a
/// re-entry into the menu leaves it sounding instead of rewinding it.
#[test]
fn the_modernization_changes_only_the_documented_two_edges() {
    let Some(reference) = reference_menu_route("menu-audio-modern") else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    let modern = candidate_menu_route(true);
    let differences = reference.trace.differences(&modern);

    let rendered: Vec<(&str, String, String)> = differences
        .iter()
        .map(|(label, reference, candidate)| (*label, reference.clone(), candidate.clone()))
        .collect();
    assert_eq!(
        rendered,
        vec![
            (
                "answer the sound confirmation with yes",
                "level 80 on player 0, start player 0".to_owned(),
                "level 60 on player 0, start player 0 looping".to_owned(),
            ),
            (
                "leave the settings screen",
                "stop+rewind player 0, level 80 on player 0, start player 0".to_owned(),
                "nothing".to_owned(),
            ),
        ],
        "the modernization moved something the divergence note does not claim\n\
         --- reference ---\n{}\
         --- modern ---\n{}",
        reference.trace.render(),
        modern.render(),
    );

    // The same statement as an invariant rather than a transcript: the only
    // start is the first one, it loops, and the return edge is silent.
    let starts: usize = modern
        .steps
        .iter()
        .flat_map(|step| &step.decisions)
        .filter(|decision| matches!(decision, MenuAudioDecision::Start { .. }))
        .count();
    assert_eq!(starts, 1, "the modernized menu restarted the track");
    assert!(
        modern
            .steps
            .iter()
            .flat_map(|step| &step.decisions)
            .all(|decision| !matches!(decision, MenuAudioDecision::StopAndRewind { .. })),
        "the modernized route still rewinds the menu track"
    );
    assert!(modern
        .steps
        .iter()
        .flat_map(|step| &step.decisions)
        .any(|decision| *decision == start(TrackId::MenuMusic, true)));
}
