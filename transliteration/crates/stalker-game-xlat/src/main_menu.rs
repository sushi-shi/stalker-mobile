//! `MainMenuScreen`, transliterated.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! A horizontal label carousel whose entry list depends on whether any player
//! profile exists, plus an `activate` that doubles as the application's exit
//! and resume path.

use stalker_jvm::math::{iadd, isub};
use stalker_jvm::{JavaError, JavaResult};

use crate::bitmap_font::{self, BitmapFontState, DrawCall};
use crate::resource_manager::{image_slot, ResourceManagerState};
use crate::screens::ScreenRef;
use crate::ui_layout::{
    MainMenuTextTable, UiLayoutState, MENU_BASELINE_Y, MENU_CENTER_X, MENU_TRANSITION_CLIP_HEIGHT,
    MENU_TRANSITION_CLIP_TOP_Y,
};

/// `MainMenuContext`.
pub mod main_menu_context {
    pub const REJECT: i8 = 0;
    pub const SHOW_WITH_MUSIC: i8 = 1;
    pub const EXIT_APPLICATION: i8 = 10;
    pub const RESUME_GAMEPLAY: i8 = 14;
    pub const OPEN_SITE_THEN_EXIT: i8 = 15;
    pub const DISABLE_SOUND: i8 = 16;
}

/// `MenuAnimationState`.
pub mod menu_animation_state {
    pub const SCROLL_FORWARD: i32 = 2;
    pub const SCROLL_BACKWARD: i32 = 3;
    pub const STABLE: i32 = 4;
    pub const DEFERRED_CONSTRUCTION: i32 = 5;
}

/// Identity of one of the two immutable main-menu table families.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MenuVariant {
    WithoutProfiles,
    #[default]
    WithProfiles,
}

/// `MainMenuScreen`'s carousel and animation state.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MainMenuScreen {
    pub selected_index: i32,
    pub previous_selected_index: i32,
    pub first_selectable_index: i32,
    pub menu_item_count: i32,
    pub animation_state: i32,
    pub outgoing_label_x: i32,
    pub incoming_label_x: i32,
    /// `destinationsWithProfiles` / `destinationsWithoutProfiles` -- statics,
    /// but built by `initialize()` out of `UiLayout`, so they are null until
    /// the application has published its screens.
    pub destinations_with_profiles: Option<Vec<ScreenRef>>,
    pub destinations_without_profiles: Option<Vec<ScreenRef>>,
    /// Identity shared by `activeDestinationScreens` and
    /// `activeDestinationContexts`. Java stores two array references, but its
    /// private methods only ever select the same family for both. `None`
    /// preserves the constructor state where the screen reference is null;
    /// the context accessor derives Java's already-selected with-profile
    /// table in that state.
    pub active_destination_variant: Option<MenuVariant>,
}

/// `contextsWithProfiles` -- the activation context each menu row routes with
/// once at least one profile exists. Eight rows; the third is the extra "load"
/// entry.
pub const CONTEXTS_WITH_PROFILES: [i8; 8] = [4, 9, 10, 1, 1, 2, 15, 3];

/// `contextsWithoutProfiles` -- the same list without the load row.
pub const CONTEXTS_WITHOUT_PROFILES: [i8; 7] = [4, 9, 1, 1, 2, 15, 3];

/// `logicalWidth`.
pub const LOGICAL_WIDTH: i32 = 176;

/// `logicalHeight`. Both are plain field initialisers on `MainMenuScreen`; the
/// N70 canvas is 176x208 and `java/reconstruction/builds.toml` records the geometry
/// each build ships.
pub const LOGICAL_HEIGHT: i32 = 208;

/// The label colour, `graphics.setColor(15637809)` -- 0xEE9E31, an amber.
pub const MENU_LABEL_COLOR: i32 = 15_637_809;

/// The label anchor, `BitmapFont.drawText(..., 9)`.
///
/// 9 is `HCENTER | RIGHT`, which sets both horizontal bits. MIDP would reject
/// that; `BitmapFont` has its own anchor handling and accepts it, so the value
/// is preserved rather than normalised to one bit.
pub const MENU_LABEL_ANCHOR: i32 = 9;

