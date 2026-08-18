//! Level render-bundle extraction and shared inspection-runtime seeding.
//!
//! [`level_render_bundle`] turns an open [`InspectionSession`] into the exact
//! renderer-neutral placement manifest, archive asset list, and sprite-texture
//! list a frontend needs to assemble the level -- the museum serializes it to
//! the browser, the native host consumes it directly. The character and enemy
//! composition rules in here are recovered M3G behavior (`z.b`'s shared
//! `pers.m3g` component group and the archetype accessory table) and must stay
//! identical across frontends.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};
use stalker_content::{ContentDatabase, LevelId};
use stalker_engine::{
    InspectionCamera, InspectionRuntime, InspectionRuntimeError, InspectionSection,
    InspectionSession, LevelWorld,
};
use stalker_scene::compose::{
    LevelCharacterComponent, LevelPartitions, LevelPlacementEnemy, LevelPlacementInstance,
    LevelPlacementManifest, LevelPlacementPlayer, LevelPlacementResource, LevelPlacementSection,
    LevelPlacementViewpoint,
};
use stalker_scene::{Bounds, LevelInstanceKind, LevelRuntimeProfile};

use crate::camera::{profile_up_axis, Camera};

/// Everything a frontend must load to assemble one recovered level: the
/// placement manifest plus the archive names of every referenced model,
/// texture, and sprite sheet. Field names are a serialization contract with
/// the museum editor page.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelRenderBundle {
    /// The level this geometry is. A host uploads a bundle once and then
    /// draws it for as long as the campaign stays in that level, so the
    /// assembled scene has to carry the identity it was assembled under --
    /// otherwise nothing downstream can tell l0's rooms from l1's.
    pub level: LevelId,
    pub manifest: LevelPlacementManifest,
    pub assets: Vec<LevelRenderAsset>,
    pub sprite_textures: Vec<String>,
}

/// One model/override-texture pair to load, with the archive texture name of
/// each of the model's own materials in material order.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelRenderAsset {
    pub model: String,
    pub texture: Option<String>,
    pub format: String,
    pub material_textures: Vec<Option<String>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LevelBundleError(String);

impl fmt::Display for LevelBundleError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for LevelBundleError {}

type AssetKeys = BTreeMap<(String, Option<String>), ()>;

fn placement_resource(name: &str) -> LevelPlacementResource {
    LevelPlacementResource {
        name: name.to_owned(),
        sha256: (!name.is_empty()).then(|| name.to_owned()),
    }
}

fn render_asset(
    content: &ContentDatabase,
    model: String,
    texture: Option<String>,
) -> Result<LevelRenderAsset, LevelBundleError> {
    let bytes = content
        .asset(&model)
        .ok_or_else(|| LevelBundleError(format!("archive model {model} is absent")))?
        .bytes();
    let (format, scene) = if model.ends_with(".z1") {
        ("z1", stalker_scene::from_z1(bytes))
    } else if model.ends_with(".m3g") {
        ("m3g", stalker_scene::from_m3g(bytes))
    } else {
        return Err(LevelBundleError(format!(
            "archive model {model} has an unsupported format"
        )));
    };
    let scene = scene.map_err(|error| LevelBundleError(error.to_string()))?;
    Ok(LevelRenderAsset {
        model,
        texture,
        format: format.to_owned(),
        material_textures: scene
            .materials
            .iter()
            .map(|material| {
                material
                    .texture
                    .as_ref()
                    .filter(|name| content.asset(name).is_some())
                    .cloned()
            })
            .collect(),
    })
}

fn character_component(
    model: &str,
    texture: Option<&str>,
    source_user_ids: Vec<u32>,
    texture_override_user_ids: Vec<u32>,
    animation_time_ms: f32,
    asset_keys: &mut AssetKeys,
) -> LevelCharacterComponent {
    asset_keys.insert((model.to_owned(), texture.map(ToOwned::to_owned)), ());
    LevelCharacterComponent {
        model: placement_resource(model),
        texture_override: texture.map(placement_resource),
        source_user_ids,
        texture_override_user_ids,
        animation_time_ms,
        initially_visible: true,
    }
}

