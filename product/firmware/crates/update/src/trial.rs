// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The times of a trial start (A1.8 U-6; 0044). Uptime in ms, from the start of the image.

/// Run time, with the network up, after which a trial image confirms itself.
pub const CONFIRM_AFTER_MS: u64 = 10_000;
/// A trial must confirm itself within 60 s of its start.
pub const LIMIT_MS: u64 = 60_000;

/// The trial's time is over: a commanded reset into the previous image.
pub const fn expired(now_ms: u64) -> bool {
    now_ms >= LIMIT_MS
}

/// A confirmation may start at `now_ms`, with the network up since `network_up_ms`: long enough
/// after it, and before the limit. One that started before the limit counts, however long its
/// write takes; one that has not started then never does, whichever task looks first.
pub const fn may_start(now_ms: u64, network_up_ms: u64) -> bool {
    now_ms >= network_up_ms + CONFIRM_AFTER_MS && !expired(now_ms)
}

/// A trial's confirmation and its limit together (A1.8 U-6; B2.3 "time over flash work", 0073):
/// a confirmation whose boot-record write started before the limit and succeeds counts, however
/// long the write takes; one that would start at or after the limit is never started; a pending
/// trial at or after the limit is due its commanded reset. The board keeps `pending` where both
/// of its tasks read it, and asks this for each step.
///
/// "However long the write takes" rests on the board: the limit's check (main.rs trial_limit)
/// and the confirmation's write run on the same thread-mode executor, so the check never runs
/// while a write that started before the limit is under way, and sees `pending` cleared after it.
/// Moving either to the interrupt executor (SAFETY_EXECUTOR), or an await inside the write, would
/// let the limit act during such a write (fw-m2's N1 on b6f16a78..b4db9ba5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrialState {
    pending: bool,
}

impl TrialState {
    /// `trial`: the running image is a trial not yet confirmed.
    pub const fn new(trial: bool) -> Self {
        TrialState { pending: trial }
    }

    /// Not yet confirmed.
    pub const fn pending(&self) -> bool {
        self.pending
    }

    /// A confirmation at `now_ms`, the network up since `network_up_ms` ([`may_start`]): `write`
    /// writes the boot record and returns whether it succeeded; it is called only when the
    /// confirmation may start, and it may end past the limit. True when the trial is confirmed
    /// now.
    pub fn try_confirm(&mut self, now_ms: u64, network_up_ms: u64, write: impl FnOnce() -> bool) -> bool {
        if !self.pending || !may_start(now_ms, network_up_ms) {
            return false;
        }
        if !write() {
            return false;
        }
        self.pending = false;
        true
    }

    /// The limit acts at `now_ms`: still pending at or after it.
    pub const fn limit_due(&self, now_ms: u64) -> bool {
        self.pending && expired(now_ms)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_confirmation_whose_write_started_before_the_limit_counts_however_long_it_takes_b2_3_ae() {
        // B2.3 "time over flash work" (0073): a write started at 59.999 s and ending at 60.050 s
        // confirms the trial, and the limit then does not act.
        let mut t = TrialState::new(true);
        let mut ended = 0;
        assert!(t.try_confirm(59_999, 0, || {
            ended = 60_050;
            true
        }));
        assert!(!t.pending() && !t.limit_due(ended), "confirmed: no reset at {ended} ms");
        assert!(!t.limit_due(u64::MAX));
        // A write that fails leaves the trial pending, and the limit acts at 60 s, not before.
        let mut t = TrialState::new(true);
        assert!(!t.try_confirm(59_000, 0, || false));
        assert!(t.pending() && !t.limit_due(59_999) && t.limit_due(60_000));
        // None starts at or after the limit: the write is not called.
        let mut t = TrialState::new(true);
        assert!(!t.try_confirm(60_000, 0, || panic!("a write started at the limit")));
        assert!(!t.try_confirm(5_000, 0, || panic!("a write started before 10 s with the network up")));
        assert!(t.limit_due(60_000));
        // Not a trial: nothing to confirm, no limit.
        let mut t = TrialState::new(false);
        assert!(!t.try_confirm(30_000, 0, || panic!("no write for an image that is not a trial")));
        assert!(!t.limit_due(60_000));
    }

    #[test]
    fn a_confirmation_starts_only_before_the_limit_t_a1_68() {
        assert!(may_start(59_999, 0) && !expired(59_999), "59.999 s counts");
        assert!(!may_start(60_000, 0) && expired(60_000), "60.000 s does not");
        // Never after it, as after an erase that ended long past it; also if the network came up
        // just in time, or late.
        for late in [60_001, 61_000, 68_000, u32::MAX as u64, u32::MAX as u64 + 20_000] {
            assert!(!may_start(late, 0) && expired(late));
            assert!(!may_start(late, 49_999));
        }
        assert!(may_start(59_999, 49_999) && !may_start(59_998, 49_999));
        assert!((0..70_000).all(|t| !may_start(t, 50_000)), "network up too late: never");
        // At every millisecond at most one of the two, and none before 10 s.
        for t in 0..70_000 {
            assert_eq!(may_start(t, 1_000), (11_000..60_000).contains(&t), "{t}");
            assert_eq!(expired(t), t >= 60_000);
        }
    }
}
