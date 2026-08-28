//! What the host draws when the campaign changes *level*.
//!
//! Sections and levels look alike from the outside — both are "you walk and
//! the world changes" — but the host handles them by opposite means. A
//! section transition re-scopes the resident scene by range and needs no
//! reload. A level transition happens inside `GameSession::advance`
//! (`perform_location_load` rebuilds the session's `LevelWorld`) and leaves
//! the host holding geometry for a level the campaign has left.
//!
//! Nothing about that is visible in a frame's own numbers. Every level
//! numbers its sections from zero, so a stale partition table answers
//! confidently for "section 0" of a level it is not holding, and the host
//! draws l0s0 while the player is standing in l1s0. So the assertions here
//! are about what a viewer would recognize — which models the room places,
//! where they stand, and how many primitives the pass draws — and a
//! regression has to name the level it drew instead.
//!
//! No GPU: what is asserted is the composition the renderer would upload,
//! reached through the same `load_game` / `NativePlay` / `assemble_live_level`
//! calls the `--play` host uses.

use std::path::PathBuf;
use std::sync::Arc;

use stalker_desktop::{assemble_live_level, import_content, load_game, load_game_with, NativePlay};
use stalker_engine::{GameEvent, InputCommand};
use stalker_present::driver::ResidentLevel;
use stalker_present::screens::ChromeInput;
use stalker_scene::Bounds;

/// `MapLocation` item 100: the recovered map unlock, the one thing a fresh
/// l0 campaign is missing before it can travel anywhere.
const MAP_UNLOCK_ITEM: stalker_engine::items::ItemId = stalker_engine::items::ItemId(100);

/// Resident primitive slots in each section, including the hidden blood-marker
/// and muzzle-flash sprites. The browser gate reads the same two numbers out of
/// the live viewer, so "which level is on screen" has one answer on both
/// surfaces.
const L0S0_PRIMITIVES: usize = 61;
const L1S0_PRIMITIVES: usize = 84;

fn jar_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_originals/nokia-n70_ru.jar")
}

/// The live `--play` host without its window: the driver, and the resident
/// composition the GPU renderer would be built from. `reloads` counts the
/// re-assemblies, so a test can tell "it was right all along" apart from "it
/// noticed and reloaded".
struct Host {
    content: Arc<stalker_content::ContentDatabase>,
    play: NativePlay,
    bundle: stalker_present::LevelRenderBundle,
    assembled: stalker_scene::compose::AssembledLevelScene<stalker_desktop::TextureHandle>,
    now_ms: u64,
    reloads: usize,
}

impl Host {
    fn open(content: &Arc<stalker_content::ContentDatabase>, level: &str) -> Self {
        // These gates are about what arriving somewhere draws. The shipped
        // ambushes would interrupt the journey on the way — which is what they
        // are for — so this host travels the recovered straight line.
        let loaded = load_game_with(
            content,
            level,
            stalker_engine::GameConfig {
                random_encounters: false,
                ..stalker_engine::GameConfig::default()
            },
        )
        .expect("the level opens as a live game");
        let config = stalker_engine::GameConfig {
            random_encounters: false,
            ..stalker_engine::GameConfig::default()
        };
        let mut play = NativePlay::new(
            Arc::clone(content),
            level,
            ResidentLevel::of_bundle(&loaded.bundle),
            &loaded.assembled,
            loaded.session,
            None,
        )
        .expect("play driver");
        play.set_new_game_config(config);
        Self {
            content: Arc::clone(content),
            play,
            bundle: loaded.bundle,
            assembled: loaded.assembled,
            now_ms: 0,
            reloads: 0,
        }
    }

