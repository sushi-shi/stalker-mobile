//! The presenter's half of the two campaign deaths: the live frame — not a
//! rebuilt scene — carries them. `extract_game_frame` names the dead
//! speakers from the snapshot, `speaker_bodies` resolves each to its placed
//! instance with the corpse pulled toward the entry viewpoint, and
//! `frame_poses` holds those primitives on the shared corpse frame at the
//! pulled spot. The resident scene never reloads for a death. The engine's
//! half lives in `stalker-engine/tests/whistler_camp.rs` and
//! `stalker-engine/tests/manikovskiy_death.rs`.

use std::sync::Arc;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{GameConfig, GameSession, InputCommand, PlayMode};
use stalker_present::driver::{GamePresenter, PrimitiveRoles};
use stalker_scene::compose::{LevelPartitions, LevelSectionPartition};
use stalker_scene::Bounds;

fn shipped_content() -> Option<Arc<ContentDatabase>> {
    let path = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../_originals/nokia-n70_ru.jar");
    let jar = std::fs::read(path).ok()?;
    let mut members = ContentDatabase::jar_members(&jar).ok()?;
    members.insert(
        stalker_content::DEFINITIONS_MEMBER.to_owned(),
        stalker_content::SHIPPED_DEFINITIONS_SOURCE
            .as_bytes()
            .to_vec(),
    );
    Some(Arc::new(ContentDatabase::import_members(members).ok()?))
}

/// Aim at a speaker trigger and press FIRE until his conversation opens.
fn open_speaker(session: &mut GameSession, section: usize, trigger: i16, now: &mut u64) -> usize {
    let index = {
        let gameplay = session.gameplay().unwrap();
        gameplay.interactive_trigger_codes[section]
            .iter()
            .position(|code| *code == stalker_engine::items::TriggerCode(trigger))
            .expect("the section places the speaker")
    };
    for _ in 0..300 {
        let gameplay = session.gameplay().unwrap();
        if gameplay.mode == PlayMode::Dialogue {
            break;
        }
        let command = if gameplay
            .interactives
            .inside_aim
            .get(index)
            .copied()
            .unwrap_or(false)
        {
            InputCommand::Fire
        } else {
            InputCommand::Aim {
                yaw_delta: gameplay.interactives.yaw_degrees[index] - gameplay.aim.yaw_degrees,
                pitch_delta: (gameplay.interactives.min_pitch_degrees[index]
                    + gameplay.interactives.max_pitch_degrees[index])
                    / 2.0
                    - gameplay.aim.pitch_degrees,
            }
        };
        *now += 16;
        session.advance(*now, vec![command]).unwrap();
    }
    assert_eq!(session.gameplay().unwrap().mode, PlayMode::Dialogue);
    index
}

/// One-section partitions covering `count` primitives, for a synthetic
/// presenter over the real body table.
fn partitions(section_index: usize, count: usize) -> LevelPartitions {
    LevelPartitions {
        builds: Vec::new(),
        sections: vec![LevelSectionPartition {
            index: section_index,
            primitive_range: 0..count,
            light_range: 0..0,
            bounds: Bounds {
                minimum: [0.0; 3],
                maximum: [1.0; 3],
                center: [0.5; 3],
                radius: 1.0,
            },
            background_color: 0,
        }],
    }
}

