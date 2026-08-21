export type ExportProfile = "full" | "safe";
export type RenderStatus = "rendered" | "partial" | "metadata_only";

export interface CatalogV1 {
  schema_version: 1;
  profile: ExportProfile;
  builds: BuildRecord[];
  resources: ResourceRecord[];
  counts: {
    builds: number;
    resources: number;
    occurrences: number;
  };
}

export interface BuildRecord {
  archive: string;
  sha256: string;
  size: number;
  lineage: string;
  class_count: number;
  manifest: Record<string, string> | null;
  /** The build's own META-INF/MANIFEST.MF payload, presented on its page. */
  manifest_sha256: string | null;
  manifest_url: string | null;
  resource_count: number;
}

export interface OccurrenceRecord {
  archive: string;
  lineage: string;
  path: string;
  compressed_size: number;
  crc32: number;
}

export interface DerivedAsset {
  id: string;
  label: string;
  kind: string;
  url: string;
  width: number | null;
  height: number | null;
}

export interface TextureReference {
  material_index: number;
  name: string;
  sha256: string | null;
  url: string | null;
  width: number | null;
  height: number | null;
}

export interface TextureSet {
  id: string;
  archives: string[];
  textures: TextureReference[];
}

/** One distinct enemy rendering a build can compose from the shared character model. */
export interface CharacterArchetypeOption {
  archetype: number;
  faction: string;
  texture_name: string;
  weapon_user_id: number;
  weapon_slot: number;
  weapon_name: string;
  textures: TextureReference[];
}

/** One rectangle a build's `d` sprite table crops from an image. */
export interface SpriteCrop {
  sprite: number;
  x: number;
  y: number;
  width: number;
  height: number;
  transform: number;
  composites: number[];
}

/** A uniformly scaled repetition of one run of crops. */
export interface SpriteScaleTier {
  scale: number;
  first_sprite: number;
  crop_count: number;
}

/** What one build's `d` pack says about one image. */
export interface SpriteAtlasSet {
  id: string;
  archives: string[];
  image_slot: number;
  pack_sha256: string;
  role: "panel-atlas" | "sprite-sheet" | "single-sprite" | "unreferenced";
  crops: SpriteCrop[];
  direct_crop_count: number;
  scale_tiers: SpriteScaleTier[];
}

/**
 * The recovered animation of an image the levels place as a camera-facing
 * scaled sprite: `World.updateAnimatedScenery`'s own `setCrop` rectangles and
 * the rate it visits them at. Absent on images no level animates.
 */
export interface SpriteAnimation {
  /** `[x, y, width, height]` in source pixels, in runtime visit order. */
  frames: [number, number, number, number][];
  frame_duration_ms: number;
  loop_duration_ms: number;
}

/**
 * One selectable pose clock of the shared character clip, and the window it
 * covers: the five recovered movement stances, plus the death fall.
 */
export interface CharacterStance {
  stance: number;
  window_start_ms: number;
  window_end_ms: number;
  kind: "movement" | "death";
}

/** The enemy skins a group of builds packages, and what they can compose. */
export interface CharacterSkinSet {
  id: string;
  archives: string[];
  tier: "four-faction" | "single";
  body_user_ids: number[];
  clip_duration_ms: number;
  movement_cycle_ms: number;
  stances: CharacterStance[];
  archetypes: CharacterArchetypeOption[];
}

/** What the recovered level registries and level records do with one node. */
export interface M3gNodeUsage {
  /** `/objects` definitions whose `flags` byte selects this node. */
  registry_indices: number[];
  /** `ObjectRegistryType`: 2 `M3G_LIGHT`, 3 `M3G_MESH`; null when undeclared. */
  object_type: number | null;
  instance_count: number;
  section_count: number;
  level_count: number;
  levels: Array<{ level: string; sections: number[]; instance_count: number }>;
  /** Builds whose registry declares it. A declaration is not a placement. */
  archives: string[];
  /**
   * Registry entries the level records put in the same rooms as this node.
   * Co-placement is an observation about rooms, not a proven per-object bind.
   */
  companions: Array<{
    registry_index: number;
    name: string;
    object_type: number;
    sections_shared: number;
    sections_total: number;
  }>;
}

/** The JSR-184 light one addressable node carries, as shipped. */
export interface M3gLightSummary {
  mode: number;
  mode_name: "ambient" | "directional" | "omni" | "spot" | "unknown";
  color: [number, number, number];
  intensity: number;
  /** Constant, linear, and quadratic terms, in that order. */
  attenuation: [number, number, number];
  spot_angle_degrees: number;
  spot_exponent: number;
  animated_properties: string[];
}

/**
 * One addressable node of an M3G container. The file is a palette:
 * `World.loadLocation` duplicates the single `World.find(userID)` result a
 * level record names and discards the rest, so the museum shows one entry at
 * a time rather than the whole file.
 */
export interface M3gNodeSummary {
  user_id: number;
  kind: "mesh" | "light";
  role: string | null;
  drawn: boolean;
  vertex_count: number;
  triangle_count: number;
  /** Extent swept by the node's own animation; the bind pose when static. */
  size: [number, number, number] | null;
  texture: string | null;
  light: M3gLightSummary | null;
  usage: M3gNodeUsage;
}

export interface LevelResourceReference {
  name: string;
  sha256: string | null;
  kind: string | null;
  asset_url: string | null;
}

export type CharacterComponentRole = "body" | "weapon_or_accessory" | "muzzle_flash";

export interface CharacterComponentReference {
  role: CharacterComponentRole;
  model: LevelResourceReference;
  texture_override: LevelResourceReference | null;
  material_textures: TextureReference[];
  source_user_ids: number[];
  texture_override_user_ids: number[];
  animation_time_ms: number;
  initially_visible: boolean;
}

