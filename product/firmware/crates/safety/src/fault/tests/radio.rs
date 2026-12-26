// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Host tests for the radio-target M3 tests (analysis/m3-evidence.md section 3; PLAN 23): the
//! fault latch's clearing rules. A child of fault.rs's `mod tests`.

use super::*;

#[test]
fn with_a_class_1_and_a_class_2_code_fault_class_is_2_and_a_clear_clears_nothing_t_a3_14() {
    // T-A3-14 (A3.5): with a class 1 and a class 2 code flagged, FAULT_CLASS is 2 and FAULT_CLEAR
    // is rejected with NOT_CLEARABLE, clearing nothing; with only class 1 codes whose conditions
    // are gone, all flags clear.
    let mut f = Faults::new();
    f.raise_at(code::WDT_RESET_AT_START, 0);
    f.raise_at(code::INTERNAL_ERROR, 0);
    assert_eq!(f.class(), 2);
    let flags = f.flags();
    assert_eq!(f.clear(f.first_code(), 20_000, |_| true), Err(ClearReject::NotClearable));
    assert_eq!(f.flags(), flags, "nothing cleared");
    // Only class 1 codes, both gone: all clear with the first code.
    let mut f = Faults::new();
    f.raise_at(code::WDT_RESET_AT_START, 0);
    f.raise_at(code::SWR_REPEATED, 0);
    assert_eq!(f.class(), 1);
    assert_eq!(f.clear(f.first_code(), 20_000, |_| true), Ok(()));
    assert_eq!((f.flags(), f.class(), f.safety_state()), (0, 0, 0));
}

#[test]
fn a_class_1_fault_clears_only_with_its_code_and_its_condition_gone_and_a_clear_does_not_re_arm_t_a3_04() {
    // T-A3-04 (A3.5): only the current code clears it, only when its condition is gone. The
    // latch has no path to the TX core, so a clear arms nothing: the arm dropped by the fault
    // (DropReason::Fault, tx tests) stays dropped until the host arms again.
    let mut f = Faults::new();
    f.raise_at(code::SWR_REPEATED, 0);
    assert_eq!(f.clear(code::PA_OVERTEMP as u32, 20_000, |_| true), Err(ClearReject::BadValue), "another code");
    assert_eq!(f.clear(code::SWR_REPEATED as u32, 20_000, |_| false), Err(ClearReject::NotClearable), "the condition stands");
    assert_eq!(f.flags(), 1 << code::SWR_REPEATED, "still flagged");
    assert_eq!(f.clear(code::SWR_REPEATED as u32, 20_000, |_| true), Ok(()));
    assert_eq!(f.safety_state(), 0);
}
