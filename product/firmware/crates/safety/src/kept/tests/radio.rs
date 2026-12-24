// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Host tests for the radio-target M3 tests (analysis/m3-evidence.md section 3; PLAN 23): the
//! fault entry counters kept over resets. A child of kept.rs's `mod tests`, using its helpers.

use super::*;
use crate::fault::code::SWR_REPEATED;

/// SWR_REPEATED's entry counter.
fn swr_entries(n: &Newest) -> u32 {
    let i = crate::counters::COUNTED_CODES.iter().position(|&c| c == SWR_REPEATED).unwrap();
    n.counters().entries[i]
}

/// One SWR_REPEATED entry in the run, as the board does it: counted in the kept block, then
/// raised with its count (fault.rs raise_counted).
fn enter(n: &mut Newest, m: &mut Ram, f: &mut crate::fault::Faults, now: u64) {
    let mut c = n.counters();
    let k = c.count_entry(SWR_REPEATED).unwrap();
    n.set(m, &c);
    f.raise_counted(SWR_REPEATED, now, k);
}

#[test]
fn the_third_swr_repeated_since_power_on_is_class_2_kept_over_a_restart_and_from_0_after_a_power_cycle_t_a3_24() {
    // T-A3-24 (A3.5 "Escalation"): the third SWR_REPEATED entry since power-on gives FAULT_CLASS 2
    // and cannot be cleared by FAULT_CLEAR; after RESTART the counters are kept and a further
    // entry is class 2 again; after a power cycle the count starts at 0.
    let power_on = Flags { power_on: true, brown_out: true, pin: true, ..Flags::default() };
    let restart = Flags { software: true, pin: true, ..Flags::default() };
    let mut m = Ram { w: [0; WORDS], bad: [true; WORDS], reads: Cell::new(0), writes: vec![] };
    let (mut n, _, mut f) = one_start(&mut m, power_on, false);
    // Two entries, each cleared (unkeyed, 10 s after it): class 1.
    for i in 0..2u64 {
        let t = i * 20_000;
        enter(&mut n, &mut m, &mut f, t);
        assert_eq!(f.class(), 1, "entry {}", i + 1);
        assert_eq!(f.clear(SWR_REPEATED as u32, t + 10_000, |_| true), Ok(()));
    }
    // The third: class 2, not clearable.
    enter(&mut n, &mut m, &mut f, 40_000);
    assert_eq!((f.class(), f.is_escalated(SWR_REPEATED)), (2, true));
    assert_eq!(f.clear(SWR_REPEATED as u32, 60_000, |_| true), Err(crate::fault::ClearReject::NotClearable));
    assert_eq!(swr_entries(&n), 3);
    // RESTART: the counters are kept; the latch starts empty, and the next entry is class 2.
    let (mut n, kept, mut f) = one_start(&mut m, restart, false);
    assert!(kept);
    assert_eq!((swr_entries(&n), f.class()), (3, 0));
    enter(&mut n, &mut m, &mut f, 1_000);
    assert_eq!(f.class(), 2, "the fourth since power-on");
    // A power cycle: from 0, the next entry is class 1 again.
    let (mut n, kept, mut f) = one_start(&mut m, power_on, false);
    assert!(!kept);
    assert_eq!(swr_entries(&n), 0);
    enter(&mut n, &mut m, &mut f, 1_000);
    assert_eq!(f.class(), 1, "the first after a power cycle");
}

