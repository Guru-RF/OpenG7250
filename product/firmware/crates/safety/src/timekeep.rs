// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Time over a flash operation. The time driver (vendored embassy-stm32, `time_driver/gp16.rs`)
//! counts half periods of a 16-bit counter at 1 MHz (32 768 us) in its interrupt, from one flag
//! per half. An erase runs with interrupts masked for seconds: at most two half periods can be
//! pending, the others were lost (uptime ran late by nearly every erase), and an odd number lost
//! left the period's parity wrong, with which the driver corrects a read that races its interrupt
//! (the time could step back by 65.5 ms).
//!
//! So the half periods are counted here, at the end and still masked: the length comes from the
//! counter itself, exact modulo 65 536 us, and from the core cycle counter, which runs on while
//! interrupts are masked, for the multiple of it. The result is exact as long as the two agree
//! within 32 768 us; the cycle counter wraps after 67 s, the longest operation is 8 s
//! (flash.rs `LIMIT_MS`). Both run from the same 64 MHz clock.

/// Ticks (us) of one half period.
pub const HALF: u32 = 32_768;
/// Core cycles per tick (the application asserts it against the core clock).
pub const CYCLES_PER_US: u32 = 64;
/// The longest masked span the cycle counter is trusted for, us: the flash limit (board
/// flash.rs `LIMIT_MS`, 8 s) and the wait for a late end after it, which lasts until the 2 s
/// watchdog at most (flash.rs, fw-m2's F-T1), with margin; the application asserts the sum is
/// below. A cycle span
/// beyond it (a counter that runs faster than 64 MHz, as an emulator's may: T-A1-85 on
/// 3f4508ed) is taken as this long, so the time can jump ahead by at most about this much and
/// never by a whole wrap; a counter that wrapped gives a span too short, never one that goes
/// back (the result is never below the 16-bit count since the mark).
pub const MAX_SPAN_US: u32 = 10_500_000;

/// What the time driver and the core offer; the board implements it on the registers.
pub trait Clock {
    /// The 16-bit counter.
    fn cnt(&mut self) -> u16;
    /// Half periods flagged and not yet counted: the overflow and the halfway flag.
    fn flags(&mut self) -> (bool, bool);
    /// Clear those two flags and no other.
    fn clear_flags(&mut self);
    fn period(&mut self) -> u32;
    /// Set the period; alarms that are due then wake their tasks.
    fn set_period(&mut self, p: u32);
    /// The core cycle counter.
    fn cycles(&mut self) -> u32;
}

/// The time when interrupts were masked.
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    period: u32,
    cnt: u16,
    cycles: u32,
}

/// Interrupts are masked: note the time, with a half period flagged and not yet counted.
pub fn begin(c: &mut impl Clock) -> Mark {
    loop {
        let cnt = c.cnt();
        let cycles = c.cycles();
        let (over, half) = c.flags();
        // The pending half periods as the patched driver counts them (vendored g7250_late.rs):
        // with both flags, the parity from the counter's half, so that an interrupt held off for
        // an odd number of 3 or more up to here gives no step back either (fw-m2's R1 on
        // d3d8433c).
        let p = c.period();
        let period = p + crate::timekeep_late::half_periods(p, over, half, cnt & 0x8000 != 0);
        // No boundary between the reads: the flags belong to this half.
        if (c.cnt() ^ cnt) & 0x8000 == 0 {
            return Mark { period, cnt, cycles };
        }
    }
}

/// Ticks from the mark to a counter value read now, `cycles` the cycle counter read with it.
fn ticks(m: &Mark, cnt: u16, cycles: u32) -> u32 {
    let low = cnt.wrapping_sub(m.cnt) as u32;
    let about = (cycles.wrapping_sub(m.cycles) / CYCLES_PER_US).min(MAX_SPAN_US);
    // The value nearest to `about` that the counter allows (about + HALF cannot overflow).
    if about + HALF <= low { low } else { low + (about + HALF - low) / 65_536 * 65_536 }
}

