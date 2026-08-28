use rusqlite::{params, Connection};
use serde::Serialize;
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::cmp::Ordering;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

type Result<T> = std::result::Result<T, Box<dyn Error>>;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
enum ExportProfile {
    Full,
    Safe,
}

impl ExportProfile {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "full" => Ok(Self::Full),
            "safe" => Ok(Self::Safe),
            _ => Err(format!("unknown profile {value:?}; expected full or safe").into()),
        }
    }
}

#[derive(Debug, Serialize)]
struct Catalog {
    schema_version: u32,
    profile: ExportProfile,
    builds: Vec<BuildRecord>,
    resources: Vec<ResourceRecord>,
    counts: Counts,
}

#[derive(Debug, Serialize)]
struct Counts {
    builds: usize,
    resources: usize,
    occurrences: usize,
}

#[derive(Debug, Serialize)]
struct BuildRecord {
    archive: String,
    sha256: String,
    size: u64,
    lineage: String,
    class_count: u32,
    manifest: Value,
    /// The build's own `META-INF/MANIFEST.MF` payload. It is per-build
    /// metadata with nothing to exhibit, so the build page is where it is
    /// presented and where its bytes stay reachable.
    manifest_sha256: Option<String>,
    manifest_url: Option<String>,
    resource_count: usize,
}

#[derive(Debug, Clone, Serialize)]
struct OccurrenceRecord {
    #[serde(skip)]
    build_id: i64,
    archive: String,
    lineage: String,
    path: String,
    compressed_size: u64,
    crc32: u32,
}

#[derive(Debug, Clone)]
struct BuildResource {
    sha256: String,
    kind: String,
    width: Option<u32>,
    height: Option<u32>,
    data: Vec<u8>,
    material_texture_names: Vec<String>,
}

#[derive(Debug, Clone)]
struct BuildObjectRegistry {
    path: String,
    sha256: String,
    data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct TextureReference {
    material_index: usize,
    name: String,
    sha256: Option<String>,
    url: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
}

#[derive(Debug, Serialize)]
struct TextureSet {
    id: String,
    archives: Vec<String>,
    textures: Vec<TextureReference>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct LevelResourceReference {
    name: String,
    sha256: Option<String>,
    kind: Option<String>,
    asset_url: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct LevelObjectReference {
    index: usize,
    object_type: i8,
    subtype: i8,
    model: LevelResourceReference,
    texture: LevelResourceReference,
    material_textures: Vec<TextureReference>,
    render_mode: i8,
    flags: i8,
    scale: f32,
    character_components: Vec<BuildBoundCharacterComponent>,
}

#[derive(Debug, Serialize)]
struct LevelObjectSet {
    id: String,
    runtime_profile: stalker_scene::LevelRuntimeProfile,
    /// A representative `objects` registry among the merged builds: the table
    /// that binds every placed model index to its archive model and atlas. It
    /// is a data file with nothing to render on its own, so the level pages it
    /// produced are where it is presented and where its payload stays
    /// reachable. Builds whose registry bytes differ but resolve to identical
    /// objects and enemy resources share one set, so this names the first.
    registry_name: String,
    registry_sha256: String,
    registry_url: Option<String>,
    archives: Vec<String>,
    objects: Vec<LevelObjectReference>,
    enemy_archetypes: Vec<BuildBoundEnemyArchetype>,
    placement_url: Option<String>,
}

#[derive(Debug, Serialize)]
struct BuildBoundLevelPlacementManifest {
    format: &'static str,
    version: u8,
    level_sha256: String,
    object_set_id: String,
    runtime_profile: stalker_scene::LevelRuntimeProfile,
    registry_sha256: String,
    archives: Vec<String>,
    initial_section_index: Option<usize>,
    initial_viewpoint_index: Option<usize>,
    sections: Vec<BuildBoundLevelPlacementSection>,
}

#[derive(Debug, Serialize)]
struct BuildBoundLevelPlacementSection {
    index: usize,
    ambient_light_color: u32,
    ambient_light_intensity: f32,
    background_color: u32,
    viewpoints: Vec<BuildBoundLevelViewpoint>,
    navigation: Vec<BuildBoundLevelNavigation>,
    instances: Vec<BuildBoundLevelInstance>,
    enemies: Vec<BuildBoundLevelEnemy>,
}

#[derive(Debug, Clone, Serialize)]
struct BuildBoundLevelViewpoint {
    index: usize,
    position: [f32; 3],
    camera: stalker_scene::LevelViewpointCameraPose,
    destination_section_index: Option<usize>,
    destination_viewpoint_index: Option<usize>,
    yaw_limits_degrees: [u8; 2],
    transition_kind: i8,
    transition_index: Option<u8>,
}

#[derive(Debug, Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum BuildBoundLevelNavigationKind {
    Viewpoint,
    SectionLink,
}

#[derive(Debug, Clone, Serialize)]
struct BuildBoundLevelNavigation {
    kind: BuildBoundLevelNavigationKind,
    source_viewpoint_index: Option<usize>,
    destination_section_index: usize,
    destination_viewpoint_index: Option<usize>,
    transition_kind: i8,
    transition_index: Option<u8>,
}

#[derive(Debug, Serialize)]
struct BuildBoundLevelInstance {
    kind: stalker_scene::LevelInstanceKind,
    kind_index: usize,
    interactive_index: Option<usize>,
    object_index: u8,
    object_type: i8,
    subtype: i8,
    model: LevelResourceReference,
    texture: LevelResourceReference,
    material_textures: Vec<TextureReference>,
    source_user_ids: Vec<u32>,
    texture_override_user_ids: Vec<u32>,
    render_mode: i8,
    flags: i8,
    registry_scale: f32,
    sprite: Option<stalker_scene::ScaledSprite>,
    animation_time_ms: f32,
    character_components: Vec<BuildBoundCharacterComponent>,
    transform: Option<stalker_scene::NodeTransform>,
    unresolved_reason: Option<stalker_scene::LevelPlacementUnresolvedReason>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum CharacterComponentRole {
    Body,
    WeaponOrAccessory,
    MuzzleFlash,
}

impl From<CharacterComponentRole> for stalker_scene::compose::LevelCharacterComponentRole {
    fn from(value: CharacterComponentRole) -> Self {
        match value {
            CharacterComponentRole::Body => Self::Body,
            CharacterComponentRole::WeaponOrAccessory => Self::WeaponOrAccessory,
            CharacterComponentRole::MuzzleFlash => Self::MuzzleFlash,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct BuildBoundCharacterComponent {
    role: CharacterComponentRole,
    model: LevelResourceReference,
    texture_override: Option<LevelResourceReference>,
    material_textures: Vec<TextureReference>,
    source_user_ids: Vec<u32>,
    texture_override_user_ids: Vec<u32>,
    animation_time_ms: f32,
    initially_visible: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
struct BuildBoundEnemyArchetype {
    archetype: i8,
    components: Vec<BuildBoundCharacterComponent>,
}

#[derive(Debug, Serialize)]
struct BuildBoundLevelEnemy {
    index: usize,
    archetype: i8,
    viewpoint_index: Option<usize>,
    direction_flags: [i8; 5],
    transform: stalker_scene::NodeTransform,
    components: Vec<BuildBoundCharacterComponent>,
}

#[derive(Debug, Serialize)]
struct DataPackFontSummary {
    glyph_count: usize,
    height: i8,
    fallback_width: i8,
    spacing: i8,
}

#[derive(Debug, Serialize)]
struct DataPackImageSlotSummary {
    /// The `/i<slot>.png` this index names.
    slot: i8,
    crop_count: usize,
}

#[derive(Debug, Clone, Serialize)]
struct DerivedAsset {
    id: String,
    label: String,
    kind: String,
    url: String,
    width: Option<u32>,
    height: Option<u32>,
}

/// The Mascot MTRA action table the recovered runtime binds to one model.
///
/// An `.mtra` file is a bone/pattern key-frame table with no geometry of its
/// own; it means nothing except against the skeleton it drives. It is
/// therefore presented on the pages of the models it drives rather than as an
/// exhibit, and this reference is what keeps its payload reachable.
#[derive(Debug, Clone, Serialize)]
struct AnimationTrackReference {
    name: String,
    sha256: String,
    blob_url: Option<String>,
    bone_count: u16,
    frame_counts: Vec<u16>,
    /// Whether the recovered model is posed with this table's bone channels.
    /// A one-bone weapon still uses its root channel as the authored hand
    /// attachment transform when composed with a character.
    drives_bones: bool,
}

#[derive(Debug, Serialize)]
struct ResourceRecord {
    sha256: String,
    /// Hash of decoded RGBA pixels plus dimensions for browser-ready PNGs.
    /// Source bytes remain independently catalogued; this identity is only
    /// for collapsing encoding-only duplicates on the museum shelf.
    pixel_sha256: Option<String>,
    /// Cross-renderer identity recovered from corresponding level records.
    /// Z1 and Mascot MBAC payloads in one family depict the same logical
    /// level object, even though their source formats and geometry differ.
    #[serde(skip_serializing_if = "Option::is_none")]
    model_version_family: Option<String>,
    size: u64,
    kind: String,
    extension: String,
    width: Option<u32>,
    height: Option<u32>,
    render_status: String,
    blob_url: Option<String>,
    preview_url: Option<String>,
    derivatives: Vec<DerivedAsset>,
    texture_sets: Vec<TextureSet>,
    /// Present only on the shared character model: what each build can compose
    /// from the enemy skins it packages.
    character_skin_sets: Vec<CharacterSkinSet>,
    /// Present on images the shipping `d` sprite table crops from: what that
    /// table says this image holds.
    sprite_atlas_sets: Vec<SpriteAtlasSet>,
    /// Present on images the recovered levels place as an *animated*
    /// camera-facing sprite: the crop rectangles and the rate the runtime
    /// cycles them at.
    #[serde(skip_serializing_if = "Option::is_none")]
    sprite_animation: Option<SpriteAnimation>,
    /// Present on `model/m3g` containers: the addressable nodes the file holds
    /// and what the recovered level registries do with each one. An M3G
    /// container is a palette rather than a scene, so a viewer that draws all
    /// of it at once shows an arrangement the game never had.
    model_nodes: Vec<M3gNodeSummary>,
    level_object_sets: Vec<LevelObjectSet>,
    animation_track: Option<AnimationTrackReference>,
    analysis: Option<FormatAnalysis>,
    occurrences: Vec<OccurrenceRecord>,
}

#[derive(Debug, Clone)]
struct ModelIdentityCandidate {
    sha256: String,
    kind: String,
    stem: String,
}

#[derive(Debug)]
struct ResolvedLevelOccurrence {
    build_id: i64,
    runtime_profile: stalker_scene::LevelRuntimeProfile,
    graph: stalker_scene::LevelPlacementGraph,
}

/// Recovers which Z1 and Mascot MBAC payloads are two renderings of one level
/// object.
///
/// Registry indices are not semantic across the renderer split: M3G palette
/// and sprite slots shift the later entries. The shared level record identity
/// is semantic, however. A record at `(level, section, kind, kind_index)` is
/// the same placed object in both lineages, so resolving that record through
/// each build's own registry gives an evidence-backed cross-format pair.
fn cross_format_model_version_families(
    connection: &Connection,
    resources_by_build: &HashMap<i64, HashMap<String, BuildResource>>,
    registries_by_build: &HashMap<i64, BuildObjectRegistry>,
) -> Result<HashMap<String, String>> {
    let mut statement = connection.prepare(
        "SELECT o.build_id, b.lineage, o.path, r.data \
         FROM occurrences o \
         JOIN builds b ON b.id=o.build_id \
         JOIN resources r ON r.id=o.resource_id \
         WHERE r.kind='custom/level' \
         ORDER BY o.path, b.archive",
    )?;
    let mut levels = BTreeMap::<String, Vec<ResolvedLevelOccurrence>>::new();
    for row in statement.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, Vec<u8>>(3)?,
        ))
    })? {
        let (build_id, lineage, path, data) = row?;
        let runtime_profile = level_runtime_profile(&lineage)?;
        let registry = registries_by_build
            .get(&build_id)
            .ok_or_else(|| format!("build {build_id} has no same-build objects registry"))?;
        let map = stalker_scene::from_level_with_objects(&data, &registry.data)?;
        let graph = map.placement_graph(runtime_profile)?;
        let level_name = normalized_resource_path(&path)
            .rsplit('/')
            .next()
            .unwrap_or_default()
            .to_owned();
        levels
            .entry(level_name)
            .or_default()
            .push(ResolvedLevelOccurrence {
                build_id,
                runtime_profile,
                graph,
            });
    }

    let mut placed_pairs = HashSet::<(String, String)>::new();
    for (level_name, occurrences) in &levels {
        let m3g = occurrences
            .iter()
            .filter(|occurrence| {
                occurrence.runtime_profile == stalker_scene::LevelRuntimeProfile::M3g
            })
            .collect::<Vec<_>>();
        let mascot = occurrences
            .iter()
            .filter(|occurrence| {
                occurrence.runtime_profile == stalker_scene::LevelRuntimeProfile::Mascot
            })
            .collect::<Vec<_>>();
        if m3g.is_empty() || mascot.is_empty() {
            continue;
        }
        for left in &m3g {
            for right in &mascot {
                if left.graph.sections.len() != right.graph.sections.len() {
                    return Err(format!(
                        "{level_name} cross-format section count differs: {} M3G, {} Mascot",
                        left.graph.sections.len(),
                        right.graph.sections.len()
                    )
                    .into());
                }
                let left_resources = resources_by_build
                    .get(&left.build_id)
                    .expect("level occurrence build resources");
                let right_resources = resources_by_build
                    .get(&right.build_id)
                    .expect("level occurrence build resources");
                for (left_section, right_section) in
                    left.graph.sections.iter().zip(&right.graph.sections)
                {
                    for left_instance in &left_section.instances {
                        let Some(right_instance) =
                            right_section.instances.iter().find(|candidate| {
                                candidate.kind == left_instance.kind
                                    && candidate.kind_index == left_instance.kind_index
                            })
                        else {
                            return Err(format!(
                                "{level_name} section {} has no Mascot {:?} record {}",
                                left_section.index, left_instance.kind, left_instance.kind_index
                            )
                            .into());
                        };
                        let Some(left_model) =
                            left_resources.get(&normalized_resource_path(&left_instance.model))
                        else {
                            continue;
                        };
                        let Some(right_model) =
                            right_resources.get(&normalized_resource_path(&right_instance.model))
                        else {
                            continue;
                        };
                        if left_model.kind == "custom/z1" && right_model.kind == "model/mascot-mbac"
                        {
                            placed_pairs
                                .insert((left_model.sha256.clone(), right_model.sha256.clone()));
                        }
                    }
                }
            }
        }
    }

    let mut candidates = HashMap::<String, ModelIdentityCandidate>::new();
    for resources in resources_by_build.values() {
        for (path, resource) in resources {
            if resource.kind != "custom/z1" && resource.kind != "model/mascot-mbac" {
                continue;
            }
            let file_name = path.rsplit('/').next().unwrap_or(path);
            let stem = file_name
                .rsplit_once('.')
                .map_or(file_name, |(stem, _)| stem)
                .to_ascii_lowercase();
            candidates
                .entry(resource.sha256.clone())
                .or_insert_with(|| ModelIdentityCandidate {
                    sha256: resource.sha256.clone(),
                    kind: resource.kind.clone(),
                    stem,
                });
        }
    }
    model_version_families_from_evidence(placed_pairs, candidates.into_values())
}

/// Assigns stable family IDs from placement pairs and the packaging convention
/// those pairs prove. The name fallback is deliberately secondary: it covers
/// packaged-but-unplaced models only after placed records establish that the
/// two renderer branches consistently preserve the semantic model stem.
fn model_version_families_from_evidence(
    placed_pairs: HashSet<(String, String)>,
    candidates: impl IntoIterator<Item = ModelIdentityCandidate>,
) -> Result<HashMap<String, String>> {
    let has_placement_evidence = !placed_pairs.is_empty();
    let candidates = candidates
        .into_iter()
        .map(|candidate| (candidate.sha256.clone(), candidate))
        .collect::<HashMap<_, _>>();
    let mut z1_for_mbac = HashMap::<String, String>::new();
    for (z1, mbac) in placed_pairs {
        let left = candidates
            .get(&z1)
            .ok_or_else(|| format!("placed Z1 model {z1} is missing from the resource index"))?;
        let right = candidates.get(&mbac).ok_or_else(|| {
            format!("placed MBAC model {mbac} is missing from the resource index")
        })?;
        if left.kind != "custom/z1" || right.kind != "model/mascot-mbac" {
            return Err(format!(
                "cross-format placement pair has unexpected kinds: {} and {}",
                left.kind, right.kind
            )
            .into());
        }
        if let Some(previous) = z1_for_mbac.insert(mbac.clone(), z1.clone()) {
            if previous != z1 {
                return Err(format!(
                    "MBAC model {mbac} maps to both Z1 models {previous} and {z1}"
                )
                .into());
            }
        }
    }

    let mut z1_by_stem = HashMap::<String, Vec<String>>::new();
    let mut mbac_by_stem = HashMap::<String, Vec<String>>::new();
    for candidate in candidates.values() {
        match candidate.kind.as_str() {
            "custom/z1" => z1_by_stem
                .entry(candidate.stem.clone())
                .or_default()
                .push(candidate.sha256.clone()),
            "model/mascot-mbac" => mbac_by_stem
                .entry(candidate.stem.clone())
                .or_default()
                .push(candidate.sha256.clone()),
            _ => {}
        }
    }
    if has_placement_evidence {
        for (stem, z1_models) in z1_by_stem {
            let Some(mbac_models) = mbac_by_stem.get(&stem) else {
                continue;
            };
            let z1_models = z1_models.into_iter().collect::<HashSet<_>>();
            if z1_models.len() != 1 {
                continue;
            }
            let z1 = z1_models.into_iter().next().expect("one Z1 model");
            for mbac in mbac_models {
                if let Some(previous) = z1_for_mbac.insert(mbac.clone(), z1.clone()) {
                    if previous != z1 {
                        return Err(format!(
                            "packaging stem {stem} conflicts with placed model pair {previous}/{mbac}"
                        )
                        .into());
                    }
                }
            }
        }
    }

    let mut families = HashMap::new();
    for (mbac, z1) in z1_for_mbac {
        let family = format!("level-object:{z1}");
        families.insert(z1, family.clone());
        families.insert(mbac, family);
    }
    Ok(families)
}

fn decoded_pixel_sha256(kind: &str, data: &[u8]) -> Result<Option<String>> {
    if kind != "image/png" {
        return Ok(None);
    }
    let image = image::load_from_memory_with_format(data, image::ImageFormat::Png)?.to_rgba8();
    let mut hasher = Sha256::new();
    hasher.update(image.width().to_le_bytes());
    hasher.update(image.height().to_le_bytes());
    hasher.update(image.as_raw());
    Ok(Some(format!("{:x}", hasher.finalize())))
}

#[derive(Debug, Serialize)]
#[serde(tag = "format", rename_all = "snake_case")]
enum FormatAnalysis {
    Level {
        version: u8,
        initial_section_index: Option<usize>,
        initial_viewpoint_index: Option<usize>,
        section_count: usize,
        viewpoint_count: usize,
        transition_path_count: usize,
        scenery_count: usize,
        light_count: usize,
        oriented_prop_count: usize,
        interactive_count: usize,
        enemy_count: usize,
        object_definition_count: usize,
        referenced_object_count: usize,
        unresolved_object_index_count: usize,
        object_usages: Vec<LevelObjectUsageSummary>,
        bounds: MapBoundsSummary,
        sections: Vec<LevelSectionSummary>,
    },
    M3g {
        major_version: u8,
        minor_version: u8,
        authoring_field: String,
        approximate_content_size: u32,
        external_references: Vec<String>,
        sections: Vec<M3gSectionSummary>,
        object_count: usize,
        object_types: Vec<M3gObjectSummary>,
        animation_track_count: usize,
        animation_duration_ms: Option<u32>,
        animated_mesh_count: usize,
        skinned_mesh_count: usize,
    },
    MascotMbac {
        version: u8,
        vertex_format: u8,
        normal_format: u8,
        polygon_format: u8,
        bone_format: u8,
        vertex_count: usize,
        textured_polygon_count: usize,
        colored_polygon_count: usize,
        bone_count: usize,
        texture_count: u16,
        pattern_count: usize,
        material_flags: Vec<u16>,
    },
    DataPack {
        /// Bitmap font atlases stored inside the pack, with their glyph tables.
        fonts: Vec<DataPackFontSummary>,
        /// Localized string slots, stored as glyph indices into the fonts.
        text_entry_count: usize,
        text_glyph_count: usize,
        /// The flat sprite table `ResourceManager.drawSprite` indexes.
        sprite_count: usize,
        /// Composite panels (`drawCompositeSprite`) and their parts.
        composite_count: usize,
        composite_part_count: usize,
        /// `ResourceManager.images` slots the sprite table crops from, with
        /// how many rectangles each one carries.
        image_slots: Vec<DataPackImageSlotSummary>,
    },
    MascotMtra {
        version: u8,
        bone_count: u16,
        action_count: usize,
        frame_counts: Vec<u16>,
        transform_type_counts: [u16; 8],
        dynamic_pattern_count: usize,
    },
    Smaf {
        contents_class: Option<u8>,
        contents_type: Option<u8>,
        code_type: Option<u8>,
        tags: Vec<SmafTagSummary>,
        tracks: Vec<SmafTrackSummary>,
        event_count: usize,
        note_count: usize,
        setup_system_exclusive_count: usize,
        duration_ms: Option<u64>,
        trailer_hex: String,
        approximation_notice: &'static str,
    },
}

#[derive(Debug, Serialize)]
struct MapBoundsSummary {
    minimum: [f32; 3],
    maximum: [f32; 3],
}

#[derive(Debug, Serialize)]
struct LevelSectionSummary {
    index: usize,
    viewpoint_count: usize,
    transition_path_count: usize,
    scenery_count: usize,
    light_count: usize,
    oriented_prop_count: usize,
    interactive_count: usize,
    enemy_count: usize,
    index_count: usize,
    has_link: bool,
}

#[derive(Debug, Serialize)]
struct LevelObjectUsageSummary {
    index: u8,
    instance_count: usize,
}

#[derive(Debug, Serialize)]
struct M3gSectionSummary {
    file_offset: usize,
    compression: &'static str,
    compressed_bytes: usize,
    uncompressed_bytes: u32,
    object_count: usize,
}

#[derive(Debug, Serialize)]
struct M3gObjectSummary {
    type_id: u8,
    name: &'static str,
    count: usize,
}

#[derive(Debug, Serialize)]
struct SmafTagSummary {
    tag: String,
    value: String,
}

#[derive(Debug, Serialize)]
struct SmafTrackSummary {
    number: u8,
    format_type: u8,
    sequence_type: u8,
    duration_time_base_ms: Option<u16>,
    gate_time_base_ms: Option<u16>,
    channel_status: Vec<u8>,
    subchunks: Vec<String>,
    event_count: usize,
    note_count: usize,
    setup_system_exclusive_count: usize,
    duration_ms: Option<u64>,
}

#[derive(Debug)]
struct Arguments {
    database: PathBuf,
    output: PathBuf,
    profile: ExportProfile,
}

fn usage() -> &'static str {
    "usage: stalker-site-export --database <resources.sqlite3> --output <directory> [--profile full|safe]"
}

fn arguments() -> Result<Arguments> {
    let mut database = None;
    let mut output = None;
    let mut profile = ExportProfile::Full;
    let mut args = env::args().skip(1);
    while let Some(argument) = args.next() {
        match argument.as_str() {
            "--database" => database = args.next().map(PathBuf::from),
            "--output" => output = args.next().map(PathBuf::from),
            "--profile" => {
                profile = ExportProfile::parse(&args.next().ok_or(usage())?)?;
            }
            "-h" | "--help" => {
                println!("{}", usage());
                std::process::exit(0);
            }
            _ => return Err(format!("unknown argument {argument:?}\n{}", usage()).into()),
        }
    }
    Ok(Arguments {
        database: database.ok_or(usage())?,
        output: output.ok_or(usage())?,
        profile,
    })
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut data = serde_json::to_vec_pretty(value)?;
    data.push(b'\n');
    fs::write(path, data)?;
    Ok(())
}

fn png_dimensions(data: &[u8]) -> (Option<u32>, Option<u32>) {
    if data.len() >= 24 && &data[..8] == b"\x89PNG\r\n\x1a\n" && &data[12..16] == b"IHDR" {
        let width = u32::from_be_bytes(data[16..20].try_into().expect("four bytes"));
        let height = u32::from_be_bytes(data[20..24].try_into().expect("four bytes"));
        (Some(width), Some(height))
    } else {
        (None, None)
    }
}

/// Pixel dimensions taken from an image resource's own header.
///
/// The resource database records dimensions for PNG only, so the Mascot BMP
/// atlases arrived without any. Their size is load-bearing: the two payloads
/// of every `.mbac` name are the same geometry addressed against a 196x196 or
/// a 256x256 atlas, and the atlas header is the evidence that says which.
fn image_dimensions(kind: &str, data: &[u8]) -> (Option<u32>, Option<u32>) {
    match kind {
        "image/png" => png_dimensions(data),
        "image/bmp" => stalker_formats::mascot::parse_bitmap(data).map_or((None, None), |bitmap| {
            (Some(bitmap.width), Some(bitmap.height.unsigned_abs()))
        }),
        _ => (None, None),
    }
}

fn derivative(
    output: &Path,
    sha256: &str,
    name: &str,
    label: String,
    kind: &str,
    data: &[u8],
) -> Result<DerivedAsset> {
    let relative = format!("derived/{sha256}/{name}");
    let path = output.join(&relative);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, data)?;
    let (width, height) = if kind == "image/png" {
        png_dimensions(data)
    } else {
        (None, None)
    };
    Ok(DerivedAsset {
        id: format!("{sha256}:{name}"),
        label,
        kind: kind.to_owned(),
        url: format!("generated/{relative}"),
        width,
        height,
    })
}

fn run(command: &mut Command, description: &str) -> Result<()> {
    command.stdout(Stdio::null()).stderr(Stdio::null());
    let status = command.status()?;
    if !status.success() {
        return Err(format!("{description} failed with {status}").into());
    }
    Ok(())
}

/// A minimal RIFF/WAVE container for mono 16-bit PCM.
///
/// Written here rather than handed to a converter because the samples are
/// already exactly what should be encoded; anything in between could only
/// change them.
fn wav_bytes(samples: &[i16], sample_rate: u32) -> Vec<u8> {
    let data_length = (samples.len() * 2) as u32;
    let mut bytes = Vec::with_capacity(44 + samples.len() * 2);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data_length).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    bytes.extend_from_slice(&1u16.to_le_bytes()); // PCM
    bytes.extend_from_slice(&1u16.to_le_bytes()); // mono
    bytes.extend_from_slice(&sample_rate.to_le_bytes());
    bytes.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data_length.to_le_bytes());
    for &sample in samples {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}

