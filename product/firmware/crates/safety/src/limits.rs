// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The sensor limits of Table A3-2 (A3.4, A3.4a, A3.5), as a pure evaluator: one [`Sample`] of
//! the measured values in, the actions of the rows out ([`Outcome`]: a power cap, an unkey with
//! its limit id, a fault). The caller (the key path) carries the actions out.
//!
//! Every threshold waits for a radio measurement (Annex P: P-PWR-2, P-SEN-1 to P-SEN-4; HIS-11,
//! HIS-12). [`Thresholds::PENDING`] has none, and a row without its thresholds never acts, so
//! this evaluator is inert until Annex P is measured. Transmit stays closed meanwhile anyway
//! (`NOT_CALIBRATED` at the arm, tx.rs). The host tests set test values.
//!
//! The thresholds given are those in force (A3.4 rule 1: the strictest of the built-in,
//! persistent and session tiers); the tiers are combined by the caller.
//!
//! Reporting (Table B8-2): `LIMIT_STATUS` bit *n* limit *n* limiting (`WARN` or `REDUCE`), bit
//! 16 + *n* tripped (`UNKEY` or stronger) since the last TX request; `TRIP_COUNT` counts the trips
//! with action `UNKEY` or stronger (A3.5); `LIMIT_INHIBIT` bit *n* limit *n* holds an inhibit.
//! Limit ids: Table B8-3.

/// Limit ids (Table B8-3) of the rows here.
pub mod id {
    pub const SWR: u8 = 2;
}

/// The thresholds in force of each row; `None`: pending hardware, the row does not act.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Thresholds {
    pub swr: Option<SwrLimits>,
}

impl Thresholds {
    /// This build: every row waits for its values (Annex P).
    pub const PENDING: Thresholds = Thresholds { swr: None };
}

/// SWR row (Table A3-2; A3.4a): `REDUCE` above S1 (cap `P_swr`, held to the end of the
/// continuous transmission), `UNKEY` above S2, both only while forward power is above `P_min`;
/// 3 `UNKEY` trips within 10 s give `FAULT` `SWR_REPEATED` (P-PWR-2; HIS-11, HIS-12).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SwrLimits {
    /// S1 and S2, 1000 × SWR (the unit of `LIMIT_SWR`, Table B8-2).
    pub s1_x1000: u32,
    pub s2_x1000: u32,
    /// `P_min`, mW: SWR is evaluated only while forward power is strictly above it.
    pub p_min_mw: u32,
    /// `P_swr`, mW: the cap above S1; above `P_min` (A3.4a).
    pub p_swr_mw: u32,
}

/// The window of the repeated-trip rule: 3 SWR `UNKEY` trips within 10 s (0020 §29).
pub const SWR_REPEAT_MS: u64 = 10_000;
pub const SWR_REPEAT_COUNT: usize = 3;

/// One reading of the sensors, in engineering units (after the calibration of P-SEN-1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Sample {
    pub now_ms: u64,
    /// The PA is keyed (RF commanded).
    pub keyed: bool,
    /// Forward and reflected power, mW; `None` if not measured.
    pub fwd_mw: Option<u32>,
    pub rev_mw: Option<u32>,
}

/// What the rows ask for after a sample.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The lowest forward-power cap of the rows that `REDUCE`, mW.
    pub cap_mw: Option<u32>,
    /// `UNKEY` (or stronger) by this limit id; the first row that asks.
    pub unkey: Option<u8>,
    /// Enter the fault state with this code (A3.5 "Entry").
    pub fault: Option<u8>,
}

impl Outcome {
    fn cap(&mut self, mw: u32) {
        self.cap_mw = Some(self.cap_mw.map_or(mw, |c| c.min(mw)));
    }
    fn unkey(&mut self, id: u8) {
        self.unkey.get_or_insert(id);
    }
    fn fault(&mut self, code: u8) {
        self.fault.get_or_insert(code);
    }
}

/// The evaluator: the thresholds in force and the state of each row.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    th: Thresholds,
    /// SWR above S1 in this continuous transmission: the cap holds to its end (A3.4a).
    swr_capped: bool,
    /// Times of the latest SWR `UNKEY` trips, newest last.
    swr_trips: [Option<u64>; SWR_REPEAT_COUNT],
    /// `LIMIT_STATUS` bits 0-15: limiting now.
    limiting: u16,
    /// `LIMIT_STATUS` bits 16-31: tripped since the last TX request.
    tripped: u16,
    /// `LIMIT_INHIBIT` bits 1-15.
    inhibit: u16,
    /// Trips with action `UNKEY` or stronger (`TRIP_COUNT`), saturating.
    trips: u32,
}

impl Limits {
    pub const fn new(th: Thresholds) -> Self {
        Limits { th, swr_capped: false, swr_trips: [None; SWR_REPEAT_COUNT], limiting: 0, tripped: 0, inhibit: 0, trips: 0 }
    }

