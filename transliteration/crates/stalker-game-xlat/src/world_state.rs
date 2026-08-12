//! `World`'s static state, transliterated from
//! `java/src/main/java/defpackage/World.java`
//! (original `ah.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! Every one of the 145 static fields `World` declares is here, in declaration
//! order, with the type taken from the Java declaration rather than inferred
//! from the name: `byte[]` is `Vec<i8>`, `short[][]` is `Vec<Vec<i16>>`,
//! `float[][][]` is `Vec<Vec<Vec<f32>>>`, a reference is `Option<ObjectRef>`.
//! [`World::default`] is the class initialiser: the textual field initialisers
//! at `World.java:477-484` followed by the `static { }` block at
//! `World.java:2525`, in that order, because that is the order the JVM runs
//! them. Fields the class initialiser never assigns keep the JVM's zero
//! default, which is why they are written out explicitly below rather than
//! being folded into a `#[derive(Default)]`.
//!
//! The methods that drive this state live in [`crate::world_mode`]; the
//! per-frame gameplay updates live in [`crate::world_updates`].

use crate::dump::Dump;
use crate::level_limits as limits;
use crate::render_quality::MIN_FPS_FOR_WEAPON_RECOIL;
use crate::world_mode::{Effect, WorldMode};
use stalker_me::m3g::{NodeId, NodeKind, Scene, Transform};

/// A live JSR-184 / LCDUI object reference held by a `World` field.
///
/// `OracleDump.encode` renders every non-array, non-`String` reference as the
/// sentinel `<ref>` precisely because object identity is not comparable across
/// implementations, so the only property the oracle can compare -- and the only
/// one the recovered code ever branches on -- is nullness. `null` is `None`,
/// exactly as `docs/TRANSLITERATION.md` requires.
///
/// Used for the `Graphics3D` singleton. The scratch `Transform` carries its
/// real matrix because `getTransformTo` can return false and leave that object
/// unchanged; reducing it to nullness loses behavior. Every field that holds a
/// `Node` subclass carries a real [`NodeId`] into [`World::scene`] instead, so
/// `sceneWorld.removeChild(x)` has an observable effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectRef;

/// The node index `World`'s class initialiser gives
/// `new javax.microedition.m3g.World()`.
///
/// The scene arena is created empty and the scene world is the first node put
/// in it, so its handle is fixed. `World::default` records the handle without
/// having to thread the arena through the class initialiser.
pub const SCENE_WORLD_NODE: NodeId = NodeId(0);