    /// One host frame, including the re-assembly the `--play` host performs
    /// when the driver reports the campaign arrived in another level. The
    /// windowed host additionally rebuilds its `LevelSceneRenderer` from
    /// exactly this assembly; that upload is the only part not exercised
    /// here.
    fn step(&mut self, commands: Vec<InputCommand>) {
        self.now_ms += 100;
        let wall = self.now_ms as i64;
        self.play
            .advance(self.now_ms, commands, wall)
            .expect("the frame advances");
        if self.play.take_level_reload().is_some() {
            let (bundle, assembled, _warnings) =
                assemble_live_level(&self.content, &self.play.session)
                    .expect("the arrived level assembles");
            let presenter = self.play.presenter_for(&assembled);
            self.play.adopt_level(
                ResidentLevel::of_bundle(&bundle),
                presenter,
                assembled.interactive_character_bounds(),
            );
            self.bundle = bundle;
            self.assembled = assembled;
            self.reloads += 1;
        }
    }

    fn chrome_input(&mut self, input: ChromeInput) {
        let mut pending = Vec::new();
        let wall = self.now_ms as i64;
        self.play
            .chrome_input(input, &mut pending, wall)
            .expect("chrome input");
        self.step(pending);
    }

    /// Through the recovered boot — the first-boot sound confirmation, the
    /// main menu, a new campaign, the opening narrative — into gameplay.
    fn boot_into_play(&mut self) {
        self.step(Vec::new());
        assert_eq!(self.play.screen_name(), "sound_confirm");
        self.chrome_input(ChromeInput::SoftRight);
        assert_eq!(self.play.screen_name(), "main_menu");
        self.chrome_input(ChromeInput::Fire);
        assert_eq!(self.play.screen_name(), "narrative");
        self.chrome_input(ChromeInput::SoftRight);
        assert_eq!(self.play.screen_name(), "playing");
        self.step(Vec::new());
    }

    fn section_index(&self) -> usize {
        self.play
            .session
            .gameplay()
            .map(|gameplay| gameplay.current_section)
            .unwrap_or(0)
    }

    /// The level the *campaign* is playing, straight off the session's own
    /// `LevelWorld` — deliberately a different question from
    /// `NativePlay::resident_level`, which is what the host has uploaded.
    fn live_level(&self) -> String {
        self.play
            .session
            .level_world()
            .map(|world| world.level_id().as_str().to_owned())
            .unwrap_or_default()
    }

    /// What the host would actually draw for the campaign's current section:
    /// the resident placement table answering the live section index. This is
    /// the room the renderer scopes to and the camera is framed against.
    fn drawn_room(&self) -> Room {
        room_of(&self.bundle, self.section_index())
    }

    /// The resident partition slot's assembled extents — what the camera is
    /// framed against. Weak on its own (every outdoor room's bounds are the
    /// sky dome's), so it corroborates [`Self::drawn_room`] rather than
    /// standing in for it.
    fn drawn_section_bounds(&self) -> Bounds {
        self.assembled
            .partitions
            .section(self.section_index())
            .map(|partition| partition.bounds)
            .expect("the resident table answers for the live section index")
    }

    /// How many resident primitive slots the section-scoped pass owns. The
    /// browser gate reads the same number back out of the live
    /// viewer (`Viewer::level_section_primitive_count`), so both surfaces are
    /// pinned to one measurement of the recovered content.
    fn drawn_primitive_count(&self) -> usize {
        self.assembled
            .partitions
            .section(self.section_index())
            .map(|partition| partition.primitive_range.len())
            .expect("the resident table answers for the live section index")
    }

    fn drew(&self) -> String {
        format!(
            "{} section {}: {} ({} primitives)",
            self.play.resident_level().as_str(),
            self.section_index(),
            self.drawn_room(),
            self.drawn_primitive_count(),
        )
    }
}

/// One room named the way a viewer would recognize it: how many objects it
/// places, which models they are, and where they stand.
///
/// Extents come from the recovered placement translations, not from the
/// assembled scene bounds — the bounds of any outdoor room are its sky
/// dome's, and l0's and l1's domes agree to within a unit. The placements do
/// not: they are the map.
#[derive(Debug, PartialEq)]
struct Room {
    placements: usize,
    models: Vec<String>,
    x_span: (i32, i32),
    z_span: (i32, i32),
}

impl std::fmt::Display for Room {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "{} placements of {:?} spanning x[{}, {}] z[{}, {}]",
            self.placements,
            self.models,
            self.x_span.0,
            self.x_span.1,
            self.z_span.0,
            self.z_span.1,
        )
    }
}

