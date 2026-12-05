// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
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
