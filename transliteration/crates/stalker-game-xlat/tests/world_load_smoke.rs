//! Runs the recovered load path over the real N70 archive.
//!
//! Compiling `loadLocation` proves nothing; this asserts that the game's own
//! reader, the `pers.m3g` character template and the object registry actually
//! produce a populated `javax.microedition.m3g.World`.

use stalker_game_xlat::world_runtime::{load_location, Runtime};
use stalker_game_xlat::world_state::World;
use stalker_me::m3g::resources::{blending, AppearanceId, Texture2dId};
use stalker_me::m3g::{NodeId, NodeKind};
use stalker_platform::{JarResourceSource, ResourceSource};
use std::path::Path;

fn archive() -> Option<JarResourceSource> {
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../_originals/Stalker_ru_nokn70.jar");
    JarResourceSource::open(&path).ok()
}

/// The retail world-load scenarios run LoadingScreen's `/d` bootstrap first;
/// `Hud.loadResources` immediately reads the resulting composite tables for
/// its map positions. Keep that real prerequisite instead of supplying a
/// loader-local resources-loaded flag.
fn hud_dependencies(
    source: &JarResourceSource,
) -> (
    stalker_game_xlat::resource_manager::ResourceManagerState,
    stalker_game_xlat::hud::HudRuntime,
) {
    let mut game = stalker_game_xlat::Game::new();
    stalker_game_xlat::application::construct(&mut game, source);
    let mut pack = game
        .resource_manager
        .bootstrap_input
        .take()
        .expect("archive /d");
    pack.read_with(|input| {
        stalker_game_xlat::bitmap_font::load_font(&mut game.bitmap_font, input, 0)
    })
    .expect("font 0");
    pack.read_with(|input| {
        stalker_game_xlat::bitmap_font::load_font(&mut game.bitmap_font, input, 1)
    })
    .expect("font 1");
    pack.read_with(|input| {
        stalker_game_xlat::bitmap_font::load_text_table(&mut game.bitmap_font, input)
    })
    .expect("text table");
    pack.read_with(|input| {
        stalker_game_xlat::resource_manager::read_sprite_tables(
            &mut game.resource_manager,
            &mut game.ui_layout,
            input,
        )
    });
    (
        game.resource_manager,
        stalker_game_xlat::hud::HudRuntime::default(),
    )
}

fn assert_character_body_shares_one_appearance(world: &World, group: NodeId) -> AppearanceId {
    use stalker_game_xlat::character_model_factory::character_node_id;

    let mut shared = None;
    for user_id in character_node_id::BODY_PART_FIRST..=character_node_id::BODY_PART_LAST {
        let mesh = world
            .scene
            .find(group, user_id as u32)
            .unwrap_or_else(|| panic!("character body mesh {user_id}"));
        let appearance = world
            .scene
            .mesh_appearance(mesh, 0)
            .unwrap_or_else(|| panic!("body mesh {user_id} appearance"));
        if let Some(expected) = shared {
            assert_eq!(
                appearance, expected,
                "body mesh {user_id} copied the appearance"
            );
        } else {
            shared = Some(appearance);
        }
    }
    let shared = shared.expect("the twelve body meshes exist");
    let appearance = world.scene.appearance(shared);
    assert!(appearance.textures[0].is_some(), "the shared skin is bound");
    assert!(
        appearance.material.is_some(),
        "the factory creates a material"
    );
    let compositing = appearance
        .compositing_mode
        .expect("the factory creates a compositing mode");
    assert_eq!(
        world.scene.compositing_mode(compositing).blending,
        blending::REPLACE
    );
    shared
}

fn cached_texture(runtime: &Runtime<'_>, name: &str) -> Option<Texture2dId> {
    runtime
        .z1
        .texture_cache_names
        .as_ref()
        .expect("texture cache initialized")
        .iter()
        .position(|cached| cached.as_deref() == Some(name))
        .and_then(|slot| {
            runtime
                .z1
                .texture_cache
                .as_ref()
                .expect("texture cache initialized")[slot]
        })
}

fn occupied_cache_names<'a>(runtime: &'a Runtime<'_>) -> Vec<&'a str> {
    runtime
        .z1
        .texture_cache_names
        .as_ref()
        .expect("texture cache initialized")
        .iter()
        .filter_map(|name| name.as_deref())
        .filter(|name| !name.is_empty())
        .collect()
}

fn count_reachable_texture_bindings(world: &World, texture: Texture2dId) -> usize {
    fn visit(world: &World, node_id: NodeId, texture: Texture2dId) -> usize {
        let node = world.scene.get(node_id);
        let mut count = match node.kind {
            NodeKind::Mesh => node
                .submeshes
                .iter()
                .filter_map(|submesh| submesh.appearance)
                .filter(|appearance| {
                    world.scene.appearance(*appearance).textures[0] == Some(texture)
                })
                .count(),
            NodeKind::Sprite3D => node
                .sprite_appearance
                .filter(|appearance| {
                    world.scene.appearance(*appearance).textures[0] == Some(texture)
                })
                .map_or(0, |_| 1),
            _ => 0,
        };
        for child in &node.children {
            count += visit(world, *child, texture);
        }
        count
    }

    world
        .scene_world
        .map_or(0, |root| visit(world, root, texture))
}

