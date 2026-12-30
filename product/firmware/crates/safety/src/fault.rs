// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The fault state of A3.5 (0007 Decision 5): `SAFETY_STATE`, `FAULT_CODE` (first cause),
//! `FAULT_FLAGS` (bit *c* for every code since the last clear), `FAULT_CLASS` (the highest class
//! among them), and the `FAULT_CLEAR` rules (B8.4; Table B8-3 "Fault code").
//!
//! Class 2 is latched until a reset and never cleared by `FAULT_CLEAR`. Class 1 is cleared by the
//! owner writing the current `FAULT_CODE` once every flagged code is class 1 and not escalated,
//! its condition is gone and [`HOLD_OFF_MS`] have passed since the latest entry. The third entry
//! of the same class 1 code since power-on is escalated: class 2 (counters.rs counts them).

/// Fault codes (Table B8-3).
pub mod code {
    pub const SWR_REPEATED: u8 = 2;
    pub const PA_OVERTEMP: u8 = 3;
    pub const SENSOR_IMPLAUSIBLE: u8 = 9;
    pub const RF_NOT_KEYED: u8 = 10;
    pub const TX_PATH_NOT_BLOCKED: u8 = 16;
    pub const WDT_RESET_AT_START: u8 = 17;
    pub const SELFTEST_FAILED: u8 = 18;
    pub const INTERNAL_ERROR: u8 = 19;
}

/// What raises each code at start (0089 (a); A3.5 "the start-up self-check"): there is no
/// separate self-test in r1.0. A cause found at start takes the code of the check that finds it:
/// 16 at the first TX path check (A3.6b), 17 for a processor watchdog reset or an unexpected stop
/// (A3.5, A3.6), 9 at the first sensor read (0090; its rules wait for P-SEN-2). Code 18
/// `SELFTEST_FAILED` stays reserved for a later self-test and is never raised ([`may_raise`]).
/// Code 19 `INTERNAL_ERROR` is raised for flash work that fails (B2.3; 0065) and for a firmware
/// consistency check that fails without stopping the firmware; the log names the check by one
/// of the short fixed codes of [`internal`].
pub mod internal {
    /// Flash work that failed (B2.3; 0065; T-A1-85).
    pub const FLASH: &str = "flash";
    /// A limit sample that cannot happen (keyed with no class or no estimate; limits.rs).
    pub const LIMITS: &str = "limits";
    /// A PA DAC drive write (DAC channel 1, SPI2) that failed while keying (spec 5fdd109; fw-m2's
    /// review of the TX path, F2): the fault entry unkeys and drops the arm (A3.5).
    /// The code's form is the spec's (lower-case letters, digits, hyphens; fw's T-A3-79 re-audit).
    pub const PA_DAC: &str = "pa-dac";
    /// RF off (the FPGA's transmit bits off) that did not reach the FPGA while RF was on: A3.9a
    /// item 1c's log entry, `rf-off` (0131; T-A3-80).
    pub const RF_OFF: &str = "rf-off";
    /// A 0x01 frame found with byte 0 bit 2, the FPGA's TX enable, set before its write: not
    /// written (B6.1, A3.5; 0146; [HIS] HIS 80; rx_frame::frame_writable).
    pub const FRAME_TX_BIT: &str = "frame-tx-bit";
    /// A3.6 "Stall while keyed" (0147 (b)): raised at the start after the backstop's reset, which
    /// finds `restart: stop keyed-stall` as the previous run's last entry (in place of the
    /// unexpected stop's WDT_RESET_AT_START). Class 2: latched until the next reset.
    pub const KEYED_STALL: &str = "keyed-stall";
    /// An enabled interrupt other than the backstop's found at priority 0 at the start's check
    /// (spec ba97dbad, A3.6: the backstop's timer interrupt above every network, DUC and FPGA bus
    /// interrupt; gate's review 232).
    pub const IRQ_PRIORITY: &str = "irq-priority";
    /// The time base DL1 counts the DRDY vector on (the DWT cycle counter) stopped: a vector's
    /// span read 0 cycles (spec 9686ae02, A3.10; T-A3-83): class 2, TX blocked until a reset,
    /// DDC0 stopped until then with its losses in rx_lost, no processor reset while it stays
    /// stopped. Not a stop code (`restart: stop` never names it), so not held to their 12.
    pub const DL1_CYCLE_COUNTER: &str = "dl1-cycle-counter";
    /// The net task ended (net::run returned: the CH394 does not answer at the start, or its
    /// ports cannot be opened again after a reset): no safety tick, no limit and no keyed
    /// timeout runs any more, so TX is blocked until a reset (class 2; gate on the net-task
    /// sections, 30 Dec). Not a stop code (`restart: stop` never names it).
    pub const NET_TASK: &str = "net-task-ended";
}

