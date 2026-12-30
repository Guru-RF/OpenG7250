// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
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
    pub const PA_TEMP: u8 = 3;
    pub const FWD_POWER: u8 = 4;
    pub const SUPPLY_VOLTAGE: u8 = 5;
    pub const CURRENT: u8 = 6;
    pub const SENSOR: u8 = 9;
    pub const RF_NOT_KEYED: u8 = 10;
}

/// The thresholds in force of each row; `None`: pending hardware, the row does not act.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Thresholds {
    pub swr: Option<SwrLimits>,
    pub pa_temp: Option<TempLimits>,
    pub fwd: Option<FwdLimits>,
    pub supply: Option<SupplyLimits>,
    /// Supply or PA current row (Table A3-2): `UNKEY` above this, mA (23 A [G7250-MAN]; final
    /// HIS-12); recovery at the next TX request.
    pub current_ma: Option<u32>,
    pub sensors: Option<Plausibility>,
    pub rf_not_keyed: Option<RfNotKeyed>,
    /// The PA temperature filter's time constant, ms (P-SEN-4, a board value; A3.4a, Table A3-2):
    /// the temperature row acts on the reading through a first-order low-pass with it, so a spike
    /// shorter than it does not cap (T-A3-12). `None`: no filter (P-SEN-4 pending).
    pub pa_temp_tau_ms: Option<u32>,
}

impl Thresholds {
    /// The provisional values of a measurement build (0105 point 5), each stricter than any
    /// expected final value: SWR `UNKEY` above 2.0 (S1 = S2, so no REDUCE step), evaluated at any
    /// forward power; PA temperature `UNKEY` with inhibit at 60 °C (WARN and the cap there too; no
    /// T4 step). A row still needs its sensor law (P-SEN-1): without one no sample reaches it, the
    /// limit is not available, and the power cap of the flag stays at 5 W.
    #[cfg(feature = "measurement")]
    pub const fn provisional() -> Thresholds {
        Thresholds {
            swr: Some(SwrLimits { s1_x1000: 2000, s2_x1000: 2000, p_min_mw: 0, p_swr_mw: 1 }),
            pa_temp: Some(TempLimits { t_mc: [60_000, 60_000, 60_000, i32::MAX], hyst_mc: 5_000, p_temp_mw: u32::MAX }),
            ..Thresholds::PENDING
        }
    }

    /// The provisional maximum continuous TX time of a measurement build (0105 point 5), ms.
    #[cfg(feature = "measurement")]
    pub const PROVISIONAL_MAX_TX_MS: u32 = 30_000;

    /// This build: every row waits for its values (Annex P).
    pub const PENDING: Thresholds = Thresholds { swr: None, pa_temp: None, fwd: None, supply: None, current_ma: None, sensors: None, rf_not_keyed: None, pa_temp_tau_ms: None };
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

/// PA temperature row (Table A3-2; A3.4a), on the filtered temperature (filter P-SEN-4): `WARN`
/// at T1, `REDUCE` at T2 (cap `P_temp`, lifted below T2 minus the hysteresis; it may change during
/// a transmission), `UNKEY` with inhibit at T3 (the inhibit lifts below T3 minus the hysteresis),
/// `FAULT` `PA_OVERTEMP` at T4 (its condition is gone below T4 minus the hysteresis, A3.5
/// "Clearing"). "At or above" each threshold, as A3.4a words T2. `WARN` lifts below T1 (no
/// hysteresis in today's text). All values P-PWR-2.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TempLimits {
    /// T1 to T4, m°C (the unit of `TLM_PA_TEMP` and `LIMIT_PA_TEMP`, Table B8-2).
    pub t_mc: [i32; 4],
    /// Hysteresis, m°C.
    pub hyst_mc: i32,
    /// `P_temp`, mW.
    pub p_temp_mw: u32,
}

/// What the forward-power detector delivers (HIS-11; the rows of Table A3-3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Detector {
    /// PEP and envelope samples (a carrier estimate).
    PepEnvelope,
    /// PEP, no envelope samples.
    Pep,
    /// Mean only: the PEP estimate from the digital crest factor stands in for PEP (A3.4c).
    MeanOnly,
}

/// TX mode class (`TX_MODE_CLASS`, Table B8-2): the columns of Table A3-3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModeClass {
    Ssb,
    /// CW and FM (constant envelope).
    CwFm,
    Am,
}

/// Forward-power row (Table A3-2; A3.4c; Table A3-3): the bounds of Table A3-3 on the 100 ms
/// window; over any bound `REDUCE`, the drive lowered while the window is over (A3.3, a closed
/// loop: whichever bound it is, PEP, PEP estimate, the class mean or the AM carrier); still over
/// 200 ms after `REDUCE` started `UNKEY`; recovery at the next TX request. Detector kind HIS-11;
/// `P_ssb_mean` P-PWR-2; margin P-PWR-3.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FwdLimits {
    pub detector: Detector,
    /// `P_ssb_mean`, mW: the mean of an SSB signal of 100 W PEP (starting value 25 W).
    pub p_ssb_mean_mw: u32,
    /// Margin on the PEP estimate, per mille (P-PWR-3): the estimate is held to L × (1000 +
    /// margin) / 1000.
    pub pep_margin_permille: u32,
}

/// The AM carrier bound, built in and not host-tunable (A3.4c; [G7250-MAN]).
pub const AM_CARRIER_MW: u32 = 25_000;
/// `UNKEY` if still over the bound this long after `REDUCE` started (0020 §29).
pub const FWD_REDUCE_TO_UNKEY_MS: u64 = 200;

/// The 100 ms forward-power window (A3.4c), from the coupler and the DUC samples.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct FwdWindow {
    /// Mean forward power, mW.
    pub mean_mw: u32,
    /// Measured PEP, mW, where the detector delivers it.
    pub pep_mw: Option<u32>,
    /// Carrier estimate (square of the mean envelope amplitude), mW, with envelope samples.
    pub carrier_mw: Option<u32>,
    /// Digital crest factor max(I²+Q²) / mean(I²+Q²) of the DUC samples in the window, ×1000;
    /// `None` for a TX path whose RF the firmware does not feed (it has no estimate).
    pub crest_x1000: Option<u32>,
}

impl FwdWindow {
    /// The PEP estimate (A3.4c): mean × CF; 0 with no RF in the window.
    pub fn pep_estimate_mw(&self) -> Option<u64> {
        self.crest_x1000.map(|cf| self.mean_mw as u64 * cf as u64 / 1000)
    }
}

/// The supply row's starting values (Table A3-2; Annex P's P-PWR-2 row: without P-PWR-2 the
/// "supply starting values 13.8 V ±15 %" [G7250-MAN]): the range 11.73 V to 15.87 V. The lower
/// value below which under-voltage unkeys is HIS-12's and pending: 0 here, so no under-voltage
/// UNKEY until P-PWR-2 gives it; REDUCE below the range and over-voltage UNKEY with inhibit act.
pub const SUPPLY_STARTING: SupplyLimits = SupplyLimits { low_mv: 11_730, high_mv: 15_870, unkey_mv: 0 };

/// 1 - e^(-dt/tau) in Q32 (2^32 is 1), for dt below 20 tau: e^(-a) by scaling and squaring, a
/// halved until below 2^-6, its Taylor series to the fourth power (error below 2^-35 there), then squared
/// back. Integer only (no floating-point library in the firmware); host-tested against f64.
pub fn one_minus_exp_neg_q32(dt: u64, tau: u32) -> u64 {
    // In u64 (0152 (a) cut T2: each u128 division was an inline loop of about 1450 instructions
    // on the target): a = dt / tau in Q32 with u64 for dt below 2^32 ms, u128 only past it; after
    // the halving b is below 2^26, so every product and term below fits a u64. The same integers
    // as the u128 form (host-tested against it).
    const ONE: u64 = 1 << 32;
    if tau == 0 {
        return ONE;
    }
    // a = dt / tau in Q32, below 20 here.
    let a = if dt < 1 << 32 { (dt << 32) / tau as u64 } else { (((dt as u128) << 32) / tau as u128).min(u64::MAX as u128) as u64 };
    let mut b = a;
    let mut k = 0;
    while b >= ONE >> 6 {
        b >>= 1;
        k += 1;
    }
    // e^(-b) = 1 - b + b^2/2 - b^3/6 + b^4/24, in Q32.
    let b2 = (b * b) >> 32;
    let b3 = (b2 * b) >> 32;
    let b4 = (b3 * b) >> 32;
    let mut e = ONE - b + b2 / 2 - b3 / 6 + b4 / 24;
    for _ in 0..k {
        // e <= 2^32: its square fits a u128, shifted back below 2^32.
        e = ((e as u128 * e as u128) >> 32) as u64;
    }
    ONE - e.min(ONE)
}

/// The current row's built-in limit (Table A3-2: UNKEY above 23 A [G7250-MAN]; final HIS-12).
pub const CURRENT_MAX_MA: u32 = 23_000;

/// Supply-voltage row (Table A3-2): the range (starting values 13.8 V ± 15 %, 11.73-15.87 V
/// [G7250-MAN], both edges inside); under-voltage while keyed: `REDUCE`, the drive lowered while
/// the supply is under the range (A3.3, a closed loop), below `unkey_mv` `UNKEY` with inhibit;
/// while unkeyed, below `unkey_mv` the inhibit is held as well (0091 (a)); over-voltage: `UNKEY`
/// with inhibit; `REDUCE` lifts inside the range; each inhibit lifts when
/// the supply has been inside the range for 2 s. Final values HIS-11, HIS-12.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SupplyLimits {
    /// The range, mV.
    pub low_mv: u32,
    pub high_mv: u32,
    /// The lower value below which under-voltage unkeys, mV (below `low_mv`).
    pub unkey_mv: u32,
}

/// One sensor's plausibility check, from P-SEN-2 (Table P-4; 0137): its detection time and its
/// plausible range of raw ADC words, low to high inclusive.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SensorCheck {
    pub detect_ms: u64,
    pub low: u16,
    pub high: u16,
}

/// Sensor plausibility row (Table A3-2; 0137): on raw words, per sensor P-SEN-2 lists, `FAULT`
/// `SENSOR_IMPLAUSIBLE` (class 2, A3.5) when it is
/// - missing: no word read within its detection time (a failed or absent read);
/// - out of range: a raw word below its low or above its high, at a read;
/// - stuck: the same raw word at every read for longer than its detection time, where the row
///   expects the value to change: forward and reflected power while RF is commanded, PA
///   temperature and supply voltage always, PA current never (Table A3-2, 0090 item 3).
///
/// Judged by time, not by a count of readings (protocol 3 step 5), at the first read after it.
/// A sensor P-SEN-2 does not list is not judged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Plausibility {
    /// Each sensor's check, in the order fwd, rev, PA temperature, supply voltage, PA current
    /// (0098's kinds 0, 1, 2, 3, 5 at index 0; [`Sample::raw`]'s order).
    pub sensors: [Option<SensorCheck>; 5],
    /// The shortest detection time of the sensors P-SEN-2 lists that this firmware does not read
    /// (any other kind or index, spec 282ebbfa): no word is ever read for them, so they are
    /// missing once that time has passed (Table A3-2). `None`: P-SEN-2 lists none.
    pub unread_ms: Option<u64>,
}

/// "RF while not keyed" row (Table A3-2; A3.9a item 6): forward power strictly above the threshold
/// while no RF is commanded and `t_blank` after the end of the last RF-commanded interval gives
/// `FAULT` `RF_NOT_KEYED` (class 2). "Commanded" is [`Sample::rf_commanded`]: with CW an element
/// on, its ramps included, so the check runs in every element gap; with DUC I&Q up to the last
/// non-zero sample. Threshold and `t_blank` P-SEN-3; the threshold is not above `P_rf_off`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RfNotKeyed {
    pub threshold_mw: u32,
    pub t_blank_ms: u64,
    /// The shortest CW element gap where the check runs, ms (P-SEN-3): stated, not a further
    /// condition (A3.9a item 6; spec e9cf198). It follows from `t_blank` and the sensor's read
    /// period (the shortest gap with a reading after `t_blank`), and is kept for a host to know
    /// which gaps are covered; the check never waits for it.
    pub min_gap_ms: u64,
}

