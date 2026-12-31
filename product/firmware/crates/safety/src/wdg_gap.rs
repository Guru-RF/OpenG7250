// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The longest gap between two refreshes of the MCU watchdog (IWDG), in core cycles: the
//! `wdg_gap_max_ms` statistic ("the longest time between two refreshes of the MCU watchdog (IWDG)
//! since start", radio mgmt::Stats). Every refresh counts: the watchdog task's, and the flash
//! wait loop's (board/common flash.rs), which refreshes the IWDG at every poll of an erase or a
//! program up to the give-up at 2 x t_erase_max and once at the operation's end. Before this,
//! only the watchdog task's refreshes counted, so an erase that ended after the give-up showed
//! about 8.1 s where the IWDG went unfed for about 100 ms (openg7250 on emu's f7a89436 count:
//! T-A1-15, T-A1-85, T-A1-94).
//!
//! The clock is the DWT cycle counter. It wraps after 2^32 cycles (67 s at 64 MHz), far above
//! the IWDG's timeout, so a wrapping difference is exact for every gap that does not end in a
//! watchdog reset. `refreshed` is `#[inline(always)]`: the flash routines run from RAM with
//! interrupts masked and must not call into flash (board/check-ramfunc.sh).
//!
//! The counter may stop in sleep on the Cortex-M7 (the core clock gated), and the watchdog task
//! sleeps between its refreshes: on the radio a gap the core slept through reads short by the
//! time it slept, so the figure is a lower bound of the gap there (gate 605 N1; DL1's spans, on
//! the same counter, have no sleep in them: board/check-no-sleep-in-handler.py).

/// The tracker: the last refresh and the longest gap so far, in cycles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WdgGap {
    last: u32,
    max: u32,
    started: bool,
}

impl Default for WdgGap {
    fn default() -> Self {
        Self::new()
    }
}

impl WdgGap {
    pub const fn new() -> Self {
        WdgGap { last: 0, max: 0, started: false }
    }

    /// The IWDG was refreshed at cycle `now`. The first refresh only starts the count.
    #[inline(always)]
    pub fn refreshed(&mut self, now: u32) {
        if self.started {
            let gap = now.wrapping_sub(self.last);
            if gap > self.max {
                self.max = gap;
            }
        }
        self.last = now;
        self.started = true;
    }

    /// The longest gap, cycles.
    pub const fn max_cycles(&self) -> u32 {
        self.max
    }

    /// The longest gap, ms, rounded up, at `core_hz` (at least 1000).
    pub const fn max_ms(&self, core_hz: u32) -> u32 {
        self.max.div_ceil(core_hz / 1000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HZ: u32 = 64_000_000;
    const MS: u32 = HZ / 1000;

    #[test]
    fn no_gap_before_two_refreshes_and_the_first_only_starts_the_count() {
        let mut g = WdgGap::new();
        assert_eq!(g.max_cycles(), 0);
        g.refreshed(5_000_000);
        assert_eq!(g.max_cycles(), 0, "a single refresh is no gap, whatever the counter read");
        g.refreshed(5_000_000 + 250 * MS);
        assert_eq!(g.max_ms(HZ), 250);
    }

    #[test]
    fn the_longest_gap_is_kept_and_a_shorter_one_does_not_lower_it() {
        let mut g = WdgGap::new();
        let mut t = 0u32;
        for d in [250 * MS, 1_700 * MS, 3, 250 * MS, 0] {
            t = t.wrapping_add(d);
            g.refreshed(t);
        }
        assert_eq!(g.max_cycles(), 1_700 * MS);
        assert_eq!(g.max_ms(HZ), 1_700);
    }

    #[test]
    fn a_gap_across_the_counters_wrap_is_exact() {
        let mut g = WdgGap::new();
        g.refreshed(u32::MAX - 10);
        g.refreshed(20);
        assert_eq!(g.max_cycles(), 31);
        let mut g = WdgGap::new();
        g.refreshed(u32::MAX - 100 * MS + 1);
        g.refreshed(400 * MS);
        assert_eq!(g.max_ms(HZ), 500);
    }

    #[test]
    fn ms_round_up() {
        let mut g = WdgGap::new();
        g.refreshed(0);
        g.refreshed(MS + 1);
        assert_eq!(g.max_ms(HZ), 2);
        let mut g = WdgGap::new();
        g.refreshed(0);
        g.refreshed(MS);
        assert_eq!(g.max_ms(HZ), 1);
    }

    /// The case behind this: an erase polled with a refresh about every 10 us up to the give-up
    /// at 8 s, no refresh for 100 ms until its late end, one refresh at the end, then the
    /// watchdog task 180 ms later. The gap is the 180 ms, not 8.1 s. Before it, the task's own
    /// refreshes 250 ms apart.
    #[test]
    fn an_erase_past_the_give_up_shows_its_unfed_stretch_not_the_whole_step() {
        let mut g = WdgGap::new();
        let mut t = 1_000u32;
        g.refreshed(t);
        t += 250 * MS; // the watchdog task
        g.refreshed(t);
        t += 20 * MS; // the request arrives, the erase starts
        let end_polls = t + 8_000 * MS;
        while t < end_polls {
            g.refreshed(t);
            t += 640; // a poll, 10 us
        }
        t += 100 * MS; // past the give-up: polls without a refresh
        g.refreshed(t); // the operation's end
        t += 180 * MS; // the rest of the handling, the reply, then the watchdog task
        g.refreshed(t);
        assert_eq!(g.max_ms(HZ), 250);
        // The same without the flash loop's refreshes (the old count): the whole step.
        let mut old = WdgGap::new();
        old.refreshed(1_000);
        old.refreshed(1_000 + 250 * MS);
        old.refreshed(1_000 + 250 * MS + (20 + 8_000 + 100 + 180) * MS);
        assert_eq!(old.max_ms(HZ), 8_300);
    }
}