/// The `World` class's static state.
///
/// Java statics become fields on one struct and Java methods become free
/// functions taking `&mut World`, per `docs/TRANSLITERATION.md`.
#[derive(Debug, Clone, PartialEq)]
pub struct World {
    pub current_location_id: i32,
    pub selected_map_location_id: i32,
    pub simulation_paused: bool,
    pub graphics3d: Option<ObjectRef>,
    pub active_camera: Option<NodeId>,
    pub camera_position: Vec<f32>,
    pub saved_camera_position: Vec<f32>,
    pub enemy_motion_start_positions: Vec<Vec<f32>>,
    pub enemy_current_positions: Vec<Vec<f32>>,
    pub aim_yaw_degrees: f32,
    pub aim_pitch_degrees: f32,
    pub world_mode: WorldMode,
    /// The original field descriptor is primitive `short`, so the JVM gives
    /// it serialized code `0` (`LOAD_LOCATION`) before the class initializer.
    /// It is never nullable even though the named Java reconstruction uses an
    /// enum reference and therefore needs an explicit equivalent initializer.
    pub previous_world_mode: WorldMode,
    pub sublevel_transition_started_at_millis: i32,
    pub scenery_instance_records: Vec<Vec<Vec<f32>>>,
    pub light_instance_records: Vec<Vec<Vec<f32>>>,
    pub oriented_prop_records: Vec<Vec<Vec<f32>>>,
    pub enemy_spawn_records: Vec<Vec<Vec<f32>>>,
    pub section_headers: Vec<Vec<f32>>,
    pub viewpoint_records: Vec<Vec<Vec<f32>>>,
    pub transition_path_records: Vec<Vec<Vec<f32>>>,
    pub interactive_records: Vec<Vec<Vec<f32>>>,
    pub sublevel_clear_reward_item_ids: Vec<Vec<i16>>,
    pub section_link_target_or_radiation_class: Vec<i8>,
    pub section_link_kind: Vec<i8>,
    pub viewpoint_required_item_ids: Vec<Vec<i16>>,
    pub sublevel_count: i8,
    pub current_sublevel_id: i8,
    pub next_sublevel_id: i8,
    pub map_travel_origin_sublevel_id: i8,
    pub sublevel_cleared_by_location: Vec<Vec<bool>>,
    pub current_connection_index: i8,
    pub transition_start_viewpoint_index: i8,
    pub transition_path_endpoint_code: i8,
    pub object_types: Vec<i8>,
    pub object_subtypes: Vec<i8>,
    pub object_model_paths: Vec<Option<String>>,
    pub object_texture_paths: Vec<Option<String>>,
    pub object_render_modes: Vec<i8>,
    pub object_flags: Vec<i8>,
    pub object_scales: Vec<f32>,
    pub character_attachment_node_ids: Vec<i8>,
    pub character_initial_animation_time_units: Vec<i8>,
    pub transition_control_x: f32,
    pub transition_control_z: f32,
    pub transition_first_leg_duration_millis: i32,
    pub transition_second_leg_duration_millis: i32,
    pub viewpoint_destinations: Vec<Vec<Vec<i8>>>,
    pub scratch_scale_vector: Vec<f32>,
    pub renderer_cold_start: bool,
    pub opening_narrative_pending: bool,
    pub scenery_mesh_models: Vec<Option<NodeId>>,
    pub oriented_prop_models: Vec<Option<NodeId>>,
    pub interactive_mesh_models: Vec<Option<NodeId>>,
    pub light_nodes: Vec<Option<NodeId>>,
    pub scenery_sprite_models: Vec<Option<NodeId>>,
    pub enemy_target_marker_sprite: Option<NodeId>,
    pub muzzle_flash_sprite: Option<NodeId>,
    pub scratch_mesh: Option<NodeId>,
    pub scratch_light: Option<NodeId>,
    pub transient_loaded_world: Option<NodeId>,
    pub interactive_model_groups: Vec<Option<NodeId>>,
    pub enemy_model_groups: Vec<Option<NodeId>>,
    pub third_person_player_group: Option<NodeId>,
    pub enemy_model_loading_active: bool,
    pub character_template_world: Option<NodeId>,
    pub viewpoint_count_by_sublevel: Vec<i8>,
    pub transition_path_count_by_sublevel: Vec<i8>,
    pub scenery_count_by_sublevel: Vec<i8>,
    pub light_count_by_sublevel: Vec<i8>,
    pub oriented_prop_count_by_sublevel: Vec<i8>,
    pub enemy_count_by_sublevel: Vec<i8>,
    pub interactive_count_by_sublevel: Vec<i8>,
    pub clear_reward_count_by_sublevel: Vec<i8>,
    pub animated_scenery_sprite_flags: Vec<bool>,
    pub objects_loaded: bool,
    pub loaded_scenery_object_ids: Vec<i8>,
    pub loaded_oriented_prop_object_ids: Vec<i8>,
    pub loaded_interactive_object_ids: Vec<i8>,
    pub base_camera_yaw_degrees: i32,
    pub ambient_light: Option<NodeId>,
    pub background_color: i32,
    pub animated_light_index: i8,
    pub connection_needs_no_item: Vec<bool>,
    pub connection_yaw_degrees: Vec<f32>,
    pub connection_max_pitch_degrees: Vec<f32>,
    pub connection_min_pitch_degrees: Vec<f32>,
    pub enemy_yaw_degrees: Vec<f32>,
    pub enemy_max_pitch_degrees: Vec<f32>,
    pub enemy_min_pitch_degrees: Vec<f32>,
    pub interactive_yaw_degrees: Vec<f32>,
    pub interactive_max_pitch_degrees: Vec<f32>,
    pub interactive_min_pitch_degrees: Vec<f32>,
    pub enemy_aim_uses_low_target: bool,
    pub connection_inside_aim_bounds: Vec<bool>,
    pub enemy_inside_aim_bounds: Vec<bool>,
    pub interactive_inside_aim_bounds: Vec<bool>,
    pub radiation_damage_active: bool,
    pub nearby_sublevel_connection_index: i8,
    pub aimed_enemy_index: i8,
    pub nearby_dialogue_trigger_index: i8,
    pub last_radiation_tick_millis: i32,
    pub aim_snap_started_at_millis: i32,
    pub aim_snap_start_yaw_degrees: f32,
    pub aim_snap_start_pitch_degrees: f32,
    pub aim_snap_active: bool,
    pub transition_start_yaw_degrees: f32,
    pub transition_end_yaw_degrees: f32,
    pub third_person_transition_active: bool,
    pub third_person_transition_by_location: Vec<i8>,
    /// `timedWorldModeDeadlineMillis` is an **`int`**, assigned from a `long`
    /// simulation clock, so the truncation is part of the behaviour.
    pub timed_world_mode_deadline_millis: i32,
    pub ending_cutscene_started_at_millis: i32,
    pub ending_second_phase_started_at_millis: i32,
    pub ending_cutscene_second_phase: bool,
    pub source_viewpoint_index: i8,
    pub viewport_width: i32,
    pub viewport_height: i32,
    pub elapsed_real_time_millis: i64,
    pub simulation_time_millis: i64,
    pub last_wall_clock_millis: i64,
    pub frame_delta_millis: i32,
    pub weapon_recoil_started_at_millis: i32,
    pub weapon_recoil_active: bool,
    pub scratch_transform: Option<Transform>,
    pub scratch_transform_matrix: Vec<f32>,
    pub target_lock_icon_visible: bool,
    pub dying_enemy_index: i8,
    pub enemy_damage_window_active: bool,
    pub enemy_movement_cycle_ends_at_millis: Vec<i32>,
    pub enemy_death_animation_ends_at_millis: Vec<i32>,
    pub enemy_movement_cycle_millis: i32,
    pub enemy_movement_direction: Vec<i8>,
    pub active_enemy_index: i8,
    pub single_enemy_remaining: bool,
    pub animated_sprite_frame_width: Vec<i32>,
    pub animated_sprite_frame_height: Vec<i32>,
    pub enemy_defeated_by_sublevel: Vec<Vec<bool>>,
    pub defeated_enemy_count: i8,
    pub enemy_visible_at_current_viewpoint: Vec<bool>,
    pub visible_undefeated_enemy_count: i8,
    pub world_unloaded: bool,
    pub location_closed: Vec<bool>,
    pub location_unlocked: Vec<bool>,
    pub location_repeatable: Vec<bool>,
    pub scene_world: Option<NodeId>,

    /// Side effects whose callees need a loaded level, recorded rather than
    /// executed. See [`Effect`].
    pub effects: Vec<Effect>,
    /// The live JSR-184 node arena every `Option<NodeId>` above indexes.
    ///
    /// Not a `World` field -- JSR-184 has no arena, Java has a heap. It is held
    /// here rather than beside `World` so that `sceneWorld.removeChild(x)` can
    /// stay a statement inside a method that already borrows `World`, which is
    /// the shape the recovered code has.
    pub scene: Scene,
}

fn filled<T: Clone>(length: usize, value: T) -> Vec<T> {
    std::iter::repeat(value).take(length).collect()
}

fn matrix<T: Clone>(rows: usize, columns: usize, value: T) -> Vec<Vec<T>> {
    (0..rows).map(|_| filled(columns, value.clone())).collect()
}

fn table(sections: usize, rows: usize, columns: usize) -> Vec<Vec<Vec<f32>>> {
    (0..sections).map(|_| matrix(rows, columns, 0.0)).collect()
}

fn byte_table(sections: usize, rows: usize, columns: usize) -> Vec<Vec<Vec<i8>>> {
    (0..sections).map(|_| matrix(rows, columns, 0)).collect()
}

