//! Level-scene composition shared by the WASM museum and the native host.
//!
//! Extracted from `stalker-web` so both frontends assemble a recovered level
//! from one exact placement manifest through **one** implementation: every
//! section's recovered source-node selections, character components, sprites,
//! and lights are flattened into a single resident scene whose section ranges
//! stay explicit, so a room switch is a range selection rather than a rebuild.
//!
//! The only platform-specific part of that pipeline is *what a decoded texture
//! is* -- a browser `ImageBitmap` on WASM, decoded RGBA bytes natively -- so
//! texture handles are a generic parameter `T` carried alongside the assembled
//! materials in slot order. Everything else (placement math, animation phase
//! offsets, light adoption, sprite shapes, partition ranges) is computed here.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::ops::Range;
use std::rc::Rc;

use crate::{
    Bounds, LevelObjectType, LevelRuntimeProfile, LevelViewpointCameraPose, NodeTransform,
    ScaledSprite, Scene, SceneError, SceneLight, StaticSceneInstance, UpAxis,
};

/// Renderer-neutral placement manifest for one recovered level build.
///
/// Field names are a serialization contract with the museum site payloads and
/// the editor bundle; do not rename them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelPlacementManifest {
    pub runtime_profile: LevelRuntimeProfile,
    #[serde(default)]
    pub initial_section_index: Option<usize>,
    #[serde(default)]
    pub initial_viewpoint_index: Option<usize>,
    pub sections: Vec<LevelPlacementSection>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelPlacementSection {
    pub index: usize,
    pub ambient_light_color: u32,
    pub ambient_light_intensity: f32,
    pub background_color: u32,
    #[serde(default)]
    pub viewpoints: Vec<LevelPlacementViewpoint>,
    pub instances: Vec<LevelPlacementInstance>,
    #[serde(default)]
    pub enemies: Vec<LevelPlacementEnemy>,
    /// The recovered third-person player group. It is resident but hidden
    /// until a scripted transition supplies its live pose.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player: Option<LevelPlacementPlayer>,
    /// The resident `blood.png` Sprite3D used as the enemy target marker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_marker: Option<LevelPlacementResource>,
    /// The resident `wm.png` Sprite3D used as the enemy muzzle flash. Sibling of
    /// [`Self::target_marker`], created alongside it by `loadCombatEffectSprites`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub muzzle_flash: Option<LevelPlacementResource>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelPlacementViewpoint {
    pub index: usize,
    pub camera: LevelViewpointCameraPose,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelPlacementInstance {
    /// Index in the owning section's interactive-record array. Only type-4
    /// character placements consume it today; retaining the recovered owner
    /// lets gameplay target the exact posed geometry instead of guessing from
    /// the placement origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub interactive_index: Option<usize>,
    pub object_type: i8,
    pub render_mode: i8,
    pub flags: i8,
    pub model: LevelPlacementResource,
    pub texture: LevelPlacementResource,
    #[serde(default)]
    pub source_user_ids: Vec<u32>,
    #[serde(default)]
    pub texture_override_user_ids: Vec<u32>,
    pub sprite: Option<ScaledSprite>,
    #[serde(default)]
    pub animation_time_ms: f32,
    #[serde(default)]
    pub character_components: Vec<LevelCharacterComponent>,
    pub transform: Option<NodeTransform>,
}

impl LevelPlacementInstance {
    pub const fn object_type_kind(&self) -> LevelObjectType {
        LevelObjectType::from_raw(self.object_type)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelPlacementEnemy {
    pub transform: NodeTransform,
    pub components: Vec<LevelCharacterComponent>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelPlacementPlayer {
    pub transform: NodeTransform,
    pub components: Vec<LevelCharacterComponent>,
}

/// Semantic role of one model inside a composed character group.
///
/// Older placement manifests omitted this field, so it remains optional at
/// the serialization boundary. New exporters retain it instead of relying on
/// source-node IDs to reconstruct body/weapon ownership later.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LevelCharacterComponentRole {
    Body,
    WeaponOrAccessory,
    MuzzleFlash,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelCharacterComponent {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<LevelCharacterComponentRole>,
    pub model: LevelPlacementResource,
    pub texture_override: Option<LevelPlacementResource>,
    #[serde(default)]
    pub source_user_ids: Vec<u32>,
    #[serde(default)]
    pub texture_override_user_ids: Vec<u32>,
    #[serde(default)]
    pub animation_time_ms: f32,
    /// Scripted-player weapon slot (AK 1, Groza 2, L85 3). `None` identifies
    /// the body/accessory primitives that stay visible for every walk weapon.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub player_weapon_slot: Option<i8>,
    /// Scripted-player armor selector: the raw armor item types this body
    /// variant is shown for (`-1` covers the unarmored walk). Empty
    /// identifies primitives that stay visible whatever suit is equipped —
    /// weapons, the attachment, and single-variant bodies.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub player_armor_items: Vec<i16>,
    pub initially_visible: bool,
}

/// A named archive resource plus the key the asset table is indexed by.
///
/// Site-exported manifests key assets by content SHA-256; JAR-backed viewers
/// key them by exact archive name. Either way the key rides in `sha256`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelPlacementResource {
    pub name: String,
    pub sha256: Option<String>,
    /// Viewer-residency identity when the same model bytes are paired with
    /// different complete material-texture sets. Native single-build callers
    /// omit it and continue to key by the source resource itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub asset_key: Option<String>,
}

impl LevelPlacementResource {
    fn asset_key(&self) -> Option<&String> {
        self.asset_key.as_ref().or(self.sha256.as_ref())
    }
}

/// One parsed model plus its decoded texture handles, keyed by
/// `(model_key, texture_key)` in [`assemble_level_scene`]'s asset table.
///
/// `material_texture_images` holds one handle per source-scene material in
/// material order; `texture_override_image` replaces them where the placement
/// declares an override. `None` handles become the untextured white pixel in
/// the renderer.
pub struct LevelModelAsset<T> {
    pub scene: Rc<Scene>,
    pub texture_override_image: Option<T>,
    pub material_texture_images: Vec<Option<T>>,
}

/// A primitive whose vertices must be re-evaluated from its *source* scene at
/// its own Java-derived phase offset rather than from the flattened combined
/// scene.
#[derive(Clone)]
pub struct LivePrimitive {
    pub source_scene: Rc<Scene>,
    pub source_primitive_index: usize,
    pub placement: NodeTransform,
    pub runtime_profile: LevelRuntimeProfile,
    pub phase_offset_ms: f32,
}

impl LivePrimitive {
    pub fn source_time_ms(&self, world_time_ms: f32) -> f32 {
        world_time_ms + self.phase_offset_ms
    }
}

/// Resident ranges of one uploaded level section. A room switch selects these
/// ranges; it never re-uploads geometry or lights.
#[derive(Clone, Debug)]
pub struct LevelSectionPartition {
    pub index: usize,
    pub primitive_range: Range<usize>,
    pub light_range: Range<usize>,
    pub bounds: Bounds,
    pub background_color: u32,
}

/// One resident *build* of a level: the slots of [`LevelPartitions::sections`]
/// that came from that build's own placement manifest.
///
/// Same-profile builds occupy the same recovered coordinates; cross-profile
/// builds express that same map in their own M3G or Mascot basis. In either
/// case they cannot be drawn together. Residency is a selection of the same
/// shape a room switch already is: every build is uploaded once, and one is
/// drawn.
#[derive(Clone, Debug)]
pub struct LevelBuildPartition {
    /// The exported object-set id (`set-0`), which is what the museum's build
    /// lens resolves an archive name to.
    pub id: String,
    /// Runtime coordinate/lighting profile used by this build. Mixed-profile
    /// maps remain resident together, but only the selected profile controls
    /// the camera basis and movement scale.
    pub runtime_profile: LevelRuntimeProfile,
    /// Slots of [`LevelPartitions::sections`] belonging to this build.
    pub section_slots: Range<usize>,
    /// Every primitive of those sections. Contiguous, because builds are
    /// appended whole.
    pub primitive_range: Range<usize>,
}

#[derive(Clone, Debug)]
pub struct LevelPartitions {
    pub sections: Vec<LevelSectionPartition>,
    /// The resident builds, in the order they were assembled. Never empty for
    /// an assembled level; a standalone scene has no `LevelPartitions` at all.
    pub builds: Vec<LevelBuildPartition>,
}

impl LevelPartitions {
    /// The partitions of an assembly holding exactly one build.
    pub fn single_build(id: impl Into<String>, sections: Vec<LevelSectionPartition>) -> Self {
        Self::single_build_with_profile(id, LevelRuntimeProfile::M3g, sections)
    }

    /// The partitions of one build whose runtime profile is known.
    pub fn single_build_with_profile(
        id: impl Into<String>,
        runtime_profile: LevelRuntimeProfile,
        sections: Vec<LevelSectionPartition>,
    ) -> Self {
        let primitive_end = sections
            .last()
            .map_or(0, |section| section.primitive_range.end);
        let primitive_start = sections
            .first()
            .map_or(0, |section| section.primitive_range.start);
        let builds = vec![LevelBuildPartition {
            id: id.into(),
            runtime_profile,
            section_slots: 0..sections.len(),
            primitive_range: primitive_start..primitive_end,
        }];
        Self { sections, builds }
    }

    /// The resident build occupying `build_slot`.
    pub fn build(&self, build_slot: usize) -> Option<&LevelBuildPartition> {
        self.builds.get(build_slot)
    }

    /// The slot of the resident build exported as `id`.
    pub fn build_slot(&self, id: &str) -> Option<usize> {
        self.builds.iter().position(|build| build.id == id)
    }

    /// The sections of one resident build, in recovered order.
    pub fn build_sections(&self, build_slot: usize) -> &[LevelSectionPartition] {
        match self.builds.get(build_slot) {
            Some(build) => &self.sections[build.section_slots.clone()],
            None => &[],
        }
    }

    /// Bounds of one resident build only. Mixed M3G/Mascot residency spans
    /// two differently scaled coordinate bases, so the combined scene bounds
    /// are not a valid clipping or movement scale for either selection.
    pub fn build_bounds(&self, build_slot: usize) -> Option<Bounds> {
        let mut sections = self.build_sections(build_slot).iter();
        let first = sections.next()?.bounds;
        let (minimum, maximum) = sections.fold(
            (first.minimum, first.maximum),
            |(mut minimum, mut maximum), section| {
                for axis in 0..3 {
                    minimum[axis] = minimum[axis].min(section.bounds.minimum[axis]);
                    maximum[axis] = maximum[axis].max(section.bounds.maximum[axis]);
                }
                (minimum, maximum)
            },
        );
        let center = [
            (minimum[0] + maximum[0]) * 0.5,
            (minimum[1] + maximum[1]) * 0.5,
            (minimum[2] + maximum[2]) * 0.5,
        ];
        let radius = glam::Vec3::from_array(maximum)
            .distance(glam::Vec3::from_array(center))
            .max(0.0001);
        Some(Bounds {
            minimum,
            maximum,
            center,
            radius,
        })
    }

    /// The section carrying recovered index `section_index` **within** one
    /// resident build.
    ///
    /// The build has to be named: every resident build repeats the same
    /// recovered section indices, so an unscoped lookup would answer with
    /// whichever build happened to be assembled first.
    pub fn section_in_build(
        &self,
        build_slot: usize,
        section_index: usize,
    ) -> Option<&LevelSectionPartition> {
        self.build_sections(build_slot)
            .iter()
            .find(|section| section.index == section_index)
    }

    /// The section carrying recovered index `section_index`, for an assembly
    /// holding exactly one build.
    ///
    /// Refuses -- `None` -- as soon as a second build is resident, because
    /// every build repeats the same recovered section indices and answering
    /// with whichever build was assembled first would be a silently wrong
    /// room. Multi-build callers name their build through
    /// [`LevelPartitions::section_in_build`]; the native game and desktop
    /// hosts load one build at a time and are unaffected.
    pub fn section(&self, section_index: usize) -> Option<&LevelSectionPartition> {
        if self.builds.len() > 1 {
            return None;
        }
        self.sections
            .iter()
            .find(|section| section.index == section_index)
    }

    /// The partition slot whose recovered sky is resident for an eye at `eye`:
    /// the room whose recovered bounds contain it.
    ///
    /// The game only ever has one sublevel loaded, so it only ever has one sky.
    /// The museum's whole-level scope holds every room at once, and the
    /// recovered stand-in for "the loaded sublevel" is the room the camera is
    /// standing in. Rooms whose axis-aligned bounds overlap are resolved by
    /// taking the tightest one containing the eye, so a large room enclosing a
    /// small one yields the small one; ties fall to the lowest slot so a frame
    /// is never order-dependent.
    ///
    /// `None` when the eye is outside every room. That is a vantage the game
    /// never had -- the museum's free camera reaches it, the fixed cameras
    /// could not -- and drawing a room-enclosing box from outside would hide
    /// the very arrangement the visitor flew out to see.
    ///
    /// Only the selected build's rooms are considered. Every resident build of
    /// a level repeats the same rooms at the same coordinates, so searching all
    /// of them would answer with a room the frame is not drawing.
    ///
    /// Renderer-neutral, because the CPU reference renderer draws whole-level
    /// stills and must resolve the same one sky.
    pub fn sky_section_slot(&self, build_slot: usize, eye: glam::Vec3) -> Option<usize> {
        let offset = self
            .build(build_slot)
            .map_or(0, |build| build.section_slots.start);
        self.build_sections(build_slot)
            .iter()
            .enumerate()
            .map(|(slot, section)| (slot + offset, section))
            .filter(|(_, section)| bounds_contain(&section.bounds, eye))
            .min_by(|(left_slot, left), (right_slot, right)| {
                bounds_volume(&left.bounds)
                    .total_cmp(&bounds_volume(&right.bounds))
                    .then(left_slot.cmp(right_slot))
            })
            .map(|(slot, _)| slot)
    }

    /// Partition slot owning each of `primitive_count` resident primitives,
    /// aligned with `sections`. Whole-level rendering binds each draw to its
    /// *owning* room's lights, so it needs this map rather than the active
    /// section. Primitives outside every partition (standalone scenes) map to
    /// `None`.
    pub fn primitive_slots(&self, primitive_count: usize) -> Vec<Option<usize>> {
        (0..primitive_count)
            .map(|primitive_index| {
                self.sections
                    .iter()
                    .position(|partition| partition.primitive_range.contains(&primitive_index))
            })
            .collect()
    }
}

fn bounds_contain(bounds: &Bounds, point: glam::Vec3) -> bool {
    (0..3).all(|axis| point[axis] >= bounds.minimum[axis] && point[axis] <= bounds.maximum[axis])
}

fn bounds_volume(bounds: &Bounds) -> f32 {
    (0..3)
        .map(|axis| (bounds.maximum[axis] - bounds.minimum[axis]).max(0.0))
        .product()
}

/// Every section of a level flattened into one GPU-ready scene, with the
/// per-material texture handles in slot order and the section partitions that
/// make room switching a resident range selection.
pub struct AssembledLevelScene<T> {
    pub scene: Scene,
    pub texture_images: Vec<Option<T>>,
    pub live_primitives: Vec<Option<LivePrimitive>>,
    /// Per-primitive sky identity: the Z1 threshold-zero material rule unioned
    /// with the placement-name rule ([`crate::is_sky_model_name`]) that covers
    /// the Mascot sky models whose materials carry no Z1 marker. Sky meshes
    /// are room-enclosing boxes, so whole-level views need this map to keep
    /// one room's sky from occluding its neighbours.
    pub sky_primitives: Vec<bool>,
    /// Per-primitive enemy identity: the index of the placed enemy record
    /// (within its owning section's enemy list) that composed this primitive,
    /// `None` for everything else. A live game drives per-enemy visibility
    /// and positions through this map; the archival museum ignores it.
    pub enemy_primitives: Vec<Option<usize>>,
    /// Per-primitive character identity. The recovered runtime poses these at
    /// a fixed animation frame rather than looping.
    pub character_primitives: Vec<bool>,
    /// The owning interactive-record index for character primitives when the
    /// manifest came from a semantic live level. Archival manifests predating
    /// this metadata retain their character identity and carry `None` here.
    pub interactive_character_primitives: Vec<Option<usize>>,
    /// Per-primitive membership of the scripted third-person player group.
    pub player_primitives: Vec<bool>,
    /// Weapon slot for scripted-player weapon primitives. Meaningful only
    /// where `player_primitives` is true; body primitives carry `None`.
    pub player_weapon_slots: Vec<Option<i8>>,
    /// Armor item types selecting scripted-player body primitives; empty
    /// where the primitive shows for every equipped suit.
    pub player_armor_selectors: Vec<Vec<i16>>,
    /// Per-primitive membership of the resident blood target-marker sprite.
    pub target_marker_primitives: Vec<bool>,
    /// Per-primitive membership of the resident `wm.png` muzzle-flash sprite,
    /// the target marker's additive sibling.
    pub muzzle_flash_primitives: Vec<bool>,
    pub partitions: LevelPartitions,
}

impl<T> AssembledLevelScene<T> {
    /// Bounds of each type-4 interactive's actually drawn, fixed-pose
    /// character geometry, indexed as `[section][interactive]`.
    ///
    /// These vertices have already been deformed at the record's animation
    /// frame and placed in world space. Consequently a lying body produces a
    /// lying target around the visible model instead of the recovered upright
    /// box around its placement origin.
    pub fn interactive_character_bounds(&self) -> Vec<Vec<Option<Bounds>>> {
        let section_count = self
            .partitions
            .sections
            .iter()
            .map(|section| section.index + 1)
            .max()
            .unwrap_or(0);
        let mut result = vec![Vec::new(); section_count];
        for section in &self.partitions.sections {
            for primitive_index in section.primitive_range.clone() {
                let Some(interactive_index) = self
                    .interactive_character_primitives
                    .get(primitive_index)
                    .copied()
                    .flatten()
                else {
                    continue;
                };
                let Some(primitive) = self.scene.primitives.get(primitive_index) else {
                    continue;
                };
                let section_bounds = &mut result[section.index];
                if section_bounds.len() <= interactive_index {
                    section_bounds.resize(interactive_index + 1, None);
                }
                for vertex in &primitive.vertices {
                    let bounds = section_bounds[interactive_index].get_or_insert(Bounds {
                        minimum: vertex.position,
                        maximum: vertex.position,
                        center: vertex.position,
                        radius: 0.0,
                    });
                    for axis in 0..3 {
                        bounds.minimum[axis] = bounds.minimum[axis].min(vertex.position[axis]);
                        bounds.maximum[axis] = bounds.maximum[axis].max(vertex.position[axis]);
                    }
                }
            }
            for bounds in result[section.index].iter_mut().flatten() {
                bounds.center =
                    std::array::from_fn(|axis| (bounds.minimum[axis] + bounds.maximum[axis]) * 0.5);
                bounds.radius = (0..3)
                    .map(|axis| (bounds.maximum[axis] - bounds.center[axis]).powi(2))
                    .sum::<f32>()
                    .sqrt();
            }
        }
        result
    }
}

/// What placed a scene seed: an ordinary instance, a type-4 character
/// composition, or one of the section's enemy records.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum SeedOrigin {
    #[default]
    Instance,
    Character(Option<usize>),
    Enemy(usize),
    Player(Option<i8>),
}

struct LevelSceneSeed {
    scene: Rc<Scene>,
    transform: NodeTransform,
    source_user_ids: Vec<u32>,
    texture_override: Option<String>,
    texture_override_user_ids: Vec<u32>,
    animation_time_ms: f32,
    /// Placement-name sky identity (`crate::is_sky_model_name`), covering the
    /// Mascot sky models whose materials carry no Z1 marker.
    is_sky: bool,
    origin: SeedOrigin,
    /// [`LevelCharacterComponent::player_armor_items`], carried beside the
    /// `Copy` origin tag.
    player_armor_items: Vec<i16>,
}

impl LevelSceneSeed {
    fn is_live(&self) -> bool {
        self.scene.animation_duration_ms.is_some()
    }

    fn includes(&self, primitive: &crate::Primitive) -> bool {
        self.source_user_ids.is_empty()
            || primitive
                .source_user_id
                .is_some_and(|user_id| self.source_user_ids.contains(&user_id))
    }
}

struct LevelInstanceDefinition<'a> {
    model: &'a LevelPlacementResource,
    texture_override: Option<&'a LevelPlacementResource>,
    transform: &'a NodeTransform,
    source_user_ids: &'a [u32],
    texture_override_user_ids: &'a [u32],
    animation_time_ms: f32,
    origin: SeedOrigin,
    player_armor_items: &'a [i16],
}

fn append_level_model_instance<T: Clone>(
    scene_seeds: &mut Vec<LevelSceneSeed>,
    expanded_texture_images: &mut Vec<Option<T>>,
    assets: &HashMap<(String, String), LevelModelAsset<T>>,
    definition: LevelInstanceDefinition<'_>,
) {
    let Some(model_key) = definition.model.asset_key() else {
        return;
    };
    let texture_key = definition
        .texture_override
        .and_then(|texture| texture.sha256.as_deref())
        .unwrap_or_default();
    let Some(asset) = assets.get(&(model_key.clone(), texture_key.to_owned())) else {
        return;
    };
    for material_index in 0..asset.scene.materials.len() {
        let override_selected = definition.texture_override_user_ids.is_empty()
            || asset.scene.primitives.iter().any(|primitive| {
                primitive.material_index == material_index
                    && primitive.source_user_id.is_some_and(|user_id| {
                        definition.texture_override_user_ids.contains(&user_id)
                    })
            });
        let image = if !texture_key.is_empty() && override_selected {
            asset.texture_override_image.clone()
        } else {
            asset
                .material_texture_images
                .get(material_index)
                .cloned()
                .flatten()
        };
        expanded_texture_images.push(image);
    }
    scene_seeds.push(LevelSceneSeed {
        scene: Rc::clone(&asset.scene),
        transform: definition.transform.clone(),
        source_user_ids: definition.source_user_ids.to_vec(),
        texture_override: (!texture_key.is_empty()).then(|| texture_key.to_owned()),
        texture_override_user_ids: definition.texture_override_user_ids.to_vec(),
        animation_time_ms: definition.animation_time_ms,
        is_sky: crate::is_sky_model_name(&definition.model.name),
        origin: definition.origin,
        player_armor_items: definition.player_armor_items.to_vec(),
    });
}

/// One assembled section: its flattened scene, the texture handle for each
/// material slot, the live-primitive map for animated sources, and the
/// per-primitive sky, enemy, and character identities.
pub type AssembledLevelSection<T> = (
    Scene,
    Vec<Option<T>>,
    Vec<Option<LivePrimitive>>,
    Vec<bool>,
    Vec<Option<usize>>,
    Vec<bool>,
    Vec<Option<usize>>,
    Vec<bool>,
    Vec<Option<i8>>,
    Vec<Vec<i16>>,
    Vec<bool>,
    Vec<bool>,
);

/// Builds one archival room from an exact build-bound placement manifest. It
/// composes recovered source-node selections, character components, sprites,
/// and lights while retaining source animation and Java-derived phase offsets.
/// Dynamic gameplay state is intentionally not simulated.
pub fn assemble_level_section<T: Clone>(
    manifest: &LevelPlacementManifest,
    section_index: usize,
    assets: &HashMap<(String, String), LevelModelAsset<T>>,
    sprite_textures: &HashMap<String, T>,
) -> Result<AssembledLevelSection<T>, SceneError> {
    let section = manifest
        .sections
        .iter()
        .find(|section| section.index == section_index)
        .ok_or_else(|| SceneError(format!("level section {section_index} is absent")))?;
    let mut scene_seeds: Vec<LevelSceneSeed> = Vec::new();
    let mut texture_images = Vec::new();
    for instance in &section.instances {
        if matches!(
            instance.object_type_kind(),
            LevelObjectType::ScaledSprite | LevelObjectType::M3gLight
        ) {
            continue;
        }
        let Some(transform) = instance.transform.as_ref() else {
            continue;
        };
        if !instance.character_components.is_empty() {
            for component in &instance.character_components {
                if !component.initially_visible {
                    continue;
                }
                append_level_model_instance(
                    &mut scene_seeds,
                    &mut texture_images,
                    assets,
                    LevelInstanceDefinition {
                        model: &component.model,
                        texture_override: component.texture_override.as_ref(),
                        transform,
                        source_user_ids: &component.source_user_ids,
                        texture_override_user_ids: &component.texture_override_user_ids,
                        animation_time_ms: component.animation_time_ms,
                        origin: SeedOrigin::Character(instance.interactive_index),
                        player_armor_items: &[],
                    },
                );
            }
            continue;
        }
        append_level_model_instance(
            &mut scene_seeds,
            &mut texture_images,
            assets,
            LevelInstanceDefinition {
                model: &instance.model,
                texture_override: Some(&instance.texture),
                transform,
                source_user_ids: &instance.source_user_ids,
                texture_override_user_ids: &instance.texture_override_user_ids,
                animation_time_ms: instance.animation_time_ms,
                origin: SeedOrigin::Instance,
                player_armor_items: &[],
            },
        );
    }
    // The museum shows every recovered spawn in the selected section as an
    // archival overlay. Runtime visibility still depends on viewpoint/combat
    // state, which is preserved in the manifest rather than guessed here.
    for (enemy_index, enemy) in section.enemies.iter().enumerate() {
        for component in &enemy.components {
            if !component.initially_visible {
                continue;
            }
            append_level_model_instance(
                &mut scene_seeds,
                &mut texture_images,
                assets,
                LevelInstanceDefinition {
                    model: &component.model,
                    texture_override: component.texture_override.as_ref(),
                    transform: &enemy.transform,
                    source_user_ids: &component.source_user_ids,
                    texture_override_user_ids: &component.texture_override_user_ids,
                    animation_time_ms: component.animation_time_ms,
                    origin: SeedOrigin::Enemy(enemy_index),
                    player_armor_items: &[],
                },
            );
        }
    }
    if let Some(player) = &section.player {
        // Unlike archival characters, the player starts hidden but must be
        // resident: the live presenter enables it only for a scripted walk.
        for component in &player.components {
            append_level_model_instance(
                &mut scene_seeds,
                &mut texture_images,
                assets,
                LevelInstanceDefinition {
                    model: &component.model,
                    texture_override: component.texture_override.as_ref(),
                    transform: &player.transform,
                    source_user_ids: &component.source_user_ids,
                    texture_override_user_ids: &component.texture_override_user_ids,
                    animation_time_ms: component.animation_time_ms,
                    origin: SeedOrigin::Player(component.player_weapon_slot),
                    player_armor_items: &component.player_armor_items,
                },
            );
        }
    }
    let scene_instances = scene_seeds
        .iter()
        .map(|seed| StaticSceneInstance {
            scene: &seed.scene,
            transform: &seed.transform,
            runtime_profile: Some(manifest.runtime_profile),
            source_user_ids: (!seed.source_user_ids.is_empty())
                .then_some(seed.source_user_ids.as_slice()),
            texture_override: seed.texture_override.as_deref(),
            texture_override_user_ids: (!seed.texture_override_user_ids.is_empty())
                .then_some(seed.texture_override_user_ids.as_slice()),
            time_ms: seed.animation_time_ms,
            include_invisible_primitives: seed.is_live(),
        })
        .collect::<Vec<_>>();
    let mut scene = if scene_instances.is_empty() {
        empty_level_scene(manifest.runtime_profile)
    } else {
        crate::assemble_static_scene_instances(&scene_instances)?
    };
    scene.source_format = match manifest.runtime_profile {
        LevelRuntimeProfile::Mascot => "stalker-assembled-mascot-level-scene-v2".into(),
        LevelRuntimeProfile::M3g => "stalker-assembled-m3g-level-scene-v2".into(),
    };
    let mut live_primitives = Vec::with_capacity(scene.primitives.len());
    let mut sky_primitives = Vec::with_capacity(scene.primitives.len());
    let mut enemy_primitives = Vec::with_capacity(scene.primitives.len());
    let mut character_primitives = Vec::with_capacity(scene.primitives.len());
    let mut interactive_character_primitives = Vec::with_capacity(scene.primitives.len());
    let mut player_primitives = Vec::with_capacity(scene.primitives.len());
    let mut player_weapon_slots = Vec::with_capacity(scene.primitives.len());
    let mut player_armor_selectors = Vec::with_capacity(scene.primitives.len());
    let mut target_marker_primitives = Vec::with_capacity(scene.primitives.len());
    let mut muzzle_flash_primitives = Vec::with_capacity(scene.primitives.len());
    for seed in &scene_seeds {
        for (source_primitive_index, primitive) in seed.scene.primitives.iter().enumerate() {
            if !seed.includes(primitive)
                || (!seed.is_live()
                    && !seed
                        .scene
                        .primitive_visible_at(primitive, seed.animation_time_ms))
            {
                continue;
            }
            live_primitives.push(seed.is_live().then(|| LivePrimitive {
                source_scene: Rc::clone(&seed.scene),
                source_primitive_index,
                placement: seed.transform.clone(),
                runtime_profile: manifest.runtime_profile,
                phase_offset_ms: seed.animation_time_ms,
            }));
            // Material identity (the Z1 threshold-zero rule) unioned with the
            // placement-name identity recovered for Mascot skies.
            sky_primitives
                .push(seed.is_sky || seed.scene.materials[primitive.material_index].is_sky());
            enemy_primitives.push(match seed.origin {
                SeedOrigin::Enemy(enemy_index) => Some(enemy_index),
                _ => None,
            });
            character_primitives.push(matches!(seed.origin, SeedOrigin::Character(_)));
            interactive_character_primitives.push(match seed.origin {
                SeedOrigin::Character(interactive_index) => interactive_index,
                _ => None,
            });
            player_primitives.push(matches!(seed.origin, SeedOrigin::Player(_)));
            player_weapon_slots.push(match seed.origin {
                SeedOrigin::Player(weapon_slot) => weapon_slot,
                _ => None,
            });
            player_armor_selectors.push(match seed.origin {
                SeedOrigin::Player(_) => seed.player_armor_items.clone(),
                _ => Vec::new(),
            });
            target_marker_primitives.push(false);
            muzzle_flash_primitives.push(false);
        }
        if let Some(duration) = seed.scene.animation_duration_ms {
            scene.animation_duration_ms = Some(
                scene
                    .animation_duration_ms
                    .map_or(duration, |current| current.max(duration)),
            );
        }
    }
    if live_primitives.len() != scene.primitives.len() {
        return Err(SceneError(
            "assembled level primitive map disagrees with its source selections".into(),
        ));
    }
    // The two lineages light a room from different places, so the profile
    // selects the whole policy rather than tweaking one term.
    //
    // M3G reproduces `ah.d(int)`: a mode-128 `Light` built from section-header
    // fields 5 and 6, skipped when the intensity is zero.
    //
    // Mascot reproduces `ag.c()`: one code-defined `Light` applied to every
    // renderable through `Effect3D.setLight`. Its loader reads the same header
    // fields and never uses 5 or 6, so the header ambient is dead data there
    // and adopting it would light the room from a source the build ignores.
    match manifest.runtime_profile {
        LevelRuntimeProfile::Mascot => scene.lights.push(crate::mascot_code_light()),
        LevelRuntimeProfile::M3g => {
            let packed_ambient = section.ambient_light_color;
            if section.ambient_light_intensity != 0.0 {
                scene.lights.push(SceneLight {
                    user_id: 0,
                    mode: 128,
                    transform: NodeTransform::default(),
                    color: [
                        ((packed_ambient >> 16) & 0xff) as f32 / 255.0,
                        ((packed_ambient >> 8) & 0xff) as f32 / 255.0,
                        (packed_ambient & 0xff) as f32 / 255.0,
                    ],
                    intensity: section.ambient_light_intensity,
                    attenuation: [1.0, 0.0, 0.0],
                    spot_angle_degrees: 45.0,
                    spot_exponent: 0.0,
                    color_animation: None,
                    intensity_animation: None,
                    animation_clock: crate::LightAnimationClock::default(),
                });
            }
        }
    }
    for instance in &section.instances {
        if instance.object_type_kind() != LevelObjectType::M3gLight {
            continue;
        }
        let (Some(transform), Some(model_key)) =
            (instance.transform.as_ref(), instance.model.asset_key())
        else {
            continue;
        };
        let texture_key = instance.texture.sha256.as_deref().unwrap_or_default();
        let Some(asset) = assets.get(&(model_key.clone(), texture_key.to_owned())) else {
            continue;
        };
        let user_id = u32::try_from(instance.flags).map_err(|_| {
            SceneError(format!(
                "light object has invalid negative M3G user ID {}",
                instance.flags
            ))
        })?;
        let mut light = asset
            .scene
            .lights
            .iter()
            .find(|light| light.user_id == user_id)
            .cloned()
            .ok_or_else(|| {
                SceneError(format!(
                    "{} contains no M3G light with user ID {user_id}",
                    instance.model.name
                ))
            })?;
        let translation_animation = light.transform.translation_animation.take();
        let orientation_animation = light.transform.orientation_animation.take();
        light.transform = transform.clone();
        light.transform.translation_animation = translation_animation;
        light.transform.orientation_animation = orientation_animation;
        for duration in [
            light.transform.translation_animation.as_ref(),
            light.transform.orientation_animation.as_ref(),
            light.color_animation.as_ref(),
            light.intensity_animation.as_ref(),
        ]
        .into_iter()
        .flatten()
        .map(|channel| channel.duration_ms)
        {
            scene.animation_duration_ms = Some(
                scene
                    .animation_duration_ms
                    .map_or(duration, |current| current.max(duration)),
            );
        }
        scene.lights.push(light);
    }
    // `World.positionAnimatedLights` places every light in the section but
    // records only the *last* one with animation tracks as
    // `animatedLightIndex`, and `World.animateActiveLight` animates that one
    // alone, on `simulationTimeMillis & 1000`. Every other light is never
    // `animate()`d. Playing all ten `Lights.m3g` placements on one linear world
    // clock is the museum's own invention, not the recovered behaviour.
    //
    // `animateActiveLight` is M3G's, so the search is scoped to that lineage:
    // Mascot has no placed lights to animate and its code light carries no
    // tracks, and leaving the rule unscoped would silently apply an M3G clock
    // if that ever changed.
    let animated_light = match manifest.runtime_profile {
        LevelRuntimeProfile::M3g => scene.lights.iter().rposition(SceneLight::is_animated),
        LevelRuntimeProfile::Mascot => None,
    };
    for (index, light) in scene.lights.iter_mut().enumerate() {
        // Only a light with tracks needs a clock at all: without them the
        // held and world readings are the same light, and saying `Held`
        // anyway would make the field describe the scene rather than the
        // recovered rule.
        if !light.is_animated() {
            continue;
        }
        // **Deliberate divergence.** The recovered clock is
        // `simulationTimeMillis & 1000` — a bitwise AND, not a modulo — so
        // the clip time climbs with jitter, barely grazes the 900..1000
        // segment, and folds the 1000 reading back to 0 through the loop's
        // wrap: every animated light stutters and skips the last step of its
        // sweep (the l4s5 rotating light made it visible). The shipped scene
        // drives the light on the linear world clock and lets the channel's
        // own LOOP repeat mode wrap it, which plays the full cycle; the
        // strict transliteration keeps the recovered mask untouched.
        light.animation_clock = if Some(index) == animated_light {
            crate::LightAnimationClock::World
        } else {
            crate::LightAnimationClock::Held
        };
    }
    for instance in &section.instances {
        let (Some(sprite), Some(transform), Some(texture_key)) = (
            instance.sprite,
            instance.transform.as_ref(),
            instance.texture.sha256.as_ref(),
        ) else {
            continue;
        };
        let texture_image = sprite_textures.get(texture_key).ok_or_else(|| {
            SceneError(format!(
                "sprite texture {} ({texture_key}) was not loaded",
                instance.texture.name
            ))
        })?;
        scene.push_m3g_scaled_sprite(
            texture_key.clone(),
            transform.clone(),
            instance.render_mode,
            sprite,
            1.0,
        )?;
        // An animated sprite sheet is animation too. Without this a room whose
        // only moving thing is an `sfire1.png` fire reported no duration, so
        // the exhibit never started its clock and the fire stood still --
        // `needs_vertex_stream_update` was willing to re-evaluate it, but
        // nothing was advancing the time it would be evaluated at.
        if let Some(duration) = sprite.animation_duration_ms() {
            scene.animation_duration_ms = Some(
                scene
                    .animation_duration_ms
                    .map_or(duration, |current| current.max(duration)),
            );
        }
        texture_images.push(Some(texture_image.clone()));
    }
    let target_marker_index = if let Some(marker) = &section.target_marker {
        let texture_key = marker.sha256.as_ref().ok_or_else(|| {
            SceneError(format!(
                "target marker texture {} has no resource key",
                marker.name
            ))
        })?;
        let texture_image = sprite_textures.get(texture_key).ok_or_else(|| {
            SceneError(format!(
                "target marker texture {} ({texture_key}) was not loaded",
                marker.name
            ))
        })?;
        let transform = NodeTransform {
            scale: [0.6; 3],
            ..Default::default()
        };
        scene.push_m3g_scaled_sprite(
            texture_key.clone(),
            transform,
            64,
            ScaledSprite::static_image(),
            1.0,
        )?;
        texture_images.push(Some(texture_image.clone()));
        Some(scene.primitives.len() - 1)
    } else {
        None
    };
    // The muzzle flash is the target marker's sibling from
    // `loadCombatEffectSprites`: the `wm.png` white splash on an additive
    // (ALPHA_ADD, mode 65) appearance with the recovered 0.6 alpha threshold,
    // shown at the firing enemy's muzzle. Unlike the marker it is not
    // downscaled.
    let muzzle_flash_index = if let Some(flash) = &section.muzzle_flash {
        let texture_key = flash.sha256.as_ref().ok_or_else(|| {
            SceneError(format!(
                "muzzle flash texture {} has no resource key",
                flash.name
            ))
        })?;
        let texture_image = sprite_textures.get(texture_key).ok_or_else(|| {
            SceneError(format!(
                "muzzle flash texture {} ({texture_key}) was not loaded",
                flash.name
            ))
        })?;
        let transform = NodeTransform {
            scale: [1.0; 3],
            ..Default::default()
        };
        scene.push_m3g_scaled_sprite(
            texture_key.clone(),
            transform,
            65,
            ScaledSprite::static_image(),
            0.6,
        )?;
        texture_images.push(Some(texture_image.clone()));
        Some(scene.primitives.len() - 1)
    } else {
        None
    };
    scene.recalculate_bounds()?;
    live_primitives.resize(scene.primitives.len(), None);
    // Sprites appended above are never sky meshes, enemies, or characters.
    sky_primitives.resize(scene.primitives.len(), false);
    enemy_primitives.resize(scene.primitives.len(), None);
    character_primitives.resize(scene.primitives.len(), false);
    interactive_character_primitives.resize(scene.primitives.len(), None);
    player_primitives.resize(scene.primitives.len(), false);
    player_weapon_slots.resize(scene.primitives.len(), None);
    player_armor_selectors.resize(scene.primitives.len(), Vec::new());
    target_marker_primitives.resize(scene.primitives.len(), false);
    muzzle_flash_primitives.resize(scene.primitives.len(), false);
    if let Some(index) = target_marker_index {
        target_marker_primitives[index] = true;
    }
    if let Some(index) = muzzle_flash_index {
        muzzle_flash_primitives[index] = true;
    }
    Ok((
        scene,
        texture_images,
        live_primitives,
        sky_primitives,
        enemy_primitives,
        character_primitives,
        interactive_character_primitives,
        player_primitives,
        player_weapon_slots,
        player_armor_selectors,
        target_marker_primitives,
        muzzle_flash_primitives,
    ))
}

/// Builds every section from one exact build manifest into a single GPU-ready
/// scene. Section ranges remain explicit so a viewer can change rooms by
/// selecting resident primitives and lights instead of rebuilding or reloading.
pub fn assemble_level_scene<T: Clone>(
    manifest: &LevelPlacementManifest,
    assets: &HashMap<(String, String), LevelModelAsset<T>>,
    sprite_textures: &HashMap<String, T>,
) -> Result<AssembledLevelScene<T>, SceneError> {
    assemble_level_builds(&[("set-0", manifest)], assets, sprite_textures)
}

/// Builds *several* exact build manifests of one level into a single
/// GPU-ready scene, each build's sections recorded as its own slot range.
///
/// This is what makes the museum's build lens a selection rather than a page
/// load. The asset table is shared across builds, so a model or texture that
/// two builds ship identically is parsed once, uploaded once, and counted
/// once; only the payloads that actually differ cost anything extra.
///
/// A frame must draw exactly one build --
/// [`LevelBuildPartition::primitive_range`] is the selected range, the same
/// mechanism a room switch already uses. Cross-profile builds additionally
/// retain the basis needed to re-express the inspection camera.
pub fn assemble_level_builds<T: Clone>(
    builds: &[(&str, &LevelPlacementManifest)],
    assets: &HashMap<(String, String), LevelModelAsset<T>>,
    sprite_textures: &HashMap<String, T>,
) -> Result<AssembledLevelScene<T>, SceneError> {
    let Some((_, first)) = builds.first() else {
        return Err(SceneError(
            "a level assembly needs at least one build".into(),
        ));
    };
    // Ids are what the lens selects by, so two builds sharing one would make
    // `build_slot` answer with whichever came first and silently strand the
    // other -- resident, paid for, and unreachable.
    if let Some((id, _)) = builds
        .iter()
        .enumerate()
        .find(|(index, (id, _))| builds[..*index].iter().any(|(earlier, _)| earlier == id))
        .map(|(_, build)| build)
    {
        return Err(SceneError(format!("level build {id} is resident twice")));
    }
    let mut combined = empty_level_scene(first.runtime_profile);
    combined.source_format = if builds
        .iter()
        .all(|(_, manifest)| manifest.runtime_profile == first.runtime_profile)
    {
        match first.runtime_profile {
            LevelRuntimeProfile::Mascot => "stalker-assembled-mascot-level-scene-v3".into(),
            LevelRuntimeProfile::M3g => "stalker-assembled-m3g-level-scene-v3".into(),
        }
    } else {
        "stalker-assembled-mixed-level-scene-v3".into()
    };
    let mut texture_images = Vec::new();
    let mut live_primitives = Vec::new();
    let mut sky_primitives = Vec::new();
    let mut enemy_primitives = Vec::new();
    let mut character_primitives = Vec::new();
    let mut interactive_character_primitives = Vec::new();
    let mut player_primitives = Vec::new();
    let mut player_weapon_slots = Vec::new();
    let mut player_armor_selectors = Vec::new();
    let mut target_marker_primitives = Vec::new();
    let mut muzzle_flash_primitives = Vec::new();
    let mut sections = Vec::new();
    let mut build_partitions = Vec::with_capacity(builds.len());
    for (id, manifest) in builds {
        let section_start = sections.len();
        let primitive_start = combined.primitives.len();
        append_level_build(
            manifest,
            assets,
            sprite_textures,
            &mut combined,
            &mut texture_images,
            &mut live_primitives,
            &mut sky_primitives,
            &mut enemy_primitives,
            &mut character_primitives,
            &mut interactive_character_primitives,
            &mut player_primitives,
            &mut player_weapon_slots,
            &mut player_armor_selectors,
            &mut target_marker_primitives,
            &mut muzzle_flash_primitives,
            &mut sections,
        )?;
        build_partitions.push(LevelBuildPartition {
            id: (*id).to_owned(),
            runtime_profile: manifest.runtime_profile,
            section_slots: section_start..sections.len(),
            primitive_range: primitive_start..combined.primitives.len(),
        });
    }
    if !combined.primitives.is_empty() {
        combined.recalculate_bounds()?;
    }
    Ok(AssembledLevelScene {
        scene: combined,
        texture_images,
        live_primitives,
        sky_primitives,
        enemy_primitives,
        character_primitives,
        interactive_character_primitives,
        player_primitives,
        player_weapon_slots,
        player_armor_selectors,
        target_marker_primitives,
        muzzle_flash_primitives,
        partitions: LevelPartitions {
            sections,
            builds: build_partitions,
        },
    })
}

#[allow(clippy::too_many_arguments)] // one accumulator per parallel per-primitive map.
fn append_level_build<T: Clone>(
    manifest: &LevelPlacementManifest,
    assets: &HashMap<(String, String), LevelModelAsset<T>>,
    sprite_textures: &HashMap<String, T>,
    combined: &mut Scene,
    texture_images: &mut Vec<Option<T>>,
    live_primitives: &mut Vec<Option<LivePrimitive>>,
    sky_primitives: &mut Vec<bool>,
    enemy_primitives: &mut Vec<Option<usize>>,
    character_primitives: &mut Vec<bool>,
    interactive_character_primitives: &mut Vec<Option<usize>>,
    player_primitives: &mut Vec<bool>,
    player_weapon_slots: &mut Vec<Option<i8>>,
    player_armor_selectors: &mut Vec<Vec<i16>>,
    target_marker_primitives: &mut Vec<bool>,
    muzzle_flash_primitives: &mut Vec<bool>,
    sections: &mut Vec<LevelSectionPartition>,
) -> Result<(), SceneError> {
    if let Some(section_index) = manifest.initial_section_index {
        let initial_section = manifest
            .sections
            .iter()
            .find(|section| section.index == section_index)
            .ok_or_else(|| SceneError("initial level section is absent".into()))?;
        if let Some(viewpoint_index) = manifest.initial_viewpoint_index {
            if !initial_section
                .viewpoints
                .iter()
                .any(|viewpoint| viewpoint.index == viewpoint_index)
            {
                return Err(SceneError("initial level viewpoint is absent".into()));
            }
        }
    } else if manifest.initial_viewpoint_index.is_some() {
        return Err(SceneError(
            "initial level viewpoint has no initial section".into(),
        ));
    }
    for manifest_section in &manifest.sections {
        let (
            mut section,
            section_images,
            section_live_primitives,
            section_sky_primitives,
            section_enemy_primitives,
            section_character_primitives,
            section_interactive_character_primitives,
            section_player_primitives,
            section_player_weapon_slots,
            section_player_armor_selectors,
            section_target_marker_primitives,
            section_muzzle_flash_primitives,
        ) = assemble_level_section(manifest, manifest_section.index, assets, sprite_textures)?;
        if section.skeleton.is_some() {
            return Err(SceneError(
                "assembled level sections must contain flattened skeletons".into(),
            ));
        }
        if section_images.len() != section.materials.len() {
            return Err(SceneError(format!(
                "level section {} has {} materials but {} texture slots",
                manifest_section.index,
                section.materials.len(),
                section_images.len()
            )));
        }
        let primitive_start = combined.primitives.len();
        let light_start = combined.lights.len();
        let material_base = combined.materials.len();
        for primitive in &mut section.primitives {
            primitive.material_index += material_base;
        }
        texture_images.extend(section_images);
        combined.primitives.append(&mut section.primitives);
        combined.materials.append(&mut section.materials);
        combined.lights.append(&mut section.lights);
        combined.cull_back_faces &= section.cull_back_faces;
        combined.two_sided_lighting |= section.two_sided_lighting;
        if let Some(duration) = section.animation_duration_ms {
            combined.animation_duration_ms = Some(
                combined
                    .animation_duration_ms
                    .map_or(duration, |current| current.max(duration)),
            );
        }
        live_primitives.extend(section_live_primitives);
        sky_primitives.extend(section_sky_primitives);
        enemy_primitives.extend(section_enemy_primitives);
        character_primitives.extend(section_character_primitives);
        interactive_character_primitives.extend(section_interactive_character_primitives);
        player_primitives.extend(section_player_primitives);
        player_weapon_slots.extend(section_player_weapon_slots);
        player_armor_selectors.extend(section_player_armor_selectors);
        target_marker_primitives.extend(section_target_marker_primitives);
        muzzle_flash_primitives.extend(section_muzzle_flash_primitives);
        sections.push(LevelSectionPartition {
            index: manifest_section.index,
            primitive_range: primitive_start..combined.primitives.len(),
            light_range: light_start..combined.lights.len(),
            bounds: section.bounds,
            background_color: manifest_section.background_color,
        });
    }
    Ok(())
}

fn empty_level_scene(profile: LevelRuntimeProfile) -> Scene {
    Scene {
        source_format: "stalker-assembled-level-scene-v2".into(),
        up_axis: match profile {
            LevelRuntimeProfile::M3g => UpAxis::Y,
            LevelRuntimeProfile::Mascot => UpAxis::Z,
        },
        primitives: Vec::new(),
        materials: Vec::new(),
        lights: Vec::new(),
        cull_back_faces: true,
        two_sided_lighting: false,
        animation_duration_ms: None,
        skeleton: None,
        bounds: Bounds {
            minimum: [0.0; 3],
            maximum: [0.0; 3],
            center: [0.0; 3],
            radius: 1.0,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Material, Primitive, Vertex};

    fn triangle_scene(animation: Option<f32>) -> Scene {
        Scene {
            source_format: "test".into(),
            up_axis: UpAxis::Y,
            primitives: vec![Primitive {
                source_user_id: Some(7),
                material_index: 0,
                vertices: vec![
                    Vertex {
                        position: [0.0, 0.0, 0.0],
                        normal: [0.0, 1.0, 0.0],
                        texcoord: [0.0, 0.0],
                        color: [1.0; 4],
                        bone_index: None,
                    },
                    Vertex {
                        position: [1.0, 0.0, 0.0],
                        normal: [0.0, 1.0, 0.0],
                        texcoord: [1.0, 0.0],
                        color: [1.0; 4],
                        bone_index: None,
                    },
                    Vertex {
                        position: [0.0, 1.0, 0.0],
                        normal: [0.0, 1.0, 0.0],
                        texcoord: [0.0, 1.0],
                        color: [1.0; 4],
                        bone_index: None,
                    },
                ],
                indices: vec![0, 1, 2],
                transform: NodeTransform::default(),
                pattern_index: None,
                sprite: None,
            }],
            materials: vec![Material {
                name: "test".into(),
                texture: Some("tex.png".into()),
                diffuse_color: [1.0; 4],
                ambient_color: [1.0; 3],
                emissive_color: [0.0; 3],
                unlit: false,
                linear_filtering: false,
                alpha_threshold: 0.0,
                blending_mode: 0,
                render_flag: 0,
                cull_back_faces: Some(true),
                two_sided_lighting: Some(false),
                use_texture_alpha: true,
            }],
            lights: Vec::new(),
            cull_back_faces: true,
            two_sided_lighting: false,
            animation_duration_ms: animation,
            skeleton: None,
            bounds: Bounds {
                minimum: [0.0; 3],
                maximum: [1.0, 1.0, 0.0],
                center: [0.5, 0.5, 0.0],
                radius: 1.0,
            },
        }
    }

    fn manifest(sections: Vec<LevelPlacementSection>) -> LevelPlacementManifest {
        LevelPlacementManifest {
            runtime_profile: LevelRuntimeProfile::M3g,
            initial_section_index: None,
            initial_viewpoint_index: None,
            sections,
        }
    }

    fn resource(name: &str) -> LevelPlacementResource {
        LevelPlacementResource {
            name: name.to_owned(),
            sha256: (!name.is_empty()).then(|| name.to_owned()),
            asset_key: None,
        }
    }

    fn instance(model: &str, texture: &str) -> LevelPlacementInstance {
        LevelPlacementInstance {
            interactive_index: None,
            object_type: 3,
            render_mode: 0,
            flags: 0,
            model: resource(model),
            texture: resource(texture),
            source_user_ids: Vec::new(),
            texture_override_user_ids: Vec::new(),
            sprite: None,
            animation_time_ms: 0.0,
            character_components: Vec::new(),
            transform: Some(NodeTransform::default()),
        }
    }

    fn section(index: usize, instances: Vec<LevelPlacementInstance>) -> LevelPlacementSection {
        LevelPlacementSection {
            index,
            ambient_light_color: 0x00ff_ffff,
            ambient_light_intensity: 1.0,
            background_color: 0x0011_2233,
            viewpoints: Vec::new(),
            instances,
            enemies: Vec::new(),
            player: None,
            target_marker: None,
            muzzle_flash: None,
        }
    }

    #[test]
    fn assembled_partitions_cover_resident_ranges_and_texture_slots_stay_aligned() {
        let mut assets = HashMap::new();
        assets.insert(
            ("m.m3g".to_owned(), "t.png".to_owned()),
            LevelModelAsset {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: Some("override-image"),
                material_texture_images: vec![Some("material-image")],
            },
        );
        let manifest = manifest(vec![
            section(0, vec![instance("m.m3g", "t.png")]),
            section(1, vec![instance("m.m3g", "t.png")]),
        ]);
        let assembled =
            assemble_level_scene(&manifest, &assets, &HashMap::new()).expect("assembles");
        assert_eq!(assembled.scene.primitives.len(), 2);
        assert_eq!(assembled.scene.materials.len(), 2);
        assert_eq!(assembled.texture_images.len(), 2);
        // The placement declares a texture override, so the override handle is
        // selected for every material slot.
        assert_eq!(assembled.texture_images[0], Some("override-image"));
        assert_eq!(assembled.live_primitives.len(), 2);
        assert!(assembled.live_primitives.iter().all(Option::is_none));
        let partitions = &assembled.partitions.sections;
        assert_eq!(partitions.len(), 2);
        assert_eq!(partitions[0].primitive_range, 0..1);
        assert_eq!(partitions[1].primitive_range, 1..2);
        // Each section contributes its ambient light.
        assert_eq!(partitions[0].light_range, 0..1);
        assert_eq!(partitions[1].light_range, 1..2);
        assert_eq!(partitions[1].background_color, 0x0011_2233);
        // The test scene is neither a Z1 sky material nor a sky-named model.
        assert_eq!(assembled.sky_primitives, vec![false, false]);
        // Whole-level lighting binds each primitive to its owning slot.
        assert_eq!(
            assembled.partitions.primitive_slots(3),
            vec![Some(0), Some(1), None]
        );
        // A single-build assembly still records the build, so every consumer
        // reads residency the same way whether there is one build or seven.
        assert_eq!(assembled.partitions.builds.len(), 1);
        assert_eq!(assembled.partitions.builds[0].section_slots, 0..2);
        assert_eq!(assembled.partitions.builds[0].primitive_range, 0..2);
        assert!(assembled.partitions.section(1).is_some());
    }

    /// Several builds of one level are assembled into one resident scene, each
    /// keeping its own section slots and its own contiguous primitive range --
    /// the range a frame selects instead of navigating.
    #[test]
    fn resident_builds_keep_separate_slot_and_primitive_ranges() {
        let mut assets = HashMap::new();
        assets.insert(
            ("m.m3g".to_owned(), "t.png".to_owned()),
            LevelModelAsset {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: Some("override-image"),
                material_texture_images: vec![Some("material-image")],
            },
        );
        // Two builds of the same level: one with two rooms, one with one.
        let wide = manifest(vec![
            section(0, vec![instance("m.m3g", "t.png")]),
            section(1, vec![instance("m.m3g", "t.png")]),
        ]);
        let narrow = manifest(vec![section(0, vec![instance("m.m3g", "t.png")])]);
        let assembled = assemble_level_builds(
            &[("set-0", &wide), ("set-1", &narrow)],
            &assets,
            &HashMap::new(),
        )
        .expect("assembles");
        let partitions = &assembled.partitions;
        assert_eq!(partitions.sections.len(), 3);
        assert_eq!(partitions.builds.len(), 2);
        assert_eq!(partitions.builds[0].id, "set-0");
        assert_eq!(
            partitions.builds[0].runtime_profile,
            LevelRuntimeProfile::M3g
        );
        assert_eq!(partitions.builds[0].section_slots, 0..2);
        assert_eq!(partitions.builds[0].primitive_range, 0..2);
        assert_eq!(partitions.builds[1].id, "set-1");
        assert_eq!(partitions.builds[1].section_slots, 2..3);
        assert_eq!(partitions.builds[1].primitive_range, 2..3);
        assert_eq!(partitions.build_slot("set-1"), Some(1));
        assert_eq!(partitions.build_slot("set-2"), None);
        // Both builds recovered a room 0, and the lookup must answer with the
        // one belonging to the named build rather than whichever came first.
        assert_eq!(
            partitions
                .section_in_build(0, 0)
                .map(|section| section.primitive_range.clone()),
            Some(0..1)
        );
        assert_eq!(
            partitions
                .section_in_build(1, 0)
                .map(|section| section.primitive_range.clone()),
            Some(2..3)
        );
        // set-1 has no room 1 at all; asking for it must be absent rather than
        // silently answering with set-0's.
        assert!(partitions.section_in_build(1, 1).is_none());
        // ...and the unscoped single-build lookup refuses outright, so it can
        // never be the thing that answers with the wrong build's room.
        assert!(partitions.section(0).is_none());
        assert_eq!(partitions.build_sections(1).len(), 1);
    }

    #[test]
    fn resident_model_identity_keeps_build_specific_material_textures() {
        let scene = Rc::new(triangle_scene(None));
        let mut assets = HashMap::new();
        for (key, image) in [
            ("high-materials", "high-image"),
            ("low-materials", "low-image"),
        ] {
            assets.insert(
                (key.to_owned(), String::new()),
                LevelModelAsset {
                    scene: Rc::clone(&scene),
                    texture_override_image: None,
                    material_texture_images: vec![Some(image)],
                },
            );
        }
        let build = |asset_key: &str| {
            let mut placed = instance("same-model.m3g", "");
            placed.model.asset_key = Some(asset_key.to_owned());
            placed.texture.sha256 = None;
            manifest(vec![section(0, vec![placed])])
        };
        let high = build("high-materials");
        let low = build("low-materials");
        let assembled =
            assemble_level_builds(&[("high", &high), ("low", &low)], &assets, &HashMap::new())
                .expect("both texture variants assemble");
        assert_eq!(
            assembled.texture_images,
            vec![Some("high-image"), Some("low-image")]
        );
    }

    /// Runtime variants of one map share residency while retaining the profile
    /// that selects their camera basis, movement scale, and lighting policy.
    #[test]
    fn builds_with_different_runtime_profiles_remain_separately_selectable() {
        let assets: HashMap<(String, String), LevelModelAsset<&str>> = HashMap::new();
        let m3g = manifest(Vec::new());
        let mut mascot = manifest(Vec::new());
        mascot.runtime_profile = LevelRuntimeProfile::Mascot;
        let assembled = assemble_level_builds(
            &[("set-0", &m3g), ("set-1", &mascot)],
            &assets,
            &HashMap::new(),
        )
        .expect("mixed runtime profiles remain resident");
        assert_eq!(
            assembled
                .partitions
                .builds
                .iter()
                .map(|build| build.runtime_profile)
                .collect::<Vec<_>>(),
            vec![LevelRuntimeProfile::M3g, LevelRuntimeProfile::Mascot]
        );
        assert_eq!(
            assembled.scene.source_format,
            "stalker-assembled-mixed-level-scene-v3"
        );
        assert!(assemble_level_builds::<&str>(&[], &assets, &HashMap::new())
            .map(|_| ())
            .is_err());
        // A repeated id would leave the second copy resident and unreachable.
        let duplicate = assemble_level_builds(
            &[("set-0", &m3g), ("set-0", &m3g)],
            &assets,
            &HashMap::new(),
        )
        .map(|_| ())
        .expect_err("a repeated build id must be refused");
        assert!(
            duplicate.to_string().contains("resident twice"),
            "the refusal must say why: {duplicate}"
        );
    }

    /// A placed model whose recovered registry name is a sky model marks every
    /// primitive it contributes, even though its materials carry no Z1
    /// threshold-zero identity -- the Mascot case the name rule exists for.
    #[test]
    fn sky_named_placements_mark_their_assembled_primitives() {
        let mut assets = HashMap::new();
        assets.insert(
            ("sky1_00.mbac".to_owned(), String::new()),
            LevelModelAsset::<&str> {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: None,
                material_texture_images: vec![None],
            },
        );
        assets.insert(
            ("room.m3g".to_owned(), String::new()),
            LevelModelAsset::<&str> {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: None,
                material_texture_images: vec![None],
            },
        );
        let manifest = manifest(vec![section(
            0,
            vec![instance("sky1_00.mbac", ""), instance("room.m3g", "")],
        )]);
        let assembled =
            assemble_level_scene(&manifest, &assets, &HashMap::new()).expect("assembles");
        assert_eq!(assembled.sky_primitives, vec![true, false]);
    }

    #[test]
    fn animated_sources_become_live_primitives_with_their_phase_offset() {
        let mut assets = HashMap::new();
        assets.insert(
            ("m.m3g".to_owned(), String::new()),
            LevelModelAsset::<&str> {
                scene: Rc::new(triangle_scene(Some(400.0))),
                texture_override_image: None,
                material_texture_images: vec![Some("material-image")],
            },
        );
        let mut animated = instance("m.m3g", "");
        animated.animation_time_ms = 300.0;
        let manifest = manifest(vec![section(0, vec![animated])]);
        let assembled =
            assemble_level_scene(&manifest, &assets, &HashMap::new()).expect("assembles");
        assert_eq!(assembled.scene.animation_duration_ms, Some(400.0));
        let live = assembled.live_primitives[0]
            .as_ref()
            .expect("animated source is live");
        assert_eq!(live.phase_offset_ms, 300.0);
        assert_eq!(live.source_time_ms(100.0), 400.0);
        // Without an override key the material handle is used.
        assert_eq!(assembled.texture_images[0], Some("material-image"));
    }

    #[test]
    fn an_initial_viewpoint_without_its_section_is_rejected() {
        let mut manifest = manifest(vec![section(0, Vec::new())]);
        manifest.initial_viewpoint_index = Some(0);
        let Err(error) = assemble_level_scene::<&str>(&manifest, &HashMap::new(), &HashMap::new())
        else {
            panic!("an initial viewpoint without a section must be rejected");
        };
        assert_eq!(
            error.to_string(),
            "initial level viewpoint has no initial section"
        );
    }

    /// Enemy records and type-4 character components tag exactly the
    /// primitives they compose, so a live game can drive per-enemy
    /// visibility/positions and fixed character poses without guessing at
    /// resident ranges.
    #[test]
    fn enemy_and_character_primitives_are_tagged_through_scene_assembly() {
        let mut assets = HashMap::new();
        for key in [
            ("m.m3g".to_owned(), String::new()),
            ("pers.m3g".to_owned(), String::new()),
            ("pers.m3g".to_owned(), "pbandit.png".to_owned()),
        ] {
            let animated = key.0 == "pers.m3g";
            assets.insert(
                key,
                LevelModelAsset::<&str> {
                    scene: Rc::new(triangle_scene(animated.then_some(2_800.0))),
                    texture_override_image: None,
                    material_texture_images: vec![None],
                },
            );
        }
        let mut character = instance("pers.m3g", "");
        character.object_type = 4;
        character.interactive_index = Some(0);
        character.character_components = vec![LevelCharacterComponent {
            role: None,
            model: resource("pers.m3g"),
            texture_override: None,
            source_user_ids: Vec::new(),
            texture_override_user_ids: Vec::new(),
            animation_time_ms: 300.0,
            player_weapon_slot: None,
            player_armor_items: Vec::new(),
            initially_visible: true,
        }];
        let mut section = section(0, vec![instance("m.m3g", ""), character]);
        section.enemies = vec![LevelPlacementEnemy {
            transform: NodeTransform::default(),
            components: vec![
                LevelCharacterComponent {
                    role: None,
                    model: resource("pers.m3g"),
                    texture_override: Some(resource("pbandit.png")),
                    source_user_ids: Vec::new(),
                    texture_override_user_ids: Vec::new(),
                    animation_time_ms: 0.0,
                    player_weapon_slot: None,
                    player_armor_items: Vec::new(),
                    initially_visible: true,
                },
                // The accessory selects a user ID the source scene does not
                // carry, so it contributes no primitives -- the tag walk must
                // stay aligned regardless.
                LevelCharacterComponent {
                    role: None,
                    model: resource("pers.m3g"),
                    texture_override: None,
                    source_user_ids: vec![22],
                    texture_override_user_ids: Vec::new(),
                    animation_time_ms: 0.0,
                    player_weapon_slot: None,
                    player_armor_items: Vec::new(),
                    initially_visible: true,
                },
            ],
        }];
        section.player = Some(LevelPlacementPlayer {
            transform: NodeTransform::default(),
            components: vec![LevelCharacterComponent {
                role: None,
                model: resource("pers.m3g"),
                texture_override: None,
                source_user_ids: Vec::new(),
                texture_override_user_ids: Vec::new(),
                animation_time_ms: 0.0,
                player_weapon_slot: None,
                player_armor_items: Vec::new(),
                initially_visible: false,
            }],
        });
        let manifest = manifest(vec![section]);
        let assembled =
            assemble_level_scene(&manifest, &assets, &HashMap::new()).expect("assembles");
        assert_eq!(assembled.scene.primitives.len(), 4);
        assert_eq!(assembled.enemy_primitives, vec![None, None, Some(0), None]);
        assert_eq!(
            assembled.character_primitives,
            vec![false, true, false, false]
        );
        assert_eq!(
            assembled.interactive_character_primitives,
            vec![None, Some(0), None, None]
        );
        assert_eq!(assembled.player_primitives, vec![false, false, false, true]);
        assert!(assembled.live_primitives[3].is_some());
        let bounds = assembled.interactive_character_bounds();
        assert_eq!(bounds.len(), 1);
        let character_bounds = bounds[0][0].expect("the character owns visual bounds");
        assert_eq!(character_bounds.minimum, [0.0, 0.0, 0.0]);
        assert_eq!(character_bounds.maximum, [1.0, 1.0, 0.0]);
        // The archival museum path is untouched: the tags ride beside the
        // existing maps without changing them.
        assert_eq!(assembled.sky_primitives, vec![false, false, false, false]);
        assert_eq!(assembled.live_primitives.len(), 4);
    }

    #[test]
    fn a_missing_sprite_texture_is_an_error_not_a_blank() {
        let mut sprite_instance = instance("", "sfire1.png");
        sprite_instance.object_type = 1;
        sprite_instance.sprite = Some(ScaledSprite::static_image());
        let manifest = manifest(vec![section(0, vec![sprite_instance])]);
        let Err(error) = assemble_level_scene::<&str>(&manifest, &HashMap::new(), &HashMap::new())
        else {
            panic!("a missing sprite texture must be rejected");
        };
        assert!(error.to_string().contains("was not loaded"));
    }

    /// The muzzle-flash sprite is the recovered `World.muzzleFlashSprite`: an
    /// additive (`ALPHA_ADD` = 65) `wm.png` billboard with the 0.6 alpha
    /// threshold, marked in `muzzle_flash_primitives` so the presenter can toggle
    /// and position it from the frame.
    #[test]
    fn the_muzzle_flash_sprite_is_pushed_additive_with_the_recovered_threshold() {
        let mut sprite_textures = HashMap::new();
        sprite_textures.insert("wm.png".to_owned(), "wm-image");
        let mut only_flash = section(0, Vec::new());
        only_flash.muzzle_flash = Some(LevelPlacementResource {
            name: "wm.png".to_owned(),
            sha256: Some("wm.png".to_owned()),
            asset_key: None,
        });
        let manifest = manifest(vec![only_flash]);
        let assembled = assemble_level_scene(&manifest, &HashMap::new(), &sprite_textures)
            .expect("the muzzle-flash section assembles");

        let flash_index = assembled
            .muzzle_flash_primitives
            .iter()
            .position(|&is_flash| is_flash)
            .expect("the muzzle-flash sprite is marked");
        assert_eq!(
            assembled
                .muzzle_flash_primitives
                .iter()
                .filter(|&&is_flash| is_flash)
                .count(),
            1,
            "exactly one muzzle-flash sprite is resident"
        );
        let material =
            &assembled.scene.materials[assembled.scene.primitives[flash_index].material_index];
        assert_eq!(material.blending_mode, 65, "ALPHA_ADD (additive)");
        assert_eq!(material.alpha_threshold, 0.6, "the recovered cutoff");
        assert_eq!(material.texture.as_deref(), Some("wm.png"));
    }

    /// Each lineage lights a room from the place its own loader reads.
    ///
    /// M3G builds its mode-128 `Light` from section-header fields 5 and 6
    /// (`m3g-ru-n70/ah.java:839-848`). The Mascot loader reads the same two
    /// fields (`custom-se-en-k300/ao.java:331`) and then uses only field 7, the
    /// background colour (`ao.java:548`) -- its light is the one built in code
    /// by `ag.c()` and handed to every `Effect3D.setLight`.
    #[test]
    fn each_lineage_lights_a_room_from_its_own_recovered_source() {
        let mut assets = HashMap::new();
        assets.insert(
            ("m.m3g".to_owned(), "t.png".to_owned()),
            LevelModelAsset {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: Some("override-image"),
                material_texture_images: vec![Some("material-image")],
            },
        );
        let assemble = |profile| {
            let mut built = manifest(vec![section(0, vec![instance("m.m3g", "t.png")])]);
            built.runtime_profile = profile;
            assemble_level_scene(&built, &assets, &HashMap::new()).expect("assembles")
        };

        let m3g = assemble(LevelRuntimeProfile::M3g);
        assert_eq!(m3g.scene.lights.len(), 1);
        assert_eq!(m3g.scene.lights[0].mode, 128);
        // The fixture section declares 0x00ffffff at intensity 1.0.
        assert_eq!(m3g.scene.lights[0].color, [1.0; 3]);
        assert_eq!(m3g.scene.lights[0].intensity, 1.0);

        let mascot = assemble(LevelRuntimeProfile::Mascot);
        assert_eq!(mascot.scene.lights.len(), 1);
        let light = &mascot.scene.lights[0];
        assert_eq!(light.mode, 128);
        assert_eq!(light.color, [1.0; 3]);
        assert!((light.intensity - 4_000.0 / 4_096.0).abs() < 1e-6);
        // The header intensity is 1.0 in this fixture, so a Mascot room that
        // had merely adopted the header would be indistinguishable without
        // this: the recovered value must be the code light's, not the
        // header's.
        assert_ne!(light.intensity, 1.0);
    }

    /// A Mascot room takes the code light even where the section header
    /// declares no ambient at all -- the header is not consulted.
    #[test]
    fn a_mascot_room_is_lit_even_when_its_header_ambient_is_zero() {
        let mut assets = HashMap::new();
        assets.insert(
            ("m.m3g".to_owned(), "t.png".to_owned()),
            LevelModelAsset {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: Some("override-image"),
                material_texture_images: vec![Some("material-image")],
            },
        );
        let mut built = manifest(vec![section(0, vec![instance("m.m3g", "t.png")])]);
        built.runtime_profile = LevelRuntimeProfile::Mascot;
        built.sections[0].ambient_light_intensity = 0.0;
        built.sections[0].ambient_light_color = 0;
        let assembled = assemble_level_scene(&built, &assets, &HashMap::new()).expect("assembles");
        assert_eq!(assembled.scene.lights.len(), 1);
        assert!((assembled.scene.lights[0].intensity - 4_000.0 / 4_096.0).abs() < 1e-6);

        // The same section under M3G has no light at all, which is what
        // `ah.d(int)`'s `if (f2 != 0.0f)` guard does.
        built.runtime_profile = LevelRuntimeProfile::M3g;
        let m3g = assemble_level_scene(&built, &assets, &HashMap::new()).expect("assembles");
        assert!(m3g.scene.lights.is_empty());
    }

    /// `World.positionAnimatedLights` records only the **last** animated light
    /// in a section as `animatedLightIndex`, and `animateActiveLight` advances
    /// that one alone. Every other placed light is never `animate()`d.
    #[test]
    fn one_light_per_section_animates_and_the_rest_are_held() {
        let channel = crate::AnimationChannel {
            keyframes: vec![
                crate::AnimationKeyframe {
                    time_ms: 0.0,
                    value: [0.0; 4],
                },
                crate::AnimationKeyframe {
                    time_ms: 1_000.0,
                    value: [1.0, 0.0, 0.0, 0.0],
                },
            ],
            duration_ms: 1_000.0,
            repeat_mode: 193,
            interpolation: 176,
            property_id: 258,
            controller: crate::AnimationController {
                speed: 1.0,
                weight: 1.0,
                active_interval_start: 0,
                active_interval_end: 0,
                reference_sequence_time: 0.0,
                reference_world_time: 0,
            },
        };
        let light = |user_id: u32, animated: bool| SceneLight {
            user_id,
            mode: 130,
            transform: NodeTransform::default(),
            color: [1.0; 3],
            intensity: 1.0,
            attenuation: [1.0, 0.0, 0.0],
            spot_angle_degrees: 45.0,
            spot_exponent: 0.0,
            color_animation: animated.then(|| channel.clone()),
            intensity_animation: None,
            animation_clock: crate::LightAnimationClock::World,
        };
        let mut source = triangle_scene(None);
        source.lights = vec![
            light(1, false),
            light(2, true),
            light(3, true),
            light(4, false),
        ];
        let mut assets = HashMap::new();
        assets.insert(
            ("lights.m3g".to_owned(), String::new()),
            LevelModelAsset {
                scene: Rc::new(source),
                texture_override_image: None::<&str>,
                material_texture_images: vec![None],
            },
        );
        let light_instance = |user_id: i8| LevelPlacementInstance {
            interactive_index: None,
            object_type: 2,
            flags: user_id,
            texture: resource(""),
            ..instance("lights.m3g", "")
        };
        assets.insert(
            ("m.m3g".to_owned(), "t.png".to_owned()),
            LevelModelAsset {
                scene: Rc::new(triangle_scene(None)),
                texture_override_image: None,
                material_texture_images: vec![None],
            },
        );
        let manifest = manifest(vec![section(
            0,
            vec![
                instance("m.m3g", "t.png"),
                light_instance(1),
                light_instance(2),
                light_instance(3),
                light_instance(4),
            ],
        )]);
        let assembled =
            assemble_level_scene(&manifest, &assets, &HashMap::new()).expect("assembles");
        // The section-header ambient plus the four placements.
        let clocks = assembled
            .scene
            .lights
            .iter()
            .map(|light| (light.user_id, light.animation_clock))
            .collect::<Vec<_>>();
        assert_eq!(clocks.len(), 5);
        // A light without channels samples its static state under any
        // clock, so the live/held distinction only means something on the
        // animated placements: exactly the *last* one runs.
        let animated = assembled
            .scene
            .lights
            .iter()
            .filter(|light| {
                light.is_animated() && light.animation_clock == crate::LightAnimationClock::World
            })
            .map(|light| light.user_id)
            .collect::<Vec<_>>();
        assert_eq!(
            animated,
            [3],
            "exactly the last animated placement runs: {clocks:?}"
        );
        // The other animated placement is held; the two unanimated ones and
        // the header ambient have no clip to clock at all.
        assert_eq!(
            clocks
                .iter()
                .filter(|(_, clock)| *clock == crate::LightAnimationClock::Held)
                .map(|(user_id, _)| *user_id)
                .collect::<Vec<_>>(),
            [2]
        );

        // The shipped clock sweeps a LOOP channel's whole cycle in order.
        // The recovered `simulationTimeMillis & 1000` mask visited the ten
        // 100 ms keyframe segments as 0,1,0,1,2,1,2,3,…,9,8,9,0,9 per
        // period, never reached clip 992..1000, and folded the 1000 reading
        // to 0 — the l4s5 rotating light visibly skipped its last step and
        // flashed its start pose. This walk fails against that clock.
        let animated_light = assembled
            .scene
            .lights
            .iter()
            .find(|light| light.user_id == 3)
            .unwrap();
        let mut segments = Vec::new();
        for t in 0..1000 {
            let clip = animated_light
                .animation_clock
                .clip_time_ms(t as f32)
                .expect("the animated light has a clock");
            let segment = clip as i32 / 100;
            if segments.last() != Some(&segment) {
                segments.push(segment);
            }
        }
        assert_eq!(
            segments,
            (0..10).collect::<Vec<_>>(),
            "one ordered pass across every keyframe segment per period"
        );

        // A held light really ignores its channel: the animated one moves
        // between two world times, the held one does not move at all.
        let held = assembled
            .scene
            .lights
            .iter()
            .find(|light| light.user_id == 2)
            .unwrap();
        assert_eq!(held.state_at(0.0).color, held.state_at(600.0).color);
        let active = assembled
            .scene
            .lights
            .iter()
            .find(|light| light.user_id == 3)
            .unwrap();
        assert_ne!(active.state_at(0.0).color, active.state_at(600.0).color);
    }
}