fn room_of(bundle: &stalker_present::LevelRenderBundle, section: usize) -> Room {
    let source = bundle
        .manifest
        .sections
        .iter()
        .find(|candidate| candidate.index == section)
        .expect("the recovered section is present");
    let mut models: Vec<String> = source
        .instances
        .iter()
        .map(|instance| instance.model.name.clone())
        .filter(|name| !name.is_empty())
        .collect();
    models.sort();
    models.dedup();
    let translations: Vec<[f32; 3]> = source
        .instances
        .iter()
        .filter_map(|instance| instance.transform.as_ref())
        .map(|transform| transform.translation)
        .collect();
    let span = |axis: usize| {
        translations
            .iter()
            .fold((0, 0), |(low, high), translation| {
                let value = translation[axis].round() as i32;
                (low.min(value), high.max(value))
            })
    };
    Room {
        placements: source.instances.len(),
        models,
        x_span: span(0),
        z_span: span(2),
    }
}

/// One level's room as an independent load of that level recovers it. This is
/// the reference a live arrival has to match: the same level opened directly,
/// through the same shared construction.
fn recovered_room(
    content: &Arc<stalker_content::ContentDatabase>,
    level: &str,
    section: usize,
) -> Room {
    room_of(
        &load_game(content, level).expect("the level opens").bundle,
        section,
    )
}

fn same_bounds(left: &Bounds, right: &Bounds) -> bool {
    left.minimum == right.minimum && left.maximum == right.maximum
}

/// Travelling from l0 to the stalker camp draws the camp, not the swamp.
///
/// The route is the recovered one: the map unlock, the right soft key's map
/// arm, LEFT onto the camp (a repeatable location, always available), and
/// confirm. The journey then rides the wall clock to `LOAD_LOCATION`, which
/// rebuilds the session's level under the host.
#[test]
fn arriving_in_l1s0_draws_l1s0_and_not_l0s0() {
    if !jar_path().exists() {
        return; // resources not fetched; see `just bootstrap`
    }
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();

    // The two rooms this test tells apart, by what they place and where.
    let l0s0 = recovered_room(&content, "levels/l0", 0);
    let l1s0 = recovered_room(&content, "levels/l1", 0);
    assert_ne!(
        l0s0, l1s0,
        "l0s0 and l1s0 must be distinguishable for this test to mean anything"
    );

    let mut host = Host::open(&content, "levels/l0");
    host.boot_into_play();
    assert_eq!(host.live_level(), "levels/l0");
    assert_eq!(host.section_index(), 0);
    assert_eq!(
        host.drawn_room(),
        l0s0,
        "a fresh campaign draws l0s0; it drew {}",
        host.drew()
    );
    assert_eq!(
        host.drawn_primitive_count(),
        L0S0_PRIMITIVES,
        "l0s0's recovered primitive count"
    );

    // The recovered map unlock, then the right soft key's map arm.
    host.play
        .session
        .give_item(MAP_UNLOCK_ITEM)
        .expect("the map unlock is granted");
    host.chrome_input(ChromeInput::SoftRight);
    assert_eq!(
        host.play
            .session
            .gameplay()
            .map(|gameplay| gameplay.mode)
            .unwrap(),
        stalker_engine::PlayMode::WorldMap,
        "the map arm opened the world map"
    );
    // LEFT walks the availability table onto the camp; confirm starts the
    // journey. The camp is repeatable, so it is available from the first
    // frame of a fresh campaign.
    host.chrome_input(ChromeInput::Left);
    host.chrome_input(ChromeInput::Fire);

    // Ride the recovered wall-clock journey to arrival.
    for _ in 0..600 {
        if host.play.screen_name() == "playing" && host.live_level() == "levels/l1" {
            break;
        }
        host.step(Vec::new());
    }
    assert!(
        host.play
            .events
            .iter()
            .any(|event| matches!(event, GameEvent::LocationLoaded { location: 1 })),
        "the journey never arrived; events were {:?}",
        host.play.events
    );
    assert_eq!(host.live_level(), "levels/l1", "the campaign is in l1");
    assert_eq!(host.section_index(), 0, "the camp's arrival section is s0");

    // The claim. The campaign is standing in l1s0, so the room the host draws
    // for section 0 must be the camp's placements, not the swamp's.
    assert_eq!(
        host.drawn_room(),
        l1s0,
        "standing in l1s0 the host drew {}, but l1s0 is {}",
        host.drew(),
        l1s0,
    );
    assert_ne!(
        host.drawn_room(),
        l0s0,
        "standing in l1s0 the host drew l0s0: {}",
        host.drew()
    );
    assert_eq!(
        host.play.resident_level().as_str(),
        "levels/l1",
        "the host still holds {}",
        host.drew()
    );
    assert_eq!(
        host.drawn_primitive_count(),
        L1S0_PRIMITIVES,
        "l1s0 issues draws for {L1S0_PRIMITIVES} recovered primitives and l0s0 for \
         {L0S0_PRIMITIVES}; the host drew {}",
        host.drew()
    );
    assert!(
        same_bounds(
            &host.drawn_section_bounds(),
            &load_game(&content, "levels/l1")
                .unwrap()
                .assembled
                .partitions
                .section(0)
                .unwrap()
                .bounds
        ),
        "the camera is framed against l1s0's assembled extents"
    );
    assert_eq!(host.reloads, 1, "the arrival cost exactly one re-assembly");

    // And the live frames resume over the new geometry: the driver refuses
    // to hand out a frame while the two disagree, so a frame arriving after
    // the reload is proof the disagreement is closed.
    host.step(Vec::new());
    let frame = host
        .play
        .advance(host.now_ms + 100, Vec::new(), (host.now_ms + 100) as i64)
        .expect("the frame advances")
        .expect("frames resume once the arrived level is resident");
    assert_eq!(frame.section_index, 0);
    let camera_x = frame.camera.position[0].round() as i32;
    assert!(
        camera_x >= l1s0.x_span.0 && camera_x <= l1s0.x_span.1,
        "the l1s0 camera at x {camera_x} must stand among l1s0's placements, \
         which span x[{}, {}]",
        l1s0.x_span.0,
        l1s0.x_span.1,
    );
}

