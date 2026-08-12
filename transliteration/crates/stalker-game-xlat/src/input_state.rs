//! Transliterated from `java/src/main/java/defpackage/InputState.java`
//! (original `af.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.
//!
//! Gameplay input is *polled* from these flags by `GameState.handleGameplayInput`;
//! menu input is event-dispatched through `Screen.keyPressed` instead. Both
//! paths feed `setRawKeyPressed`.

use stalker_platform::Clock;

pub use crate::input_codes::key_code;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputState {
    pub left_held_past_acceleration_threshold: bool,
    pub right_held_past_acceleration_threshold: bool,
    pub up_held_past_acceleration_threshold: bool,
    pub down_held_past_acceleration_threshold: bool,
    pub press_observed_since_clear: bool,
    pub up_key_pressed: bool,
    pub down_key_pressed: bool,
    pub left_key_pressed: bool,
    pub right_key_pressed: bool,
    pub fire_key_pressed: bool,
    pub left_soft_key_pressed: bool,
    pub right_soft_key_pressed: bool,
    pub digit0_pressed: bool,
    pub digit1_pressed: bool,
    pub digit2_pressed: bool,
    pub digit3_pressed: bool,
    pub digit4_pressed: bool,
    pub digit5_pressed: bool,
    pub digit6_pressed: bool,
    pub digit8_pressed: bool,
    pub star_key_pressed: bool,
    pub pound_key_pressed: bool,
    pub left_pressed_at_millis: i64,
    pub right_pressed_at_millis: i64,
    pub up_pressed_at_millis: i64,
    pub down_pressed_at_millis: i64,
}

impl Default for InputState {
    fn default() -> Self {
        Self {
            left_held_past_acceleration_threshold: false,
            right_held_past_acceleration_threshold: false,
            up_held_past_acceleration_threshold: false,
            down_held_past_acceleration_threshold: false,
            press_observed_since_clear: false,
            up_key_pressed: false,
            down_key_pressed: false,
            left_key_pressed: false,
            right_key_pressed: false,
            fire_key_pressed: false,
            left_soft_key_pressed: false,
            right_soft_key_pressed: false,
            digit0_pressed: false,
            digit1_pressed: false,
            digit2_pressed: false,
            digit3_pressed: false,
            digit4_pressed: false,
            digit5_pressed: false,
            digit6_pressed: false,
            digit8_pressed: false,
            star_key_pressed: false,
            pound_key_pressed: false,
            // The four hold timestamps start at -1, the "not held" sentinel.
            left_pressed_at_millis: -1,
            right_pressed_at_millis: -1,
            up_pressed_at_millis: -1,
            down_pressed_at_millis: -1,
        }
    }
}

impl InputState {
    pub fn new() -> Self {
        Self::default()
    }

    /// `clearMappedKeyFlags()`.
    ///
    /// Deliberately retains the hold timestamps and the acceleration flags: the
    /// original clears only the mapped press flags, so a key held across a
    /// pause keeps its acceleration state.
    pub fn clear_mapped_key_flags(&mut self) {
        self.press_observed_since_clear = false;
        self.up_key_pressed = false;
        self.down_key_pressed = false;
        self.left_key_pressed = false;
        self.right_key_pressed = false;
        self.fire_key_pressed = false;
        self.left_soft_key_pressed = false;
        self.right_soft_key_pressed = false;
        self.digit0_pressed = false;
        self.digit1_pressed = false;
        self.digit2_pressed = false;
        self.digit3_pressed = false;
        self.digit4_pressed = false;
        self.digit5_pressed = false;
        self.digit6_pressed = false;
        self.digit8_pressed = false;
        self.star_key_pressed = false;
        self.pound_key_pressed = false;
    }