/// Composes the shared `pers.m3g` character group for a type-4 interactive
/// record: the twelve body nodes plus an optional accessory node, both posed
/// at the record's animation code frame.
fn special_character_components(
    model: &str,
    texture: Option<&str>,
    accessory: i8,
    animation_code: i8,
    asset_keys: &mut AssetKeys,
) -> Result<Vec<LevelCharacterComponent>, LevelBundleError> {
    let animation_code = u8::try_from(animation_code)
        .map_err(|_| LevelBundleError("negative M3G character animation code".into()))?;
    let body_ids = CHARACTER_BODY_USER_IDS.to_vec();
    let mut components = vec![character_component(
        model,
        texture,
        body_ids.clone(),
        body_ids,
        f32::from(animation_code) * 100.0,
        asset_keys,
    )];
    if accessory > 0 {
        components.push(character_component(
            model,
            None,
            vec![accessory as u32],
            Vec::new(),
            f32::from(animation_code) * 100.0,
            asset_keys,
        ));
    }
    Ok(components)
}

/// The twelve `pers.m3g` body meshes every character group duplicates
/// (`CharacterNodeId.BODY_PART_FIRST`..`BODY_PART_LAST`). These are the meshes
/// `applyEnemyBodyTexture` re-skins; everything else in the file keeps the
/// appearance the model ships with.
pub const CHARACTER_BODY_USER_IDS: [u32; 12] = [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];

/// `CharacterNodeId.PLAYER_ATTACHMENT_MESH` in `pers.m3g`.
pub const PLAYER_ATTACHMENT_USER_ID: u32 = 25;

fn third_person_player_components(asset_keys: &mut AssetKeys) -> Vec<LevelCharacterComponent> {
    let body_ids = CHARACTER_BODY_USER_IDS.to_vec();
    let mut components = vec![
        character_component(
            "pers.m3g",
            Some("pstalker.png"),
            body_ids.clone(),
            body_ids,
            0.0,
            asset_keys,
        ),
        character_component(
            "pers.m3g",
            None,
            vec![PLAYER_ATTACHMENT_USER_ID],
            Vec::new(),
            0.0,
            asset_keys,
        ),
    ];
    for component in &mut components {
        component.initially_visible = false;
    }
    components
}

/// Exclusive upper bound of the recovered enemy variant range
/// (`EnemyVariant.COUNT`).
pub const ENEMY_ARCHETYPE_COUNT: i8 = 13;

/// `applyEnemyBodyTexture`: the faction body texture an enemy variant is
/// skinned with, or `None` outside the recovered variant range.
///
/// Only eight of the twenty M3G builds package all four of these; the other
/// twelve ship and reference `pstalker.png` alone. See
/// `java/reconstruction/content/enemy-skins.toml` -- a consumer must decide
/// which tier the build it is presenting belongs to rather than assuming this
/// mapping.
pub fn enemy_body_texture_name(archetype: i8) -> Option<&'static str> {
    match archetype {
        0..=3 => Some("pbandit.png"),
        4..=6 => Some("pkiller.png"),
        7..=9 => Some("pstalker.png"),
        10..=12 => Some("psoldier.png"),
        _ => None,
    }
}

/// The four faction body textures in recovered `EnemyVariant` order, which is
/// the order [`enemy_body_texture_name`] walks.
pub const FACTION_BODY_TEXTURES: [&str; 4] =
    ["pbandit.png", "pkiller.png", "pstalker.png", "psoldier.png"];

/// One build's enemy-skin content tier: which of [`FACTION_BODY_TEXTURES`] it
/// actually packages.
///
/// `java/reconstruction/content/enemy-skins.toml` records the policy -- eight
/// M3G builds package all four skins, twelve package `pstalker.png` alone --
/// but the tier here is *derived from the payload*, exactly as the museum's
/// character exhibit derives it, so a build cannot be classified by a list that
/// has drifted from what it contains.
///
/// The single owner of the rule. Every consumer that binds an enemy skin --
/// the site exporter's level object sets and its character exhibit, and the
/// runtime's level bundle -- must resolve the name through
/// [`EnemySkinTier::body_texture_name`] rather than calling
/// [`enemy_body_texture_name`] directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnemySkinTier {
    /// Packaged flags aligned with [`FACTION_BODY_TEXTURES`].
    packaged: [bool; 4],
}

