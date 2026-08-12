//! Transliterated from `java/src/main/java/defpackage/UiLayout.java`
//! (original `p.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! `UiLayout` is the shared screen registry and the derived menu/list geometry.
//! Its members split three ways: two constant menu tables, a block of
//! dimensions computed by the class initialiser from `uiLineHeight` and the
//! logical canvas, and nine `Screen` references other classes publish
//! themselves into.

use crate::main_menu::{LOGICAL_HEIGHT, LOGICAL_WIDTH};
use crate::screens::ScreenRef;
use stalker_platform::ResourceSource;

/// `uiLineHeight`. Although the Java field is not declared final, the complete
/// program writes it only once in `UiLayout.<clinit>` and every read triggers
/// that initializer first.
pub const UI_LINE_HEIGHT: i32 = 15;

/// `listRowHeight = uiLineHeight + 6`, computed once by `UiLayout.<clinit>`.
pub const LIST_ROW_HEIGHT: i32 = UI_LINE_HEIGHT + 6;

/// `menuTextBandHeight = (uiLineHeight - 1) + 3`, computed once by
/// `UiLayout.<clinit>`.
pub const MENU_TEXT_BAND_HEIGHT: i32 = (UI_LINE_HEIGHT - 1) + 3;

/// `menuTransitionClipHeight = uiLineHeight + 1 + 3`, computed once by
/// `UiLayout.<clinit>`.
pub const MENU_TRANSITION_CLIP_HEIGHT: i32 = UI_LINE_HEIGHT + 1 + 3;

/// `menuTransitionClipTopY = logicalHeight - menuTransitionClipHeight`.
pub const MENU_TRANSITION_CLIP_TOP_Y: i32 = LOGICAL_HEIGHT - MENU_TRANSITION_CLIP_HEIGHT;

/// `menuCenterX = logicalWidth >> 1`.
pub const MENU_CENTER_X: i32 = LOGICAL_WIDTH >> 1;

/// `menuBaselineY = logicalHeight - 3`.
pub const MENU_BASELINE_Y: i32 = LOGICAL_HEIGHT - 3;

/// `mainMenuTextIdsWithoutLoad` -- the seven entries shown before any profile
/// exists.
pub fn main_menu_text_ids_without_load() -> Vec<i16> {
    vec![
        crate::text_id::CONTINUE_TEXT_20,
        crate::text_id::NEW_GAME_21,
        crate::text_id::SETTINGS_23,
        crate::text_id::HELP_24,
        crate::text_id::ABOUT_25,
        crate::text_id::PLAY_MORE_GAMES_26,
        crate::text_id::EXIT_27,
    ]
}

/// `mainMenuTextIdsWithLoad` -- the same list with the load entry restored.
pub fn main_menu_text_ids_with_load() -> Vec<i16> {
    vec![
        crate::text_id::CONTINUE_TEXT_20,
        crate::text_id::NEW_GAME_21,
        crate::text_id::LOADING_22,
        crate::text_id::SETTINGS_23,
        crate::text_id::HELP_24,
        crate::text_id::ABOUT_25,
        crate::text_id::PLAY_MORE_GAMES_26,
        crate::text_id::EXIT_27,
    ]
}

/// Which of `UiLayout`'s two immutable menu-text arrays the Java
/// `currentMainMenuTextIds` reference currently aliases.
///
/// Keeping the reference identity as a tag avoids copying the selected array
/// into a third mutable local mirror.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MainMenuTextTable {
    WithoutLoad,
    WithLoad,
}

/// The static fields of `UiLayout`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UiLayoutState {
    /// `currentMainMenuTextIds` -- one of the two tables above, chosen by
    /// `MainMenuScreen.selectMenuVariant`. Null until a menu variant is picked.
    pub current_main_menu_text_table: Option<MainMenuTextTable>,
    pub main_menu_text_ids_without_load: Option<Vec<i16>>,
    pub main_menu_text_ids_with_load: Option<Vec<i16>>,
    /// `getAppProperty("SiteURL")`, which is null when the descriptor does not
    /// carry the key.
    pub site_url: Option<String>,
    /// Written by `LoadingScreen.bootstrapResourcesAndScreens` once font 1 has
    /// loaded, so it is zero until then.
    pub font1_height: i32,
    pub font1_glyph10_width: i32,
    pub chrome_primary_center_x: i32,
    pub chrome_primary_center_y: i32,
    pub chrome_tertiary_center_x: i32,
    pub chrome_tertiary_center_y: i32,
    pub chrome_secondary_center_x: i32,
    pub chrome_secondary_center_y: i32,
    /// Set by the class initialiser and overwritten by
    /// `ListMenuScreen.initialize` from the list frame's first composite part.
    pub list_text_x: i32,
    /// The nine shared `Screen` references. Java holds the objects; identity is
    /// what the registry decides, so the port holds the same tags the routing
    /// tables use.
    pub confirmation_dialog_screen: Option<ScreenRef>,
    pub information_screen: Option<ScreenRef>,
    pub list_menu_screen: Option<ScreenRef>,
    pub settings_screen: Option<ScreenRef>,
    pub save_slot_screen: Option<ScreenRef>,
    pub inventory_controller: Option<ScreenRef>,
    pub loading_screen: Option<ScreenRef>,
    pub main_menu_screen: Option<ScreenRef>,
}

