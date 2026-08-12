//! Implementation #1: a strict transliteration of the recovered N70 Java.
//!
//! Transliterated from `java/src/main/java/`. The rules
//! are in `docs/TRANSLITERATION.md` and they are not stylistic: Java promotes
//! `byte`/`short` to `int` before arithmetic, wraps on overflow, and masks shift
//! counts, so every integer operation goes through `stalker_jvm::math`.
//!
//! This implementation is meant to be replaced. Its only virtues are fidelity
//! and speed of construction; a second, idiomatic implementation
//! (`stalker-game-native`) will be validated against the same oracle and against
//! this one.

#![forbid(unsafe_code)]
// This crate is an executable Java crosswalk. These suggestions would erase
// reviewed source shape (comparison order, explicit JVM defaults, casts, and
// original method boundaries) without improving the translated behavior.
#![allow(
    clippy::derivable_impls,
    clippy::manual_range_contains,
    clippy::manual_repeat_n,
    clippy::too_many_arguments,
    clippy::unnecessary_cast
)]
#![cfg_attr(
    test,
    allow(
        clippy::field_reassign_with_default,
        clippy::items_after_test_module,
        clippy::needless_update
    )
)]

pub mod bitmap_font;
pub mod character_attribute;
pub mod character_model_factory;
pub mod combat;
pub mod debug_screen;
pub mod dialogue;
pub mod dump;
pub mod enemy_runtime;
pub mod game_state;
pub mod game_state_fields;
pub mod gameplay_input;
pub mod gameplay_screen;
pub mod hud;
pub mod input_codes;
pub mod input_state;
pub mod interval_timer;
pub mod inventory;
pub mod inventory_screens;
pub mod item_carousel;
pub mod item_type;
pub mod level_limits;
pub mod loading_screen;
pub mod main_menu;
pub mod map_location;
pub mod map_travel;
pub mod placeholder;
pub mod platform_util;
pub mod quest_reward;
pub mod render_quality;
pub mod resource_manager;
pub mod save;
pub mod screen_state;
pub mod screens;
pub mod scrollable_text;
pub mod sprite_id;
pub mod text_id;
pub mod ui_layout;
pub mod weapon_slot;
pub mod world;
pub mod world_camera;
pub mod world_mode;
pub mod world_runtime;
pub mod world_state;
pub mod world_updates;
pub mod z1_mesh_loader;

pub mod application;
pub mod audio_manager;
pub mod game_canvas;

/// The subset of game state the `/d` bootstrap parse produces.
///
/// The Java original keeps these as statics spread across `BitmapFont`,
/// `ResourceManager`, and `UiLayout`. Transliteration collapses them into one
/// owner so methods can be free functions taking `&mut Game`, which is the only
/// shape that survives the borrow checker when a method needs two of them at
/// once.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Game {
    pub bitmap_font: bitmap_font::BitmapFontState,
    pub resource_manager: resource_manager::ResourceManagerState,
    pub ui_layout: ui_layout::UiLayoutState,
}

impl Game {
    pub fn new() -> Self {
        Self::default()
    }
}