/// Whether `c` may be raised in this firmware: a fault code of Table B8-3, and not code 18,
/// reserved (0089 (a)).
pub const fn may_raise(c: u8) -> bool {
    class_of(c) != 0 && c != code::SELFTEST_FAILED
}

/// The class of a code (Table B8-3): 1 host-clearable, 2 latched until reset; 0 for a code
/// that is not a fault (reserved or none).
pub const fn class_of(c: u8) -> u8 {
    match c {
        code::SWR_REPEATED | code::PA_OVERTEMP | code::WDT_RESET_AT_START => 1,
        code::SENSOR_IMPLAUSIBLE | code::RF_NOT_KEYED | code::TX_PATH_NOT_BLOCKED | code::SELFTEST_FAILED | code::INTERNAL_ERROR => 2,
        _ => 0,
    }
}

/// Why a `FAULT_CLEAR` write is refused (B8.4 write reject reasons).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClearReject {
    NotClearable,
    BadValue,
}

/// A clear needs this long since the latest fault entry (A3.5 "Clearing"; 0022 §27).
pub const HOLD_OFF_MS: u64 = 10_000;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Faults {
    first: u8,
    flags: u32,
    /// Class 1 codes escalated to class 2 (bit per code).
    escalated: u32,
    /// Time of the latest entry, ms.
    last_entry_ms: u64,
}

impl Faults {
    pub const fn new() -> Self {
        Faults { first: 0, flags: 0, escalated: 0, last_entry_ms: 0 }
    }

    /// Enter the fault state with `c` at `now_ms` (A3.5 "Entry"). Returns true if `c` was not set
    /// yet (a new entry: log it and push the registers). For a class 1 code, use
    /// [`Self::raise_counted`].
    pub fn raise(&mut self, c: u8) -> bool {
        self.raise_at(c, self.last_entry_ms)
    }

    /// As [`Self::raise`], with the entry time.
    pub fn raise_at(&mut self, c: u8, now_ms: u64) -> bool {
        if !may_raise(c) {
            return false;
        }
        let bit = 1u32 << c;
        let new = self.flags & bit == 0;
        if self.first == 0 {
            self.first = c;
        }
        self.flags |= bit;
        self.last_entry_ms = self.last_entry_ms.max(now_ms);
        new
    }

    /// A class 1 code's entry, `count` being its entry count since power-on after this one
    /// (counters.rs): from the third it is escalated, class 2 (A3.5 "Escalation").
    pub fn raise_counted(&mut self, c: u8, now_ms: u64, count: u32) -> bool {
        if count >= crate::counters::ESCALATE_AT {
            self.escalated |= 1 << c;
        }
        self.raise_at(c, now_ms)
    }

    /// Whether a code is set and escalated.
    pub fn is_escalated(&self, c: u8) -> bool {
        self.escalated & self.flags & (1 << c) != 0
    }

    /// In the fault state: unkey, no arm (A3.5 "Effect").
    pub fn active(&self) -> bool {
        self.flags != 0
    }
    pub fn safety_state(&self) -> u32 {
        self.active() as u32
    }
    pub fn first_code(&self) -> u32 {
        self.first as u32
    }
    pub fn flags(&self) -> u32 {
        self.flags
    }
    /// The highest class among the codes set (escalated codes count as class 2).
    pub fn class(&self) -> u32 {
        let mut c = 0;
        for i in 1..32u8 {
            if self.flags & (1 << i) != 0 {
                c = c.max(if self.escalated & (1 << i) != 0 { 2 } else { class_of(i) });
            }
        }
        c as u32
    }

