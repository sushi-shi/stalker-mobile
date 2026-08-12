//! `System.currentTimeMillis` behind a trait.
//!
//! The game is repaint-driven with a variable wall-clock step: the next frame
//! is scheduled by the previous one, and `World.updateClocks` takes a delta
//! clamped to 250 ms. Some logic branches on the measured frame rate. Replacing
//! that with a fixed step would change recoil, animation, and enemy timing, so
//! the port keeps it and gets reproducibility from substituting the clock
//! instead of changing the simulation.

use std::time::{SystemTime, UNIX_EPOCH};

pub trait Clock {
    /// `System.currentTimeMillis()`.
    fn current_time_millis(&self) -> i64;
}

/// Real wall-clock time, for the shipping game.
#[derive(Debug, Default, Clone, Copy)]
pub struct WallClock;

impl Clock for WallClock {
    fn current_time_millis(&self) -> i64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_millis() as i64)
            .unwrap_or(0)
    }
}

/// A clock that only moves when told to.
///
/// Both the JVM trace recorder and the Rust runtime advance an identical
/// virtual clock, so a recorded session replays deterministically on both sides
/// and the two traces can be compared byte for byte.
#[derive(Debug, Clone)]
pub struct VirtualClock {
    millis: std::cell::Cell<i64>,
}

impl VirtualClock {
    pub fn new(start_millis: i64) -> Self {
        Self {
            millis: std::cell::Cell::new(start_millis),
        }
    }

    pub fn advance(&self, delta_millis: i64) {
        self.millis.set(self.millis.get() + delta_millis);
    }

    pub fn set(&self, millis: i64) {
        self.millis.set(millis);
    }
}

impl Default for VirtualClock {
    fn default() -> Self {
        Self::new(0)
    }
}

impl Clock for VirtualClock {
    fn current_time_millis(&self) -> i64 {
        self.millis.get()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn virtual_clock_only_moves_when_advanced() {
        let clock = VirtualClock::new(1000);
        assert_eq!(clock.current_time_millis(), 1000);
        assert_eq!(clock.current_time_millis(), 1000);
        clock.advance(16);
        assert_eq!(clock.current_time_millis(), 1016);
        clock.set(0);
        assert_eq!(clock.current_time_millis(), 0);
    }

    #[test]
    fn wall_clock_is_positive_and_monotonic_enough() {
        let clock = WallClock;
        let first = clock.current_time_millis();
        assert!(first > 1_600_000_000_000);
        assert!(clock.current_time_millis() >= first);
    }
}
