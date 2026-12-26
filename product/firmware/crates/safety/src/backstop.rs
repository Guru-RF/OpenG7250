// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! A3.6 "Stall while keyed" (decision 0147 (b); gate's KH1): the safety executor's judgement, on
//! its own tick and from atomic time stamps only, that the key path and the limits have stopped
//! while keyed. Then the board puts the drive and the bias at VrefL (PB14 low), stops every PA DAC
//! write, logs `restart: stop keyed-stall` and resets on A3.6's unexpected-stop path; the start
//! raises `INTERNAL_ERROR` `keyed-stall` (class 2).
//!
//! Two triggers, while keyed (A3.4d, the hang delay included): no High Priority packet acted on
//! by the key path for `KEYED_TIMEOUT` + 20 ms; or no limits' safety tick (Table A3-2's
//! judgement, due every 2 ms) for 20 ms; checked at each step of the backstop's own 1 ms counter
//! (its timer interrupt above every network, DUC and FPGA bus interrupt, DRDY's included; spec
//! ba97dbad), so the action lands by 20 ms whatever the phase. The key path's own keyed timeout acts
//! by `KEYED_TIMEOUT` + 10 ms (B10.5, A3.10), so a firmware that meets those bounds never trips
//! the backstop.

/// The bound of A3.6 "Stall while keyed", in the backstop's ticks (1 ms each): the drive and bias
/// at VrefL no later than 20 ms after the last limits' tick, or `KEYED_TIMEOUT` + 20 ms after the
/// last High Priority packet acted on (0147 (b); spec ba97dbad; T-A3-82 (a) judges by S + 20 ms).
pub const BOUND_TICKS: u32 = 20;
/// The trip: more than this many ticks since a stamp. A stamp is the backstop's counter read when
/// the event happened, so the event lies in the tick before the counter's next step; the check runs
/// at each step, and acts at the stamp + [`BOUND_TICKS`] step, between 19 and 20 ms after the event
/// whatever its phase (gate's F1 on 231).
pub const TRIP_TICKS: u32 = BOUND_TICKS - 1;

/// The NVIC priority byte each enabled line must hold (spec ba97dbad; gate's 232 and its (4) on
/// the keyer's TIM7): the backstop's TIM6 at 0, the keyer's TIM7 at 2, the safety executor's CEC
/// at 6, every other line at 1. The H725 implements 4 priority bits, the high nibble of the byte.
pub const fn irq_priority_byte(tim6: bool, tim7: bool, cec: bool) -> u8 {
    let p = if tim6 {
        0
    } else if tim7 {
        2
    } else if cec {
        6
    } else {
        1
    };
    p << 4
}

/// Which trigger fired.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// No High Priority packet acted on for `KEYED_TIMEOUT` + [`BOUND_TICKS`] ms.
    Hp,
    /// No limits' safety tick for [`BOUND_TICKS`] ms.
    Tick,
}