/// The supply must be inside the range this long before an inhibit lifts (0020 §29; 0022 §42).
pub const SUPPLY_INHIBIT_LIFT_MS: u64 = 2_000;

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
    /// PA temperature, filtered (A3.4a; P-SEN-4), m°C.
    pub pa_temp_mc: Option<i32>,
    /// The 100 ms forward-power window, while keyed.
    pub fwd_window: Option<FwdWindow>,
    /// *L*: the forward-power limit in force for the band, PEP, mW (A3.4c "One mapping").
    pub fwd_limit_mw: u32,
    /// The TX mode class in force.
    pub class: Option<ModeClass>,
    /// Supply voltage at the power input, mV.
    pub supply_mv: Option<u32>,
    /// PA supply current (Idd), mA.
    pub current_ma: Option<u32>,
    /// RF is commanded now (for "RF while not keyed"; see [`RfNotKeyed`]).
    pub rf_commanded: bool,
    /// Record `tx` bit 4 = 1: the radio is calibrated (A1.12 item 3). With it clear, sensors are
    /// read and reported, never judged (0090 item 1), whatever ranges the build holds.
    pub tx_calibrated: bool,
    /// The raw ADC words of this reading, in the order fwd, rev, PA temperature, supply voltage,
    /// PA current; `None` without a reading (the plausibility row judges raw words, 0137).
    pub raw: Option<[u16; 5]>,
    /// The inputs that cannot be judged although a row may need them ([`missing`]): the reading
    /// failed (ADC1 failed or not ready, no reading at all: every bit). Never set for a law that
    /// is pending (not calibrated): that row's value is simply not there. A law in force gives a
    /// value for every word (PowerLaw, Linear and Table give None only for a degenerate law: c2 or
    /// N 0, a table under two points, which a set's decode refuses). A row in force with an input
    /// missing fails closed ([`Limits::step`]; gate on emu's f82g: a limit that cannot be judged
    /// never counts as passed).
    pub missing: u8,
}

/// [`Sample::missing`]'s bits, one per input.
pub mod missing {
    pub const FWD: u8 = 1 << 0;
    pub const REV: u8 = 1 << 1;
    pub const PA_TEMP: u8 = 1 << 2;
    pub const SUPPLY: u8 = 1 << 3;
    pub const CURRENT: u8 = 1 << 4;
    /// No reading at all (ADC1 failed or never ready).
    pub const ALL: u8 = FWD | REV | PA_TEMP | SUPPLY | CURRENT;
}

