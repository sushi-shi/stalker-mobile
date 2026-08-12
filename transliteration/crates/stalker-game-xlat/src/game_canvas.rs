//! Transliterated from `java/src/main/java/defpackage/GameCanvas.java`
//! (original `b.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! The single `Canvas`. It owns the active `Screen`, normalises key codes, and
//! carries the two lifecycle flags the MIDlet and the world simulation both
//! read.
//!
//! `Hud.graphics` and `currentGraphics` are the accepted structural deviation
//! from `docs/TRANSLITERATION.md`: the framebuffer cannot be both owned by the
//! runtime and aliased by a static, so `paint` threads the call sink through the
//! screen instead of publishing it.

use crate::screens::ScreenRef;

pub use crate::input_codes::{key_code, screen_action};

/// `GameCanvas`'s instance and static fields.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameCanvasState {
    /// `activeScreen` -- what `paint` renders and what `keyPressed` routes to.
    pub active_screen: Option<ScreenRef>,
    /// `resumeRepaintPending`; set by `hideNotify` and consumed by `startApp`.
    pub resume_repaint_pending: bool,
    pub hidden: bool,
    /// How many times `repaint()` was called. LCDUI coalesces repaints, so the
    /// count is a call count, not a frame count.
    pub repaint_count: i32,
}

// Keep JVM zero-initialization visible to the Java/Rust declaration AST
// crosswalk; a derive would hide all four values from syn's function body.
#[allow(clippy::derivable_impls)]
impl Default for GameCanvasState {
    fn default() -> Self {
        Self {
            active_screen: None,
            resume_repaint_pending: false,
            hidden: false,
            repaint_count: 0,
        }
    }
}

/// How `keyPressed` delivered a raw device code.
///
/// Three distinct paths, and mixing them misroutes input silently: gameplay
/// never reaches a `Screen` at all, three screens are handed the **raw** device
/// code, and everything else is handed a normalised action. The value `3` means
/// `DIGIT_5` in the raw space and `SOFT_RIGHT` in the normalised one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KeyDelivery {
    /// `InputState.setRawKeyPressed(code, true)`.
    RawInputState(i32),
    /// `activeScreen.keyPressed(code)` with the device code untouched.
    ScreenRaw(i32),
    /// `activeScreen.keyPressed(normalizeKeyCode(code))`.
    ScreenNormalized(i32),
    /// No active screen: the original would throw a `NullPointerException`.
    NoScreen,
}

/// `Canvas.getGameAction(int)`.
///
/// LCDUI's own mapping, which is **device policy and not part of the recovered
/// game**: the N70 maps its navigation cluster and the ITU keypad onto the game
/// actions, another handset need not. The port takes it as a function so a host
/// supplies the real table and the oracle supplies the one the compile harness
/// stubs in.
pub type DeviceGameAction<'a> = &'a dyn Fn(i32) -> i32;

/// `normalizeKeyCode(int)`.
///
/// Three cases the build adds on top of LCDUI, then delegation. The two soft
/// keys have no standard game action at all, so 3 and 4 are chosen out of the
/// range MIDP leaves free.
pub fn normalize_key_code(raw_key_code: i32, device_game_action: DeviceGameAction<'_>) -> i32 {
    match raw_key_code {
        key_code::SOFT_RIGHT => screen_action::SOFT_RIGHT,
        key_code::SOFT_LEFT => screen_action::SOFT_LEFT,
        key_code::NAV_FIRE => screen_action::FIRE,
        _ => device_game_action(raw_key_code),
    }
}

/// `getGameAction(int)` -- the `Canvas` override.
///
/// Covers the two soft keys but **not** `NAV_FIRE`, unlike `normalizeKeyCode`,
/// so the two entry points disagree about the centre key. Anything asking the
/// canvas for a game action gets LCDUI's answer for -5; anything going through
/// `normalizeKeyCode` gets `FIRE`.
pub fn get_game_action(raw_key_code: i32, device_game_action: DeviceGameAction<'_>) -> i32 {
    if raw_key_code == key_code::SOFT_RIGHT || raw_key_code == key_code::SOFT_LEFT {
        return if raw_key_code == key_code::SOFT_RIGHT {
            screen_action::SOFT_RIGHT
        } else {
            screen_action::SOFT_LEFT
        };
    }
    device_game_action(raw_key_code)
}

/// `keyPressed(int)`'s dispatch, without performing the delivery.
///
/// `MainMenuScreen`, `PlayerNameScreen` and `DebugScreen` receive the raw code
/// because all three switch on `KeyCode` rather than `ScreenAction`; every other
/// screen switches on the normalised action.
pub fn classify_key_pressed(
    active_screen: Option<ScreenRef>,
    raw_key_code: i32,
    device_game_action: DeviceGameAction<'_>,
) -> KeyDelivery {
    match active_screen {
        None => {
            // Java evaluates the argument to
            // `activeScreen.keyPressed(normalizeKeyCode(i))` before the
            // virtual invocation discovers that `activeScreen` is null.
            // Preserve that host call and its exception precedence.
            let _ = normalize_key_code(raw_key_code, device_game_action);
            KeyDelivery::NoScreen
        }
        Some(ScreenRef::Gameplay) => KeyDelivery::RawInputState(raw_key_code),
        Some(ScreenRef::MainMenu) | Some(ScreenRef::PlayerName) | Some(ScreenRef::Debug) => {
            KeyDelivery::ScreenRaw(raw_key_code)
        }
        Some(_) => {
            KeyDelivery::ScreenNormalized(normalize_key_code(raw_key_code, device_game_action))
        }
    }
}