    /// `setRawKeyPressed(int, boolean)`.
    ///
    /// The digit keys double as a movement pad: 2/4/6/8 stamp the same hold
    /// timestamps as the navigation keys, so held-key acceleration works on a
    /// numeric keypad. Note 2 stamps *up* and 8 stamps *down*, matching the
    /// physical layout.
    pub fn set_raw_key_pressed(&mut self, raw_key_code: i32, pressed: bool, clock: &dyn Clock) {
        self.press_observed_since_clear |= pressed;
        match raw_key_code {
            key_code::SOFT_RIGHT => self.right_soft_key_pressed = pressed,
            key_code::SOFT_LEFT => self.left_soft_key_pressed = pressed,
            key_code::NAV_FIRE => self.fire_key_pressed = pressed,
            key_code::NAV_RIGHT => {
                self.right_pressed_at_millis = if pressed {
                    clock.current_time_millis()
                } else {
                    -1
                };
                self.right_key_pressed = pressed;
            }
            key_code::NAV_LEFT => {
                self.left_pressed_at_millis = if pressed {
                    clock.current_time_millis()
                } else {
                    -1
                };
                self.left_key_pressed = pressed;
            }
            key_code::NAV_DOWN => {
                self.down_pressed_at_millis = if pressed {
                    clock.current_time_millis()
                } else {
                    -1
                };
                self.down_key_pressed = pressed;
            }
            key_code::NAV_UP => {
                self.up_pressed_at_millis = if pressed {
                    clock.current_time_millis()
                } else {
                    -1
                };
                self.up_key_pressed = pressed;
            }
            key_code::POUND => self.pound_key_pressed = pressed,
            key_code::STAR => self.star_key_pressed = pressed,
            key_code::DIGIT_0 => self.digit0_pressed = pressed,
            key_code::DIGIT_1 => self.digit1_pressed = pressed,
            key_code::DIGIT_2 => {
                self.up_pressed_at_millis = if pressed {
                    clock.current_time_millis()
                } else {
                    -1
                };
                self.digit2_pressed = pressed;
            }
            key_code::DIGIT_3 => self.digit3_pressed = pressed,
            key_code::DIGIT_4 => {
                self.left_pressed_at_millis = if pressed {
                    clock.current_time_millis()
                } else {
                    -1
                };
                self.digit4_pressed = pressed;
            }
            key_code::DIGIT_5 => self.digit5_pressed = pressed,
            key_code::DIGIT_6 => {
                self.right_pressed_at_millis = if pressed {
                    clock.current_time_millis()
                } else {
                    -1
                };
                self.digit6_pressed = pressed;
            }
            key_code::DIGIT_8 => {
                self.down_pressed_at_millis = if pressed {
                    clock.current_time_millis()
                } else {
                    -1
                };
                self.digit8_pressed = pressed;
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_platform::VirtualClock;

    #[test]
    fn navigation_press_sets_flag_and_timestamp() {
        let clock = VirtualClock::new(5_000);
        let mut input = InputState::new();
        input.set_raw_key_pressed(key_code::NAV_LEFT, true, &clock);
        assert!(input.press_observed_since_clear);
        assert!(input.left_key_pressed);
        assert_eq!(input.left_pressed_at_millis, 5_000);

        input.set_raw_key_pressed(key_code::NAV_LEFT, false, &clock);
        assert!(!input.left_key_pressed);
        assert_eq!(input.left_pressed_at_millis, -1);
        // A release must not clear the press latch.
        assert!(input.press_observed_since_clear);
    }

    #[test]
    fn digit_keypad_stamps_the_navigation_timestamps() {
        let clock = VirtualClock::new(100);
        let mut input = InputState::new();
        input.set_raw_key_pressed(key_code::DIGIT_2, true, &clock);
        assert!(input.digit2_pressed);
        assert_eq!(input.up_pressed_at_millis, 100, "2 must stamp up");

        input.set_raw_key_pressed(key_code::DIGIT_8, true, &clock);
        assert_eq!(input.down_pressed_at_millis, 100, "8 must stamp down");
        input.set_raw_key_pressed(key_code::DIGIT_4, true, &clock);
        assert_eq!(input.left_pressed_at_millis, 100, "4 must stamp left");
        input.set_raw_key_pressed(key_code::DIGIT_6, true, &clock);
        assert_eq!(input.right_pressed_at_millis, 100, "6 must stamp right");
    }

    #[test]
    fn clearing_retains_hold_timing() {
        let clock = VirtualClock::new(42);
        let mut input = InputState::new();
        input.set_raw_key_pressed(key_code::NAV_RIGHT, true, &clock);
        input.right_held_past_acceleration_threshold = true;

        input.clear_mapped_key_flags();
        assert!(!input.right_key_pressed);
        assert!(!input.press_observed_since_clear);
        // Deliberately retained.
        assert_eq!(input.right_pressed_at_millis, 42);
        assert!(input.right_held_past_acceleration_threshold);
    }

    #[test]
    fn unmapped_key_codes_are_ignored_but_latch_the_press() {
        let clock = VirtualClock::new(0);
        let mut input = InputState::new();
        input.set_raw_key_pressed(55, true, &clock);
        assert!(input.press_observed_since_clear, "digit 7 still latches");
        assert!(!input.digit8_pressed);
    }
}
