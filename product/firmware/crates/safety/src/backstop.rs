// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! A3.6 "Stall while keyed" (decision 0147 (b); gate's KH1): the safety executor's judgement, on
//! its own tick and from atomic time stamps only, that the key path and the limits have stopped
//! while keyed. Then the board puts the drive and the bias at VrefL (PB14 low), stops every PA DAC
//! write, logs `restart: stop keyed-stall` and resets on A3.6's unexpected-stop path; the start
//! raises `INTERNAL_ERROR` `keyed-stall` (class 2).
//!
//! Two triggers, while keyed (A3.4d, the hang delay included): no High Priority packet acted on
//! by the key path for `KEYED_TIMEOUT` + [`HP_MARGIN_MS`]; or no limits' safety tick (Table
//! A3-2's judgement, due every 2 ms) for [`TICK_STALL_MS`]. The key path's own keyed timeout acts
//! by `KEYED_TIMEOUT` + 10 ms (B10.5, A3.10), so a firmware that meets those bounds never trips
//! the backstop.

/// The backstop's margin over `KEYED_TIMEOUT`, ms (0147).
pub const HP_MARGIN_MS: u32 = 20;
/// The longest the limits' safety tick may stay away while keyed, ms (0147 (b)).
pub const TICK_STALL_MS: u32 = 20;

/// Which trigger fired.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// No High Priority packet acted on for `KEYED_TIMEOUT` + [`HP_MARGIN_MS`].
    Hp,
    /// No limits' safety tick for [`TICK_STALL_MS`].
    Tick,
}

/// The judgement at `now_ms` (the board's 32-bit ms clock, wrapping), from the stamps: whether the
/// key path holds a transmission (`keyed`), the last High Priority packet it acted on, the last
/// limits' safety tick, and `KEYED_TIMEOUT` in force. `None` while not keyed, or with both stamps
/// in time.
pub const fn stalled(now_ms: u32, keyed: bool, last_hp_ms: u32, last_tick_ms: u32, keyed_timeout_ms: u32) -> Option<Trigger> {
    if !keyed {
        return None;
    }
    if now_ms.wrapping_sub(last_tick_ms) > TICK_STALL_MS {
        return Some(Trigger::Tick);
    }
    if now_ms.wrapping_sub(last_hp_ms) > keyed_timeout_ms.saturating_add(HP_MARGIN_MS) {
        return Some(Trigger::Hp);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_backstop_trips_on_either_stamp_only_while_keyed_and_never_before_its_bound_0147() {
        // KEYED_TIMEOUT 500 ms (the default) and a written 100 ms.
        for timeout in [500u32, 100] {
            let hp = 1_000;
            // The HP trigger: not at KEYED_TIMEOUT + 20 ms, at one ms past it.
            assert_eq!(stalled(hp + timeout + 20, true, hp, hp + timeout + 19, timeout), None);
            assert_eq!(stalled(hp + timeout + 21, true, hp, hp + timeout + 20, timeout), Some(Trigger::Hp));
            // The key path's own keyed timeout acts by + 10 ms: never the backstop then.
            assert_eq!(stalled(hp + timeout + 10, true, hp, hp + timeout + 9, timeout), None);
        }
        // The tick trigger: 20 ms without a limits' tick, whatever the packets.
        assert_eq!(stalled(1_020, true, 1_019, 1_000, 500), None);
        assert_eq!(stalled(1_021, true, 1_020, 1_000, 500), Some(Trigger::Tick));
        // Ticks every 2 ms (60ba7743) never trip it.
        for t in (1_000u32..3_000).step_by(2) {
            assert_eq!(stalled(t + 2, true, t, t, 500), None);
        }
        // Not keyed: nothing, however old the stamps (0147 (d)).
        assert_eq!(stalled(100_000, false, 0, 0, 500), None);
        // Across the 32-bit clock's wrap (every 49.7 days).
        assert_eq!(stalled(5, true, u32::MAX - 10, u32::MAX - 10, 500), None);
        assert_eq!(stalled(15, true, u32::MAX - 10, u32::MAX - 10, 500), Some(Trigger::Tick));
        assert_eq!(stalled(520, true, u32::MAX, 515, 500), Some(Trigger::Hp));
        // The margin against the watchdog (2 s): at the default KEYED_TIMEOUT the HP trigger acts
        // about 1.5 s before it; the tick trigger 20 ms after the last tick.
        const { assert!(HP_MARGIN_MS + 500 < 2_000 && TICK_STALL_MS < 2_000) };
    }
}
