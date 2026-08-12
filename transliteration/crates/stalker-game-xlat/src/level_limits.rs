//! Transliterated from `LevelLimits.java` and `LevelRecord.java`.
//!
//! Compiled-in capacities and record column indices for the `l0`..`l16`
//! level format. These are the archive's numbers; do not adjust them to make
//! a parse fit.

pub const MAX_SECTIONS: usize = 15;
pub const MAX_INSTANCES_PER_SECTION: usize = 32;
pub const MAX_ENEMIES_PER_SECTION: usize = 10;
pub const MAX_INTERACTIVES_PER_SECTION: usize = 10;
pub const MAX_CLEAR_REWARDS_PER_SECTION: usize = 10;
pub const MAX_VIEWPOINTS_PER_SECTION: usize = 5;
pub const MAX_TRANSITION_PATHS_PER_SECTION: usize = 4;
pub const MAX_LOCATIONS: usize = 17;
pub const OBJECT_REGISTRY_CAPACITY: usize = 127;
pub const CHARACTER_SLOT_CAPACITY: usize = 100;
pub const SCENERY_RECORD_FIELDS: usize = 6;
pub const LIGHT_RECORD_FIELDS: usize = 5;
pub const ORIENTED_PROP_RECORD_FIELDS: usize = 8;
pub const ENEMY_SPAWN_RECORD_FIELDS: usize = 15;
pub const SECTION_HEADER_FIELDS: usize = 8;
pub const VIEWPOINT_RECORD_FIELDS: usize = 8;
pub const TRANSITION_PATH_RECORD_FIELDS: usize = 5;
pub const INTERACTIVE_RECORD_FIELDS: usize = 8;
pub const VIEWPOINT_DESTINATION_FIELDS: usize = 2;
pub const VECTOR3_LENGTH: usize = 3;
pub const TRANSFORM_MATRIX_LENGTH: usize = 16;
pub const SECTION_HEADER_BYTE_FIELD: usize = 4;
pub const SECTION_HEADER_RAW_INT_FIRST: usize = 5;
pub const VIEWPOINT_POSITION_FIELDS: usize = 3;
pub const VIEWPOINT_UNSIGNED_FIRST: usize = 5;
pub const VIEWPOINT_UNSIGNED_LAST: usize = 6;
pub const VIEWPOINT_REQUIRED_ITEM_FLAG: usize = 7;
pub const TRANSITION_PATH_FIXED_POINT_END: usize = 3;
pub const SCENERY_FIXED_POINT_FIELDS: usize = 4;
pub const SCENERY_SCALE_FIELD: usize = 5;
pub const LIGHT_FIXED_POINT_FIELDS: usize = 4;
pub const ORIENTED_PROP_OBJECT_ID_FIELD: usize = 6;
pub const INTERACTIVE_FIXED_POINT_FIELDS: usize = 6;
pub const ENEMY_FIXED_POINT_FIELDS: usize = 8;
pub const FIXED_POINT_SCALE: f32 = 100.0;

/// The sole Rust owner of every column declared by Java's `LevelRecord`.
///
/// Several record kinds reuse the same numeric columns for unrelated values.
/// Keeping the semantic names in one namespace prevents consumers from
/// inventing local mirrors that can drift independently.
pub mod level_record {
    pub const SECTION_ANCHOR_X: usize = 0;
    pub const SECTION_ANCHOR_Z: usize = 2;
    pub const SECTION_AMBIENT_COLOR: usize = 5;
    pub const SECTION_AMBIENT_INTENSITY: usize = 6;
    pub const SECTION_BACKGROUND_COLOR: usize = 7;

    pub const SCENERY_X: usize = 0;
    pub const SCENERY_Y: usize = 1;
    pub const SCENERY_Z: usize = 2;
    pub const SCENERY_YAW: usize = 3;
    pub const SCENERY_OBJECT_ID: usize = 4;
    pub const SCENERY_SCALE: usize = 5;

    pub const LIGHT_X: usize = 0;
    pub const LIGHT_Y: usize = 1;
    pub const LIGHT_Z: usize = 2;
    pub const LIGHT_YAW: usize = 3;
    pub const LIGHT_OBJECT_ID: usize = 4;

    pub const PROP_X: usize = 0;
    pub const PROP_Y: usize = 1;
    pub const PROP_Z: usize = 2;
    pub const PROP_PITCH: usize = 3;
    pub const PROP_YAW: usize = 4;
    pub const PROP_ROLL: usize = 5;
    pub const PROP_OBJECT_ID: usize = 6;
    pub const PROP_SCALE: usize = 7;

    pub const INTERACTIVE_X: usize = 0;
    pub const INTERACTIVE_Y: usize = 1;
    pub const INTERACTIVE_Z: usize = 2;
    pub const INTERACTIVE_YAW: usize = 4;
    pub const INTERACTIVE_OBJECT_ID: usize = 6;
    pub const INTERACTIVE_TRIGGER_CODE: usize = 7;

    pub const VIEWPOINT_X: usize = 0;
    pub const VIEWPOINT_Y: usize = 1;
    pub const VIEWPOINT_Z: usize = 2;
    pub const VIEWPOINT_DESTINATION_SECTION: usize = 3;
    pub const VIEWPOINT_DESTINATION_VIEWPOINT: usize = 4;
    pub const VIEWPOINT_YAW_BOUND_FIRST: usize = 5;
    pub const VIEWPOINT_YAW_BOUND_SECOND: usize = 6;
    pub const VIEWPOINT_REQUIRED_ITEM_FLAG: usize = 7;

    pub const ENEMY_X: usize = 0;
    pub const ENEMY_Z: usize = 1;
    pub const ENEMY_GROUND_Y: usize = 6;
    pub const ENEMY_YAW: usize = 7;
    pub const ENEMY_CONNECTION_INDEX: usize = 8;
    pub const ENEMY_OBJECT_ID: usize = 14;
}

/// The sole owner of Java's five positional `ViewpointSlot` ordinals.
pub mod viewpoint_slot {
    pub const SLOT_0: i8 = 0;
    pub const SLOT_1: i8 = 1;
    pub const SLOT_2: i8 = 2;
    pub const SLOT_3: i8 = 3;
    pub const SLOT_4: i8 = 4;
}