/// The judgement at the backstop's counter `now` (its own 1 ms ticks, wrapping; gate's condition
/// on 232: never embassy's clock, which a DRDY livelock can hold still), from the stamps on that
/// counter: whether the key path holds or is starting a transmission (`keyed`: the key sequence's
/// first step to the unkey, the hang delay included), the last High Priority packet it acted on,
/// the last limits' safety tick, and `KEYED_TIMEOUT` in force (ms). `None` while not keyed, or
/// with both stamps in time.
pub const fn stalled(now: u32, keyed: bool, last_hp: u32, last_tick: u32, keyed_timeout_ms: u32) -> Option<Trigger> {
    if !keyed {
        return None;
    }
    if now.wrapping_sub(last_tick) > TRIP_TICKS {
        return Some(Trigger::Tick);
    }
    if now.wrapping_sub(last_hp) > keyed_timeout_ms.saturating_add(TRIP_TICKS) {
        return Some(Trigger::Hp);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Gate's F1 on 231 and its condition on 232: the counter steps every 1 ms (the ISR), the
    /// check runs at each step; an event at real time `e` us (a phase inside a tick) is stamped
    /// with the counter's value then. The first step that acts comes within 20 ms of the event and
    /// never more than 1 ms before that, at every phase.
    #[test]
    fn the_backstop_acts_by_the_bound_at_every_phase_of_its_1_ms_counter_f1() {
        let step_at = |k: u32| k as u64 * 1000; // the counter becomes k at k ms
        for timeout in [100u32, 500] {
            for e in (1_000_000u64..1_003_000).step_by(37) {
                let stamp = (e / 1000) as u32; // the counter's value when the event happened
                // The tick trigger (the last limits' tick at e).
                let mut k = stamp + 1;
                while stalled(k, true, stamp, stamp, timeout).is_none() {
                    k += 1;
                }
                let d = step_at(k) - e;
                assert!(d <= 20_000 && d > 19_000, "tick: event at {e} us acted after {d} us");
                // The packet trigger (ticks go on, the last packet at e).
                let mut k = stamp + 1;
                while stalled(k, true, stamp, k, timeout).is_none() {
                    k += 1;
                }
                let d = step_at(k) - e;
                let bound = timeout as u64 * 1000 + 20_000;
                assert!(d <= bound && d > bound - 1_000, "hp: timeout {timeout}, event at {e} us acted after {d} us");
            }
        }
    }

    /// Gate's (4) on the keyer's TIM7: the layout the read-back asserts, in NVIC priority bytes.
    #[test]
    fn the_interrupt_layout_tim6_0_tim7_2_cec_6_the_rest_1() {
        assert_eq!(irq_priority_byte(true, false, false), 0x00);
        assert_eq!(irq_priority_byte(false, true, false), 0x20);
        assert_eq!(irq_priority_byte(false, false, true), 0x60);
        assert_eq!(irq_priority_byte(false, false, false), 0x10);
    }

    #[test]
    fn a_wait_for_rf_gone_that_stamps_every_ms_never_trips_and_one_that_stops_stamping_trips_kh1() {
        // KH1 (emu, dedd9601 count: T-A1-30, T-A1-35): a SET_CONFIG or an address change while
        // armed disarms, then waits for RF gone (net.rs rf_gone_wait) for t_rf_off (30 ms
        // simulated) or longer, its pass (p2.rs rf_off_pass) stepping every ms. That pass now stamps
        // the key path's keyed state and the limits' tick: keyed until the disarm's tick, then not.
        let timeout = 500;
        // The wait from ms 1000: the disarm at its first pass, so keyed is false from then on.
        let mut hp = 1000u32;
        for now in 1000..1100u32 {
            let keyed = now < 1001;
            if keyed {
                hp = now;
            }
            let tick = now;
            assert_eq!(stalled(now, keyed, hp, tick, timeout), None, "{now}: a stepping wait never trips");
        }
        // Without the stamps (the bug): keyed stays true and the tick frozen at the disarm.
        let frozen = 1000u32;
        let first = (1000..1100u32).find(|&now| stalled(now, true, frozen, frozen, timeout).is_some());
        assert_eq!(first, Some(1000 + TRIP_TICKS + 1), "the old path tripped 20 ms into a 30 ms wait");
        // A wait that stops stepping while still keyed (its stamps stop): it trips at the bound.
        let stop = 1010u32;
        let trip = (stop..stop + 100).find(|&now| stalled(now, true, stop, stop, timeout).is_some());
        assert_eq!(trip, Some(stop + TRIP_TICKS + 1), "a stalled wait is still caught");
    }

    #[test]
    fn the_backstop_trips_on_either_stamp_only_while_keyed_and_never_before_its_bound_0147() {
        for timeout in [500u32, 100] {
            // The packet trigger: not at KEYED_TIMEOUT + 19 ticks, at + 20.
            assert_eq!(stalled(1_000 + timeout + 19, true, 1_000, 1_000 + timeout + 18, timeout), None);
            assert_eq!(stalled(1_000 + timeout + 20, true, 1_000, 1_000 + timeout + 19, timeout), Some(Trigger::Hp));
            // The key path's own keyed timeout acts by + 10 ms: never the backstop then.
            assert_eq!(stalled(1_000 + timeout + 10, true, 1_000, 1_000 + timeout + 9, timeout), None);
        }
        // The tick trigger: not at 19 ticks, at 20, whatever the packets.
        assert_eq!(stalled(1_019, true, 1_018, 1_000, 500), None);
        assert_eq!(stalled(1_020, true, 1_019, 1_000, 500), Some(Trigger::Tick));
        // Limits' ticks every 2 ms (60ba7743) never trip it.
        for t in (1_000u32..3_000).step_by(2) {
            assert_eq!(stalled(t + 2, true, t, t, 500), None);
        }
        // Not keyed: nothing, however old the stamps (0147 (d)).
        assert_eq!(stalled(100_000, false, 0, 0, 500), None);
        // Across the counter's wrap (every 49.7 days).
        assert_eq!(stalled(5, true, u32::MAX - 10, u32::MAX - 10, 500), None);
        assert_eq!(stalled(15, true, u32::MAX - 10, u32::MAX - 10, 500), Some(Trigger::Tick));
        // The margin against the watchdog (2 s) at the longest KEYED_TIMEOUT (500 ms).
        const { assert!(500 + BOUND_TICKS < 2_000) };
    }
}
