//! End-to-end: a real Z1 mesh from the player's JAR, rendered to pixels.
//!
//! Everything below the test is production code -- the archive reader, the Z1
//! parser, the `SceneV1` conversion, the M3G node construction, the JSR-184
//! rasteriser and the frame loop. Nothing is stubbed. If this passes, the chain
//! from a shipped blob to a lit pixel is connected.

use std::path::Path;

use stalker_linux::frame::{render_frame, FrameSurfaces, WorldDraw};
use stalker_linux::framebuffer::{LOGICAL_HEIGHT, LOGICAL_WIDTH};
use stalker_linux::scene_bridge::{clip_triangles, load_model};
use stalker_me::m3g::{NodeKind, Scene, Transform};
use stalker_platform::{JarResourceSource, ResourceSource};

fn archive() -> Option<JarResourceSource> {
    let path = Path::new("../../../_originals/Stalker_ru_nokn70.jar");
    JarResourceSource::open(path).ok()
}

/// Loads every Z1 mesh the archive holds and builds scene nodes for it.
#[test]
fn every_archived_z1_mesh_builds_scene_geometry() {
    let Some(source) = archive() else {
        eprintln!("skipping: _originals/ not present");
        return;
    };

    let mut meshes = 0;
    let mut triangles = 0;
    for name in source.names() {
        if !name.ends_with(".z1") {
            continue;
        }
        let Some(blob) = source.open(&name) else {
            continue;
        };
        let model = match stalker_scene::from_z1(blob) {
            Ok(model) => model,
            Err(error) => panic!("{name}: {error}"),
        };
        let mut scene = Scene::new();
        let world = scene.create(NodeKind::World);
        let loaded = load_model(&mut scene, world, &model);
        assert_eq!(
            loaded.primitives.len(),
            model.primitives.len(),
            "{name}: one node per primitive"
        );
        meshes += 1;
        triangles += loaded
            .primitives
            .iter()
            .map(|primitive| primitive.triangles.len())
            .sum::<usize>();
    }

    assert!(meshes > 0, "the archive holds Z1 meshes");
    assert!(triangles > 0, "and they carry geometry");
    eprintln!("built {meshes} meshes, {triangles} triangles");
}

/// A real mesh, rendered through the real frame loop, puts pixels on a surface.
#[test]
fn a_real_mesh_renders_to_pixels() {
    let Some(source) = archive() else {
        eprintln!("skipping: _originals/ not present");
        return;
    };
    let Some(name) = source
        .names()
        .into_iter()
        .find(|name| name.ends_with(".z1"))
    else {
        panic!("no Z1 mesh in the archive");
    };
    let blob = source.open(&name).expect("the mesh reads back");
    let model = stalker_scene::from_z1(blob).expect("it converts");

    let mut scene = Scene::new();
    let world = scene.create(NodeKind::World);
    let loaded = load_model(&mut scene, world, &model);

    // Frame the model with the real Transform API rather than poking the
    // matrix by hand: centre it, then scale it into clip space. A crude
    // orthographic fit is enough -- this asserts the chain runs and writes
    // pixels, not that the framing matches a golden.
    let radius = model.bounds.radius.max(0.001);
    let center = model.bounds.center;
    // Centre, tilt, then scale. The tilt matters: several corpus meshes are
    // flat ground planes, and viewed with no rotation they project to a line
    // and are correctly rejected as degenerate. That is the rasteriser being
    // right, not the chain being broken.
    let mut rotation = Transform::identity();
    rotation.post_rotate(55.0, 1.0, 0.0, 0.0);
    let mvp = Transform::scaling(0.9 / radius, 0.9 / radius, 0.9 / radius)
        .multiply(&rotation)
        .multiply(&Transform::translation(-center[0], -center[1], -center[2]));

    let mut geometry = Vec::new();
    for primitive in &loaded.primitives {
        geometry.extend(clip_triangles(primitive, &mvp));
    }
    assert!(!geometry.is_empty(), "{name} produced triangles");

    // Both windings are tried: the recovered culling flag is a property of the
    // material, and this test is about the chain reaching pixels, not about
    // which face of this particular mesh points at the camera.
    let mut raster = loaded
        .primitives
        .first()
        .map(|primitive| primitive.raster)
        .unwrap_or_default();
    raster.cull_back_faces = false;

    let world = stalker_game_xlat::world_state::World {
        world_mode: stalker_game_xlat::world_mode::WorldMode::Playing,
        background_color: 0,
        ..stalker_game_xlat::world_state::World::default()
    };

    let mut surfaces = FrameSurfaces::new(LOGICAL_WIDTH as i32, LOGICAL_HEIGHT as i32);
    let outcome = render_frame(
        &mut surfaces,
        &world,
        false,
        &[WorldDraw {
            raster,
            texture: None,
            triangles: &geometry,
        }],
        |_| {},
    );

    eprintln!(
        "{name}: {} triangles, {} drawn, {} pixels",
        geometry.len(),
        outcome.triangles_drawn,
        outcome.pixels_written
    );
    assert!(
        outcome.pixels_written > 0,
        "{name} rendered no pixels at all"
    );

    // And the result is reproducible.
    let mut again = FrameSurfaces::new(LOGICAL_WIDTH as i32, LOGICAL_HEIGHT as i32);
    let repeat = render_frame(
        &mut again,
        &world,
        false,
        &[WorldDraw {
            raster,
            texture: None,
            triangles: &geometry,
        }],
        |_| {},
    );
    assert_eq!(outcome.digest, repeat.digest);
}