impl EnemySkinTier {
    /// Classifies a build from a packaged-asset predicate. The predicate must
    /// answer whether the build ships that exact image, not whether the name
    /// appears in its bytecode: both tiers *reference* all four names in some
    /// form, and only the packaged set separates them.
    pub fn of_build(packaged: impl Fn(&str) -> bool) -> Self {
        Self {
            packaged: FACTION_BODY_TEXTURES.map(&packaged),
        }
    }

    /// Whether this build packages a given faction skin.
    pub fn packages(&self, texture: &str) -> bool {
        FACTION_BODY_TEXTURES
            .iter()
            .zip(self.packaged)
            .any(|(name, packaged)| packaged && *name == texture)
    }

    /// The faction skins this build packages, in recovered order.
    pub fn packaged_textures(&self) -> impl Iterator<Item = &'static str> + '_ {
        FACTION_BODY_TEXTURES
            .iter()
            .zip(self.packaged)
            .filter_map(|(name, packaged)| packaged.then_some(*name))
    }

    /// The one skin every enemy wears, when the build packages exactly one.
    ///
    /// The corpus holds only the 4-skin and 1-skin tiers. A hypothetical 2- or
    /// 3-skin build is classified four-faction, matching the museum character
    /// exhibit's existing rule, because there is no recovered evidence for a
    /// substitution policy at those counts.
    pub fn single_skin(&self) -> Option<&'static str> {
        let mut packaged = self.packaged_textures();
        let first = packaged.next()?;
        packaged.next().is_none().then_some(first)
    }

    /// `"single"` or `"four-faction"`, the labels the museum publishes.
    pub fn label(&self) -> &'static str {
        if self.single_skin().is_some() {
            "single"
        } else {
            "four-faction"
        }
    }

    /// The body texture this *build* draws an enemy variant with.
    ///
    /// A single-skin build has no `pbandit.png` to bind, and the original draws
    /// every enemy with the one skin it ships, so a bandit there wears
    /// `pstalker.png`. The archetype range is still validated through
    /// [`enemy_body_texture_name`], so an out-of-range variant stays `None` in
    /// both tiers.
    pub fn body_texture_name(&self, archetype: i8) -> Option<&'static str> {
        let recovered = enemy_body_texture_name(archetype)?;
        Some(self.single_skin().unwrap_or(recovered))
    }

    /// The body texture this *build* draws a type-4 interactive character with,
    /// given the name its level object registry carries.
    ///
    /// Enemies are not the only characters wearing a faction skin, and this is
    /// the path that escaped the tier. `applyInteractiveCharacterTexture` reads
    /// `World.objectTexturePaths[objectId]` verbatim in the four-faction
    /// builds. The single-skin builds compiled that lookup away: in
    /// `nokia-6230i_cz.jar` the method binds the literal `"pstalker.png"` and
    /// `loadInteractiveCharacterModel` no longer passes it an object id at all
    /// -- the same rewrite that turned `applyEnemyBodyTexture`'s variant table
    /// into one constant.
    ///
    /// The registry is byte-identical across the lineage
    /// (`sha256:a827b319...`) and names `pbandit.png`, `pkiller.png` and
    /// `psoldier.png` for six of its type-4 objects, none of which a
    /// single-skin build packages. Honouring it there binds a texture that is
    /// not in the archive, which is what drew those characters untextured.
    pub fn character_texture_name<'a>(&self, recovered: &'a str) -> &'a str {
        self.single_skin().unwrap_or(recovered)
    }
}

