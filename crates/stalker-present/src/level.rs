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
    secret_trader_unlocked, DialogueContext, InspectionCamera, InspectionRuntime,
    InspectionRuntimeError, InspectionSection, InspectionSession, LevelWorld,
};
use stalker_scene::compose::{
    LevelCharacterComponent, LevelPartitions, LevelPlacementEnemy, LevelPlacementInstance,
    LevelPlacementManifest, LevelPlacementPlayer, LevelPlacementResource, LevelPlacementSection,
    LevelPlacementViewpoint,
};
use stalker_scene::{Bounds, LevelInstanceKind, LevelObjectType, LevelRuntimeProfile};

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
    /// Optional non-retail scene identity. `autumn_camp` is the semantic name
    /// of the added `l1s4` scene, which replaces ordinary `l1s0` without
    /// becoming a new campaign location.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scene_variant: Option<String>,
    /// How many hostile-speaker conversions the source world carried when
    /// this bundle was assembled. A resident scene compares it against the
    /// live snapshot's count to know a conversation just armed an enemy and
    /// the geometry must rebuild in place. Zero — every recovered build —
    /// is omitted from the wire.
    #[serde(default, skip_serializing_if = "hostile_count_is_zero")]
    pub hostile_conversions: usize,
    pub manifest: LevelPlacementManifest,
    pub assets: Vec<LevelRenderAsset>,
    pub sprite_textures: Vec<String>,
}

fn hostile_count_is_zero(count: &usize) -> bool {
    *count == 0
}

/// One model/override-texture pair to load, with the archive texture name of
/// each of the model's own materials in material order.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LevelRenderAsset {
    pub model: String,
    pub texture: Option<String>,
    pub format: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub animation: Option<String>,
    pub material_textures: Vec<Option<String>>,
}

pub const SONY_CHARACTER_ROOT: &str = "ported/sony-k750";
const SONY_WEAPON_MODEL_PREFIX: &str = "ported/sony-k750/weap_";
const SONY_BODY_ACTION: &str = "ported/sony-k750/anim_pers.mtra";
const SONY_WEAPON_ACTION: &str = "ported/sony-k750/anim_weap.mtra";
const SONY_BODY_TEXTURE: &str = "ported/sony-k750/t3.png";
const SONY_WEAPON_TEXTURE: &str = "ported/sony-k750/t2.png";
const SONY_CHARACTER_RESOURCES: [&str; 11] = [
    "ported/sony-k750/pers_bandit.mbac",
    "ported/sony-k750/pers_killer.mbac",
    "ported/sony-k750/pers_stalker.mbac",
    "ported/sony-k750/pers_soldier.mbac",
    "ported/sony-k750/weap_AK74.mbac",
    "ported/sony-k750/weap_groza.mbac",
    "ported/sony-k750/weap_l85.mbac",
    SONY_BODY_ACTION,
    SONY_WEAPON_ACTION,
    SONY_BODY_TEXTURE,
    SONY_WEAPON_TEXTURE,
];

const AUTUMN_CAMP_LEVEL: &str = "levels/l1";
const AUTUMN_CAMP_SECTION: usize = 0;
const AUTUMN_CAMP_SKY: &str = "Sky2_00.z1";
// The modal recovered environment of Sky2-backed maps: all eleven Sky2
// sections use this background, while nine (l15s0..s8) also share this
// ambient pair. The remaining l11/l13 values are scene-specific overrides.
const AUTUMN_CAMP_AMBIENT_COLOR: u32 = 0x00ad_9cad;
const AUTUMN_CAMP_AMBIENT_INTENSITY: f32 = 2.0;
const AUTUMN_CAMP_BACKGROUND_COLOR: u32 = 0x0039_2e3d;
const AUTUMN_CAMP_SEATED_POSE_MS: f32 = 2_100.0;
pub const AUTUMN_CAMP_SCENE_ID: &str = "autumn_camp";
pub const AUTUMN_CAMP_LOCATION_ID: &str = "l1s4";
/// The military body the promoted merchant wears. The body is presentation's
/// choice; *which* interactive wears it comes from the engine's
/// [`stalker_engine::secret_trader_interactive_index`], the same owner that
/// promotes the stock tier.
const SECRET_TRADER_TEXTURE: &str = "psoldier.png";