/// Pixels both labels slide per rendered frame during a transition.
pub const MENU_SLIDE_STEP: i32 = 20;

impl MainMenuScreen {
    /// `MainMenuScreen()`.
    ///
    /// The field initialisers plus the constructor body: `firstSelectableIndex`
    /// is 1 and `selectedIndex` copies it, so **row 0 is never selectable**;
    /// `outgoingLabelX` starts at the menu centre. The constructor busy-waits
    /// 50 ms between writing `animationState = -1` and `STABLE` -- the wait is
    /// frame pacing, not state, and is left to the host's clock.
    pub fn new(_layout: &UiLayoutState) -> Self {
        let first_selectable_index = 1;
        Self {
            first_selectable_index,
            selected_index: first_selectable_index,
            outgoing_label_x: MENU_CENTER_X,
            animation_state: menu_animation_state::STABLE,
            ..Default::default()
        }
    }

    /// `initialize()`.
    ///
    /// Builds the two destination tables out of `UiLayout` and points the
    /// active one at the with-profiles table regardless of whether a profile
    /// exists -- `selectMenuVariant` corrects that on the first activation.
    ///
    /// Row 6 in both tables is `this`, the menu itself; routing there with
    /// context 15 is what makes `OPEN_SITE_THEN_EXIT` re-enter `activate`.
    pub fn initialize(&mut self) {
        self.destinations_without_profiles = Some(vec![
            ScreenRef::Loading,
            ScreenRef::Loading,
            ScreenRef::Settings,
            ScreenRef::Information,
            ScreenRef::Information,
            ScreenRef::MainMenu,
            ScreenRef::ConfirmationDialog,
        ]);
        self.destinations_with_profiles = Some(vec![
            ScreenRef::Loading,
            ScreenRef::Loading,
            ScreenRef::Loading,
            ScreenRef::Settings,
            ScreenRef::Information,
            ScreenRef::Information,
            ScreenRef::MainMenu,
            ScreenRef::ConfirmationDialog,
        ]);
        self.active_destination_variant = Some(MenuVariant::WithProfiles);
    }

    /// `selectMenuVariant(boolean)`, minus its `UiLayout` write.
    ///
    /// Swaps in one of two destination tables and re-derives `menuItemCount`
    /// from the chosen table's length, so the carousel's range changes the
    /// moment a first profile is created.
    ///
    /// The selected screen/context/text fields retain table identity rather
    /// than copying any of the three arrays.
    pub fn select_menu_variant(
        &mut self,
        has_profiles: bool,
        layout: &mut UiLayoutState,
    ) -> JavaResult<()> {
        let variant = if has_profiles {
            MenuVariant::WithProfiles
        } else {
            MenuVariant::WithoutProfiles
        };
        self.active_destination_variant = Some(variant);
        layout.current_main_menu_text_table = Some(match variant {
            MenuVariant::WithProfiles => MainMenuTextTable::WithLoad,
            MenuVariant::WithoutProfiles => MainMenuTextTable::WithoutLoad,
        });
        self.menu_item_count = self
            .active_destination_screens()
            .ok_or(JavaError::NullPointer)?
            .len() as i32;
        Ok(())
    }

    /// Resolves Java's active destination-screen array reference.
    pub fn active_destination_screens(&self) -> Option<&[ScreenRef]> {
        match self.active_destination_variant? {
            MenuVariant::WithProfiles => self.destinations_with_profiles.as_deref(),
            MenuVariant::WithoutProfiles => self.destinations_without_profiles.as_deref(),
        }
    }