    /// New thresholds in force (a tier changed, A3.4 rule 2); the state of the rows is kept.
    pub fn set_thresholds(&mut self, th: Thresholds) {
        self.th = th;
    }

    /// The continuous transmission ended (an unkey after which the T/R path returns to receive,
    /// A3.4d): the SWR cap is released; the next transmission starts uncapped (A3.4a).
    pub fn transmission_ended(&mut self) {
        self.swr_capped = false;
        self.limiting &= !(1 << id::SWR);
    }

    /// A new TX request: `LIMIT_STATUS` bits 16 + n count from here (Table B8-2).
    pub fn new_request(&mut self) {
        self.tripped = 0;
    }

    /// `LIMIT_STATUS` (Table B8-2).
    pub fn limit_status(&self) -> u32 {
        (self.tripped as u32) << 16 | self.limiting as u32
    }

    /// `LIMIT_INHIBIT` (Table B8-2); non-zero: no key (`TX_STATE` bit 5).
    pub fn inhibit(&self) -> u32 {
        self.inhibit as u32
    }

    /// Trips with action `UNKEY` or stronger since this evaluator started (`TRIP_COUNT` adds the
    /// count kept over resets, A3.5).
    pub fn trips(&self) -> u32 {
        self.trips
    }

    /// A trip of `limit` with action `UNKEY` or stronger.
    fn trip(&mut self, limit: u8) {
        self.tripped |= 1 << limit;
        self.trips = self.trips.saturating_add(1);
    }

    /// Evaluate one sample.
    pub fn step(&mut self, s: &Sample) -> Outcome {
        let mut o = Outcome::default();
        self.swr(s, &mut o);
        o
    }

    fn swr(&mut self, s: &Sample, o: &mut Outcome) {
        let Some(l) = self.th.swr else { return };
        if self.swr_capped {
            o.cap(l.p_swr_mw);
        }
        let (Some(f), Some(r)) = (s.fwd_mw, s.rev_mw) else { return };
        // Only above P_min, strictly (Table A3-2 "above"); only while keyed (RF commanded).
        if !s.keyed || f <= l.p_min_mw {
            return;
        }
        if swr_above(f, r, l.s2_x1000) {
            o.unkey(id::SWR);
            self.trip(id::SWR);
            // 3 UNKEY trips within 10 s: FAULT SWR_REPEATED (A3.5 "Entry").
            self.swr_trips.rotate_left(1);
            self.swr_trips[SWR_REPEAT_COUNT - 1] = Some(s.now_ms);
            if self.swr_trips.iter().all(|t| t.is_some_and(|t| s.now_ms - t < SWR_REPEAT_MS)) {
                o.fault(crate::fault::code::SWR_REPEATED);
                self.swr_trips = [None; SWR_REPEAT_COUNT];
            }
        } else if swr_above(f, r, l.s1_x1000) && !self.swr_capped {
            self.swr_capped = true;
            self.limiting |= 1 << id::SWR;
            o.cap(l.p_swr_mw);
        }
    }
}

/// Whether the SWR of forward power `f` and reflected power `r` is strictly above `s_x1000` /
/// 1000: SWR = (1 + Γ) / (1 - Γ) with Γ = sqrt(r / f), so SWR > S exactly when
/// r × (S + 1)² > f × (S - 1)² (all in thousandths, no square root).
pub fn swr_above(f_mw: u32, r_mw: u32, s_x1000: u32) -> bool {
    if s_x1000 <= 1000 {
        return r_mw > 0;
    }
    if r_mw >= f_mw {
        return true; // Γ >= 1: SWR infinite
    }
    let (sp, sm) = (s_x1000 as u128 + 1000, s_x1000 as u128 - 1000);
    r_mw as u128 * sp * sp > f_mw as u128 * sm * sm
}

#[cfg(test)]
mod tests {
    use super::*;

    const SWR: SwrLimits = SwrLimits { s1_x1000: 2000, s2_x1000: 3000, p_min_mw: 1_000, p_swr_mw: 20_000 };

    fn swr_only() -> Limits {
        Limits::new(Thresholds { swr: Some(SWR) })
    }

    /// Reflected power giving exactly SWR `s` at forward power `f`: r = f × ((s-1)/(s+1))².
    fn r_at(f: u32, s_x1000: u32) -> u32 {
        let (sp, sm) = (s_x1000 as u64 + 1000, s_x1000 as u64 - 1000);
        (f as u64 * sm * sm / (sp * sp)) as u32
    }

    fn keyed(now: u64, f: u32, r: u32) -> Sample {
        Sample { now_ms: now, keyed: true, fwd_mw: Some(f), rev_mw: Some(r) }
    }