/// Applies the hidden Letov staging to the live first-camp render bundle.
///
/// The recovered bundle remains the source: this optional presentation pass
/// only moves the five type-4 camp characters into a close ring around the
/// fire, pins every one to Makhno's existing seated frame, removes weapon
/// meshes, adds one non-interactive seated body directly below the player
/// camera, and
/// exchanges the room's Sky1 dome and environment for the common recovered
/// Sky2 profile. Interactive identity comes from the live trigger table, so
/// the transformation does not depend on incidental placement order.
pub fn stage_autumn_camp(
    bundle: &mut LevelRenderBundle,
    trigger_codes: &[Vec<stalker_engine::items::TriggerCode>],
    content: &ContentDatabase,
) -> Result<bool, LevelBundleError> {
    if bundle.level.as_str() != AUTUMN_CAMP_LEVEL {
        return Ok(false);
    }
    let initial_viewpoint_index = bundle.manifest.initial_viewpoint_index.unwrap_or(0);
    let Some(section) = bundle
        .manifest
        .sections
        .iter_mut()
        .find(|section| section.index == AUTUMN_CAMP_SECTION)
    else {
        return Ok(false);
    };
    let Some(section_codes) = trigger_codes.get(AUTUMN_CAMP_SECTION) else {
        return Ok(false);
    };

    section.ambient_light_color = AUTUMN_CAMP_AMBIENT_COLOR;
    section.ambient_light_intensity = AUTUMN_CAMP_AMBIENT_INTENSITY;
    section.background_color = AUTUMN_CAMP_BACKGROUND_COLOR;

    // X/Z positions form a close ring around the recovered fire at
    // [3.6, *, 2.7]. The northeast sector stays empty so the recovered player
    // camera at [5, 1.6, 6] retains an unobstructed line to the flames.
    let staged_pose = |code: stalker_engine::items::TriggerCode| -> Option<([f32; 3], f32)> {
        Some(match code.0 {
            5 => ([4.8, 0.3, 0.7], -30.964),
            7 => ([5.9, 0.3, 2.5], -85.03),
            6 => ([2.3, 0.3, 4.9], 138.814),
            1 => ([1.3, 0.3, 2.7], 90.0),
            4 => ([2.2, 0.3, 1.1], 41.186),
            _ => return None,
        })
    };

    let mut staged_characters = 0usize;
    let mut changed_sky = false;
    let mut player_body = None;
    for instance in &mut section.instances {
        if instance.model.name == "Sky1_00.z1" {
            instance.model = placement_resource(AUTUMN_CAMP_SKY);
            changed_sky = true;
        }
        if instance.object_type_kind() != LevelObjectType::Character {
            continue;
        }
        let Some(code) = instance
            .interactive_index
            .and_then(|index| section_codes.get(index))
            .copied()
        else {
            continue;
        };
        let Some((translation, yaw_degrees)) = staged_pose(code) else {
            continue;
        };
        let Some(transform) = instance.transform.as_mut() else {
            continue;
        };
        transform.translation = translation;
        transform.orientation = glam::Quat::from_rotation_y(yaw_degrees.to_radians()).to_array();
        for component in &mut instance.character_components {
            component.animation_time_ms = AUTUMN_CAMP_SEATED_POSE_MS;
        }
        instance.character_components.retain(|component| {
            !component
                .source_user_ids
                .iter()
                .any(|user_id| (22..=24).contains(user_id))
                && !component.model.name.starts_with(SONY_WEAPON_MODEL_PREFIX)
        });
        if code.0 == 5 {
            player_body = Some(instance.clone());
        }
        staged_characters += 1;
    }

    let camera = section
        .viewpoints
        .iter()
        .find(|viewpoint| viewpoint.index == initial_viewpoint_index)
        .map(|viewpoint| viewpoint.camera)
        .ok_or_else(|| LevelBundleError("autumn_camp has no initial camera viewpoint".into()))?;
    let mut player_body = player_body
        .ok_or_else(|| LevelBundleError("autumn_camp has no Makhno body to clone".into()))?;
    player_body.interactive_index = None;
    let transform = player_body
        .transform
        .as_mut()
        .ok_or_else(|| LevelBundleError("autumn_camp player body has no transform".into()))?;
    // This is the player's body, not a sixth person ahead of them. Its root
    // shares the camera's horizontal coordinates and sits below it. The cloned
    // Makhno basis faces out of the camera; the half turn makes the proxy face
    // the fire with everybody else.
    transform.translation = [camera.position[0], 0.3, camera.position[2]];
    transform.orientation =
        glam::Quat::from_rotation_y((camera.yaw_degrees + 180.0).to_radians()).to_array();
    section.instances.push(player_body);

    if changed_sky
        && !bundle
            .assets
            .iter()
            .any(|asset| asset.model == AUTUMN_CAMP_SKY && asset.texture.is_none())
    {
        bundle
            .assets
            .push(render_asset(content, AUTUMN_CAMP_SKY.to_owned(), None)?);
        bundle.assets.sort_by(|left, right| {
            (&left.model, &left.texture).cmp(&(&right.model, &right.texture))
        });
    }
    if !changed_sky || staged_characters != 5 {
        return Err(LevelBundleError(format!(
            "autumn_camp requires one Sky1 dome and five staged characters; sky={changed_sky}, characters={staged_characters}"
        )));
    }
    bundle.scene_variant = Some(AUTUMN_CAMP_SCENE_ID.to_owned());
    Ok(true)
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
        asset_key: None,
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
    let (format, animation, scene) = if model.ends_with(".z1") {
        ("z1", None, stalker_scene::from_z1(bytes))
    } else if model.ends_with(".m3g") {
        ("m3g", None, stalker_scene::from_m3g(bytes))
    } else if model.starts_with(SONY_CHARACTER_ROOT) && model.ends_with(".mbac") {
        let (texture_name, action_name) = if model.contains("/pers_") {
            (SONY_BODY_TEXTURE, SONY_BODY_ACTION)
        } else if model.contains("/weap_") {
            (SONY_WEAPON_TEXTURE, SONY_WEAPON_ACTION)
        } else {
            return Err(LevelBundleError(format!(
                "ported Sony model {model} is neither a body nor a weapon"
            )));
        };
        let action = content
            .asset(action_name)
            .ok_or_else(|| LevelBundleError(format!("character action {action_name} is absent")))?
            .bytes();
        let scene = stalker_scene::from_mascot(bytes, texture_name, [256, 256], Some(action))
            .and_then(stalker_scene::port_mascot_character_to_m3g);
        ("mascot-character", Some(action_name.to_owned()), scene)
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
        animation,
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

fn sony_character_port_available(content: &ContentDatabase) -> bool {
    SONY_CHARACTER_RESOURCES
        .iter()
        .all(|name| content.asset(name).is_some())
}

fn sony_body_model(texture: &str) -> Option<&'static str> {
    match texture {
        "pbandit.png" => Some("ported/sony-k750/pers_bandit.mbac"),
        "pkiller.png" => Some("ported/sony-k750/pers_killer.mbac"),
        "pstalker.png" => Some("ported/sony-k750/pers_stalker.mbac"),
        "psoldier.png" => Some("ported/sony-k750/pers_soldier.mbac"),
        _ => None,
    }
}

fn sony_weapon_model(user_id: u32) -> Option<&'static str> {
    match user_id {
        22 => Some("ported/sony-k750/weap_AK74.mbac"),
        23 => Some("ported/sony-k750/weap_groza.mbac"),
        24 => Some("ported/sony-k750/weap_l85.mbac"),
        _ => None,
    }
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
        role: None,
        model: placement_resource(model),
        texture_override: texture.map(placement_resource),
        source_user_ids,
        texture_override_user_ids,
        animation_time_ms,
        player_weapon_slot: None,
        player_armor_items: Vec::new(),
        initially_visible: true,
    }
}

