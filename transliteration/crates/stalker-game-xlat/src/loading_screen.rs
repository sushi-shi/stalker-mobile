//! `LoadingScreen`, transliterated.
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! The startup splash and every "saving..." interstitial, driven by four
//! parallel tables indexed by activation context.

use stalker_platform::Clock;

use crate::interval_timer::{IntervalTimer, ONE_SHOT_EXPIRED};

/// The constructor's `new IntervalTimer(false, 3000)`.
pub const MINIMUM_SPLASH_MILLIS: i64 = 3000;

/// `LoadingContext`. Five of the eleven table slots have no name: contexts
/// 1, 2, 4, 7 and 8 are present in the tables but never referenced by a named
/// constant.
pub mod loading_context {
    pub const STARTUP_SPLASH: i8 = 0;
    pub const SAVE_SETTINGS: i8 = 3;
    pub const SAVE_PROFILES_TO_GAMEPLAY: i8 = 5;
    pub const SAVE_PROFILES_TO_SETTINGS: i8 = 6;
    pub const START_NEW_GAME: i8 = 9;
    pub const LOAD_SAVED_GAME: i8 = 10;
    pub const COUNT: usize = 11;
}

/// `LoadingScreenMode`.
pub mod loading_screen_mode {
    pub const SPLASH: i8 = 1;
    pub const TEXT_LOADING: i8 = 2;
}

/// The four parallel tables, verbatim.
pub const SCREEN_MODE_BY_CONTEXT: [i8; loading_context::COUNT] = [1, 2, 2, 2, 2, 2, 2, 2, 2, 2, 2];
pub const RESOURCE_ACTION_BY_CONTEXT: [i8; loading_context::COUNT] =
    [0, 3, 6, 4, 7, 5, 5, 9, 10, 11, 12];
pub const RETURN_CONTEXT_BY_CONTEXT: [i8; loading_context::COUNT] =
    [1, 2, 2, 1, 14, 14, 1, 14, 14, 14, 14];

/// The one continuation produced by a `render` call.
///
/// Java performs these operations before `render` returns. The native host
/// must briefly regain control while the splash timer is pending and when a
/// resource action needs RMS or the loaded world, so the action crosses that
/// seam as an ephemeral return value. It is deliberately not retained on the
/// screen: retaining and replaying a list here used to reorder Java effects.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoadingAction {
    None,
    RequestRepaint,
    BootstrapResourcesAndScreens,
    FinishStartupTransition,
    TextTransition,
}

/// `LoadingScreen`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LoadingScreen {
    pub screen_mode: i8,
    pub resource_action: i8,
    pub return_context: i8,
    /// `returnScreen`, read from the same table `returnContext` comes from and
    /// left untouched by the splash context.
    pub return_screen: Option<crate::screens::ScreenRef>,
    /// Java's mutable static `returnScreensByActivationContext`. It is null
    /// until `initialize()` runs; making it an unconditional Rust constant
    /// erased that lifecycle boundary and the corresponding null failure.
    pub return_screens_by_activation_context:
        Option<[Option<crate::screens::ScreenRef>; loading_context::COUNT]>,
    pub startup_paint_count: i8,
    /// The recording label of the `Image` the constructor was handed. Cleared
    /// to `null` after `bootstrapResourcesAndScreens`' timer loop, which is why
    /// the splash is only ever drawn by the two paints before that wait.
    pub startup_splash_label: Option<String>,
    /// `minimumSplashDeadlineTimer` -- a nonrepeating 3000 ms timer. It is
    /// armed only after the second splash paint has finished bootstrapping the
    /// resource tables, exactly where Java first calls `poll()`.
    minimum_splash_deadline_timer: IntervalTimer,
}

impl Default for LoadingScreen {
    /// The declared field initialisers. `screenMode` starts at **1**, the
    /// splash, before any activation; everything else is the JVM's zero. The
    /// splash label defaults to the recording stub's name for a null `Image`.
    fn default() -> Self {
        Self {
            screen_mode: loading_screen_mode::SPLASH,
            resource_action: 0,
            return_context: 0,
            return_screen: None,
            return_screens_by_activation_context: None,
            startup_paint_count: 0,
            startup_splash_label: None,
            minimum_splash_deadline_timer: IntervalTimer::new(false, MINIMUM_SPLASH_MILLIS),
        }
    }
}