/// `attachEnemyWeaponModel`: the single weapon mesh user ID an enemy variant
/// adds to its character group. The three recovered weapon meshes are 22-24;
/// every other mesh in `pers.m3g` stays out of an enemy group or is duplicated
/// with rendering disabled.
pub fn enemy_weapon_user_id(archetype: i8) -> Option<u32> {
    let mesh = match archetype {
        0 => 22,
        1..=3 => archetype + 21,
        4..=6 => archetype + 18,
        7..=9 => archetype + 15,
        10..=12 => archetype + 12,
        _ => return None,
    };
    u32::try_from(mesh).ok()
}

/// `attachEnemyWeaponModel`'s second assignment: the `WeaponSlot` an enemy
/// variant records in `enemyWeaponTypeBySlot`, which its attack logic then
/// reads. Variant 0 is the only one that records the unarmed slot while still
/// attaching the slot-1 mesh.
pub fn enemy_weapon_slot(archetype: i8) -> Option<i8> {
    match archetype {
        0 => Some(0),
        1..=3 => Some(archetype),
        4..=6 => Some(archetype - 3),
        7..=9 => Some(archetype - 6),
        10..=12 => Some(archetype - 9),
        _ => None,
    }
}

/// The weapon a `WeaponSlot` holds, as `WeaponSlot` names them.
pub fn weapon_slot_name(slot: i8) -> Option<&'static str> {
    match slot {
        stalker_engine::items::weapon_slot::PISTOL => Some("Fort-12 pistol"),
        stalker_engine::items::weapon_slot::AK_47 => Some("AK-47"),
        stalker_engine::items::weapon_slot::GROZA_OC_14 => Some("OC-14 Groza"),
        stalker_engine::items::weapon_slot::ENFIELD_L85S => Some("Enfield L85S"),
        _ => None,
    }
}

/// The recovered enemy archetype table: body texture plus accessory user ID.
///
/// `tier` is the build's own enemy-skin tier, so a single-skin build binds the
/// skin it actually packages instead of a `pbandit.png` that is not in the
/// archive and would render the model black.
fn enemy_components(
    archetype: i8,
    tier: EnemySkinTier,
    asset_keys: &mut AssetKeys,
) -> Result<Vec<LevelCharacterComponent>, LevelBundleError> {
    let texture = tier
        .body_texture_name(archetype)
        .ok_or_else(|| LevelBundleError("unsupported M3G enemy archetype".into()))?;
    let accessory = enemy_weapon_user_id(archetype)
        .ok_or_else(|| LevelBundleError("unsupported M3G enemy archetype".into()))?;
    let body_ids = CHARACTER_BODY_USER_IDS.to_vec();
    Ok(vec![
        character_component(
            "pers.m3g",
            Some(texture),
            body_ids.clone(),
            body_ids,
            0.0,
            asset_keys,
        ),
        character_component(
            "pers.m3g",
            None,
            vec![accessory],
            Vec::new(),
            0.0,
            asset_keys,
        ),
    ])
}

/// Renderer-neutral placement data and exact archive asset names for a level
/// viewer, extracted from an open read-only inspection. Thin adapter over
/// [`world_render_bundle`]: inspection and play feed the renderer through the
/// same generalized path.
pub fn level_render_bundle(
    session: &InspectionSession,
    profile: LevelRuntimeProfile,
) -> Result<LevelRenderBundle, LevelBundleError> {
    world_render_bundle(session.level_world(), session.content(), profile)
}