impl Default for World {
    /// `World.<clinit>`: the textual field initialisers (`World.java:477-484`)
    /// then the `static { }` block (`World.java:2525`).
    fn default() -> Self {
        // World.java:484 -- `new javax.microedition.m3g.World()`. It is the
        // textual field initializer and therefore precedes the static block.
        // It is the first node in the arena, so its handle is
        // `SCENE_WORLD_NODE`.
        let mut scene = Scene::new();
        let scene_world = scene.create(NodeKind::World);
        debug_assert_eq!(scene_world, SCENE_WORLD_NODE);
        // World.java:2526 -- the static block then allocates a Transform and
        // discards it. Preserved defect: the result is never stored.
        let _discarded_transform = ObjectRef;
        Self {
            // Fields the class initialiser never assigns keep the JVM default.
            current_location_id: 0,
            selected_map_location_id: 0,
            simulation_paused: false,
            graphics3d: None,
            active_camera: None,
            camera_position: filled(limits::VECTOR3_LENGTH, 0.0),
            saved_camera_position: filled(limits::VECTOR3_LENGTH, 0.0),
            enemy_motion_start_positions: matrix(
                MIN_FPS_FOR_WEAPON_RECOIL as usize,
                limits::VECTOR3_LENGTH,
                0.0,
            ),
            enemy_current_positions: matrix(
                MIN_FPS_FOR_WEAPON_RECOIL as usize,
                limits::VECTOR3_LENGTH,
                0.0,
            ),
            aim_yaw_degrees: 0.0,
            aim_pitch_degrees: 0.0,
            world_mode: WorldMode::LoadRequested,
            previous_world_mode: WorldMode::LoadLocation,
            sublevel_transition_started_at_millis: 0,
            scenery_instance_records: table(
                limits::MAX_SECTIONS,
                limits::MAX_INSTANCES_PER_SECTION,
                limits::SCENERY_RECORD_FIELDS,
            ),
            light_instance_records: table(
                limits::MAX_SECTIONS,
                limits::MAX_INSTANCES_PER_SECTION,
                limits::LIGHT_RECORD_FIELDS,
            ),
            oriented_prop_records: table(
                limits::MAX_SECTIONS,
                limits::MAX_INSTANCES_PER_SECTION,
                limits::ORIENTED_PROP_RECORD_FIELDS,
            ),
            enemy_spawn_records: table(
                limits::MAX_SECTIONS,
                MIN_FPS_FOR_WEAPON_RECOIL as usize,
                limits::ENEMY_SPAWN_RECORD_FIELDS,
            ),
            section_headers: matrix(limits::MAX_SECTIONS, limits::SECTION_HEADER_FIELDS, 0.0),
            viewpoint_records: table(
                limits::MAX_SECTIONS,
                limits::MAX_VIEWPOINTS_PER_SECTION,
                limits::VIEWPOINT_RECORD_FIELDS,
            ),
            transition_path_records: table(
                limits::MAX_SECTIONS,
                limits::MAX_TRANSITION_PATHS_PER_SECTION,
                limits::TRANSITION_PATH_RECORD_FIELDS,
            ),
            interactive_records: table(
                limits::MAX_SECTIONS,
                limits::MAX_INTERACTIVES_PER_SECTION,
                limits::INTERACTIVE_RECORD_FIELDS,
            ),
            sublevel_clear_reward_item_ids: matrix(
                limits::MAX_SECTIONS,
                limits::MAX_CLEAR_REWARDS_PER_SECTION,
                0,
            ),
            section_link_target_or_radiation_class: filled(limits::MAX_SECTIONS, 0),
            section_link_kind: filled(limits::MAX_SECTIONS, 0),
            viewpoint_required_item_ids: matrix(
                limits::MAX_SECTIONS,
                limits::MAX_VIEWPOINTS_PER_SECTION,
                0,
            ),
            sublevel_count: 0,
            current_sublevel_id: 0,
            next_sublevel_id: 0,
            map_travel_origin_sublevel_id: 0,
            sublevel_cleared_by_location: matrix(
                limits::MAX_LOCATIONS,
                limits::MAX_SECTIONS,
                false,
            ),
            current_connection_index: 0,
            transition_start_viewpoint_index: 0,
            transition_path_endpoint_code: 0,
            object_types: filled(limits::OBJECT_REGISTRY_CAPACITY, 0),
            object_subtypes: filled(limits::OBJECT_REGISTRY_CAPACITY, 0),
            object_model_paths: filled(limits::OBJECT_REGISTRY_CAPACITY, None),
            object_texture_paths: filled(limits::OBJECT_REGISTRY_CAPACITY, None),
            object_render_modes: filled(limits::OBJECT_REGISTRY_CAPACITY, 0),
            object_flags: filled(limits::OBJECT_REGISTRY_CAPACITY, 0),
            object_scales: filled(limits::OBJECT_REGISTRY_CAPACITY, 0.0),
            character_attachment_node_ids: filled(limits::CHARACTER_SLOT_CAPACITY, 0),
            character_initial_animation_time_units: filled(limits::CHARACTER_SLOT_CAPACITY, 0),
            transition_control_x: 0.0,
            transition_control_z: 0.0,
            transition_first_leg_duration_millis: 0,
            transition_second_leg_duration_millis: 0,
            viewpoint_destinations: byte_table(
                limits::MAX_SECTIONS,
                limits::MAX_VIEWPOINTS_PER_SECTION,
                limits::VIEWPOINT_DESTINATION_FIELDS,
            ),
            scratch_scale_vector: Vec::from([1.0, 1.0, 1.0]),
            renderer_cold_start: true,
            opening_narrative_pending: false,
            scenery_mesh_models: filled(limits::MAX_INSTANCES_PER_SECTION, None),
            oriented_prop_models: filled(limits::MAX_INSTANCES_PER_SECTION, None),
            interactive_mesh_models: filled(limits::MAX_INTERACTIVES_PER_SECTION, None),
            light_nodes: filled(limits::MAX_INSTANCES_PER_SECTION, None),
            scenery_sprite_models: filled(limits::MAX_INSTANCES_PER_SECTION, None),
            enemy_target_marker_sprite: None,
            muzzle_flash_sprite: None,
            scratch_mesh: None,
            scratch_light: None,
            transient_loaded_world: None,
            interactive_model_groups: filled(limits::MAX_INTERACTIVES_PER_SECTION, None),
            enemy_model_groups: filled(MIN_FPS_FOR_WEAPON_RECOIL as usize, None),
            third_person_player_group: None,
            enemy_model_loading_active: false,
            character_template_world: None,
            viewpoint_count_by_sublevel: filled(limits::MAX_SECTIONS, 0),
            transition_path_count_by_sublevel: filled(limits::MAX_SECTIONS, 0),
            scenery_count_by_sublevel: filled(limits::MAX_SECTIONS, 0),
            light_count_by_sublevel: filled(limits::MAX_SECTIONS, 0),
            oriented_prop_count_by_sublevel: filled(limits::MAX_SECTIONS, 0),
            enemy_count_by_sublevel: filled(limits::MAX_SECTIONS, 0),
            interactive_count_by_sublevel: filled(limits::MAX_SECTIONS, 0),
            clear_reward_count_by_sublevel: filled(limits::MAX_SECTIONS, 0),
            animated_scenery_sprite_flags: filled(limits::MAX_INSTANCES_PER_SECTION, false),
            objects_loaded: false,
            loaded_scenery_object_ids: filled(limits::MAX_INSTANCES_PER_SECTION, 0),
            loaded_oriented_prop_object_ids: filled(limits::MAX_INSTANCES_PER_SECTION, 0),
            loaded_interactive_object_ids: filled(limits::MAX_INTERACTIVES_PER_SECTION, 0),
            base_camera_yaw_degrees: 0,
            ambient_light: None,
            background_color: 0,
            animated_light_index: -1,
            connection_needs_no_item: filled(limits::MAX_VIEWPOINTS_PER_SECTION, false),
            connection_yaw_degrees: filled(limits::MAX_VIEWPOINTS_PER_SECTION, 0.0),
            connection_max_pitch_degrees: filled(limits::MAX_VIEWPOINTS_PER_SECTION, 0.0),
            connection_min_pitch_degrees: filled(limits::MAX_VIEWPOINTS_PER_SECTION, 0.0),
            enemy_yaw_degrees: filled(MIN_FPS_FOR_WEAPON_RECOIL as usize, 0.0),
            enemy_max_pitch_degrees: filled(MIN_FPS_FOR_WEAPON_RECOIL as usize, 0.0),
            enemy_min_pitch_degrees: filled(MIN_FPS_FOR_WEAPON_RECOIL as usize, 0.0),
            interactive_yaw_degrees: filled(limits::MAX_INTERACTIVES_PER_SECTION, 0.0),
            interactive_max_pitch_degrees: filled(limits::MAX_INTERACTIVES_PER_SECTION, 0.0),
            interactive_min_pitch_degrees: filled(limits::MAX_INTERACTIVES_PER_SECTION, 0.0),
            enemy_aim_uses_low_target: false,
            connection_inside_aim_bounds: filled(limits::MAX_VIEWPOINTS_PER_SECTION, false),
            enemy_inside_aim_bounds: filled(MIN_FPS_FOR_WEAPON_RECOIL as usize, false),
            interactive_inside_aim_bounds: filled(limits::MAX_INTERACTIVES_PER_SECTION, false),
            radiation_damage_active: false,
            nearby_sublevel_connection_index: 0,
            aimed_enemy_index: 0,
            nearby_dialogue_trigger_index: 0,
            last_radiation_tick_millis: 0,
            aim_snap_started_at_millis: -1,
            aim_snap_start_yaw_degrees: 0.0,
            aim_snap_start_pitch_degrees: 0.0,
            aim_snap_active: false,
            transition_start_yaw_degrees: 0.0,
            transition_end_yaw_degrees: 0.0,
            third_person_transition_active: false,
            // A per-location table, not a capacity: 17 entries, one per
            // location, and only locations 2, 3, 10 and 15 use the third
            // person camera.
            third_person_transition_by_location: Vec::from([
                0, 0, 1, 1, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0,
            ]),
            timed_world_mode_deadline_millis: 0,
            ending_cutscene_started_at_millis: 0,
            ending_second_phase_started_at_millis: 0,
            ending_cutscene_second_phase: false,
            source_viewpoint_index: 0,
            viewport_width: crate::main_menu::LOGICAL_WIDTH,
            viewport_height: crate::main_menu::LOGICAL_HEIGHT,
            elapsed_real_time_millis: 0,
            simulation_time_millis: 0,
            last_wall_clock_millis: 0,
            frame_delta_millis: 0,
            weapon_recoil_started_at_millis: 0,
            weapon_recoil_active: false,
            scratch_transform: Some(Transform::identity()),
            scratch_transform_matrix: filled(limits::TRANSFORM_MATRIX_LENGTH, 0.0),
            target_lock_icon_visible: true,
            dying_enemy_index: -1,
            enemy_damage_window_active: false,
            enemy_movement_cycle_ends_at_millis: filled(MIN_FPS_FOR_WEAPON_RECOIL as usize, 0),
            enemy_death_animation_ends_at_millis: filled(MIN_FPS_FOR_WEAPON_RECOIL as usize, 0),
            enemy_movement_cycle_millis: 2000,
            // A bare literal 10 in the class initialiser, not
            // `MIN_FPS_FOR_WEAPON_RECOIL`; kept as written.
            enemy_movement_direction: filled(10, 0),
            active_enemy_index: -1,
            single_enemy_remaining: false,
            // Bare literal 32, not `MAX_INSTANCES_PER_SECTION`.
            animated_sprite_frame_width: filled(32, 0),
            animated_sprite_frame_height: filled(32, 0),
            // Bare literal 15 for the row count, not `MAX_SECTIONS`.
            enemy_defeated_by_sublevel: matrix(15, MIN_FPS_FOR_WEAPON_RECOIL as usize, false),
            defeated_enemy_count: 0,
            enemy_visible_at_current_viewpoint: filled(MIN_FPS_FOR_WEAPON_RECOIL as usize, false),
            visible_undefeated_enemy_count: 0,
            world_unloaded: true,
            location_closed: filled(limits::MAX_LOCATIONS, false),
            location_unlocked: filled(limits::MAX_LOCATIONS, false),
            location_repeatable: filled(limits::MAX_LOCATIONS, false),
            scene_world: Some(scene_world),

            effects: Vec::new(),
            scene,
        }
    }
}

