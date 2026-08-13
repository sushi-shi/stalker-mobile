//! The faithful N70 random-number boundary.
//!
//! The original game draws every combat roll from one `java.util.Random`
//! through `PlatformUtil.randomInt(bound)`, which is `(nextInt() &
//! Integer.MAX_VALUE) % bound` — a masked remainder, *not* `nextInt(bound)`.
//! The modern engine reproduces that generator and call shape exactly so a
//! seeded session produces the same roll stream as the recovered Java and the
//! strict transliteration; the differential gameplay oracle compares the raw
//! generator state every step.
//!
//! This is a reimplementation from the published `java.util.Random`
//! specification. Production code must not depend on the transliteration
//! crates; the transliteration's copy is the reference the oracle drives.

const MULTIPLIER: i64 = 0x5_DEEC_E66D;
const ADDEND: i64 = 0xB;
const MASK: i64 = (1 << 48) - 1;

/// A 48-bit linear congruential generator matching `java.util.Random`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JavaRandom {
    seed: i64,
}

impl JavaRandom {
    /// `new Random(seed)`.
    pub fn new(seed: i64) -> Self {
        Self {
            seed: (seed ^ MULTIPLIER) & MASK,
        }
    }

    /// Rebuilds the generator from a raw 48-bit state captured by
    /// [`JavaRandom::state`], for save restore and differential traces.
    pub fn from_state(state: u64) -> Self {
        Self {
            seed: (state as i64) & MASK,
        }
    }

    /// The raw 48-bit internal state.
    pub fn state(&self) -> u64 {
        self.seed as u64
    }

    fn next(&mut self, bits: u32) -> i32 {
        self.seed = self.seed.wrapping_mul(MULTIPLIER).wrapping_add(ADDEND) & MASK;
        ((self.seed as u64) >> (48 - bits)) as i32
    }

    /// `nextInt()`.
    pub fn next_int(&mut self) -> i32 {
        self.next(32)
    }

    /// `PlatformUtil.randomInt(bound)`: mask the sign bit, take the
    /// remainder. Slightly biased, exactly as the original is.
    pub fn random_int(&mut self, bound: i32) -> i32 {
        debug_assert!(bound > 0, "randomInt bound must be positive");
        (self.next_int() & i32::MAX) % bound
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first five `nextInt()` draws of `new Random(42)` on a real JVM
    /// (OpenJDK 17). The transliteration's `stalker-jvm` carries the same
    /// vectors; both implementations must agree with the JVM bit for bit.
    #[test]
    fn matches_the_jvm_next_int_sequence_for_seed_42() {
        let mut random = JavaRandom::new(42);
        let observed: Vec<i32> = (0..5).map(|_| random.next_int()).collect();
        assert_eq!(
            observed,
            [-1170105035, 234785527, -1360544799, 205897768, 1325939940]
        );
    }

    #[test]
    fn random_int_is_the_masked_remainder_not_next_int_bound() {
        let mut random = JavaRandom::new(42);
        let mut reference = JavaRandom::new(42);
        for _ in 0..32 {
            let expected = (reference.next_int() & i32::MAX) % 100;
            assert_eq!(random.random_int(100), expected);
        }
    }

    #[test]
    fn state_round_trips_through_from_state() {
        let mut random = JavaRandom::new(0x0053_5441_4c4b_4552u64 as i64);
        random.next_int();
        let mut copy = JavaRandom::from_state(random.state());
        assert_eq!(copy.next_int(), {
            let mut original = random;
            original.next_int()
        });
    }
}