/// Before interrupts are unmasked: count the half periods since the mark. A span under one half
/// period is left to the interrupt, which has at most one to count. Returns whether it counted.
pub fn end(c: &mut impl Clock, m: &Mark) -> bool {
    loop {
        let cnt = c.cnt();
        let cycles = c.cycles();
        let d = ticks(m, cnt, cycles);
        if d < HALF {
            return false;
        }
        c.clear_flags();
        // A boundary up to here may have its flag cleared or not: once more. A later one is
        // flagged, not counted here, and the interrupt counts it.
        if (c.cnt() ^ cnt) & 0x8000 == 0 {
            let boundaries = ((m.cnt as u32 % HALF) + d) / HALF;
            c.set_period(m.period + boundaries);
            return true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The counter and its flags; `t` in core cycles. Every access takes `step` cycles.
    struct Sim {
        t: u64,
        step: u64,
        over: bool,
        half: bool,
        period: u32,
        /// Error of the cycle counter, in parts per 100 000.
        skew: i64,
        /// The cycle counter when `t` is 0 (it starts in the boot stage, the timer later).
        cyc_off: u32,
    }

    const HC: u64 = (HALF * CYCLES_PER_US) as u64;

    impl Sim {
        fn at(t: u64, step: u64) -> Sim {
            Sim { t, step, over: false, half: false, period: (t / HC) as u32, skew: 0, cyc_off: 0 }
        }
        fn advance(&mut self, dt: u64) {
            let (a, b) = (self.t / HC, (self.t + dt) / HC);
            let n = b - a;
            if n >= 2 {
                self.over = true;
                self.half = true;
            } else if n == 1 {
                if b % 2 == 0 { self.over = true } else { self.half = true }
            }
            self.t += dt;
        }
        /// The driver's interrupt, as patched (vendored `g7250_late.rs`, the same file).
        fn isr(&mut self) {
            let upper = (self.t / CYCLES_PER_US as u64) as u16 & 0x8000 != 0;
            self.period += crate::timekeep_late::half_periods(self.period, self.over, self.half, upper);
            self.over = false;
            self.half = false;
        }
        /// The driver's interrupt as it was up to 9bc05a8d: one per flag.
        fn isr_unpatched(&mut self) {
            self.period += self.over as u32 + self.half as u32;
            self.over = false;
            self.half = false;
        }
        /// The driver's `now()`, without its interrupt having run.
        fn now(&self) -> u64 {
            let cnt = (self.t / CYCLES_PER_US as u64) as u16;
            ((self.period as u64) << 15) + (cnt as u32 ^ ((self.period & 1) << 15)) as u64
        }
        fn truth(&self) -> u64 {
            self.t / CYCLES_PER_US as u64
        }
    }

    impl Clock for Sim {
        fn cnt(&mut self) -> u16 {
            let v = (self.t / CYCLES_PER_US as u64) as u16;
            self.advance(self.step);
            v
        }
        fn flags(&mut self) -> (bool, bool) {
            let v = (self.over, self.half);
            self.advance(self.step);
            v
        }
        fn clear_flags(&mut self) {
            self.over = false;
            self.half = false;
            self.advance(self.step);
        }
        fn period(&mut self) -> u32 {
            self.advance(self.step);
            self.period
        }
        fn set_period(&mut self, p: u32) {
            self.period = p;
            self.advance(self.step);
        }
        fn cycles(&mut self) -> u32 {
            let v = ((self.t as i64 + self.t as i64 / 100_000 * self.skew) as u32).wrapping_add(self.cyc_off);
            self.advance(self.step);
            v
        }
    }

    /// One masked operation of `len` cycles from `t0`: the time is exact, before the interrupt
    /// has run (a read racing it), after it, and over the next boundary; and it never decreases.
    fn one(t0: u64, len: u64, step: u64, skew: i64) {
        let mut s = Sim::at(t0, step);
        s.skew = skew;
        let mut last = s.now();
        let m = begin(&mut s);
        s.advance(len);
        end(&mut s, &m);
        let mut check = |s: &Sim, what: &str| {
            assert_eq!(s.now(), s.truth(), "{what}: start {t0} length {len} step {step}");
            assert!(s.now() >= last);
            last = s.now();
        };
        check(&s, "before the interrupt");
        s.isr();
        check(&s, "after it");
        let to_next = HC - s.t % HC;
        s.advance(to_next - 1);
        check(&s, "before the next boundary");
        s.advance(1);
        check(&s, "a read racing the next boundary");
        s.isr();
        check(&s, "after the next boundary");
    }

    const US: u64 = CYCLES_PER_US as u64;
    const MAX: u64 = 8_000_000 * US;

    #[test]
    fn every_start_phase_with_lengths_up_to_8_s() {
        // Up to 8 s, and a late end up to the 2 s watchdog after it (flash.rs, F-T1).
        let lens = [0, 580, 30_000, 32_700, 32_768, 33_000, 65_000, 65_536, 66_000, 98_304, 1_100_000, 1_120_000, 2_200_000, 3_999_999, 8_000_000, 8_100_000, 9_999_000];
        for phase in 0..65_536u64 {
            for l in lens {
                one(40 * HC + phase * US, l * US, 8, 0);
            }
        }
    }

    #[test]
    fn every_length_up_to_8_s_at_chosen_phases() {
        for phase in [0, 1, 777, 16_384, 32_767, 32_768, 32_769, 50_000, 65_535u64] {
            for l in (0..=8_000_000u64).step_by(7) {
                one(6 * HC + phase * US + l % US, l * US, 8, 0);
            }
        }
    }

    #[test]
    fn a_boundary_at_every_point_of_the_hand_over() {
        // Every access in turn meets the boundary, at start and at end, with slow accesses too.
        for step in [1, 8, 64, 640, 6_400] {
            for off in 0..40 * step.min(64) {
                let off = off * step / step.min(64);
                let d = 30 * step;
                one(4 * HC + HC - off.min(HC - 1), 5 * HC + d, step, 0);
                for n in [1, 2, 33, 34, 244] {
                    one(4 * HC + 100, n * HC - 100 - off, step, 0);
                }
            }
        }
    }

    #[test]
    fn the_cycle_counter_wraps_and_may_differ() {
        // A wrap inside the operation.
        let wrap = 1u64 << 32;
        for l in [1_100_000u64, 4_000_000, 8_000_000] {
            for before in [1, l / 3, l - 1] {
                one(wrap - before * US, l * US, 8, 0);
            }
        }
        // A compile-time check of the test's own range: the wrap is far beyond the longest case.
        #[allow(clippy::assertions_on_constants)]
        const _: () = assert!((1u64 << 32) / 64 > 8 * 8_000_000);
        // 0.1 % apart, far more than two dividers of one clock can be: still exact.
        for skew in [-100, 100] {
            for l in (0..=8_000_000u64).step_by(9_973) {
                one(0, l * US, 8, skew);
            }
        }
        assert!(MAX < wrap);
    }

    #[test]
    fn a_cycle_counter_too_fast_or_wrapped_never_steps_time_back_t_a1_85() {
        // T-A1-85 (3f4508ed): a cycle counter that is not at 64 MHz of the timer's time (8.6 and
        // 20 times fast; at 8.6 times an 8.1 s span also wraps it). The time may be off, but it
        // never goes back, before or after the interrupt and over the next boundaries, and it is
        // never ahead by more than MAX_SPAN_US and a period.
        for skew in [760_000i64, 1_900_000] {
            for l in [32_768u64, 1_000_000, 4_000_000, 7_800_000, 8_100_000] {
                for phase in [0u64, 1, 16_384, 32_767, 32_768, 65_535] {
                    let mut s = Sim::at(9 * HC + phase * US, 8);
                    s.skew = skew;
                    let before = s.now();
                    let m = begin(&mut s);
                    s.advance(l * US);
                    end(&mut s, &m);
                    let mut last = before;
                    for k in 0..6 {
                        let n = s.now();
                        assert!(n >= last, "skew {skew} length {l} phase {phase} read {k}: {n} < {last}");
                        assert!(n <= s.truth() + MAX_SPAN_US as u64 + 2 * HALF as u64, "skew {skew} length {l}: {n} far ahead of {}", s.truth());
                        last = n;
                        if k % 2 == 0 {
                            s.isr();
                        } else {
                            s.advance(HC / 2);
                        }
                    }
                }
            }
        }
        // At 64 MHz the bound changes nothing: every span up to the flash limit stays exact
        // (the cases above with skew 0).
        #[allow(clippy::assertions_on_constants)]
        const _: () = assert!(MAX_SPAN_US > 10_000_000 + 2 * HALF);
    }

    #[test]
    fn a_half_period_pending_at_the_start_is_counted_once() {
        for len in [10, 580, 32_000, 33_000, 1_100_000, 4_000_000u64] {
            for phase in (0..32_000u64).step_by(101) {
                // Interrupts were masked across a boundary before the operation.
                let mut s = Sim::at(7 * HC - 5 * US, 8);
                s.advance(5 * US + phase * US);
                let m = begin(&mut s);
                s.advance(len * US);
                end(&mut s, &m);
                s.isr();
                assert_eq!(s.now(), s.truth(), "phase {phase} length {len}");
                // A period one short is hidden by the driver's race correction up to here.
                s.advance(HC - s.t % HC);
                assert_eq!(s.now(), s.truth(), "racing the next boundary: phase {phase} length {len}");
            }
        }
    }

    #[test]
    fn many_operations_in_a_row_lose_nothing() {
        // A compaction: an erase, then words, the interrupt sometimes late.
        let mut s = Sim::at(123_456, 8);
        let mut last = 0;
        for k in 0..20_000u64 {
            let len = if k % 500 == 0 { 1_100_000 + k * 37 } else { 100 + k % 480 };
            let m = begin(&mut s);
            s.advance(len * US);
            end(&mut s, &m);
            assert!(s.now() >= last);
            last = s.now();
            if k % 3 != 0 || len > 1_000 {
                s.isr();
            }
            assert_eq!(s.now(), s.truth());
            s.advance((k % 90) * US);
            s.isr();
        }
    }

    #[test]
    fn without_it_time_is_lost_and_can_step_back() {
        // What fw-01a108d does: the interrupt alone after the erase. With the driver as it was,
        // the time can step back; with the late-interrupt patch it is lost all the same, but
        // never goes back.
        for patched in [false, true] {
            let mut back = 0;
            for phase in (0..65_536u64).step_by(64) {
                let mut s = Sim::at(40 * HC + phase * US, 8);
                s.advance(1_100_000 * US);
                if patched { s.isr() } else { s.isr_unpatched() }
                assert!(s.truth() - s.now() > 900_000, "lost");
                s.advance(HC - s.t % HC - 1);
                let before = s.now();
                s.advance(1);
                back += (s.now() < before) as u32;
            }
            assert_eq!(back > 0, !patched);
        }
    }

    /// Emu's late erase on 3f4508ed (T-A1-85, job bt3): TIM12 19296 at entry and 23908 at the
    /// return, CYCCNT 926923504 at entry and 512000264 cycles to the return; `lag` half periods
    /// went by without the interrupt up to the entry (1: one flag pending; 2 or more: both).
    /// Returns the Sim at the entry and the last read before the hold-off (exact).
    fn emu_entry(lag: u64) -> (Sim, u64) {
        let t0 = 40 * HC + 19_296 * US;
        // From just before the last `lag` boundaries, without the interrupt.
        let mut s = Sim::at(if lag == 0 { t0 } else { (41 - lag) * HC - 5 * US }, 8);
        let first = s.now();
        assert_eq!(first, s.truth());
        s.advance(t0 - s.t);
        assert_eq!((s.over as u64 + s.half as u64, s.t), (lag.min(2), t0));
        s.cyc_off = 926_923_504u32.wrapping_sub(t0 as u32);
        (s, first)
    }

    /// Reads after the end: before the interrupt, after it, and racing the next boundaries;
    /// whether one went back, and whether all were exact. `unpatched`: the driver's interrupt
    /// as it was up to 9bc05a8d.
    fn reads_after(s: &mut Sim, mut last: u64, unpatched: bool) -> (bool, bool) {
        let (mut back, mut exact) = (false, true);
        let mut read = |s: &Sim| {
            let n = s.now();
            back |= n < last;
            exact &= n == s.truth();
            last = n;
        };
        let isr = |s: &mut Sim| if unpatched { s.isr_unpatched() } else { s.isr() };
        read(s);
        isr(s);
        read(s);
        for _ in 0..3 {
            s.advance(HC - s.t % HC - 1);
            read(s);
            s.advance(1);
            read(s);
            isr(s);
            read(s);
        }
        (back, exact)
    }

    /// `begin` as it was up to d3d8433c: one half period per pending flag.
    fn begin_unpatched(c: &mut Sim) -> Mark {
        loop {
            let cnt = c.cnt();
            let cycles = c.cycles();
            let (over, half) = c.flags();
            let period = c.period() + over as u32 + half as u32;
            if (c.cnt() ^ cnt) & 0x8000 == 0 {
                return Mark { period, cnt, cycles };
            }
        }
    }

    /// The half periods an interrupt held off for `lag` of them leaves uncounted, with the
    /// late-interrupt rule: none up to 3, then an even number.
    fn lost(lag: u64) -> u64 {
        if lag <= 2 { 0 } else { (lag - 2) / 2 * 2 * HALF as u64 }
    }

    #[test]
    fn emus_late_erase_replayed_is_exact_t_a1_85() {
        // timekeep begin/end over the span emu measured, with the update flag pending at entry
        // or not: exact and monotonic, before and after the interrupt. With the interrupt held
        // off for 3 to 5 half periods up to the entry (fw-m2's R1 on d3d8433c), begin counts
        // them as the patched driver does: the time lost then stays lost, but never goes back;
        // begin as it was steps back for 3 and 5.
        for lag in 0..=5 {
            for unpatched in [false, true] {
                let (mut s, first) = emu_entry(lag);
                let entry = s.t;
                let m = if unpatched { begin_unpatched(&mut s) } else { begin(&mut s) };
                // begin() reads the cycle counter one access after the timer.
                assert!(m.cycles.wrapping_sub(926_923_504) < 64, "{}", m.cycles);
                s.advance(entry + 512_000_264 - s.t);
                assert_eq!(s.cnt(), 23_908);
                assert!(end(&mut s, &m));
                let (back, exact) = reads_after(&mut s, first, false);
                assert_eq!(back, unpatched && lag >= 3 && lag % 2 == 1, "lag {lag} unpatched {unpatched}");
                if !unpatched {
                    assert_eq!(s.truth() - s.now(), lost(lag), "lag {lag}");
                    assert_eq!(exact, lost(lag) == 0, "lag {lag}");
                }
            }
        }
    }

    #[test]
    fn on_3f4508ed_the_erase_went_on_after_the_give_up_and_the_time_stepped_back_t_a1_85() {
        // Emu's return is 3f4508ed's give-up: 512000264 cycles is the limit (8 s, 512000000
        // cycles) and one poll; the erase was still running. timekeep counted up to there, and
        // the CPU's next fetch from the bank stalled until the erase ended (RM0468; the vector
        // table is in the bank too), so the time driver's interrupt was held off. On its late
        // run it counts the two flags it finds, however many half periods went by: with an odd
        // number of 3 or more, the period's parity is wrong and `now()` steps back by 65.5 ms
        // at the next boundary, before the interrupt has run (telemetry::wait spinning; the
        // panic at telemetry.rs:66). 7ceae91b waits for the end masked, in RAM: one span. The
        // late-interrupt patch of the driver: the same order never steps back.
        // Late up to 2 s: 7ceae91b's whole window past the limit before the watchdog, with 0, 1
        // or 2 half periods pending at entry (fw-m2's N1 on 9bc05a8d), and 3 to 5 held off up
        // to the entry (R1 on d3d8433c: lost, never back).
        let mut seen = [false; 2];
        for late in (0..2_000_000u64).step_by(997).chain([1_999_999]) {
            for lag in 0..=5 {
                // 3f4508ed: end() at the give-up, the rest of the erase without the interrupt.
                for unpatched in [true, false] {
                    let (mut s, before) = emu_entry(lag);
                    let entry = s.t;
                    let m = begin(&mut s);
                    s.advance(entry + 512_000_264 - s.t);
                    end(&mut s, &m);
                    let giveup = s.t;
                    s.advance(late * US);
                    let k = s.t / HC - giveup / HC;
                    let (back, _) = reads_after(&mut s, before, unpatched);
                    assert_eq!(back, unpatched && k >= 3 && k % 2 == 1, "late {late} lag {lag} unpatched {unpatched}: {k} half periods");
                    if unpatched {
                        seen[back as usize] = true;
                    }
                }
                // 7ceae91b: the same erase, one span up to its end.
                let (mut s, before) = emu_entry(lag);
                let entry = s.t;
                let m = begin(&mut s);
                s.advance(entry + 512_000_264 + late * US - s.t);
                end(&mut s, &m);
                assert_eq!(reads_after(&mut s, before, false), (false, lost(lag) == 0), "7ceae91b: late {late} lag {lag}");
                assert_eq!(s.truth() - s.now(), lost(lag), "7ceae91b: late {late} lag {lag}");
            }
        }
        assert_eq!(seen, [true, true]);
    }

    #[test]
    fn an_interrupt_held_off_for_3_4_or_5_half_periods_loses_time_but_never_steps_back() {
        // The late-interrupt patch (vendored g7250_late.rs): held off from any point of a half
        // period for k half periods, the interrupt counts 2 or 3 so that the period's parity
        // matches the counter's half. The time lost is k - 2 half periods rounded down to even
        // (3: none), it is never ahead, and no read goes back: after the interrupt, and racing
        // the next boundaries. The driver as it was steps back for k = 3 and 5.
        for k in 3..=5u64 {
            for from in (0..HC).step_by(4_093).chain([0, 1, HC - 1]) {
                for into in (0..HC).step_by(4_099).chain([0, 1, HC - 1]) {
                    for unpatched in [false, true] {
                        let mut s = Sim::at(40 * HC + from, 8);
                        let last = s.now();
                        // From `from` into the k-th boundary on, by `into`.
                        s.advance(k * HC - from + into);
                        assert_eq!(s.t / HC - 40, k);
                        let mut reads = vec![last];
                        if unpatched { s.isr_unpatched() } else { s.isr() }
                        if !unpatched {
                            let lost = (k - 2) / 2 * 2 * HALF as u64;
                            assert_eq!(s.truth() - s.now(), lost, "k {k} from {from} into {into}");
                        }
                        reads.push(s.now());
                        for _ in 0..3 {
                            s.advance(HC - s.t % HC - 1);
                            reads.push(s.now());
                            s.advance(1);
                            reads.push(s.now());
                            if unpatched { s.isr_unpatched() } else { s.isr() }
                            reads.push(s.now());
                            assert!(s.now() <= s.truth());
                        }
                        let back = reads.windows(2).any(|w| w[1] < w[0]);
                        assert_eq!(back, unpatched && k % 2 == 1, "k {k} from {from} into {into} unpatched {unpatched}: {reads:?}");
                    }
                }
            }
        }
    }
}