/// `GameCanvas`'s constructor, `GameCanvas.java:29`:
/// `World.graphics3D = Graphics3D.getInstance()`.
///
/// `Graphics3D.getInstance()` is a JSR-184 singleton and never returns null, so
/// the only effect on `World` is that the field stops being null. The oracle
/// scenarios reach this through `bootstrapApplication`, which constructs an
/// `Application` and therefore a `GameCanvas` before anything else touches
/// `World`.
pub fn attach_graphics3d(world: &mut World) {
    world.graphics3d = Some(ObjectRef);
}

// ---------------------------------------------------------------------------
// Serialisation, matching `OracleDump.java` exactly.
// ---------------------------------------------------------------------------

/// `Float.floatToRawIntBits`. Never a decimal expansion: Java and Rust format
/// floats differently, and a formatting difference would masquerade as a value
/// difference.
fn bits(value: f32) -> String {
    (value.to_bits() as i32).to_string()
}

/// `OracleDump.encodeArray` for a primitive component: `len:a,b,c`.
fn array<T>(items: &[T], encode: impl Fn(&T) -> String) -> String {
    let mut out = format!("{}:", items.len());
    for (index, item) in items.iter().enumerate() {
        if index > 0 {
            out.push(',');
        }
        out.push_str(&encode(item));
    }
    out
}

