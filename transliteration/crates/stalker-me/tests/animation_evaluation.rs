//! `Object3D.animate` evaluation over the real corpus animation data.
//!
//! The registry byte behind every placed character pose is `animate(byte *
//! 100)` on a duplicate of the `pers.m3g` figure, and the lying corpses on the
//! first location are exactly `animate(2000)` -- the collapse animation's
//! final frame. Before this suite, `animate` recorded its argument and
//! evaluated nothing, so every character rendered in bind pose; these tests
//! hold the loader's track wiring and the sampler to the shipped keyframes.

use stalker_me::m3g::{load, LoadedObject, NodeId, NodeKind, Scene};

/// Every unique `.m3g` blob in the catalog, by SHA-256.
fn corpus() -> Vec<(String, Vec<u8>)> {
    let database = rusqlite::Connection::open("../../../_reference/resources.sqlite3")
        .expect("the resource catalog opens");
    let mut statement = database
        .prepare("SELECT sha256, data FROM resources WHERE kind='model/m3g' ORDER BY sha256")
        .expect("the catalog has a resources table");
    let blobs = statement
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, Vec<u8>>(1)?))
        })
        .expect("the query runs")
        .collect::<Result<Vec<_>, _>>()
        .expect("every row reads");
    assert_eq!(blobs.len(), 3, "the corpus deduplicates to three M3G blobs");
    blobs
}

fn world_of(scene: &mut Scene, blob: &[u8]) -> NodeId {
    load(scene, blob)
        .expect("the blob loads")
        .into_iter()
        .find_map(LoadedObject::as_world)
        .expect("the blob contains a World")
}

/// The character template: the only corpus blob with a muzzle-flash light
/// (user ID 50).
fn load_pers(scene: &mut Scene) -> NodeId {
    for (_, blob) in corpus() {
        let mut probe = Scene::new();
        let root = world_of(&mut probe, &blob);
        if probe.find(root, 50).is_some() {
            return world_of(scene, &blob);
        }
    }
    panic!("no corpus blob carries the muzzle-flash light");
}

/// The animated world-space height of the figure's tallest body part.
fn body_height(scene: &Scene, root: NodeId, world_time: i32) -> f32 {
    let body = scene.find(root, 2).expect("body part user ID 2");
    let transform = scene
        .transform_to(body, root)
        .expect("the body is in the world");
    let _ = world_time;
    transform.m[7]
}

/// The loader attaches the shipped node tracks: sixteen body parts carrying a
/// translation and an orientation track each, plus the one light track --
/// thirty-three in all, the documented `pers` census.
#[test]
fn the_character_template_keeps_its_thirty_three_node_tracks() {
    let mut scene = Scene::new();
    let root = load_pers(&mut scene);
    let mut tracked_nodes = 0;
    let mut total_tracks = 0;
    let mut stack = vec![root];
    while let Some(id) = stack.pop() {
        let node = scene.get(id);
        stack.extend(node.children.iter().copied());
        if !node.animation_tracks.is_empty() {
            tracked_nodes += 1;
            total_tracks += node.animation_tracks.len();
            assert_eq!(
                node.animation_track_count as usize,
                node.animation_tracks.len(),
                "every claimed track resolved"
            );
        }
    }
    assert_eq!(tracked_nodes, 17, "sixteen animated meshes and one light");
    assert_eq!(total_tracks, 33, "the full pers track census");
}

/// `animate(2000)` is the lying-flat frame and `animate(2300)` is standing:
/// the collapse drops the tallest body part by more than a scene unit.
#[test]
fn the_corpse_frame_lies_flat_and_the_idle_frame_stands() {
    let mut scene = Scene::new();
    let root = load_pers(&mut scene);

    scene.animate(root, 2000);
    let lying = body_height(&scene, root, 2000);
    scene.animate(root, 2300);
    let standing = body_height(&scene, root, 2300);

    assert!(
        lying < 0.5,
        "the 2000 ms frame is on the ground, got {lying}"
    );
    assert!(
        standing > 1.0,
        "the 2300 ms frame stands upright, got {standing}"
    );
    assert!(standing - lying > 1.0, "the collapse is a full body height");
}

/// The five combat stances split exactly the way the recovered aim code
/// expects: stances 0 and 4 end crouched (`enemyAimUsesLowTarget`, anchor 30)
/// and stances 1, 2 and 3 end at full standing height (anchor 31).
#[test]
fn the_stance_windows_split_into_low_and_high_poses() {
    let mut scene = Scene::new();
    let root = load_pers(&mut scene);
    let ends = [500, 1100, 200, 1400, 800];
    let mut heights = Vec::new();
    for end in ends {
        scene.animate(root, end);
        heights.push(body_height(&scene, root, end));
    }
    for stance in [0usize, 4] {
        assert!(
            heights[stance] < 1.0,
            "stance {stance} ends crouched: {heights:?}"
        );
    }
    for stance in [1usize, 2, 3] {
        assert!(
            heights[stance] > 1.3,
            "stance {stance} ends standing: {heights:?}"
        );
    }
}

/// Evaluation never touches the authored transform: the digest surface the
/// retail oracle compares reads `translation`/`orientation`, and those must
/// stay what the file or `setTranslation` wrote.
#[test]
fn animate_leaves_the_authored_transform_untouched() {
    let mut scene = Scene::new();
    let root = load_pers(&mut scene);
    let body = scene.find(root, 2).expect("body part user ID 2");
    let authored_translation = scene.get(body).translation;
    let authored_orientation = scene.get(body).orientation;

    scene.animate(root, 2000);

    let node = scene.get(body);
    assert_eq!(node.translation, authored_translation);
    assert_eq!(node.orientation, authored_orientation);
    assert!(
        node.animated_translation.is_some(),
        "the overlay is written"
    );
    assert!(node.animated_orientation.is_some());
}

/// `duplicate()` shares the track references, so a duplicated figure poses on
/// its own while the template keeps its overlay -- the `Group.duplicate` bug
/// class the emulator needed a patch for.
#[test]
fn a_duplicated_figure_animates_independently() {
    let mut scene = Scene::new();
    let root = load_pers(&mut scene);
    let copy = scene.duplicate(root);

    scene.animate(copy, 2000);

    let original_body = scene.find(root, 2).expect("template body");
    let copied_body = scene.find(copy, 2).expect("duplicated body");
    assert!(
        scene.get(original_body).animated_translation.is_none(),
        "the template was not animated"
    );
    assert!(
        scene.get(copied_body).animated_translation.is_some(),
        "the duplicate was"
    );
}

/// The light container's tracks evaluate onto the light overlay properties.
#[test]
fn the_light_container_animates_colour_and_intensity() {
    for (_, blob) in corpus() {
        let mut scene = Scene::new();
        let root = world_of(&mut scene, &blob);
        if scene.find(root, 50).is_some() {
            continue; // the character template
        }
        let mut lights = Vec::new();
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let node = scene.get(id);
            stack.extend(node.children.iter().copied());
            if node.kind == NodeKind::Light && !node.animation_tracks.is_empty() {
                lights.push(id);
            }
        }
        if lights.is_empty() {
            continue; // ForestDecors has no tracks at all
        }
        scene.animate(root, 500);
        let animated = lights.iter().any(|id| {
            let node = scene.get(*id);
            node.animated_light_color.is_some()
                || node.animated_light_intensity.is_some()
                || node.animated_orientation.is_some()
        });
        assert!(animated, "an animated light gained an evaluated property");
    }
}