#[test]
fn a_refused_whistler_is_posed_dead_by_the_frame() {
    let Some(content) = shipped_content() else {
        return; // resources not fetched; see `just bootstrap`
    };
    let mut session = GameSession::new(content, GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l4").unwrap())
        .unwrap();
    session
        .advance(16, vec![InputCommand::DismissNarrative])
        .unwrap();
    session
        .enter_section_for_diagnostic(stalker_engine::WHISTLER_SITE.1, 0)
        .unwrap();
    session.advance(32, Vec::new()).unwrap();

    // While he breathes: no dead speakers in the frame.
    let frame = stalker_present::Presentation::extract_game_frame(&session.snapshot())
        .expect("a live frame extracts");
    assert!(frame.dead_speakers.is_empty(), "he still breathes");

    let living_save = session.save();
    let mut now = 48;
    open_speaker(&mut session, stalker_engine::WHISTLER_SITE.1, 16, &mut now);
    for index in [0usize, 1, 0] {
        now += 16;
        session
            .advance(now, vec![InputCommand::DialogueChoice { index }])
            .unwrap();
    }
    assert!(stalker_engine::whistler_refused_dead(session.campaign()));

    // The frame names him dead; the resident scene is *not* stale.
    let snapshot = session.snapshot();
    let frame = stalker_present::Presentation::extract_game_frame(&snapshot)
        .expect("a live frame extracts");
    assert_eq!(
        frame.dead_speakers,
        vec![stalker_engine::whistler_entity().as_str().to_owned()],
        "the frame carries the death"
    );
    let bundle = stalker_present::session_render_bundle(&session).expect("the bundle assembles");
    assert_eq!(bundle.scene_variant, None, "no death staging in the bundle");
    let resident = stalker_present::driver::ResidentLevel::of_bundle(&bundle);
    assert_eq!(
        resident.stale_against(&snapshot),
        None,
        "a death never makes the scene stale"
    );

    // The body table resolves his instance with the corpse pulled toward
    // the entry viewpoint.
    let world = session.level_world().unwrap();
    let bodies = stalker_present::speaker_bodies(world);
    assert_eq!(bodies.len(), 1, "l4 has one mortal speaker");
    let body = &bodies[0];
    assert_eq!(body.entity, stalker_engine::whistler_entity().as_str());
    assert_eq!(body.section, stalker_engine::WHISTLER_SITE.1);
    let map = world.map();
    let authored = map.sections[body.section]
        .instances
        .iter()
        .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive)
        .nth(body.interactive_index)
        .unwrap()
        .position;
    let viewpoint = map.sections[body.section].viewpoints[0].position;
    let distance = |from: [f32; 3]| {
        let dx = viewpoint[0] - from[0];
        let dz = viewpoint[2] - from[2];
        (dx * dx + dz * dz).sqrt()
    };
    let moved = distance(authored) - distance(body.corpse_translation);
    assert!(
        (moved - stalker_engine::SPEAKER_CORPSE_PULL).abs() < 0.05,
        "the corpse moved {moved} toward the viewpoint"
    );

    // A presenter whose primitive 0 is his placed character poses it at
    // the corpse frame and the pulled spot, purely from the frame.
    let presenter = GamePresenter::new(
        PrimitiveRoles {
            enemies: vec![None],
            characters: vec![true],
            interactive_characters: vec![Some(body.interactive_index)],
            players: vec![false],
            player_weapon_slots: vec![None],
            player_armor_selectors: Vec::new(),
            target_markers: vec![false],
            muzzle_flashes: Vec::new(),
        },
        vec![0.0],
        &partitions(body.section, 1),
        1,
        bodies.clone(),
    );
    let poses = presenter.frame_poses(&frame);
    let pose = poses
        .iter()
        .find(|pose| pose.primitive_index == 0)
        .expect("his primitive is posed");
    assert_eq!(
        pose.translation,
        Some(body.corpse_translation),
        "the body lies at the pulled spot"
    );
    assert_eq!(
        pose.phase_offset_ms,
        stalker_engine::enemy_pose::ENEMY_CORPSE_POSE_MS - frame.animation_time_milliseconds,
        "the body holds the corpse frame"
    );

    // Restoring a pre-death save must stand him back up at the seat: a
    // scene node keeps its last translation, so the living pose drives the
    // authored position explicitly rather than merely stopping the corpse
    // override.
    session.restore(living_save).unwrap();
    let frame = stalker_present::Presentation::extract_game_frame(&session.snapshot())
        .expect("a live frame extracts");
    assert!(frame.dead_speakers.is_empty(), "the restore revived him");
    let poses = presenter.frame_poses(&frame);
    let pose = poses
        .iter()
        .find(|pose| pose.primitive_index == 0)
        .expect("his primitive is posed");
    assert_eq!(
        pose.translation,
        Some(body.seated_translation),
        "the living body is driven back to the authored seat"
    );
}

#[test]
fn a_killed_manikovskiy_is_posed_dead_by_the_frame() {
    let Some(content) = shipped_content() else {
        return; // resources not fetched; see `just bootstrap`
    };
    let mut session = GameSession::new(content, GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l10").unwrap())
        .unwrap();
    session
        .advance(16, vec![InputCommand::DismissNarrative])
        .unwrap();
    let mut save = session.save();
    {
        let gameplay = save.snapshot.gameplay.as_mut().expect("gameplay is live");
        gameplay.defeated[stalker_engine::MANIKOVSKIY_SITE.1] = vec![true, true, true];
        gameplay.cleared_by_location[10][stalker_engine::MANIKOVSKIY_SITE.1] = true;
        gameplay.clear_reward_items[stalker_engine::MANIKOVSKIY_SITE.1] = Vec::new();
    }
    session.restore(save).unwrap();
    session
        .enter_section_for_diagnostic(stalker_engine::MANIKOVSKIY_SITE.1, 0)
        .unwrap();
    session.advance(32, Vec::new()).unwrap();

    let mut now = 48;
    open_speaker(
        &mut session,
        stalker_engine::MANIKOVSKIY_SITE.1,
        17,
        &mut now,
    );
    now += 16;
    session
        .advance(now, vec![InputCommand::DialogueChoice { index: 0 }])
        .unwrap();
    assert!(stalker_engine::manikovskiy_killed(session.campaign()));

    let snapshot = session.snapshot();
    let frame = stalker_present::Presentation::extract_game_frame(&snapshot)
        .expect("a live frame extracts");
    assert_eq!(
        frame.dead_speakers,
        vec![stalker_engine::manikovskiy_entity().as_str().to_owned()],
        "the frame carries the death"
    );
    let world = session.level_world().unwrap();
    let bodies = stalker_present::speaker_bodies(world);
    assert_eq!(bodies.len(), 1, "l10 has one mortal speaker");
    assert_eq!(
        bodies[0].entity,
        stalker_engine::manikovskiy_entity().as_str()
    );
    assert_eq!(bodies[0].section, stalker_engine::MANIKOVSKIY_SITE.1);
    let resident = stalker_present::driver::ResidentLevel::of_bundle(
        &stalker_present::session_render_bundle(&session).expect("the bundle assembles"),
    );
    assert_eq!(
        resident.stale_against(&snapshot),
        None,
        "a death never makes the scene stale"
    );
}