    #[test]
    fn pending_thresholds_never_act() {
        let mut l = Limits::new(Thresholds::PENDING);
        for (f, r) in [(100_000, 100_000), (50_000, 0), (1, 1)] {
            assert_eq!(l.step(&keyed(0, f, r)), Outcome::default());
        }
        assert_eq!((l.limit_status(), l.inhibit(), l.trips()), (0, 0, 0));
    }

    #[test]
    fn swr_comparison_is_strict_and_exact() {
        // SWR 2: Γ = 1/3, r = f/9.
        assert!(!swr_above(9_000, 1_000, 2000), "exactly 2 is not above 2");
        assert!(swr_above(9_000, 1_001, 2000));
        // SWR 3: Γ = 1/2, r = f/4.
        assert!(!swr_above(4_000, 1_000, 3000));
        assert!(swr_above(4_000, 1_001, 3000));
        assert!(swr_above(1_000, 1_000, 3000), "all reflected");
        assert!(!swr_above(1_000, 0, 1500), "no reflection: SWR 1");
    }

    #[test]
    fn swr_above_s1_caps_and_the_cap_holds_to_the_end_of_the_transmission() {
        let mut l = swr_only();
        let f = 50_000;
        assert_eq!(l.step(&keyed(0, f, r_at(f, 1500))), Outcome::default(), "below S1");
        let o = l.step(&keyed(1, f, r_at(f, 2500)));
        assert_eq!(o, Outcome { cap_mw: Some(20_000), ..Default::default() }, "above S1: REDUCE to P_swr");
        assert_eq!(l.limit_status(), 1 << id::SWR, "limiting, not tripped");
        // SWR falls below S1 again: the cap holds (A3.4a), also across a gap shorter than the
        // hang delay (the transmission goes on).
        assert_eq!(l.step(&keyed(2, 20_000, 0)).cap_mw, Some(20_000));
        assert_eq!(l.step(&Sample { now_ms: 3, ..Default::default() }).cap_mw, Some(20_000));
        // The continuous transmission ends: the next one starts uncapped.
        l.transmission_ended();
        assert_eq!(l.step(&keyed(4, f, 0)), Outcome::default());
        assert_eq!(l.limit_status(), 0);
        assert_eq!(l.trips(), 0, "REDUCE is no trip");
    }

    #[test]
    fn swr_is_evaluated_only_above_p_min_strictly() {
        let mut l = swr_only();
        // At P_min exactly, all reflected: not evaluated.
        assert_eq!(l.step(&keyed(0, 1_000, 1_000)), Outcome::default());
        // 1 mW above: evaluated, above S2.
        assert_eq!(l.step(&keyed(1, 1_001, 1_001)).unkey, Some(id::SWR));
        // Unkeyed: not evaluated (no RF commanded; RF while not keyed is its own row).
        let mut l = swr_only();
        assert_eq!(l.step(&Sample { now_ms: 0, keyed: false, fwd_mw: Some(50_000), rev_mw: Some(50_000) }), Outcome::default());
    }

    #[test]
    fn swr_above_s2_unkeys_and_counts_a_trip() {
        let mut l = swr_only();
        let f = 50_000;
        let o = l.step(&keyed(0, f, r_at(f, 3500)));
        assert_eq!((o.unkey, o.fault), (Some(id::SWR), None));
        assert_eq!(l.limit_status(), 1 << (16 + id::SWR), "tripped since the last request");
        assert_eq!(l.trips(), 1, "TRIP_COUNT: UNKEY or stronger");
        l.new_request();
        assert_eq!(l.limit_status(), 0, "tripped bits count from the next TX request");
        assert_eq!(l.trips(), 1, "TRIP_COUNT is not cleared by a request");
    }

    #[test]
    fn three_swr_unkey_trips_within_10_s_enter_swr_repeated() {
        let mut l = swr_only();
        let bad = |t| keyed(t, 50_000, 50_000);
        assert_eq!(l.step(&bad(0)).fault, None);
        assert_eq!(l.step(&bad(5_000)).fault, None);
        // The third 9.999 s after the first: FAULT.
        let o = l.step(&bad(9_999));
        assert_eq!((o.unkey, o.fault), (Some(id::SWR), Some(crate::fault::code::SWR_REPEATED)));
        assert_eq!(l.trips(), 3, "each UNKEY is one trip; the FAULT entry adds none");
        // Spread over more than 10 s: no FAULT.
        let mut l = swr_only();
        assert_eq!(l.step(&bad(0)).fault, None);
        assert_eq!(l.step(&bad(5_000)).fault, None);
        assert_eq!(l.step(&bad(10_000)).fault, None, "the first is 10 s old: out of the window");
        assert_eq!(l.step(&bad(14_000)).fault, Some(crate::fault::code::SWR_REPEATED), "5, 10 and 14 s");
    }
}