/// Renderer-neutral placement data and exact archive asset names for any
/// consumer of the one shared level construction (`LevelWorld::build`) --
/// the museum's read-only inspection and the live `GameSession` alike. The
/// frontend only decodes the named texture bytes; all placement, camera, and
/// room state remains here in Rust. Dynamic gameplay state (camera pose,
/// enemy positions and visibility) rides separately in
/// [`crate::Presentation::extract_game_frame`].
pub fn world_render_bundle(
    world: &LevelWorld,
    content: &ContentDatabase,
    profile: LevelRuntimeProfile,
) -> Result<LevelRenderBundle, LevelBundleError> {
    let level = world.map();
    let graph = level
        .placement_graph(profile)
        .map_err(|error| LevelBundleError(error.to_string()))?;
    let mut asset_keys = AssetKeys::new();
    // Derived from this build's own payload, exactly as the museum's character
    // exhibit derives it, so a single-skin build's enemies bind the skin it
    // ships instead of an absent `pbandit.png`.
    let skin_tier = EnemySkinTier::of_build(|texture| {
        content
            .asset(texture)
            .is_some_and(|asset| asset.kind == stalker_content::AssetKind::TexturePng)
    });
    let mut sprite_textures = BTreeMap::<String, ()>::new();
    let target_marker =
        (profile == LevelRuntimeProfile::M3g && content.asset("blood.png").is_some()).then(|| {
            sprite_textures.insert("blood.png".to_owned(), ());
            placement_resource("blood.png")
        });
    let third_person_player = world
        .level_id()
        .as_str()
        .strip_prefix("levels/l")
        .and_then(|suffix| suffix.parse::<usize>().ok())
        .and_then(|location| {
            stalker_engine::locations::THIRD_PERSON_TRANSITION_BY_LOCATION.get(location)
        })
        .copied()
        .unwrap_or(false)
        && profile == LevelRuntimeProfile::M3g;
    let sections = graph
        .sections
        .into_iter()
        .map(|placement_section| {
            let source = level.sections.get(placement_section.index).ok_or_else(|| {
                LevelBundleError(format!(
                    "level section {} is absent",
                    placement_section.index
                ))
            })?;
            let instances = placement_section
                .instances
                .into_iter()
                .map(|instance| {
                    let model = (!instance.model.is_empty() && instance.model != "*")
                        .then_some(instance.model.clone());
                    let recovered_texture = (!instance.texture.is_empty()
                        && instance.texture != "null.png")
                        .then_some(instance.texture.clone());
                    let texture = recovered_texture
                        .clone()
                        .filter(|name| content.asset(name).is_some());
                    if instance.object_type == 1 {
                        if let Some(texture) = texture.as_ref() {
                            sprite_textures.insert(texture.clone(), ());
                        }
                    } else if let Some(model) = model.as_ref() {
                        asset_keys.insert((model.clone(), texture.clone()), ());
                    }
                    let character_components = if instance.object_type == 4 {
                        // The skin an interactive character *wears* is its
                        // build's, not the shared object registry's: a
                        // single-skin build compiled the registry lookup away
                        // and binds `pstalker.png`. Resolve from the recovered
                        // name rather than from `texture`, which has already
                        // dropped the registry names such a build never
                        // packages.
                        special_character_components(
                            model.as_deref().unwrap_or("pers.m3g"),
                            recovered_texture
                                .as_deref()
                                .map(|name| skin_tier.character_texture_name(name))
                                .filter(|name| content.asset(name).is_some()),
                            instance.render_mode,
                            instance.flags,
                            &mut asset_keys,
                        )?
                    } else {
                        Vec::new()
                    };
                    Ok(LevelPlacementInstance {
                        interactive_index: (instance.kind == LevelInstanceKind::Interactive)
                            .then_some(instance.kind_index),
                        object_type: instance.object_type,
                        render_mode: instance.render_mode,
                        flags: instance.flags,
                        model: placement_resource(model.as_deref().unwrap_or("")),
                        texture: placement_resource(texture.as_deref().unwrap_or("")),
                        source_user_ids: if instance.object_type == 3 {
                            vec![u32::try_from(instance.flags).map_err(|_| {
                                LevelBundleError("M3G mesh object has a negative user ID".into())
                            })?]
                        } else {
                            Vec::new()
                        },
                        texture_override_user_ids: Vec::new(),
                        sprite: instance.sprite,
                        animation_time_ms: 0.0,
                        character_components,
                        transform: instance.transform,
                    })
                })
                .collect::<Result<Vec<_>, LevelBundleError>>()?;
            let enemies = source
                .enemies
                .iter()
                .map(|enemy| {
                    let components = enemy_components(enemy.archetype, skin_tier, &mut asset_keys)?;
                    Ok(LevelPlacementEnemy {
                        transform: enemy.placement_transform(profile),
                        components,
                    })
                })
                .collect::<Result<Vec<_>, LevelBundleError>>()?;
            let viewpoints = source
                .viewpoints
                .iter()
                .enumerate()
                .map(|(index, _)| {
                    source
                        .viewpoint_camera_pose(profile, index)
                        .map(|camera| LevelPlacementViewpoint { index, camera })
                        .ok_or_else(|| {
                            LevelBundleError(format!(
                                "level section {} viewpoint {index} has no camera pose",
                                source.index
                            ))
                        })
                })
                .collect::<Result<Vec<_>, LevelBundleError>>()?;
            Ok(LevelPlacementSection {
                index: source.index,
                ambient_light_color: source.ambient_light_color,
                ambient_light_intensity: source.ambient_light_intensity,
                background_color: source.background_color,
                viewpoints,
                instances,
                enemies,
                player: third_person_player.then(|| LevelPlacementPlayer {
                    transform: stalker_scene::NodeTransform::default(),
                    components: third_person_player_components(&mut asset_keys),
                }),
                target_marker: target_marker.clone(),
            })
        })
        .collect::<Result<Vec<_>, LevelBundleError>>()?;
    let assets = asset_keys
        .into_keys()
        .map(|(model, texture)| render_asset(content, model, texture))
        .collect::<Result<Vec<_>, LevelBundleError>>()?;
    Ok(LevelRenderBundle {
        level: world.level_id().clone(),
        manifest: LevelPlacementManifest {
            runtime_profile: profile,
            initial_section_index: level.initial_section_index,
            initial_viewpoint_index: level.initial_viewpoint_index,
            sections,
        },
        assets,
        sprite_textures: sprite_textures.into_keys().collect(),
    })
}