#[test]
fn a_real_location_loads_into_a_real_scene() {
    let Some(source) = archive() else {
        eprintln!("skipping: the N70 archive is not present");
        return;
    };
    let mut runtime = Runtime::new(&source);
    let (resources, mut hud) = hud_dependencies(&source);
    let mut world = World::default();
    let mut platform = stalker_game_xlat::platform_util::PlatformUtilState::new(
        &stalker_platform::VirtualClock::new(0),
    );
    let mut game_state = stalker_game_xlat::game_state::GameState::new();
    game_state.fields.map_available = true;
    game_state.fields.quest_item_ids = vec![127, 128, 129, 130, 131];
    load_location(
        &mut runtime,
        &mut world,
        &mut platform,
        &mut game_state,
        &resources,
        &mut hud,
        2,
    )
    .expect("location 2 loads");

    assert!(
        !game_state.fields.map_available,
        "resetLocationRuntimeState did not clear the GameState-owned map flag"
    );
    assert_eq!(
        game_state.fields.quest_item_ids,
        vec![-1; 5],
        "resetLocationRuntimeState did not replace the quest inventory"
    );

    let scene_world = world.scene_world.expect("the class initialiser built one");
    let children = world.scene.get(scene_world).children.len();
    assert!(children > 0, "loadLocation added nothing to sceneWorld");

    // The default character model is seeded before any section is built, so
    // enemy group 0 always exists after a load.
    let group = world.enemy_model_groups[0].expect("enemy group 0");
    assert_eq!(world.scene.get(group).kind, NodeKind::Group);
    assert!(
        world.scene.get(group).children.len() >= 12,
        "twelve body parts, four anchors, a light and a weapon"
    );
    for index in 0..world.enemy_count_by_sublevel[world.current_sublevel_id as usize] as usize {
        let group = world.enemy_model_groups[index].expect("placed enemy group");
        assert_eq!(world.scene.get(group).parent, Some(scene_world));
        assert_character_body_shares_one_appearance(&world, group);
        for user_id in [30, 31, 32, 33, 50] {
            let node = world
                .scene
                .find(group, user_id)
                .unwrap_or_else(|| panic!("enemy helper node {user_id}"));
            assert!(
                !world.scene.get(node).rendering_enabled,
                "target anchors and the muzzle-flash light start hidden"
            );
        }
    }

    // Geometry actually came from the game's own Z1 reader.
    let meshes = (0..world.scene.len())
        .filter(|index| {
            world.scene.get(stalker_me::m3g::NodeId(*index as u32)).kind == NodeKind::Mesh
        })
        .count();
    assert!(meshes > 0, "no Mesh nodes were created");

    // Both combat sprites exist and are hidden.
    let marker = world.enemy_target_marker_sprite.expect("blood decal");
    let flash = world.muzzle_flash_sprite.expect("muzzle flash");
    assert!(!world.scene.get(marker).rendering_enabled);
    assert!(!world.scene.get(flash).rendering_enabled);

    assert!(!world.world_unloaded, "the section marked the world loaded");
    assert_eq!(
        hud.state.loading_step_count, 19,
        "loadLocation must include all seven loadSublevelRuntime stages"
    );
    let _ = source.entries();
}

#[test]
fn real_camp_characters_keep_attachments_animation_and_shared_skins() {
    let Some(source) = archive() else {
        eprintln!("skipping: the N70 archive is not present");
        return;
    };
    let mut runtime = Runtime::new(&source);
    let (resources, mut hud) = hud_dependencies(&source);
    let mut world = World::default();
    let mut platform = stalker_game_xlat::platform_util::PlatformUtilState::new(
        &stalker_platform::VirtualClock::new(0),
    );
    let mut game_state = stalker_game_xlat::game_state::GameState::new();
    load_location(
        &mut runtime,
        &mut world,
        &mut platform,
        &mut game_state,
        &resources,
        &mut hud,
        1,
    )
    .expect("location 1 loads");

    let sublevel = world.current_sublevel_id as usize;
    let scene_world = world.scene_world.expect("the class initializer built one");
    let template_group = world.enemy_model_groups[0].expect("default character group");
    let interactive_count = world.interactive_count_by_sublevel[sublevel] as usize;
    assert_eq!(interactive_count, 5, "the camp's five real speakers");

    for index in 0..interactive_count {
        let group = world.interactive_model_groups[index].expect("interactive character group");
        let node = world.scene.get(group);
        assert_eq!(node.parent, Some(scene_world));
        assert!(node.rendering_enabled);
        assert_character_body_shares_one_appearance(&world, group);

        let object_id = world.interactive_records[sublevel][index][6] as i8 as usize;
        let expected_time =
            i32::from(world.character_initial_animation_time_units[object_id]) * 100;
        assert_eq!(node.animate_time, expected_time);

        let attachment = world.character_attachment_node_ids[object_id] as u32;
        if attachment != 0 {
            let template_count = world
                .scene
                .get(template_group)
                .children
                .iter()
                .filter(|child| world.scene.get(**child).user_id == attachment)
                .count();
            let character_count = node
                .children
                .iter()
                .filter(|child| world.scene.get(**child).user_id == attachment)
                .count();
            assert_eq!(
                character_count,
                template_count + 1,
                "interactive {index} receives its registry attachment {attachment}"
            );
        }
    }
}