/// The other half of the same rule: a *section* change inside one level must
/// not reload anything. The resident scene already holds every room, and
/// re-uploading on a doorway would undo the whole point of the partition
/// table.
#[test]
fn crossing_into_l0s1_re_scopes_without_reassembling() {
    if !jar_path().exists() {
        return;
    }
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();
    let l0s0 = recovered_room(&content, "levels/l0", 0);
    let l0s1 = recovered_room(&content, "levels/l0", 1);

    let mut host = Host::open(&content, "levels/l0");
    host.boot_into_play();
    assert_eq!(host.drawn_room(), l0s0);

    // Wait out the recovered weapon-switch animation, aim at the recovered
    // connection toward the bandit section, and fire to cross it.
    for _ in 0..20 {
        if !host
            .play
            .session
            .gameplay()
            .unwrap()
            .player
            .switch_animation_active
        {
            break;
        }
        host.step(Vec::new());
    }
    let target_yaw = host
        .play
        .session
        .gameplay()
        .unwrap()
        .connections
        .yaw_degrees[1];
    host.step(vec![InputCommand::Aim {
        yaw_delta: target_yaw,
        pitch_delta: 0.0,
    }]);
    host.step(vec![InputCommand::Fire]);
    for _ in 0..100 {
        if host.section_index() == 1 && host.play.screen_name() == "playing" {
            break;
        }
        host.step(Vec::new());
    }

    assert_eq!(host.section_index(), 1, "the fire press crossed into l0s1");
    assert_eq!(host.live_level(), "levels/l0", "still the same level");
    assert_eq!(
        host.drawn_room(),
        l0s1,
        "l0s1 must be drawn from the level already resident; drew {}",
        host.drew()
    );
    assert_eq!(
        host.reloads, 0,
        "a doorway inside one level must not re-assemble anything"
    );
}