    /// Resolves Java's non-null active destination-context array reference.
    pub fn active_destination_contexts(&self) -> &'static [i8] {
        match self
            .active_destination_variant
            .unwrap_or(MenuVariant::WithProfiles)
        {
            MenuVariant::WithProfiles => &CONTEXTS_WITH_PROFILES,
            MenuVariant::WithoutProfiles => &CONTEXTS_WITHOUT_PROFILES,
        }
    }

    /// `moveNext()`.
    ///
    /// Refuses while a forward scroll is already running, so holding right does
    /// not skip entries. Reversing mid-scroll **swaps** the two label positions
    /// with the add/subtract idiom (`a += b; b = a - b; a -= b`) rather than a
    /// temporary, so the outgoing label continues from where the incoming one
    /// had reached.
    pub fn move_next(&mut self) {
        if self.animation_state == menu_animation_state::SCROLL_FORWARD {
            return;
        }
        self.previous_selected_index = self.selected_index;
        if self.selected_index == isub(self.menu_item_count, 1) {
            self.selected_index = self.first_selectable_index;
        } else {
            self.selected_index = iadd(self.selected_index, 1);
        }
        if self.animation_state == menu_animation_state::SCROLL_BACKWARD {
            self.swap_label_positions();
        } else {
            self.incoming_label_x = iadd(LOGICAL_WIDTH, self.outgoing_label_x);
        }
        self.animation_state = menu_animation_state::SCROLL_FORWARD;
    }

    /// `movePrevious()`.
    pub fn move_previous(&mut self) {
        if self.animation_state == menu_animation_state::SCROLL_BACKWARD {
            return;
        }
        self.previous_selected_index = self.selected_index;
        if self.selected_index == self.first_selectable_index {
            self.selected_index = isub(self.menu_item_count, 1);
        } else {
            self.selected_index = isub(self.selected_index, 1);
        }
        if self.animation_state == menu_animation_state::SCROLL_FORWARD {
            self.swap_label_positions();
        } else {
            self.incoming_label_x = iadd(-LOGICAL_WIDTH, self.outgoing_label_x);
        }
        self.animation_state = menu_animation_state::SCROLL_BACKWARD;
    }

    /// The add/subtract swap both movers use.
    fn swap_label_positions(&mut self) {
        self.outgoing_label_x = iadd(self.outgoing_label_x, self.incoming_label_x);
        self.incoming_label_x = isub(self.outgoing_label_x, self.incoming_label_x);
        self.outgoing_label_x = isub(self.outgoing_label_x, self.incoming_label_x);
    }

    /// `keyPressed(int)`.
    pub fn key_pressed(&mut self, action: i32) -> bool {
        use crate::screen_state::key_code;
        match action {
            key_code::NAV_FIRE | key_code::DIGIT_5 => return true,
            key_code::NAV_RIGHT | key_code::DIGIT_6 => self.move_next(),
            key_code::NAV_LEFT | key_code::DIGIT_4 => self.move_previous(),
            _ => {}
        }
        false
    }

    /// `render(Graphics)`.
    ///
    /// The animation state selects which of the three bodies runs;
    /// `DEFERRED_CONSTRUCTION` builds a `LoadingScreen` mid-frame and draws
    /// nothing, which is why a frame in that state produces an empty call list
    /// rather than a blank screen.
    pub fn render(
        &mut self,
        font: &BitmapFontState,
        layout: &UiLayoutState,
        resources: &ResourceManagerState,
        calls: &mut Vec<DrawCall>,
    ) -> JavaResult<bool> {
        let request_repaint = match self.animation_state {
            menu_animation_state::SCROLL_FORWARD => {
                self.render_forward(font, layout, resources, calls)?;
                true
            }
            menu_animation_state::SCROLL_BACKWARD => {
                self.render_backward(font, layout, resources, calls)?;
                true
            }
            menu_animation_state::STABLE => {
                self.render_stable(font, layout, resources, calls)?;
                false
            }
            menu_animation_state::DEFERRED_CONSTRUCTION => {
                // `new LoadingScreen(ResourceManager.images[ImageSlot.SPLASH])`
                // constructs and immediately discards an object whose fields
                // never escape this expression.
                self.animation_state = menu_animation_state::STABLE;
                false
            }
            _ => false,
        };
        Ok(request_repaint)
    }

    /// The menu atlas, named the way a recorded `drawImage` names it.
    fn menu_image(resources: &ResourceManagerState) -> JavaResult<&str> {
        resources.images[image_slot::MENU_ONLY]
            .as_deref()
            .ok_or(JavaError::NullPointer)
    }

    /// `renderStable(Graphics)`.
    fn render_stable(
        &self,
        font: &BitmapFontState,
        layout: &UiLayoutState,
        resources: &ResourceManagerState,
        calls: &mut Vec<DrawCall>,
    ) -> JavaResult<()> {
        calls.push("setColor 0".to_string());
        calls.push(format!("fillRect 0 0 {LOGICAL_WIDTH} {LOGICAL_HEIGHT}"));
        calls.push(format!(
            "drawImage {} {} {} 3",
            Self::menu_image(resources)?,
            LOGICAL_WIDTH >> 1,
            LOGICAL_HEIGHT >> 1
        ));
        calls.push(format!("setColor {MENU_LABEL_COLOR}"));
        let text_id = self.current_text_id(layout, self.selected_index)?;
        bitmap_font::draw_text(
            font,
            calls,
            0,
            text_id,
            MENU_CENTER_X,
            MENU_BASELINE_Y,
            MENU_LABEL_ANCHOR,
        )?;
        Ok(())
    }

    /// `renderForward(Graphics)`.
    ///
    /// Both labels slide left by 20 per frame until the incoming one reaches
    /// the centre. The original also busy-waits 1 ms here; the wait is frame
    /// pacing, not state, so it is left to the host's clock rather than burned
    /// inside a pure render.
    fn render_forward(
        &mut self,
        font: &BitmapFontState,
        layout: &UiLayoutState,
        resources: &ResourceManagerState,
        calls: &mut Vec<DrawCall>,
    ) -> JavaResult<()> {
        self.incoming_label_x = isub(self.incoming_label_x, MENU_SLIDE_STEP);
        self.outgoing_label_x = isub(self.outgoing_label_x, MENU_SLIDE_STEP);
        self.render_transition(font, layout, resources, calls)?;
        if self.incoming_label_x < MENU_CENTER_X {
            self.outgoing_label_x = MENU_CENTER_X;
            self.animation_state = menu_animation_state::STABLE;
        }
        Ok(())
    }

    /// `renderBackward(Graphics)`. The same body with the sign flipped and the
    /// settling comparison reversed.
    fn render_backward(
        &mut self,
        font: &BitmapFontState,
        layout: &UiLayoutState,
        resources: &ResourceManagerState,
        calls: &mut Vec<DrawCall>,
    ) -> JavaResult<()> {
        self.incoming_label_x = iadd(self.incoming_label_x, MENU_SLIDE_STEP);
        self.outgoing_label_x = iadd(self.outgoing_label_x, MENU_SLIDE_STEP);
        self.render_transition(font, layout, resources, calls)?;
        if self.incoming_label_x > MENU_CENTER_X {
            self.outgoing_label_x = MENU_CENTER_X;
            self.animation_state = menu_animation_state::STABLE;
        }
        Ok(())
    }

    /// The body `renderForward` and `renderBackward` share verbatim.
    ///
    /// Note it does **not** clear the background: the transition clip is a
    /// band, and only the atlas is redrawn inside it. Adding a `fillRect` here
    /// would be a plausible-looking change that erases the frame around the
    /// band.
    fn render_transition(
        &self,
        font: &BitmapFontState,
        layout: &UiLayoutState,
        resources: &ResourceManagerState,
        calls: &mut Vec<DrawCall>,
    ) -> JavaResult<()> {
        calls.push(format!(
            "setClip 0 {} {LOGICAL_WIDTH} {}",
            MENU_TRANSITION_CLIP_TOP_Y, MENU_TRANSITION_CLIP_HEIGHT
        ));
        calls.push(format!(
            "drawImage {} {} {} 3",
            Self::menu_image(resources)?,
            LOGICAL_WIDTH >> 1,
            LOGICAL_HEIGHT >> 1
        ));
        calls.push(format!("setColor {MENU_LABEL_COLOR}"));
        let selected_text_id = self.current_text_id(layout, self.selected_index)?;
        bitmap_font::draw_text(
            font,
            calls,
            0,
            selected_text_id,
            self.incoming_label_x,
            MENU_BASELINE_Y,
            MENU_LABEL_ANCHOR,
        )?;
        let previous_text_id = self.current_text_id(layout, self.previous_selected_index)?;
        bitmap_font::draw_text(
            font,
            calls,
            0,
            previous_text_id,
            self.outgoing_label_x,
            MENU_BASELINE_Y,
            MENU_LABEL_ANCHOR,
        )?;
        calls.push(format!("setClip 0 0 {LOGICAL_WIDTH} {LOGICAL_HEIGHT}"));
        Ok(())
    }

    /// `UiLayout.currentMainMenuTextIds[index]`.
    ///
    /// The original indexes the array directly: a null table is a
    /// `NullPointerException` and a stale index is an
    /// `ArrayIndexOutOfBoundsException` at this exact argument-evaluation
    /// point.
    fn current_text_id(&self, layout: &UiLayoutState, index: i32) -> JavaResult<i32> {
        let ids = layout
            .current_main_menu_text_ids()
            .ok_or(JavaError::NullPointer)?;
        if index < 0 || index as usize >= ids.len() {
            return Err(JavaError::ArrayIndexOutOfBounds {
                index,
                length: ids.len() as i32,
            });
        }
        Ok(ids[index as usize] as i32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen_state::key_code;

    fn menu() -> MainMenuScreen {
        let mut screen = MainMenuScreen {
            animation_state: menu_animation_state::STABLE,
            ..Default::default()
        };
        screen.initialize();
        let mut layout = layout();
        screen.select_menu_variant(true, &mut layout).unwrap();
        screen
    }

    fn layout() -> UiLayoutState {
        let mut layout = UiLayoutState::default();
        let source = stalker_platform::MemoryResourceSource::new();
        crate::ui_layout::class_init(&mut layout, &source);
        layout
    }

    fn runtime() -> crate::application::Runtime {
        let mut game = crate::Game::new();
        crate::ui_layout::class_init(
            &mut game.ui_layout,
            &stalker_platform::MemoryResourceSource::new(),
        );
        let mut runtime = crate::application::Runtime::new(game);
        runtime.main_menu = MainMenuScreen::new(&runtime.layout);
        runtime.main_menu.initialize();
        runtime
    }

    /// Creating a first profile lengthens the menu.
    #[test]
    fn the_entry_count_follows_the_profile_table() {
        let mut screen = MainMenuScreen::default();
        screen.initialize();
        let mut layout = layout();
        screen.select_menu_variant(false, &mut layout).unwrap();
        assert_eq!(screen.menu_item_count, 7);
        screen.select_menu_variant(true, &mut layout).unwrap();
        assert_eq!(screen.menu_item_count, 8);
    }

    /// Four contexts refuse activation because they are transitions away.
    #[test]
    fn the_transition_contexts_refuse_to_activate() {
        for (context, accepted) in [
            (main_menu_context::REJECT, false),
            (main_menu_context::SHOW_WITH_MUSIC, true),
            (main_menu_context::EXIT_APPLICATION, false),
            (main_menu_context::RESUME_GAMEPLAY, false),
            (main_menu_context::OPEN_SITE_THEN_EXIT, false),
            (main_menu_context::DISABLE_SOUND, true),
        ] {
            let mut runtime = runtime();
            runtime.app.player_count = 1;
            assert_eq!(
                crate::application::activate_main_menu(&mut runtime, context).unwrap(),
                accepted,
                "context {context}"
            );
        }
    }

    /// The site context falls through into resume: it does *both*.
    #[test]
    fn opening_the_site_also_resumes_gameplay() {
        let mut site = runtime();
        crate::application::activate_main_menu(&mut site, main_menu_context::OPEN_SITE_THEN_EXIT)
            .unwrap();
        assert_eq!(site.app.platform_request_count, 1);
        crate::application::complete_platform_request(&mut site, true);
        assert_eq!(site.app.save_settings_count, 1);
        assert_eq!(site.app.notify_destroyed_count, 1);
        assert_eq!(site.canvas.active_screen, Some(ScreenRef::Gameplay));

        // Exiting does not resume -- that case does break.
        let mut exit = runtime();
        crate::application::activate_main_menu(&mut exit, main_menu_context::EXIT_APPLICATION)
            .unwrap();
        assert_eq!(exit.app.save_settings_count, 1);
        assert_eq!(exit.app.notify_destroyed_count, 2);
        assert_ne!(exit.canvas.active_screen, Some(ScreenRef::Gameplay));
    }

    /// Only the sound-disable context rewrites the audio setting.
    #[test]
    fn only_one_context_disables_the_sound() {
        let mut disabling = runtime();
        assert!(crate::application::activate_main_menu(
            &mut disabling,
            main_menu_context::DISABLE_SOUND,
        )
        .unwrap());
        assert_eq!(disabling.audio.sound_setting, 0);
        assert!(!disabling.audio.sound_enabled);
        assert_eq!(disabling.app.save_settings_count, 1);

        let mut showing = runtime();
        crate::application::activate_main_menu(&mut showing, main_menu_context::SHOW_WITH_MUSIC)
            .unwrap();
        assert_eq!(showing.audio.sound_setting, 1);
        assert_eq!(
            showing.audio.active_player_index,
            crate::audio_manager::sound_id::MENU_MUSIC
        );
    }

    /// Both directions wrap, between `firstSelectableIndex` and the last entry.
    #[test]
    fn the_carousel_wraps_between_the_first_selectable_and_the_last() {
        let mut screen = menu();
        screen.first_selectable_index = 1;
        screen.selected_index = 7;
        screen.move_next();
        assert_eq!(screen.selected_index, 1, "wraps to the first selectable");

        screen.animation_state = menu_animation_state::STABLE;
        screen.move_previous();
        assert_eq!(screen.selected_index, 7, "wraps back to the last");
    }

    /// A scroll already running in the same direction is ignored, so holding a
    /// key does not skip entries.
    #[test]
    fn a_scroll_in_progress_blocks_the_same_direction() {
        let mut screen = menu();
        screen.selected_index = 0;
        screen.move_next();
        assert_eq!(screen.selected_index, 1);
        screen.move_next();
        assert_eq!(screen.selected_index, 1, "still scrolling forward");

        // The opposite direction is allowed and reverses.
        screen.move_previous();
        assert_eq!(screen.selected_index, 0);
        screen.move_previous();
        assert_eq!(screen.selected_index, 0, "still scrolling backward");
    }

    /// Reversing mid-scroll swaps the label positions rather than resetting
    /// them, so the labels continue from where they had reached.
    #[test]
    fn reversing_mid_scroll_swaps_the_label_positions() {
        let mut screen = menu();
        screen.outgoing_label_x = 30;
        screen.incoming_label_x = 0;
        screen.selected_index = 1;

        screen.move_next();
        assert_eq!(screen.incoming_label_x, LOGICAL_WIDTH + 30, "fresh scroll");
        let (out, incoming) = (screen.outgoing_label_x, screen.incoming_label_x);

        screen.move_previous();
        assert_eq!(
            (screen.outgoing_label_x, screen.incoming_label_x),
            (incoming, out),
            "swapped, not reset"
        );
    }

    /// The add/subtract idiom is a real swap for every pair, including ones
    /// that would overflow a naive sum.
    #[test]
    fn the_add_subtract_swap_is_faithful() {
        for (a, b) in [
            (0i32, 0i32),
            (5, 9),
            (-30, 176),
            (i32::MAX, 1),
            (i32::MIN, -1),
        ] {
            let mut screen = MainMenuScreen {
                outgoing_label_x: a,
                incoming_label_x: b,
                ..Default::default()
            };
            screen.swap_label_positions();
            assert_eq!(
                (screen.outgoing_label_x, screen.incoming_label_x),
                (b, a),
                "swapping {a} and {b}"
            );
        }
    }

    /// The digit keys mirror the navigation cluster, and fire activates.
    #[test]
    fn the_keys_map_onto_the_movers() {
        let mut fired = menu();
        fired.selected_index = 3;
        assert!(fired.key_pressed(key_code::NAV_FIRE));

        let mut digits = menu();
        assert!(!digits.key_pressed(key_code::DIGIT_6));
        let mut arrows = menu();
        assert!(!arrows.key_pressed(key_code::NAV_RIGHT));
        assert_eq!(digits.selected_index, arrows.selected_index);

        let mut back = menu();
        assert!(!back.key_pressed(key_code::DIGIT_4));
        assert_eq!(back.selected_index, menu().menu_item_count - 1);
    }
}
