//! Transliterated from `java/src/main/java/defpackage/IntervalTimer.java`
//! (original `n.class` in `Stalker_ru_nokn70.jar`).
//!
//! Implementation #1: strict transliteration. See docs/TRANSLITERATION.md.

use stalker_jvm::math::{iadd, ladd};
use stalker_platform::Clock;

/// Sentinels returned by [`poll`]. The original returns raw ints; these name
/// them without changing the values.
pub const COMPLETED: i32 = -2;
pub const WAITING: i32 = -1;
pub const ONE_SHOT_EXPIRED: i32 = 0;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntervalTimer {
    first_poll_pending: bool,
    repeating: bool,
    report_current_count: bool,
    completed: bool,
    expiration_count: i32,
    next_deadline_millis: i64,
    interval_millis: i64,
}

impl IntervalTimer {
    /// `IntervalTimer(boolean, long)` -- delegates with `reportCurrentCount` true.
    pub fn new(repeating: bool, interval_millis: i64) -> Self {
        Self::with_report(repeating, true, interval_millis)
    }

    /// `IntervalTimer(boolean, boolean, long)`.
    pub fn with_report(repeating: bool, report_current_count: bool, interval_millis: i64) -> Self {
        Self {
            first_poll_pending: true,
            repeating,
            report_current_count,
            completed: false,
            expiration_count: 0,
            next_deadline_millis: 0,
            interval_millis,
        }
    }

    /// `poll()`.
    ///
    /// Reports [`COMPLETED`] after a one-shot timer has fired, [`WAITING`]
    /// while pending, [`ONE_SHOT_EXPIRED`] on a one-shot expiry, and the
    /// running expiration count for a repeating timer.
    ///
    /// Note the first poll only arms the deadline -- it never expires, even if
    /// the interval is zero.
    pub fn poll(&mut self, clock: &dyn Clock) -> i32 {
        if self.completed {
            return COMPLETED;
        }
        if self.first_poll_pending {
            self.next_deadline_millis = ladd(clock.current_time_millis(), self.interval_millis);
            self.first_poll_pending = false;
        } else if clock.current_time_millis() > self.next_deadline_millis {
            if !self.repeating {
                self.completed = true;
                return ONE_SHOT_EXPIRED;
            }
            self.next_deadline_millis = ladd(clock.current_time_millis(), self.interval_millis);
            let next = iadd(self.expiration_count, 1);
            self.expiration_count = next;
            return next;
        }
        if self.repeating && self.report_current_count {
            return self.expiration_count;
        }
        WAITING
    }

    /// Whether the timer has not yet observed its first poll.
    ///
    /// This is the original `firstPollPending` field, exposed only inside the
    /// transliteration crate. `LoadingScreen` needs it because the native host
    /// cannot sit in Java's three-second `Thread.yield()` loop: it resumes that
    /// same pending poll on later paints without inventing a second phase flag.
    pub(crate) fn first_poll_pending(&self) -> bool {
        self.first_poll_pending
    }

    /// Whether an armed, unfinished deadline has passed without consuming it.
    ///
    /// This is a native-host scheduling query, not another timer state. Java's
    /// `LoadingScreen` stays inside its `Thread.yield()` loop and calls
    /// [`poll`] again itself; the desktop event loop must instead know when to
    /// resume that suspended call. Keeping the query on the timer prevents the
    /// host from mirroring `nextDeadlineMillis` or weakening the original
    /// strict greater-than comparison.
    pub(crate) fn pending_deadline_has_passed(&self, clock: &dyn Clock) -> bool {
        !self.first_poll_pending
            && !self.completed
            && clock.current_time_millis() > self.next_deadline_millis
    }

    /// `reset()`. Re-arms and immediately polls once, as the original does.
    pub fn reset(&mut self, clock: &dyn Clock) {
        self.expiration_count = 0;
        self.first_poll_pending = true;
        self.completed = false;
        self.poll(clock);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use stalker_platform::VirtualClock;

    #[test]
    fn first_poll_only_arms_the_deadline() {
        let clock = VirtualClock::new(0);
        let mut timer = IntervalTimer::new(false, 0);
        // Even a zero interval does not expire on the arming poll.
        assert_eq!(timer.poll(&clock), WAITING);
        clock.advance(1);
        assert_eq!(timer.poll(&clock), ONE_SHOT_EXPIRED);
        assert_eq!(timer.poll(&clock), COMPLETED);
    }

    #[test]
    fn a_host_continuation_observes_but_does_not_consume_the_strict_deadline() {
        let clock = VirtualClock::new(0);
        let mut timer = IntervalTimer::new(false, 100);
        assert!(!timer.pending_deadline_has_passed(&clock), "not armed");
        assert_eq!(timer.poll(&clock), WAITING);
        clock.advance(100);
        assert!(
            !timer.pending_deadline_has_passed(&clock),
            "equality still waits"
        );
        clock.advance(1);
        assert!(timer.pending_deadline_has_passed(&clock));
        assert!(
            timer.pending_deadline_has_passed(&clock),
            "the scheduling query is read-only"
        );
        assert_eq!(timer.poll(&clock), ONE_SHOT_EXPIRED);
        assert!(!timer.pending_deadline_has_passed(&clock), "now completed");
    }

    #[test]
    fn repeating_timer_counts_expirations() {
        let clock = VirtualClock::new(0);
        let mut timer = IntervalTimer::new(true, 100);
        assert_eq!(timer.poll(&clock), 0);
        clock.advance(101);
        assert_eq!(timer.poll(&clock), 1);
        clock.advance(101);
        assert_eq!(timer.poll(&clock), 2);
        // Deadline is strictly greater-than, so exactly on the boundary waits.
        clock.advance(100);
        assert_eq!(timer.poll(&clock), 2);
    }

    #[test]
    fn suppressing_the_count_reports_waiting() {
        let clock = VirtualClock::new(0);
        let mut timer = IntervalTimer::with_report(true, false, 100);
        assert_eq!(timer.poll(&clock), WAITING);
        clock.advance(101);
        assert_eq!(timer.poll(&clock), 1);
        assert_eq!(timer.poll(&clock), WAITING);
    }

    #[test]
    fn reset_clears_completion_and_repolls() {
        let clock = VirtualClock::new(0);
        let mut timer = IntervalTimer::new(false, 10);
        timer.poll(&clock);
        clock.advance(11);
        assert_eq!(timer.poll(&clock), ONE_SHOT_EXPIRED);
        assert_eq!(timer.poll(&clock), COMPLETED);
        timer.reset(&clock);
        assert_eq!(timer.poll(&clock), WAITING);
    }
}