/// `OracleDump.encodeArray` for a reference component: every element is
/// bracketed, including `null`.
fn nested<T>(items: &[T], encode: impl Fn(&T) -> String) -> String {
    array(items, |item| format!("[{}]", encode(item)))
}

fn floats(items: &[f32]) -> String {
    array(items, |value| bits(*value))
}

fn bools(items: &[bool]) -> String {
    array(items, |value| value.to_string())
}

fn signed_bytes(items: &[i8]) -> String {
    array(items, |value| value.to_string())
}

fn shorts(items: &[i16]) -> String {
    array(items, |value| value.to_string())
}

fn ints(items: &[i32]) -> String {
    array(items, |value| value.to_string())
}

/// `OracleDump.encode` for any reference: nullness only.
///
/// Object identity is not comparable across implementations, so `<ref>` is all
/// either side can say -- a `NodeId` renders exactly like the `ObjectRef` it
/// replaced. Scene-graph *membership* is compared separately, by walking the
/// tree, which is what `scene_digest` in the `level-load` scenario does.
fn object_ref<T>(value: &Option<T>) -> String {
    match value {
        None => "null".to_string(),
        Some(_) => "<ref>".to_string(),
    }
}

fn refs<T>(items: &[Option<T>]) -> String {
    nested(items, object_ref)
}

fn strings(items: &[Option<String>]) -> String {
    nested(items, |value| match value {
        None => "null".to_string(),
        Some(text) => format!("\"{text}\""),
    })
}