/// What the rows ask for after a sample. `REDUCE` comes in two kinds (A3.3): SWR and PA
/// temperature cap forward power at a fixed value ([`Outcome::cap_mw`]); forward power and
/// supply voltage lower the drive until the value is back inside the limit, a closed loop
/// ([`Outcome::lower_drive`]: while a bit is set, the caller lowers the drive a further step).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// The lowest forward-power cap of the rows that `REDUCE` with a fixed cap, mW.
    pub cap_mw: Option<u32>,
    /// Bit *n*: limit *n* is outside its limit now and asks for a lower drive (closed loop).
    pub lower_drive: u16,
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
    /// PA temperature: at or above T2 and not yet below T2 minus the hysteresis.
    temp_capped: bool,
    /// PA temperature WARN: at or above T1 and not yet below T1 minus the hysteresis (0107 point 1).
    temp_warn: bool,
    /// A first reading has been judged since this evaluator started (0107 point 2: a reset clears
    /// no inhibit; every inhibit is judged again from the first reading).
    temp_seen: bool,
    supply_seen: bool,
    /// At or above T4 and not yet below T4 minus the hysteresis (`PA_OVERTEMP` condition).
    overtemp: bool,
    /// The filtered PA temperature, µ°C, the time of its last reading and the time constant it
    /// was filtered with (P-SEN-4's filter; a new time constant starts it afresh).
    temp_filtered: Option<(i64, u64, u32)>,
    /// Forward power: when `REDUCE` started (held to the next TX request).
    fwd_reduce_at: Option<u64>,
    /// Supply: since when it has been inside the range (for the inhibit's 2 s).
    supply_inside_since: Option<u64>,
    /// Plausibility: the last reading of each sensor (fwd, rev, temperature, supply, current),
    /// and whether the fault has been entered (class 2: once, until a reset).
    sensor_seen_ms: [Option<u64>; 5],
    /// "Stuck": each sensor's last value and since when it has not changed (Table A3-2; 0090 item 3).
    sensor_same: [Option<(i64, u64)>; 5],
    /// Since when the listed sensors this firmware does not read have been judged (missing).
    unread_since: Option<u64>,
    implausible: bool,
    /// The SENSOR trip counted for the present stretch of inputs that cannot be judged.
    unjudged_tripped: bool,
    /// The end of the last RF-commanded interval (the last sample with RF commanded).
    rf_commanded_until: Option<u64>,
    rf_fault: bool,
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
        Limits { th, swr_capped: false, swr_trips: [None; SWR_REPEAT_COUNT], temp_capped: false, temp_warn: false, temp_seen: false, supply_seen: false, overtemp: false, temp_filtered: None, fwd_reduce_at: None, supply_inside_since: None, sensor_seen_ms: [None; 5], sensor_same: [None; 5], unread_since: None, implausible: false, unjudged_tripped: false, rf_commanded_until: None, rf_fault: false, limiting: 0, tripped: 0, inhibit: 0, trips: 0 }
    }

    /// New thresholds in force (a tier changed, A3.4 rule 2); the state of the rows is kept.
    pub fn set_thresholds(&mut self, th: Thresholds) {
        self.th = th;
    }

    /// The "RF while not keyed" row alone (A3.9a item 6): live as soon as the stored set holds
    /// P-SEN-1 and P-SEN-3, even with `tx` bit 4 = 0 (Table P-1's P-SEN-3 row; spec's answer to
    /// fw-m2 on protocol 3); `None` while either is missing.
    pub fn set_rf_not_keyed(&mut self, r: Option<RfNotKeyed>) {
        self.th.rf_not_keyed = r;
    }

    /// The "RF while not keyed" row in force.
    pub fn rf_not_keyed_row(&self) -> Option<RfNotKeyed> {
        self.th.rf_not_keyed
    }

    /// The forward-power row of Table A3-2 (A3.4c, Table A3-3): the detector kind of the stored
    /// set's P-SEN-1 with the build's P_ssb_mean (P-PWR-2) and margin (P-PWR-3); `None` while any
    /// of them is missing (radio calset::fwd_limits_of_set).
    pub fn set_fwd(&mut self, f: Option<FwdLimits>) {
        self.th.fwd = f;
    }

    /// Every row's thresholds in force.
    pub fn thresholds(&self) -> Thresholds {
        self.th
    }

    /// The forward-power row in force.
    pub fn fwd_row(&self) -> Option<FwdLimits> {
        self.th.fwd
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
        // Forward power: recovery at the next TX request (Table A3-2).
        self.fwd_reduce_at = None;
        self.limiting &= !(1 << id::FWD_POWER);
    }

    /// `LIMIT_STATUS` (Table B8-2).
    pub fn limit_status(&self) -> u32 {
        (self.tripped as u32) << 16 | self.limiting as u32
    }

    /// `TX_STATE` bit 1: a `WARN` is active (PA temperature at or above T1, below the cap).
    pub fn warn_active(&self) -> bool {
        self.temp_warn && !self.temp_capped
    }

    /// `TX_STATE` bit 2: a `REDUCE` is active (a fixed cap, or the drive lowered by forward power
    /// or supply voltage).
    pub fn reduce_active(&self) -> bool {
        // Forward power's REDUCE is reported from its first window over to the next request, also
        // after a window back inside has ended its run (spec 6c5f83f1).
        self.swr_capped || self.temp_capped || self.limiting & (1 << id::FWD_POWER | 1 << id::SUPPLY_VOLTAGE) != 0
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
    // Out of line (the flash budget; paired with 0152 (a) and (b1), openg7250's (a) on f3857a77).
    #[inline(never)]
    fn trip(&mut self, limit: u8) {
        self.tripped |= 1 << limit;
        self.trips = self.trips.saturating_add(1);
    }

    /// Evaluate one sample.
    pub fn step(&mut self, s: &Sample) -> Outcome {
        let mut o = Outcome::default();
        self.unjudged(s, &mut o);
        self.swr(s, &mut o);
        self.pa_temp(s, &mut o);
        self.fwd_power(s, &mut o);
        self.supply(s, &mut o);
        self.current(s, &mut o);
        self.plausibility(s, &mut o);
        self.rf_not_keyed(s, &mut o);
        o
    }

    /// Commanded RF ended at `at_ms` (an unkey, or a CW element's end), between two samples:
    /// `t_blank` counts from that moment, not from the last sample taken while RF was commanded,
    /// which can be up to one read period earlier (A3.9a item 6; T-A3-22; PLAN 23 G4).
    pub fn rf_ended(&mut self, at_ms: u64) {
        self.rf_commanded_until = Some(self.rf_commanded_until.map_or(at_ms, |t| t.max(at_ms)));
    }

    /// The rows in force that cannot be judged with `missing` ([`Sample::missing`]), as limit-id
    /// bits (bit n for limit id n): SWR on forward or reflected, the forward-power row and "RF
    /// while not keyed" on forward, the temperature, supply and current rows on their own input.
    /// Out of line (the flash budget).
    #[inline(never)]
    pub fn unjudged_rows(&self, missing: u8) -> u16 {
        let th = &self.th;
        let gone = |b: u8| missing & b != 0;
        let mut r = 0u16;
        if th.swr.is_some() && gone(missing::FWD | missing::REV) {
            r |= 1 << id::SWR;
        }
        if th.pa_temp.is_some() && gone(missing::PA_TEMP) {
            r |= 1 << id::PA_TEMP;
        }
        if th.fwd.is_some() && gone(missing::FWD) {
            r |= 1 << id::FWD_POWER;
        }
        if th.supply.is_some() && gone(missing::SUPPLY) {
            r |= 1 << id::SUPPLY_VOLTAGE;
        }
        if th.current_ma.is_some() && gone(missing::CURRENT) {
            r |= 1 << id::CURRENT;
        }
        if th.rf_not_keyed.is_some() && gone(missing::FWD) {
            r |= 1 << id::RF_NOT_KEYED;
        }
        r
    }

    /// A row in force whose input cannot be judged ([`Sample::missing`]) fails closed in this
    /// sample (gate on emu's f82g; spec T-A3-84): the key is ended (limit id SENSOR, unkey reason
    /// 4), the trip counted once a stretch with every such row tripped beside SENSOR (LIMIT_STATUS
    /// bit 16 + 9 and bit 16 + n for each row n, spec 604f2bc3; T-A3-84 (a); one trip in
    /// TRIP_COUNT for the stretch), and the key refused while it lasts (an inhibit, as A3.1a's, not
    /// latched; TX_STATE bit 5). No fault from here: a missing
    /// sensor that P-SEN-2 lists is Table A3-2's plausibility row's SENSOR_IMPLAUSIBLE (class 2,
    /// once tx bit 4 = 1, missing after its detection time), and one it does not list has no
    /// fault (T-A3-84 (e)).
    fn unjudged(&mut self, s: &Sample, o: &mut Outcome) {
        let bit = 1 << id::SENSOR;
        let rows = self.unjudged_rows(s.missing);
        if rows == 0 {
            self.inhibit &= !bit;
            self.unjudged_tripped = false;
            return;
        }
        self.inhibit |= bit;
        o.unkey(id::SENSOR);
        if !self.unjudged_tripped {
            self.unjudged_tripped = true;
            self.trip(id::SENSOR);
            self.tripped |= rows;
        }
    }

    fn rf_not_keyed(&mut self, s: &Sample, o: &mut Outcome) {
        let Some(l) = self.th.rf_not_keyed else { return };
        if s.rf_commanded {
            self.rf_commanded_until = Some(s.now_ms);
            return;
        }
        if self.rf_fault {
            return;
        }
        // One wait, t_blank from the end of each RF-commanded interval (A3.9a item 6); every
        // reading in the gap after it is checked, whatever the gap's length.
        let blanked = self.rf_commanded_until.is_some_and(|t| s.now_ms.saturating_sub(t) < l.t_blank_ms);
        if !blanked && s.fwd_mw.is_some_and(|f| f > l.threshold_mw) {
            self.rf_fault = true;
            o.unkey(id::RF_NOT_KEYED);
            o.fault(crate::fault::code::RF_NOT_KEYED);
            self.trip(id::RF_NOT_KEYED);
        }
    }

    fn plausibility(&mut self, s: &Sample, o: &mut Outcome) {
        let Some(p) = self.th.sensors else { return };
        // 0090 item 1: with tx bit 4 = 0 never judged; items 2 and 4: once it is 1, at every read,
        // armed or not, keyed or not, from the first read after start (this row runs on every
        // sample), SENSOR_IMPLAUSIBLE class 2.
        if !s.tx_calibrated {
            return;
        }
        if self.implausible {
            return;
        }
        let mut bad = false;
        for (i, c) in p.sensors.iter().enumerate() {
            let Some(c) = c else { continue };
            match s.raw.map(|r| r[i]) {
                Some(v) => {
                    self.sensor_seen_ms[i] = Some(s.now_ms);
                    bad |= v < c.low || v > c.high;
                    // Stuck: expected to change, and the same raw word at every read for longer
                    // than the detection time.
                    let expected = match i {
                        0 | 1 => s.rf_commanded,
                        2 | 3 => true,
                        _ => false,
                    };
                    if expected {
                        let since = match self.sensor_same[i] {
                            Some((last, since)) if last == v as i64 => since,
                            _ => s.now_ms,
                        };
                        self.sensor_same[i] = Some((v as i64, since));
                        bad |= s.now_ms.saturating_sub(since) > c.detect_ms;
                    } else {
                        self.sensor_same[i] = None;
                    }
                }
                None => {
                    // Missing: the reader detected failed (Sample::missing: ADC1 failed, every
                    // sensor it serves) is detection at once (spec 32b32083; A3.9a 1b; T-A3-66),
                    // so SENSOR_IMPLAUSIBLE in this sample; else no word read since the first
                    // sample (or the last word) for the detection time.
                    let since = *self.sensor_seen_ms[i].get_or_insert(s.now_ms);
                    bad |= s.missing & (1 << i) != 0 || s.now_ms.saturating_sub(since) >= c.detect_ms;
                }
            }
        }
        // The listed sensors this firmware does not read: never a word, so missing from the first
        // judged sample for their detection time (spec 282ebbfa).
        if let Some(ms) = p.unread_ms {
            let since = *self.unread_since.get_or_insert(s.now_ms);
            bad |= s.now_ms.saturating_sub(since) >= ms;
        }
        if bad {
            self.implausible = true;
            o.unkey(id::SENSOR);
            o.fault(crate::fault::code::SENSOR_IMPLAUSIBLE);
            self.trip(id::SENSOR);
        }
    }

    fn current(&mut self, s: &Sample, o: &mut Outcome) {
        let (Some(max), Some(i)) = (self.th.current_ma, s.current_ma) else { return };
        // Above, strictly; an unkey needs something keyed.
        if s.keyed && i > max {
            o.unkey(id::CURRENT);
            self.trip(id::CURRENT);
        }
    }

    fn supply(&mut self, s: &Sample, o: &mut Outcome) {
        let Some(l) = self.th.supply else { return };
        let Some(v) = s.supply_mv else { return };
        let bit = 1 << id::SUPPLY_VOLTAGE;
        let inside = (l.low_mv..=l.high_mv).contains(&v);
        // The first reading after a start (0107 point 2 as amended): above the range
        // (over-voltage) the inhibit is set, and lifts after 2 s inside counted from this reading;
        // a reset clears none by itself. Below the UNKEY value it is set too, by the 0091 (a)
        // rule below, which holds for every unkeyed reading, the first included.
        if !self.supply_seen {
            self.supply_seen = true;
            if v > l.high_mv {
                self.inhibit |= bit;
            }
        }
        if inside {
            let since = *self.supply_inside_since.get_or_insert(s.now_ms);
            if s.now_ms.saturating_sub(since) >= SUPPLY_INHIBIT_LIFT_MS {
                self.inhibit &= !bit;
            }
            self.limiting &= !bit;
            return;
        }
        self.supply_inside_since = None;
        let unkey = if v > l.high_mv {
            // Over-voltage: UNKEY with inhibit, keyed or not (the inhibit stands either way).
            true
        } else if s.keyed {
            // Under-voltage while keyed: REDUCE, the drive lowered while under (closed loop);
            // below the lower value UNKEY with inhibit.
            self.limiting |= bit;
            o.lower_drive |= bit;
            v < l.unkey_mv
        } else {
            // Under-voltage while unkeyed (0091 (a)): below the lower (UNKEY) value the inhibit is
            // held as well, so a key is not let through only to trip; between the lower value and
            // the range nothing acts until a key (the supply sags under load).
            if v < l.unkey_mv {
                self.inhibit |= bit;
            }
            false
        };
        if unkey {
            self.inhibit |= bit;
            self.limiting &= !bit;
            if s.keyed {
                o.unkey(id::SUPPLY_VOLTAGE);
                self.trip(id::SUPPLY_VOLTAGE);
            }
        }
    }

    /// Whether a TX request may key, for the forward-power row (A3.1a, A3.4c): on a radio without
    /// a PEP detector (mean only), a TX path whose RF the firmware does not feed to the DUC has no
    /// PEP estimate and MUST NOT key; the key refuses it. True while the row is pending: a release
    /// cannot key then (NOT_CALIBRATED: P-PWR-2 and P-PWR-3 are in the freeze rule), and a
    /// measurement build keys under the flag without the row as 0105 item 5 says (a limit that
    /// cannot be judged is not available; the power cap stays at 5 W, the drive cap of item 4 at
    /// most 25 at the first setting) (fw-m2's (3) on 7b9b77bd).
    pub fn may_key(&self, has_estimate: bool) -> bool {
        !matches!(self.th.fwd, Some(FwdLimits { detector: Detector::MeanOnly, .. })) || has_estimate
    }

    /// Whether the window exceeds a bound of Table A3-3 for `class` under limit `l`.
    fn fwd_over(f: &FwdLimits, w: &FwdWindow, l: u32, class: ModeClass) -> bool {
        let l = l as u64;
        match f.detector {
            Detector::PepEnvelope | Detector::Pep => {
                let pep = w.pep_mw.unwrap_or(u32::MAX) as u64;
                let am_extra = match (class, f.detector) {
                    (ModeClass::Am, Detector::PepEnvelope) => w.carrier_mw.unwrap_or(u32::MAX) > AM_CARRIER_MW,
                    (ModeClass::Am, _) => w.mean_mw > AM_CARRIER_MW,
                    _ => false,
                };
                pep > l || am_extra
            }
            Detector::MeanOnly => {
                // The PEP estimate holds for every class; the class-based mean bound only adds.
                let held = l * (1000 + f.pep_margin_permille as u64) / 1000;
                let est = w.pep_estimate_mw().unwrap_or(u64::MAX);
                let mean = w.mean_mw as u64;
                let mean_bound = match class {
                    ModeClass::Ssb => l * f.p_ssb_mean_mw as u64 / 100_000,
                    ModeClass::CwFm => l,
                    ModeClass::Am => (l / 4).min(AM_CARRIER_MW as u64),
                };
                est > held || mean > mean_bound
            }
        }
    }

    fn fwd_power(&mut self, s: &Sample, o: &mut Outcome) {
        let Some(f) = self.th.fwd else { return };
        if !s.keyed {
            return;
        }
        let Some(w) = s.fwd_window else { return };
        // Keyed with no class (the arm needs one, B10.3), or with no estimate on a mean-only
        // radio (refused at the key, may_key): neither can happen; if it does, it is an internal
        // consistency error (A3.5), not a limit trip.
        let class = match s.class {
            Some(c) if self.may_key(w.crest_x1000.is_some()) => c,
            _ => {
                o.unkey(id::FWD_POWER);
                o.fault(crate::fault::code::INTERNAL_ERROR);
                return;
            }
        };
        if !Self::fwd_over(&f, &w, s.fwd_limit_mw, class) {
            // A window back inside ends this REDUCE's run: a later excursion in the same
            // transmission is a new REDUCE with its own 200 ms before UNKEY (spec 6c5f83f1; fw-m2's
            // R1). The reported REDUCE (`limiting`, TX_STATE bit 2) holds to the next request.
            self.fwd_reduce_at = None;
            return;
        }
        // Over a bound: lower the drive while over (closed loop).
        o.lower_drive |= 1 << id::FWD_POWER;
        match self.fwd_reduce_at {
            None => {
                self.fwd_reduce_at = Some(s.now_ms);
                self.limiting |= 1 << id::FWD_POWER;
            }
            Some(t) if s.now_ms.saturating_sub(t) >= FWD_REDUCE_TO_UNKEY_MS => {
                o.unkey(id::FWD_POWER);
                self.trip(id::FWD_POWER);
            }
            Some(_) => {}
        }
    }

    /// `PA_OVERTEMP`'s condition is gone (A3.5 "Clearing"): below T4 minus the hysteresis. With
    /// the thresholds pending it is never gone: the clear is refused, the safe side.
    pub fn pa_overtemp_gone(&self) -> bool {
        self.th.pa_temp.is_some() && !self.overtemp
    }

    /// The PA temperature through P-SEN-4's first-order low-pass (time constant `tau`), m°C: at
    /// each reading y moves toward x by the exact first-order step 1 - e^(-dt/tau), dt the time
    /// since the last reading (fw-m2's F1 on 31498150: a backward-Euler step lags it). The first
    /// reading, one after a change of the time constant, and one after a gap of 20 time constants
    /// or more (where the step is 1 to within 2e-9) are taken as they are; the step runs in i128,
    /// so no reading and no gap can overflow it (F2). Kept in µ°C. Without a time constant
    /// (P-SEN-4 pending) the reading itself.
    fn filtered_temp(&mut self, x_mc: i32, now: u64) -> i32 {
        let Some(tau) = self.th.pa_temp_tau_ms else {
            self.temp_filtered = None;
            return x_mc;
        };
        let x = x_mc as i64 * 1000;
        let y = match self.temp_filtered {
            Some((y, t, was)) if was == tau && tau > 0 => {
                let dt = now.saturating_sub(t);
                if dt >= 20 * tau as u64 {
                    x
                } else {
                    let step = one_minus_exp_neg_q32(dt, tau);
                    y + (((x - y) as i128 * step as i128) >> 32) as i64
                }
            }
            _ => x,
        };
        self.temp_filtered = Some((y, now, tau));
        (y / 1000) as i32
    }

    fn pa_temp(&mut self, s: &Sample, o: &mut Outcome) {
        let Some(l) = self.th.pa_temp else { return };
        let filtered = s.pa_temp_mc.map(|t| self.filtered_temp(t, s.now_ms));
        let Some(t) = filtered else {
            // No reading this time: the caps and the inhibit stand as they are.
            if self.temp_capped {
                o.cap(l.p_temp_mw);
            }
            return;
        };
        let [t1, t2, t3, t4] = l.t_mc;
        // WARN: from T1 until below T1 - hysteresis, so that it does not flicker (0107 point 1).
        if t >= t1 {
            self.temp_warn = true;
        } else if t < t1 - l.hyst_mc {
            self.temp_warn = false;
        }
        let warn = self.temp_warn;
        // The first reading after a start: the inhibit holds while at or above T3 - hysteresis
        // (0107 point 2; a reset clears no inhibit by itself).
        if !self.temp_seen {
            self.temp_seen = true;
            if t >= t3 - l.hyst_mc {
                self.inhibit |= 1 << id::PA_TEMP;
            }
        }
        // REDUCE: from T2 until below T2 - hysteresis.
        if t >= t2 {
            self.temp_capped = true;
        } else if t < t2 - l.hyst_mc {
            self.temp_capped = false;
        }
        if warn || self.temp_capped {
            self.limiting |= 1 << id::PA_TEMP;
        } else {
            self.limiting &= !(1 << id::PA_TEMP);
        }
        if self.temp_capped {
            o.cap(l.p_temp_mw);
        }
        // UNKEY with inhibit: from T3; the inhibit until below T3 - hysteresis. The inhibit stands
        // also while unkeyed (no key while it stands); a trip is an unkey that happens.
        let mut tripped_here = false;
        if t >= t3 {
            self.inhibit |= 1 << id::PA_TEMP;
            if s.keyed {
                o.unkey(id::PA_TEMP);
                self.trip(id::PA_TEMP);
                tripped_here = true;
            }
        } else if t < t3 - l.hyst_mc {
            self.inhibit &= !(1 << id::PA_TEMP);
        }
        // FAULT PA_OVERTEMP: entered once per crossing of T4 (a FAULT is a trip, keyed or not).
        // 0107 point 4: one sample that crosses T3 and T4 together is one trip, the strongest
        // action (the FAULT); the T3 UNKEY of this same sample has counted it already.
        if t >= t4 {
            if !self.overtemp {
                self.overtemp = true;
                o.fault(crate::fault::code::PA_OVERTEMP);
                if !tripped_here {
                    self.trip(id::PA_TEMP);
                }
            }
        } else if t < t4 - l.hyst_mc {
            self.overtemp = false;
        }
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
            if self.swr_trips.iter().all(|t| t.is_some_and(|t| s.now_ms.saturating_sub(t) < SWR_REPEAT_MS)) {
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
// Out of line: two callers each held a copy (the flash budget; paired with 0152 (a) T6).
#[inline(never)]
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
    // The host tests of the radio-target M3 tests (PLAN 23), with these helpers: limits/tests/radio.rs.
    mod radio;

    const SWR: SwrLimits = SwrLimits { s1_x1000: 2000, s2_x1000: 3000, p_min_mw: 1_000, p_swr_mw: 20_000 };

    fn swr_only() -> Limits {
        Limits::new(Thresholds { swr: Some(SWR), ..Thresholds::PENDING })
    }

    /// Reflected power giving exactly SWR `s` at forward power `f`: r = f × ((s-1)/(s+1))².
    fn r_at(f: u32, s_x1000: u32) -> u32 {
        let (sp, sm) = (s_x1000 as u64 + 1000, s_x1000 as u64 - 1000);
        (f as u64 * sm * sm / (sp * sp)) as u32
    }

    fn keyed(now: u64, f: u32, r: u32) -> Sample {
        Sample { now_ms: now, keyed: true, fwd_mw: Some(f), rev_mw: Some(r), ..Default::default() }
    }

    /// Gate's C (3): each row in force reaches the fail-closed path when its own input is
    /// missing for a reason other than "not calibrated" (the reader failed): unkey (SENSOR), the
    /// trip (LIMIT_STATUS bit 16 + 9) and the inhibit, with no fault from the guard whatever tx bit
    /// 4 (T-A3-84 (e)); an input no row in force needs changes nothing; pending rows need nothing.
    #[test]
    fn every_row_in_force_fails_closed_when_its_input_cannot_be_judged() {
        let fwd = FwdLimits { detector: Detector::MeanOnly, p_ssb_mean_mw: 25_000, pep_margin_permille: 0 };
        let rnk = RfNotKeyed { threshold_mw: 500, t_blank_ms: 20, min_gap_ms: 30 };
        let temp = TempLimits { t_mc: [60_000, 70_000, 80_000, 90_000], hyst_mc: 5_000, p_temp_mw: 30_000 };
        let trip = 1u32 << (16 + id::SENSOR as u32);
        let rows: [(&str, Thresholds, u8, u8); 6] = [
            ("SWR", Thresholds { swr: Some(SWR), ..Thresholds::PENDING }, missing::FWD | missing::REV, id::SWR),
            ("forward power", Thresholds { fwd: Some(fwd), ..Thresholds::PENDING }, missing::FWD, id::FWD_POWER),
            ("PA temperature", Thresholds { pa_temp: Some(temp), ..Thresholds::PENDING }, missing::PA_TEMP, id::PA_TEMP),
            ("supply", Thresholds { supply: Some(SUPPLY_STARTING), ..Thresholds::PENDING }, missing::SUPPLY, id::SUPPLY_VOLTAGE),
            ("current", Thresholds { current_ma: Some(CURRENT_MAX_MA), ..Thresholds::PENDING }, missing::CURRENT, id::CURRENT),
            ("RF while not keyed", Thresholds { rf_not_keyed: Some(rnk), ..Thresholds::PENDING }, missing::FWD, id::RF_NOT_KEYED),
        ];
        for (name, th, needs, row) in rows {
            assert_eq!(Limits::new(th).unjudged_rows(needs), 1 << row, "{name}");
            assert_eq!(Limits::new(th).unjudged_rows(missing::ALL & !needs), 0, "{name}: other inputs");
            for bit in [missing::FWD, missing::REV, missing::PA_TEMP, missing::SUPPLY, missing::CURRENT] {
                for calibrated in [true, false] {
                    let mut l = Limits::new(th);
                    let s = Sample { now_ms: 1_000, keyed: true, rf_commanded: true, tx_calibrated: calibrated, missing: bit, ..Default::default() };
                    let o = l.step(&s);
                    if bit & needs != 0 {
                        assert_eq!(o.unkey, Some(id::SENSOR), "{name}: its input {bit:#x} missing unkeys");
                        assert_ne!(l.limit_status() & trip, 0, "{name}: the SENSOR trip");
                        assert_ne!(l.limit_status() & (1 << (16 + row as u32)), 0, "{name}: and its own row's (bit {})", 16 + row as u32);
                        assert_ne!(l.inhibit() & (1 << id::SENSOR), 0, "{name}: and refuses the next key");
                        assert_eq!(o.fault, None, "{name}: no fault from the guard (T-A3-84 (e))");
                    } else {
                        assert_eq!(o.unkey, None, "{name}: input {bit:#x} is not its own");
                        assert_eq!(l.inhibit() & (1 << id::SENSOR), 0, "{name}: no inhibit for another input");
                    }
                }
            }
        }
        let mut l = Limits::new(Thresholds::PENDING);
        let o = l.step(&Sample { now_ms: 1_000, keyed: true, tx_calibrated: true, missing: missing::ALL, ..Default::default() });
        assert_eq!((o.unkey, o.fault, l.inhibit()), (None, None, 0), "every row pending: nothing to judge");
        // Gate 594 F1, T-A3-84 (a): ADC1 failed with every row in force: SENSOR and every row,
        // bits 18, 19, 20, 21, 22, 25 and 26, one trip in TRIP_COUNT for the stretch.
        let all = Thresholds { swr: Some(SWR), fwd: Some(fwd), pa_temp: Some(temp), supply: Some(SUPPLY_STARTING), current_ma: Some(CURRENT_MAX_MA), rf_not_keyed: Some(rnk), ..Thresholds::PENDING };
        let mut l = Limits::new(all);
        let trips = l.trips();
        let o = l.step(&Sample { now_ms: 1_000, keyed: true, rf_commanded: true, missing: missing::ALL, ..Default::default() });
        assert_eq!(o.unkey, Some(id::SENSOR));
        for b in [18u32, 19, 20, 21, 22, 25, 26] {
            assert_ne!(l.limit_status() & (1 << b), 0, "LIMIT_STATUS bit {b}");
        }
        assert_eq!(l.limit_status() >> 16 & !((1 << 2) | (1 << 3) | (1 << 4) | (1 << 5) | (1 << 6) | (1 << 9) | (1 << 10)), 0, "no other trip bit");
        assert_eq!(l.trips() - trips, 1, "one trip for the stretch");
    }

    /// Gate's C (4) and T-A3-84 (e): the trip is counted once a stretch however long the inputs
    /// stay missing; the unkey and the inhibit stand at every sample; the inhibit lifts when the
    /// inputs are back, and a new stretch trips again. A failed reader none of whose sensors
    /// P-SEN-2 lists gives no fault; one P-SEN-2 lists gives the plausibility row's
    /// SENSOR_IMPLAUSIBLE in the failing sample (a reader detected failed is detection at once,
    /// spec 32b32083), tx bit 4 = 1, once; a sensor whose words merely stop, after its detection
    /// time.
    #[test]
    fn an_input_that_cannot_be_judged_trips_once_a_stretch_and_only_a_listed_sensor_faults_at_once() {
        let mut l = Limits::new(Thresholds { swr: Some(SWR), ..Thresholds::PENDING });
        let failed = |t: u64| Sample { now_ms: t, keyed: true, tx_calibrated: true, missing: missing::ALL, ..Default::default() };
        let trips = l.trips();
        for t in 0..100u64 {
            let o = l.step(&failed(1_000 + 2 * t));
            assert_eq!((o.unkey, o.fault), (Some(id::SENSOR), None), "at every sample, no fault: nothing listed");
            assert_ne!(l.inhibit() & (1 << id::SENSOR), 0);
        }
        assert_eq!(l.trips() - trips, 1, "one trip for the stretch");
        let o = l.step(&Sample { now_ms: 2_000, keyed: false, tx_calibrated: true, fwd_mw: Some(0), rev_mw: Some(0), raw: Some([0; 5]), ..Default::default() });
        assert_eq!((o.unkey, l.inhibit() & (1 << id::SENSOR)), (None, 0), "the inputs back: no unkey, the inhibit lifted");
        l.step(&failed(2_002));
        assert_eq!(l.trips() - trips, 2, "a new stretch trips again");
        // P-SEN-2 lists the forward sensor, its detection time 3000 ms (the simulated one): the
        // failed reader is detected as such, so the plausibility row faults in the failing sample
        // itself (spec 32b32083; T-A3-66, T-A3-85 (b)), not 3000 ms later.
        let listed = Plausibility { sensors: [Some(SensorCheck { detect_ms: 3_000, low: 0, high: 4095 }), None, None, None, None], unread_ms: None };
        let mut l = Limits::new(Thresholds { swr: Some(SWR), sensors: Some(listed), ..Thresholds::PENDING });
        let mut fault_at = None;
        for t in 0..40u64 {
            let o = l.step(&failed(5_000 + 2 * t));
            if o.fault.is_some() {
                assert_eq!(o.fault, Some(crate::fault::code::SENSOR_IMPLAUSIBLE));
                assert!(fault_at.is_none(), "once");
                fault_at = Some(2 * t);
            }
        }
        assert_eq!(fault_at, Some(0), "the listed sensor missing at the failed reader's detection, within one tick");
        // The same sensor whose words merely stop (no reading, the reader not marked failed):
        // missing only after its detection time.
        let mut l = Limits::new(Thresholds { sensors: Some(listed), ..Thresholds::PENDING });
        let stopped = |t: u64| Sample { now_ms: t, tx_calibrated: true, ..Default::default() };
        assert_eq!(l.step(&stopped(10_000)).fault, None);
        assert_eq!(l.step(&stopped(12_999)).fault, None, "inside the detection time");
        assert_eq!(l.step(&stopped(13_000)).fault, Some(crate::fault::code::SENSOR_IMPLAUSIBLE), "at it");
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
        // A threshold of 1.000 or below: any reflected power is above it (the safe side).
        assert!(swr_above(1_000, 1, 1000) && swr_above(1_000, 1, 0));
        assert!(!swr_above(1_000, 0, 1000));
        // No power at all (boundary mutation, m4-plan H1; never judged in use, SWR acts only
        // above P_min): at a threshold of 1.000 nothing is reflected, so not above; above it the
        // equal powers are Γ = 1, infinite, the safe side.
        assert!(!swr_above(0, 0, 1000), "S = 1.000, nothing reflected");
        assert!(swr_above(0, 0, 2000), "S > 1: r >= f counts as infinite");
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
        assert_eq!(l.step(&Sample { now_ms: 0, keyed: false, fwd_mw: Some(50_000), rev_mw: Some(50_000), ..Default::default() }), Outcome::default());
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
        // Time stepping back (a sample older than an earlier trip; T-A1-85's panic): no panic,
        // the trips count as within the window (the stricter reading).
        let mut l = swr_only();
        assert_eq!(l.step(&bad(20_000)).fault, None);
        assert_eq!(l.step(&bad(19_000)).fault, None);
        assert_eq!(l.step(&bad(18_000)).fault, Some(crate::fault::code::SWR_REPEATED), "now < then: within 10 s");
    }

    const TEMP: TempLimits = TempLimits { t_mc: [60_000, 70_000, 80_000, 90_000], hyst_mc: 5_000, p_temp_mw: 30_000 };

    fn temp(now: u64, keyed: bool, t: i32) -> Sample {
        Sample { now_ms: now, keyed, pa_temp_mc: Some(t), ..Default::default() }
    }

    fn temp_only() -> Limits {
        Limits::new(Thresholds { pa_temp: Some(TEMP), ..Thresholds::PENDING })
    }

    #[test]
    fn pa_temp_warn_at_t1_lifts_below_t1_minus_hysteresis_0107() {
        let mut l = temp_only();
        assert_eq!(l.step(&temp(0, true, 59_999)), Outcome::default());
        assert_eq!(l.limit_status(), 0);
        assert_eq!(l.step(&temp(1, true, 60_000)), Outcome::default(), "WARN: no action");
        assert_eq!(l.limit_status(), 1 << id::PA_TEMP, "limiting");
        l.step(&temp(2, true, 59_999));
        assert!(l.warn_active(), "just below T1: WARN holds (0107 point 1, no flicker)");
        l.step(&temp(3, true, 55_000));
        assert!(l.warn_active(), "at T1 - hysteresis: holds");
        l.step(&temp(4, true, 54_999));
        assert_eq!((l.limit_status(), l.warn_active()), (0, false), "below T1 - hysteresis: lifts");
    }

    #[test]
    fn pa_temp_cap_from_t2_lifts_only_below_t2_minus_hysteresis() {
        let mut l = temp_only();
        assert_eq!(l.step(&temp(0, true, 69_999)).cap_mw, None);
        assert_eq!(l.step(&temp(1, true, 70_000)).cap_mw, Some(30_000), "at T2: REDUCE");
        assert_eq!(l.step(&temp(2, true, 65_000)).cap_mw, Some(30_000), "at T2 - hysteresis: still capped");
        assert_eq!(l.step(&temp(3, true, 64_999)).cap_mw, None, "below T2 - hysteresis: lifted");
        assert_eq!(l.limit_status() & (1 << id::PA_TEMP), 1 << id::PA_TEMP, "still above T1: WARN");
        // The cap may change during a transmission: it comes back at T2 again.
        assert_eq!(l.step(&temp(4, true, 70_500)).cap_mw, Some(30_000));
        // A sample without a reading keeps the cap.
        assert_eq!(l.step(&Sample { now_ms: 5, keyed: true, ..Default::default() }).cap_mw, Some(30_000));
        assert_eq!(l.trips(), 0, "REDUCE is no trip");
    }

    #[test]
    fn pa_temp_t3_unkeys_with_an_inhibit_that_lifts_below_t3_minus_hysteresis() {
        let mut l = temp_only();
        let o = l.step(&temp(0, true, 80_000));
        assert_eq!(o.unkey, Some(id::PA_TEMP));
        assert_eq!((l.inhibit(), l.trips()), (1 << id::PA_TEMP, 1));
        assert_eq!(l.limit_status() >> 16, 1 << id::PA_TEMP, "tripped");
        // Unkeyed: the inhibit stands while not below T3 - hysteresis; no further trip.
        assert_eq!(l.step(&temp(1, false, 75_000)).unkey, None);
        assert_eq!(l.inhibit(), 1 << id::PA_TEMP, "at T3 - hysteresis: still inhibited");
        l.step(&temp(2, false, 74_999));
        assert_eq!(l.inhibit(), 0, "below T3 - hysteresis: lifted");
        assert_eq!(l.trips(), 1);
        // At T3 while unkeyed: the inhibit is set, nothing to unkey, no trip (today's text).
        let mut l = temp_only();
        assert_eq!(l.step(&temp(0, false, 85_000)).unkey, None);
        assert_eq!((l.inhibit(), l.trips()), (1 << id::PA_TEMP, 0));
    }

    #[test]
    fn pa_temp_t4_enters_pa_overtemp_once_and_its_condition_goes_below_t4_minus_hysteresis() {
        let mut l = temp_only();
        assert_eq!(l.step(&temp(0, false, 20_000)), Outcome::default());
        assert!(l.pa_overtemp_gone(), "no crossing yet: nothing to clear stands in the way");
        let o = l.step(&temp(1, true, 90_000));
        assert_eq!((o.unkey, o.fault), (Some(id::PA_TEMP), Some(crate::fault::code::PA_OVERTEMP)));
        assert_eq!(l.trips(), 1, "0107 point 4: T3 and T4 crossed in one sample are one trip");
        assert_eq!(l.limit_status() >> 16, 1 << id::PA_TEMP);
        assert!(!l.pa_overtemp_gone());
        // Held above T4: no second entry.
        assert_eq!(l.step(&temp(2, false, 95_000)).fault, None);
        l.step(&temp(3, false, 85_000));
        assert!(!l.pa_overtemp_gone(), "at T4 - hysteresis: not gone");
        l.step(&temp(4, false, 84_999));
        assert!(l.pa_overtemp_gone(), "below T4 - hysteresis: gone");
        // A new crossing is a new entry, also while unkeyed (a FAULT is a trip keyed or not).
        let o = l.step(&temp(5, false, 90_000));
        assert_eq!((o.unkey, o.fault), (None, Some(crate::fault::code::PA_OVERTEMP)));
        assert_eq!(l.trips(), 2, "a later crossing is a trip of its own");
        // Crossed one by one, keyed: the T3 UNKEY and later the T4 FAULT are two trips.
        let mut l = temp_only();
        l.step(&temp(0, true, 20_000));
        assert_eq!(l.step(&temp(1, true, 80_000)).unkey, Some(id::PA_TEMP));
        assert_eq!(l.step(&temp(2, false, 90_000)).fault, Some(crate::fault::code::PA_OVERTEMP));
        assert_eq!(l.trips(), 2);
        // Thresholds pending: never gone (the clear is refused).
        assert!(!Limits::new(Thresholds::PENDING).pa_overtemp_gone());
    }

    /// The forward-power row's lower-drive bit.
    const F: u16 = 1 << id::FWD_POWER;

    fn fwd(detector: Detector) -> Limits {
        Limits::new(Thresholds { fwd: Some(FwdLimits { detector, p_ssb_mean_mw: 25_000, pep_margin_permille: 0 }), ..Thresholds::PENDING })
    }

    fn win(now: u64, w: FwdWindow, l: u32, class: ModeClass) -> Sample {
        Sample { now_ms: now, keyed: true, fwd_window: Some(w), fwd_limit_mw: l, class: Some(class), ..Default::default() }
    }

    fn mean_cf(mean: u32, cf: u32) -> FwdWindow {
        FwdWindow { mean_mw: mean, crest_x1000: Some(cf), ..Default::default() }
    }

    #[test]
    fn fwd_pep_detector_holds_pep_to_l_and_the_am_carrier_to_25_w() {
        let mut l = fwd(Detector::Pep);
        let pep = |p, mean| FwdWindow { mean_mw: mean, pep_mw: Some(p), ..Default::default() };
        assert_eq!(l.step(&win(0, pep(100_000, 40_000), 100_000, ModeClass::Ssb)).lower_drive, 0, "PEP = L");
        assert_eq!(l.step(&win(1, pep(100_001, 40_000), 100_000, ModeClass::Ssb)).lower_drive, F, "PEP > L: REDUCE");
        // AM without envelope samples: mean <= 25 W as well.
        let mut l = fwd(Detector::Pep);
        assert_eq!(l.step(&win(0, pep(90_000, 25_000), 100_000, ModeClass::Am)).lower_drive, 0);
        assert_eq!(l.step(&win(1, pep(90_000, 25_001), 100_000, ModeClass::Am)).lower_drive, F);
        // AM with envelope samples: the carrier estimate <= 25 W instead (mean 37.5 W at 100 %).
        let mut l = fwd(Detector::PepEnvelope);
        let am = |c| FwdWindow { mean_mw: 37_500, pep_mw: Some(100_000), carrier_mw: Some(c), ..Default::default() };
        assert_eq!(l.step(&win(0, am(25_000), 100_000, ModeClass::Am)).lower_drive, 0, "25 W carrier, 100 % sine");
        assert_eq!(l.step(&win(1, am(25_001), 100_000, ModeClass::Am)).lower_drive, F);
    }

    #[test]
    fn fwd_mean_only_uses_the_pep_estimate_for_every_class_and_the_class_mean_on_top() {
        // SSB voice, 12 dB crest factor (CF 15.85), L = 100 W: held to a mean of about 6.3 W.
        let mut l = fwd(Detector::MeanOnly);
        assert_eq!(l.step(&win(0, mean_cf(6_300, 15_850), 100_000, ModeClass::Ssb)).lower_drive, 0);
        assert_eq!(l.step(&win(1, mean_cf(6_400, 15_850), 100_000, ModeClass::Ssb)).lower_drive, F, "estimate over L");
        // CW declared but SSB I&Q sent (6 dB, CF 4): held to 25 W by the estimate, not 100 W.
        let mut l = fwd(Detector::MeanOnly);
        assert_eq!(l.step(&win(0, mean_cf(25_000, 4_000), 100_000, ModeClass::CwFm)).lower_drive, 0);
        assert_eq!(l.step(&win(1, mean_cf(25_001, 4_000), 100_000, ModeClass::CwFm)).lower_drive, F);
        // SSB mean bound: L × P_ssb_mean / 100 W; with L = 10 W, 2.5 W, even with CF 1.
        let mut l = fwd(Detector::MeanOnly);
        assert_eq!(l.step(&win(0, mean_cf(2_500, 1_000), 10_000, ModeClass::Ssb)).lower_drive, 0);
        assert_eq!(l.step(&win(1, mean_cf(2_501, 1_000), 10_000, ModeClass::Ssb)).lower_drive, F);
        // AM: mean <= min(L / 4, 25 W).
        let mut l = fwd(Detector::MeanOnly);
        assert_eq!(l.step(&win(0, mean_cf(10_000, 1_000), 40_000, ModeClass::Am)).lower_drive, 0);
        assert_eq!(l.step(&win(1, mean_cf(10_001, 1_000), 40_000, ModeClass::Am)).lower_drive, F);
        // The margin (P-PWR-3) raises only the estimate's bound.
        let mut l = Limits::new(Thresholds { fwd: Some(FwdLimits { detector: Detector::MeanOnly, p_ssb_mean_mw: 25_000, pep_margin_permille: 50 }), ..Thresholds::PENDING });
        assert_eq!(l.step(&win(0, mean_cf(26_000, 4_000), 100_000, ModeClass::CwFm)).lower_drive, 0, "104 W estimate within 5 %");
        // 50 MHz until P-PWR-2: L = 0 W, any RF is over.
        let mut l = fwd(Detector::MeanOnly);
        assert_eq!(l.step(&win(0, mean_cf(1, 1_000), 0, ModeClass::CwFm)).lower_drive, F);
        assert_eq!(l.step(&win(1, mean_cf(0, 1_000), 0, ModeClass::CwFm)).lower_drive, 0, "no RF: inside, nothing more to lower");
    }

    #[test]
    fn fwd_still_over_200_ms_after_reduce_unkeys_and_the_next_request_recovers() {
        let mut l = fwd(Detector::Pep);
        let over = |t| win(t, FwdWindow { mean_mw: 50_000, pep_mw: Some(120_000), ..Default::default() }, 100_000, ModeClass::Ssb);
        let o = l.step(&over(1_000));
        assert_eq!((o.cap_mw, o.lower_drive, o.unkey), (None, F, None), "REDUCE: lower the drive, no fixed cap");
        assert_eq!(l.limit_status(), 1 << id::FWD_POWER, "limiting");
        assert_eq!(l.step(&over(1_199)).unkey, None, "199 ms: still REDUCE");
        assert_eq!(l.step(&over(1_200)).unkey, Some(id::FWD_POWER), "200 ms: UNKEY");
        assert_eq!(l.trips(), 1);
        assert_eq!(l.limit_status() >> 16, 1 << id::FWD_POWER);
        // Back inside within the 200 ms (the lowered drive did it): no further lowering, no
        // unkey; REDUCE stays reported until the next TX request.
        let mut l = fwd(Detector::Pep);
        l.step(&over(0));
        let ok = |t| win(t, FwdWindow { mean_mw: 40_000, pep_mw: Some(90_000), ..Default::default() }, 100_000, ModeClass::Ssb);
        let o = l.step(&ok(150));
        assert_eq!((o.cap_mw, o.lower_drive, o.unkey), (None, 0, None));
        assert_eq!(l.step(&ok(400)).unkey, None, "inside: never an unkey");
        assert_eq!(l.limit_status(), 1 << id::FWD_POWER, "REDUCE reported to the next request");
        l.new_request();
        assert_eq!(l.limit_status(), 0);
    }

    #[test]
    fn a_second_excursion_in_one_transmission_is_a_new_reduce_with_its_own_200_ms_r1() {
        // Spec 6c5f83f1 (fw-m2's R1): "still over" means no window back inside since that REDUCE.
        let mut l = fwd(Detector::Pep);
        let over = |t| win(t, FwdWindow { mean_mw: 50_000, pep_mw: Some(120_000), ..Default::default() }, 100_000, ModeClass::Ssb);
        let ok = |t| win(t, FwdWindow { mean_mw: 40_000, pep_mw: Some(90_000), ..Default::default() }, 100_000, ModeClass::Ssb);
        // First excursion at 1 000, back inside at 1 150: its run ends, no unkey.
        assert_eq!(l.step(&over(1_000)).lower_drive, F);
        assert_eq!(l.step(&ok(1_150)).unkey, None);
        assert!(l.reduce_active(), "the reported REDUCE holds to the next request");
        assert_eq!(l.limit_status(), 1 << id::FWD_POWER);
        // Second excursion 5 s later: a new REDUCE, not an unkey at once.
        let o = l.step(&over(6_150));
        assert_eq!((o.lower_drive, o.unkey), (F, None), "a new REDUCE");
        assert_eq!(l.step(&over(6_349)).unkey, None, "199 ms of its own");
        assert_eq!(l.step(&over(6_350)).unkey, Some(id::FWD_POWER), "200 ms after this REDUCE");
        // A window back inside, even briefly, ends the run before the bound.
        let mut l = fwd(Detector::Pep);
        l.step(&over(0));
        l.step(&ok(150));
        l.step(&over(160));
        assert_eq!(l.step(&over(359)).unkey, None, "199 ms after the new REDUCE at 160");
        assert_eq!(l.step(&over(360)).unkey, Some(id::FWD_POWER));
        assert!(l.reduce_active());
        l.new_request();
        assert!(!l.reduce_active());
    }

    #[test]
    fn fwd_a_path_without_an_estimate_is_refused_at_the_key_not_tripped() {
        // Mean only: no estimate, no key (A3.1a, A3.4c); with a PEP detector, or pending, keys.
        assert!(!fwd(Detector::MeanOnly).may_key(false));
        assert!(fwd(Detector::MeanOnly).may_key(true));
        assert!(fwd(Detector::Pep).may_key(false));
        assert!(Limits::new(Thresholds::PENDING).may_key(false));
        // Keyed anyway with no estimate, or with no class: an internal error, not a limit trip.
        let mut l = fwd(Detector::MeanOnly);
        let o = l.step(&win(0, FwdWindow { mean_mw: 1_000, crest_x1000: None, ..Default::default() }, 100_000, ModeClass::CwFm));
        assert_eq!((o.unkey, o.fault), (Some(id::FWD_POWER), Some(crate::fault::code::INTERNAL_ERROR)));
        assert_eq!((l.trips(), l.limit_status()), (0, 0), "no LIMIT_FWD_POWER trip");
        let mut l = fwd(Detector::Pep);
        let o = l.step(&Sample { now_ms: 0, keyed: true, fwd_window: Some(FwdWindow { mean_mw: 1, pep_mw: Some(1), ..Default::default() }), fwd_limit_mw: 100_000, class: None, ..Default::default() });
        assert_eq!((o.fault, l.trips()), (Some(crate::fault::code::INTERNAL_ERROR), 0), "no class declared");
        // Unkeyed: not evaluated.
        let mut l = fwd(Detector::MeanOnly);
        assert_eq!(l.step(&Sample { keyed: false, fwd_window: Some(FwdWindow::default()), ..Default::default() }), Outcome::default());
    }

    const SUPPLY: SupplyLimits = SupplyLimits { low_mv: 11_730, high_mv: 15_870, unkey_mv: 10_500 };

    fn volts(now: u64, keyed: bool, mv: u32) -> Sample {
        Sample { now_ms: now, keyed, supply_mv: Some(mv), ..Default::default() }
    }

    fn supply_only() -> Limits {
        Limits::new(Thresholds { supply: Some(SUPPLY), ..Thresholds::PENDING })
    }

    #[test]
    fn the_temperature_row_acts_on_p_sen_4s_filtered_value_so_a_spike_shorter_than_the_time_constant_does_not_cap_t_a3_12() {
        // P-SEN-4 5 s; T2 70 degC caps at P_temp. A reading every 10 ms.
        let th = |tau| Thresholds { pa_temp: Some(TempLimits { t_mc: [60_000, 70_000, 80_000, 90_000], hyst_mc: 5_000, p_temp_mw: 30_000 }), pa_temp_tau_ms: tau, ..Thresholds::PENDING };
        let at = |t: u64, mc: i32| Sample { now_ms: t, pa_temp_mc: Some(mc), ..Default::default() };
        // 25 degC steady, then a 1 s spike to 100 degC: the filter reaches about 38.6 degC, no cap.
        let mut l = Limits::new(th(Some(5_000)));
        for t in (0..10_000).step_by(10) {
            assert_eq!(l.step(&at(t, 25_000)).cap_mw, None);
        }
        for t in (10_000..11_000).step_by(10) {
            assert_eq!(l.step(&at(t, 100_000)).cap_mw, None, "a spike shorter than the time constant: {t}");
        }
        for t in (11_000..20_000).step_by(10) {
            assert_eq!(l.step(&at(t, 25_000)).cap_mw, None);
        }
        // Held at 100 degC: the filter crosses 70 degC after 5 s x ln(75 / 30), about 4.58 s.
        let mut l = Limits::new(th(Some(5_000)));
        l.step(&at(0, 25_000));
        let mut capped_at = None;
        for t in (10..10_000).step_by(10) {
            if l.step(&at(t, 100_000)).cap_mw.is_some() && capped_at.is_none() {
                capped_at = Some(t);
            }
        }
        let c = capped_at.expect("capped while held");
        assert!((4_400..=4_800).contains(&c), "capped at {c} ms");
        // Without P-SEN-4: the reading itself, so the spike caps at once.
        let mut l = Limits::new(th(None));
        l.step(&at(0, 25_000));
        assert_eq!(l.step(&at(10, 100_000)).cap_mw, Some(30_000));
    }

    /// The filter step as it was, in u128: the reference the u64 form must match exactly.
    fn one_minus_exp_neg_q32_ref(dt: u64, tau: u32) -> u64 {
        const ONE: u128 = 1 << 32;
        if tau == 0 {
            return ONE as u64;
        }
        let mut b = ((dt as u128) << 32) / tau as u128;
        let mut k = 0;
        while b >= ONE >> 6 {
            b >>= 1;
            k += 1;
        }
        let b2 = (b * b) >> 32;
        let b3 = (b2 * b) >> 32;
        let b4 = (b3 * b) >> 32;
        let mut e = ONE - b + b2 / 2 - b3 / 6 + b4 / 24;
        for _ in 0..k {
            e = (e * e) >> 32;
        }
        (ONE - e.min(ONE)) as u64
    }

    #[test]
    fn the_filter_step_in_u64_is_the_u128_one_s_0152_a_t2() {
        // Every dt below the filter's 20 tau, and its edges, over the taus a P-SEN-6 can give.
        let taus = [0u32, 1, 2, 3, 7, 10, 99, 100, 1_000, 4_999, 5_000, 10_000, 60_000, 1 << 20, u32::MAX];
        for &tau in &taus {
            let top = (20 * tau as u64).min(200_000);
            let mut dts: std::vec::Vec<u64> = (0..top.min(3_000)).collect();
            dts.extend([top.saturating_sub(1), top, 20 * tau as u64, (20 * tau as u64).saturating_sub(1), (1 << 32) - 1, 1 << 32, (1 << 32) + 1, u32::MAX as u64 * 20]);
            let mut x = 0x2545_f491_4f6c_dd1du64 ^ tau as u64;
            for _ in 0..2_000 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                dts.push(x % (20 * tau as u64 + 1));
            }
            for dt in dts {
                if dt < 20 * tau as u64 || tau == 0 {
                    assert_eq!(one_minus_exp_neg_q32(dt, tau), one_minus_exp_neg_q32_ref(dt, tau), "{dt} {tau}");
                }
            }
        }
    }

    #[test]
    fn the_filter_step_is_the_exact_first_order_one_f1() {
        // 1 - e^(-dt/tau) against f64 over the range the filter uses.
        for (dt, tau) in [(1u64, 5_000u32), (10, 5_000), (100, 5_000), (1_000, 5_000), (5_000, 5_000), (37_000, 5_000), (99_999, 5_000), (1, 1), (19, 1), (100, 100)] {
            let got = one_minus_exp_neg_q32(dt, tau) as f64 / 4_294_967_296.0;
            let want = 1.0 - (-(dt as f64) / tau as f64).exp();
            assert!((got - want).abs() < 1e-7, "{dt} {tau}: {got} {want}");
        }
        assert_eq!(one_minus_exp_neg_q32(0, 5_000), 0);
        // Held at a step from 25 to 100 degC, read every 100 ms, the filter after 5 s is the exact
        // first-order value (63.2 % of the step), not backward Euler's lag.
        let th = Thresholds { pa_temp: Some(TempLimits { t_mc: [200_000, 210_000, 220_000, 230_000], hyst_mc: 5_000, p_temp_mw: 30_000 }), pa_temp_tau_ms: Some(5_000), ..Thresholds::PENDING };
        let mut l = Limits::new(th);
        l.step(&Sample { now_ms: 0, pa_temp_mc: Some(25_000), ..Default::default() });
        let mut y = 0;
        for t in (100..=5_000).step_by(100) {
            y = l.filtered_temp(100_000, t);
        }
        let exact = 25_000.0 + 75_000.0 * (1.0 - (-1.0f64).exp());
        assert!((y as f64 - exact).abs() < 2.0, "{y} {exact}");
    }

    #[test]
    fn a_gap_of_hours_with_extreme_readings_neither_overflows_nor_wraps_f2_and_a_new_time_constant_starts_afresh_n1() {
        let th = |tau| Thresholds { pa_temp: Some(TempLimits { t_mc: [60_000, 70_000, 80_000, 90_000], hyst_mc: 5_000, p_temp_mw: 30_000 }), pa_temp_tau_ms: tau, ..Thresholds::PENDING };
        let mut l = Limits::new(th(Some(5_000)));
        for (x, other) in [(i32::MAX, i32::MIN), (i32::MIN, i32::MAX)] {
            l.filtered_temp(other, 0);
            // Four hours later: 20 time constants and more, the reading itself.
            assert_eq!(l.filtered_temp(x, 4 * 3_600_000), x);
            // A step just under 20 time constants from the other extreme: in i128, near x.
            l.filtered_temp(other, 5 * 3_600_000);
            let y = l.filtered_temp(x, 5 * 3_600_000 + 99_999);
            assert!((y as i64 - x as i64).abs() < 1_000, "{y} {x}");
        }
        // N1: a time constant set, cleared, set again: the filter starts afresh.
        let mut l = Limits::new(th(Some(5_000)));
        l.filtered_temp(25_000, 0);
        l.set_thresholds(th(None));
        assert_eq!(l.filtered_temp(100_000, 10), 100_000, "no filter");
        l.set_thresholds(th(Some(5_000)));
        assert_eq!(l.filtered_temp(30_000, 20), 30_000, "afresh, not from the stale 25 degC");
        // A different time constant starts afresh too.
        l.set_thresholds(th(Some(1_000)));
        assert_eq!(l.filtered_temp(50_000, 30), 50_000);
    }

    #[test]
    fn the_starting_values_reduce_under_11_73_v_unkey_over_15_87_v_and_never_unkey_under_voltage_until_his_12() {
        // Table A3-2 and Annex P (no P-PWR-2): 13.8 V ±15 %; the lower UNKEY value pending.
        let mut l = Limits::new(Thresholds { supply: Some(SUPPLY_STARTING), current_ma: Some(CURRENT_MAX_MA), ..Thresholds::PENDING });
        let s = |t, keyed, mv| Sample { now_ms: t, keyed, supply_mv: Some(mv), ..Default::default() };
        assert_eq!(l.step(&s(0, false, 13_800)), Outcome::default());
        // Under the range while keyed: REDUCE (the drive lowered), never an UNKEY, even far below.
        for mv in [11_729, 9_000, 1] {
            let o = l.step(&s(10, true, mv));
            assert_eq!((o.lower_drive, o.unkey), (1 << id::SUPPLY_VOLTAGE, None), "{mv} mV");
        }
        // Under the range while unkeyed: no inhibit (no lower value to hold it at).
        l.step(&s(20, false, 9_000));
        assert_eq!(l.inhibit(), 0);
        // Over the range: UNKEY with inhibit; lifts 2 s inside.
        let o = l.step(&s(30, true, 15_871));
        assert_eq!(o.unkey, Some(id::SUPPLY_VOLTAGE));
        assert_ne!(l.inhibit(), 0);
        l.step(&s(40, false, 13_800));
        l.step(&s(40 + SUPPLY_INHIBIT_LIFT_MS, false, 13_800));
        assert_eq!(l.inhibit(), 0);
        // The edges are inside.
        for mv in [11_730, 15_870] {
            assert_eq!(l.step(&s(5_000, true, mv)).lower_drive, 0, "{mv} mV inside");
        }
        // The current row: UNKEY above 23 A, keyed.
        let c = |t, i| Sample { now_ms: t, keyed: true, current_ma: Some(i), ..Default::default() };
        assert_eq!(l.step(&c(6_000, 23_000)).unkey, None);
        assert_eq!(l.step(&c(6_010, 23_001)).unkey, Some(id::CURRENT));
    }

    #[test]
    fn supply_range_edges_are_inside() {
        let mut l = supply_only();
        for v in [11_730, 13_800, 15_870] {
            assert_eq!(l.step(&volts(0, true, v)), Outcome::default(), "{v} mV");
        }
        assert_eq!((l.limit_status(), l.inhibit()), (0, 0));
        // The first reading after a start at the range's upper edge is inside: no inhibit;
        // 1 mV above it is over-voltage (0107 point 2; boundary mutation, m4-plan H1).
        for (v, inhibit) in [(15_870, 0), (15_871, 1 << id::SUPPLY_VOLTAGE)] {
            let mut l = supply_only();
            l.step(&volts(0, false, v));
            assert_eq!(l.inhibit(), inhibit, "first reading {v} mV");
        }
    }

    #[test]
    fn under_voltage_while_keyed_reduces_and_below_the_lower_value_unkeys_with_inhibit() {
        let mut l = supply_only();
        let o = l.step(&volts(0, true, 11_729));
        assert_eq!((o.cap_mw, o.lower_drive, o.unkey), (None, 1 << id::SUPPLY_VOLTAGE, None), "REDUCE: lower the drive, no fixed cap");
        assert_eq!(l.limit_status(), 1 << id::SUPPLY_VOLTAGE);
        assert_eq!(l.step(&volts(1, true, 11_600)).lower_drive, 1 << id::SUPPLY_VOLTAGE, "still under: lower further");
        assert_eq!(l.step(&volts(1, true, 12_000)).lower_drive, 0, "REDUCE lifts inside the range");
        assert_eq!(l.limit_status(), 0);
        let o = l.step(&volts(2, true, 10_499));
        assert_eq!(o.unkey, Some(id::SUPPLY_VOLTAGE));
        assert_eq!((l.inhibit(), l.trips()), (1 << id::SUPPLY_VOLTAGE, 1));
        assert_eq!(l.step(&volts(3, true, 10_500)).unkey, None, "at the lower value: REDUCE only");
    }

    #[test]
    fn under_voltage_while_unkeyed_holds_the_inhibit_below_the_lower_value_0091() {
        // 0091 (a): below the UNKEY value while unkeyed, the inhibit holds (no trip, nothing to
        // unkey); between it and the range nothing acts until a key.
        let mut l = supply_only();
        assert_eq!(l.step(&volts(0, false, 10_499)), Outcome::default());
        assert_eq!((l.limit_status(), l.inhibit(), l.trips()), (0, 1 << id::SUPPLY_VOLTAGE, 0));
        // It lifts after 2 s inside the range, as every supply inhibit.
        l.step(&volts(100, false, 13_800));
        l.step(&volts(2_099, false, 13_800));
        assert_eq!(l.inhibit(), 1 << id::SUPPLY_VOLTAGE);
        l.step(&volts(2_100, false, 13_800));
        assert_eq!(l.inhibit(), 0);
        // At the lower value itself while unkeyed: not below it, so no inhibit (boundary
        // mutation, m4-plan H1); also as a first reading.
        let mut l = supply_only();
        l.step(&volts(0, false, 13_800));
        assert_eq!(l.step(&volts(1, false, 10_500)), Outcome::default());
        assert_eq!(l.inhibit(), 0, "10 500 mV unkeyed, not the first reading");
        let mut l = supply_only();
        l.step(&volts(0, false, 10_500));
        assert_eq!(l.inhibit(), 0, "10 500 mV unkeyed, the first reading");
        // Between the lower value and the range while unkeyed: nothing.
        let mut l = supply_only();
        assert_eq!(l.step(&volts(0, false, 11_000)), Outcome::default());
        assert_eq!((l.limit_status(), l.inhibit()), (0, 0));
        // With 0107 point 2 as amended: a first reading after a start below the UNKEY value sets
        // the inhibit too; one between it and the range does not (above).
        let mut l = supply_only();
        l.step(&volts(0, false, 10_000));
        assert_eq!((l.inhibit(), l.trips()), (1 << id::SUPPLY_VOLTAGE, 0));
    }

    #[test]
    fn inhibits_are_judged_again_from_the_first_reading_after_a_start_0107() {
        // 0107 point 2: a reset clears no inhibit by itself. A new evaluator (a start) at a
        // temperature at or above T3 - hysteresis holds the inhibit from its first reading.
        let mut l = temp_only();
        l.step(&temp(0, false, 75_000));
        assert_eq!(l.inhibit(), 1 << id::PA_TEMP, "at T3 - hysteresis at start: inhibited");
        let mut l = temp_only();
        l.step(&temp(0, false, 74_999));
        assert_eq!(l.inhibit(), 0, "below it: not");
        // The supply above the range at start (over-voltage): inhibited, lifting 2 s inside from
        // then on; no trip, nothing unkeyed.
        let mut l = supply_only();
        assert_eq!(l.step(&volts(0, false, 16_000)).unkey, None);
        assert_eq!((l.inhibit(), l.trips()), (1 << id::SUPPLY_VOLTAGE, 0));
        l.step(&volts(10, false, 13_800));
        l.step(&volts(2_009, false, 13_800));
        assert_eq!(l.inhibit(), 1 << id::SUPPLY_VOLTAGE);
        l.step(&volts(2_010, false, 13_800));
        assert_eq!(l.inhibit(), 0);
        // Below the range but above the UNKEY value at start (11.0 V): no inhibit (point 2 as
        // amended; with 0091 (a) only below the UNKEY value, tested in the 0091 test).
        let mut l = supply_only();
        l.step(&volts(0, false, 11_000));
        assert_eq!(l.inhibit(), 0);
        // Inside the range at start: no inhibit at all.
        let mut l = supply_only();
        l.step(&volts(0, false, 13_800));
        assert_eq!(l.inhibit(), 0);
    }

    #[test]
    fn a_threshold_crossed_while_unkeyed_that_sets_an_inhibit_is_no_trip_0107() {
        // 0107 point 3: UNKEY counts only when it ends a transmission; T3 or an over-voltage
        // while unkeyed shows only in LIMIT_INHIBIT; a FAULT counts keyed or not.
        let mut l = Limits::new(Thresholds { pa_temp: Some(TEMP), supply: Some(SUPPLY), ..Thresholds::PENDING });
        l.step(&Sample { now_ms: 0, pa_temp_mc: Some(20_000), supply_mv: Some(13_800), ..Default::default() });
        l.step(&Sample { now_ms: 1, pa_temp_mc: Some(82_000), supply_mv: Some(16_000), ..Default::default() });
        assert_eq!((l.trips(), l.limit_status() >> 16), (0, 0));
        assert_eq!(l.inhibit(), 1 << id::PA_TEMP | 1 << id::SUPPLY_VOLTAGE);
        l.step(&Sample { now_ms: 2, pa_temp_mc: Some(91_000), supply_mv: Some(16_000), ..Default::default() });
        assert_eq!(l.trips(), 1, "T4 while unkeyed: a FAULT, one trip");
    }

    #[test]
    fn over_voltage_unkeys_with_inhibit_also_unkeyed_and_the_inhibit_lifts_after_2_s_inside() {
        let mut l = supply_only();
        let o = l.step(&volts(0, true, 15_871));
        assert_eq!(o.unkey, Some(id::SUPPLY_VOLTAGE));
        assert_eq!((l.inhibit(), l.trips()), (1 << id::SUPPLY_VOLTAGE, 1));
        // Inside again: the inhibit stands for 2 s, restarted by any sample outside.
        l.step(&volts(100, false, 13_800));
        l.step(&volts(2_099, false, 13_800));
        assert_eq!(l.inhibit(), 1 << id::SUPPLY_VOLTAGE, "1.999 s inside");
        l.step(&volts(2_100, false, 16_000));
        assert_eq!(l.trips(), 1, "over-voltage while unkeyed: inhibit, no trip");
        l.step(&volts(2_200, false, 13_800));
        l.step(&volts(4_199, false, 13_800));
        assert_eq!(l.inhibit(), 1 << id::SUPPLY_VOLTAGE, "the outside sample restarted the 2 s");
        l.step(&volts(4_200, false, 13_800));
        assert_eq!(l.inhibit(), 0, "2 s inside: lifted");
        // Over-voltage while unkeyed sets the inhibit (no key while it stands).
        let mut l = supply_only();
        assert_eq!(l.step(&volts(0, false, 16_000)).unkey, None);
        assert_eq!((l.inhibit(), l.trips()), (1 << id::SUPPLY_VOLTAGE, 0));
    }

    #[test]
    fn current_above_the_limit_unkeys_strictly() {
        let mut l = Limits::new(Thresholds { current_ma: Some(23_000), ..Thresholds::PENDING });
        let amps = |keyed, ma| Sample { keyed, current_ma: Some(ma), ..Default::default() };
        assert_eq!(l.step(&amps(true, 23_000)), Outcome::default(), "at the limit");
        assert_eq!(l.step(&amps(true, 23_001)).unkey, Some(id::CURRENT));
        assert_eq!((l.trips(), l.limit_status() >> 16, l.inhibit()), (1, 1 << id::CURRENT, 0), "no inhibit: next request");
        assert_eq!(l.step(&amps(false, 30_000)), Outcome::default(), "unkeyed: nothing to unkey");
        assert_eq!(l.trips(), 1);
    }

    /// PA temperature and supply judged (raw words 100 to 4000, 50 ms), the others not listed.
    const C: SensorCheck = SensorCheck { detect_ms: 50, low: 100, high: 4_000 };
    const PLAUSIBLE: Plausibility = Plausibility { sensors: [None, None, Some(C), Some(C), None], unread_ms: None };

    fn sensors_only() -> Limits {
        Limits::new(Thresholds { sensors: Some(PLAUSIBLE), ..Thresholds::PENDING })
    }

    /// A reading of raw words fwd, rev, temperature, supply, current.
    fn raw(t: u64, w: [u16; 5]) -> Sample {
        Sample { now_ms: t, raw: Some(w), tx_calibrated: true, ..Default::default() }
    }

    #[test]
    fn sensors_are_never_judged_with_tx_bit_4_clear_and_judged_unarmed_once_set_0090() {
        // 0090: item 1, with tx bit 4 = 0 read and reported, never judged, even with the
        // ranges in the build; items 2 and 4, once it is 1, out of range or missing at every read,
        // unkeyed too, from the first read: SENSOR_IMPLAUSIBLE.
        let bad = |t, cal| Sample { tx_calibrated: cal, ..raw(t, [0, 0, 4_095, 1, 0]) };
        let mut l = sensors_only();
        for t in 0..1_000 {
            assert_eq!(l.step(&bad(t, false)), Outcome::default(), "tx bit 4 = 0: never judged");
        }
        assert_eq!(l.step(&Sample { now_ms: 2_000, tx_calibrated: false, ..Default::default() }).fault, None, "missing, not judged either");
        let mut l = sensors_only();
        let o = l.step(&bad(0, true));
        assert_eq!((o.fault, o.unkey), (Some(crate::fault::code::SENSOR_IMPLAUSIBLE), Some(id::SENSOR)), "the first read, unkeyed");
    }

    #[test]
    fn stuck_is_the_same_raw_word_longer_than_the_detection_time_only_where_change_is_expected_0137() {
        // Table A3-2 "Sensor plausibility" (0137, 0090 item 3): forward and reflected power while
        // RF is commanded, PA temperature and supply always; PA current never.
        let all = Plausibility { sensors: [Some(SensorCheck { detect_ms: 30, ..C }), Some(SensorCheck { detect_ms: 30, ..C }), Some(SensorCheck { detect_ms: 1_000, ..C }), Some(SensorCheck { detect_ms: 1_000, ..C }), Some(SensorCheck { detect_ms: 30, ..C })], unread_ms: None };
        let base = |t: u64, rf, f: u16, temp: u16, v: u16| Sample { rf_commanded: rf, ..raw(t, [f, 500, temp, v, 500]) };
        let row = || Limits::new(Thresholds { sensors: Some(all), ..Thresholds::PENDING });
        let vary = |t: u64| 1_000 + (t % 7) as u16;
        // Forward power at one word while not commanded: no stuck (no change expected); reflected
        // and current at one word too: never stuck unless expected.
        let mut l = row();
        for t in 0..200 {
            assert_eq!(l.step(&base(t, false, 600, vary(t), vary(t + 3))).fault, None, "{t}");
        }
        // While commanded, the same forward word (reflected varying, so only forward can be stuck):
        // stuck once longer than 30 ms (at 31, not 30). fw-m2's S1 on 6072c7f3.
        let cmd = |t: u64, f: u16, r: u16| Sample { rf_commanded: true, ..raw(t, [f, r, vary(t), vary(t + 3), 500]) };
        let mut l = row();
        for t in 0..=30 {
            assert_eq!(l.step(&cmd(t, 600, vary(t + 1))).fault, None, "{t}");
        }
        assert_eq!(l.step(&cmd(31, 600, vary(32))).fault, Some(crate::fault::code::SENSOR_IMPLAUSIBLE), "fwd stuck longer than 30 ms while RF commanded");
        // The mirror: reflected stuck, forward varying.
        let mut l = row();
        for t in 0..=30 {
            assert_eq!(l.step(&cmd(t, vary(t + 1), 600)).fault, None, "{t}");
        }
        assert_eq!(l.step(&cmd(31, vary(32), 600)).fault, Some(crate::fault::code::SENSOR_IMPLAUSIBLE), "rev stuck longer than 30 ms while RF commanded");
        // A changing forward word while commanded: not stuck.
        let mut l = row();
        for t in 0..200 {
            assert_eq!(l.step(&Sample { rf_commanded: true, ..raw(t, [vary(t), vary(t + 1), vary(t), vary(t + 3), 500]) }).fault, None, "{t}");
        }
        // The supply at one word longer than its detection time (1 s): stuck, keyed or not.
        let mut l = row();
        for t in 0..=1_000 {
            assert_eq!(l.step(&base(t, false, 600, vary(t), 2_000)).fault, None, "{t}");
        }
        assert_eq!(l.step(&base(1_001, false, 600, vary(1_001), 2_000)).fault, Some(crate::fault::code::SENSOR_IMPLAUSIBLE));
    }

    #[test]
    fn a_raw_word_outside_low_to_high_is_out_of_range_and_enters_sensor_implausible_once_0137() {
        let mut l = sensors_only();
        let ok = |t: u64| raw(t, [0, 0, 1_000 + t as u16, 2_000 + t as u16, 0]);
        assert_eq!(l.step(&ok(0)), Outcome::default());
        // The edges are plausible.
        assert_eq!(l.step(&raw(1, [0, 0, 100, 4_000, 0])), Outcome::default());
        let o = l.step(&raw(2, [0, 0, 1_000, 4_001, 0]));
        assert_eq!((o.unkey, o.fault), (Some(id::SENSOR), Some(crate::fault::code::SENSOR_IMPLAUSIBLE)));
        assert_eq!((l.trips(), l.limit_status() >> 16), (1, 1 << id::SENSOR), "a FAULT is a trip, keyed or not");
        // Class 2: entered once, until a reset.
        assert_eq!(l.step(&raw(3, [0, 0, 99, 0, 0])), Outcome::default());
        assert_eq!(l.trips(), 1);
        // Below low: out of range too.
        let mut l = sensors_only();
        assert_eq!(l.step(&raw(0, [0, 0, 99, 2_000, 0])).fault, Some(crate::fault::code::SENSOR_IMPLAUSIBLE));
    }

    #[test]
    fn no_word_within_the_detection_time_is_missing_and_an_unlisted_sensor_is_not_judged_0137() {
        let mut l = sensors_only();
        l.step(&raw(0, [0, 0, 1_000, 2_000, 0]));
        let none = |t| Sample { now_ms: t, tx_calibrated: true, ..Default::default() };
        assert_eq!(l.step(&none(49)).fault, None, "49 ms without a word");
        assert_eq!(l.step(&none(50)).fault, Some(crate::fault::code::SENSOR_IMPLAUSIBLE), "50 ms: missing");
        // Forward, reflected and current are not listed: any word, never judged.
        let mut l = sensors_only();
        for t in 0..1_000 {
            assert_eq!(l.step(&raw(t, [u16::MAX, 0, 1_000 + (t % 3) as u16, 2_000 + (t % 5) as u16, u16::MAX])), Outcome::default(), "{t}");
        }
        // fw-m2's U1: unlisted with RF commanded too, forward and reflected at one word for 1 s:
        // not judged stuck.
        let mut l = sensors_only();
        for t in 0..1_000 {
            let s = Sample { rf_commanded: true, ..raw(t, [600, 600, 1_000 + (t % 3) as u16, 2_000 + (t % 5) as u16, 600]) };
            assert_eq!(l.step(&s), Outcome::default(), "{t}");
        }
    }

    #[test]
    fn each_sensor_is_missing_after_its_own_detection_time_m1() {
        // fw-m2's M1 on 6072c7f3: forward 30 ms, PA temperature 1 000 ms; one reading, then none.
        let own = |fwd: bool| Plausibility { sensors: [fwd.then_some(SensorCheck { detect_ms: 30, ..C }), None, Some(SensorCheck { detect_ms: 1_000, ..C }), None, None], unread_ms: None };
        let none = |t| Sample { now_ms: t, tx_calibrated: true, ..Default::default() };
        let mut l = Limits::new(Thresholds { sensors: Some(own(true)), ..Thresholds::PENDING });
        l.step(&raw(0, [600, 0, 1_000, 0, 0]));
        assert_eq!(l.step(&none(29)).fault, None, "forward: 29 ms");
        assert_eq!(l.step(&none(30)).fault, Some(crate::fault::code::SENSOR_IMPLAUSIBLE), "forward missing at its 30 ms");
        // With forward unlisted, the temperature's own 1 000 ms.
        let mut l = Limits::new(Thresholds { sensors: Some(own(false)), ..Thresholds::PENDING });
        l.step(&raw(0, [600, 0, 1_000, 0, 0]));
        assert_eq!(l.step(&none(999)).fault, None, "temperature: 999 ms");
        assert_eq!(l.step(&none(1_000)).fault, Some(crate::fault::code::SENSOR_IMPLAUSIBLE), "temperature missing at its 1 000 ms");
    }

    #[test]
    fn rf_while_not_keyed_starts_t_blank_after_each_element_and_the_shortest_gap_is_only_stated_p_sen_3() {
        // A3.9a item 6 (spec e9cf198): one wait, t_blank from the end of each element; P-SEN-3's
        // shortest CW gap is stated, not a further condition, so it neither delays the check nor
        // excludes a gap.
        let th = Thresholds { rf_not_keyed: Some(RfNotKeyed { threshold_mw: 100, t_blank_ms: 5, min_gap_ms: 20 }), ..Thresholds::PENDING };
        let mut l = Limits::new(th);
        l.step(&Sample { now_ms: 0, rf_commanded: true, keyed: true, fwd_mw: Some(5_000), ..Default::default() });
        let off = |t| Sample { now_ms: t, keyed: true, fwd_mw: Some(200), ..Default::default() };
        assert_eq!(l.step(&off(4)).fault, None, "inside t_blank");
        assert_eq!(l.step(&off(5)).fault, Some(crate::fault::code::RF_NOT_KEYED), "at t_blank, before the stated 20 ms");
    }

    #[test]
    fn rf_while_not_keyed_strictly_above_the_threshold_after_t_blank_enters_rf_not_keyed() {
        let th = Thresholds { rf_not_keyed: Some(RfNotKeyed { threshold_mw: 100, t_blank_ms: 20, min_gap_ms: 0 }), ..Thresholds::PENDING };
        let rf = |t, cmd, f| Sample { now_ms: t, keyed: true, rf_commanded: cmd, fwd_mw: Some(f), tx_calibrated: true, ..Default::default() };
        let mut l = Limits::new(th);
        // Never commanded, at the threshold: no fault; 1 mW above: fault.
        assert_eq!(l.step(&rf(0, false, 100)), Outcome::default());
        let o = l.step(&rf(1, false, 101));
        assert_eq!(o.fault, Some(crate::fault::code::RF_NOT_KEYED));
        assert_eq!(l.trips(), 1, "a FAULT is a trip");
        assert_eq!(l.step(&rf(2, false, 5_000)).fault, None, "class 2: once until a reset");
        // A CW element ends at 1000 ms: RF decaying within t_blank is no fault; after it, it is,
        // also while the PA stays keyed in the gap (the hang delay).
        let mut l = Limits::new(th);
        assert_eq!(l.step(&rf(1_000, true, 50_000)), Outcome::default(), "commanded: not judged");
        assert_eq!(l.step(&rf(1_019, false, 5_000)), Outcome::default(), "19 ms after: blanked");
        assert_eq!(l.step(&rf(1_020, false, 101)).fault, Some(crate::fault::code::RF_NOT_KEYED), "t_blank over");
        // Unkeyed too (no RF commanded at all).
        let mut l = Limits::new(th);
        assert_eq!(l.step(&Sample { keyed: false, fwd_mw: Some(200), tx_calibrated: true, ..Default::default() }).fault, Some(crate::fault::code::RF_NOT_KEYED));
    }

    /// Every field of a sample at a value that would trip each row with test thresholds.
    fn hostile(now: u64) -> Sample {
        Sample {
            now_ms: now,
            keyed: true,
            fwd_mw: Some(500_000),
            rev_mw: Some(500_000),
            pa_temp_mc: Some(200_000),
            fwd_window: Some(FwdWindow { mean_mw: 500_000, pep_mw: Some(500_000), carrier_mw: Some(500_000), crest_x1000: None }),
            fwd_limit_mw: 0,
            class: None,
            supply_mv: Some(30_000),
            current_ma: Some(100_000),
            rf_commanded: false,
            tx_calibrated: true,
            raw: Some([u16::MAX; 5]),
            // Every input judged (the fail-closed path is its own test).
            missing: 0,
        }
    }

    #[test]
    fn with_every_threshold_pending_no_row_ever_acts() {
        let mut l = Limits::new(Thresholds::PENDING);
        for t in 0..1_000 {
            assert_eq!(l.step(&hostile(t)), Outcome::default());
            assert_eq!(l.step(&Sample { now_ms: t, ..Default::default() }), Outcome::default());
        }
        l.transmission_ended();
        l.new_request();
        assert_eq!((l.limit_status(), l.inhibit(), l.trips()), (0, 0, 0));
        assert!(!l.pa_overtemp_gone(), "and PA_OVERTEMP is never cleared on a guess");
    }

    #[test]
    fn the_lowest_cap_of_the_reducing_rows_wins_and_the_status_bits_add_up() {
        let th = Thresholds { swr: Some(SWR), pa_temp: Some(TEMP), supply: Some(SUPPLY), ..Thresholds::PENDING };
        let mut l = Limits::new(th);
        // SWR between S1 and S2 (cap 20 W), temperature at T2 (cap 30 W), under-voltage while
        // keyed (lower the drive): the cap is 20 W, and the drive is lowered too.
        let s = Sample { now_ms: 0, keyed: true, fwd_mw: Some(50_000), rev_mw: Some(r_at(50_000, 2500)), pa_temp_mc: Some(70_000), supply_mv: Some(11_000), ..Default::default() };
        let o = l.step(&s);
        assert_eq!((o.cap_mw, o.lower_drive, o.unkey, o.fault), (Some(20_000), 1 << id::SUPPLY_VOLTAGE, None, None));
        assert_eq!(l.limit_status(), 1 << id::SWR | 1 << id::PA_TEMP | 1 << id::SUPPLY_VOLTAGE);
        // Then T3 and S2 together: the first row's id is reported, both are trips.
        let o = l.step(&Sample { now_ms: 1, rev_mw: Some(50_000), pa_temp_mc: Some(80_000), ..s });
        assert_eq!(o.unkey, Some(id::SWR));
        assert_eq!(l.trips(), 2);
        assert_eq!(l.limit_status() >> 16, 1 << id::SWR | 1 << id::PA_TEMP);
        // The supply's first reading was under the range but above the UNKEY value: no inhibit at
        // start (0107 point 2 as amended).
        assert_eq!(l.inhibit(), 1 << id::PA_TEMP);
    }

    #[test]
    fn tx_state_bits_warn_and_reduce() {
        let mut l = temp_only();
        l.step(&temp(0, true, 60_000));
        assert!(l.warn_active() && !l.reduce_active(), "T1: WARN");
        l.step(&temp(1, true, 70_000));
        assert!(!l.warn_active() && l.reduce_active(), "T2: REDUCE, not WARN");
        let l = Limits::new(Thresholds::PENDING);
        assert!(!l.warn_active() && !l.reduce_active());
    }

    #[test]
    fn t3_unkeyed_inhibits_without_a_trip_t4_unkeyed_is_one_trip_one_keyed_sample_over_both_is_one_trip_and_11_v_at_start_inhibits_nothing_t_a3_68() {
        // T-A3-68 in its title's order (Table A3-2; 0107), on the evaluator the key path feeds
        // (LIMIT_INHIBIT and TRIP_COUNT are its inhibit() and trips(), Table B8-2), with
        // simulated P-PWR-2 values (T1-T4 60, 70, 80, 90 °C; supply 11.73-15.87 V, UNKEY 10.5 V).
        assert_eq!(id::PA_TEMP, 3, "LIMIT_INHIBIT bit 3 is the PA temperature row");
        // T3 crossed while unkeyed: LIMIT_INHIBIT bit 3, TRIP_COUNT unchanged.
        let mut l = temp_only();
        l.step(&temp(0, false, 20_000));
        assert_eq!(l.step(&temp(1, false, 80_000)).unkey, None);
        assert_eq!((l.inhibit(), l.trips(), l.limit_status() >> 16), (1 << 3, 0, 0), "T3 unkeyed: inhibit only");
        // T4 while unkeyed: TRIP_COUNT + 1 (a FAULT counts keyed or not).
        let o = l.step(&temp(2, false, 90_000));
        assert_eq!((o.fault, l.trips()), (Some(crate::fault::code::PA_OVERTEMP), 1), "T4 unkeyed: one trip");
        // One sample from below T3 to at or above T4 while keyed: TRIP_COUNT + 1, the tripped
        // bit set once.
        let mut l = temp_only();
        l.step(&temp(0, true, 20_000));
        let o = l.step(&temp(1, true, 90_000));
        assert_eq!((o.unkey, o.fault), (Some(id::PA_TEMP), Some(crate::fault::code::PA_OVERTEMP)));
        assert_eq!((l.trips(), l.limit_status() >> 16), (1, 1 << id::PA_TEMP), "keyed over T3 and T4 in one sample: one trip, one tripped bit");
        // The trip unkeyed: the key path's next samples are unkeyed (on_sample sets `keyed` from
        // its source). Held above T4 there: no second trip.
        l.step(&temp(2, false, 95_000));
        assert_eq!((l.trips(), l.limit_status() >> 16), (1, 1 << id::PA_TEMP), "held above T4: no second trip");
        // A start at 11.0 V supply (under the range, above the lower UNKEY value): no inhibit.
        let mut l = supply_only();
        assert_eq!(l.step(&volts(0, false, 11_000)), Outcome::default());
        assert_eq!((l.inhibit(), l.trips()), (0, 0), "11.0 V at start: no inhibit");
    }
}

/// Survivors of the mutation sweep on a7fec969 (fw-m3, 12 Dec; .work/reports/sweep-a7fec969.txt).
#[cfg(test)]
mod sweep_a7fec969 {
    use super::*;

    #[test]
    fn an_over_voltage_unkey_clears_only_the_supply_bit_of_limit_status() {
        // limits.rs:599 (`limiting &= !bit`): the over-voltage UNKEY drops the supply's REDUCE bit
        // and leaves every other row's: here the temperature's WARN.
        let temp = TempLimits { t_mc: [60_000, 70_000, 80_000, 90_000], hyst_mc: 5_000, p_temp_mw: 30_000 };
        let mut l = Limits::new(Thresholds { supply: Some(SUPPLY_STARTING), pa_temp: Some(temp), ..Thresholds::PENDING });
        let both = 1 << id::PA_TEMP | 1 << id::SUPPLY_VOLTAGE;
        l.step(&Sample { now_ms: 0, keyed: true, pa_temp_mc: Some(65_000), supply_mv: Some(11_000), ..Default::default() });
        assert_eq!(l.limit_status() & both, both, "WARN and the supply's REDUCE");
        let o = l.step(&Sample { now_ms: 10, keyed: true, pa_temp_mc: Some(65_000), supply_mv: Some(16_000), ..Default::default() });
        assert_eq!(o.unkey, Some(id::SUPPLY_VOLTAGE));
        assert_eq!(l.limit_status() & 0xFFFF, 1 << id::PA_TEMP, "the temperature's bit kept, the supply's cleared");
    }
}