/// The retail cache is deliberately unusual: the pass resets its insertion
/// cursor but never clears reuse marks. A warm load can therefore overwrite a
/// surviving slot before asking for that same name, while later loads retain
/// even textures no reachable node currently binds. This test pins those
/// _reference/lifecycle semantics over the same four real locations as the
/// Java oracle; equal decoded images would not be enough to pass it.
#[test]
fn real_warm_loads_preserve_the_retail_texture_cache_lifecycle() {
    let Some(source) = archive() else {
        eprintln!("skipping: the N70 archive is not present");
        return;
    };
    let mut runtime = Runtime::new(&source);
    let (resources, mut hud) = hud_dependencies(&source);
    let mut world = World::default();
    let mut platform = stalker_game_xlat::platform_util::PlatformUtilState::new(
        &stalker_platform::VirtualClock::new(0),
    );
    let mut game_state = stalker_game_xlat::game_state::GameState::new();
    load_location(
        &mut runtime,
        &mut world,
        &mut platform,
        &mut game_state,
        &resources,
        &mut hud,
        1,
    )
    .expect("location 1 loads");
    assert_eq!(runtime.z1.texture_cache_insertion_index, 0);
    assert_eq!(
        occupied_cache_names(&runtime),
        ["textree1.png", "texobj2.png", "pstalker.png", "texobj1.png"]
    );
    let first_object_2 = cached_texture(&runtime, "texobj2.png").expect("location 1 object atlas");
    let first_object_1 = cached_texture(&runtime, "texobj1.png").expect("location 1 object atlas");

    hud.state.loading_step_count = 0;
    load_location(
        &mut runtime,
        &mut world,
        &mut platform,
        &mut game_state,
        &resources,
        &mut hud,
        2,
    )
    .expect("location 2 warm-loads");
    let second_object_2 = cached_texture(&runtime, "texobj2.png").expect("location 2 object atlas");
    let second_object_1 = cached_texture(&runtime, "texobj1.png").expect("location 2 object atlas");
    assert_ne!(
        second_object_2, first_object_2,
        "cursor reset overwrites the old texobj2 slot before its lookup"
    );
    assert_ne!(
        second_object_1, first_object_1,
        "cursor reset overwrites the old texobj1 slot before its lookup"
    );
    assert!(
        cached_texture(&runtime, "pstalker.png").is_none(),
        "a one-use warm-load texture is evicted by finishTextureCachePass"
    );
    let second_sky = cached_texture(&runtime, "texsky3.png").expect("location 2 sky");
    let second_fire = cached_texture(&runtime, "sfire1.png").expect("location 2 fire");

    hud.state.loading_step_count = 0;
    load_location(
        &mut runtime,
        &mut world,
        &mut platform,
        &mut game_state,
        &resources,
        &mut hud,
        3,
    )
    .expect("location 3 warm-loads");
    assert_eq!(
        cached_texture(&runtime, "texobj2.png"),
        Some(second_object_2)
    );
    assert_eq!(
        cached_texture(&runtime, "texobj1.png"),
        Some(second_object_1)
    );
    assert_eq!(cached_texture(&runtime, "texsky3.png"), Some(second_sky));
    assert_eq!(cached_texture(&runtime, "sfire1.png"), Some(second_fire));
    assert_eq!(
        count_reachable_texture_bindings(&world, second_sky),
        0,
        "the uncleared reuse mark keeps an unbound sky texture"
    );
    assert_eq!(
        count_reachable_texture_bindings(&world, second_fire),
        0,
        "the uncleared reuse mark keeps an unbound fire texture"
    );

    hud.state.loading_step_count = 0;
    load_location(
        &mut runtime,
        &mut world,
        &mut platform,
        &mut game_state,
        &resources,
        &mut hud,
        5,
    )
    .expect("location 5 warm-loads");
    assert_eq!(
        cached_texture(&runtime, "texobj2.png"),
        Some(second_object_2)
    );
    assert_eq!(
        cached_texture(&runtime, "texobj1.png"),
        Some(second_object_1)
    );
    assert_eq!(cached_texture(&runtime, "texsky3.png"), Some(second_sky));
    assert_eq!(cached_texture(&runtime, "sfire1.png"), Some(second_fire));
    assert!(runtime
        .z1
        .texture_cache_names
        .as_ref()
        .expect("texture cache initialized")
        .iter()
        .enumerate()
        .filter(|(_, name)| name.as_deref().is_some_and(|name| !name.is_empty()))
        .all(|(slot, _)| {
            runtime
                .z1
                .texture_cache_entry_reused
                .as_ref()
                .expect("texture cache initialized")[slot]
        }));
}