export interface EnemyArchetypeReference {
  archetype: number;
  components: CharacterComponentReference[];
}

export interface LevelObjectReference {
  index: number;
  object_type: number;
  subtype: number;
  model: LevelResourceReference;
  texture: LevelResourceReference;
  material_textures: TextureReference[];
  render_mode: number;
  flags: number;
  scale: number;
  character_components: CharacterComponentReference[];
}

export interface LevelObjectSet {
  id: string;
  runtime_profile: "m3g" | "mascot";
  /** The build's `objects` registry, which bound these placements. */
  registry_name: string;
  registry_sha256: string;
  registry_url: string | null;
  archives: string[];
  objects: LevelObjectReference[];
  enemy_archetypes: EnemyArchetypeReference[];
  placement_url: string | null;
}

/** The Mascot MTRA table the recovered runtime binds to one model. */
export interface AnimationTrackReference {
  name: string;
  sha256: string;
  blob_url: string | null;
  bone_count: number;
  frame_counts: number[];
  drives_bones: boolean;
}

export interface M3gAnalysis {
  format: "m3g";
  major_version: number;
  minor_version: number;
  authoring_field: string;
  approximate_content_size: number;
  external_references: string[];
  sections: Array<{
    file_offset: number;
    compression: "uncompressed" | "zlib";
    compressed_bytes: number;
    uncompressed_bytes: number;
    object_count: number;
  }>;
  object_count: number;
  animation_track_count: number;
  animation_duration_ms: number | null;
  animated_mesh_count: number;
  skinned_mesh_count: number;
  object_types: Array<{
    type_id: number;
    name: string;
    count: number;
  }>;
}

export interface MascotMbacAnalysis {
  format: "mascot_mbac";
  version: number;
  vertex_format: number;
  normal_format: number;
  polygon_format: number;
  bone_format: number;
  vertex_count: number;
  textured_polygon_count: number;
  colored_polygon_count: number;
  bone_count: number;
  texture_count: number;
  pattern_count: number;
  material_flags: number[];
}

export interface DataPackFontSummary {
  glyph_count: number;
  height: number;
  fallback_width: number;
  spacing: number;
}

export interface DataPackImageSlotSummary {
  slot: number;
  crop_count: number;
}

export interface DataPackAnalysis {
  format: "data_pack";
  fonts: DataPackFontSummary[];
  text_entry_count: number;
  text_glyph_count: number;
  sprite_count: number;
  composite_count: number;
  composite_part_count: number;
  image_slots: DataPackImageSlotSummary[];
}

export interface MascotMtraAnalysis {
  format: "mascot_mtra";
  version: number;
  bone_count: number;
  action_count: number;
  frame_counts: number[];
  transform_type_counts: number[];
  dynamic_pattern_count: number;
}

export interface SmafAnalysis {
  format: "smaf";
  contents_class: number | null;
  contents_type: number | null;
  code_type: number | null;
  tags: Array<{
    tag: string;
    value: string;
  }>;
  tracks: Array<{
    number: number;
    format_type: number;
    sequence_type: number;
    duration_time_base_ms: number | null;
    gate_time_base_ms: number | null;
    channel_status: number[];
    subchunks: string[];
    event_count: number;
    note_count: number;
    setup_system_exclusive_count: number;
    duration_ms: number | null;
  }>;
  event_count: number;
  note_count: number;
  setup_system_exclusive_count: number;
  duration_ms: number | null;
  trailer_hex: string;
  approximation_notice: string;
}

export interface LevelAnalysis {
  format: "level";
  version: number;
  initial_section_index: number | null;
  initial_viewpoint_index: number | null;
  section_count: number;
  viewpoint_count: number;
  transition_path_count: number;
  scenery_count: number;
  light_count: number;
  oriented_prop_count: number;
  interactive_count: number;
  enemy_count: number;
  object_definition_count: number;
  referenced_object_count: number;
  unresolved_object_index_count: number;
  object_usages: Array<{
    index: number;
    instance_count: number;
  }>;
  bounds: {
    minimum: [number, number, number];
    maximum: [number, number, number];
  };
  sections: Array<{
    index: number;
    viewpoint_count: number;
    transition_path_count: number;
    scenery_count: number;
    light_count: number;
    oriented_prop_count: number;
    interactive_count: number;
    enemy_count: number;
    index_count: number;
    has_link: boolean;
  }>;
}

export type FormatAnalysis = M3gAnalysis | MascotMbacAnalysis | MascotMtraAnalysis | SmafAnalysis | LevelAnalysis | DataPackAnalysis;

export interface ResourceRecord {
  sha256: string;
  /** Decoded RGBA identity for PNG shelf deduplication; source identity stays `sha256`. */
  pixel_sha256: string | null;
  /** Same logical placed object expressed as Z1 or Mascot MBAC geometry. */
  model_version_family?: string;
  size: number;
  kind: string;
  extension: string;
  width: number | null;
  height: number | null;
  render_status: RenderStatus;
  blob_url: string | null;
  preview_url: string | null;
  derivatives: DerivedAsset[];
  texture_sets: TextureSet[];
  character_skin_sets: CharacterSkinSet[];
  sprite_atlas_sets: SpriteAtlasSet[];
  sprite_animation?: SpriteAnimation | null;
  model_nodes: M3gNodeSummary[];
  level_object_sets: LevelObjectSet[];
  animation_track: AnimationTrackReference | null;
  analysis: FormatAnalysis | null;
  occurrences: OccurrenceRecord[];
}
