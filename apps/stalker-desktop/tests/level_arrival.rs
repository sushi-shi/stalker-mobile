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

use stalker_desktop::{
    assemble_live_level, assemble_live_level_with_letov, import_content, load_game, load_game_with,
    NativePlay,
};
use stalker_engine::{GameEvent, InputCommand};
use stalker_present::driver::ResidentLevel;
use stalker_present::screens::ChromeInput;
use stalker_scene::Bounds;

/// `MapLocation` item 100: the recovered map unlock, the one thing a fresh
/// l0 campaign is missing before it can travel anywhere.
const MAP_UNLOCK_ITEM: stalker_engine::items::ItemId = stalker_engine::items::ItemId(100);

/// Resident primitive slots in each section, including the hidden blood-marker
/// sprite. The browser gate reads the same two numbers out of the live viewer,
/// so "which level is on screen" has one answer on both surfaces.
const L0S0_PRIMITIVES: usize = 60;
const L1S0_PRIMITIVES: usize = 83;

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
            let presenter = NativePlay::presenter_for(&assembled);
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

/// The hidden code replaces ordinary `l1s0` with the self-contained
/// `autumn_camp` / `l1s4` scene before assembly. The alternate sky,
/// campfire ring and clear sightline, camera-aligned player body, Makhno's
/// seated frame, and removed weapon components must therefore agree for
/// native and WASM consumers of the shared bundle.
#[test]
fn autumn_camp_is_a_distinct_first_camp_scene_bundle() {
    if !jar_path().exists() {
        return;
    }
    let content = import_content(&std::fs::read(jar_path()).unwrap()).unwrap();
    let ordinary = load_game(&content, "levels/l1").expect("the first camp opens");
    assert!(ordinary.bundle.scene_variant.is_none());
    let (bundle, assembled, _warnings) =
        assemble_live_level_with_letov(&content, &ordinary.session, true)
            .expect("the autumn camp assembles");
    assert_eq!(
        bundle.scene_variant.as_deref(),
        Some(stalker_present::AUTUMN_CAMP_SCENE_ID)
    );
    assert!(ResidentLevel::of_bundle(&bundle).is_autumn_camp());
    let section = bundle
        .manifest
        .sections
        .iter()
        .find(|section| section.index == 0)
        .expect("l1s4 section");
    assert!(section
        .instances
        .iter()
        .any(|instance| instance.model.name == "Sky2_00.z1"));
    assert!(!section
        .instances
        .iter()
        .any(|instance| instance.model.name == "Sky1_00.z1"));
    assert!(bundle
        .assets
        .iter()
        .any(|asset| asset.model == "Sky2_00.z1"));
    assert_eq!(section.ambient_light_color, 0x00ad_9cad);
    assert_eq!(section.ambient_light_intensity, 2.0);
    assert_eq!(section.background_color, 0x0039_2e3d);

    let trigger_codes = &ordinary
        .session
        .gameplay()
        .expect("live first camp")
        .interactive_trigger_codes[0];
    let expected = [
        (1, [1.3, 0.3, 2.7]),
        (4, [2.2, 0.3, 1.1]),
        (5, [4.8, 0.3, 0.7]),
        (6, [2.3, 0.3, 4.9]),
        (7, [5.9, 0.3, 2.5]),
    ];
    let mut staged = 0usize;
    for instance in section
        .instances
        .iter()
        .filter(|instance| instance.object_type == 4 && instance.interactive_index.is_some())
    {
        let code = trigger_codes[instance.interactive_index.expect("interactive owner")];
        let (_, translation) = expected
            .iter()
            .find(|(expected_code, _)| *expected_code == code.0)
            .expect("every l1s4 character has a staged role");
        assert_eq!(
            instance.transform.as_ref().unwrap().translation,
            *translation
        );
        assert!(instance
            .character_components
            .iter()
            .all(|component| component.animation_time_ms == 2_100.0));
        assert!(instance
            .character_components
            .iter()
            .all(|component| component
                .source_user_ids
                .iter()
                .all(|user_id| !(22..=24).contains(user_id))));
        let translation = instance.transform.as_ref().unwrap().translation;
        let fire_distance =
            ((translation[0] - 3.6).powi(2) + (translation[2] - 2.7).powi(2)).sqrt();
        let maximum_fire_distance = if code == stalker_engine::items::TriggerCode(6) {
            2.75
        } else {
            2.5
        };
        assert!(
            fire_distance < maximum_fire_distance,
            "character {code:?} sits close to the fire: {fire_distance}"
        );
        let camera_to_fire = [3.6_f32 - 5.0, 2.7_f32 - 6.0];
        let camera_to_character = [translation[0] - 5.0, translation[2] - 6.0];
        let line_length_squared = camera_to_fire[0].powi(2) + camera_to_fire[1].powi(2);
        let along = ((camera_to_character[0] * camera_to_fire[0]
            + camera_to_character[1] * camera_to_fire[1])
            / line_length_squared)
            .clamp(0.0, 1.0);
        let nearest = [
            5.0 + along * camera_to_fire[0],
            6.0 + along * camera_to_fire[1],
        ];
        let sightline_distance =
            ((translation[0] - nearest[0]).powi(2) + (translation[2] - nearest[1]).powi(2)).sqrt();
        assert!(
            sightline_distance > 1.0,
            "character {code:?} stays clear of the camera-to-fire sightline: {sightline_distance}"
        );
        staged += 1;
    }
    assert_eq!(staged, 5);
    let player_body = section
        .instances
        .iter()
        .find(|instance| instance.object_type == 4 && instance.interactive_index.is_none())
        .expect("camera-aligned seated player body");
    let camera = section
        .viewpoints
        .iter()
        .find(|viewpoint| viewpoint.index == 0)
        .expect("initial first-camp camera")
        .camera;
    let player_translation = player_body.transform.as_ref().unwrap().translation;
    let camera_to_body = [
        player_translation[0] - camera.position[0],
        player_translation[2] - camera.position[2],
    ];
    let body_distance = (camera_to_body[0].powi(2) + camera_to_body[1].powi(2)).sqrt();
    assert!(
        body_distance < 0.001,
        "the seated proxy must be directly underneath the camera"
    );
    let expected_orientation =
        glam::Quat::from_rotation_y((camera.yaw_degrees + 180.0).to_radians());
    let player_orientation =
        glam::Quat::from_array(player_body.transform.as_ref().unwrap().orientation);
    assert!(player_orientation.dot(expected_orientation).abs() > 0.9999);
    assert_eq!(player_translation[1], 0.3, "the proxy stays on the ground");
    assert!(player_body
        .character_components
        .iter()
        .all(|component| component.animation_time_ms == 2_100.0));
    assert!(player_body
        .character_components
        .iter()
        .all(|component| component
            .source_user_ids
            .iter()
            .all(|user_id| !(22..=24).contains(user_id))));
    assert_eq!(
        section
            .instances
            .iter()
            .filter(|instance| instance.object_type == 4)
            .count(),
        6,
        "five camp characters plus the camera-aligned player body"
    );
    let section_bounds = assembled.partitions.section(0).unwrap().bounds;
    let mut render_camera = stalker_present::Camera::new(
        section_bounds,
        stalker_present::up_axis_vector(assembled.scene.up_axis),
    );
    render_camera.apply_inspection_pose(
        section_bounds,
        stalker_engine::InspectionCamera {
            position: camera.position,
            yaw_degrees: camera.yaw_degrees,
            pitch_degrees: 0.0,
            free_flight: true,
        },
    );
    let view_projection = render_camera.matrix(352.0 / 416.0);
    let mut projected = 0usize;
    let mut proxy_clip_w = (f32::INFINITY, f32::NEG_INFINITY);
    for (index, primitive) in assembled.scene.primitives.iter().enumerate() {
        if assembled.character_primitives[index]
            && assembled.interactive_character_primitives[index].is_none()
        {
            for vertex in &primitive.vertices {
                let clip = view_projection * glam::Vec3::from_array(vertex.position).extend(1.0);
                proxy_clip_w.0 = proxy_clip_w.0.min(clip.w);
                proxy_clip_w.1 = proxy_clip_w.1.max(clip.w);
                if clip.w > 0.0 {
                    let ndc = clip.truncate() / clip.w;
                    if ndc.x.abs() <= 1.0 && ndc.y.abs() <= 1.0 {
                        projected += 1;
                    }
                }
            }
        }
    }
    assert!(
        proxy_clip_w.1 > 0.0,
        "the seated player proxy must still cross the camera's forward clip half-space; got {projected} interior vertices and clip-w range {proxy_clip_w:?}"
    );
    let character_bounds = assembled.interactive_character_bounds();
    assert_eq!(
        character_bounds[0]
            .iter()
            .filter(|bounds| bounds.is_some())
            .count(),
        5,
        "all moved characters retain renderer-derived interaction targets"
    );
    let interactive_index_for = |code| {
        section
            .instances
            .iter()
            .find(|instance| {
                instance.object_type == 4
                    && instance
                        .interactive_index
                        .and_then(|index| trigger_codes.get(index))
                        == Some(&code)
            })
            .and_then(|instance| instance.interactive_index)
            .expect("staged speaker interactive index")
    };
    let project_bounds = |bounds: &Bounds| {
        let mut projected = [
            f32::INFINITY,
            f32::INFINITY,
            f32::NEG_INFINITY,
            f32::NEG_INFINITY,
        ];
        for x in [bounds.minimum[0], bounds.maximum[0]] {
            for y in [bounds.minimum[1], bounds.maximum[1]] {
                for z in [bounds.minimum[2], bounds.maximum[2]] {
                    let clip = view_projection * glam::Vec3::new(x, y, z).extend(1.0);
                    assert!(clip.w > 0.0, "camp character is behind the player camera");
                    let ndc = clip.truncate() / clip.w;
                    projected[0] = projected[0].min(ndc.x);
                    projected[1] = projected[1].min(ndc.y);
                    projected[2] = projected[2].max(ndc.x);
                    projected[3] = projected[3].max(ndc.y);
                }
            }
        }
        projected
    };
    let trader_box = project_bounds(
        character_bounds[0][interactive_index_for(stalker_engine::items::TriggerCode(1))]
            .as_ref()
            .expect("trader bounds"),
    );
    let letov_box = project_bounds(
        character_bounds[0][interactive_index_for(stalker_engine::items::TriggerCode(6))]
            .as_ref()
            .expect("Letov bounds"),
    );
    assert!(
        trader_box[2] < letov_box[0]
            || letov_box[2] < trader_box[0]
            || trader_box[3] < letov_box[1]
            || letov_box[3] < trader_box[1],
        "Letov {letov_box:?} and trader {trader_box:?} screen-space bounds must not overlap"
    );
    let mut session = ordinary.session;
    session
        .give_item(MAP_UNLOCK_ITEM)
        .expect("the terminal-policy probe grants the map first");
    assert!(session
        .campaign()
        .inventory
        .iter()
        .any(|item| item.item_type == stalker_engine::items::item_id::FORT_12_PISTOL));
    assert!(session.campaign().flags.contains("map-available"));
    let play = NativePlay::new(
        Arc::clone(&content),
        "levels/l1",
        ResidentLevel::of_bundle(&bundle),
        &assembled,
        session,
        None,
    )
    .expect("autumn camp play driver");
    assert!(
        play.session
            .gameplay()
            .expect("autumn camp gameplay")
            .player_weapon_disabled,
        "the resident autumn camp blocks shots as soon as it is adopted"
    );
    assert!(
        play.session
            .gameplay()
            .expect("autumn camp gameplay")
            .map_disabled,
        "the terminal scene disables the world-map input arm"
    );
    assert!(!play
        .session
        .campaign()
        .inventory
        .iter()
        .any(|item| item.item_type == stalker_engine::items::item_id::FORT_12_PISTOL));
    assert!(!play.session.campaign().flags.contains("map-available"));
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
        return; // original archives are intentionally not distributed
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