fn encode_audio(
    input: &Path,
    output: &Path,
    sha256: &str,
    midi: bool,
    label_prefix: Option<&str>,
) -> Result<Vec<DerivedAsset>> {
    let directory = output.join("derived").join(sha256);
    fs::create_dir_all(&directory)?;
    let wav = directory.join("source.wav");
    if midi {
        run(
            Command::new("timidity")
                .arg(input)
                .args(["-Ow", "-o"])
                .arg(&wav),
            "MIDI synthesis",
        )?;
    } else {
        // The port's own AMR-NB decoder, not ffmpeg's. The encyclopedia
        // should preview the samples the game plays, and those two are not
        // the same audio: ffmpeg's decoder is floating-point and drifts from
        // the 3GPP fixed-point reference by up to 1.4% of peak, while this
        // one is bit-exact against it. It also means the exporter no longer
        // needs ffmpeg to understand AMR at all -- only to encode Opus and
        // MP3 from the PCM below.
        let bytes = fs::read(input)?;
        let track = stalker_audio::amr::parse(&bytes)
            .map_err(|error| format!("{}: {error}", input.display()))?;
        let samples = track
            .decode()
            .map_err(|error| format!("{}: {error}", input.display()))?;
        fs::write(&wav, wav_bytes(&samples, stalker_audio::amr::SAMPLE_RATE))?;
    }

    let ogg = directory.join("preview.ogg");
    run(
        Command::new("ffmpeg")
            .args(["-y", "-v", "error", "-i"])
            .arg(&wav)
            .args([
                "-map_metadata",
                "-1",
                "-c:a",
                "libopus",
                "-b:a",
                "64k",
                "-fflags",
                "+bitexact",
            ])
            .arg(&ogg),
        "Opus encoding",
    )?;
    let mp3 = directory.join("preview.mp3");
    run(
        Command::new("ffmpeg")
            .args(["-y", "-v", "error", "-i"])
            .arg(&wav)
            .args([
                "-map_metadata",
                "-1",
                "-c:a",
                "libmp3lame",
                "-b:a",
                "96k",
                "-fflags",
                "+bitexact",
            ])
            .arg(&mp3),
        "MP3 encoding",
    )?;
    fs::remove_file(wav)?;
    let label = |format: &str| {
        label_prefix.map_or_else(
            || format!("{format} preview"),
            |prefix| format!("{prefix} · {format} preview"),
        )
    };
    Ok(vec![
        DerivedAsset {
            id: format!("{sha256}:preview.ogg"),
            label: label("Opus"),
            kind: "audio/ogg".into(),
            url: format!("generated/derived/{sha256}/preview.ogg"),
            width: None,
            height: None,
        },
        DerivedAsset {
            id: format!("{sha256}:preview.mp3"),
            label: label("MP3"),
            kind: "audio/mpeg".into(),
            url: format!("generated/derived/{sha256}/preview.mp3"),
            width: None,
            height: None,
        },
    ])
}

fn derive_assets(
    output: &Path,
    sha256: &str,
    kind: &str,
    data: &[u8],
    blob_path: &Path,
) -> Result<Vec<DerivedAsset>> {
    match kind {
        "image/png" => Ok(Vec::new()),
        "image/bmp" => {
            let image = if let Ok(texture) = stalker_formats::mascot::parse_texture(data) {
                image::DynamicImage::ImageRgba8(
                    image::RgbaImage::from_raw(texture.width, texture.height, texture.rgba)
                        .ok_or("Mascot BMP RGBA storage is inconsistent")?,
                )
            } else {
                image::load_from_memory_with_format(data, image::ImageFormat::Bmp)?
            };
            let mut cursor = std::io::Cursor::new(Vec::new());
            image.write_to(&mut cursor, image::ImageFormat::Png)?;
            Ok(vec![derivative(
                output,
                sha256,
                "preview.png",
                "Lossless PNG preview".into(),
                "image/png",
                cursor.get_ref(),
            )?])
        }
        "custom/g2d" => {
            let pack = stalker_formats::g2d::parse(data)?;
            pack.images
                .iter()
                .enumerate()
                .map(|(index, image)| {
                    let label = match index {
                        0 => "Fort-12 first-person weapon",
                        1 => "AK-47 first-person weapon",
                        2 => "OC-14 Groza first-person weapon",
                        3 => "Enfield L85S first-person weapon",
                        4 => "Aim reticle · idle",
                        5 => "Aim reticle · target",
                        6 => "Aim reticle · zoom",
                        _ => "Packed image",
                    };
                    derivative(
                        output,
                        sha256,
                        &format!("image-{index}.png"),
                        format!("{label} · packed image {index}"),
                        "image/png",
                        &image.to_png(),
                    )
                })
                .collect()
        }
        "custom/data" => {
            let pack = stalker_formats::data_pack::parse(data)?;
            pack.fonts
                .iter()
                .enumerate()
                .map(|(index, font)| {
                    derivative(
                        output,
                        sha256,
                        &format!("font-{index}.png"),
                        format!("Bitmap font {index}"),
                        "image/png",
                        &font.atlas.to_png(),
                    )
                })
                .collect()
        }
        "custom/z1" => {
            let scene = stalker_scene::from_z1_presentation(data)?;
            let mut scene_json = serde_json::to_vec_pretty(&scene)?;
            scene_json.push(b'\n');
            Ok(vec![derivative(
                output,
                sha256,
                "scene-v1.json",
                "Normalized SceneV1".into(),
                "application/vnd.stalker.scene+json",
                &scene_json,
            )?])
        }
        "model/m3g" => {
            let file = stalker_formats::m3g::parse(data)?;
            let object_counts = file.object_counts();
            if !object_counts.contains_key(&stalker_formats::m3g::ObjectType::Mesh)
                && !object_counts.contains_key(&stalker_formats::m3g::ObjectType::Light)
            {
                return Ok(Vec::new());
            }
            let scene = stalker_scene::from_m3g(data)?;
            let label = if scene.animation_duration_ms.is_some() {
                "Normalized animated M3G SceneV1"
            } else {
                "Normalized static M3G SceneV1"
            };
            let mut scene_json = serde_json::to_vec_pretty(&scene)?;
            scene_json.push(b'\n');
            Ok(vec![derivative(
                output,
                sha256,
                "scene-v1.json",
                label.into(),
                "application/vnd.stalker.scene+json",
                &scene_json,
            )?])
        }
        "audio/amr" => encode_audio(blob_path, output, sha256, false, None),
        "audio/midi" => encode_audio(blob_path, output, sha256, true, None),
        "audio/mmf" => {
            let smaf = stalker_formats::smaf::parse(data)?;
            let midi = smaf.to_approximate_smf()?;
            let midi_asset = derivative(
                output,
                sha256,
                "approximation.mid",
                "Approximate Standard MIDI transcription".into(),
                "audio/midi",
                &midi,
            )?;
            let midi_path = output
                .join("derived")
                .join(sha256)
                .join("approximation.mid");
            let mut assets = encode_audio(
                &midi_path,
                output,
                sha256,
                true,
                Some("Approximate SMAF transcription"),
            )?;
            assets.push(midi_asset);
            Ok(assets)
        }
        _ => Ok(Vec::new()),
    }
}

const WEAPON_EXHIBIT_END_MS: i32 = 1_800;
const WEAPON_EXHIBIT_FRAME_STEP_MS: usize = 100;
const WEAPON_EXHIBIT_FRAME_DELAY_MS: u32 = 120;

/// Animated first-person views of the four packed `g2d` weapons. Every frame
/// is drawn by `stalker-present`'s production weapon-layer implementation;
/// this exporter only supplies a short inspection sequence that visits fire
/// and reload states at 100 ms simulation intervals. Museum frames remain on
/// screen for 120 ms, making both actions slightly easier to inspect without
/// changing the recovered in-game timing. Weapon switching is deliberately
/// omitted: it adds no new image or animation to the museum exhibit.
fn weapon_animation_assets(
    output: &Path,
    sha256: &str,
    data: &[u8],
    occurrences: &[OccurrenceRecord],
    resources_by_build: &HashMap<i64, HashMap<String, BuildResource>>,
) -> Result<Vec<DerivedAsset>> {
    // All four first-person weapons occupy the lower half of the faithful
    // 176x208 game surface. Keep the source-aligned horizontal extent and cut
    // only the empty top 96 rows: cropping the bottom would remove the weapon
    // during reload/switch frames, while retaining the full surface makes the
    // actual animation unnecessarily tiny in the museum stage.
    const TOP_CROP: u32 = 96;
    let Some(occurrence) = occurrences.iter().find(|occurrence| {
        resources_by_build
            .get(&occurrence.build_id)
            .is_some_and(|resources| {
                resources.contains_key("d") && resources.contains_key("wm.png")
            })
    }) else {
        return Ok(Vec::new());
    };
    let resources = &resources_by_build[&occurrence.build_id];
    let data_pack = stalker_formats::data_pack::parse(&resources["d"].data)?;
    let weapon_readout_height = stalker_present::sprites::composite_height_from_data(
        &data_pack,
        stalker_present::sprites::composite_id::WEAPON_READOUT,
    );
    let g2d = stalker_formats::g2d::parse(data)?;
    let weapons = g2d
        .images
        .iter()
        .take(4)
        .enumerate()
        .map(|(slot, image)| {
            stalker_present::surface::ChromeImage::decode_png(&image.to_png())
                .map_err(|error| format!("g2d weapon {slot}: {error}").into())
        })
        .collect::<Result<Vec<_>>>()?;
    if weapons.len() != 4 {
        return Err(format!(
            "{sha256} contains {} weapon images, expected 4",
            weapons.len()
        )
        .into());
    }
    let muzzle_flash = stalker_present::surface::ChromeImage::decode_png(&resources["wm.png"].data)
        .map_err(|error| format!("{} wm.png: {error}", occurrence.archive))?;
    let directory = output.join("derived").join(sha256);
    fs::create_dir_all(&directory)?;
    let mut assets = Vec::with_capacity(4);
    for slot in stalker_engine::items::WeaponSlot::ALL {
        let mut encoded = Vec::new();
        {
            let mut encoder = image::codecs::gif::GifEncoder::new(&mut encoded);
            encoder.set_repeat(image::codecs::gif::Repeat::Infinite)?;
            for simulation_time_ms in
                (0..=WEAPON_EXHIBIT_END_MS).step_by(WEAPON_EXHIBIT_FRAME_STEP_MS)
            {
                let mut surface = stalker_present::surface::Surface::new(
                    stalker_present::FAITHFUL_LOGICAL_WIDTH,
                    stalker_present::FAITHFUL_LOGICAL_HEIGHT,
                );
                surface.begin_frame();
                surface.set_color(0x101210);
                surface.fill_rect(
                    0,
                    0,
                    stalker_present::FAITHFUL_LOGICAL_WIDTH as i32,
                    stalker_present::FAITHFUL_LOGICAL_HEIGHT as i32,
                );
                let reload_started_at_ms =
                    (500..=1_500).contains(&simulation_time_ms).then_some(500);
                stalker_present::hud::render_weapon_exhibit(
                    &mut surface,
                    &weapons,
                    &muzzle_flash,
                    weapon_readout_height,
                    stalker_present::hud::WeaponExhibitFrame {
                        current_slot: slot,
                        previous_slot: stalker_engine::items::WeaponSlot::from_raw(
                            (i8::from(slot) + 3) % 4,
                        )
                        .expect("the modulus stays in range"),
                        simulation_time_ms,
                        reload_started_at_ms,
                        switch_started_at_ms: None,
                        muzzle_flash_visible: simulation_time_ms <= 200,
                    },
                );
                let full_frame = image::RgbaImage::from_raw(
                    stalker_present::FAITHFUL_LOGICAL_WIDTH,
                    stalker_present::FAITHFUL_LOGICAL_HEIGHT,
                    surface.rgba().to_vec(),
                )
                .ok_or("weapon exhibit surface has inconsistent RGBA storage")?;
                let cropped = image::imageops::crop_imm(
                    &full_frame,
                    0,
                    TOP_CROP,
                    stalker_present::FAITHFUL_LOGICAL_WIDTH,
                    stalker_present::FAITHFUL_LOGICAL_HEIGHT - TOP_CROP,
                )
                .to_image();
                let frame = image::Frame::from_parts(
                    cropped,
                    0,
                    0,
                    image::Delay::from_numer_denom_ms(WEAPON_EXHIBIT_FRAME_DELAY_MS, 1),
                );
                encoder.encode_frame(frame)?;
            }
        }
        let name = format!("weapon-{}.gif", i8::from(slot));
        fs::write(directory.join(&name), &encoded)?;
        let weapon_name = stalker_present::weapon_slot_name(slot);
        assets.push(DerivedAsset {
            id: format!("{sha256}:{name}"),
            label: format!("{weapon_name} · fire and reload"),
            kind: "image/gif".into(),
            url: format!("generated/derived/{sha256}/{name}"),
            width: Some(stalker_present::FAITHFUL_LOGICAL_WIDTH),
            height: Some(stalker_present::FAITHFUL_LOGICAL_HEIGHT - TOP_CROP),
        });
    }
    Ok(assets)
}

fn format_analysis(
    kind: &str,
    data: &[u8],
    level_map: Option<&stalker_scene::LevelMap>,
) -> Result<Option<FormatAnalysis>> {
    if kind == "custom/level" {
        use stalker_scene::LevelInstanceKind;

        let map = level_map.ok_or("level analysis is missing its same-build object registry")?;
        let mut object_usage = BTreeMap::<u8, usize>::new();
        let mut unresolved_object_index_count = 0;
        for instance in map.sections.iter().flat_map(|section| &section.instances) {
            if let Some(index) = instance.object_index {
                *object_usage.entry(index).or_default() += 1;
            } else {
                unresolved_object_index_count += 1;
            }
        }
        let object_usages = object_usage
            .into_iter()
            .map(|(index, instance_count)| LevelObjectUsageSummary {
                index,
                instance_count,
            })
            .collect::<Vec<_>>();
        let object_definition_count = map
            .object_registry
            .as_ref()
            .map_or(0, |registry| registry.definitions.len());
        let instance_count = |kind| {
            map.sections
                .iter()
                .flat_map(|section| &section.instances)
                .filter(|instance| instance.kind == kind)
                .count()
        };
        let sections = map
            .sections
            .iter()
            .map(|section| LevelSectionSummary {
                index: section.index,
                viewpoint_count: section.viewpoints.len(),
                transition_path_count: section.transition_paths.len(),
                scenery_count: section
                    .instances
                    .iter()
                    .filter(|instance| instance.kind == LevelInstanceKind::Scenery)
                    .count(),
                light_count: section
                    .instances
                    .iter()
                    .filter(|instance| instance.kind == LevelInstanceKind::Light)
                    .count(),
                oriented_prop_count: section
                    .instances
                    .iter()
                    .filter(|instance| instance.kind == LevelInstanceKind::OrientedProp)
                    .count(),
                interactive_count: section
                    .instances
                    .iter()
                    .filter(|instance| instance.kind == LevelInstanceKind::Interactive)
                    .count(),
                enemy_count: section.enemies.len(),
                index_count: section.indices.len(),
                has_link: section.link.is_some(),
            })
            .collect();
        return Ok(Some(FormatAnalysis::Level {
            version: map.version,
            initial_section_index: map.initial_section_index,
            initial_viewpoint_index: map.initial_viewpoint_index,
            section_count: map.sections.len(),
            viewpoint_count: map
                .sections
                .iter()
                .map(|section| section.viewpoints.len())
                .sum(),
            transition_path_count: map
                .sections
                .iter()
                .map(|section| section.transition_paths.len())
                .sum(),
            scenery_count: instance_count(LevelInstanceKind::Scenery),
            light_count: instance_count(LevelInstanceKind::Light),
            oriented_prop_count: instance_count(LevelInstanceKind::OrientedProp),
            interactive_count: instance_count(LevelInstanceKind::Interactive),
            enemy_count: map
                .sections
                .iter()
                .map(|section| section.enemies.len())
                .sum(),
            object_definition_count,
            referenced_object_count: object_usages.len(),
            unresolved_object_index_count,
            object_usages,
            bounds: MapBoundsSummary {
                minimum: map.bounds.minimum,
                maximum: map.bounds.maximum,
            },
            sections,
        }));
    }
    if kind == "audio/mmf" {
        use stalker_formats::smaf::SetupMessage;

        let file = stalker_formats::smaf::parse(data)?;
        let tags = file
            .contents
            .iter()
            .flat_map(|contents| &contents.tags)
            .map(|tag| SmafTagSummary {
                tag: tag.tag.clone(),
                value: tag.value.clone(),
            })
            .collect();
        let tracks = file
            .tracks
            .iter()
            .map(|track| SmafTrackSummary {
                number: track.number,
                format_type: track.format_type,
                sequence_type: track.sequence_type,
                duration_time_base_ms: track.duration_time_base_ms,
                gate_time_base_ms: track.gate_time_base_ms,
                channel_status: track.channel_status.clone(),
                subchunks: track
                    .subchunks
                    .iter()
                    .map(|chunk| String::from_utf8_lossy(&chunk.id).into_owned())
                    .collect(),
                event_count: track.events.len(),
                note_count: track.note_count(),
                setup_system_exclusive_count: track
                    .setup_messages
                    .iter()
                    .filter(|message| matches!(message, SetupMessage::SystemExclusive(_)))
                    .count(),
                duration_ms: track.duration_ms(),
            })
            .collect();
        return Ok(Some(FormatAnalysis::Smaf {
            contents_class: file
                .contents
                .as_ref()
                .map(|contents| contents.contents_class),
            contents_type: file
                .contents
                .as_ref()
                .map(|contents| contents.contents_type),
            code_type: file.contents.as_ref().map(|contents| contents.code_type),
            tags,
            tracks,
            event_count: file.event_count(),
            note_count: file.note_count(),
            setup_system_exclusive_count: file
                .tracks
                .iter()
                .flat_map(|track| &track.setup_messages)
                .filter(|message| matches!(message, SetupMessage::SystemExclusive(_)))
                .count(),
            duration_ms: file.duration_ms(),
            trailer_hex: file
                .trailer
                .iter()
                .map(|byte| format!("{byte:02x}"))
                .collect(),
            approximation_notice: stalker_formats::smaf::APPROXIMATION_NOTICE,
        }));
    }
    if kind == "model/mascot-mbac" {
        let model = stalker_formats::mascot::parse_model(data)?;
        let mut material_flags = model
            .textured_polygons
            .iter()
            .map(|polygon| polygon.material)
            .chain(
                model
                    .colored_polygons
                    .iter()
                    .map(|polygon| polygon.material),
            )
            .collect::<Vec<_>>();
        material_flags.sort_unstable();
        material_flags.dedup();
        return Ok(Some(FormatAnalysis::MascotMbac {
            version: model.version,
            vertex_format: model.vertex_format,
            normal_format: model.normal_format,
            polygon_format: model.polygon_format,
            bone_format: model.bone_format,
            vertex_count: model.vertices.len(),
            textured_polygon_count: model.textured_polygons.len(),
            colored_polygon_count: model.colored_polygons.len(),
            bone_count: model.bones.len(),
            texture_count: model.texture_count,
            pattern_count: model.patterns.len(),
            material_flags,
        }));
    }
    if kind == "custom/data" {
        let pack = stalker_formats::data_pack::parse(data)?;
        let sprites = &pack.sprites;
        let mut crops_by_slot = BTreeMap::<i8, usize>::new();
        for slot in &sprites.image_indices {
            *crops_by_slot.entry(*slot).or_default() += 1;
        }
        return Ok(Some(FormatAnalysis::DataPack {
            fonts: pack
                .fonts
                .iter()
                .map(|font| DataPackFontSummary {
                    glyph_count: font.glyph_x.len(),
                    height: font.height,
                    fallback_width: font.fallback_width,
                    spacing: font.spacing,
                })
                .collect(),
            text_entry_count: pack.text.entry_count(),
            text_glyph_count: pack.text.glyph_indices.len(),
            sprite_count: sprites.image_indices.len(),
            composite_count: sprites.group_offsets.len().saturating_sub(1),
            composite_part_count: sprites.composition_sprite.len(),
            image_slots: crops_by_slot
                .into_iter()
                .map(|(slot, crop_count)| DataPackImageSlotSummary { slot, crop_count })
                .collect(),
        }));
    }
    if kind == "animation/mascot-mtra" {
        let table = stalker_formats::mascot::parse_action_table(data)?;
        return Ok(Some(FormatAnalysis::MascotMtra {
            version: table.version,
            bone_count: table.bone_count,
            action_count: table.actions.len(),
            frame_counts: table
                .actions
                .iter()
                .map(|action| action.frame_count)
                .collect(),
            transform_type_counts: table.transform_type_counts,
            dynamic_pattern_count: table
                .actions
                .iter()
                .map(|action| action.dynamic_patterns.len())
                .sum(),
        }));
    }
    if kind != "model/m3g" {
        return Ok(None);
    }
    let file = stalker_formats::m3g::parse(data)?;
    let graph = stalker_formats::m3g_objects::decode(&file)?;
    let animation_track_count = graph.count(stalker_formats::m3g::ObjectType::AnimationTrack);
    let animation_duration_ms = graph
        .objects
        .iter()
        .filter_map(|object| match object {
            stalker_formats::m3g_objects::DecodedObject::KeyframeSequence(sequence) => {
                Some(sequence.duration)
            }
            _ => None,
        })
        .max();
    let animated_mesh_count = graph
        .objects
        .iter()
        .filter(|object| match object {
            stalker_formats::m3g_objects::DecodedObject::Mesh(mesh) => {
                !mesh.node.transformable.object.animation_tracks.is_empty()
            }
            _ => false,
        })
        .count();
    let skinned_mesh_count = graph.count(stalker_formats::m3g::ObjectType::SkinnedMesh);
    let object_types = file
        .object_counts()
        .into_iter()
        .map(|(object_type, count)| M3gObjectSummary {
            type_id: object_type.id(),
            name: object_type.name(),
            count,
        })
        .collect();
    let sections = file
        .sections
        .iter()
        .map(|section| M3gSectionSummary {
            file_offset: section.file_offset,
            compression: match section.compression {
                stalker_formats::m3g::Compression::Uncompressed => "uncompressed",
                stalker_formats::m3g::Compression::Zlib => "zlib",
            },
            compressed_bytes: section.compressed_payload_length,
            uncompressed_bytes: section.uncompressed_length,
            object_count: section.objects.len(),
        })
        .collect();
    let object_count = file.object_count();
    Ok(Some(FormatAnalysis::M3g {
        major_version: file.header.major_version,
        minor_version: file.header.minor_version,
        authoring_field: file.header.authoring_field,
        approximate_content_size: file.header.approximate_content_size,
        external_references: file.external_references,
        sections,
        object_count,
        object_types,
        animation_track_count,
        animation_duration_ms,
        animated_mesh_count,
        skinned_mesh_count,
    }))
}