/// `keyReleased(int)`.
///
/// The gameplay branch calls `normalizeKeyCode` and **discards the result**, so
/// the branch has no effect at all; only the unconditional
/// `setRawKeyPressed(code, false)` matters. Preserved because the call is real
/// bytecode and other lineages do use its value.
pub fn key_released(
    active_screen: Option<ScreenRef>,
    raw_key_code: i32,
    device_game_action: DeviceGameAction<'_>,
) -> i32 {
    if active_screen == Some(ScreenRef::Gameplay) {
        let _ = normalize_key_code(raw_key_code, device_game_action);
    }
    raw_key_code
}

/// `repaint()`.
pub fn repaint(canvas: &mut GameCanvasState) {
    canvas.repaint_count = canvas.repaint_count.wrapping_add(1);
}

/// `hideNotify()`.
///
/// Guarded by `hidden`, so a second hide before a show does nothing. Note it
/// tests `AudioManager.soundEnabled` before stopping, while `Application.pauseApp`
/// -- which does the same job for the MIDlet lifecycle -- stops unconditionally.
pub fn hide_notify(
    canvas: &mut GameCanvasState,
    audio: &mut crate::audio_manager::AudioManagerState,
    input: &mut crate::input_state::InputState,
    simulation_paused: &mut bool,
) {
    if canvas.hidden {
        return;
    }
    canvas.resume_repaint_pending = true;
    *simulation_paused = true;
    if audio.sound_enabled {
        crate::audio_manager::stop(audio);
    }
    canvas.hidden = true;
    input.clear_mapped_key_flags();
    // System.gc()
    // super.hideNotify() -- the LCDUI base hook has no additional game state.
}

/// `showNotify()`.
///
/// Unguarded, unlike `hideNotify`, and it clears `resumeRepaintPending` -- so a
/// show that arrives before `startApp` consumes the flag makes `startApp`'s
/// whole body dead for that cycle.
pub fn show_notify(canvas: &mut GameCanvasState, simulation_paused: &mut bool) {
    canvas.hidden = false;
    *simulation_paused = false;
    canvas.resume_repaint_pending = false;
    // System.gc()
    // super.showNotify() -- the LCDUI base hook has no additional game state.
    repaint(canvas);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The compile harness's `Canvas.getGameAction`, which answers 0 for
    /// everything. A device answers otherwise; that is device policy.
    fn stubbed_action(_code: i32) -> i32 {
        0
    }

    #[test]
    fn the_three_extended_codes_bypass_lcdui() {
        assert_eq!(
            normalize_key_code(key_code::SOFT_RIGHT, &stubbed_action),
            screen_action::SOFT_RIGHT
        );
        assert_eq!(
            normalize_key_code(key_code::SOFT_LEFT, &stubbed_action),
            screen_action::SOFT_LEFT
        );
        assert_eq!(
            normalize_key_code(key_code::NAV_FIRE, &stubbed_action),
            screen_action::FIRE
        );
        assert_eq!(normalize_key_code(-4, &stubbed_action), 0, "delegated");
    }

    /// `getGameAction` and `normalizeKeyCode` disagree about the centre key.
    #[test]
    fn the_two_entry_points_disagree_about_nav_fire() {
        assert_eq!(
            normalize_key_code(key_code::NAV_FIRE, &stubbed_action),
            screen_action::FIRE
        );
        assert_eq!(
            get_game_action(key_code::NAV_FIRE, &stubbed_action),
            0,
            "not special-cased here"
        );
        for code in [key_code::SOFT_LEFT, key_code::SOFT_RIGHT] {
            assert_eq!(
                get_game_action(code, &stubbed_action),
                normalize_key_code(code, &stubbed_action),
            );
        }
    }

    /// Three screens see raw codes, gameplay sees none, the rest see actions.
    #[test]
    fn the_delivery_path_depends_on_the_active_screen() {
        let raw = key_code::SOFT_RIGHT;
        assert_eq!(
            classify_key_pressed(Some(ScreenRef::Gameplay), raw, &stubbed_action),
            KeyDelivery::RawInputState(raw)
        );
        for screen in [ScreenRef::MainMenu, ScreenRef::PlayerName, ScreenRef::Debug] {
            assert_eq!(
                classify_key_pressed(Some(screen), raw, &stubbed_action),
                KeyDelivery::ScreenRaw(raw),
                "{screen:?}"
            );
        }
        for screen in [
            ScreenRef::ListMenu,
            ScreenRef::Settings,
            ScreenRef::SaveSlot,
            ScreenRef::Information,
            ScreenRef::ConfirmationDialog,
            ScreenRef::Loading,
        ] {
            assert_eq!(
                classify_key_pressed(Some(screen), raw, &stubbed_action),
                KeyDelivery::ScreenNormalized(screen_action::SOFT_RIGHT),
                "{screen:?}"
            );
        }
        assert_eq!(
            classify_key_pressed(None, raw, &stubbed_action),
            KeyDelivery::NoScreen
        );
    }

    /// Hiding twice is a no-op; showing always runs and clears the flag.
    #[test]
    fn the_hide_guard_makes_the_second_hide_inert() {
        let mut canvas = GameCanvasState::default();
        let mut audio = crate::audio_manager::AudioManagerState::default();
        let mut input = crate::input_state::InputState::new();
        let mut paused = false;

        hide_notify(&mut canvas, &mut audio, &mut input, &mut paused);
        assert!(canvas.hidden && canvas.resume_repaint_pending && paused);

        canvas.resume_repaint_pending = false;
        hide_notify(&mut canvas, &mut audio, &mut input, &mut paused);
        assert!(!canvas.resume_repaint_pending, "second hide did nothing");

        show_notify(&mut canvas, &mut paused);
        assert!(!canvas.hidden && !canvas.resume_repaint_pending && !paused);
        assert_eq!(canvas.repaint_count, 1);
    }
}
