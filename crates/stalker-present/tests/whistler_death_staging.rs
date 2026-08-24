//! The presenter's half of Whistler's death: refusing him first aid stages
//! his corpse in the render bundle — the scene variant names the death and
//! his placed character holds the shared corpse frame — and a resident
//! scene uploaded while he still breathed reports itself stale so the host
//! rebuilds in place. The engine's half (the entity predicate, the body
//! trigger, and the transfer search) lives in
//! `stalker-engine/tests/whistler_camp.rs`.

use std::sync::Arc;

use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{GameConfig, GameSession};

/// The archive's members with the shipped definitions member on top: our own
/// packaging, the only content whose Whistler graph plays the death.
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

#[test]
fn refusing_whistler_stages_his_corpse() {
    let Some(content) = shipped_content() else {
        return; // original archives are intentionally not distributed
    };
    let mut session = GameSession::new(content, GameConfig::default()).unwrap();
    session
        .load_level(&LevelId::new("levels/l4").unwrap())
        .unwrap();
    session
        .advance(16, vec![stalker_engine::InputCommand::DismissNarrative])
        .unwrap();
    session
        .enter_section_for_diagnostic(stalker_engine::WHISTLER_SITE.1, 0)
        .unwrap();
    session.advance(32, Vec::new()).unwrap();

    // A resident scene captured while he still breathes: current, unstaged.
    let alive = stalker_present::driver::ResidentLevel::of_bundle(
        &stalker_present::session_render_bundle(&session, false)
            .expect("the live bundle assembles"),
    );
    assert_eq!(
        alive.scene_variant(),
        None,
        "a breathing Whistler stages nothing"
    );
    assert_eq!(
        alive.stale_against(&session.snapshot()),
        None,
        "the live scene is current while he breathes"
    );

    // Open his dialogue and walk the refusal: carrying no medkit the give
    // rows are hidden, so the visible list is the pleading self-loop then
    // the refusal — n0 -> n1, refuse, closing line.
    let whistler = {
        let gameplay = session.gameplay().unwrap();
        gameplay.interactive_trigger_codes[stalker_engine::WHISTLER_SITE.1]
            .iter()
            .position(|code| *code == stalker_engine::items::TriggerCode(16))
            .expect("l4s8 places Whistler")
    };
    let mut now = 48;
    for _ in 0..300 {
        let gameplay = session.gameplay().unwrap();
        if gameplay.mode == stalker_engine::PlayMode::Dialogue {
            break;
        }
        let command = if gameplay
            .interactives
            .inside_aim
            .get(whistler)
            .copied()
            .unwrap_or(false)
        {
            stalker_engine::InputCommand::Fire
        } else {
            stalker_engine::InputCommand::Aim {
                yaw_delta: gameplay.interactives.yaw_degrees[whistler] - gameplay.aim.yaw_degrees,
                pitch_delta: (gameplay.interactives.min_pitch_degrees[whistler]
                    + gameplay.interactives.max_pitch_degrees[whistler])
                    / 2.0
                    - gameplay.aim.pitch_degrees,
            }
        };
        now += 16;
        session.advance(now, vec![command]).unwrap();
    }
    for index in [0usize, 1, 0] {
        now += 16;
        session
            .advance(
                now,
                vec![stalker_engine::InputCommand::DialogueChoice { index }],
            )
            .unwrap();
    }
    assert!(
        stalker_engine::whistler_refused_dead(session.campaign()),
        "the refusal leaves Whistler dead"
    );

    // The bundle stages the corpse: the scene variant names the death and
    // his character holds the shared corpse frame.
    let bundle = stalker_present::session_render_bundle(&session, false)
        .expect("the staged bundle assembles");
    assert_eq!(
        bundle.scene_variant.as_deref(),
        Some(stalker_present::level::WHISTLER_DEAD_SCENE_VARIANT),
        "the bundle names the staging"
    );
    let section = bundle
        .manifest
        .sections
        .iter()
        .find(|section| section.index == stalker_engine::WHISTLER_SITE.1)
        .expect("l4s8 is in the bundle");
    let instance = section
        .instances
        .iter()
        .find(|instance| {
            instance.interactive_index
                == stalker_engine::whistler_interactive_index(session.level_world().unwrap().map())
        })
        .expect("Whistler's character is placed");
    assert!(
        !instance.character_components.is_empty(),
        "his character carries components to pose"
    );
    assert!(
        instance
            .character_components
            .iter()
            .all(|component| component.animation_time_ms
                == stalker_engine::enemy_pose::ENEMY_CORPSE_POSE_MS),
        "his body holds the corpse frame"
    );
    // The corpse is pulled toward the room's entry viewpoint so the flat
    // pose clears the wall behind the seated spot.
    {
        let map = session.level_world().unwrap().map().clone();
        let authored = map.sections[stalker_engine::WHISTLER_SITE.1]
            .instances
            .iter()
            .filter(|instance| instance.kind == stalker_scene::LevelInstanceKind::Interactive)
            .nth(
                stalker_engine::whistler_interactive_index(&map)
                    .expect("Whistler's interactive exists"),
            )
            .expect("the authored instance exists")
            .position;
        let viewpoint = map.sections[stalker_engine::WHISTLER_SITE.1].viewpoints[0].position;
        let staged = instance
            .transform
            .as_ref()
            .expect("the placed character carries a transform")
            .translation;
        let distance = |from: [f32; 3]| {
            let dx = viewpoint[0] - from[0];
            let dz = viewpoint[2] - from[2];
            (dx * dx + dz * dz).sqrt()
        };
        let moved = distance(authored) - distance(staged);
        assert!(
            (moved - stalker_present::level::WHISTLER_CORPSE_PULL).abs() < 0.05,
            "the corpse moved {moved} toward the viewpoint, expected about {}",
            stalker_present::level::WHISTLER_CORPSE_PULL
        );
    }

    // The scene uploaded before the refusal reports itself stale afterwards,
    // so the host rebuilds and the player watches him slump; the staged
    // scene is current.
    assert_eq!(
        alive.stale_against(&session.snapshot()),
        Some(LevelId::new("levels/l4").unwrap()),
        "a pre-death resident scene must reload"
    );
    let staged = stalker_present::driver::ResidentLevel::of_bundle(&bundle);
    assert_eq!(
        staged.stale_against(&session.snapshot()),
        None,
        "the staged scene is current"
    );
}