fn render_status(kind: &str, profile: ExportProfile, derivatives: &[DerivedAsset]) -> &'static str {
    if profile == ExportProfile::Safe {
        return "metadata_only";
    }
    match kind {
        "image/png" | "image/bmp" | "custom/g2d" | "custom/data" => "rendered",
        "audio/amr" | "audio/midi" | "audio/mmf" if !derivatives.is_empty() => "rendered",
        "custom/level" | "custom/z1" | "model/mascot-mbac" => "rendered",
        "model/m3g" if derivatives.iter().any(|asset| asset.kind == "image/png") => "rendered",
        "model/m3g" => "partial",
        _ => "metadata_only",
    }
}

fn normalized_resource_path(path: &str) -> String {
    path.trim_start_matches('/').to_lowercase()
}

/// Natural order: runs of ASCII digits compare by value, everything else by
/// byte.
///
/// The recovered levels are named `l0` through `l16` with no zero padding, so
/// plain byte order interleaves them into `l0, l1, l10 … l16, l2 … l9`. Digit
/// runs are compared as numbers instead, which is what a visitor reading a
/// list of maps expects. Equal values spelled differently (`l1` against `l01`)
/// fall back to the shorter run so the order stays total, and non-digit bytes
/// keep byte order, which is code-point order for UTF-8.
fn compare_natural(left: &str, right: &str) -> Ordering {
    fn digit_run<'a>(text: &'a [u8], at: &mut usize) -> &'a [u8] {
        let start = *at;
        while text.get(*at).is_some_and(u8::is_ascii_digit) {
            *at += 1;
        }
        &text[start..*at]
    }

    fn value(run: &[u8]) -> &[u8] {
        &run[run
            .iter()
            .position(|digit| *digit != b'0')
            .unwrap_or(run.len())..]
    }

    let (left, right) = (left.as_bytes(), right.as_bytes());
    let (mut left_at, mut right_at) = (0_usize, 0_usize);
    while left_at < left.len() && right_at < right.len() {
        let order = if left[left_at].is_ascii_digit() && right[right_at].is_ascii_digit() {
            let left_run = digit_run(left, &mut left_at);
            let right_run = digit_run(right, &mut right_at);
            value(left_run)
                .len()
                .cmp(&value(right_run).len())
                .then_with(|| value(left_run).cmp(value(right_run)))
                .then_with(|| left_run.len().cmp(&right_run.len()))
        } else {
            let order = left[left_at].cmp(&right[right_at]);
            left_at += 1;
            right_at += 1;
            order
        };
        if order != Ordering::Equal {
            return order;
        }
    }
    (left.len() - left_at).cmp(&(right.len() - right_at))
}

/// The name a payload is shown under, picked from the basenames its
/// occurrences use.
///
/// This is an identity decision, not a presentation one: `resourceVersionKey`
/// groups byte-distinct payloads by it. Twelve payloads are packaged under two
/// unrelated slot names in different builds (`i2.png` in one, `i10.png` in
/// another), so the tie-break here deliberately stays plain byte order --
/// natural order would rename them and regroup their families. Ordering the
/// listing is [`sort_resources`]'s job.
fn resource_display_name(resource: &ResourceRecord) -> String {
    resource
        .occurrences
        .iter()
        .filter_map(|occurrence| occurrence.path.rsplit('/').find(|part| !part.is_empty()))
        .min_by(|left, right| {
            left.to_ascii_lowercase()
                .cmp(&right.to_ascii_lowercase())
                .then_with(|| left.cmp(right))
        })
        .unwrap_or(&resource.sha256[..resource.sha256.len().min(12)])
        .to_owned()
}

fn sort_resources(resources: &mut [ResourceRecord]) {
    resources.sort_by(|left, right| {
        left.kind
            .to_ascii_lowercase()
            .cmp(&right.kind.to_ascii_lowercase())
            .then_with(|| {
                compare_natural(
                    &resource_display_name(left).to_ascii_lowercase(),
                    &resource_display_name(right).to_ascii_lowercase(),
                )
            })
            .then_with(|| {
                compare_natural(&resource_display_name(left), &resource_display_name(right))
            })
            .then_with(|| left.sha256.cmp(&right.sha256))
    });
}

/// The texture each of a model's materials names *for itself*, indexed by
/// material, so a level instance whose registry record carries no texture
/// override can still bind the model's own image.
///
/// A missing arm here is silent and expensive: the composer binds material
/// images positionally, so an empty vector makes every material fall through
/// to the shared opaque-white pixel. `custom/z1` had no arm, which left all
/// 63 recovered `.z1` models -- 1,120 of the 1,450 placed level instances --
/// untextured white in the museum, while the handful of instances that *do*
/// carry a registry override (trees, sprites, characters) rendered correctly
/// and disguised the gap.
fn build_material_texture_names(kind: &str, path: &str, data: &[u8]) -> Result<Vec<String>> {
    match kind {
        "custom/z1" => Ok(stalker_scene::from_z1(data)?
            .materials
            .into_iter()
            .map(|material| material.texture.unwrap_or_default())
            .collect()),
        "model/m3g" => Ok(stalker_scene::from_m3g(data)?
            .materials
            .into_iter()
            .map(|material| material.texture.unwrap_or_default())
            .collect()),
        "model/mascot-mbac" => {
            let name = normalized_resource_path(path);
            let basename = name.rsplit('/').next().unwrap_or(&name);
            if basename.starts_with("pers_") || basename == "flash.mbac" {
                Ok(vec!["t3.bmp".to_owned()])
            } else if basename.starts_with("weap_") {
                Ok(vec!["t2.bmp".to_owned()])
            } else {
                Ok(Vec::new())
            }
        }
        _ => Ok(Vec::new()),
    }
}

fn scene_texture_sets(
    scene: &stalker_scene::Scene,
    occurrences: &[OccurrenceRecord],
    resources_by_build: &HashMap<i64, HashMap<String, BuildResource>>,
    profile: ExportProfile,
) -> Result<Vec<TextureSet>> {
    let mut sets: Vec<TextureSet> = Vec::new();
    for occurrence in occurrences {
        let build_resources = resources_by_build
            .get(&occurrence.build_id)
            .expect("occurrence build index");
        let textures = scene
            .materials
            .iter()
            .enumerate()
            .filter_map(|(material_index, material)| {
                material.texture.as_ref().map(|name| {
                    let resource = build_resources
                        .get(&normalized_resource_path(name))
                        .filter(|resource| resource.kind.starts_with("image/"));
                    TextureReference {
                        material_index,
                        name: name.clone(),
                        sha256: resource.map(|resource| resource.sha256.clone()),
                        url: resource.and_then(|resource| {
                            (profile == ExportProfile::Full).then(|| {
                                if resource.kind == "image/bmp" {
                                    format!("generated/derived/{}/preview.png", resource.sha256)
                                } else {
                                    format!("generated/blobs/{}", resource.sha256)
                                }
                            })
                        }),
                        width: resource.and_then(|resource| resource.width),
                        height: resource.and_then(|resource| resource.height),
                    }
                })
            })
            .collect::<Vec<_>>();
        if let Some(existing) = sets.iter_mut().find(|set| set.textures == textures) {
            existing.archives.push(occurrence.archive.clone());
        } else {
            sets.push(TextureSet {
                id: format!("set-{}", sets.len()),
                archives: vec![occurrence.archive.clone()],
                textures,
            });
        }
    }
    Ok(sets)
}

/// One build's parsed `d` bootstrap pack, which is where every sprite
/// rectangle in that build lives.
#[derive(Debug, Clone)]
struct BuildDataPack {
    sha256: String,
    pack: stalker_formats::data_pack::DataPack,
}

/// One rectangle the build's `d` sprite table crops from an image.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct SpriteCrop {
    /// Index into the flat sprite table; `ResourceManager.drawSprite` takes it.
    sprite: usize,
    x: i16,
    y: i16,
    width: i16,
    height: i16,
    /// The stored MIDP `drawRegion` transform.
    transform: i8,
    /// Composite records that draw this crop as one of their parts, if any.
    composites: Vec<usize>,
}

/// A repetition of one run of crops at a uniform smaller scale. Sheets that
/// carry the same subjects at several sizes are how these builds scale a
/// sprite with distance, and the sprite table states it outright: the runs are
/// contiguous and every crop in a run shrinks by the same factor.
#[derive(Debug, Clone, PartialEq, Serialize)]
struct SpriteScaleTier {
    /// Mean size ratio to the first run; the first run is always `1.0`.
    scale: f32,
    first_sprite: usize,
    crop_count: usize,
}

/// What one build's `d` pack says about one image.
///
/// `ResourceManager.loadImage` builds each path as `"/i" + slot + ".png"`, so
/// the digits in the archive name are the slot the sprite table's image index
/// refers to. Everything here is read from that table rather than assigned by
/// hand.
#[derive(Debug, Serialize)]
struct SpriteAtlasSet {
    id: String,
    archives: Vec<String>,
    /// The `ResourceManager.images` slot this archive name resolves to.
    image_slot: u8,
    /// The `d` payload that carries the table.
    pack_sha256: String,
    /// `"panel-atlas"`, `"sprite-sheet"`, `"single-sprite"`, or
    /// `"unreferenced"`.
    role: &'static str,
    crops: Vec<SpriteCrop>,
    /// Crops the code draws directly rather than through a composite panel.
    direct_crop_count: usize,
    scale_tiers: Vec<SpriteScaleTier>,
}

/// The image slot an archive name resolves to, or `None` when the name is not
/// one `ResourceManager.loadImage` can build.
fn image_slot(path: &str) -> Option<u8> {
    normalized_resource_path(path)
        .strip_prefix('i')?
        .strip_suffix(".png")?
        .parse()
        .ok()
}

/// Splits a run of crops into uniformly scaled repetitions, when the table is
/// laid out that way.
///
/// Requires at least two runs of at least two crops each, every run the same
/// length, and every crop in a run scaled from the matching crop of the first
/// run by one shared factor. The factor is the median of the per-dimension
/// ratios rather than their mean, because the shipped sheets round each small
/// crop independently and one subject in a run can land a few pixels off the
/// shared factor; a quarter of the ratios may sit outside the tight band, none
/// may sit far outside it. A run whose factor is not clearly below one is a
/// repeat rather than a smaller tier, which keeps repeated same-size UI glyphs
/// out.
fn sprite_scale_tiers(crops: &[SpriteCrop]) -> Vec<SpriteScaleTier> {
    let total = crops.len();
    for length in (2..=total / 2).rev() {
        if !total.is_multiple_of(length) {
            continue;
        }
        let runs = total / length;
        let mut tiers = vec![SpriteScaleTier {
            scale: 1.0,
            first_sprite: crops[0].sprite,
            crop_count: length,
        }];
        for run in 1..runs {
            let mut ratios = (0..length)
                .flat_map(|slot| {
                    let base = &crops[slot];
                    let scaled = &crops[run * length + slot];
                    [
                        f32::from(scaled.width) / f32::from(base.width.max(1)),
                        f32::from(scaled.height) / f32::from(base.height.max(1)),
                    ]
                })
                .collect::<Vec<_>>();
            ratios.sort_by(|left, right| left.total_cmp(right));
            let scale = ratios[ratios.len() / 2];
            let close = ratios
                .iter()
                .filter(|ratio| (**ratio - scale).abs() <= 0.08)
                .count();
            let uniform = close * 4 >= ratios.len() * 3
                && ratios.iter().all(|ratio| (ratio - scale).abs() <= 0.25);
            if !uniform || !(0.2..=0.95).contains(&scale) {
                break;
            }
            tiers.push(SpriteScaleTier {
                scale,
                first_sprite: crops[run * length].sprite,
                crop_count: length,
            });
        }
        // Tiers must be complete and strictly shrink, or the runs are unrelated.
        if tiers.len() == runs && tiers.windows(2).all(|pair| pair[1].scale < pair[0].scale) {
            return tiers;
        }
    }
    Vec::new()
}

fn sprite_atlas_sets(
    kind: &str,
    occurrences: &[OccurrenceRecord],
    packs_by_build: &HashMap<i64, BuildDataPack>,
) -> Vec<SpriteAtlasSet> {
    if kind != "image/png" {
        return Vec::new();
    }
    let mut sets: Vec<SpriteAtlasSet> = Vec::new();
    for occurrence in occurrences {
        let (Some(slot), Some(build_pack)) = (
            image_slot(&occurrence.path),
            packs_by_build.get(&occurrence.build_id),
        ) else {
            continue;
        };
        let sprites = &build_pack.pack.sprites;
        let mut composites_by_sprite: HashMap<usize, Vec<usize>> = HashMap::new();
        let offsets = &sprites.group_offsets;
        for composite in 0..offsets.len().saturating_sub(1) {
            let (start, end) = (offsets[composite].max(0), offsets[composite + 1].max(0));
            for part in start..end {
                // A negative reference nests another composite rather than
                // naming a sprite.
                if let Some(&reference) = sprites.composition_sprite.get(part.max(0) as usize) {
                    if reference >= 0 {
                        composites_by_sprite
                            .entry(reference as usize)
                            .or_default()
                            .push(composite);
                    }
                }
            }
        }
        let crops = sprites
            .image_indices
            .iter()
            .enumerate()
            .filter(|(_, &image)| image >= 0 && image as u8 == slot)
            .map(|(sprite, _)| SpriteCrop {
                sprite,
                x: sprites.source_x.get(sprite).copied().unwrap_or_default(),
                y: sprites.source_y.get(sprite).copied().unwrap_or_default(),
                width: sprites.width.get(sprite).copied().unwrap_or_default(),
                height: sprites.height.get(sprite).copied().unwrap_or_default(),
                transform: sprites.transforms.get(sprite).copied().unwrap_or_default(),
                composites: composites_by_sprite
                    .get(&sprite)
                    .cloned()
                    .unwrap_or_default(),
            })
            .collect::<Vec<_>>();
        let direct_crop_count = crops
            .iter()
            .filter(|crop| crop.composites.is_empty())
            .count();
        let role = match (crops.len(), direct_crop_count) {
            (0, _) => "unreferenced",
            (1, _) => "single-sprite",
            (_, 0) => "panel-atlas",
            _ => "sprite-sheet",
        };
        let scale_tiers = sprite_scale_tiers(&crops);
        if let Some(existing) = sets.iter_mut().find(|set| {
            set.image_slot == slot
                && set.pack_sha256 == build_pack.sha256
                && set.crops == crops
                && set.scale_tiers == scale_tiers
        }) {
            existing.archives.push(occurrence.archive.clone());
        } else {
            sets.push(SpriteAtlasSet {
                id: format!("sprites-{}", sets.len()),
                archives: vec![occurrence.archive.clone()],
                image_slot: slot,
                pack_sha256: build_pack.sha256.clone(),
                role,
                crops,
                direct_crop_count,
                scale_tiers,
            });
        }
    }
    sets
}

/// One distinct enemy rendering a build can compose from the shared character
/// model: a faction body texture crossed with one of the three weapon meshes,
/// carried by a real `EnemyVariant` id.
///
/// The four-faction tier can compose twelve; variant 0 (the tier-0 bandit) is
/// left out because it attaches the same weapon mesh as variant 1 and wears
/// the same skin, so it would be a duplicate of an entry already present.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct CharacterArchetypeOption {
    /// `EnemyVariant` id (0-12) the museum passes to the viewer.
    archetype: i8,
    faction: String,
    /// The `p*.png` `applyEnemyBodyTexture` binds over the twelve body meshes.
    texture_name: String,
    /// The one `pers.m3g` mesh `attachEnemyWeaponModel` adds (22-24).
    weapon_user_id: u32,
    /// The `WeaponSlot` the same call records for this variant, and its name.
    weapon_slot: i8,
    weapon_name: String,
    /// Per-scene-material texture list, in material order, with the faction
    /// skin substituted over every body material. Shaped exactly like a
    /// `TextureSet`, so the page loads it through the same path.
    textures: Vec<TextureReference>,
}

/// One selectable pose clock of the shared character clip, and the window of
/// that clip it covers. `EnemyStance` recovers no name beyond the index, so
/// the window is the only honest label.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
struct CharacterStance {
    stance: i8,
    window_start_ms: i32,
    window_end_ms: i32,
    /// `"movement"` for the five recovered stances, whose 200 ms window the
    /// movement cycle interpolates, or `"death"` for `animateEnemyDeath`'s
    /// fall, which runs once and then holds the corpse frame.
    kind: &'static str,
}

/// The enemy skins one group of builds packages for the shared character
/// model, and the renderings they can therefore compose.
///
/// `java/reconstruction/content/enemy-skins.toml` records the content policy:
/// eight M3G builds package all four faction skins and twelve package
/// `pstalker.png` alone and draw every enemy with it. The tier here is read
/// from what each payload actually contains, so the museum's build lens picks
/// the selector rather than the selector assuming a tier.
#[derive(Debug, Serialize)]
struct CharacterSkinSet {
    id: String,
    archives: Vec<String>,
    /// `"four-faction"` or `"single"`.
    tier: &'static str,
    /// The body meshes the faction skin is bound over
    /// (`CharacterNodeId.BODY_PART_FIRST`..`BODY_PART_LAST`).
    body_user_ids: Vec<u32>,
    /// The authored clip length in the file, kept beside the cycle so the two
    /// are never confused.
    clip_duration_ms: f32,
    /// `ENEMY_MOVEMENT_CYCLE_MILLIS`: what one stance window is stretched over.
    movement_cycle_ms: i32,
    stances: Vec<CharacterStance>,
    archetypes: Vec<CharacterArchetypeOption>,
}

/// The five recovered movement stances, then the death fall.
///
/// The fall is published with the widest span it can occupy: `animateEnemyDeath`
/// starts at 1500 for stances 0 and 4 and at 1700 for 1 through 3, so the exact
/// start depends on the stance the enemy falls from, while every arm ends on
/// the corpse frame.
fn character_stances() -> Vec<CharacterStance> {
    let movement = (0..5).map(|stance| {
        let (window_start_ms, window_end_ms) = stalker_present::stance_animation_window(stance);
        CharacterStance {
            stance,
            window_start_ms,
            window_end_ms,
            kind: "movement",
        }
    });
    let death_start = (0..5)
        .map(|stance| stalker_present::stance_death_window(stance).0)
        .min()
        .expect("five recovered stances");
    movement
        .chain(std::iter::once(CharacterStance {
            stance: stalker_present::DEATH_STANCE_SELECTOR,
            window_start_ms: death_start,
            window_end_ms: stalker_present::ENEMY_CORPSE_POSE_MS as i32,
            kind: "death",
        }))
        .collect()
}

/// The four faction skins in recovered variant order.
const FACTION_SKINS: [(&str, &str, i8); 4] = [
    ("bandit", "pbandit.png", 1),
    ("killer", "pkiller.png", 4),
    ("stalker", "pstalker.png", 7),
    ("soldier", "psoldier.png", 10),
];

/// One addressable node of an M3G container, with what the recovered level
/// registries do with it.
///
/// `World.loadLocation` treats an M3G file as a palette rather than a scene:
/// both the `M3G_LIGHT` and the `M3G_MESH` arm do `Loader.load(file)`,
/// `World.find(userID)`, `duplicate()`, place the one copy, then null the
/// loaded world and call `System.gc()`. Nothing else in the file survives the
/// load, so a per-node account is the only presentation that matches what the
/// game ever drew.
#[derive(Debug, Serialize)]
struct M3gNodeSummary {
    /// `Object3D.getUserID`: the identity `World.find` addresses.
    user_id: u32,
    /// `"mesh"` or `"light"`.
    kind: &'static str,
    /// Recovered role, where the named Java source names one.
    role: Option<&'static str>,
    /// Whether the recovered runtime ever draws this node. The character
    /// rig's target anchors and muzzle-flash light are duplicated with
    /// rendering disabled, so they are addressable but never visible.
    drawn: bool,
    vertex_count: usize,
    triangle_count: usize,
    /// Axis-aligned extent swept by the node's own animation, in scene units;
    /// the bind pose for a static node. Absent for lights.
    size: Option<[f32; 3]>,
    texture: Option<String>,
    light: Option<M3gLightSummary>,
    usage: M3gNodeUsage,
}

/// The JSR-184 light a `Lights.m3g`-style node carries, as shipped.
#[derive(Debug, Serialize)]
struct M3gLightSummary {
    /// JSR-184 constants: 128 ambient, 129 directional, 130 omni, 131 spot.
    mode: u8,
    mode_name: &'static str,
    color: [f32; 3],
    intensity: f32,
    /// Constant, linear, and quadratic terms, in that order.
    attenuation: [f32; 3],
    spot_angle_degrees: f32,
    spot_exponent: f32,
    /// Animated `AnimationTrack` properties bound to this light.
    animated_properties: Vec<&'static str>,
}