/// Writes the 145 static fields of `World`, in `OracleDump.dumpClass`'s format.
///
/// The Java side reflects over `World.class`, so a field added to the
/// reconstruction widens the comparison automatically. This function is the
/// candidate's manual equivalent and must be kept exhaustive; the
/// `every_declared_field_is_dumped` test below checks the count.
pub fn dump_world(dump: &mut Dump, world: &World) {
    dump.raw("World.activeCamera", object_ref(&world.active_camera));
    dump.raw(
        "World.activeEnemyIndex",
        world.active_enemy_index.to_string(),
    );
    dump.raw("World.aimPitchDegrees", bits(world.aim_pitch_degrees));
    dump.raw("World.aimSnapActive", world.aim_snap_active.to_string());
    dump.raw(
        "World.aimSnapStartPitchDegrees",
        bits(world.aim_snap_start_pitch_degrees),
    );
    dump.raw(
        "World.aimSnapStartYawDegrees",
        bits(world.aim_snap_start_yaw_degrees),
    );
    dump.raw(
        "World.aimSnapStartedAtMillis",
        world.aim_snap_started_at_millis.to_string(),
    );
    dump.raw("World.aimYawDegrees", bits(world.aim_yaw_degrees));
    dump.raw("World.aimedEnemyIndex", world.aimed_enemy_index.to_string());
    dump.raw("World.ambientLight", object_ref(&world.ambient_light));
    dump.raw(
        "World.animatedLightIndex",
        world.animated_light_index.to_string(),
    );
    dump.raw(
        "World.animatedScenerySpriteFlags",
        bools(&world.animated_scenery_sprite_flags),
    );
    dump.raw(
        "World.animatedSpriteFrameHeight",
        ints(&world.animated_sprite_frame_height),
    );
    dump.raw(
        "World.animatedSpriteFrameWidth",
        ints(&world.animated_sprite_frame_width),
    );
    dump.raw("World.backgroundColor", world.background_color.to_string());
    dump.raw(
        "World.baseCameraYawDegrees",
        world.base_camera_yaw_degrees.to_string(),
    );
    dump.raw("World.cameraPosition", floats(&world.camera_position));
    dump.raw(
        "World.characterAttachmentNodeIds",
        signed_bytes(&world.character_attachment_node_ids),
    );
    dump.raw(
        "World.characterInitialAnimationTimeUnits",
        signed_bytes(&world.character_initial_animation_time_units),
    );
    dump.raw(
        "World.characterTemplateWorld",
        object_ref(&world.character_template_world),
    );
    dump.raw(
        "World.clearRewardCountBySublevel",
        signed_bytes(&world.clear_reward_count_by_sublevel),
    );
    dump.raw(
        "World.connectionInsideAimBounds",
        bools(&world.connection_inside_aim_bounds),
    );
    dump.raw(
        "World.connectionMaxPitchDegrees",
        floats(&world.connection_max_pitch_degrees),
    );
    dump.raw(
        "World.connectionMinPitchDegrees",
        floats(&world.connection_min_pitch_degrees),
    );
    dump.raw(
        "World.connectionNeedsNoItem",
        bools(&world.connection_needs_no_item),
    );
    dump.raw(
        "World.connectionYawDegrees",
        floats(&world.connection_yaw_degrees),
    );
    dump.raw(
        "World.currentConnectionIndex",
        world.current_connection_index.to_string(),
    );
    dump.raw(
        "World.currentLocationId",
        world.current_location_id.to_string(),
    );
    dump.raw(
        "World.currentSublevelId",
        world.current_sublevel_id.to_string(),
    );
    dump.raw(
        "World.defeatedEnemyCount",
        world.defeated_enemy_count.to_string(),
    );
    dump.raw("World.dyingEnemyIndex", world.dying_enemy_index.to_string());
    dump.raw(
        "World.elapsedRealTimeMillis",
        world.elapsed_real_time_millis.to_string(),
    );
    dump.raw(
        "World.endingCutsceneSecondPhase",
        world.ending_cutscene_second_phase.to_string(),
    );
    dump.raw(
        "World.endingCutsceneStartedAtMillis",
        world.ending_cutscene_started_at_millis.to_string(),
    );
    dump.raw(
        "World.endingSecondPhaseStartedAtMillis",
        world.ending_second_phase_started_at_millis.to_string(),
    );
    dump.raw(
        "World.enemyAimUsesLowTarget",
        world.enemy_aim_uses_low_target.to_string(),
    );
    dump.raw(
        "World.enemyCountBySublevel",
        signed_bytes(&world.enemy_count_by_sublevel),
    );
    dump.raw(
        "World.enemyCurrentPositions",
        nested(&world.enemy_current_positions, |row| floats(row)),
    );
    dump.raw(
        "World.enemyDamageWindowActive",
        world.enemy_damage_window_active.to_string(),
    );
    dump.raw(
        "World.enemyDeathAnimationEndsAtMillis",
        ints(&world.enemy_death_animation_ends_at_millis),
    );
    dump.raw(
        "World.enemyDefeatedBySublevel",
        nested(&world.enemy_defeated_by_sublevel, |row| bools(row)),
    );
    dump.raw(
        "World.enemyInsideAimBounds",
        bools(&world.enemy_inside_aim_bounds),
    );
    dump.raw(
        "World.enemyMaxPitchDegrees",
        floats(&world.enemy_max_pitch_degrees),
    );
    dump.raw(
        "World.enemyMinPitchDegrees",
        floats(&world.enemy_min_pitch_degrees),
    );
    dump.raw("World.enemyModelGroups", refs(&world.enemy_model_groups));
    dump.raw(
        "World.enemyModelLoadingActive",
        world.enemy_model_loading_active.to_string(),
    );
    dump.raw(
        "World.enemyMotionStartPositions",
        nested(&world.enemy_motion_start_positions, |row| floats(row)),
    );
    dump.raw(
        "World.enemyMovementCycleEndsAtMillis",
        ints(&world.enemy_movement_cycle_ends_at_millis),
    );
    dump.raw(
        "World.enemyMovementCycleMillis",
        world.enemy_movement_cycle_millis.to_string(),
    );
    dump.raw(
        "World.enemyMovementDirection",
        signed_bytes(&world.enemy_movement_direction),
    );
    dump.raw(
        "World.enemySpawnRecords",
        nested(&world.enemy_spawn_records, |section| {
            nested(section, |row| floats(row))
        }),
    );
    dump.raw(
        "World.enemyTargetMarkerSprite",
        object_ref(&world.enemy_target_marker_sprite),
    );
    dump.raw(
        "World.enemyVisibleAtCurrentViewpoint",
        bools(&world.enemy_visible_at_current_viewpoint),
    );
    dump.raw("World.enemyYawDegrees", floats(&world.enemy_yaw_degrees));
    dump.raw(
        "World.frameDeltaMillis",
        world.frame_delta_millis.to_string(),
    );
    dump.raw("World.graphics3D", object_ref(&world.graphics3d));
    dump.raw(
        "World.interactiveCountBySublevel",
        signed_bytes(&world.interactive_count_by_sublevel),
    );
    dump.raw(
        "World.interactiveInsideAimBounds",
        bools(&world.interactive_inside_aim_bounds),
    );
    dump.raw(
        "World.interactiveMaxPitchDegrees",
        floats(&world.interactive_max_pitch_degrees),
    );
    dump.raw(
        "World.interactiveMeshModels",
        refs(&world.interactive_mesh_models),
    );
    dump.raw(
        "World.interactiveMinPitchDegrees",
        floats(&world.interactive_min_pitch_degrees),
    );
    dump.raw(
        "World.interactiveModelGroups",
        refs(&world.interactive_model_groups),
    );
    dump.raw(
        "World.interactiveRecords",
        nested(&world.interactive_records, |section| {
            nested(section, |row| floats(row))
        }),
    );
    dump.raw(
        "World.interactiveYawDegrees",
        floats(&world.interactive_yaw_degrees),
    );
    dump.raw(
        "World.lastRadiationTickMillis",
        world.last_radiation_tick_millis.to_string(),
    );
    dump.raw(
        "World.lastWallClockMillis",
        world.last_wall_clock_millis.to_string(),
    );
    dump.raw(
        "World.lightCountBySublevel",
        signed_bytes(&world.light_count_by_sublevel),
    );
    dump.raw(
        "World.lightInstanceRecords",
        nested(&world.light_instance_records, |section| {
            nested(section, |row| floats(row))
        }),
    );
    dump.raw("World.lightNodes", refs(&world.light_nodes));
    dump.raw(
        "World.loadedInteractiveObjectIds",
        signed_bytes(&world.loaded_interactive_object_ids),
    );
    dump.raw(
        "World.loadedOrientedPropObjectIds",
        signed_bytes(&world.loaded_oriented_prop_object_ids),
    );
    dump.raw(
        "World.loadedSceneryObjectIds",
        signed_bytes(&world.loaded_scenery_object_ids),
    );
    dump.raw("World.locationClosed", bools(&world.location_closed));
    dump.raw(
        "World.locationRepeatable",
        bools(&world.location_repeatable),
    );
    dump.raw("World.locationUnlocked", bools(&world.location_unlocked));
    dump.raw(
        "World.mapTravelOriginSublevelId",
        world.map_travel_origin_sublevel_id.to_string(),
    );
    dump.raw(
        "World.muzzleFlashSprite",
        object_ref(&world.muzzle_flash_sprite),
    );
    dump.raw(
        "World.nearbyDialogueTriggerIndex",
        world.nearby_dialogue_trigger_index.to_string(),
    );
    dump.raw(
        "World.nearbySublevelConnectionIndex",
        world.nearby_sublevel_connection_index.to_string(),
    );
    dump.raw("World.nextSublevelId", world.next_sublevel_id.to_string());
    dump.raw("World.objectFlags", signed_bytes(&world.object_flags));
    dump.raw("World.objectModelPaths", strings(&world.object_model_paths));
    dump.raw(
        "World.objectRenderModes",
        signed_bytes(&world.object_render_modes),
    );
    dump.raw("World.objectScales", floats(&world.object_scales));
    dump.raw("World.objectSubtypes", signed_bytes(&world.object_subtypes));
    dump.raw(
        "World.objectTexturePaths",
        strings(&world.object_texture_paths),
    );
    dump.raw("World.objectTypes", signed_bytes(&world.object_types));
    dump.raw("World.objectsLoaded", world.objects_loaded.to_string());
    dump.raw(
        "World.openingNarrativePending",
        world.opening_narrative_pending.to_string(),
    );
    dump.raw(
        "World.orientedPropCountBySublevel",
        signed_bytes(&world.oriented_prop_count_by_sublevel),
    );
    dump.raw(
        "World.orientedPropModels",
        refs(&world.oriented_prop_models),
    );
    dump.raw(
        "World.orientedPropRecords",
        nested(&world.oriented_prop_records, |section| {
            nested(section, |row| floats(row))
        }),
    );
    dump.raw("World.previousWorldMode", "<ref>".to_string());
    dump.raw(
        "World.radiationDamageActive",
        world.radiation_damage_active.to_string(),
    );
    dump.raw(
        "World.rendererColdStart",
        world.renderer_cold_start.to_string(),
    );
    dump.raw(
        "World.savedCameraPosition",
        floats(&world.saved_camera_position),
    );
    dump.raw("World.sceneWorld", object_ref(&world.scene_world));
    dump.raw(
        "World.sceneryCountBySublevel",
        signed_bytes(&world.scenery_count_by_sublevel),
    );
    dump.raw(
        "World.sceneryInstanceRecords",
        nested(&world.scenery_instance_records, |section| {
            nested(section, |row| floats(row))
        }),
    );
    dump.raw("World.sceneryMeshModels", refs(&world.scenery_mesh_models));
    dump.raw(
        "World.scenerySpriteModels",
        refs(&world.scenery_sprite_models),
    );
    dump.raw("World.scratchLight", object_ref(&world.scratch_light));
    dump.raw("World.scratchMesh", object_ref(&world.scratch_mesh));
    dump.raw(
        "World.scratchScaleVector",
        floats(&world.scratch_scale_vector),
    );
    dump.raw(
        "World.scratchTransform",
        object_ref(&world.scratch_transform),
    );
    dump.raw(
        "World.scratchTransformMatrix",
        floats(&world.scratch_transform_matrix),
    );
    dump.raw(
        "World.sectionHeaders",
        nested(&world.section_headers, |row| floats(row)),
    );
    dump.raw(
        "World.sectionLinkKind",
        signed_bytes(&world.section_link_kind),
    );
    dump.raw(
        "World.sectionLinkTargetOrRadiationClass",
        signed_bytes(&world.section_link_target_or_radiation_class),
    );
    dump.raw(
        "World.selectedMapLocationId",
        world.selected_map_location_id.to_string(),
    );
    dump.raw(
        "World.simulationPaused",
        world.simulation_paused.to_string(),
    );
    dump.raw(
        "World.simulationTimeMillis",
        world.simulation_time_millis.to_string(),
    );
    dump.raw(
        "World.singleEnemyRemaining",
        world.single_enemy_remaining.to_string(),
    );
    dump.raw(
        "World.sourceViewpointIndex",
        world.source_viewpoint_index.to_string(),
    );
    dump.raw(
        "World.sublevelClearRewardItemIds",
        nested(&world.sublevel_clear_reward_item_ids, |row| shorts(row)),
    );
    dump.raw(
        "World.sublevelClearedByLocation",
        nested(&world.sublevel_cleared_by_location, |row| bools(row)),
    );
    dump.raw("World.sublevelCount", world.sublevel_count.to_string());
    dump.raw(
        "World.sublevelTransitionStartedAtMillis",
        world.sublevel_transition_started_at_millis.to_string(),
    );
    dump.raw(
        "World.targetLockIconVisible",
        world.target_lock_icon_visible.to_string(),
    );
    dump.raw(
        "World.thirdPersonPlayerGroup",
        object_ref(&world.third_person_player_group),
    );
    dump.raw(
        "World.thirdPersonTransitionActive",
        world.third_person_transition_active.to_string(),
    );
    dump.raw(
        "World.thirdPersonTransitionByLocation",
        signed_bytes(&world.third_person_transition_by_location),
    );
    dump.raw(
        "World.timedWorldModeDeadlineMillis",
        world.timed_world_mode_deadline_millis.to_string(),
    );
    dump.raw(
        "World.transientLoadedWorld",
        object_ref(&world.transient_loaded_world),
    );
    dump.raw("World.transitionControlX", bits(world.transition_control_x));
    dump.raw("World.transitionControlZ", bits(world.transition_control_z));
    dump.raw(
        "World.transitionEndYawDegrees",
        bits(world.transition_end_yaw_degrees),
    );
    dump.raw(
        "World.transitionFirstLegDurationMillis",
        world.transition_first_leg_duration_millis.to_string(),
    );
    dump.raw(
        "World.transitionPathCountBySublevel",
        signed_bytes(&world.transition_path_count_by_sublevel),
    );
    dump.raw(
        "World.transitionPathEndpointCode",
        world.transition_path_endpoint_code.to_string(),
    );
    dump.raw(
        "World.transitionPathRecords",
        nested(&world.transition_path_records, |section| {
            nested(section, |row| floats(row))
        }),
    );
    dump.raw(
        "World.transitionSecondLegDurationMillis",
        world.transition_second_leg_duration_millis.to_string(),
    );
    dump.raw(
        "World.transitionStartViewpointIndex",
        world.transition_start_viewpoint_index.to_string(),
    );
    dump.raw(
        "World.transitionStartYawDegrees",
        bits(world.transition_start_yaw_degrees),
    );
    dump.raw(
        "World.viewpointCountBySublevel",
        signed_bytes(&world.viewpoint_count_by_sublevel),
    );
    dump.raw(
        "World.viewpointDestinations",
        nested(&world.viewpoint_destinations, |section| {
            nested(section, |row| signed_bytes(row))
        }),
    );
    dump.raw(
        "World.viewpointRecords",
        nested(&world.viewpoint_records, |section| {
            nested(section, |row| floats(row))
        }),
    );
    dump.raw(
        "World.viewpointRequiredItemIds",
        nested(&world.viewpoint_required_item_ids, |row| shorts(row)),
    );
    dump.raw("World.viewportHeight", world.viewport_height.to_string());
    dump.raw("World.viewportWidth", world.viewport_width.to_string());
    dump.raw(
        "World.visibleUndefeatedEnemyCount",
        world.visible_undefeated_enemy_count.to_string(),
    );
    dump.raw(
        "World.weaponRecoilActive",
        world.weapon_recoil_active.to_string(),
    );
    dump.raw(
        "World.weaponRecoilStartedAtMillis",
        world.weapon_recoil_started_at_millis.to_string(),
    );
    // An enum instance is neither an array nor a String, so `OracleDump`
    // renders it with the same `<ref>` sentinel as any other reference. The
    // scenario compares the mode by name separately, where it is observable.
    dump.raw("World.worldMode", "<ref>".to_string());
    dump.raw("World.worldUnloaded", world.world_unloaded.to_string());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The class initialiser's array lengths, read off the Java rather than
    /// guessed. A wrong length is invisible until a parse overruns it.
    #[test]
    fn the_class_initialiser_allocates_the_declared_lengths() {
        let world = World::default();
        assert_eq!(world.camera_position.len(), 3);
        assert_eq!(world.enemy_motion_start_positions.len(), 10);
        assert_eq!(world.enemy_motion_start_positions[0].len(), 3);
        assert_eq!(world.scenery_instance_records.len(), 15);
        assert_eq!(world.scenery_instance_records[0].len(), 32);
        assert_eq!(world.scenery_instance_records[0][0].len(), 6);
        assert_eq!(world.enemy_spawn_records[0].len(), 10);
        assert_eq!(world.enemy_spawn_records[0][0].len(), 15);
        assert_eq!(world.transition_path_records[0].len(), 4);
        assert_eq!(world.interactive_records[0].len(), 10);
        assert_eq!(world.viewpoint_destinations[0].len(), 5);
        assert_eq!(world.viewpoint_destinations[0][0].len(), 2);
        assert_eq!(world.object_types.len(), 127);
        assert_eq!(world.character_attachment_node_ids.len(), 100);
        assert_eq!(world.interactive_mesh_models.len(), 10);
        assert_eq!(world.light_nodes.len(), 32);
        assert_eq!(world.enemy_defeated_by_sublevel.len(), 15);
        assert_eq!(world.enemy_defeated_by_sublevel[0].len(), 10);
        assert_eq!(world.third_person_transition_by_location.len(), 17);
        assert_eq!(world.location_closed.len(), 17);
        assert_eq!(world.scratch_transform_matrix.len(), 16);
    }

    /// The non-zero scalars the class initialiser sets plus the primitive JVM
    /// defaults retained by typed Rust representations.
    #[test]
    fn the_class_initialiser_sets_the_non_default_scalars() {
        let world = World::default();
        assert_eq!(world.world_mode, WorldMode::LoadRequested);
        assert_eq!(world.previous_world_mode, WorldMode::LoadLocation);
        assert_eq!(world.scratch_scale_vector, vec![1.0, 1.0, 1.0]);
        assert!(world.renderer_cold_start);
        assert_eq!(world.animated_light_index, -1);
        assert_eq!(world.aim_snap_started_at_millis, -1);
        assert_eq!(world.viewport_width, 176);
        assert_eq!(world.viewport_height, 208);
        assert!(world.target_lock_icon_visible);
        assert_eq!(world.dying_enemy_index, -1);
        assert_eq!(world.enemy_movement_cycle_millis, 2000);
        assert_eq!(world.active_enemy_index, -1);
        assert!(world.world_unloaded);
        assert_eq!(world.scene_world, Some(SCENE_WORLD_NODE));
        assert_eq!(world.scene.len(), 1, "only the scene world exists yet");
        assert_eq!(world.scratch_transform, Some(Transform::identity()));
        assert_eq!(world.graphics3d, None, "set by GameCanvas, not <clinit>");
    }

    /// `dumpClass` reflects over every static field, so the candidate must emit
    /// every one of them or the comparison silently narrows.
    #[test]
    fn every_declared_field_is_dumped() {
        let mut dump = Dump::new();
        dump_world(&mut dump, &World::default());
        let rendered = dump.render("# test");
        let keys: Vec<&str> = rendered
            .lines()
            .filter(|line| line.starts_with("World."))
            .collect();
        assert_eq!(keys.len(), 145, "World declares 145 static fields");
        let mut names: Vec<&str> = keys
            .iter()
            .map(|line| line.split('=').next().unwrap())
            .collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), 145, "no duplicate keys");
    }

    /// Raw IEEE bits, matching `Float.floatToRawIntBits`, including the sign of
    /// negative zero which a decimal expansion would lose.
    #[test]
    fn floats_are_emitted_as_raw_bits() {
        assert_eq!(bits(1.0), "1065353216");
        assert_eq!(bits(0.0), "0");
        assert_eq!(bits(-0.0), "-2147483648");
        assert_eq!(
            floats(&[1.0, 1.0, 1.0]),
            "3:1065353216,1065353216,1065353216"
        );
    }

    /// A reference array brackets every element, `null` included.
    #[test]
    fn reference_arrays_bracket_every_element() {
        assert_eq!(refs(&[None, Some(ObjectRef)]), "2:[null],[<ref>]");
        assert_eq!(
            strings(&[None, Some("pers.m3g".to_string())]),
            "2:[null],[\"pers.m3g\"]"
        );
    }
}
