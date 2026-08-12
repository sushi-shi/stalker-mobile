//! Desktop keys mapped onto the device's key codes.
//!
//! The game reads raw `KeyCode`s and normalised `ScreenAction`s -- two distinct
//! spaces, as `screen_state` documents. The host produces the **raw** codes and
//! lets the ported `GameCanvas` normalisation do the rest, so the mapping lives
//! in one place rather than being duplicated per screen.

use stalker_game_xlat::screen_state::key_code;

/// A desktop key, named independently of Bevy so this maps cleanly in tests.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HostKey {
    Up,
    Down,
    Left,
    Right,
    Enter,
    Space,
    Escape,
    Backspace,
    Digit(u8),
    Star,
    Hash,
}

/// Maps a desktop key to the device key code the game expects.
///
/// The navigation cluster and both soft keys have obvious desktop equivalents;
/// the phone keypad maps to the number row. `Escape` is the right soft key
/// because that is the "back" action on the device, and `Enter`/`Space` both
/// reach fire -- the device had one centre key and desktop users reach for
/// either.
pub fn device_key_code(key: HostKey) -> Option<i32> {
    Some(match key {
        HostKey::Up => key_code::NAV_UP,
        HostKey::Down => key_code::NAV_DOWN,
        HostKey::Left => key_code::NAV_LEFT,
        HostKey::Right => key_code::NAV_RIGHT,
        HostKey::Enter | HostKey::Space => key_code::NAV_FIRE,
        HostKey::Backspace => key_code::SOFT_LEFT,
        HostKey::Escape => key_code::SOFT_RIGHT,
        HostKey::Star => 42,
        HostKey::Hash => 35,
        HostKey::Digit(digit) if digit <= 9 => key_code::DIGIT_0 + digit as i32,
        HostKey::Digit(_) => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The navigation cluster maps to the negative device codes.
    #[test]
    fn the_navigation_cluster_maps_to_negative_codes() {
        assert_eq!(device_key_code(HostKey::Up), Some(key_code::NAV_UP));
        assert_eq!(device_key_code(HostKey::Down), Some(key_code::NAV_DOWN));
        assert_eq!(device_key_code(HostKey::Left), Some(key_code::NAV_LEFT));
        assert_eq!(device_key_code(HostKey::Right), Some(key_code::NAV_RIGHT));
        for key in [HostKey::Up, HostKey::Down, HostKey::Left, HostKey::Right] {
            assert!(device_key_code(key).unwrap() < 0);
        }
    }

    /// Both fire keys reach the same code.
    #[test]
    fn enter_and_space_both_fire() {
        assert_eq!(device_key_code(HostKey::Enter), Some(key_code::NAV_FIRE));
        assert_eq!(device_key_code(HostKey::Space), Some(key_code::NAV_FIRE));
    }

    /// The digits map onto the ASCII range the device uses.
    #[test]
    fn the_digits_map_onto_ascii() {
        assert_eq!(device_key_code(HostKey::Digit(0)), Some(key_code::DIGIT_0));
        assert_eq!(device_key_code(HostKey::Digit(5)), Some(key_code::DIGIT_5));
        assert_eq!(device_key_code(HostKey::Digit(9)), Some(key_code::DIGIT_9));
        assert_eq!(device_key_code(HostKey::Digit(5)), Some(53));
        // Anything above 9 is not a keypad digit.
        assert_eq!(device_key_code(HostKey::Digit(10)), None);
    }

    /// Every mapped key produces a distinct code, so nothing is shadowed --
    /// except the deliberate Enter/Space pair.
    #[test]
    fn the_mapping_has_no_accidental_collisions() {
        let keys = [
            HostKey::Up,
            HostKey::Down,
            HostKey::Left,
            HostKey::Right,
            HostKey::Enter,
            HostKey::Backspace,
            HostKey::Escape,
            HostKey::Star,
            HostKey::Hash,
        ];
        let mut codes: Vec<i32> = keys
            .iter()
            .filter_map(|key| device_key_code(*key))
            .collect();
        let total = codes.len();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), total, "no two distinct keys share a code");

        // And the digits do not collide with any of them.
        for digit in 0..=9u8 {
            let code = device_key_code(HostKey::Digit(digit)).unwrap();
            assert!(!codes.contains(&code), "digit {digit} collides");
        }
    }

    /// The soft keys are the device's, not desktop conventions.
    #[test]
    fn the_soft_keys_follow_the_device() {
        assert_eq!(device_key_code(HostKey::Escape), Some(key_code::SOFT_RIGHT));
        assert_eq!(
            device_key_code(HostKey::Backspace),
            Some(key_code::SOFT_LEFT)
        );
    }
}