/// Accepted port presentation: the third-person walk model wears the
/// equipped suit's faction body. The chain armour jacket is the bandits'
/// gear and the mercenary overalls are the killers' — the two suits the
/// recovered content ties to a faction; every other suit (and the bare
/// jacket start) keeps the stalker body. `-1` is the unarmored walk.
pub fn player_body_texture_name(armor_item: stalker_engine::items::ItemId) -> &'static str {
    use stalker_engine::items::item_id;
    match armor_item {
        item_id::CHAIN_ARMOR_JACKET => "pbandit.png",
        item_id::MERCENARY_OVERALLS => "pkiller.png",
        _ => "pstalker.png",
    }
}

/// Every armor selector value the walk model distinguishes: the six suits
/// plus the unarmored `-1`.
const PLAYER_ARMOR_SELECTORS: [stalker_engine::items::ItemId; 7] = [
    stalker_engine::items::ItemId(-1),
    stalker_engine::items::ItemId(110),
    stalker_engine::items::ItemId(111),
    stalker_engine::items::ItemId(112),
    stalker_engine::items::ItemId(113),
    stalker_engine::items::ItemId(114),
    stalker_engine::items::ItemId(115),
];

/// Groups the armor selectors by the faction body each one wears on this
/// build, resolved through the enemy-skin tier so a single-skin archive
/// collapses to one untagged stalker body exactly as before.
fn player_body_variants(
    skin_tier: &EnemySkinTier,
) -> Vec<(&'static str, Vec<stalker_engine::items::ItemId>)> {
    let mut variants: Vec<(&'static str, Vec<stalker_engine::items::ItemId>)> = Vec::new();
    for armor in PLAYER_ARMOR_SELECTORS {
        let resolved = skin_tier.character_texture_name(player_body_texture_name(armor));
        match variants
            .iter_mut()
            .find(|(texture, _)| *texture == resolved)
        {
            Some((_, selectors)) => selectors.push(armor),
            None => variants.push((resolved, vec![armor])),
        }
    }
    variants
}

/// Composes the shared `pers.m3g` character group for a type-4 interactive
/// record: the twelve body nodes plus an optional accessory node, both posed
/// at the record's animation code frame.
fn special_character_components(
    model: &str,
    texture: Option<&str>,
    accessory: i8,
    animation_code: i8,
    use_sony_art: bool,
    asset_keys: &mut AssetKeys,
) -> Result<Vec<LevelCharacterComponent>, LevelBundleError> {
    let animation_code = u8::try_from(animation_code)
        .map_err(|_| LevelBundleError("negative M3G character animation code".into()))?;
    let animation_time_ms = f32::from(animation_code) * 100.0;
    let ported_body = use_sony_art
        .then(|| texture.and_then(sony_body_model))
        .flatten();
    let mut components = if let Some(body) = ported_body {
        vec![character_component(
            body,
            None,
            Vec::new(),
            Vec::new(),
            animation_time_ms,
            asset_keys,
        )]
    } else {
        let body_ids = CHARACTER_BODY_USER_IDS.to_vec();
        vec![character_component(
            model,
            texture,
            body_ids.clone(),
            body_ids,
            animation_time_ms,
            asset_keys,
        )]
    };
    if accessory > 0 {
        let user_id = accessory as u32;
        if let Some(weapon) = use_sony_art.then(|| sony_weapon_model(user_id)).flatten() {
            components.push(character_component(
                weapon,
                None,
                Vec::new(),
                Vec::new(),
                animation_time_ms,
                asset_keys,
            ));
        } else {
            components.push(character_component(
                model,
                None,
                vec![user_id],
                Vec::new(),
                animation_time_ms,
                asset_keys,
            ));
        }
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

fn third_person_player_components(
    use_sony_art: bool,
    skin_tier: &EnemySkinTier,
    asset_keys: &mut AssetKeys,
) -> Vec<LevelCharacterComponent> {
    let body_ids = CHARACTER_BODY_USER_IDS.to_vec();
    let mut components = if use_sony_art {
        // The ported Figure is one complete authored character. Node 25 is a
        // rigid, independently animated child of the old M3G skeleton; adding
        // it beside a Mascot body mixes incompatible attachment motion and
        // makes the backpack jump during scripted walks. The port ships all
        // four faction figures, so the armor variants bypass the archive's
        // skin tier — that tier describes the M3G `p*.png` payload.
        let mut variants: Vec<(&'static str, Vec<stalker_engine::items::ItemId>)> = Vec::new();
        for armor in PLAYER_ARMOR_SELECTORS {
            let faction = player_body_texture_name(armor);
            match variants.iter_mut().find(|(texture, _)| *texture == faction) {
                Some((_, selectors)) => selectors.push(armor),
                None => variants.push((faction, vec![armor])),
            }
        }
        variants
            .into_iter()
            .map(|(faction, selectors)| {
                let model =
                    sony_body_model(faction).expect("every faction body has a ported Sony figure");
                let mut body =
                    character_component(model, None, Vec::new(), Vec::new(), 0.0, asset_keys);
                // `stalker-scene` stays engine-independent, so the typed
                // selector list crosses into it as the raw wire shorts.
                body.player_armor_items = selectors.iter().map(|item| item.0).collect();
                body
            })
            .collect()
    } else {
        let mut components: Vec<LevelCharacterComponent> = player_body_variants(skin_tier)
            .into_iter()
            .map(|(texture, selectors)| {
                let mut body = character_component(
                    "pers.m3g",
                    Some(texture),
                    body_ids.clone(),
                    body_ids.clone(),
                    0.0,
                    asset_keys,
                );
                // `stalker-scene` stays engine-independent, so the typed
                // selector list crosses into it as the raw wire shorts.
                body.player_armor_items = selectors.iter().map(|item| item.0).collect();
                body
            })
            .collect();
        components.push(character_component(
            "pers.m3g",
            None,
            vec![PLAYER_ATTACHMENT_USER_ID],
            Vec::new(),
            0.0,
            asset_keys,
        ));
        components
    };
    for component in &mut components {
        component.initially_visible = false;
    }
    for (weapon_slot, user_id) in [
        (stalker_engine::items::weapon_slot::AK_47, 22),
        (stalker_engine::items::weapon_slot::GROZA_OC_14, 23),
        (stalker_engine::items::weapon_slot::ENFIELD_L85S, 24),
    ] {
        let mut weapon = if use_sony_art {
            character_component(
                sony_weapon_model(user_id).expect("the recovered long-gun node is mapped"),
                None,
                Vec::new(),
                Vec::new(),
                0.0,
                asset_keys,
            )
        } else {
            character_component("pers.m3g", None, vec![user_id], Vec::new(), 0.0, asset_keys)
        };
        weapon.initially_visible = false;
        // `stalker-scene` stays engine-independent; the slot crosses into
        // it as the recovered wire byte.
        weapon.player_weapon_slot = Some(i8::from(weapon_slot));
        components.push(weapon);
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

/// Mascot body and separately animated weapon model for one recovered enemy
/// archetype. This is the Sony renderer's equivalent of
/// [`enemy_body_texture_name`] plus [`enemy_weapon_user_id`].
pub fn enemy_mascot_models(archetype: i8) -> Option<(&'static str, &'static str)> {
    let body = match archetype {
        0..=3 => "pers_bandit.mbac",
        4..=6 => "pers_killer.mbac",
        7..=9 => "pers_stalker.mbac",
        10..=12 => "pers_soldier.mbac",
        _ => return None,
    };
    let weapon = match archetype {
        0 | 1 | 4 | 7 | 10 => "weap_AK74.mbac",
        2 | 5 | 8 | 11 => "weap_groza.mbac",
        3 | 6 | 9 | 12 => "weap_l85.mbac",
        _ => return None,
    };
    Some((body, weapon))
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

/// The weapon a `WeaponSlot` holds, as `WeaponSlot` names them. Total now
/// that the slot is a closed enum.
pub fn weapon_slot_name(slot: stalker_engine::items::WeaponSlot) -> &'static str {
    match slot {
        stalker_engine::items::weapon_slot::PISTOL => "Fort-12 pistol",
        stalker_engine::items::weapon_slot::AK_47 => "AK-47",
        stalker_engine::items::weapon_slot::GROZA_OC_14 => "OC-14 Groza",
        stalker_engine::items::weapon_slot::ENFIELD_L85S => "Enfield L85S",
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
    use_sony_art: bool,
    asset_keys: &mut AssetKeys,
) -> Result<Vec<LevelCharacterComponent>, LevelBundleError> {
    let texture = tier
        .body_texture_name(archetype)
        .ok_or_else(|| LevelBundleError("unsupported M3G enemy archetype".into()))?;
    let accessory = enemy_weapon_user_id(archetype)
        .ok_or_else(|| LevelBundleError("unsupported M3G enemy archetype".into()))?;
    if use_sony_art {
        Ok(vec![
            character_component(
                sony_body_model(texture)
                    .ok_or_else(|| LevelBundleError("unsupported Sony body skin".into()))?,
                None,
                Vec::new(),
                Vec::new(),
                0.0,
                asset_keys,
            ),
            character_component(
                sony_weapon_model(accessory)
                    .ok_or_else(|| LevelBundleError("unsupported Sony weapon mesh".into()))?,
                None,
                Vec::new(),
                Vec::new(),
                0.0,
                asset_keys,
            ),
        ])
    } else {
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
    world_render_bundle_with_trader_state(world, content, profile, false)
}

/// The one live-session bundle assembly both hosts run: the session's world
/// through the campaign-aware bundle, then the optional hidden Letov camp
/// staging. The Letov condition itself stays host-owned (each host has its
/// own trigger surface); everything downstream of that bool must not fork,
/// or the desktop and browser rendered worlds silently drift.
pub fn session_render_bundle(
    session: &stalker_engine::GameSession,
    letov_easter_egg: bool,
) -> Result<LevelRenderBundle, LevelBundleError> {
    let world = session
        .level_world()
        .ok_or_else(|| LevelBundleError("the game session has no level world".into()))?;
    let mut bundle = world_render_bundle_for_campaign(
        world,
        session.content(),
        LevelRuntimeProfile::M3g,
        session.campaign(),
    )?;
    if letov_easter_egg {
        if let Some(gameplay) = session.gameplay() {
            stage_autumn_camp(
                &mut bundle,
                &gameplay.interactive_trigger_codes,
                session.content(),
            )?;
        }
    }
    Ok(bundle)
}

/// Live-game variant of [`world_render_bundle`]. The static museum view keeps
/// the authored novice trader, while a campaign that completed Parent's
/// coffee quest substitutes the military body at the same moment the engine
/// promotes that merchant to the secret stock tier.
pub fn world_render_bundle_for_campaign(
    world: &LevelWorld,
    content: &ContentDatabase,
    profile: LevelRuntimeProfile,
    campaign: &DialogueContext,
) -> Result<LevelRenderBundle, LevelBundleError> {
    let mut bundle = world_render_bundle_with_trader_state(
        world,
        content,
        profile,
        secret_trader_unlocked(campaign),
    )?;
    // Refusing Whistler kills him: his placed character holds the shared
    // corpse frame instead of the wounded idle, and the bundle names the
    // staging so a resident scene knows to reload when he dies mid-visit.
    if world.level_id().as_str() == format!("levels/l{}", stalker_engine::WHISTLER_SITE.0)
        && stalker_engine::whistler_refused_dead(campaign)
    {
        stage_whistler_corpse(world, &mut bundle);
    }
    // A hostile-speaker conversion put an enemy record at a placed
    // character's own spot; the character itself must stop drawing or the
    // scene shows the man twice — seated beside the enemy he became. The
    // enemy body comes from the map's enemy records like every other
    // enemy's. The count lets a resident scene notice the conversion.
    for hostile in world.hostile_slots() {
        let Some(section) = bundle
            .manifest
            .sections
            .iter_mut()
            .find(|section| section.index == hostile.section)
        else {
            continue;
        };
        section
            .instances
            .retain(|instance| instance.interactive_index != Some(hostile.interactive_index));
    }
    bundle.hostile_conversions = world.hostile_slots().len();
    stage_hostile_speaker_weapons(world, content, profile, &mut bundle)?;
    Ok(bundle)
}

/// Arms every speaker the data can turn hostile with his fighting weapon
/// while he is still seated: the man holds the same gun before and after
/// the aggression, so the conversion changes his posture, never his kit.
/// An authored seated accessory is replaced by the archetype's weapon; a
/// converted speaker's instance is already gone from the bundle — his
/// enemy body carries the weapon through the ordinary enemy composition.
fn stage_hostile_speaker_weapons(
    world: &LevelWorld,
    content: &ContentDatabase,
    profile: LevelRuntimeProfile,
    bundle: &mut LevelRenderBundle,
) -> Result<(), LevelBundleError> {
    let Ok(data) = stalker_engine::data::GameData::from_definitions(content.definitions()) else {
        return Ok(());
    };
    let use_sony_art =
        profile == LevelRuntimeProfile::M3g && sony_character_port_available(content);
    for (speaker, hostile) in data.hostile_speakers() {
        let Some(state) = stalker_content::n70_dialogue_bindings()
            .iter()
            .find(|binding| binding.id == speaker)
            .and_then(|binding| u8::try_from(binding.speaker_id).ok())
        else {
            continue;
        };
        let Some(weapon) = enemy_weapon_user_id(i8::from(hostile.archetype)) else {
            continue;
        };
        for (section_index, section) in world.map().sections.iter().enumerate() {
            let Some(interactive_index) = section
                .instances
                .iter()
                .filter(|instance| instance.kind == LevelInstanceKind::Interactive)
                .position(|instance| instance.state == Some(state))
            else {
                continue;
            };
            let Some(manifest_section) = bundle
                .manifest
                .sections
                .iter_mut()
                .find(|section| section.index == section_index)
            else {
                continue;
            };
            let Some(instance) = manifest_section
                .instances
                .iter_mut()
                .find(|instance| instance.interactive_index == Some(interactive_index))
            else {
                continue;
            };
            let Some(body) = instance.character_components.first().cloned() else {
                continue;
            };
            // The authored record may seat him with a different accessory —
            // the scientist's own pistol — which the fighting weapon
            // replaces: same gun before and after the aggression.
            instance.character_components.truncate(1);
            let mut asset_keys = AssetKeys::new();
            let component = if use_sony_art {
                let Some(model) = sony_weapon_model(weapon) else {
                    continue;
                };
                character_component(
                    model,
                    None,
                    Vec::new(),
                    Vec::new(),
                    body.animation_time_ms,
                    &mut asset_keys,
                )
            } else {
                character_component(
                    &body.model.name,
                    None,
                    vec![weapon],
                    Vec::new(),
                    body.animation_time_ms,
                    &mut asset_keys,
                )
            };
            instance.character_components.push(component);
            for (model, texture) in asset_keys.into_keys() {
                let staged = bundle
                    .assets
                    .iter()
                    .any(|asset| asset.model == model && asset.texture == texture);
                if !staged {
                    bundle.assets.push(render_asset(content, model, texture)?);
                }
            }
        }
    }
    Ok(())
}

/// The bundle variant name a dead Whistler stages under.
pub const WHISTLER_DEAD_SCENE_VARIANT: &str = "whistler-dead";

/// How far the staged corpse is pulled toward the room's entry viewpoint.
/// The corpse frame lies the body flat, and flat from the seated spot
/// reaches into the wall behind him; the pull is along the sight line from
/// the viewpoint, so the engine's aim window — whose yaw is computed from
/// the unmoved map record — still lands on the body.
pub const WHISTLER_CORPSE_PULL: f32 = 2.2;

/// Freezes Whistler's character components on the shared corpse frame —
/// `ENEMY_CORPSE_POSE_MS`, the clip frame every defeated body holds — and
/// pulls the body clear of the wall behind his seated spot.
fn stage_whistler_corpse(world: &LevelWorld, bundle: &mut LevelRenderBundle) {
    bundle.scene_variant = Some(WHISTLER_DEAD_SCENE_VARIANT.to_owned());
    let Some(index) = stalker_engine::whistler_interactive_index(world.map()) else {
        return;
    };
    let viewpoint = world
        .map()
        .sections
        .get(stalker_engine::WHISTLER_SITE.1)
        .and_then(|section| section.viewpoints.first())
        .map(|viewpoint| viewpoint.position);
    let Some(section) = bundle
        .manifest
        .sections
        .iter_mut()
        .find(|section| section.index == stalker_engine::WHISTLER_SITE.1)
    else {
        return;
    };
    let Some(instance) = section
        .instances
        .iter_mut()
        .find(|instance| instance.interactive_index == Some(index))
    else {
        return;
    };
    instance.animation_time_ms = stalker_engine::enemy_pose::ENEMY_CORPSE_POSE_MS;
    for component in &mut instance.character_components {
        component.animation_time_ms = stalker_engine::enemy_pose::ENEMY_CORPSE_POSE_MS;
    }
    if let (Some(viewpoint), Some(transform)) = (viewpoint, instance.transform.as_mut()) {
        let translation = &mut transform.translation;
        let dx = viewpoint[0] - translation[0];
        let dz = viewpoint[2] - translation[2];
        let length = (dx * dx + dz * dz).sqrt();
        if length > f32::EPSILON {
            let pull = WHISTLER_CORPSE_PULL.min(length * 0.7);
            translation[0] += dx / length * pull;
            translation[2] += dz / length * pull;
        }
    }
}

fn world_render_bundle_with_trader_state(
    world: &LevelWorld,
    content: &ContentDatabase,
    profile: LevelRuntimeProfile,
    secret_trader_active: bool,
) -> Result<LevelRenderBundle, LevelBundleError> {
    let level = world.map();
    let graph = level
        .placement_graph(profile)
        .map_err(|error| LevelBundleError(error.to_string()))?;
    let mut asset_keys = AssetKeys::new();
    let use_sony_art =
        profile == LevelRuntimeProfile::M3g && sony_character_port_available(content);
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
    let secret_trader_index = (secret_trader_active
        && world.level_id().as_str()
            == format!("levels/l{}", stalker_engine::SECRET_TRADER_SITE.0))
    .then(|| stalker_engine::secret_trader_interactive_index(level))
    .flatten();
    let sections = graph
        .sections
        .into_iter()
        .map(|placement_section| {
            let section_index = placement_section.index;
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
                    let is_secret_trader = secret_trader_index == Some(instance.kind_index)
                        && section_index == stalker_engine::SECRET_TRADER_SITE.1
                        && instance.kind == LevelInstanceKind::Interactive;
                    let recovered_texture = if is_secret_trader {
                        Some(SECRET_TRADER_TEXTURE.to_owned())
                    } else {
                        (!instance.texture.is_empty() && instance.texture != "null.png")
                            .then_some(instance.texture.clone())
                    };
                    let texture = recovered_texture
                        .clone()
                        .filter(|name| content.asset(name).is_some());
                    let object_type = instance.object_type_kind();
                    if object_type == LevelObjectType::ScaledSprite {
                        if let Some(texture) = texture.as_ref() {
                            sprite_textures.insert(texture.clone(), ());
                        }
                    } else if object_type != LevelObjectType::Character {
                        if let Some(model) = model.as_ref() {
                            asset_keys.insert((model.clone(), texture.clone()), ());
                        }
                    }
                    let character_components = if object_type == LevelObjectType::Character {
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
                            use_sony_art,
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
                        source_user_ids: if object_type == LevelObjectType::M3gMesh {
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
                    let components = enemy_components(
                        enemy.archetype,
                        skin_tier,
                        use_sony_art,
                        &mut asset_keys,
                    )?;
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
                    components: third_person_player_components(
                        use_sony_art,
                        &skin_tier,
                        &mut asset_keys,
                    ),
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
        scene_variant: None,
        hostile_conversions: 0,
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
            let mut default_camera = Camera::new(bounds, up);
            if manifest.runtime_profile == LevelRuntimeProfile::Mascot {
                // Mascot's recovered (x, -z, y) basis puts the equivalent M3G
                // +Z inspection side on -Y. Keep default room framing on the
                // same physical side without changing standalone MBAC views.
                default_camera.yaw = std::f32::consts::PI - default_camera.yaw;
                default_camera.update_orbit_position();
            }
            InspectionSection {
                index: section.index,
                default_camera: default_camera.inspection_pose(),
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