#[test]
fn a_class_2_fault_is_cleared_by_the_reset_and_a_start_with_its_cause_gone_flags_nothing_t_a3_05() {
    // T-A3-05 (A3.5 "Clearing": class 2 only by a reset): a run with INTERNAL_ERROR (19, class
    // 2) and one with SWR_REPEATED escalated to class 2 (its third entry) cannot clear it with
    // FAULT_CLEAR; after a RESTART (a software reset) or a watchdog reset the next run's latch
    // holds no class 2 code: its cause gone, nothing flags it at start (the watchdog start enters
    // only WDT_RESET_AT_START, class 1, the positive control that one_start does enter at start).
    use crate::fault::code::{INTERNAL_ERROR, WDT_RESET_AT_START};
    use crate::fault::ClearReject;
    let power_on = Flags { power_on: true, brown_out: true, pin: true, ..Flags::default() };
    let restart = Flags { software: true, pin: true, ..Flags::default() };
    let wdt = Flags { independent_watchdog: true, pin: true, ..Flags::default() };
    for (name, reset) in [("RESTART", restart), ("watchdog", wdt)] {
        let mut m = Ram { w: [0; WORDS], bad: [true; WORDS], reads: Cell::new(0), writes: vec![] };
        // INTERNAL_ERROR: class 2, not clearable, also long after.
        let (_, _, mut f) = one_start(&mut m, power_on, false);
        f.raise_at(INTERNAL_ERROR, 1_000);
        assert_eq!(f.class(), 2, "{name}");
        assert_eq!(f.clear(INTERNAL_ERROR as u32, 600_000, |_| true), Err(ClearReject::NotClearable), "{name}");
        let (_, kept, f) = one_start(&mut m, reset, false);
        assert!(kept, "{name}: not a power loss");
        assert_eq!(f.flags() & (1 << INTERNAL_ERROR), 0, "{name}: 19 gone with the reset");
        assert_ne!(f.class(), 2, "{name}: no class 2 at the start");
        let want = if name == "watchdog" { (1, WDT_RESET_AT_START as u32, 1 << WDT_RESET_AT_START) } else { (0, 0, 0) };
        assert_eq!((f.class(), f.first_code(), f.flags()), want, "{name}: only what this start enters");
        // SWR_REPEATED escalated: class 2 by its third entry, cleared by the reset as well.
        let (mut n, _, mut f) = one_start(&mut m, power_on, false);
        for i in 0..3u64 {
            enter(&mut n, &mut m, &mut f, i * 20_000);
            if i < 2 {
                assert_eq!(f.clear(SWR_REPEATED as u32, i * 20_000 + 10_000, |_| true), Ok(()), "{name}: entry {}", i + 1);
            }
        }
        assert_eq!((f.class(), f.is_escalated(SWR_REPEATED)), (2, true), "{name}");
        assert_eq!(f.clear(SWR_REPEATED as u32, 600_000, |_| true), Err(ClearReject::NotClearable), "{name}");
        let (_, _, f) = one_start(&mut m, reset, false);
        assert_eq!((f.flags() & (1 << SWR_REPEATED), f.is_escalated(SWR_REPEATED)), (0, false), "{name}: the escalated flag gone with the reset");
        assert_eq!((f.class(), f.first_code(), f.flags()), want, "{name}");
    }
}

#[test]
fn two_swr_repeated_entries_and_trip_count_survive_a_restart_and_a_watchdog_reset_so_the_third_is_class_2_t_a3_60() {
    // T-A3-60 (A3.5 "Counters", "Escalation"; P-SYS-9 aside: RAM kept over a reset is the
    // kept block here): two SWR_REPEATED entries, each a trip counted in TRIP_COUNT, each cleared;
    // a RESTART, then a processor watchdog reset: the entry counter and TRIP_COUNT unchanged by
    // both (the watchdog start counts its own WDT_RESET_AT_START, not SWR_REPEATED), so the third
    // SWR_REPEATED entry is class 2. A power cycle clears both: the next entry is class 1.
    let power_on = Flags { power_on: true, brown_out: true, pin: true, ..Flags::default() };
    let restart = Flags { software: true, pin: true, ..Flags::default() };
    let wdt = Flags { independent_watchdog: true, pin: true, ..Flags::default() };
    let mut m = Ram { w: [0; WORDS], bad: [true; WORDS], reads: Cell::new(0), writes: vec![] };
    // An entry with its trip, as the board counts them (TRIP_COUNT in the kept block).
    let trip_and_enter = |n: &mut Newest, m: &mut Ram, f: &mut crate::fault::Faults, now: u64| {
        let mut c = n.counters();
        c.trip_count += 1;
        n.set(m, &c);
        enter(n, m, f, now);
    };
    let (mut n, _, mut f) = one_start(&mut m, power_on, false);
    for i in 0..2u64 {
        trip_and_enter(&mut n, &mut m, &mut f, i * 20_000);
        assert_eq!(f.class(), 1, "entry {}", i + 1);
        assert_eq!(f.clear(SWR_REPEATED as u32, i * 20_000 + 10_000, |_| true), Ok(()));
    }
    assert_eq!((swr_entries(&n), n.counters().trip_count), (2, 2));
    let (_, kept, f) = one_start(&mut m, restart, false);
    assert!(kept && f.class() == 0, "RESTART: kept, nothing entered");
    let (mut n, kept, mut f) = one_start(&mut m, wdt, false);
    assert!(kept, "watchdog: kept");
    assert_eq!(f.first_code(), crate::fault::code::WDT_RESET_AT_START as u32, "the watchdog start enters its own code");
    assert_eq!((swr_entries(&n), n.counters().trip_count), (2, 2), "unchanged over the RESTART and the watchdog reset");
    assert_eq!(f.clear(f.first_code(), 10_000, |_| true), Ok(()), "17 cleared, the latch empty");
    trip_and_enter(&mut n, &mut m, &mut f, 20_000);
    assert_eq!((f.class(), f.is_escalated(SWR_REPEATED), swr_entries(&n), n.counters().trip_count), (2, true, 3, 3), "the third entry: class 2");
    // A power cycle clears both.
    let (mut n, kept, mut f) = one_start(&mut m, power_on, false);
    assert!(!kept);
    assert_eq!((swr_entries(&n), n.counters().trip_count), (0, 0), "from 0 after a power cycle");
    trip_and_enter(&mut n, &mut m, &mut f, 1_000);
    assert_eq!(f.class(), 1, "the first after a power cycle");
}