/// Seeds the shared [`InspectionSection`] list for an assembled level: each
/// room's default camera is the shared orbit framing of its assembled bounds,
/// and each viewpoint enters at its recovered position and initial yaw.
pub fn level_inspection_sections(
    manifest: &LevelPlacementManifest,
    partitions: &LevelPartitions,
) -> Vec<InspectionSection> {
    let up = profile_up_axis(manifest.runtime_profile);
    manifest
        .sections
        .iter()
        .map(|section| {
            let bounds = partitions
                .section(section.index)
                .map(|partition| partition.bounds)
                .unwrap_or(Bounds {
                    minimum: [0.0; 3],
                    maximum: [0.0; 3],
                    center: [0.0; 3],
                    radius: 1.0,
                });
            InspectionSection {
                index: section.index,
                default_camera: Camera::new(bounds, up).inspection_pose(),
                viewpoints: section
                    .viewpoints
                    .iter()
                    .map(|viewpoint| {
                        (
                            viewpoint.index,
                            InspectionCamera {
                                position: viewpoint.camera.position,
                                yaw_degrees: viewpoint.camera.yaw_degrees,
                                pitch_degrees: 0.0,
                                free_flight: false,
                            },
                        )
                    })
                    .collect::<BTreeMap<_, _>>(),
                entry_viewpoint: None,
            }
            .with_recovered_entry(
                (manifest.initial_section_index == Some(section.index))
                    .then_some(manifest.initial_viewpoint_index)
                    .flatten(),
            )
        })
        .collect()
}

/// Builds the single shared navigation owner for an assembled level, entering
/// the manifest's initial viewpoint when the caller starts in its section.
pub fn level_inspection_runtime(
    manifest: &LevelPlacementManifest,
    partitions: &LevelPartitions,
    initial_section_index: usize,
) -> Result<InspectionRuntime, InspectionRuntimeError> {
    let initial_viewpoint = (manifest.initial_section_index == Some(initial_section_index))
        .then_some(manifest.initial_viewpoint_index)
        .flatten();
    InspectionRuntime::new(
        level_inspection_sections(manifest, partitions),
        initial_section_index,
        initial_viewpoint,
    )
}