/// JVM allocation defaults only. All explicit static field initializers,
/// including the two menu arrays, run inside [`class_init`] at first use.
impl Default for UiLayoutState {
    fn default() -> Self {
        Self {
            current_main_menu_text_table: None,
            main_menu_text_ids_without_load: None,
            main_menu_text_ids_with_load: None,
            site_url: None,
            font1_height: 0,
            font1_glyph10_width: 0,
            chrome_primary_center_x: 0,
            chrome_primary_center_y: 0,
            chrome_tertiary_center_x: 0,
            chrome_tertiary_center_y: 0,
            chrome_secondary_center_x: 0,
            chrome_secondary_center_y: 0,
            list_text_x: 0,
            confirmation_dialog_screen: None,
            information_screen: None,
            list_menu_screen: None,
            settings_screen: None,
            save_slot_screen: None,
            inventory_controller: None,
            loading_screen: None,
            main_menu_screen: None,
        }
    }
}

impl UiLayoutState {
    /// Resolves Java's `mainMenuScreenAlias`. The original assigns it from
    /// `mainMenuScreen`, so retaining a second mutable `ScreenRef` would invent
    /// an object identity Java cannot observe.
    pub fn main_menu_screen_alias(&self) -> Option<ScreenRef> {
        self.main_menu_screen
    }

    /// Resolves Java's current menu-table reference at the point of use.
    pub fn current_main_menu_text_ids(&self) -> Option<&[i16]> {
        match self.current_main_menu_text_table? {
            MainMenuTextTable::WithoutLoad => self.main_menu_text_ids_without_load.as_deref(),
            MainMenuTextTable::WithLoad => self.main_menu_text_ids_with_load.as_deref(),
        }
    }
}

/// `UiLayout`'s class initialiser.
///
/// `siteUrl` is a `static final` field initialiser that reads the application
/// descriptor, so it runs first; the `static { }` block then derives the menu
/// and list geometry from `uiLineHeight` and the logical canvas. `Font.getFont`
/// is called and its result discarded, so it has no effect here.
pub fn class_init(layout: &mut UiLayoutState, source: &dyn ResourceSource) {
    // UiLayout.<clinit> discards its sole Font.getFont result; retaining a
    // platform Font here would create state the Java class never publishes.
    layout.main_menu_text_ids_without_load = Some(main_menu_text_ids_without_load());
    layout.main_menu_text_ids_with_load = Some(main_menu_text_ids_with_load());
    layout.site_url = source.application_property("SiteURL");
    layout.list_text_x = 60;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The class initialiser's derived geometry, against the N70 canvas.
    #[test]
    fn the_class_initialiser_derives_the_menu_geometry() {
        let mut layout = UiLayoutState::default();
        class_init(&mut layout, &stalker_platform::MemoryResourceSource::new());
        assert_eq!(UI_LINE_HEIGHT, 15);
        assert_eq!(MENU_TEXT_BAND_HEIGHT, 17);
        assert_eq!(MENU_TRANSITION_CLIP_HEIGHT, 19);
        assert_eq!(MENU_TRANSITION_CLIP_TOP_Y, 208 - 19);
        assert_eq!(MENU_CENTER_X, 88);
        assert_eq!(MENU_BASELINE_Y, 205);
        assert_eq!(LIST_ROW_HEIGHT, 21);
    }

    /// The load entry is the only difference between the two menu tables.
    #[test]
    fn the_two_menu_tables_differ_by_one_entry() {
        let without = main_menu_text_ids_without_load();
        let with = main_menu_text_ids_with_load();
        assert_eq!(without.len() + 1, with.len());
        assert!(!without.contains(&22));
        assert!(with.contains(&22));
    }
}