#[test]
fn an_unexpected_stop_start_reads_drop_reason_5_reset_with_wdt_reset_at_start_t_a3_62() {
    // T-A3-62 (A3.6 "Evidence at the next start"; 0075 point 4, 0078; Table A3-1 event 5): after
    // a processor fault the stop path cleared the commanded-reset word and logged `restart:
    // processor fault <kind>`, then a software reset. The boot stage judges an unexpected stop;
    // the start enters WDT_RESET_AT_START; the new TX core reads disarmed, drop reason 5 RESET,
    // and the board's fault entry (tx.drop(Fault)) leaves it at 5 with its token. Positive
    // control: a commanded RESTART (its reason line, the word naming it) is no unexpected stop and
    // enters nothing; its core reads 5 as well.
    use crate::fault::code::WDT_RESET_AT_START;
    use crate::tx::{ArmState, DropReason, MEASURED, RfActuator, TxCore};
    struct NoRf;
    impl RfActuator for NoRf {
        fn unkey(&mut self) {
            panic!("nothing is keyed at a start");
        }
    }
    let power_on = Flags { power_on: true, brown_out: true, pin: true, ..Flags::default() };
    let sw = Flags { software: true, pin: true, ..Flags::default() };
    let mut m = Ram { w: [0; WORDS], bad: [true; WORDS], reads: Cell::new(0), writes: vec![] };
    let _ = one_start(&mut m, power_on, false);
    // The start as the boot stage judges it, then the application's (one_start, a new core).
    let start = |m: &mut Ram, last: (u32, &[u8])| {
        let stop = unexpected_stop(sw, read_commanded(&*m), Some(last));
        clear_commanded(m);
        let (_, _, f) = one_start(m, sw, stop);
        let mut tx = TxCore::new(7, &MEASURED);
        let token = tx.token();
        if f.active() {
            assert!(!tx.drop(DropReason::Fault, &mut NoRf), "a new core is disarmed: no push");
        }
        (stop, f, tx.state(), tx.arm_state_reg() >> 16 & 0xFF, tx.token() == token)
    };
    let reset = DropReason::Reset as u32;
    // The fault path: the word cleared, its line logged, a software reset.
    set_commanded(&mut m, 10);
    clear_commanded(&mut m);
    let (stop, f, state, reason, same_token) = start(&mut m, (11, &b"restart: processor fault usage"[..]));
    assert!(stop, "an unexpected stop");
    assert_eq!((f.first_code(), f.class()), (WDT_RESET_AT_START as u32, 1));
    assert_eq!((state, reason, same_token), (ArmState::Disarmed, reset, true), "drop reason 5 RESET, not 6");
    // A commanded RESTART: no unexpected stop, nothing entered, drop reason 5.
    set_commanded(&mut m, 12);
    let (stop, f, state, reason, _) = start(&mut m, (12, &b"restart: restart"[..]));
    assert!(!stop && !f.active(), "commanded: no unexpected stop");
    assert_eq!((state, reason), (ArmState::Disarmed, reset));
}