/// What the recovered level registries and level records do with one node.
///
/// Counts are over unique level payloads, not over builds: the twenty M3G
/// builds share one `/objects` registry and one set of level blobs, so summing
/// per build would multiply the same placement twenty times.
#[derive(Debug, Default, Serialize)]
struct M3gNodeUsage {
    /// `/objects` definitions whose `flags` byte selects this node.
    registry_indices: Vec<usize>,
    /// `ObjectRegistryType` code of those definitions: 2 `M3G_LIGHT`, 3
    /// `M3G_MESH`. Absent when no definition names the node at all.
    object_type: Option<i8>,
    /// Placed level records that select this node.
    instance_count: usize,
    /// Distinct `(level, section)` pairs holding at least one placement.
    section_count: usize,
    level_count: usize,
    levels: Vec<M3gNodeLevelUsage>,
    /// Builds whose registry declares the node. A declaration is not a
    /// placement: every M3G level carries the whole registry, so this counts
    /// builds, never rooms.
    archives: Vec<String>,
    /// Other registry entries the level records put in the same rooms as this
    /// node, most-shared first. Co-placement is an observation about rooms,
    /// not a proven per-object binding, and the museum says so.
    companions: Vec<M3gNodeCompanion>,
}

#[derive(Debug, Serialize)]
struct M3gNodeCompanion {
    registry_index: usize,
    /// Registry model name, or the texture for a `SCALED_SPRITE` entry, which
    /// carries no model of its own.
    name: String,
    object_type: i8,
    sections_shared: usize,
    sections_total: usize,
}

#[derive(Debug, Serialize)]
struct M3gNodeLevelUsage {
    level: String,
    sections: Vec<usize>,
    instance_count: usize,
}

/// `(model file name, node user ID)` to its recovered placements.
type M3gNodeUsageIndex = HashMap<(String, u32), M3gNodeUsage>;

/// The recovered in-game presentation of one texture placed as an M3G
/// camera-facing `Sprite3D`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct SpriteExhibitRecord {
    sprite: stalker_scene::ScaledSprite,
    render_mode: i8,
}

/// Normalized texture path to its recovered camera-facing sprite semantics.
type SpriteExhibitIndex = HashMap<String, SpriteExhibitRecord>;

fn register_sprite_exhibit(
    index: &mut SpriteExhibitIndex,
    texture: &str,
    recovered: SpriteExhibitRecord,
) -> Result<()> {
    let key = normalized_resource_path(texture);
    match index.get(&key) {
        // One image, one recovered presentation. Two different ones would
        // mean the exhibit has to pick, and there is no recovered rule for
        // picking.
        Some(existing) if *existing != recovered => Err(format!(
            "{key} has two different recovered sprite presentations: \
             {existing:?} and {recovered:?}"
        )
        .into()),
        Some(_) => Ok(()),
        None => {
            index.insert(key, recovered);
            Ok(())
        }
    }
}

/// Collects the M3G Sprite3D definitions and verifies them against every
/// recovered level placement, so a standalone image exhibit can show the
/// presentation the runtime gives it even when no surviving room places it.
///
/// The rate and the column count are the recovered ones: a placed type-1 M3G
/// scenery record carries a [`stalker_scene::ScaledSprite`], and
/// `World.updateAnimatedScenery` cycles its crop from exactly those numbers.
/// Nothing is derived here that a level frame does not already use.
///
/// `phase_offset_ms` is deliberately excluded from the identity: it is the
/// per-instance stagger (`spriteIndex * 300`), not a property of the image, and
/// the exhibit shows one sprite rather than a room full of them.
fn sprite_exhibit_index(
    connection: &Connection,
    registries_by_build: &HashMap<i64, BuildObjectRegistry>,
) -> Result<SpriteExhibitIndex> {
    let mut index = SpriteExhibitIndex::new();

    // ah.g constructs every type-1 M3G scenery definition as a scaled
    // Sprite3D. Keep the reviewed effect entries available as exhibits even
    // when a particular registry entry is unused by all surviving rooms.
    let mut m3g_builds = connection.prepare("SELECT id FROM builds WHERE lineage='m3g'")?;
    let m3g_build_ids = m3g_builds
        .query_map([], |row| row.get::<_, i64>(0))?
        .collect::<std::result::Result<HashSet<_>, _>>()?;
    for (build_id, registry) in registries_by_build {
        if !m3g_build_ids.contains(build_id) {
            continue;
        }
        let table = stalker_formats::objects::parse(&registry.data)?;
        for definition in table.objects {
            let texture = normalized_resource_path(&definition.texture);
            if stalker_scene::LevelObjectType::from_raw(definition.object_type)
                != stalker_scene::LevelObjectType::ScaledSprite
                || !matches!(
                    texture.as_str(),
                    "sfire1.png" | "sglare1.png" | "sredglare1.png"
                )
            {
                continue;
            }
            let sprite = if texture == "sfire1.png" {
                stalker_scene::ScaledSprite {
                    sheet_columns: 8,
                    frame_count: 5,
                    frame_duration_ms: 200.0,
                    phase_offset_ms: 0.0,
                    camera_aligned: true,
                }
            } else {
                stalker_scene::ScaledSprite::static_image()
            };
            register_sprite_exhibit(
                &mut index,
                &texture,
                SpriteExhibitRecord {
                    sprite,
                    render_mode: definition.render_mode,
                },
            )?;
        }
    }

    // `sredglare1.png` is the red sibling of the recovered static
    // `sglare1.png` Sprite3D effect. No surviving registry places it, but the
    // museum still needs a comparable standalone presentation. Reuse only the
    // evidenced glare presentation (static crop and additive render mode),
    // never level placement or usage claims.
    if !index.contains_key("sredglare1.png") {
        if let Some(glare) = index.get("sglare1.png").copied() {
            index.insert("sredglare1.png".into(), glare);
        }
    }

    let mut statement = connection.prepare(
        "SELECT o.build_id, b.archive, b.lineage, r.sha256, r.data \
         FROM occurrences o JOIN resources r ON r.id=o.resource_id \
         JOIN builds b ON b.id=o.build_id \
         WHERE r.kind='custom/level' ORDER BY b.archive, o.path",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, Vec<u8>>(4)?,
            ))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let mut replayed = HashSet::new();
    for (build_id, archive, lineage, level_sha256, data) in rows {
        let Ok(runtime_profile) = level_runtime_profile(&lineage) else {
            continue;
        };
        let registry = registries_by_build
            .get(&build_id)
            .ok_or_else(|| format!("{archive} has no same-build objects registry"))?;
        if !replayed.insert((registry.sha256.clone(), level_sha256)) {
            continue;
        }
        let map = stalker_scene::from_level_with_objects(&data, &registry.data)?;
        for section in map.placement_graph(runtime_profile)?.sections {
            for instance in section.instances {
                let Some(sprite) = instance.sprite else {
                    continue;
                };
                if instance.texture.is_empty() {
                    continue;
                }
                let recovered = SpriteExhibitRecord {
                    sprite: stalker_scene::ScaledSprite {
                        phase_offset_ms: 0.0,
                        ..sprite
                    },
                    render_mode: instance.render_mode,
                };
                register_sprite_exhibit(&mut index, &instance.texture, recovered)?;
            }
        }
    }
    Ok(index)
}

/// Retained in the catalog schema for compatibility with earlier full exports.
/// Museum PNGs are now always static, so current records leave this absent.
#[derive(Debug, Serialize, PartialEq)]
struct SpriteAnimation {
    /// Source-image crop rectangles as `[x, y, width, height]`, in the order
    /// the runtime's `setCrop` visits them.
    frames: Vec<[u32; 4]>,
    frame_duration_ms: f32,
    loop_duration_ms: f32,
}

/// One recovered room: the registry that bound it, the M3G palette nodes it
/// selects, and every registry entry it places. Naming the registry keeps the
/// two surviving catalogs apart, because the same index means different
/// content in each.
type M3gRoomContents = (String, HashSet<(String, u32)>, HashSet<u8>);

/// Replays every recovered level through its own build's `/objects` registry
/// and attributes each placed record to the M3G node the registry's `flags`
/// byte selects, which is the value `World.find` receives.
fn m3g_node_usage_index(
    connection: &Connection,
    registries_by_build: &HashMap<i64, BuildObjectRegistry>,
) -> Result<M3gNodeUsageIndex> {
    let mut statement = connection.prepare(
        "SELECT o.build_id, b.archive, b.lineage, o.path, r.sha256, r.data \
         FROM occurrences o JOIN resources r ON r.id=o.resource_id \
         JOIN builds b ON b.id=o.build_id \
         WHERE r.kind='custom/level' ORDER BY b.archive, o.path",
    )?;
    let rows = statement
        .query_map([], |row| {
            Ok((
                row.get::<_, i64>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
                row.get::<_, String>(3)?,
                row.get::<_, String>(4)?,
                row.get::<_, Vec<u8>>(5)?,
            ))
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let mut index = M3gNodeUsageIndex::new();
    let mut counted = HashSet::new();
    let mut declared = HashSet::new();
    // Which registry entries each recovered room places, so a node's usage can
    // name what the level designer put beside it.
    let mut room_contents: Vec<M3gRoomContents> = Vec::new();
    let mut registry_names = BTreeMap::<(String, u8), (String, i8)>::new();
    for (build_id, archive, lineage, path, level_sha256, data) in rows {
        let Ok(runtime_profile) = level_runtime_profile(&lineage) else {
            continue;
        };
        let registry = registries_by_build
            .get(&build_id)
            .ok_or_else(|| format!("{archive} has no same-build objects registry"))?;

        // Declarations are per build; the same registry in twenty builds is
        // twenty archives that ship the node, and one set of placements.
        if declared.insert((registry.sha256.clone(), archive.clone())) {
            for (definition_index, definition) in stalker_formats::objects::parse(&registry.data)?
                .objects
                .iter()
                .enumerate()
            {
                let Some(user_id) = m3g_node_user_id(definition.object_type, definition.flags)
                else {
                    continue;
                };
                let entry = index
                    .entry((definition.model.to_lowercase(), user_id))
                    .or_default();
                if !entry.registry_indices.contains(&definition_index) {
                    entry.registry_indices.push(definition_index);
                }
                entry.object_type = Some(definition.object_type);
                entry.archives.push(archive.clone());
            }
        }

        // Placements are per level payload. One registry and one level blob
        // produce the same rooms in every build that ships them.
        if !counted.insert((registry.sha256.clone(), level_sha256)) {
            continue;
        }
        let map = stalker_scene::from_level_with_objects(&data, &registry.data)?;
        let level = normalized_resource_path(&path);
        for section in map.placement_graph(runtime_profile)?.sections {
            let mut room = (registry.sha256.clone(), HashSet::new(), HashSet::new());
            for instance in &section.instances {
                room.2.insert(instance.object_index);
                registry_names
                    .entry((registry.sha256.clone(), instance.object_index))
                    .or_insert_with(|| {
                        (
                            match m3g_node_user_id(instance.object_type, instance.flags) {
                                // Several registry entries name one M3G
                                // palette, so the node they select is what
                                // distinguishes them to a reader.
                                Some(user_id) => format!("{} node {user_id}", instance.model),
                                // A `SCALED_SPRITE` entry carries no model,
                                // only the texture the runtime crops from.
                                None if instance.model.is_empty() || instance.model == "none" => {
                                    instance.texture.clone()
                                }
                                None => instance.model.clone(),
                            },
                            instance.object_type,
                        )
                    });
                let Some(user_id) = m3g_node_user_id(instance.object_type, instance.flags) else {
                    continue;
                };
                room.1.insert((instance.model.to_lowercase(), user_id));
                let entry = index
                    .entry((instance.model.to_lowercase(), user_id))
                    .or_default();
                entry.instance_count += 1;
                match entry.levels.iter_mut().find(|usage| usage.level == level) {
                    Some(usage) => {
                        usage.instance_count += 1;
                        if !usage.sections.contains(&section.index) {
                            usage.sections.push(section.index);
                            entry.section_count += 1;
                        }
                    }
                    None => {
                        entry.levels.push(M3gNodeLevelUsage {
                            level: level.clone(),
                            sections: vec![section.index],
                            instance_count: 1,
                        });
                        entry.level_count += 1;
                        entry.section_count += 1;
                    }
                }
            }
            room_contents.push(room);
        }
    }
    // A companion is a registry entry that shares rooms with the node. Only
    // majority sharers are kept: below half it says nothing about the pairing.
    for (key, usage) in &mut index {
        let rooms = room_contents
            .iter()
            .filter(|(_, nodes, _)| nodes.contains(key))
            .collect::<Vec<_>>();
        if rooms.is_empty() {
            continue;
        }
        let mut companions = BTreeMap::<(String, u8), usize>::new();
        for (registry_sha256, _, entries) in &rooms {
            for object_index in entries.iter() {
                *companions
                    .entry((registry_sha256.clone(), *object_index))
                    .or_default() += 1;
            }
        }
        let mut ranked = companions
            .into_iter()
            .filter_map(|(entry, shared)| {
                let (name, object_type) = registry_names.get(&entry)?;
                // The node's own registry entries are not companions.
                let same_file = name.to_lowercase().starts_with(&key.0);
                (!same_file && shared * 2 >= rooms.len()).then(|| M3gNodeCompanion {
                    registry_index: usize::from(entry.1),
                    name: name.clone(),
                    object_type: *object_type,
                    sections_shared: shared,
                    sections_total: rooms.len(),
                })
            })
            .collect::<Vec<_>>();
        ranked.sort_by(|left, right| {
            right
                .sections_shared
                .cmp(&left.sections_shared)
                .then(left.registry_index.cmp(&right.registry_index))
        });
        ranked.truncate(4);
        usage.companions = ranked;
    }
    for usage in index.values_mut() {
        usage.archives.sort_unstable();
        usage.archives.dedup();
        usage.registry_indices.sort_unstable();
        usage
            .levels
            .sort_by(|left, right| compare_natural(&left.level, &right.level));
    }
    Ok(index)
}

/// The node user ID a registry definition selects, for the two loader arms
/// that address an M3G container by user ID. `World.createRuntimeObject`
/// passes `objectFlags[objectId]` straight to `World.find` for both.
fn m3g_node_user_id(object_type: i8, flags: i8) -> Option<u32> {
    match stalker_scene::LevelObjectType::from_raw(object_type) {
        stalker_scene::LevelObjectType::M3gLight | stalker_scene::LevelObjectType::M3gMesh => {
            u32::try_from(flags).ok()
        }
        _ => None,
    }
}

/// Recovered role of one `pers.m3g` node, as `CharacterNodeId` names it. The
/// rig is one character, not four: the four factions come from swapping a
/// `p*.png` over the same twelve body meshes.
const CHARACTER_BODY_FIRST_USER_ID: u32 = 1;
const CHARACTER_BODY_LAST_USER_ID: u32 = 12;
const CHARACTER_WEAPON_FIRST_USER_ID: u32 = 22;
const CHARACTER_WEAPON_LAST_USER_ID: u32 = 24;
const CHARACTER_PLAYER_ATTACHMENT_USER_ID: u32 = 25;
const CHARACTER_TARGET_ANCHOR_FIRST_USER_ID: u32 = 30;
const CHARACTER_TARGET_ANCHOR_LAST_USER_ID: u32 = 33;

fn character_node_role(user_id: u32) -> Option<&'static str> {
    match user_id {
        CHARACTER_BODY_FIRST_USER_ID..=CHARACTER_BODY_LAST_USER_ID => Some("body part"),
        CHARACTER_WEAPON_FIRST_USER_ID..=CHARACTER_WEAPON_LAST_USER_ID => Some("enemy weapon"),
        CHARACTER_PLAYER_ATTACHMENT_USER_ID => Some("third-person player attachment"),
        30 => Some("target anchor · read for stances 0 and 4"),
        31 => Some("target anchor · read for stances 1, 2 and 3"),
        32 | 33 => Some("target anchor · duplicated, never read"),
        stalker_engine::MUZZLE_FLASH_LIGHT_USER_ID => Some("muzzle-flash light"),
        _ => None,
    }
}

/// Whether the recovered runtime ever draws a `pers.m3g` node.
/// `CharacterModelFactory` duplicates the target anchors and the muzzle-flash
/// light with rendering disabled and reads them only for their world
/// transforms.
fn character_node_drawn(user_id: u32) -> bool {
    !(CHARACTER_TARGET_ANCHOR_FIRST_USER_ID..=CHARACTER_TARGET_ANCHOR_LAST_USER_ID)
        .contains(&user_id)
        && user_id != stalker_engine::MUZZLE_FLASH_LIGHT_USER_ID
}

fn m3g_light_mode_name(mode: u8) -> &'static str {
    match mode {
        128 => "ambient",
        129 => "directional",
        130 => "omni",
        131 => "spot",
        _ => "unknown",
    }
}

/// The addressable nodes of one M3G container, annotated with their recovered
/// usage. Character-rig roles are attached only when the scene is structurally
/// the shared rig, never by archive name.
fn m3g_model_nodes(
    scene: &stalker_scene::Scene,
    file_name: &str,
    usage_index: &M3gNodeUsageIndex,
) -> Vec<M3gNodeSummary> {
    let character = is_character_model(scene);
    let usage_of = |user_id: u32| {
        usage_index
            .get(&(file_name.to_owned(), user_id))
            .map_or_else(M3gNodeUsage::default, |usage| M3gNodeUsage {
                registry_indices: usage.registry_indices.clone(),
                object_type: usage.object_type,
                companions: usage
                    .companions
                    .iter()
                    .map(|companion| M3gNodeCompanion {
                        registry_index: companion.registry_index,
                        name: companion.name.clone(),
                        object_type: companion.object_type,
                        sections_shared: companion.sections_shared,
                        sections_total: companion.sections_total,
                    })
                    .collect(),
                instance_count: usage.instance_count,
                section_count: usage.section_count,
                level_count: usage.level_count,
                levels: usage
                    .levels
                    .iter()
                    .map(|level| M3gNodeLevelUsage {
                        level: level.level.clone(),
                        sections: level.sections.clone(),
                        instance_count: level.instance_count,
                    })
                    .collect(),
                archives: usage.archives.clone(),
            })
    };
    let mut nodes = Vec::new();
    for primitive in &scene.primitives {
        let Some(user_id) = primitive.source_user_id else {
            continue;
        };
        let extent = stalker_scene::primitive_bounds(
            std::slice::from_ref(primitive),
            scene.skeleton.as_ref(),
        )
        .ok()
        .map(|bounds| {
            [
                bounds.maximum[0] - bounds.minimum[0],
                bounds.maximum[1] - bounds.minimum[1],
                bounds.maximum[2] - bounds.minimum[2],
            ]
        });
        nodes.push(M3gNodeSummary {
            user_id,
            kind: "mesh",
            role: character.then(|| character_node_role(user_id)).flatten(),
            drawn: !character || character_node_drawn(user_id),
            vertex_count: primitive.vertices.len(),
            triangle_count: primitive.indices.len() / 3,
            size: extent,
            texture: scene
                .materials
                .get(primitive.material_index)
                .and_then(|material| material.texture.clone()),
            light: None,
            usage: usage_of(user_id),
        });
    }
    for light in &scene.lights {
        let mut animated_properties = Vec::new();
        if light.color_animation.is_some() {
            animated_properties.push("colour");
        }
        if light.intensity_animation.is_some() {
            animated_properties.push("intensity");
        }
        if light.transform.orientation_animation.is_some() {
            animated_properties.push("orientation");
        }
        if light.transform.translation_animation.is_some() {
            animated_properties.push("translation");
        }
        nodes.push(M3gNodeSummary {
            user_id: light.user_id,
            kind: "light",
            role: character
                .then(|| character_node_role(light.user_id))
                .flatten(),
            drawn: false,
            vertex_count: 0,
            triangle_count: 0,
            size: None,
            texture: None,
            light: Some(M3gLightSummary {
                mode: light.mode,
                mode_name: m3g_light_mode_name(light.mode),
                color: light.color,
                intensity: light.intensity,
                attenuation: light.attenuation,
                spot_angle_degrees: light.spot_angle_degrees,
                spot_exponent: light.spot_exponent,
                animated_properties,
            }),
            usage: usage_of(light.user_id),
        });
    }
    nodes.sort_by_key(|node| (node.kind == "light", node.user_id));
    nodes
}

/// Whether a converted scene is the shared character model: it carries the
/// twelve recovered body meshes and all three enemy weapon meshes as node user
/// IDs. Recognised by structure rather than by archive name.
fn is_character_model(scene: &stalker_scene::Scene) -> bool {
    let user_ids = scene
        .primitives
        .iter()
        .filter_map(|primitive| primitive.source_user_id)
        .collect::<std::collections::HashSet<_>>();
    stalker_present::CHARACTER_BODY_USER_IDS
        .iter()
        .chain([22u32, 23, 24].iter())
        .all(|user_id| user_ids.contains(user_id))
}

fn character_skin_sets(
    scene: &stalker_scene::Scene,
    occurrences: &[OccurrenceRecord],
    resources_by_build: &HashMap<i64, HashMap<String, BuildResource>>,
    profile: ExportProfile,
) -> Vec<CharacterSkinSet> {
    if !is_character_model(scene) {
        return Vec::new();
    }
    let body_materials = scene
        .primitives
        .iter()
        .filter(|primitive| {
            primitive
                .source_user_id
                .is_some_and(|user_id| stalker_present::CHARACTER_BODY_USER_IDS.contains(&user_id))
        })
        .map(|primitive| primitive.material_index)
        .collect::<std::collections::HashSet<_>>();
    let mut sets: Vec<CharacterSkinSet> = Vec::new();
    for occurrence in occurrences {
        let build_resources = resources_by_build
            .get(&occurrence.build_id)
            .expect("occurrence build index");
        // One classifier for the whole project: the same `EnemySkinTier` the
        // level object sets and the native level bundle bind their enemies
        // through, so the exhibit's selector and a level's actual textures
        // cannot disagree about which tier a build is.
        let skin_tier = build_skin_tier(build_resources);
        let factions = FACTION_SKINS
            .iter()
            .filter(|(_, texture, _)| skin_tier.packages(texture))
            .collect::<Vec<_>>();
        if factions.is_empty() {
            continue;
        }
        let tier = skin_tier.label();
        let body_materials = &body_materials;
        let archetypes = factions
            .iter()
            .flat_map(|(faction, texture_name, first_armed_variant)| {
                (0..3).map(move |tier_offset| {
                    let archetype = first_armed_variant + tier_offset;
                    let weapon_user_id = stalker_present::enemy_weapon_user_id(archetype)
                        .expect("recovered enemy variant");
                    let weapon_slot = stalker_present::enemy_weapon_slot(archetype)
                        .expect("recovered enemy variant");
                    let weapon_name = stalker_engine::items::WeaponSlot::from_raw(weapon_slot)
                        .map(stalker_present::weapon_slot_name)
                        .expect("recovered weapon slot")
                        .to_owned();
                    let textures = scene
                        .materials
                        .iter()
                        .enumerate()
                        .filter_map(|(material_index, material)| {
                            let name = if body_materials.contains(&material_index) {
                                (*texture_name).to_owned()
                            } else {
                                material.texture.clone()?
                            };
                            let resource = build_resources
                                .get(&normalized_resource_path(&name))
                                .filter(|resource| resource.kind.starts_with("image/"));
                            Some(TextureReference {
                                material_index,
                                sha256: resource.map(|resource| resource.sha256.clone()),
                                url: resource.and_then(|resource| {
                                    (profile == ExportProfile::Full)
                                        .then(|| format!("generated/blobs/{}", resource.sha256))
                                }),
                                width: resource.and_then(|resource| resource.width),
                                height: resource.and_then(|resource| resource.height),
                                name,
                            })
                        })
                        .collect();
                    CharacterArchetypeOption {
                        archetype,
                        faction: (*faction).to_owned(),
                        texture_name: (*texture_name).to_owned(),
                        weapon_user_id,
                        weapon_slot,
                        weapon_name,
                        textures,
                    }
                })
            })
            .collect::<Vec<_>>();
        if let Some(existing) = sets
            .iter_mut()
            .find(|set| set.tier == tier && set.archetypes == archetypes)
        {
            existing.archives.push(occurrence.archive.clone());
        } else {
            sets.push(CharacterSkinSet {
                id: format!("skins-{}", sets.len()),
                archives: vec![occurrence.archive.clone()],
                tier,
                body_user_ids: stalker_present::CHARACTER_BODY_USER_IDS.to_vec(),
                clip_duration_ms: scene.animation_duration_ms.unwrap_or_default(),
                movement_cycle_ms: stalker_engine::ENEMY_MOVEMENT_CYCLE_MILLIS,
                stances: character_stances(),
                archetypes,
            });
        }
    }
    sets
}