impl LoadingScreen {
    /// `LoadingScreen(Image)`.
    pub fn new(startup_splash_label: String) -> Self {
        Self {
            startup_splash_label: Some(startup_splash_label),
            ..Self::default()
        }
    }

    /// `initialize()` builds Java's static return-screen table after all
    /// `UiLayout` screen references have been published. The Rust screen
    /// identities are enum values, while nullable entries and the table's
    /// pre-initialization null state remain observable.
    pub fn initialize(&mut self, layout: &crate::ui_layout::UiLayoutState) {
        self.return_screens_by_activation_context = Some([
            layout.main_menu_screen_alias(),
            layout.list_menu_screen,
            layout.list_menu_screen,
            layout.main_menu_screen,
            layout.main_menu_screen_alias(),
            layout.main_menu_screen,
            layout.settings_screen,
            layout.main_menu_screen,
            layout.main_menu_screen,
            layout.main_menu_screen,
            layout.main_menu_screen,
        ]);
    }

    /// `activate(byte)`.
    ///
    /// Context **0 returns before reading the return tables**, so the splash
    /// keeps whatever return screen was there before -- it never needs one,
    /// because its transition is hardcoded.
    pub fn activate(&mut self, context: i8) -> Result<bool, stalker_jvm::JavaError> {
        let slot = usize::try_from(context).map_err(|_| {
            stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                index: context as i32,
                length: loading_context::COUNT as i32,
            }
        })?;
        self.screen_mode = *SCREEN_MODE_BY_CONTEXT.get(slot).ok_or(
            stalker_jvm::JavaError::ArrayIndexOutOfBounds {
                index: context as i32,
                length: loading_context::COUNT as i32,
            },
        )?;
        self.resource_action = RESOURCE_ACTION_BY_CONTEXT[slot];
        if context == 0 {
            return Ok(true);
        }
        let routes = self
            .return_screens_by_activation_context
            .as_ref()
            .ok_or(stalker_jvm::JavaError::NullPointer)?;
        self.return_screen = routes[slot];
        self.return_context = RETURN_CONTEXT_BY_CONTEXT[slot];
        Ok(true)
    }

    /// `render(Graphics)`.
    ///
    /// The splash is shown for **exactly two paints**: the first increments the
    /// counter to 1 and asks for another repaint, while the second reaches 2,
    /// bootstraps, and waits for its 3000 ms timer before routing. The text mode
    /// transitions on its *first* paint and asks for a repaint afterwards, so
    /// the interstitial is drawn once.
    pub fn render(
        &mut self,
        font: &crate::bitmap_font::BitmapFontState,
        calls: &mut Vec<crate::bitmap_font::DrawCall>,
        clock: &dyn Clock,
    ) -> stalker_jvm::JavaResult<LoadingAction> {
        use crate::main_menu::{LOGICAL_HEIGHT, LOGICAL_WIDTH};
        use stalker_jvm::math::{idiv, isub};
        match self.screen_mode {
            loading_screen_mode::SPLASH => {
                // On the handset the second paint is still inside
                // `completeCurrentTransition`, yielding until this timer
                // expires. The native event loop must remain pumpable, so a
                // later paint resumes the same poll. The retained framebuffer
                // is the already-drawn second splash; no third Java paint is
                // invented and `startupPaintCount` stays at two.
                if self.startup_paint_count > 1 {
                    return Ok(self.complete_current_transition(clock));
                }
                let splash = self
                    .startup_splash_label
                    .as_ref()
                    .ok_or(stalker_jvm::JavaError::NullPointer)?;
                calls.push(format!("drawImage {splash} 0 0 0"));
                // `(byte) (startupPaintCount + 1)`: the widened add, narrowed.
                self.startup_paint_count = (self.startup_paint_count as i32 + 1) as i8;
                if self.startup_paint_count <= 1 {
                    Ok(LoadingAction::RequestRepaint)
                } else {
                    Ok(self.complete_current_transition(clock))
                }
            }
            loading_screen_mode::TEXT_LOADING => {
                calls.push("setColor 0".to_string());
                calls.push(format!("fillRect 0 0 {LOGICAL_WIDTH} {LOGICAL_HEIGHT}"));
                crate::bitmap_font::draw_text(
                    font,
                    calls,
                    0,
                    crate::text_id::LOADING_41 as i32,
                    isub(idiv(LOGICAL_WIDTH, 2).expect("constant divisor"), 20),
                    isub(
                        idiv(LOGICAL_HEIGHT, 2).expect("constant divisor"),
                        idiv(crate::bitmap_font::font_height(font, 0)?, 2)
                            .expect("constant divisor"),
                    ),
                    0,
                )?;
                Ok(self.complete_current_transition(clock))
            }
            _ => Ok(LoadingAction::None),
        }
    }

    /// `completeCurrentTransition()`.
    ///
    fn complete_current_transition(&mut self, clock: &dyn Clock) -> LoadingAction {
        match self.screen_mode {
            loading_screen_mode::SPLASH => {
                // `bootstrapResourcesAndScreens` performs the timer's first
                // poll after loading `/d`, the screens, images and settings.
                // Until the host has applied that effect, the timer remains
                // first-poll-pending and the bootstrap must be requested once.
                if self.minimum_splash_deadline_timer.first_poll_pending() {
                    return LoadingAction::BootstrapResourcesAndScreens;
                }
                if self.minimum_splash_deadline_timer.poll(clock) != ONE_SHOT_EXPIRED {
                    return LoadingAction::None;
                }
                LoadingAction::FinishStartupTransition
            }
            loading_screen_mode::TEXT_LOADING => LoadingAction::TextTransition,
            _ => LoadingAction::None,
        }
    }

    /// The first `minimumSplashDeadlineTimer.poll()` at the tail of
    /// `bootstrapResourcesAndScreens()`.
    ///
    /// Java stays in that method and yields until expiration. The host calls
    /// this immediately after the synchronous resource work, then lets later
    /// paints continue polling so the desktop event loop remains responsive.
    pub(crate) fn arm_minimum_splash_deadline(&mut self, clock: &dyn Clock) {
        if self.minimum_splash_deadline_timer.first_poll_pending() {
            let _ = self.minimum_splash_deadline_timer.poll(clock);
        }
    }

    /// Whether the native event loop must resume Java's suspended splash wait.
    ///
    /// The handset remains inside `completeCurrentTransition` and repeatedly
    /// yields until the timer expires. The native host cannot block its window
    /// thread for three seconds, so it returns after arming the same timer and
    /// resumes the continuation when this becomes true. No repaint request is
    /// involved: the original second paint is still the active call.
    pub fn startup_continuation_due(&self, clock: &dyn Clock) -> bool {
        self.screen_mode == loading_screen_mode::SPLASH
            && self.startup_paint_count > 1
            && self
                .minimum_splash_deadline_timer
                .pending_deadline_has_passed(clock)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bitmap_font::BitmapFontState;
    use stalker_platform::VirtualClock;

    /// The interstitial draws text, so a font is needed even where only the
    /// returned continuation is asserted.
    fn font() -> BitmapFontState {
        BitmapFontState::synthetic()
    }

    fn initialize(screen: &mut LoadingScreen) {
        let mut layout = crate::ui_layout::UiLayoutState::default();
        layout.main_menu_screen = Some(crate::screens::ScreenRef::MainMenu);
        layout.list_menu_screen = Some(crate::screens::ScreenRef::ListMenu);
        layout.settings_screen = Some(crate::screens::ScreenRef::Settings);
        screen.initialize(&layout);
    }

    /// Only context 0 is a splash; every other slot is a text interstitial.
    #[test]
    fn only_the_first_context_is_a_splash() {
        for context in 0..loading_context::COUNT as i8 {
            let mut screen = LoadingScreen::default();
            initialize(&mut screen);
            assert_eq!(screen.activate(context), Ok(true));
            let expected = if context == 0 {
                loading_screen_mode::SPLASH
            } else {
                loading_screen_mode::TEXT_LOADING
            };
            assert_eq!(screen.screen_mode, expected, "context {context}");
        }
    }

    /// The splash leaves the return context untouched.
    #[test]
    fn the_splash_never_reads_a_return_context() {
        let mut screen = LoadingScreen {
            return_context: 99,
            ..Default::default()
        };
        screen.activate(loading_context::STARTUP_SPLASH).unwrap();
        assert_eq!(screen.return_context, 99, "returned before reading it");

        initialize(&mut screen);
        screen.activate(loading_context::SAVE_SETTINGS).unwrap();
        assert_eq!(screen.return_context, RETURN_CONTEXT_BY_CONTEXT[3]);
    }

    #[test]
    fn a_non_splash_context_observes_the_uninitialized_static_route_table() {
        let mut screen = LoadingScreen::default();
        assert_eq!(
            screen.activate(loading_context::SAVE_SETTINGS),
            Err(stalker_jvm::JavaError::NullPointer)
        );
        assert_eq!(screen.screen_mode, loading_screen_mode::TEXT_LOADING);
        assert_eq!(
            screen.resource_action,
            RESOURCE_ACTION_BY_CONTEXT[loading_context::SAVE_SETTINGS as usize]
        );
    }

    #[test]
    fn an_unknown_context_is_out_of_bounds() {
        let mut screen = LoadingScreen::default();
        assert!(screen.activate(11).is_err());
        assert!(screen.activate(-1).is_err());
    }

    /// Two paints, then the retained second splash waits for the strict
    /// 3000-millisecond one-shot deadline before the transition is published.
    #[test]
    fn the_splash_is_shown_for_exactly_two_paints() {
        let mut screen = LoadingScreen::new("splash".to_string());
        screen.activate(loading_context::STARTUP_SPLASH).unwrap();
        let clock = VirtualClock::new(0);

        let mut calls = Vec::new();
        assert_eq!(
            screen.render(&font(), &mut calls, &clock),
            Ok(LoadingAction::RequestRepaint)
        );
        assert_eq!(screen.startup_paint_count, 1);

        assert_eq!(
            screen.render(&font(), &mut calls, &clock),
            Ok(LoadingAction::BootstrapResourcesAndScreens)
        );
        assert_eq!(screen.startup_paint_count, 2);
        assert_eq!(calls.len(), 2, "the Java body painted the splash twice");

        // `bootstrapResourcesAndScreens` arms after its resource work. At the
        // exact deadline Java still waits because IntervalTimer uses `>`.
        screen.arm_minimum_splash_deadline(&clock);
        clock.advance(MINIMUM_SPLASH_MILLIS);
        assert_eq!(
            screen.render(&font(), &mut calls, &clock),
            Ok(LoadingAction::None)
        );
        assert_eq!(calls.len(), 2, "the retained frame is not a third paint");

        clock.advance(1);
        assert_eq!(
            screen.render(&font(), &mut calls, &clock),
            Ok(LoadingAction::FinishStartupTransition)
        );
        assert_eq!(screen.startup_paint_count, 2);
    }

    /// A text interstitial transitions on its first paint.
    #[test]
    fn a_text_interstitial_transitions_immediately() {
        let mut screen = LoadingScreen::default();
        initialize(&mut screen);
        screen.activate(loading_context::START_NEW_GAME).unwrap();
        let clock = VirtualClock::new(0);
        let mut calls = Vec::new();
        assert_eq!(
            screen.render(&font(), &mut calls, &clock),
            Ok(LoadingAction::TextTransition)
        );
    }

    /// Two contexts share a resource action, and five slots are unnamed.
    #[test]
    fn the_tables_have_shared_and_unnamed_slots() {
        assert_eq!(
            RESOURCE_ACTION_BY_CONTEXT[5], RESOURCE_ACTION_BY_CONTEXT[6],
            "both profile saves run action 5"
        );
        let named = [0i8, 3, 5, 6, 9, 10];
        let unnamed: Vec<usize> = (0..loading_context::COUNT)
            .filter(|slot| !named.contains(&(*slot as i8)))
            .collect();
        assert_eq!(unnamed, vec![1, 2, 4, 7, 8], "reachable only by raw index");
    }
}