/// `javax.microedition.lcdui.Canvas.getGameAction(int)`.
///
/// **Device policy, not game code.** MIDP leaves this to the handset: the
/// standard says a key *may* map to a game action, and Nokia's Series 60 maps
/// the negative navigation cluster and the 2/4/5/6/8 keypad. `GameCanvas`
/// overrides it for the two soft keys and `normalizeKeyCode` adds `NAV_FIRE`
/// on top; everything else falls through to here.
///
/// This is one of the places the port has no original to recover -- the phone's
/// firmware supplied it, and the JAR ships no `javax` classes. The compile
/// harness stubs it as a constant zero, so the retail oracle exercises the
/// three overrides but **not** this fallback. Treat it accordingly: it is a
/// reimplementation from the MIDP specification, and only a real device or a
/// faithful emulator can confirm it.
pub fn device_game_action(raw_key_code: i32) -> i32 {
    use stalker_game_xlat::screen_state::screen_action;
    match raw_key_code {
        key_code::NAV_UP => screen_action::UP,
        key_code::NAV_DOWN => screen_action::DOWN,
        key_code::NAV_LEFT => screen_action::LEFT,
        key_code::NAV_RIGHT => screen_action::RIGHT,
        key_code::NAV_FIRE => screen_action::FIRE,
        // The keypad doubles as a navigation cluster, in the physical layout:
        // 2 above, 8 below, 4 left, 6 right, 5 in the middle.
        key_code::DIGIT_2 => screen_action::UP,
        key_code::DIGIT_8 => screen_action::DOWN,
        key_code::DIGIT_4 => screen_action::LEFT,
        key_code::DIGIT_6 => screen_action::RIGHT,
        key_code::DIGIT_5 => screen_action::FIRE,
        // MIDP returns 0 for a key with no game action, which is
        // `ScreenAction::NONE`; the soft keys land here and are handled by
        // `GameCanvas`'s override above, not by this table.
        _ => screen_action::NONE,
    }
}

#[cfg(test)]
mod game_action_tests {
    use super::*;
    use stalker_game_xlat::screen_state::screen_action;

    /// The keypad mirrors the physical layout: 2 is up and 8 is down, not the
    /// other way round. Getting this backwards is invisible until someone
    /// tries to walk with the number keys.
    #[test]
    fn the_keypad_follows_the_physical_layout() {
        assert_eq!(device_game_action(key_code::DIGIT_2), screen_action::UP);
        assert_eq!(device_game_action(key_code::DIGIT_8), screen_action::DOWN);
        assert_eq!(device_game_action(key_code::DIGIT_4), screen_action::LEFT);
        assert_eq!(device_game_action(key_code::DIGIT_6), screen_action::RIGHT);
        assert_eq!(device_game_action(key_code::DIGIT_5), screen_action::FIRE);
    }

    /// The navigation cluster and the keypad agree, so a screen cannot behave
    /// differently depending on which the player used.
    #[test]
    fn the_cluster_and_the_keypad_agree() {
        for (nav, digit) in [
            (key_code::NAV_UP, key_code::DIGIT_2),
            (key_code::NAV_DOWN, key_code::DIGIT_8),
            (key_code::NAV_LEFT, key_code::DIGIT_4),
            (key_code::NAV_RIGHT, key_code::DIGIT_6),
            (key_code::NAV_FIRE, key_code::DIGIT_5),
        ] {
            assert_eq!(device_game_action(nav), device_game_action(digit));
        }
    }

    /// The soft keys have **no** standard game action. `GameCanvas` overrides
    /// them precisely because MIDP leaves them unmapped; returning something
    /// here would shadow that override.
    #[test]
    fn the_soft_keys_have_no_standard_game_action() {
        assert_eq!(device_game_action(key_code::SOFT_LEFT), screen_action::NONE);
        assert_eq!(
            device_game_action(key_code::SOFT_RIGHT),
            screen_action::NONE
        );
        assert_eq!(device_game_action(key_code::DIGIT_0), screen_action::NONE);
    }
}