/// One build's MTRA action tables, keyed by archive name.
#[derive(Debug, Clone)]
struct BuildActionTable {
    sha256: String,
    bone_count: u16,
    frame_counts: Vec<u16>,
}

/// Resolves the MTRA table the recovered runtime binds to a Mascot model, in
/// the builds that ship the model. `stalker_render::mascot_special_binding`
/// owns which track drives which model.
fn mascot_animation_track(
    path: &str,
    model_bone_count: usize,
    occurrences: &[OccurrenceRecord],
    tracks_by_build: &HashMap<i64, HashMap<String, BuildActionTable>>,
    profile: ExportProfile,
) -> Result<Option<AnimationTrackReference>> {
    let Some((_, Some(track))) = stalker_render::mascot_special_binding(path) else {
        return Ok(None);
    };
    let found = occurrences.iter().find_map(|occurrence| {
        tracks_by_build
            .get(&occurrence.build_id)
            .and_then(|tables| tables.get(track))
    });
    let table = found
        .ok_or_else(|| format!("no build shipping {path} contains its action table {track}"))?;
    Ok(Some(AnimationTrackReference {
        name: track.to_owned(),
        sha256: table.sha256.clone(),
        blob_url: (profile == ExportProfile::Full)
            .then(|| format!("generated/blobs/{}", table.sha256)),
        bone_count: table.bone_count,
        frame_counts: table.frame_counts.clone(),
        drives_bones: model_bone_count > 0,
    }))
}

fn level_asset_url(resource: &BuildResource, profile: ExportProfile) -> Option<String> {
    (profile == ExportProfile::Full).then(|| match resource.kind.as_str() {
        "image/bmp" => format!("generated/derived/{}/preview.png", resource.sha256),
        "model/m3g" | "model/mascot-mbac" => {
            format!("generated/derived/{}/scene-v1.json", resource.sha256)
        }
        _ => format!("generated/blobs/{}", resource.sha256),
    })
}

fn level_resource_reference(
    name: &str,
    build_resources: &HashMap<String, BuildResource>,
    profile: ExportProfile,
) -> LevelResourceReference {
    let resource = (name != "none" && !name.is_empty())
        .then(|| build_resources.get(&normalized_resource_path(name)))
        .flatten();
    LevelResourceReference {
        name: name.to_owned(),
        sha256: resource.map(|resource| resource.sha256.clone()),
        kind: resource.map(|resource| resource.kind.clone()),
        asset_url: resource.and_then(|resource| level_asset_url(resource, profile)),
    }
}

fn material_texture_references(
    model_name: &str,
    build_resources: &HashMap<String, BuildResource>,
    profile: ExportProfile,
) -> Vec<TextureReference> {
    let Some(model) = build_resources.get(&normalized_resource_path(model_name)) else {
        return Vec::new();
    };
    model
        .material_texture_names
        .iter()
        .enumerate()
        .map(|(material_index, name)| {
            let resource = build_resources
                .get(&normalized_resource_path(name))
                .filter(|resource| resource.kind.starts_with("image/"));
            TextureReference {
                material_index,
                name: name.clone(),
                sha256: resource.map(|resource| resource.sha256.clone()),
                url: resource.and_then(|resource| level_asset_url(resource, profile)),
                width: resource.and_then(|resource| resource.width),
                height: resource.and_then(|resource| resource.height),
            }
        })
        .collect()
}

struct CharacterComponentDefinition<'a> {
    role: CharacterComponentRole,
    model_name: &'a str,
    texture_override_name: Option<&'a str>,
    source_user_ids: Vec<u32>,
    texture_override_user_ids: Vec<u32>,
    animation_time_ms: f32,
    initially_visible: bool,
}

fn character_component(
    definition: CharacterComponentDefinition<'_>,
    build_resources: &HashMap<String, BuildResource>,
    profile: ExportProfile,
) -> BuildBoundCharacterComponent {
    BuildBoundCharacterComponent {
        role: definition.role,
        model: level_resource_reference(definition.model_name, build_resources, profile),
        texture_override: definition
            .texture_override_name
            .map(|name| level_resource_reference(name, build_resources, profile)),
        material_textures: material_texture_references(
            definition.model_name,
            build_resources,
            profile,
        ),
        source_user_ids: definition.source_user_ids,
        texture_override_user_ids: definition.texture_override_user_ids,
        animation_time_ms: definition.animation_time_ms,
        initially_visible: definition.initially_visible,
    }
}

/// `applyEnemyBodyTexture` and `attachEnemyWeaponModel` have one owner in
/// `stalker-present`, shared with the museum viewer and the native host; these
/// only add the exporter's error type.
///
/// The skin is resolved through the *build's* tier, because twelve of the
/// twenty M3G builds package `pstalker.png` alone and draw every enemy with it.
fn m3g_character_skin(tier: stalker_present::EnemySkinTier, archetype: i8) -> Result<&'static str> {
    tier.body_texture_name(archetype)
        .ok_or_else(|| format!("unsupported M3G enemy archetype {archetype}").into())
}

/// One build's enemy-skin tier, read from the images the payload actually
/// contains. The single classifier lives in `stalker-present`; this only
/// adapts the exporter's resource index to its predicate.
fn build_skin_tier(
    build_resources: &HashMap<String, BuildResource>,
) -> stalker_present::EnemySkinTier {
    stalker_present::EnemySkinTier::of_build(|texture| {
        build_resources
            .get(&normalized_resource_path(texture))
            .is_some_and(|resource| resource.kind.starts_with("image/"))
    })
}

fn m3g_character_accessory_user_id(archetype: i8) -> Result<u32> {
    stalker_present::enemy_weapon_user_id(archetype)
        .ok_or_else(|| format!("unsupported M3G enemy archetype {archetype}").into())
}

fn mascot_character_model(archetype: i8) -> Result<&'static str> {
    stalker_present::enemy_mascot_models(archetype)
        .map(|models| models.0)
        .ok_or_else(|| format!("unsupported Mascot enemy archetype {archetype}").into())
}

fn mascot_weapon_model(archetype: i8) -> Result<Option<&'static str>> {
    stalker_present::enemy_mascot_models(archetype)
        .map(|models| Some(models.1))
        .ok_or_else(|| format!("unsupported Mascot enemy archetype {archetype}").into())
}

fn enemy_archetype_resources(
    runtime_profile: stalker_scene::LevelRuntimeProfile,
    archetype: i8,
    build_resources: &HashMap<String, BuildResource>,
    profile: ExportProfile,
) -> Result<BuildBoundEnemyArchetype> {
    let components = match runtime_profile {
        stalker_scene::LevelRuntimeProfile::M3g => {
            let body_user_ids = stalker_present::CHARACTER_BODY_USER_IDS.to_vec();
            let tier = build_skin_tier(build_resources);
            vec![
                character_component(
                    CharacterComponentDefinition {
                        role: CharacterComponentRole::Body,
                        model_name: "pers.m3g",
                        texture_override_name: Some(m3g_character_skin(tier, archetype)?),
                        source_user_ids: body_user_ids.clone(),
                        texture_override_user_ids: body_user_ids,
                        animation_time_ms: 0.0,
                        initially_visible: true,
                    },
                    build_resources,
                    profile,
                ),
                character_component(
                    CharacterComponentDefinition {
                        role: CharacterComponentRole::WeaponOrAccessory,
                        model_name: "pers.m3g",
                        texture_override_name: None,
                        source_user_ids: vec![m3g_character_accessory_user_id(archetype)?],
                        texture_override_user_ids: Vec::new(),
                        animation_time_ms: 0.0,
                        initially_visible: true,
                    },
                    build_resources,
                    profile,
                ),
            ]
        }
        stalker_scene::LevelRuntimeProfile::Mascot => {
            let mut components = vec![character_component(
                CharacterComponentDefinition {
                    role: CharacterComponentRole::Body,
                    model_name: mascot_character_model(archetype)?,
                    texture_override_name: None,
                    source_user_ids: Vec::new(),
                    texture_override_user_ids: Vec::new(),
                    animation_time_ms: 0.0,
                    initially_visible: true,
                },
                build_resources,
                profile,
            )];
            if let Some(model) = mascot_weapon_model(archetype)? {
                components.push(character_component(
                    CharacterComponentDefinition {
                        role: CharacterComponentRole::WeaponOrAccessory,
                        model_name: model,
                        texture_override_name: None,
                        source_user_ids: Vec::new(),
                        texture_override_user_ids: Vec::new(),
                        animation_time_ms: 0.0,
                        initially_visible: true,
                    },
                    build_resources,
                    profile,
                ));
            }
            components.push(character_component(
                CharacterComponentDefinition {
                    role: CharacterComponentRole::MuzzleFlash,
                    model_name: "flash.mbac",
                    texture_override_name: None,
                    source_user_ids: Vec::new(),
                    texture_override_user_ids: Vec::new(),
                    animation_time_ms: 0.0,
                    initially_visible: false,
                },
                build_resources,
                profile,
            ));
            components
        }
    };
    Ok(BuildBoundEnemyArchetype {
        archetype,
        components,
    })
}

struct SpecialCharacterDefinition<'a> {
    object_index: usize,
    model_name: &'a str,
    texture_name: &'a str,
    accessory_user_id: i8,
    animation_code: i8,
}

fn special_character_accessory_user_id(raw_user_id: i8) -> Result<Option<u32>> {
    match raw_user_id {
        // Unlike enemy variant 0, a special-character registry accessory of
        // zero really is absent in the M3G composition and must remain absent
        // in Mascot too.
        0 => Ok(None),
        22..=24 => Ok(Some(raw_user_id as u32)),
        _ => Err(format!("unsupported special-character accessory {raw_user_id}").into()),
    }
}

/// The exact `ao.a(slot, objectIndex)` switch in the recovered Mascot build.
///
/// This deliberately does not translate the M3G registry's accessory user ID:
/// the two runtimes differ. In particular object 52 (the armed M3G stalker in
/// L6) loads only `pers_stalker.mbac` on Sony Ericsson; inferring node 22 put a
/// spurious AK through that character's hands in the museum.
fn mascot_special_character_weapon(object_index: usize) -> Result<Option<&'static str>> {
    match object_index {
        49..=52 | 54 | 57..=60 => Ok(None),
        53 | 55 => Ok(Some("weap_groza.mbac")),
        56 => Ok(Some("weap_l85.mbac")),
        _ => Err(format!("unsupported Mascot special-character object {object_index}").into()),
    }
}

fn special_character_components(
    runtime_profile: stalker_scene::LevelRuntimeProfile,
    definition: SpecialCharacterDefinition<'_>,
    build_resources: &HashMap<String, BuildResource>,
    profile: ExportProfile,
) -> Result<Vec<BuildBoundCharacterComponent>> {
    match runtime_profile {
        stalker_scene::LevelRuntimeProfile::M3g => {
            if !(0..=127).contains(&definition.animation_code) {
                return Err(format!(
                    "negative M3G character animation code {}",
                    definition.animation_code
                )
                .into());
            }
            let animation_time_ms = f32::from(definition.animation_code) * 100.0;
            let body_user_ids = stalker_present::CHARACTER_BODY_USER_IDS.to_vec();
            // The skin an interactive character *wears* is its build's, not
            // the shared object registry's. The registry is byte-identical
            // across the lineage and names faction skins a single-skin build
            // does not package, and such a build compiled the registry lookup
            // out of `applyInteractiveCharacterTexture` altogether. Binding
            // the registry name there resolved to nothing and drew the
            // character untextured.
            let mut components = vec![character_component(
                CharacterComponentDefinition {
                    role: CharacterComponentRole::Body,
                    model_name: definition.model_name,
                    texture_override_name: Some(
                        build_skin_tier(build_resources)
                            .character_texture_name(definition.texture_name),
                    ),
                    source_user_ids: body_user_ids.clone(),
                    texture_override_user_ids: body_user_ids,
                    animation_time_ms,
                    initially_visible: true,
                },
                build_resources,
                profile,
            )];
            if let Some(accessory) =
                special_character_accessory_user_id(definition.accessory_user_id)?
            {
                components.push(character_component(
                    CharacterComponentDefinition {
                        role: CharacterComponentRole::WeaponOrAccessory,
                        model_name: definition.model_name,
                        texture_override_name: None,
                        source_user_ids: vec![accessory],
                        texture_override_user_ids: Vec::new(),
                        animation_time_ms,
                        initially_visible: true,
                    },
                    build_resources,
                    profile,
                ));
            }
            Ok(components)
        }
        stalker_scene::LevelRuntimeProfile::Mascot => {
            if !(0..=127).contains(&definition.animation_code) {
                return Err(format!(
                    "negative Mascot character animation code {}",
                    definition.animation_code
                )
                .into());
            }
            // ao.a(slot, object) multiplies this byte by ten abstract MTRA
            // frames. SceneV1's explicit archival preview rate is 30 fps.
            let animation_time_ms = f32::from(definition.animation_code) * 10.0 / 30.0 * 1_000.0;
            let mut components = vec![character_component(
                CharacterComponentDefinition {
                    role: CharacterComponentRole::Body,
                    model_name: definition.model_name,
                    texture_override_name: None,
                    source_user_ids: Vec::new(),
                    texture_override_user_ids: Vec::new(),
                    animation_time_ms,
                    initially_visible: true,
                },
                build_resources,
                profile,
            )];
            if let Some(model) = mascot_special_character_weapon(definition.object_index)? {
                components.push(character_component(
                    CharacterComponentDefinition {
                        role: CharacterComponentRole::WeaponOrAccessory,
                        model_name: model,
                        texture_override_name: None,
                        source_user_ids: Vec::new(),
                        texture_override_user_ids: Vec::new(),
                        animation_time_ms,
                        initially_visible: true,
                    },
                    build_resources,
                    profile,
                ));
            }
            Ok(components)
        }
    }
}

fn level_runtime_profile(lineage: &str) -> Result<stalker_scene::LevelRuntimeProfile> {
    match lineage {
        "m3g" => Ok(stalker_scene::LevelRuntimeProfile::M3g),
        "custom-se" => Ok(stalker_scene::LevelRuntimeProfile::Mascot),
        other => Err(format!("lineage {other} has no reviewed 3D level placement profile").into()),
    }
}

