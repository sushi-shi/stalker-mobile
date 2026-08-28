//! Corpus gate: what actually lights a recovered room, per lineage.
//!
//! Assembly is where the two lineages diverge, so both are exercised against
//! real level bytes rather than fixtures. The M3G half exists because "placed
//! `Lights.m3g` instances never reach the render" was proposed as the cause of
//! dark rooms; it is measured here instead of assumed, in either direction.

use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use stalker_scene::compose::{
    assemble_level_scene, AssembledLevelScene, LevelModelAsset, LevelPlacementInstance,
    LevelPlacementManifest, LevelPlacementResource, LevelPlacementSection,
};
use stalker_scene::{LevelRuntimeProfile, SceneLight};

fn database() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../_reference/resources.sqlite3")
}

fn blob(sha256: &str) -> Vec<u8> {
    rusqlite::Connection::open(database())
        .unwrap()
        .query_row(
            "SELECT data FROM resources WHERE sha256=?1",
            [sha256],
            |row| row.get(0),
        )
        .unwrap()
}

/// Every resource one build packages, keyed by its normalized archive path.
fn build_resources(archive: &str) -> HashMap<String, (String, String)> {
    let connection = rusqlite::Connection::open(database()).unwrap();
    let build_id: i64 = connection
        .query_row("SELECT id FROM builds WHERE archive=?1", [archive], |row| {
            row.get(0)
        })
        .unwrap();
    let mut statement = connection
        .prepare(
            "SELECT o.path, r.sha256, r.kind FROM occurrences o \
             JOIN resources r ON r.id = o.resource_id WHERE o.build_id = ?1",
        )
        .unwrap();
    let rows = statement
        .query_map([build_id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .unwrap();
    rows.map(|row| {
        let (path, sha256, kind) = row.unwrap();
        (path.trim_start_matches('/').to_lowercase(), (sha256, kind))
    })
    .collect()
}

/// Assembles one build's level exactly as the museum does: the recovered
/// placement graph, the same asset keys, and the production composer.
fn assemble(archive: &str, level: &str, profile: LevelRuntimeProfile) -> AssembledLevelScene<()> {
    let resources = build_resources(archive);
    let lookup = |name: &str| resources.get(&name.trim_start_matches('/').to_lowercase());
    let map = stalker_scene::from_level_with_objects(
        &blob(&lookup(level).expect("level in build").0),
        &blob(&lookup("objects").expect("objects registry").0),
    )
    .expect("level map");
    let graph = map.placement_graph(profile).expect("placement graph");

    let mut assets: HashMap<(String, String), LevelModelAsset<()>> = HashMap::new();
    let mut sprite_textures = HashMap::new();
    let mut sections = Vec::new();
    for section in &graph.sections {
        let source = &map.sections[section.index];
        let mut instances = Vec::new();
        for instance in &section.instances {
            let Some(transform) = instance.transform.clone() else {
                continue;
            };
            let model = lookup(&instance.model);
            let texture = lookup(&instance.texture);
            let model_key = model.map(|(sha256, _)| sha256.clone());
            let texture_key = texture.map(|(sha256, _)| sha256.clone());
            if instance.sprite.is_some() {
                if let Some(key) = texture_key.clone() {
                    sprite_textures.insert(key, ());
                }
            } else if let (Some(model_key), Some((_, kind))) = (model_key.clone(), model) {
                let key = (model_key.clone(), texture_key.clone().unwrap_or_default());
                if let std::collections::hash_map::Entry::Vacant(slot) = assets.entry(key) {
                    let bytes = blob(&model_key);
                    let scene = match kind.as_str() {
                        "model/m3g" => stalker_scene::from_m3g(&bytes).ok(),
                        "custom/z1" => stalker_scene::from_z1(&bytes).ok(),
                        "model/mascot-mbac" => {
                            stalker_scene::from_mascot(&bytes, &instance.texture, [128, 128], None)
                                .ok()
                        }
                        _ => None,
                    };
                    if let Some(scene) = scene {
                        let material_texture_images = vec![None; scene.materials.len()];
                        slot.insert(LevelModelAsset {
                            scene: Rc::new(scene),
                            texture_override_image: None,
                            material_texture_images,
                        });
                    }
                }
            }
            instances.push(LevelPlacementInstance {
                interactive_index: None,
                object_type: instance.object_type,
                render_mode: instance.render_mode,
                flags: instance.flags,
                model: LevelPlacementResource {
                    name: instance.model.clone(),
                    sha256: model_key,
                    asset_key: None,
                },
                texture: LevelPlacementResource {
                    name: instance.texture.clone(),
                    sha256: texture_key,
                    asset_key: None,
                },
                source_user_ids: if profile == LevelRuntimeProfile::M3g && instance.object_type == 3
                {
                    vec![u32::try_from(instance.flags).unwrap_or_default()]
                } else {
                    Vec::new()
                },
                texture_override_user_ids: Vec::new(),
                sprite: instance.sprite,
                animation_time_ms: 0.0,
                character_components: Vec::new(),
                transform: Some(transform),
            });
        }
        sections.push(LevelPlacementSection {
            index: section.index,
            ambient_light_color: source.ambient_light_color,
            ambient_light_intensity: source.ambient_light_intensity,
            background_color: source.background_color,
            viewpoints: Vec::new(),
            instances,
            enemies: Vec::new(),
            player: None,
            target_marker: None,
            muzzle_flash: None,
        });
    }
    let manifest = LevelPlacementManifest {
        runtime_profile: profile,
        initial_section_index: None,
        initial_viewpoint_index: None,
        sections,
    };
    assemble_level_scene(&manifest, &assets, &sprite_textures).expect("assembles")
}

/// What `jsr184.wgsl` accumulates for a surface facing every light, before its
/// clamp to 1. Only the two branches the corpus exercises are modelled:
/// mode 128 scales the material's ambient reflectance, everything else scales
/// its diffuse.
fn lit_facing_all(lights: &[SceneLight], ambient_reflectance: f32, diffuse: f32) -> [f32; 3] {
    let mut lit = [0.0_f32; 3];
    for light in lights {
        let state = light.state_at(0.0);
        let reflectance = if state.mode == 128 {
            ambient_reflectance
        } else {
            diffuse
        };
        for (channel, value) in lit.iter_mut().enumerate() {
            *value += reflectance * state.color[channel] * state.intensity;
        }
    }
    lit
}

/// **Refutes** the proposal that placed `Lights.m3g` instances never reach the
/// render. They do: `l3` section 0 places two of the palette's ten lights and
/// both arrive with their recovered colour, intensity, and position.
///
/// `Lights.m3g` is a palette -- `World.find(userID)` picks one of its ten
/// definitions per record -- so the instance's `flags` field selecting the
/// right entry is the load-bearing part, and the two placements select
/// *different* entries here.
#[test]
fn m3g_rooms_are_lit_by_their_placed_lights_and_their_header_ambient() {
    let assembled = assemble("nokia-n70_ru.jar", "l3", LevelRuntimeProfile::M3g);
    let lights = &assembled.scene.lights;
    assert_eq!(lights.len(), 3, "one header ambient plus two placements");

    // `ah.d(int)`: the section header's own mode-128 Light, 0xa3b7b7 at 5.0.
    assert_eq!(lights[0].mode, 128);
    assert_eq!(lights[0].intensity, 5.0);
    assert_eq!(
        lights[0].color.map(|value| (value * 255.0).round() as u32),
        [0xa3, 0xb7, 0xb7]
    );

    // Two distinct palette entries, both omni (JSR-184 mode 130), placed at
    // the recovered positions rather than at the origin.
    let placed = &lights[1..];
    assert_eq!(
        placed.iter().map(|light| light.user_id).collect::<Vec<_>>(),
        [4, 7]
    );
    assert!(placed.iter().all(|light| light.mode == 130));
    assert_eq!(placed[0].intensity, 4.0);
    assert_eq!(placed[1].intensity, 2.0);
    assert_ne!(
        placed[0].color, placed[1].color,
        "different palette entries"
    );
    for light in placed {
        let position = light.state_at(0.0).position;
        assert_ne!(position, [0.0; 3], "a placed light kept the palette pose");
    }

    // And they dominate: dropping them would leave the room at its ambient
    // alone, which is a materially darker and flatter frame.
    let ambient_only = lit_facing_all(&lights[..1], 0.2, 0.8);
    let everything = lit_facing_all(lights, 0.2, 0.8);
    assert!(ambient_only.iter().all(|value| *value < 1.0));
    assert!(
        everything.iter().all(|value| *value > 1.0),
        "placed lights must saturate a facing surface: {everything:?}"
    );

    // The room really is lit rather than opted out of lighting.
    let lit_materials = assembled
        .scene
        .materials
        .iter()
        .filter(|material| !material.unlit)
        .count();
    assert!(lit_materials * 4 > assembled.scene.materials.len() * 3);
}

/// The Mascot lineage takes the light its build builds in code, and takes it
/// everywhere -- including in rooms whose header ambient the loader reads and
/// discards.
#[test]
fn mascot_rooms_are_lit_by_the_code_light_and_never_by_the_header() {
    let assembled = assemble(
        "sony-ericsson-k500_en.jar",
        "l0",
        LevelRuntimeProfile::Mascot,
    );
    assert!(
        !assembled.scene.primitives.is_empty(),
        "l0 composed nothing"
    );

    for partition in &assembled.partitions.sections {
        let lights = &assembled.scene.lights[partition.light_range.clone()];
        assert_eq!(
            lights.len(),
            1,
            "section {} must carry exactly the code light",
            partition.index
        );
        let light = &lights[0];
        assert_eq!(light.mode, 128);
        assert_eq!(light.color, [1.0; 3]);
        assert!((light.intensity - 4_000.0 / 4_096.0).abs() < 1e-6);
        assert_eq!(*light, stalker_scene::mascot_code_light());
    }

    // MBAC carries no ambient record, so Mascot materials reflect ambient
    // fully; a fabricated reflectance here is what made these rooms dark.
    assert!(assembled
        .scene
        .materials
        .iter()
        .all(|material| material.ambient_color == [1.0; 3]));

    // The measured brightening. Every Mascot texel used to be multiplied by
    // the left value and is now multiplied by the right one.
    let previous = 0.2_f32 * (0x95 as f32 / 255.0) * 3.0;
    let recovered = lit_facing_all(&assembled.scene.lights[..1], 1.0, 1.0)[0];
    assert!((previous - 0.350_588).abs() < 1e-4, "{previous}");
    assert!((recovered - 0.976_562_5).abs() < 1e-5, "{recovered}");
    assert!(recovered / previous > 2.7);
}

/// How far the one-animated-light-per-section rule actually reaches, pinned
/// against the whole N70 map so its scope is a measured number rather than an
/// assumption.
///
/// `positionAnimatedLights` keeps only the last light with tracks, so the rule
/// can only change what is drawn where a section places *two* animated lights.
/// That happens once in the entire game. The `& 1000` clock, by contrast,
/// applies to every animated placement.
#[test]
fn the_animated_light_rule_bites_in_exactly_one_section_of_the_corpus() {
    let resources = build_resources("nokia-n70_ru.jar");
    let lookup = |name: &str| resources.get(&name.trim_start_matches('/').to_lowercase());
    let Some((registry, _)) = lookup("objects") else {
        eprintln!("corpus absent; skipping the animated-light scope check");
        return;
    };
    let registry = blob(registry);
    let palette =
        stalker_scene::from_m3g(&blob(&lookup("lights.m3g").expect("Lights.m3g").0)).unwrap();
    assert_eq!(
        palette.lights.len(),
        10,
        "Lights.m3g is a ten-entry palette"
    );

    let mut placed = 0usize;
    let mut animated = 0usize;
    let mut sections_with_two = 0usize;
    for index in 0..=16 {
        let Some((level, _)) = lookup(&format!("l{index}")) else {
            continue;
        };
        let map = stalker_scene::from_level_with_objects(&blob(level), &registry).unwrap();
        let graph = map.placement_graph(LevelRuntimeProfile::M3g).unwrap();
        for section in &graph.sections {
            let section_animated = section
                .instances
                .iter()
                .filter(|instance| instance.object_type == 2 && instance.transform.is_some())
                .inspect(|_| placed += 1)
                .filter(|instance| {
                    palette
                        .lights
                        .iter()
                        .find(|light| light.user_id == instance.flags as u32)
                        .is_some_and(SceneLight::is_animated)
                })
                .count();
            animated += section_animated;
            if section_animated > 1 {
                sections_with_two += 1;
            }
        }
    }
    assert_eq!(placed, 155, "placed light instances across the map");
    assert_eq!(animated, 23, "placed lights carrying animation tracks");
    assert_eq!(
        sections_with_two, 1,
        "exactly one section places two animated lights"
    );
}