    /// `FAULT_CLEAR` with value `v` at `now_ms` (A3.5 "Clearing"; B8.4; Table B8-2 0x0215):
    /// - no fault: 0 is `NOT_CLEARABLE`, any other value `BAD_VALUE` (0039);
    /// - a value other than the current `FAULT_CODE`: `BAD_VALUE`;
    /// - the current code: all flags cleared if every flagged code is class 1 and not escalated,
    ///   its condition is gone (`gone`), and [`HOLD_OFF_MS`] have passed since the latest entry;
    ///   else `NOT_CLEARABLE` and nothing changes. A clear never re-arms (the caller only clears).
    pub fn clear(&mut self, v: u32, now_ms: u64, gone: impl Fn(u8) -> bool) -> Result<(), ClearReject> {
        if self.flags == 0 {
            return Err(if v == 0 { ClearReject::NotClearable } else { ClearReject::BadValue });
        }
        if v != self.first as u32 {
            return Err(ClearReject::BadValue);
        }
        let all_ok = (1..32u8).filter(|&i| self.flags & (1 << i) != 0).all(|i| class_of(i) == 1 && self.escalated & (1 << i) == 0 && gone(i));
        if !all_ok || now_ms.saturating_sub(self.last_entry_ms) < HOLD_OFF_MS {
            return Err(ClearReject::NotClearable);
        }
        // The escalation stays with the entry counters (power-on only); the flags go.
        *self = Faults { last_entry_ms: self.last_entry_ms, ..Faults::new() };
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // The host tests of the radio-target M3 tests (PLAN 23), with these helpers: fault/tests/radio.rs.
    mod radio;

    #[test]
    fn classes_per_table_b8_3() {
        for c in [2, 3, 17] {
            assert_eq!(class_of(c), 1, "{c}");
        }
        for c in [9, 10, 16, 18, 19] {
            assert_eq!(class_of(c), 2, "{c}");
        }
        for c in [0, 1, 4, 5, 6, 7, 8, 11, 20, 31] {
            assert_eq!(class_of(c), 0, "{c}");
        }
    }

    #[test]
    fn first_cause_flags_and_class() {
        let mut f = Faults::new();
        assert_eq!((f.safety_state(), f.first_code(), f.flags(), f.class()), (0, 0, 0, 0));
        assert!(f.raise(code::INTERNAL_ERROR));
        assert!(!f.raise(code::INTERNAL_ERROR), "already set: no new entry");
        assert!(f.raise(code::TX_PATH_NOT_BLOCKED));
        assert_eq!(f.safety_state(), 1);
        assert_eq!(f.first_code(), 19, "the first cause stays");
        assert_eq!(f.flags(), (1 << 19) | (1 << 16));
        assert_eq!(f.class(), 2);
        assert!(f.active());
        assert!(!f.raise(4), "a reserved code is not a fault");
    }

    #[test]
    fn class_2_is_latched_until_reset() {
        let mut f = Faults::new();
        let gone = |_| true;
        assert_eq!(f.clear(0, 0, gone), Err(ClearReject::NotClearable));
        assert_eq!(f.clear(7, 0, gone), Err(ClearReject::BadValue));
        f.raise_at(code::INTERNAL_ERROR, 0);
        assert_eq!(f.clear(19, 60_000, gone), Err(ClearReject::NotClearable));
        assert_eq!(f.clear(0, 60_000, gone), Err(ClearReject::BadValue), "not the current code");
        assert_eq!((f.flags(), f.class()), (1 << 19, 2), "nothing cleared");
    }

    #[test]
    fn class_1_clear_after_the_hold_off_with_the_condition_gone() {
        // T-A3-23: under 10 s after the latest entry NOT_CLEARABLE even with the condition gone;
        // after 10 s it clears; the current code only; condition not gone NOT_CLEARABLE.
        let mut f = Faults::new();
        f.raise_counted(code::WDT_RESET_AT_START, 1_000, 1);
        assert_eq!(f.class(), 1);
        assert_eq!(f.clear(17, 10_999, |_| true), Err(ClearReject::NotClearable));
        assert_eq!(f.clear(2, 11_000, |_| true), Err(ClearReject::BadValue));
        assert_eq!(f.clear(17, 11_000, |_| false), Err(ClearReject::NotClearable));
        assert_eq!(f.clear(17, 11_000, |_| true), Ok(()));
        assert_eq!((f.safety_state(), f.first_code(), f.flags(), f.class()), (0, 0, 0, 0));
        // A newer entry restarts the hold-off for all.
        let mut f = Faults::new();
        f.raise_counted(code::WDT_RESET_AT_START, 0, 1);
        f.raise_counted(code::SWR_REPEATED, 8_000, 1);
        assert_eq!(f.clear(17, 12_000, |_| true), Err(ClearReject::NotClearable));
        assert_eq!(f.clear(17, 18_000, |_| true), Ok(()));
        // A class 2 code with a class 1 one: not clearable.
        let mut f = Faults::new();
        f.raise_counted(code::WDT_RESET_AT_START, 0, 1);
        f.raise_at(code::INTERNAL_ERROR, 0);
        assert_eq!(f.clear(17, 60_000, |_| true), Err(ClearReject::NotClearable));
    }

    #[test]
    fn the_third_entry_of_a_class_1_code_is_class_2() {
        let mut f = Faults::new();
        f.raise_counted(code::SWR_REPEATED, 0, 2);
        assert_eq!(f.class(), 1);
        assert_eq!(f.clear(2, 20_000, |_| true), Ok(()));
        f.raise_counted(code::SWR_REPEATED, 30_000, 3);
        assert!(f.is_escalated(code::SWR_REPEATED));
        assert_eq!(f.class(), 2, "escalated: latched until reset");
        assert_eq!(f.clear(2, 90_000, |_| true), Err(ClearReject::NotClearable));
    }

    #[test]
    fn no_separate_self_test_code_18_is_reserved_and_19_names_its_check_0089() {
        // 0089 (a): code 18 keeps its class in Table B8-3 but is never raised in r1.0.
        assert_eq!(class_of(code::SELFTEST_FAILED), 2);
        assert!(!may_raise(code::SELFTEST_FAILED));
        let mut f = Faults::new();
        assert!(!f.raise(code::SELFTEST_FAILED));
        assert_eq!((f.flags(), f.first_code()), (0, 0), "nothing entered");
        // The start-up checks raise their own codes; 19 stays for flash work and consistency.
        for c in [code::TX_PATH_NOT_BLOCKED, code::WDT_RESET_AT_START, code::SENSOR_IMPLAUSIBLE, code::INTERNAL_ERROR] {
            assert!(may_raise(c), "{c}");
        }
        // The check codes are short, fixed, one word (the form of `restart: stop <code>`).
        // Every code of `internal`: lower-case letters, digits and hyphens (the spec's code form).
        for k in [internal::FLASH, internal::LIMITS, internal::PA_DAC, internal::RF_OFF] {
            assert!(!k.is_empty() && k.len() <= 12 && k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'), "{k}");
        }
        // Spec 9686ae02's name for DL1's stopped time base: the same form, longer (not a stop code).
        let k = internal::DL1_CYCLE_COUNTER;
        assert!(k == "dl1-cycle-counter" && k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
        // The net task's end (gate on the net-task sections): the same form, not a stop code.
        let k = internal::NET_TASK;
        assert!(k == "net-task-ended" && k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-'));
        // Once (gate on spec 9686ae02): the board raises it every second while the stop is
        // latched; INTERNAL_ERROR enters once, a second raise is no new entry.
        let mut g = Faults::new();
        assert!(g.raise(code::INTERNAL_ERROR), "the first: a new entry");
        for _ in 0..5 {
            assert!(!g.raise(code::INTERNAL_ERROR), "again: none");
        }
        assert_eq!(g.flags(), 1 << code::INTERNAL_ERROR);
    }
}