fn level_object_sets(
    occurrences: &[OccurrenceRecord],
    resources_by_build: &HashMap<i64, HashMap<String, BuildResource>>,
    registries_by_build: &HashMap<i64, BuildObjectRegistry>,
    profile: ExportProfile,
    level_data: &[u8],
) -> Result<(Vec<LevelObjectSet>, Vec<u8>)> {
    let mut sets: Vec<LevelObjectSet> = Vec::new();
    let mut canonical_registry: Option<&BuildObjectRegistry> = None;
    // The registry rows and enemy archetypes this level actually places.
    // The build selector answers "how does THIS map render per build", so
    // builds whose resolutions differ only in rows the level never places
    // (another map's texture tier riding in the shared registry) belong in
    // one set; the full registry still travels in the set for provenance.
    let mut placed: Option<(
        std::collections::BTreeSet<u8>,
        std::collections::BTreeSet<usize>,
    )> = None;
    for occurrence in occurrences {
        let runtime_profile = level_runtime_profile(&occurrence.lineage)?;
        let registry = registries_by_build
            .get(&occurrence.build_id)
            .ok_or_else(|| format!("{} has no same-build objects registry", occurrence.archive))?;
        if let Some(canonical) = canonical_registry {
            if canonical.sha256 != registry.sha256 {
                return Err(format!(
                    "one level blob maps to multiple objects registries: {} and {}",
                    canonical.sha256, registry.sha256
                )
                .into());
            }
        } else {
            canonical_registry = Some(registry);
        }
        if placed.is_none() {
            let map = stalker_scene::from_level_with_objects(level_data, &registry.data)?;
            let objects_placed = map
                .sections
                .iter()
                .flat_map(|section| section.instances.iter().filter_map(|i| i.object_index))
                .collect();
            let archetypes_placed = map
                .sections
                .iter()
                .flat_map(|section| section.enemies.iter().map(|enemy| enemy.archetype as usize))
                .collect();
            placed = Some((objects_placed, archetypes_placed));
        }
        let table = stalker_formats::objects::parse(&registry.data)?;
        let build_resources = resources_by_build
            .get(&occurrence.build_id)
            .expect("occurrence build index");
        let objects = table
            .objects
            .into_iter()
            .enumerate()
            .map(|(index, definition)| {
                let model_name = if runtime_profile == stalker_scene::LevelRuntimeProfile::M3g
                    && stalker_scene::LevelObjectType::from_raw(definition.object_type)
                        == stalker_scene::LevelObjectType::Character
                    && definition.model == "*"
                {
                    "pers.m3g"
                } else {
                    definition.model.as_str()
                };
                let character_components =
                    if stalker_scene::LevelObjectType::from_raw(definition.object_type)
                        == stalker_scene::LevelObjectType::Character
                    {
                        special_character_components(
                            runtime_profile,
                            SpecialCharacterDefinition {
                                object_index: index,
                                model_name,
                                texture_name: &definition.texture,
                                accessory_user_id: definition.render_mode,
                                animation_code: definition.flags,
                            },
                            build_resources,
                            profile,
                        )?
                    } else {
                        Vec::new()
                    };
                Ok(LevelObjectReference {
                    index,
                    object_type: definition.object_type,
                    subtype: definition.subtype,
                    model: level_resource_reference(model_name, build_resources, profile),
                    texture: level_resource_reference(
                        &definition.texture,
                        build_resources,
                        profile,
                    ),
                    material_textures: material_texture_references(
                        model_name,
                        build_resources,
                        profile,
                    ),
                    render_mode: definition.render_mode,
                    flags: definition.flags,
                    scale: definition.scale_fixed_100 as f32 / 100.0,
                    character_components,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        let enemy_archetypes = (0..=12)
            .map(|archetype| {
                enemy_archetype_resources(runtime_profile, archetype, build_resources, profile)
            })
            .collect::<Result<Vec<_>>>()?;
        // The set is keyed by what this level actually renders: profile,
        // the placed rows' resolutions, and the placed enemy archetypes'
        // resources. Comparing the whole registry split builds that differ
        // only in rows this map never places (another map's texture tier
        // riding in the shared registry).
        let (objects_placed, archetypes_placed) = placed
            .as_ref()
            .expect("placed sets computed with the registry");
        if let Some(existing) = sets.iter_mut().find(|set| {
            set.runtime_profile == runtime_profile
                && objects_placed
                    .iter()
                    .all(|&index| set.objects.get(index as usize) == objects.get(index as usize))
                && archetypes_placed.iter().all(|&archetype| {
                    set.enemy_archetypes.get(archetype) == enemy_archetypes.get(archetype)
                })
        }) {
            existing.archives.push(occurrence.archive.clone());
        } else {
            sets.push(LevelObjectSet {
                id: format!("set-{}", sets.len()),
                runtime_profile,
                registry_name: registry.path.clone(),
                registry_sha256: registry.sha256.clone(),
                registry_url: (profile == ExportProfile::Full)
                    .then(|| format!("generated/blobs/{}", registry.sha256)),
                archives: vec![occurrence.archive.clone()],
                objects,
                enemy_archetypes,
                placement_url: None,
            });
        }
    }
    let registry = canonical_registry.ok_or("level has no build occurrence")?;
    Ok((sets, registry.data.clone()))
}

fn level_placement_assets(
    output: &Path,
    level_sha256: &str,
    map: &stalker_scene::LevelMap,
    sets: &mut [LevelObjectSet],
) -> Result<Vec<DerivedAsset>> {
    // Full exports update derivatives in place so the dev server does not see
    // transient 404s. Remove only superseded placement schema files for this
    // level before emitting the current version; otherwise old schemas silently
    // accumulate beside one another.
    let derivative_directory = output.join("derived").join(level_sha256);
    if derivative_directory.exists() {
        for entry in fs::read_dir(&derivative_directory)? {
            let entry = entry?;
            let filename = entry.file_name();
            let filename = filename.to_string_lossy();
            if entry.file_type()?.is_file()
                && filename.starts_with("placement-set-")
                && filename.ends_with(".json")
            {
                fs::remove_file(entry.path())?;
            }
        }
    }
    let mut assets = Vec::with_capacity(sets.len());
    for set in sets {
        let manifest = level_placement_manifest(level_sha256, map, set)?;
        let mut json = serde_json::to_vec_pretty(&manifest)?;
        json.push(b'\n');
        let filename = format!("placement-{}-v5.json", set.id);
        let asset = derivative(
            output,
            level_sha256,
            &filename,
            format!(
                "Build-bound {:?} 3D placement graph · {}",
                set.runtime_profile, set.id
            ),
            "application/vnd.stalker.level-placement+json",
            &json,
        )?;
        set.placement_url = Some(asset.url.clone());
        assets.push(asset);
    }
    Ok(assets)
}

/// The build-bound placement graph for one object set.
///
/// Split out of [`level_placement_assets`] so the whole-level preview can
/// assemble the *same* manifest the museum viewer consumes rather than a
/// parallel description of the level.
fn level_placement_manifest(
    level_sha256: &str,
    map: &stalker_scene::LevelMap,
    set: &LevelObjectSet,
) -> Result<BuildBoundLevelPlacementManifest> {
    let graph = map.placement_graph(set.runtime_profile)?;
    let sections = graph
        .sections
        .into_iter()
        .map(|section| {
            let source_section = map.sections.get(section.index).ok_or_else(|| {
                format!(
                    "{} placement section {} is absent from its source map",
                    level_sha256, section.index
                )
            })?;
            let instances = section
                .instances
                .into_iter()
                .map(|instance| {
                    let object = set
                        .objects
                        .get(usize::from(instance.object_index))
                        .ok_or_else(|| {
                            format!(
                                "{} placement object {} is absent from {}",
                                level_sha256, instance.object_index, set.id
                            )
                        })?;
                    if object.model.name != instance.model
                        || object.texture.name != instance.texture
                    {
                        return Err(format!(
                            "{} placement object {} disagrees with build-bound registry {}",
                            level_sha256, instance.object_index, set.id
                        )
                        .into());
                    }
                    Ok(BuildBoundLevelInstance {
                        kind: instance.kind,
                        kind_index: instance.kind_index,
                        interactive_index: (instance.kind
                            == stalker_scene::LevelInstanceKind::Interactive
                            && instance.object_type_kind()
                                == stalker_scene::LevelObjectType::Character)
                            .then_some(instance.kind_index),
                        object_index: instance.object_index,
                        object_type: instance.object_type,
                        subtype: instance.subtype,
                        model: object.model.clone(),
                        texture: object.texture.clone(),
                        material_textures: object.material_textures.clone(),
                        source_user_ids: if set.runtime_profile
                            == stalker_scene::LevelRuntimeProfile::M3g
                            && instance.object_type_kind()
                                == stalker_scene::LevelObjectType::M3gMesh
                        {
                            vec![u32::try_from(instance.flags).map_err(|_| {
                                format!(
                                    "{} M3G mesh object {} has negative user ID {}",
                                    level_sha256, instance.object_index, instance.flags
                                )
                            })?]
                        } else {
                            Vec::new()
                        },
                        texture_override_user_ids: Vec::new(),
                        render_mode: instance.render_mode,
                        flags: instance.flags,
                        registry_scale: instance.registry_scale,
                        sprite: instance.sprite,
                        animation_time_ms: 0.0,
                        character_components: object.character_components.clone(),
                        transform: instance.transform,
                        unresolved_reason: instance.unresolved_reason,
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            let enemies = source_section
                .enemies
                .iter()
                .enumerate()
                .map(|(index, enemy)| {
                    let resources = set
                        .enemy_archetypes
                        .iter()
                        .find(|resources| resources.archetype == enemy.archetype)
                        .ok_or_else(|| {
                            format!(
                                "{} section {} enemy {} has unsupported archetype {}",
                                level_sha256, section.index, index, enemy.archetype
                            )
                        })?;
                    Ok(BuildBoundLevelEnemy {
                        index,
                        archetype: enemy.archetype,
                        viewpoint_index: enemy.viewpoint_index,
                        direction_flags: enemy.direction_flags,
                        transform: enemy.placement_transform(set.runtime_profile),
                        components: resources.components.clone(),
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            Ok(BuildBoundLevelPlacementSection {
                index: section.index,
                ambient_light_color: source_section.ambient_light_color,
                ambient_light_intensity: source_section.ambient_light_intensity,
                background_color: source_section.background_color,
                viewpoints: source_section
                    .viewpoints
                    .iter()
                    .enumerate()
                    .map(|(viewpoint_index, viewpoint)| {
                        let camera = source_section
                            .viewpoint_camera_pose(set.runtime_profile, viewpoint_index)
                            .expect("enumerated viewpoint must have a camera pose");
                        BuildBoundLevelViewpoint {
                            index: viewpoint_index,
                            position: viewpoint.position,
                            camera,
                            destination_section_index: viewpoint.destination_section_index,
                            destination_viewpoint_index: viewpoint.destination_viewpoint_index,
                            yaw_limits_degrees: viewpoint.yaw_limits_degrees,
                            transition_kind: viewpoint.transition_kind,
                            transition_index: viewpoint.transition_index,
                        }
                    })
                    .collect(),
                navigation: source_section
                    .viewpoints
                    .iter()
                    .enumerate()
                    .filter_map(|(viewpoint_index, viewpoint)| {
                        viewpoint.destination_section_index.map(|destination| {
                            BuildBoundLevelNavigation {
                                kind: BuildBoundLevelNavigationKind::Viewpoint,
                                source_viewpoint_index: Some(viewpoint_index),
                                destination_section_index: destination,
                                destination_viewpoint_index: viewpoint.destination_viewpoint_index,
                                transition_kind: viewpoint.transition_kind,
                                transition_index: viewpoint.transition_index,
                            }
                        })
                    })
                    .chain(source_section.link.and_then(|link| {
                        link.section_index
                            .map(|destination| BuildBoundLevelNavigation {
                                kind: BuildBoundLevelNavigationKind::SectionLink,
                                source_viewpoint_index: None,
                                destination_section_index: destination,
                                destination_viewpoint_index: None,
                                transition_kind: link.raw_kind,
                                transition_index: None,
                            })
                    }))
                    .collect(),
                instances,
                enemies,
            })
        })
        .collect::<Result<Vec<_>>>()?;
    Ok(BuildBoundLevelPlacementManifest {
        format: "stalker-build-bound-level-placement-v5",
        version: 5,
        level_sha256: level_sha256.to_owned(),
        object_set_id: set.id.clone(),
        runtime_profile: set.runtime_profile,
        registry_sha256: set.registry_sha256.clone(),
        archives: set.archives.clone(),
        initial_section_index: map.initial_section_index,
        initial_viewpoint_index: map.initial_viewpoint_index,
        sections,
    })
}

impl BuildBoundLevelPlacementManifest {
    /// Produces the renderer contract without using serde as an implicit
    /// structural conversion. Catalog-only provenance is deliberately left
    /// behind here; every runtime field is copied explicitly so adding a new
    /// field to either side becomes a compile-time review point.
    fn runtime_manifest(&self) -> stalker_scene::compose::LevelPlacementManifest {
        use stalker_scene::compose::{
            LevelCharacterComponent, LevelPlacementEnemy, LevelPlacementInstance,
            LevelPlacementManifest, LevelPlacementResource, LevelPlacementSection,
            LevelPlacementViewpoint,
        };

        fn resource(value: &LevelResourceReference) -> LevelPlacementResource {
            LevelPlacementResource {
                name: value.name.clone(),
                sha256: value.sha256.clone(),
                asset_key: None,
            }
        }

        fn component(value: &BuildBoundCharacterComponent) -> LevelCharacterComponent {
            LevelCharacterComponent {
                role: Some(value.role.clone().into()),
                model: resource(&value.model),
                texture_override: value.texture_override.as_ref().map(resource),
                source_user_ids: value.source_user_ids.clone(),
                texture_override_user_ids: value.texture_override_user_ids.clone(),
                animation_time_ms: value.animation_time_ms,
                player_weapon_slot: None,
                // Archival site exhibits carry no live campaign, so no
                // equipped suit selects a walk body here.
                player_armor_items: Vec::new(),
                initially_visible: value.initially_visible,
            }
        }

        LevelPlacementManifest {
            runtime_profile: self.runtime_profile,
            initial_section_index: self.initial_section_index,
            initial_viewpoint_index: self.initial_viewpoint_index,
            sections: self
                .sections
                .iter()
                .map(|section| LevelPlacementSection {
                    index: section.index,
                    ambient_light_color: section.ambient_light_color,
                    ambient_light_intensity: section.ambient_light_intensity,
                    background_color: section.background_color,
                    viewpoints: section
                        .viewpoints
                        .iter()
                        .map(|viewpoint| LevelPlacementViewpoint {
                            index: viewpoint.index,
                            camera: viewpoint.camera,
                        })
                        .collect(),
                    instances: section
                        .instances
                        .iter()
                        .map(|instance| LevelPlacementInstance {
                            interactive_index: instance.interactive_index,
                            object_type: instance.object_type,
                            render_mode: instance.render_mode,
                            flags: instance.flags,
                            model: resource(&instance.model),
                            texture: resource(&instance.texture),
                            source_user_ids: instance.source_user_ids.clone(),
                            texture_override_user_ids: instance.texture_override_user_ids.clone(),
                            sprite: instance.sprite,
                            animation_time_ms: instance.animation_time_ms,
                            character_components: instance
                                .character_components
                                .iter()
                                .map(component)
                                .collect(),
                            transform: instance.transform.clone(),
                        })
                        .collect(),
                    enemies: section
                        .enemies
                        .iter()
                        .map(|enemy| LevelPlacementEnemy {
                            transform: enemy.transform.clone(),
                            components: enemy.components.iter().map(component).collect(),
                        })
                        .collect(),
                    player: None,
                    target_marker: None,
                    muzzle_flash: None,
                })
                .collect(),
        }
    }
}

/// The exhibit-card preview of a level: the *whole* level, rendered.
///
/// A level exhibit opens in whole-level scope, so its card must show the same
/// thing the visitor lands in rather than a top-down diagram of it. The
/// manifest fed to the composer here is byte-for-byte the one the museum
/// viewer fetches, and the composer is the same `assemble_level_scene` the
/// browser runs, so the card cannot drift from the exhibit: if the assembly
/// changes, both move together.
///
/// Textures come from `load_catalog_scene`, which resolves each model's own
/// material texture names against the same build directly. That is a
/// deliberately *different* route from the manifest's `material_textures`
/// references the browser follows, so this preview is not a check on them:
/// `load_catalog_scene` always resolved z1 material names correctly, which is
/// why standalone z1 exhibits looked right while assembled levels went white.
fn level_snapshot_assets(
    database: &Path,
    output: &Path,
    level_sha256: &str,
    map: &stalker_scene::LevelMap,
    sets: &[LevelObjectSet],
) -> Result<Vec<DerivedAsset>> {
    use stalker_scene::compose::{LevelModelAsset, LevelPlacementResource};

    // One preview per level, from the first object set, matching the set the
    // exhibit selects by default.
    let Some(set) = sets.first() else {
        return Ok(Vec::new());
    };
    let Some(archive) = set.archives.first() else {
        return Ok(Vec::new());
    };
    let manifest = level_placement_manifest(level_sha256, map, set)?.runtime_manifest();

    // Every distinct (model, texture-override) pair the level places, in the
    // same key shape `assemble_level_scene` looks assets up by.
    let mut wanted: Vec<(LevelPlacementResource, Option<LevelPlacementResource>)> = Vec::new();
    let mut sprite_hashes: Vec<LevelPlacementResource> = Vec::new();
    for section in &manifest.sections {
        for instance in &section.instances {
            if instance.sprite.is_some() {
                sprite_hashes.push(instance.texture.clone());
                continue;
            }
            if instance.transform.is_none() {
                continue;
            }
            if instance.character_components.is_empty() {
                wanted.push((instance.model.clone(), Some(instance.texture.clone())));
            } else {
                for component in &instance.character_components {
                    if component.initially_visible {
                        wanted.push((component.model.clone(), component.texture_override.clone()));
                    }
                }
            }
        }
        for enemy in &section.enemies {
            for component in &enemy.components {
                if component.initially_visible {
                    wanted.push((component.model.clone(), component.texture_override.clone()));
                }
            }
        }
    }

    let mut assets: HashMap<(String, String), LevelModelAsset<stalker_render::Texture>> =
        HashMap::new();
    for (model, texture_override) in wanted {
        let Some(model_key) = model.sha256.clone() else {
            continue;
        };
        let texture_key = texture_override
            .as_ref()
            .and_then(|texture| texture.sha256.clone())
            .unwrap_or_default();
        if assets.contains_key(&(model_key.clone(), texture_key.clone())) {
            continue;
        }
        // A placement can name a resource this build does not package, or one
        // whose kind the CPU renderer does not load. The museum simply skips
        // such an instance, so the preview must too rather than fail the
        // whole export.
        let Ok(loaded) = stalker_render::load_catalog_level_scene(database, &model_key, archive)
        else {
            continue;
        };
        let texture_override_image = if texture_key.is_empty() {
            None
        } else {
            catalog_blob(database, &texture_key)
                .ok()
                .and_then(|bytes| stalker_render::Texture::decode_catalog(&bytes).ok())
        };
        assets.insert(
            (model_key, texture_key),
            LevelModelAsset {
                scene: std::rc::Rc::new(loaded.scene),
                texture_override_image,
                material_texture_images: loaded.textures,
            },
        );
    }

    let mut sprite_textures = HashMap::new();
    for sprite in sprite_hashes {
        let Some(key) = sprite.sha256 else {
            continue;
        };
        if sprite_textures.contains_key(&key) {
            continue;
        }
        let Ok(bytes) = catalog_blob(database, &key) else {
            continue;
        };
        let Ok(texture) = stalker_render::Texture::decode_catalog(&bytes) else {
            continue;
        };
        sprite_textures.insert(key, texture);
    }

    let mut assembled =
        stalker_scene::compose::assemble_level_scene(&manifest, &assets, &sprite_textures)?;

    // Empty the sky meshes while retaining their primitive slots. They are
    // room-enclosing boxes, so in a whole-level view every room's sky would
    // wrap its neighbours and the preview would be a stack of coloured
    // crates. Empty placeholders preserve the section primitive ranges needed
    // by `render_level`; materials and texture images also remain slot-aligned.
    for (primitive, is_sky) in assembled
        .scene
        .primitives
        .iter_mut()
        .zip(&assembled.sky_primitives)
    {
        if *is_sky {
            primitive.vertices.clear();
            primitive.indices.clear();
        }
    }
    if assembled
        .scene
        .primitives
        .iter()
        .all(|primitive| primitive.vertices.is_empty())
    {
        return Ok(Vec::new());
    }
    assembled.scene.bounds = stalker_scene::primitive_bounds(
        &assembled.scene.primitives,
        assembled.scene.skeleton.as_ref(),
    )?;

    // This is an outside overview even if the sky-free framing camera remains
    // inside one oversized recovered room bound. Use the same neutral light as
    // the live whole-level viewer instead of applying every room's local lights
    // to every primitive (the old standalone-render path).
    let mut snapshot_options = stalker_render::SnapshotOptions::museum_preview();
    if manifest.runtime_profile == stalker_scene::LevelRuntimeProfile::Mascot {
        // The recovered Mascot basis maps M3G +Z to -Y. Frame equivalent maps
        // from the same physical side while leaving standalone MBAC previews
        // in their established presentation orientation.
        snapshot_options.yaw_radians = std::f32::consts::PI - snapshot_options.yaw_radians;
    }
    let snapshot = stalker_render::render_level(
        &assembled.scene,
        &assembled.texture_images,
        snapshot_options,
        Some(stalker_render::LevelFrame {
            partitions: &assembled.partitions,
            sky_primitives: &assembled.sky_primitives,
            sky_visible: false,
            force_outside_inspection_light: true,
            build_slot: 0,
        }),
    )?;
    Ok(vec![derivative(
        output,
        level_sha256,
        "snapshot-level.png",
        format!("Whole recovered level · {} · {archive}", set.id),
        "image/png",
        &snapshot.png_bytes()?,
    )?])
}

/// The deterministic preview of the shared character model, composed rather
/// than raw.
///
/// The model ships no skin, so a snapshot of the file as it stands is a white
/// slab with three weapons stacked on one hip and a flat player-attachment
/// panel beside it. What the game draws is one enemy group, so that is what
/// the shelf card and the loading fallback show: the twelve body meshes
/// wearing the build's own faction texture, one weapon mesh, and the pose the
/// stance cycle holds through the middle of a movement cycle.
fn character_snapshot_assets(
    database: &Path,
    output: &Path,
    model_sha256: &str,
    sets: &[CharacterSkinSet],
) -> Result<Vec<DerivedAsset>> {
    let mut assets = sets
        .iter()
        .map(|set| {
            let archive = set
                .archives
                .first()
                .ok_or_else(|| format!("character skin set {} has no build provenance", set.id))?;
            let option = set
                .archetypes
                .first()
                .ok_or_else(|| format!("character skin set {} composes nothing", set.id))?;
            let mut loaded = stalker_render::load_catalog_scene(database, model_sha256, archive)?;
            stalker_present::prepare_character_inspection_scene(&mut loaded.scene);
            let mut scene = loaded.scene;
            // The third-person player's backpack (user ID 25) is part of the
            // composed character's authored silhouette; it keeps its own
            // appearance, so it is visible but never faction-skinned.
            scene.primitives.retain(|primitive| {
                primitive.source_user_id.is_some_and(|user_id| {
                    set.body_user_ids.contains(&user_id)
                        || user_id == stalker_present::PLAYER_ATTACHMENT_USER_ID
                        || user_id == option.weapon_user_id
                })
            });
            scene.bounds =
                stalker_scene::primitive_bounds(&scene.primitives, scene.skeleton.as_ref())?;
            let mut textures = loaded.textures;
            let skin_sha256 = option
                .textures
                .iter()
                .find(|texture| texture.name == option.texture_name)
                .and_then(|texture| texture.sha256.as_deref())
                .ok_or_else(|| format!("{archive} does not package {}", option.texture_name))?;
            let skin =
                stalker_render::Texture::decode_catalog(&catalog_blob(database, skin_sha256)?)?;
            for primitive in &scene.primitives {
                if primitive
                    .source_user_id
                    .is_some_and(|user_id| set.body_user_ids.contains(&user_id))
                {
                    if let Some(slot) = textures.get_mut(primitive.material_index) {
                        *slot = Some(skin.clone());
                    }
                }
            }
            let snapshot = stalker_render::render(
                &scene,
                &textures,
                stalker_render::SnapshotOptions {
                    animation_time_ms: stalker_present::stance_cycle_pose_time_ms(
                        0,
                        set.movement_cycle_ms / 2,
                        set.movement_cycle_ms,
                    ),
                    ..stalker_render::SnapshotOptions::museum_preview()
                },
            )?;
            derivative(
                output,
                model_sha256,
                &format!("snapshot-{}.png", set.id),
                format!(
                    "Composed {} enemy · {} · {archive}",
                    option.faction, option.weapon_name
                ),
                "image/png",
                &snapshot.png_bytes()?,
            )
        })
        .collect::<Result<Vec<_>>>()?;

    // `pers.m3g` also serves as the container for three independently useful
    // weapon nodes. Publish a real weapon-only shelf image for each synthetic
    // M3G-node exhibit instead of reusing the composed character preview.
    if let Some(archive) = sets.first().and_then(|set| set.archives.first()) {
        let mut loaded = stalker_render::load_catalog_scene(database, model_sha256, archive)?;
        stalker_present::prepare_character_inspection_scene(&mut loaded.scene);
        for user_id in 22_u32..=24 {
            let mut scene = loaded.scene.clone();
            scene
                .primitives
                .retain(|primitive| primitive.source_user_id == Some(user_id));
            scene.bounds = stalker_scene::primitive_bounds_at(
                &scene.primitives,
                scene.skeleton.as_ref(),
                0.0,
            )?;
            let [yaw_radians, pitch_radians] =
                stalker_scene::primitive_profile_camera_angles_at(&scene, &scene.primitives, 0.0)
                    .unwrap_or([0.75, 0.35]);
            let snapshot = stalker_render::render(
                &scene,
                &loaded.textures,
                stalker_render::SnapshotOptions {
                    yaw_radians,
                    pitch_radians,
                    ..stalker_render::SnapshotOptions::museum_preview()
                },
            )?;
            let weapon_name = stalker_engine::items::WeaponSlot::from_raw((user_id - 21) as i8)
                .map(stalker_present::weapon_slot_name)
                .ok_or_else(|| format!("pers.m3g node {user_id} has no recovered weapon name"))?;
            assets.push(derivative(
                output,
                model_sha256,
                &format!("snapshot-weapon-{user_id}.png"),
                format!("{weapon_name} · M3G node {user_id}"),
                "image/png",
                &snapshot.png_bytes()?,
            )?);
        }
    }
    Ok(assets)
}

fn catalog_blob(database: &Path, sha256: &str) -> Result<Vec<u8>> {
    let connection =
        Connection::open_with_flags(database, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    Ok(connection.query_row(
        "SELECT data FROM resources WHERE sha256=?",
        params![sha256],
        |row| row.get(0),
    )?)
}

fn freeze_standalone_mascot_weapon(scene: &mut stalker_scene::Scene) -> Result<()> {
    scene.animation_duration_ms = None;
    if let Some(skeleton) = &mut scene.skeleton {
        skeleton.action = None;
    }
    scene.bounds = stalker_scene::primitive_bounds(&scene.primitives, scene.skeleton.as_ref())?;
    Ok(())
}

fn scene_snapshot_assets(
    database: &Path,
    output: &Path,
    model_sha256: &str,
    sets: &[TextureSet],
    standalone_mascot_weapon: bool,
) -> Result<Vec<DerivedAsset>> {
    sets.iter()
        .map(|set| {
            let archive = set
                .archives
                .first()
                .ok_or_else(|| format!("texture set {} has no build provenance", set.id))?;
            let mut loaded = stalker_render::load_catalog_scene(database, model_sha256, archive)?;
            stalker_present::prepare_character_inspection_scene(&mut loaded.scene);
            let mut scene = loaded.scene;
            if standalone_mascot_weapon {
                freeze_standalone_mascot_weapon(&mut scene)?;
            }
            let mut options = stalker_render::SnapshotOptions::museum_preview();
            if standalone_mascot_weapon {
                if let Some([yaw, pitch]) = stalker_scene::primitive_profile_camera_angles_at(
                    &scene,
                    &scene.primitives,
                    0.0,
                ) {
                    options.yaw_radians = yaw;
                    options.pitch_radians = pitch;
                }
            }
            let snapshot = stalker_render::render(&scene, &loaded.textures, options)?;
            derivative(
                output,
                model_sha256,
                &format!("snapshot-{}.png", set.id),
                format!("Deterministic {} snapshot · {archive}", set.id),
                "image/png",
                &snapshot.png_bytes()?,
            )
        })
        .collect()
}

fn crossed_sprite_snapshot_asset(
    output: &Path,
    sha256: &str,
    scene: &stalker_scene::Scene,
    texture_data: &[u8],
) -> Result<DerivedAsset> {
    let texture = stalker_render::Texture::decode(texture_data)?;
    let textures = (0..scene.materials.len())
        .map(|_| Some(texture.clone()))
        .collect::<Vec<_>>();
    // Keep the card preview upright and static even when the interactive
    // crossed-sprite exhibit retains Fire1's recovered crop animation. The
    // offset three-quarter yaw exposes the orthogonal return without the
    // top-down "Z axis on top" presentation or an animated turntable.
    let snapshot = stalker_render::render(
        scene,
        &textures,
        stalker_render::SnapshotOptions {
            yaw_radians: std::f32::consts::FRAC_PI_8,
            pitch_radians: 0.35,
            distance_in_radii: 1.7,
            animation_time_ms: 0.0,
            ..stalker_render::SnapshotOptions::museum_preview()
        },
    )?;
    let mut asset = derivative(
        output,
        sha256,
        "snapshot-set-0.png",
        "Static preview of crossed in-game fire/glare presentation".into(),
        "image/png",
        &snapshot.png_bytes()?,
    )?;
    asset.width = Some(stalker_render::SnapshotOptions::museum_preview().width);
    asset.height = Some(stalker_render::SnapshotOptions::museum_preview().height);
    Ok(asset)
}

fn export(arguments: Arguments) -> Result<()> {
    fs::create_dir_all(&arguments.output)?;
    let resources_directory = arguments.output.join("resources");
    if resources_directory.exists() {
        fs::remove_dir_all(&resources_directory)?;
    }
    fs::create_dir_all(&resources_directory)?;
    if arguments.profile == ExportProfile::Safe {
        // Safe output must never inherit media from an earlier full export.
        for directory in ["blobs", "derived"] {
            let path = arguments.output.join(directory);
            if path.exists() {
                fs::remove_dir_all(path)?;
            }
        }
    }
    // Full exports intentionally update blobs and derivatives in place. Besides
    // avoiding redundant directory churn, this keeps an Astro dev server from
    // losing its public-directory watch and returning transient asset 404s.
    let connection = Connection::open_with_flags(
        &arguments.database,
        rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY,
    )?;

    let mut build_statement = connection.prepare(
        "SELECT b.id, b.archive, b.sha256, b.size, b.lineage, b.class_count, b.manifest_json, \
         count(o.path), \
         (SELECT r.sha256 FROM occurrences m JOIN resources r ON r.id=m.resource_id \
          WHERE m.build_id=b.id AND r.kind='metadata/manifest' ORDER BY m.path LIMIT 1) \
         FROM builds b LEFT JOIN occurrences o ON o.build_id=b.id \
         GROUP BY b.id ORDER BY b.archive",
    )?;
    let builds = build_statement
        .query_map([], |row| {
            let manifest_json: String = row.get(6)?;
            let manifest_sha256: Option<String> = row.get(8)?;
            Ok(BuildRecord {
                archive: row.get(1)?,
                sha256: row.get(2)?,
                size: row.get::<_, i64>(3)? as u64,
                lineage: row.get(4)?,
                class_count: row.get(5)?,
                manifest: serde_json::from_str(&manifest_json).unwrap_or(Value::Null),
                manifest_url: manifest_sha256.as_ref().and_then(|sha256| {
                    (arguments.profile == ExportProfile::Full)
                        .then(|| format!("generated/blobs/{sha256}"))
                }),
                manifest_sha256,
                resource_count: row.get::<_, i64>(7)? as usize,
            })
        })?
        .collect::<std::result::Result<Vec<_>, _>>()?;

    let mut resource_statement = connection.prepare(
        "SELECT id, sha256, size, kind, extension, width, height, data FROM resources ORDER BY sha256",
    )?;
    let mut occurrence_statement = connection.prepare(
        "SELECT b.id, b.archive, b.lineage, o.path, o.compressed_size, o.crc32 \
         FROM occurrences o JOIN builds b ON b.id=o.build_id \
         WHERE o.resource_id=? ORDER BY b.archive, o.path",
    )?;
    let mut build_resource_statement = connection.prepare(
        "SELECT o.build_id, o.path, r.sha256, r.kind, r.width, r.height, r.data \
         FROM occurrences o JOIN resources r ON r.id=o.resource_id \
         ORDER BY o.build_id, o.path",
    )?;
    let mut resources_by_build: HashMap<i64, HashMap<String, BuildResource>> = HashMap::new();
    for row in build_resource_statement.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, String>(3)?,
            row.get::<_, Option<u32>>(4)?,
            row.get::<_, Option<u32>>(5)?,
            row.get::<_, Vec<u8>>(6)?,
        ))
    })? {
        let (build_id, path, sha256, kind, width, height, data) = row?;
        let (width, height) = match (width, height) {
            (Some(width), Some(height)) => (Some(width), Some(height)),
            _ => image_dimensions(&kind, &data),
        };
        let resource = BuildResource {
            sha256,
            kind: kind.clone(),
            width,
            height,
            data: data.clone(),
            material_texture_names: build_material_texture_names(&kind, &path, &data)?,
        };
        resources_by_build
            .entry(build_id)
            .or_default()
            .insert(normalized_resource_path(&path), resource);
    }
    let mut data_pack_statement = connection.prepare(
        "SELECT o.build_id, r.sha256, r.data \
         FROM occurrences o JOIN resources r ON r.id=o.resource_id \
         WHERE r.kind='custom/data' ORDER BY o.build_id",
    )?;
    let mut packs_by_build = HashMap::<i64, BuildDataPack>::new();
    for row in data_pack_statement.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, Vec<u8>>(2)?,
        ))
    })? {
        let (build_id, sha256, data) = row?;
        let pack = stalker_formats::data_pack::parse(&data)?;
        if let Some(previous) = packs_by_build.insert(build_id, BuildDataPack { sha256, pack }) {
            return Err(format!(
                "build {build_id} has more than one d pack (first {})",
                previous.sha256
            )
            .into());
        }
    }
    let mut action_table_statement = connection.prepare(
        "SELECT o.build_id, o.path, r.sha256, r.data \
         FROM occurrences o JOIN resources r ON r.id=o.resource_id \
         WHERE r.kind='animation/mascot-mtra' ORDER BY o.build_id, o.path",
    )?;
    let mut tracks_by_build: HashMap<i64, HashMap<String, BuildActionTable>> = HashMap::new();
    for row in action_table_statement.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            row.get::<_, String>(1)?,
            row.get::<_, String>(2)?,
            row.get::<_, Vec<u8>>(3)?,
        ))
    })? {
        let (build_id, path, sha256, data) = row?;
        let table = stalker_formats::mascot::parse_action_table(&data)?;
        tracks_by_build.entry(build_id).or_default().insert(
            normalized_resource_path(&path),
            BuildActionTable {
                sha256,
                bone_count: table.bone_count,
                frame_counts: table
                    .actions
                    .iter()
                    .map(|action| action.frame_count)
                    .collect(),
            },
        );
    }
    let mut object_registry_statement = connection.prepare(
        "SELECT o.build_id, o.path, r.sha256, r.data \
         FROM occurrences o JOIN resources r ON r.id=o.resource_id \
         WHERE r.kind='custom/objects' ORDER BY o.build_id",
    )?;
    let mut registries_by_build = HashMap::<i64, BuildObjectRegistry>::new();
    for row in object_registry_statement.query_map([], |row| {
        Ok((
            row.get::<_, i64>(0)?,
            BuildObjectRegistry {
                path: normalized_resource_path(&row.get::<_, String>(1)?),
                sha256: row.get(2)?,
                data: row.get(3)?,
            },
        ))
    })? {
        let (build_id, registry) = row?;
        if let Some(previous) = registries_by_build.insert(build_id, registry.clone()) {
            if previous.sha256 != registry.sha256 {
                return Err(format!("build {build_id} has multiple objects registries").into());
            }
        }
    }
    let m3g_node_usage = m3g_node_usage_index(&connection, &registries_by_build)?;
    let sprite_exhibits = sprite_exhibit_index(&connection, &registries_by_build)?;
    let model_version_families = cross_format_model_version_families(
        &connection,
        &resources_by_build,
        &registries_by_build,
    )?;
    let mut resource_rows = resource_statement.query([])?;
    let mut resources = Vec::new();
    let mut occurrence_count = 0;
    while let Some(row) = resource_rows.next()? {
        let resource_id: i64 = row.get(0)?;
        let sha256: String = row.get(1)?;
        let size = row.get::<_, i64>(2)? as u64;
        let kind: String = row.get(3)?;
        let extension: String = row.get(4)?;
        let width: Option<u32> = row.get(5)?;
        let height: Option<u32> = row.get(6)?;
        let data: Vec<u8> = row.get(7)?;
        let (width, height) = match (width, height) {
            (Some(width), Some(height)) => (Some(width), Some(height)),
            _ => image_dimensions(&kind, &data),
        };
        let occurrences = occurrence_statement
            .query_map(params![resource_id], |occurrence| {
                Ok(OccurrenceRecord {
                    build_id: occurrence.get(0)?,
                    archive: occurrence.get(1)?,
                    lineage: occurrence.get(2)?,
                    path: occurrence.get(3)?,
                    compressed_size: occurrence.get::<_, i64>(4)? as u64,
                    crc32: occurrence.get::<_, i64>(5)? as u32,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?;
        occurrence_count += occurrences.len();

        let (mut level_object_sets, level_map) = if kind == "custom/level" {
            let (sets, registry_data) = level_object_sets(
                &occurrences,
                &resources_by_build,
                &registries_by_build,
                arguments.profile,
                &data,
            )?;
            let map = stalker_scene::from_level_with_objects(&data, &registry_data)?;
            (sets, Some(map))
        } else {
            (Vec::new(), None)
        };

        let blob_relative = format!("blobs/{sha256}");
        let blob_path = arguments.output.join(&blob_relative);
        let (blob_url, mut derivatives) = if arguments.profile == ExportProfile::Full {
            fs::create_dir_all(blob_path.parent().expect("blob parent"))?;
            fs::write(&blob_path, &data)?;
            let derivatives = derive_assets(&arguments.output, &sha256, &kind, &data, &blob_path)?;
            (Some(format!("generated/{blob_relative}")), derivatives)
        } else {
            (None, Vec::new())
        };
        if arguments.profile == ExportProfile::Full && kind == "custom/g2d" {
            derivatives.extend(weapon_animation_assets(
                &arguments.output,
                &sha256,
                &data,
                &occurrences,
                &resources_by_build,
            )?);
        }
        if arguments.profile == ExportProfile::Full {
            if let Some(map) = &level_map {
                derivatives.extend(level_placement_assets(
                    &arguments.output,
                    &sha256,
                    map,
                    &mut level_object_sets,
                )?);
                // The card preview is the whole level, so it must be built
                // from the manifests written just above.
                derivatives.extend(level_snapshot_assets(
                    &arguments.database,
                    &arguments.output,
                    &sha256,
                    map,
                    &level_object_sets,
                )?);
            }
        }
        let sprite_exhibit = occurrences.iter().find_map(|occurrence| {
            sprite_exhibits.get(&normalized_resource_path(&occurrence.path))
        });
        let standalone_mascot_weapon = kind == "model/mascot-mbac"
            && occurrences.iter().any(|occurrence| {
                normalized_resource_path(&occurrence.path)
                    .rsplit('/')
                    .next()
                    .is_some_and(|name| name.starts_with("weap_"))
            });
        let mut scene = match kind.as_str() {
            "custom/z1" => Some(stalker_scene::from_z1_presentation(&data)?),
            "model/m3g" => {
                let file = stalker_formats::m3g::parse(&data)?;
                let object_counts = file.object_counts();
                (object_counts.contains_key(&stalker_formats::m3g::ObjectType::Mesh)
                    || object_counts.contains_key(&stalker_formats::m3g::ObjectType::Light))
                .then(|| stalker_scene::from_m3g(&data))
                .transpose()?
            }
            "model/mascot-mbac" => occurrences
                .first()
                .map(|occurrence| {
                    stalker_render::load_catalog_scene(
                        &arguments.database,
                        &sha256,
                        &occurrence.archive,
                    )
                    .map(|loaded| loaded.scene)
                })
                .transpose()?,
            "image/png" => sprite_exhibit
                .filter(|_| {
                    occurrences.iter().any(|occurrence| {
                        matches!(
                            normalized_resource_path(&occurrence.path).as_str(),
                            "sfire1.png" | "sglare1.png" | "sredglare1.png"
                        )
                    })
                })
                .map(|exhibit| {
                    stalker_scene::Scene::m3g_scaled_sprite_exhibit(
                        normalized_resource_path(&occurrences[0].path),
                        exhibit.render_mode,
                        exhibit.sprite,
                    )
                })
                .transpose()?,
            _ => None,
        };
        if (kind == "model/mascot-mbac" || (kind == "image/png" && sprite_exhibit.is_some()))
            && arguments.profile == ExportProfile::Full
        {
            if let Some(scene) = &scene {
                let mut scene_json = serde_json::to_vec_pretty(scene)?;
                scene_json.push(b'\n');
                derivatives.push(derivative(
                    &arguments.output,
                    &sha256,
                    "scene-v1.json",
                    if kind == "image/png" {
                        "Recovered crossed fire/glare presentation".into()
                    } else if scene.animation_duration_ms.is_some() {
                        "Normalized animated Mascot SceneV1".into()
                    } else {
                        "Normalized static Mascot SceneV1".into()
                    },
                    "application/vnd.stalker.scene+json",
                    &scene_json,
                )?);
                // The game gives each one-bone Mascot weapon its own MTRA
                // posture and advances it with the character. Level manifests
                // therefore keep pointing at the animated `scene-v1.json`.
                // Standalone weapon inspection is intentionally static, so it
                // gets a separate derivative instead of mutating the scene
                // shared with every Sony Ericsson level.
                if kind == "model/mascot-mbac" && standalone_mascot_weapon {
                    let mut inspection_scene = scene.clone();
                    freeze_standalone_mascot_weapon(&mut inspection_scene)?;
                    let mut inspection_json = serde_json::to_vec_pretty(&inspection_scene)?;
                    inspection_json.push(b'\n');
                    derivatives.push(derivative(
                        &arguments.output,
                        &sha256,
                        "inspection-scene-v1.json",
                        "Static standalone Mascot weapon inspection".into(),
                        "application/vnd.stalker.scene+json",
                        &inspection_json,
                    )?);
                }
                if kind == "image/png" {
                    derivatives.push(crossed_sprite_snapshot_asset(
                        &arguments.output,
                        &sha256,
                        scene,
                        &data,
                    )?);
                }
            }
        }
        let texture_sets = if let Some(scene) = &scene {
            scene_texture_sets(scene, &occurrences, &resources_by_build, arguments.profile)?
        } else {
            Vec::new()
        };
        let sprite_atlas_sets = sprite_atlas_sets(&kind, &occurrences, &packs_by_build);
        // Original PNG resources remain simple still images in the museum.
        // In-game Sprite3D crop clocks stay on the level presentation path.
        let sprite_animation: Option<SpriteAnimation> = None;
        let model_nodes = match (kind.as_str(), &scene) {
            ("model/m3g", Some(scene)) => {
                let file_name = occurrences
                    .first()
                    .map(|occurrence| normalized_resource_path(&occurrence.path))
                    .unwrap_or_default();
                m3g_model_nodes(scene, &file_name, &m3g_node_usage)
            }
            _ => Vec::new(),
        };
        let character_skin_sets = match &scene {
            Some(scene) => {
                character_skin_sets(scene, &occurrences, &resources_by_build, arguments.profile)
            }
            None => Vec::new(),
        };
        // `derive_assets` writes the archival M3G normalization before the
        // resource-aware pass knows that this is `pers.m3g`. Replace only its
        // presentation derivative after recording all raw nodes above, so the
        // interactive exhibit gets neutral inspection lighting while node 50
        // remains searchable as the recovered muzzle locator.
        if let Some(scene) = &mut scene {
            if stalker_present::prepare_character_inspection_scene(scene)
                && arguments.profile == ExportProfile::Full
            {
                let mut scene_json = serde_json::to_vec_pretty(scene)?;
                scene_json.push(b'\n');
                let replacement = derivative(
                    &arguments.output,
                    &sha256,
                    "scene-v1.json",
                    "Normalized M3G character inspection scene".into(),
                    "application/vnd.stalker.scene+json",
                    &scene_json,
                )?;
                if let Some(asset) = derivatives
                    .iter_mut()
                    .find(|asset| asset.id == replacement.id)
                {
                    *asset = replacement;
                } else {
                    derivatives.push(replacement);
                }
            }
        }
        let analysis = format_analysis(&kind, &data, level_map.as_ref())?;
        let animation_track = if kind == "model/mascot-mbac" && !standalone_mascot_weapon {
            let path = occurrences
                .first()
                .map(|occurrence| normalized_resource_path(&occurrence.path))
                .unwrap_or_default();
            let bone_count = match &analysis {
                Some(FormatAnalysis::MascotMbac { bone_count, .. }) => *bone_count,
                _ => return Err(format!("{sha256} has no Mascot analysis").into()),
            };
            mascot_animation_track(
                &path,
                bone_count,
                &occurrences,
                &tracks_by_build,
                arguments.profile,
            )?
        } else {
            None
        };
        if scene
            .as_ref()
            .is_some_and(|scene| !scene.primitives.is_empty())
            && arguments.profile == ExportProfile::Full
            && kind != "image/png"
        {
            // The composed previews lead, so the shelf card and the viewer
            // fallback show an enemy rather than the unskinned file.
            derivatives.extend(character_snapshot_assets(
                &arguments.database,
                &arguments.output,
                &sha256,
                &character_skin_sets,
            )?);
            derivatives.extend(scene_snapshot_assets(
                &arguments.database,
                &arguments.output,
                &sha256,
                &texture_sets,
                standalone_mascot_weapon,
            )?);
        }
        let preview_url = if kind == "image/png" && sprite_exhibit.is_none() {
            blob_url.clone()
        } else {
            derivatives
                .iter()
                .find(|asset| asset.kind == "image/png")
                .or_else(|| {
                    derivatives
                        .iter()
                        .find(|asset| asset.kind.starts_with("image/"))
                })
                .or_else(|| derivatives.first())
                .map(|asset| asset.url.clone())
        };
        let resource = ResourceRecord {
            sha256: sha256.clone(),
            pixel_sha256: decoded_pixel_sha256(&kind, &data)?,
            model_version_family: model_version_families.get(&sha256).cloned(),
            size,
            kind: kind.clone(),
            extension,
            width,
            height,
            render_status: render_status(&kind, arguments.profile, &derivatives).into(),
            blob_url,
            preview_url,
            derivatives,
            texture_sets,
            character_skin_sets,
            sprite_atlas_sets,
            sprite_animation,
            model_nodes,
            level_object_sets,
            animation_track,
            analysis,
            occurrences,
        };
        write_json(
            &arguments
                .output
                .join("resources")
                .join(format!("{sha256}.json")),
            &resource,
        )?;
        resources.push(resource);
    }

    sort_resources(&mut resources);
    let counts = Counts {
        builds: builds.len(),
        resources: resources.len(),
        occurrences: occurrence_count,
    };
    let catalog = Catalog {
        schema_version: 1,
        profile: arguments.profile,
        builds,
        resources,
        counts,
    };
    write_json(&arguments.output.join("catalog-v1.json"), &catalog)?;
    println!(
        "exported {} builds, {} resources, and {} occurrences to {}",
        catalog.counts.builds,
        catalog.counts.resources,
        catalog.counts.occurrences,
        arguments.output.display()
    );
    Ok(())
}

fn main() {
    if let Err(error) = arguments().and_then(export) {
        eprintln!("error: {error}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn model_candidate(sha256: &str, kind: &str, stem: &str) -> ModelIdentityCandidate {
        ModelIdentityCandidate {
            sha256: sha256.to_owned(),
            kind: kind.to_owned(),
            stem: stem.to_owned(),
        }
    }

    #[test]
    fn placement_evidence_maps_cross_format_models_even_when_names_differ() {
        let families = model_version_families_from_evidence(
            HashSet::from([("z1-radio".to_owned(), "mbac-wireless".to_owned())]),
            [
                model_candidate("z1-radio", "custom/z1", "radio"),
                model_candidate("mbac-wireless", "model/mascot-mbac", "wireless"),
            ],
        )
        .unwrap();

        assert_eq!(families["z1-radio"], "level-object:z1-radio");
        assert_eq!(families["mbac-wireless"], families["z1-radio"]);
    }

    #[test]
    fn proven_packaging_stems_cover_unplaced_cross_format_models() {
        let families = model_version_families_from_evidence(
            HashSet::from([("z1-placed".to_owned(), "mbac-placed".to_owned())]),
            [
                model_candidate("z1-placed", "custom/z1", "placed"),
                model_candidate("mbac-placed", "model/mascot-mbac", "placed"),
                model_candidate("z1-unplaced", "custom/z1", "unplaced"),
                model_candidate("mbac-unplaced-low", "model/mascot-mbac", "unplaced"),
                model_candidate("mbac-unplaced-high", "model/mascot-mbac", "unplaced"),
            ],
        )
        .unwrap();

        assert_eq!(families["z1-unplaced"], "level-object:z1-unplaced");
        assert_eq!(families["mbac-unplaced-low"], families["z1-unplaced"]);
        assert_eq!(families["mbac-unplaced-high"], families["z1-unplaced"]);
    }

    fn level_resource(name: &str) -> LevelResourceReference {
        LevelResourceReference {
            name: name.to_owned(),
            sha256: Some(format!("{name}-hash")),
            kind: Some("model/m3g".to_owned()),
            asset_url: Some(format!("generated/blobs/{name}-hash")),
        }
    }

    #[test]
    fn runtime_manifest_projection_retains_interactive_and_component_identity() {
        let component = BuildBoundCharacterComponent {
            role: CharacterComponentRole::WeaponOrAccessory,
            model: level_resource("pers.m3g"),
            texture_override: None,
            material_textures: Vec::new(),
            source_user_ids: vec![22],
            texture_override_user_ids: Vec::new(),
            animation_time_ms: 400.0,
            initially_visible: true,
        };
        let rich = BuildBoundLevelPlacementManifest {
            format: "stalker-build-bound-level-placement-v5",
            version: 5,
            level_sha256: "level".to_owned(),
            object_set_id: "set-0".to_owned(),
            runtime_profile: stalker_scene::LevelRuntimeProfile::M3g,
            registry_sha256: "registry".to_owned(),
            archives: vec!["phone.jar".to_owned()],
            initial_section_index: Some(0),
            initial_viewpoint_index: None,
            sections: vec![BuildBoundLevelPlacementSection {
                index: 0,
                ambient_light_color: 0,
                ambient_light_intensity: 1.0,
                background_color: 0,
                viewpoints: Vec::new(),
                navigation: Vec::new(),
                instances: vec![BuildBoundLevelInstance {
                    kind: stalker_scene::LevelInstanceKind::Interactive,
                    kind_index: 7,
                    interactive_index: Some(7),
                    object_index: 0,
                    object_type: 4,
                    subtype: 0,
                    model: level_resource("pers.m3g"),
                    texture: level_resource("pstalker.png"),
                    material_textures: Vec::new(),
                    source_user_ids: Vec::new(),
                    texture_override_user_ids: Vec::new(),
                    render_mode: 0,
                    flags: 0,
                    registry_scale: 1.0,
                    sprite: None,
                    animation_time_ms: 400.0,
                    character_components: vec![component],
                    transform: Some(stalker_scene::NodeTransform::default()),
                    unresolved_reason: None,
                }],
                enemies: Vec::new(),
            }],
        };

        let runtime = rich.runtime_manifest();
        let instance = &runtime.sections[0].instances[0];
        assert_eq!(instance.interactive_index, Some(7));
        assert_eq!(instance.character_components.len(), 1);
        assert_eq!(
            instance.character_components[0].role,
            Some(stalker_scene::compose::LevelCharacterComponentRole::WeaponOrAccessory)
        );
        assert_eq!(instance.character_components[0].source_user_ids, [22]);
    }

    fn resource(kind: &str, path: &str, sha256: &str) -> ResourceRecord {
        ResourceRecord {
            sha256: sha256.to_owned(),
            pixel_sha256: None,
            model_version_family: None,
            size: 0,
            kind: kind.to_owned(),
            extension: String::new(),
            width: None,
            height: None,
            render_status: "metadata_only".to_owned(),
            blob_url: None,
            preview_url: None,
            derivatives: Vec::new(),
            texture_sets: Vec::new(),
            character_skin_sets: Vec::new(),
            sprite_atlas_sets: Vec::new(),
            sprite_animation: None,
            model_nodes: Vec::new(),
            level_object_sets: Vec::new(),
            animation_track: None,
            analysis: None,
            occurrences: vec![OccurrenceRecord {
                build_id: 0,
                archive: "fixture.jar".to_owned(),
                lineage: "fixture".to_owned(),
                path: path.to_owned(),
                compressed_size: 0,
                crc32: 0,
            }],
        }
    }

    #[test]
    fn normalizes_java_resource_paths_for_texture_lookup() {
        assert_eq!(normalized_resource_path("/TexObj1.PNG"), "texobj1.png");
        assert_eq!(normalized_resource_path("tex/Wall.png"), "tex/wall.png");
    }

    #[test]
    fn sorts_resources_by_type_then_canonical_name() {
        let mut resources = vec![
            resource("model/m3g", "models/zebra.m3g", "04"),
            resource("image/png", "textures/zebra.png", "03"),
            resource("audio/midi", "music/theme.mid", "01"),
            resource("image/png", "textures/Alpha.png", "02"),
        ];

        sort_resources(&mut resources);

        let order: Vec<_> = resources
            .iter()
            .map(|resource| (resource.kind.as_str(), resource_display_name(resource)))
            .collect();
        assert_eq!(
            order,
            vec![
                ("audio/midi", "theme.mid".to_owned()),
                ("image/png", "Alpha.png".to_owned()),
                ("image/png", "zebra.png".to_owned()),
                ("model/m3g", "zebra.m3g".to_owned()),
            ]
        );
    }

    #[test]
    fn sorts_the_recovered_level_family_by_map_number_not_by_spelling() {
        // The names as the archive spells them, deliberately shuffled.
        let mut resources = (0..17)
            .rev()
            .map(|level| resource("custom/level", &format!("l{level}"), &format!("{level:02}")))
            .collect::<Vec<_>>();

        sort_resources(&mut resources);

        let order = resources
            .iter()
            .map(resource_display_name)
            .collect::<Vec<_>>();
        assert_eq!(
            order,
            (0..17).map(|level| format!("l{level}")).collect::<Vec<_>>()
        );
        // The regression this pins: byte order puts `l10` second.
        assert_eq!(order[1], "l1");
        assert_eq!(order[2], "l2");
        assert_eq!(order[10], "l10");
    }

    #[test]
    fn a_payload_packaged_under_two_slot_names_keeps_its_byte_order_name() {
        // Twelve `i<slot>.png` payloads ship under two unrelated slot names,
        // one per build. Which name a payload is *known* by is an identity the
        // version families group on, so it stays in byte order even though the
        // listing around it is now ordered naturally.
        let mut record = resource("image/png", "i10.png", "01");
        record.occurrences.push(OccurrenceRecord {
            build_id: 1,
            archive: "other.jar".to_owned(),
            lineage: "fixture".to_owned(),
            path: "i2.png".to_owned(),
            compressed_size: 0,
            crc32: 0,
        });
        assert_eq!(resource_display_name(&record), "i10.png");
    }

    #[test]
    fn natural_order_compares_digit_runs_by_value_and_stays_total() {
        assert_eq!(compare_natural("l2", "l10"), Ordering::Less);
        assert_eq!(compare_natural("l10", "l2"), Ordering::Greater);
        assert_eq!(compare_natural("l16", "l16"), Ordering::Equal);
        // A digit run only competes with another digit run.
        assert_eq!(compare_natural("l2", "la"), Ordering::Less);
        assert_eq!(compare_natural("tex10.png", "tex9.png"), Ordering::Greater);
        // Leading zeros do not change a value, so a padded name still sorts by
        // the number it spells.
        assert_eq!(compare_natural("l007", "l10"), Ordering::Less);
        assert_eq!(compare_natural("l010", "l7"), Ordering::Greater);
        // Same value, different spelling: the shorter run first, so the order
        // is total rather than merely consistent.
        assert_eq!(compare_natural("l0007", "l7"), Ordering::Greater);
        assert_eq!(compare_natural("l7", "l0007"), Ordering::Less);
        // A prefix sorts before the longer name that extends it.
        assert_eq!(compare_natural("l1", "l1a"), Ordering::Less);
        assert_eq!(compare_natural("", "l0"), Ordering::Less);
        assert_eq!(compare_natural("", ""), Ordering::Equal);
        // Multi-byte text keeps code-point order.
        assert_eq!(compare_natural("Ω", "Δ"), Ordering::Greater);
    }

    #[test]
    fn meshless_m3g_scene_data_remains_partial_until_it_has_a_visual_render() {
        let scene = DerivedAsset {
            id: "light-scene".to_owned(),
            label: "Normalized animated M3G SceneV1".to_owned(),
            kind: "application/vnd.stalker.scene+json".to_owned(),
            url: "scene-v1.json".to_owned(),
            width: None,
            height: None,
        };
        assert_eq!(
            render_status(
                "model/m3g",
                ExportProfile::Full,
                std::slice::from_ref(&scene)
            ),
            "partial"
        );
        let snapshot = DerivedAsset {
            id: "snapshot".to_owned(),
            label: "Snapshot".to_owned(),
            kind: "image/png".to_owned(),
            url: "snapshot.png".to_owned(),
            width: Some(320),
            height: Some(240),
        };
        assert_eq!(
            render_status("model/m3g", ExportProfile::Full, &[scene, snapshot]),
            "rendered"
        );
    }

    fn crop(sprite: usize, width: i16, height: i16) -> SpriteCrop {
        SpriteCrop {
            sprite,
            x: 0,
            y: 0,
            width,
            height,
            transform: 0,
            composites: Vec::new(),
        }
    }

    #[test]
    fn scale_tiers_are_only_claimed_for_uniformly_scaled_runs() {
        // The lg-c1100 character sheet: seven subjects repeated at two smaller
        // uniform scales, in the order the sprite table stores them.
        let sheet = [
            (25, 44),
            (24, 64),
            (27, 48),
            (30, 57),
            (38, 53),
            (51, 38),
            (51, 23),
            (21, 36),
            (19, 52),
            (23, 40),
            (25, 47),
            (33, 44),
            (43, 31),
            (42, 18),
            (13, 21),
            (11, 30),
            (14, 23),
            (14, 27),
            (19, 25),
            (24, 20),
            (19, 11),
        ]
        .into_iter()
        .enumerate()
        .map(|(index, (width, height))| crop(102 + index, width, height))
        .collect::<Vec<_>>();
        let tiers = sprite_scale_tiers(&sheet);
        assert_eq!(tiers.len(), 3);
        assert!(tiers.iter().all(|tier| tier.crop_count == 7));
        assert_eq!(tiers[0].scale, 1.0);
        assert_eq!(tiers[0].first_sprite, 102);
        assert_eq!(tiers[1].first_sprite, 109);
        assert_eq!(tiers[2].first_sprite, 116);
        assert!((0.80..0.86).contains(&tiers[1].scale));
        assert!((0.44..0.52).contains(&tiers[2].scale));

        // Repeated same-size UI glyphs are a repeat, not a smaller tier.
        let glyphs = (0..8).map(|index| crop(index, 4, 5)).collect::<Vec<_>>();
        assert!(sprite_scale_tiers(&glyphs).is_empty());
        // Unrelated rectangles claim nothing.
        let mixed = [(80, 12), (7, 40), (13, 13), (44, 3)]
            .into_iter()
            .enumerate()
            .map(|(index, (width, height))| crop(index, width, height))
            .collect::<Vec<_>>();
        assert!(sprite_scale_tiers(&mixed).is_empty());
    }

    #[test]
    fn image_slot_reads_the_name_resource_manager_builds() {
        assert_eq!(image_slot("i0.png"), Some(0));
        assert_eq!(image_slot("/i16.png"), Some(16));
        assert_eq!(image_slot("icon.png"), None);
        assert_eq!(image_slot("pbandit.png"), None);
        assert_eq!(image_slot("s/0.mid"), None);
    }

    #[test]
    fn character_archetype_tables_match_both_reviewed_java_factories() {
        let expected = [
            (
                "pbandit.png",
                "pers_bandit.mbac",
                Some("weap_AK74.mbac"),
                22,
            ),
            (
                "pbandit.png",
                "pers_bandit.mbac",
                Some("weap_AK74.mbac"),
                22,
            ),
            (
                "pbandit.png",
                "pers_bandit.mbac",
                Some("weap_groza.mbac"),
                23,
            ),
            ("pbandit.png", "pers_bandit.mbac", Some("weap_l85.mbac"), 24),
            (
                "pkiller.png",
                "pers_killer.mbac",
                Some("weap_AK74.mbac"),
                22,
            ),
            (
                "pkiller.png",
                "pers_killer.mbac",
                Some("weap_groza.mbac"),
                23,
            ),
            ("pkiller.png", "pers_killer.mbac", Some("weap_l85.mbac"), 24),
            (
                "pstalker.png",
                "pers_stalker.mbac",
                Some("weap_AK74.mbac"),
                22,
            ),
            (
                "pstalker.png",
                "pers_stalker.mbac",
                Some("weap_groza.mbac"),
                23,
            ),
            (
                "pstalker.png",
                "pers_stalker.mbac",
                Some("weap_l85.mbac"),
                24,
            ),
            (
                "psoldier.png",
                "pers_soldier.mbac",
                Some("weap_AK74.mbac"),
                22,
            ),
            (
                "psoldier.png",
                "pers_soldier.mbac",
                Some("weap_groza.mbac"),
                23,
            ),
            (
                "psoldier.png",
                "pers_soldier.mbac",
                Some("weap_l85.mbac"),
                24,
            ),
        ];
        // The reviewed table is the four-faction tier; the single-skin tier
        // has its own gate in `stalker-present`.
        let four_faction = stalker_present::EnemySkinTier::of_build(|_| true);
        for (archetype, (skin, mascot, weapon, accessory)) in (0_i8..=12).zip(expected) {
            assert_eq!(m3g_character_skin(four_faction, archetype).unwrap(), skin);
            assert_eq!(
                m3g_character_accessory_user_id(archetype).unwrap(),
                accessory
            );
            assert_eq!(mascot_character_model(archetype).unwrap(), mascot);
            assert_eq!(mascot_weapon_model(archetype).unwrap(), weapon);
        }
        assert!((0_i8..=12).all(|archetype| mascot_weapon_model(archetype).unwrap().is_some()));
    }

    #[test]
    fn special_character_weapons_preserve_the_mascot_object_switch() {
        for object_index in [49, 50, 51, 52, 54, 57, 58, 59, 60] {
            assert_eq!(mascot_special_character_weapon(object_index).unwrap(), None);
        }
        for (object_index, weapon) in [
            (53, "weap_groza.mbac"),
            (55, "weap_groza.mbac"),
            (56, "weap_l85.mbac"),
        ] {
            assert_eq!(
                mascot_special_character_weapon(object_index).unwrap(),
                Some(weapon)
            );
        }
        // The reported L6 divergence is intentional source behavior: M3G
        // reads accessory node 22, while Mascot's object-52 case has no gun.
        assert_eq!(special_character_accessory_user_id(22).unwrap(), Some(22));
        assert_eq!(mascot_special_character_weapon(52).unwrap(), None);
    }

    #[test]
    fn level_object_sets_are_build_aware_and_safe_profile_removes_asset_urls() {
        let occurrences = vec![
            OccurrenceRecord {
                build_id: 1,
                archive: "low.jar".to_owned(),
                lineage: "m3g".to_owned(),
                path: "l0".to_owned(),
                compressed_size: 0,
                crc32: 0,
            },
            OccurrenceRecord {
                build_id: 2,
                archive: "high.jar".to_owned(),
                lineage: "m3g".to_owned(),
                path: "l0".to_owned(),
                compressed_size: 0,
                crc32: 0,
            },
        ];
        let resource = |sha256: &str| BuildResource {
            sha256: sha256.to_owned(),
            kind: "custom/z1".to_owned(),
            width: None,
            height: None,
            data: Vec::new(),
            material_texture_names: Vec::new(),
        };
        let resources_by_build = HashMap::from([
            (
                1,
                HashMap::from([("stone1_00.z1".to_owned(), resource("low-model"))]),
            ),
            (
                2,
                HashMap::from([("stone1_00.z1".to_owned(), resource("high-model"))]),
            ),
        ]);
        let registry = BuildObjectRegistry {
            path: "objects".to_owned(),
            sha256: "registry".to_owned(),
            data: include_bytes!("../../../crates/stalker-formats/tests/fixtures/objects").to_vec(),
        };
        let registries_by_build = HashMap::from([(1, registry.clone()), (2, registry)]);

        let (full, _) = level_object_sets(
            &occurrences,
            &resources_by_build,
            &registries_by_build,
            ExportProfile::Full,
            include_bytes!("../../../crates/stalker-formats/tests/fixtures/l0"),
        )
        .unwrap();
        assert_eq!(full.len(), 2);
        assert!(full
            .iter()
            .all(|set| set.runtime_profile == stalker_scene::LevelRuntimeProfile::M3g));
        assert!(full.iter().all(|set| set.placement_url.is_none()));
        // Object 25 (Stone1_00.z1) is one l0 actually places, which is what
        // makes the differing resolution split the sets.
        assert_eq!(
            full[0].objects[25].model.sha256.as_deref(),
            Some("low-model")
        );
        assert_eq!(
            full[0].objects[25].model.asset_url.as_deref(),
            Some("generated/blobs/low-model")
        );
        assert_eq!(
            full[1].objects[25].model.sha256.as_deref(),
            Some("high-model")
        );

        let (safe, _) = level_object_sets(
            &occurrences,
            &resources_by_build,
            &registries_by_build,
            ExportProfile::Safe,
            include_bytes!("../../../crates/stalker-formats/tests/fixtures/l0"),
        )
        .unwrap();
        assert_eq!(safe.len(), 2);
        assert!(safe.iter().all(|set| set.placement_url.is_none()));
        assert!(safe.iter().all(|set| set.objects.iter().all(|object| {
            object.model.asset_url.is_none()
                && object.texture.asset_url.is_none()
                && object
                    .material_textures
                    .iter()
                    .all(|texture| texture.url.is_none())
                && object.character_components.iter().all(|component| {
                    component.model.asset_url.is_none()
                        && component
                            .texture_override
                            .as_ref()
                            .is_none_or(|texture| texture.asset_url.is_none())
                        && component
                            .material_textures
                            .iter()
                            .all(|texture| texture.url.is_none())
                })
        })));
        assert!(safe
            .iter()
            .all(|set| set.enemy_archetypes.iter().all(|archetype| {
                archetype.components.iter().all(|component| {
                    component.model.asset_url.is_none()
                        && component
                            .texture_override
                            .as_ref()
                            .is_none_or(|texture| texture.asset_url.is_none())
                        && component
                            .material_textures
                            .iter()
                            .all(|texture| texture.url.is_none())
                })
            })));
        assert_eq!(
            safe[0].objects[25].model.sha256.as_deref(),
            Some("low-model")
        );
    }

    /// A level's enemies are skinned by the build's own enemy-skin tier.
    ///
    /// The twelve builds in `enemy-skins.toml`'s `enemy-skins-single` tier
    /// package `pstalker.png` alone, and the original draws every enemy with
    /// it. Binding the four-faction table there names `pbandit.png`, which is
    /// not in the archive, and the model renders black. The standalone
    /// character exhibit already derived the tier from the payload; the level
    /// path did not, and now reads the same `EnemySkinTier` owner.
    #[test]
    fn a_single_skin_build_binds_its_own_skin_for_every_level_enemy() {
        let occurrences = vec![
            OccurrenceRecord {
                build_id: 1,
                archive: "nokia-6111_ru.jar".to_owned(),
                lineage: "m3g".to_owned(),
                path: "l0".to_owned(),
                compressed_size: 0,
                crc32: 0,
            },
            OccurrenceRecord {
                build_id: 2,
                archive: "nokia-n70_ru.jar".to_owned(),
                lineage: "m3g".to_owned(),
                path: "l0".to_owned(),
                compressed_size: 0,
                crc32: 0,
            },
        ];
        let image = |sha256: &str| BuildResource {
            sha256: sha256.to_owned(),
            kind: "image/png".to_owned(),
            width: None,
            height: None,
            data: Vec::new(),
            material_texture_names: Vec::new(),
        };
        let model = BuildResource {
            sha256: "room".to_owned(),
            kind: "custom/z1".to_owned(),
            width: None,
            height: None,
            data: Vec::new(),
            material_texture_names: Vec::new(),
        };
        let mut single = HashMap::from([
            ("room1_00.z1".to_owned(), model.clone()),
            ("pstalker.png".to_owned(), image("stalker-skin")),
        ]);
        let mut four_faction = single.clone();
        for (name, sha256) in [
            ("pbandit.png", "bandit-skin"),
            ("pkiller.png", "killer-skin"),
            ("psoldier.png", "soldier-skin"),
        ] {
            four_faction.insert(name.to_owned(), image(sha256));
        }
        single.insert("pers.m3g".to_owned(), model.clone());
        four_faction.insert("pers.m3g".to_owned(), model);
        let resources_by_build = HashMap::from([(1, single), (2, four_faction)]);
        let registry = BuildObjectRegistry {
            path: "objects".to_owned(),
            sha256: "registry".to_owned(),
            data: include_bytes!("../../../crates/stalker-formats/tests/fixtures/objects").to_vec(),
        };
        let registries_by_build = HashMap::from([(1, registry.clone()), (2, registry)]);
        let (sets, _) = level_object_sets(
            &occurrences,
            &resources_by_build,
            &registries_by_build,
            ExportProfile::Full,
            include_bytes!("../../../crates/stalker-formats/tests/fixtures/l0"),
        )
        .unwrap();
        // The tier now separates the two builds; a tier-blind exporter would
        // have collapsed them into one set with identical archetypes.
        assert_eq!(sets.len(), 2);

        let skins = |set: &LevelObjectSet| {
            set.enemy_archetypes
                .iter()
                .map(|archetype| {
                    archetype
                        .components
                        .iter()
                        .find(|component| component.role == CharacterComponentRole::Body)
                        .and_then(|component| component.texture_override.as_ref())
                        .map(|texture| texture.name.clone())
                        .expect("every M3G enemy binds a body skin")
                })
                .collect::<Vec<_>>()
        };
        let single_skins = skins(&sets[0]);
        assert_eq!(
            single_skins.len(),
            stalker_present::ENEMY_ARCHETYPE_COUNT as usize
        );
        assert!(
            single_skins.iter().all(|name| name == "pstalker.png"),
            "a single-skin build must dress every variant in what it packages: {single_skins:?}"
        );
        // Every bound skin is actually in that build's archive, which is the
        // property whose absence turned the bandit black.
        assert!(sets[0].enemy_archetypes.iter().all(|archetype| {
            archetype.components.iter().all(|component| {
                component
                    .texture_override
                    .as_ref()
                    .is_none_or(|texture| texture.sha256.is_some())
            })
        }));

        // The four-faction build is unchanged: still the recovered table.
        let four_faction_skins = skins(&sets[1]);
        assert_eq!(
            four_faction_skins,
            (0..stalker_present::ENEMY_ARCHETYPE_COUNT)
                .map(
                    |archetype| stalker_present::enemy_body_texture_name(archetype)
                        .unwrap()
                        .to_owned()
                )
                .collect::<Vec<_>>()
        );
        assert!(four_faction_skins.iter().any(|name| name == "pbandit.png"));

        // Enemies are not the only characters wearing a faction skin, and the
        // other kind escaped the tier entirely. A type-4 interactive character
        // takes its skin from the shared object registry, which is
        // byte-identical across the lineage and names `pbandit.png`,
        // `pkiller.png` and `psoldier.png` -- none of which a single-skin
        // build packages. `nokia-6230i_cz.jar` compiled that lookup away: its
        // `applyInteractiveCharacterTexture` binds the literal
        // `"pstalker.png"` and `loadInteractiveCharacterModel` no longer even
        // passes it an object id.
        let character_skins = |set: &LevelObjectSet| {
            set.objects
                .iter()
                .filter(|object| {
                    stalker_scene::LevelObjectType::from_raw(object.object_type)
                        == stalker_scene::LevelObjectType::Character
                })
                .filter_map(|object| {
                    object
                        .character_components
                        .iter()
                        .find(|component| component.role == CharacterComponentRole::Body)
                        .and_then(|component| component.texture_override.as_ref())
                        .map(|texture| (texture.name.clone(), texture.sha256.is_some()))
                })
                .collect::<Vec<_>>()
        };
        let single_characters = character_skins(&sets[0]);
        assert!(
            single_characters.len() >= 6,
            "the recovered registry places type-4 characters: {single_characters:?}"
        );
        assert!(
            single_characters
                .iter()
                .all(|(name, resolved)| name == "pstalker.png" && *resolved),
            "a single-skin build dresses its interactive characters in the skin \
             it packages, and that skin must resolve: {single_characters:?}"
        );
        // ...and the four-faction build still wears the registry's own names,
        // so this is a substitution rather than a flattening of the lineage.
        let four_faction_characters = character_skins(&sets[1]);
        assert_eq!(four_faction_characters.len(), single_characters.len());
        assert!(
            four_faction_characters
                .iter()
                .all(|(_, resolved)| *resolved),
            "the four-faction build packages every registry skin: {four_faction_characters:?}"
        );
        let registry_names = four_faction_characters
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<std::collections::BTreeSet<_>>();
        assert!(
            registry_names.len() > 1 && registry_names.contains("psoldier.png"),
            "the registry names more than one faction skin: {registry_names:?}"
        );
    }

    /// A `.z1` model must publish the texture *its own materials* name, not an
    /// empty list.
    ///
    /// `build_material_texture_names` had no `custom/z1` arm, so every z1 fell
    /// through to `_ => Ok(Vec::new())`. The composer binds material images
    /// positionally, so an empty list silently became the opaque-white pixel
    /// for all 63 recovered z1 models. Driving the real fixture through the
    /// real function is the only way to catch it: the older level test
    /// hand-builds `material_texture_names: Vec::new()` and therefore bakes
    /// the defect into its own input.
    #[test]
    fn a_z1_model_publishes_its_own_material_texture_names() {
        let z1 = include_bytes!("../../../crates/stalker-formats/tests/fixtures/Asphalt1_00.z1")
            .to_vec();
        let names = build_material_texture_names("custom/z1", "Asphalt1_00.z1", &z1).unwrap();
        assert_eq!(names, vec!["texobj2.png".to_owned()]);
        // The named image really is a sibling resource in the same build, so
        // the reference below can resolve; a name that resolved to nothing
        // would be just as white as no name at all.
        assert_eq!(
            stalker_scene::from_z1(&z1).unwrap().materials.len(),
            names.len(),
            "one name per material, in material order"
        );
    }

    /// The level assembly must bind a real image for an instance whose
    /// registry record carries **no** texture override.
    ///
    /// Registry entry 0 is `Room1_00.z1` with `texture = "none"`, which is the
    /// shape 1,120 of the 1,450 placed instances have. Overridden records
    /// (trees, sprites, characters) kept working throughout and are what
    /// disguised the defect, so this asserts the no-override path end to end:
    /// a material texture reference with a resolvable sha256 and asset URL.
    #[test]
    fn a_level_object_without_a_texture_override_still_binds_its_material_image() {
        let occurrences = vec![OccurrenceRecord {
            build_id: 1,
            archive: "n70.jar".to_owned(),
            lineage: "m3g".to_owned(),
            path: "l0".to_owned(),
            compressed_size: 0,
            crc32: 0,
        }];
        // Derived from real z1 bytes through the real ingest function, so this
        // test fails if the `custom/z1` arm is ever dropped again. (The only
        // z1 fixture in the tree is Asphalt1_00; it stands in for the room
        // model here, and like every recovered z1 it names its own texture.)
        let z1 = include_bytes!("../../../crates/stalker-formats/tests/fixtures/Asphalt1_00.z1")
            .to_vec();
        let model = BuildResource {
            sha256: "room-model".to_owned(),
            kind: "custom/z1".to_owned(),
            width: None,
            height: None,
            data: z1.clone(),
            material_texture_names: build_material_texture_names("custom/z1", "Room1_00.z1", &z1)
                .unwrap(),
        };
        let texture = BuildResource {
            sha256: "texobj2-image".to_owned(),
            kind: "image/png".to_owned(),
            width: Some(64),
            height: Some(64),
            data: Vec::new(),
            material_texture_names: Vec::new(),
        };
        let resources_by_build = HashMap::from([(
            1,
            HashMap::from([
                ("room1_00.z1".to_owned(), model),
                ("texobj2.png".to_owned(), texture),
            ]),
        )]);
        let registries_by_build = HashMap::from([(
            1,
            BuildObjectRegistry {
                path: "objects".to_owned(),
                sha256: "registry".to_owned(),
                data: include_bytes!("../../../crates/stalker-formats/tests/fixtures/objects")
                    .to_vec(),
            },
        )]);

        let (full, _) = level_object_sets(
            &occurrences,
            &resources_by_build,
            &registries_by_build,
            ExportProfile::Full,
            include_bytes!("../../../crates/stalker-formats/tests/fixtures/l0"),
        )
        .unwrap();
        let room = &full[0].objects[0];
        assert_eq!(room.model.name, "Room1_00.z1");
        assert_eq!(
            room.texture.sha256, None,
            "this record declares no override -- that is the case under test"
        );
        assert_eq!(room.material_textures.len(), 1);
        let material = &room.material_textures[0];
        assert_eq!(material.material_index, 0);
        assert_eq!(material.name, "texobj2.png");
        assert_eq!(
            material.sha256.as_deref(),
            Some("texobj2-image"),
            "the model's own material texture must resolve to a real image"
        );
        assert_eq!(
            material.url.as_deref(),
            Some("generated/blobs/texobj2-image"),
            "and the browser must be given a URL to fetch it from"
        );
        assert_eq!((material.width, material.height), (Some(64), Some(64)));

        // The safe profile still must not leak the asset URL.
        let (safe, _) = level_object_sets(
            &occurrences,
            &resources_by_build,
            &registries_by_build,
            ExportProfile::Safe,
            include_bytes!("../../../crates/stalker-formats/tests/fixtures/l0"),
        )
        .unwrap();
        assert!(safe[0].objects[0].material_textures[0].url.is_none());
    }
}
