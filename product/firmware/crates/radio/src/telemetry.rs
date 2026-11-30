// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! Sensor values (PLAN 22, M2): the ADC1 metering inputs of [HIS] HIS 85 as raw words, their
//! place in the High Priority status packet (Table B9-1; B9.3) and the engineering-unit
//! telemetry registers of Table B8-2 (`TLM_*`, `SENSOR_VALID`).
//!
//! The raw words are always filled (B9.3; record `cal_info`). An engineering-unit value needs
//! its calibration, which is pending hardware (Annex P: P-SEN-1, P-SEN-2, P-SEN-4; HIS-11):
//! until the calibration set holds it, the register reads 0 and its `SENSOR_VALID` bit is clear
//! (record `telemetry`, `cal_info`; 0039). Every value that waits for a radio measurement is a
//! named constant in [`pending`], to be filled in when it is measured.

/// Values that wait for radio measurements (Annex P). Each one is the safe placeholder of its
/// row in Table P-1.
pub mod pending {
    /// Record field `coupler` (P-SEN-1; B4.9; B9.3): 0, not reported.
    pub const COUPLER: u32 = 0;
    /// Sensor read period, ms (P-SEN-2). A placeholder: the fast-register rate of B9.4 (10 ms
    /// while transmitting); the sensors are read, but not used for limits while TX is disabled.
    pub const SENSOR_READ_MS: u64 = 10;
    /// Detection time of a missing, stuck or out-of-range sensor, ms (P-SEN-2): not set, so no
    /// sensor is judged (`SENSOR_IMPLAUSIBLE` is not raised from these inputs while TX is
    /// disabled).
    pub const SENSOR_PLAUSIBLE_MS: Option<u64> = None;
    /// Time constant of the PA temperature filter, ms (P-SEN-4): not applicable while TX is
    /// disabled.
    pub const PA_TEMP_TAU_MS: Option<u32> = None;
    /// Resolution and hysteresis of each telemetry register in record `tlm_desc`, milli-units
    /// (P-SEN-1, P-SEN-2; B4.8): 0, not reported (B4.10 rule 2).
    pub const TLM_RESOLUTION: u16 = 0;
    pub const TLM_HYSTERESIS: u16 = 0;
}

/// ADC full-scale divisor *N* of record `cal_info` [31:16] (B9.3): 12-bit words, as [P2]
/// Appendix A.
pub const ADC_FULL_SCALE: u16 = 4095;

/// Bits of `SENSOR_VALID`, as record `telemetry` bit *n* (Table B8-2; B4.9).
pub mod valid {
    pub const FWD_POWER: u32 = 1 << 0;
    pub const REV_POWER: u32 = 1 << 1;
    pub const PA_TEMP: u32 = 1 << 2;
    pub const SUPPLY_V: u32 = 1 << 3;
    pub const SUPPLY_CURRENT: u32 = 1 << 4;
    pub const PA_CURRENT: u32 = 1 << 5;
    pub const ADC_OVERLOAD: u32 = 1 << 6;
    /// PA temperature sensors 1-3 (none on the G7250: one NTC input, [HIS] HIS 85).
    pub const PA_TEMP_1_3: u32 = 1 << 7;
}

/// One reading of the ADC1 metering inputs ([HIS] HIS 85), raw 12-bit words.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Raw {
    /// PF11, forward-power detector.
    pub fwd: u16,
    /// PA6, reflected-power detector.
    pub rev: u16,
    /// PC4, PA supply current (Idd).
    pub pa_current: u16,
    /// PB1, PA temperature (NTC).
    pub pa_temp: u16,
    /// PA1_C, supply voltage (Vext).
    pub supply: u16,
}

impl Raw {
    /// Each word cut to the ADC's full scale, so that a status field never carries more than
    /// *N* (B9.3).
    pub fn clamped(self) -> Self {
        let c = |w: u16| w.min(ADC_FULL_SCALE);
        Raw { fwd: c(self.fwd), rev: c(self.rev), pa_current: c(self.pa_current), pa_temp: c(self.pa_temp), supply: c(self.supply) }
    }
}

/// Put the raw words into a High Priority status packet (Table B9-1), big-endian as [P2]:
/// bytes 14-15 PA forward power, 22-23 PA reverse power, 49-50 supply voltage. Bytes 6-7
/// (exciter forward power) stay 0: no separate exciter detector is among the inputs of [HIS]
/// HIS 85. With no reading yet the fields stay as they are (0).
pub fn fill_status(raw: Option<&Raw>, b: &mut [u8; 60]) {
    let Some(r) = raw.map(|r| r.clamped()) else { return };
    b[14..16].copy_from_slice(&r.fwd.to_be_bytes());
    b[22..24].copy_from_slice(&r.rev.to_be_bytes());
    b[49..51].copy_from_slice(&r.supply.to_be_bytes());
}

/// What the High Priority status packet carries besides its constants (Table B9-1).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatusInputs {
    /// Bytes 0-3, the packet's sequence number (B2.7).
    pub seq: u32,
    /// Byte 30 bit [0]: DDC0 data lost since the last status packet (B11.7).
    pub ddc_lost: bool,
    /// Byte 30 bit [2]: the DUC FIFO has had no samples while keyed (B10.7).
    pub duc_underflow: bool,
    /// Bytes 31-32: DDC samples waiting in the firmware's own buffer.
    pub ddc_samples: u32,
    /// Bytes 35-36: DUC samples waiting in the firmware's own buffer.
    pub duc_samples: u32,
    /// Bytes 14-15, 22-23, 49-50: the ADC1 reading, if there is one.
    pub raw: Option<Raw>,
}

/// The High Priority status packet (Table B9-1). Every byte not set here is 0, which is what
/// Table B9-1 gives for this unit and version:
/// - byte 4: PTT, dot and dash are 0 in v1.0 (0030); bit [4] needs a reference PLL that is
///   known and locked, none is (HIS-05; record `clock_ref` 0);
/// - byte 5 (ADC0 overload) and bytes 39-40 (ADC0 peak) come from the FPGA bus, closed in this
///   build (HIS 80);
/// - bytes 6-7: no separate exciter detector (HIS 85); 33-34, 37-38: no microphone, no speaker
///   (0031, 0017); 8-13, 16-21, 24-29, 41-48, 51-59: reserved, no second ADC, no general
///   purpose inputs.
pub fn status_packet(i: &StatusInputs) -> [u8; 60] {
    let mut b = [0u8; 60];
    b[0..4].copy_from_slice(&i.seq.to_be_bytes());
    fill_status(i.raw.as_ref(), &mut b);
    if i.ddc_lost {
        b[30] |= 0x01;
    }
    if i.duc_underflow {
        b[30] |= 0x04;
    }
    let depth = |n: u32| (n.min(u16::MAX as u32) as u16).to_be_bytes();
    b[31..33].copy_from_slice(&depth(i.ddc_samples));
    b[35..37].copy_from_slice(&depth(i.duc_samples));
    b
}

/// High Priority status period while not transmitting, ms (B9.4; record `status_rates`
/// [31:16]).
pub const STATUS_PERIOD_MS: u64 = 50;
/// High Priority status period while transmitting, and the least spacing of the immediate
/// sends on an input change, ms (B9.4; record `status_rates` [15:0]).
pub const STATUS_FAST_MS: u64 = 1;

/// When the High Priority status packet goes (B9.4): every [`STATUS_PERIOD_MS`], every
/// [`STATUS_FAST_MS`] while transmitting, and at once when an input bit (bytes 4, 5) changes,
/// with immediate sends at most one per [`STATUS_FAST_MS`]. No two packets ever go in the same
/// millisecond.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatusClock {
    next_ms: u64,
    last_ms: Option<u64>,
    inputs: [u8; 2],
}

impl StatusClock {
    /// A session starts: the first packet goes at once.
    pub fn start(&mut self, now: u64) {
        self.next_ms = now;
    }

    /// Whether a packet goes at `now`, given whether the radio is transmitting and bytes 4 and 5
    /// of the packet that would go. Call often; when it answers `true` the packet must be sent.
    pub fn due(&mut self, now: u64, transmitting: bool, inputs: [u8; 2]) -> bool {
        let period = if transmitting { STATUS_FAST_MS } else { STATUS_PERIOD_MS };
        let spaced = self.last_ms.is_none_or(|l| now >= l + STATUS_FAST_MS);
        // The period in force counts from the last packet, so the start of a transmission
        // shortens it at once.
        let periodic = now >= self.next_ms || self.last_ms.is_some_and(|l| now >= l + period);
        let changed = self.last_ms.is_some() && inputs != self.inputs;
        if spaced && (periodic || changed) {
            self.last_ms = Some(now);
            self.next_ms = now + period;
            self.inputs = inputs;
            true
        } else {
            false
        }
    }
}

/// Record field `status_fill` (B4.9, offset 0xB9): the fields [`status_packet`] fills. Bit 5
/// bytes 14-15, bit 6 bytes 22-23, bit 10 bytes 49-50 (the raw ADC1 words, B9.3); bit 7 byte 30;
/// bit 8 bytes 31-36 (buffer depths; 33-34 is the microphone depth, 0 with no microphone).
pub const STATUS_FILL: u32 = 1 << 5 | 1 << 6 | 1 << 7 | 1 << 8 | 1 << 10;

/// A detector law of B9.3: W = (x / N × c1)² / c2, with *c1*, *c2* in units of 10⁻⁶ (the form
/// of record `cal_power`; P-SEN-1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PowerLaw {
    pub c1_micro: u32,
    pub c2_micro: u32,
    /// *N*, the ADC full-scale divisor (`cal_info` [31:16]; 4095 for 12-bit words).
    pub n: u16,
}

impl PowerLaw {
    /// Power in mW for raw word `x`: x² c1² / (N² × 1000 × c2), with c in 10⁻⁶.
    pub fn mw(&self, x: u16) -> Option<u32> {
        if self.c2_micro == 0 || self.n == 0 {
            return None;
        }
        let n = self.n as u128;
        let v = (x as u128 * x as u128 * self.c1_micro as u128 * self.c1_micro as u128) / (n * n * 1000 * self.c2_micro as u128);
        Some(v.min(u32::MAX as u128) as u32)
    }
}

/// A linear law: value = x × `num` / `den` + `offset`, in the register's unit (mV, mA).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Linear {
    pub num: i32,
    pub den: i32,
    pub offset: i32,
}

impl Linear {
    pub fn eval(&self, x: u16) -> Option<i32> {
        (self.den != 0).then(|| (x as i64 * self.num as i64 / self.den as i64 + self.offset as i64).clamp(i32::MIN as i64, i32::MAX as i64) as i32)
    }
}

/// A piecewise-linear law through up to 8 points (raw word, value), raw rising: the NTC of the
/// PA temperature (no logarithm on the target). Outside the points the end segments go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Table {
    pub points: [(u16, i32); 8],
    pub n: usize,
}

impl Table {
    pub fn eval(&self, x: u16) -> Option<i32> {
        if self.n < 2 {
            return None;
        }
        let p = &self.points[..self.n];
        let i = p.windows(2).position(|w| x <= w[1].0).unwrap_or(self.n - 2);
        let ((x0, y0), (x1, y1)) = (p[i], p[i + 1]);
        if x1 == x0 {
            return Some(y0);
        }
        Some((y0 as i64 + (x as i64 - x0 as i64) * (y1 as i64 - y0 as i64) / (x1 as i64 - x0 as i64)) as i32)
    }
}

/// Calibration of the engineering-unit values (P-SEN-1; HIS-11), from the calibration set
/// (A1.12) once its encoding is fixed in Table P-1 (proposed 0095, not built against). Until then
/// [`SensorCal::PENDING`] has no law: every value is invalid, every register 0 and `SENSOR_VALID`
/// clear. A law per sensor; `p_min_mw` is the `P_min` of the SWR row (P-PWR-2), below which the
/// safety core does not evaluate SWR, so `TLM_SWR` is not valid there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SensorCal {
    pub fwd: Option<PowerLaw>,
    pub rev: Option<PowerLaw>,
    pub pa_temp: Option<Table>,
    pub supply_mv: Option<Linear>,
    pub pa_current_ma: Option<Linear>,
    pub p_min_mw: Option<u32>,
}

/// One reading in engineering units; `None` where the law is pending.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Values {
    pub fwd_mw: Option<u32>,
    pub rev_mw: Option<u32>,
    pub pa_temp_mc: Option<i32>,
    pub supply_mv: Option<u32>,
    pub pa_current_ma: Option<u32>,
}

impl SensorCal {
    /// This build: no law (P-SEN-1 pending).
    pub const PENDING: SensorCal = SensorCal { fwd: None, rev: None, pa_temp: None, supply_mv: None, pa_current_ma: None, p_min_mw: None };

    /// The sensor calibration in a set's entries (Table M-5): `None` in this build (P-SEN-1
    /// has no encoding in Table P-1 yet), whatever the set holds.
    pub fn from_entries(_entries: &[u8]) -> Option<Self> {
        None
    }

    /// The engineering values of one reading.
    pub fn values(&self, r: &Raw) -> Values {
        let r = r.clamped();
        let nonneg = |v: Option<i32>| v.map(|v| v.max(0) as u32);
        Values {
            fwd_mw: self.fwd.and_then(|l| l.mw(r.fwd)),
            rev_mw: self.rev.and_then(|l| l.mw(r.rev)),
            pa_temp_mc: self.pa_temp.and_then(|t| t.eval(r.pa_temp)),
            supply_mv: nonneg(self.supply_mv.and_then(|l| l.eval(r.supply))),
            pa_current_ma: nonneg(self.pa_current_ma.and_then(|l| l.eval(r.pa_current))),
        }
    }
}

/// Integer square root (floor).
fn isqrt(v: u128) -> u128 {
    if v < 2 {
        return v;
    }
    let mut x = v;
    let mut y = (x + 1) / 2;
    while y < x {
        x = y;
        y = (x + v / x) / 2;
    }
    x
}

/// 1000 × SWR of forward power `f` and reflected power `r` (B9.5): SWR = (1 + Γ) / (1 - Γ), Γ =
/// sqrt(r / f); `u32::MAX` when all is reflected (Γ >= 1).
pub fn swr_x1000(f_mw: u32, r_mw: u32) -> u32 {
    if f_mw == 0 || r_mw >= f_mw {
        return u32::MAX;
    }
    const ONE: u128 = 1_000_000_000; // Γ in 10⁻⁹, the result rounded to the nearest thousandth
    let g = isqrt(r_mw as u128 * ONE * ONE / f_mw as u128);
    let (num, den) = (1000 * (ONE + g), ONE - g);
    ((num + den / 2) / den).min(u32::MAX as u128) as u32
}

/// The telemetry registers this unit has (Table B8-2): one per sensor that [HIS] HIS 85
/// confirms. `TLM_PA_TEMP` 0 (the one NTC on PB1), `TLM_PA_CURRENT` (Idd on PC4) and `TLM_SWR`
/// (computed from the forward and reflected detectors, B9.5). Absent: `TLM_PA_TEMP` 1-3 (no
/// further temperature sensor) and `TLM_SUPPLY_CURRENT` (record `telemetry` bit 4 = 0). An absent
/// sensor has no register: no descriptor in `tlm_desc`, never pushed, `UNKNOWN_ADDRESS` on a
/// read or write (B8, B9.5; 0006; T-B9-06).
pub const PRESENT: [u16; 3] = [crate::regmap::addr::TLM_PA_TEMP0, crate::regmap::addr::TLM_PA_CURRENT, crate::regmap::addr::TLM_SWR];

/// Whether `a` is a telemetry register of [`PRESENT`].
pub fn present(a: u16) -> bool {
    PRESENT.contains(&a)
}

/// Record fields `tlm_count` and `tlm_desc[0..7]` (B4.8 offsets 0xBE-0xCE): one descriptor per
/// register of [`PRESENT`], two record words each: [31:16] address, [15:0] sensor update period
/// in ms; [31:16] resolution, [15:0] hysteresis, in the register's milli-units. The period is
/// the read period of [`pending::SENSOR_READ_MS`]; resolution and hysteresis are not reported
/// (0) until P-SEN-1 and P-SEN-2 are measured. Unused entries 0.
pub fn tlm_desc() -> (u32, [u32; 16]) {
    let mut d = [0u32; 16];
    for (i, a) in PRESENT.iter().enumerate() {
        d[2 * i] = (*a as u32) << 16 | pending::SENSOR_READ_MS as u32;
        d[2 * i + 1] = (pending::TLM_RESOLUTION as u32) << 16 | pending::TLM_HYSTERESIS as u32;
    }
    (PRESENT.len() as u32, d)
}

/// The telemetry registers of Table B8-2 that this unit has ([`PRESENT`]), and `SENSOR_VALID`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Registers {
    /// `TLM_PA_TEMP` 0, m°C.
    pub pa_temp: i32,
    /// `TLM_PA_CURRENT`, mA.
    pub pa_current: u32,
    /// `TLM_SWR`, 1000 × SWR; 0 = not valid.
    pub swr: u32,
    /// `SENSOR_VALID`.
    pub sensor_valid: u32,
}

impl Registers {
    /// The registers for one reading. A value is valid only where its law is set; an invalid
    /// one reads 0 with its `SENSOR_VALID` bit clear (P-SEN-1; record `telemetry`, `cal_info`).
    /// `TLM_SWR` needs both powers and forward power above `P_min`, as the safety core uses it.
    pub fn from_reading(raw: Option<&Raw>, cal: Option<&SensorCal>) -> Self {
        let (Some(raw), Some(cal)) = (raw, cal) else { return Registers::default() };
        let v = cal.values(raw);
        let mut r = Registers::default();
        if let Some(t) = v.pa_temp_mc {
            r.pa_temp = t;
            r.sensor_valid |= valid::PA_TEMP;
        }
        if let Some(i) = v.pa_current_ma {
            r.pa_current = i;
            r.sensor_valid |= valid::PA_CURRENT;
        }
        if v.supply_mv.is_some() {
            r.sensor_valid |= valid::SUPPLY_V;
        }
        if v.fwd_mw.is_some() {
            r.sensor_valid |= valid::FWD_POWER;
        }
        if v.rev_mw.is_some() {
            r.sensor_valid |= valid::REV_POWER;
        }
        if let (Some(f), Some(rv), Some(p_min)) = (v.fwd_mw, v.rev_mw, cal.p_min_mw) {
            if f > p_min {
                r.swr = swr_x1000(f, rv);
            }
        }
        r
    }

    /// Register pairs in Table B8-2 order, for a push or a snapshot: the present registers and
    /// `SENSOR_VALID`, never an absent one.
    pub fn pairs(&self) -> [(u16, u32); 4] {
        use crate::regmap::addr::*;
        [(TLM_PA_TEMP0, self.pa_temp as u32), (TLM_PA_CURRENT, self.pa_current), (TLM_SWR, self.swr), (SENSOR_VALID, self.sensor_valid)]
    }

    /// `SENSOR_VALID` is an event register (Table B8-2): pushed when it changes.
    pub fn valid_changed(&self, before: &Registers) -> bool {
        self.sensor_valid != before.sensor_valid
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const R: Raw = Raw { fwd: 0x0123, rev: 0x0456, pa_current: 0x0789, pa_temp: 0x0abc, supply: 0x0def };

    #[test]
    fn raw_words_go_to_their_status_bytes() {
        let mut b = [0u8; 60];
        fill_status(Some(&R), &mut b);
        assert_eq!(&b[14..16], &[0x01, 0x23], "PA forward power, bytes 14-15");
        assert_eq!(&b[22..24], &[0x04, 0x56], "PA reverse power, bytes 22-23");
        assert_eq!(&b[49..51], &[0x0d, 0xef], "supply voltage, bytes 49-50");
        let mut rest = b;
        for i in [14, 15, 22, 23, 49, 50] {
            rest[i] = 0;
        }
        assert_eq!(rest, [0u8; 60], "no other byte, exciter power 6-7 included, is touched");
    }

    #[test]
    fn no_reading_leaves_the_packet_as_it_is() {
        let mut b = [0u8; 60];
        b[30] = 0x05;
        fill_status(None, &mut b);
        let mut want = [0u8; 60];
        want[30] = 0x05;
        assert_eq!(b, want);
    }

    #[test]
    fn a_word_beyond_full_scale_is_cut_to_n() {
        let mut b = [0u8; 60];
        fill_status(Some(&Raw { fwd: 0xffff, rev: 4096, supply: 4095, ..Raw::default() }), &mut b);
        for i in [14, 22, 49] {
            assert_eq!(u16::from_be_bytes([b[i], b[i + 1]]), ADC_FULL_SCALE, "byte {i}");
        }
    }

    /// Bytes of Table B9-1 each [`StatusInputs`] field may touch.
    fn touched(i: &StatusInputs) -> std::vec::Vec<usize> {
        let base = status_packet(&StatusInputs::default());
        let b = status_packet(i);
        (0..60).filter(|&n| b[n] != base[n]).collect()
    }

    #[test]
    fn status_packet_with_nothing_to_report_is_all_zero_t_b9_02() {
        assert_eq!(status_packet(&StatusInputs::default()), [0u8; 60]);
    }

    #[test]
    fn status_bytes_0_to_3_are_the_sequence_number() {
        let b = status_packet(&StatusInputs { seq: 0x0102_0304, ..Default::default() });
        assert_eq!(&b[0..4], &[1, 2, 3, 4]);
        assert_eq!(touched(&StatusInputs { seq: u32::MAX, ..Default::default() }), [0, 1, 2, 3]);
    }

    #[test]
    fn status_byte_30_bits_0_and_2_only() {
        let b = status_packet(&StatusInputs { ddc_lost: true, ..Default::default() });
        assert_eq!(b[30], 0x01, "bit [0] DDC FIFO overflow");
        let b = status_packet(&StatusInputs { duc_underflow: true, ..Default::default() });
        assert_eq!(b[30], 0x04, "bit [2] DUC FIFO underflow");
        let b = status_packet(&StatusInputs { ddc_lost: true, duc_underflow: true, ..Default::default() });
        assert_eq!(b[30], 0x05, "bits [1] (microphone) and [3] (speaker) stay 0");
        assert_eq!(touched(&StatusInputs { ddc_lost: true, duc_underflow: true, ..Default::default() }), [30]);
    }

    #[test]
    fn status_bytes_31_32_and_35_36_are_the_buffer_depths() {
        let i = StatusInputs { ddc_samples: 0x0123, duc_samples: 0x0456, ..Default::default() };
        let b = status_packet(&i);
        assert_eq!(&b[31..33], &[0x01, 0x23], "DDC depth");
        assert_eq!(&b[35..37], &[0x04, 0x56], "DUC depth");
        assert_eq!(&b[33..35], &[0, 0], "microphone depth: no microphone data (0031)");
        assert_eq!(touched(&i), [31, 32, 35, 36]);
        // A depth that does not fit 16 bits reads 65535, never a wrapped value.
        let b = status_packet(&StatusInputs { ddc_samples: 70_000, duc_samples: u32::MAX, ..Default::default() });
        assert_eq!((&b[31..33], &b[35..37]), (&[0xff, 0xff][..], &[0xff, 0xff][..]));
    }

    #[test]
    fn status_power_and_supply_bytes_come_from_the_reading() {
        let i = StatusInputs { raw: Some(R), ..Default::default() };
        assert_eq!(touched(&i), [14, 15, 22, 23, 49, 50]);
    }

    #[test]
    fn every_byte_table_b9_1_gives_as_0_stays_0_t_b9_02() {
        let i = StatusInputs { seq: u32::MAX, ddc_lost: true, duc_underflow: true, ddc_samples: u32::MAX, duc_samples: u32::MAX, raw: Some(Raw { fwd: 4095, rev: 4095, pa_current: 4095, pa_temp: 4095, supply: 4095 }) };
        let b = status_packet(&i);
        let filled = [0, 1, 2, 3, 14, 15, 22, 23, 30, 31, 32, 35, 36, 49, 50];
        for n in 0..60 {
            if !filled.contains(&n) {
                assert_eq!(b[n], 0, "byte {n}");
            }
        }
        assert_eq!(b[30] & !0x05, 0, "byte 30 bits [1], [3]-[7]");
        // Bytes 39-40 never exceed 32767 (T-B9-02): 0 here, no ADC0 peak without the bus.
        assert_eq!(u16::from_be_bytes([b[39], b[40]]), 0);
    }

    #[test]
    fn status_fill_names_exactly_the_filled_fields() {
        // Record status_fill bit -> the bytes of Table B9-1 it stands for.
        let groups: [(u32, &[usize]); 11] = [
            (0, &[]), // byte 4 [0]
            (1, &[]), // byte 4 [1]-[2]
            (2, &[]), // byte 4 [4]
            (3, &[5]),
            (4, &[6, 7]),
            (5, &[14, 15]),
            (6, &[22, 23]),
            (7, &[30]),
            (8, &[31, 32, 33, 34, 35, 36]),
            (9, &[39, 40]),
            (10, &[49, 50]),
        ];
        let i = StatusInputs { seq: 0, ddc_lost: true, duc_underflow: true, ddc_samples: 1, duc_samples: 1, raw: Some(Raw { fwd: 1, rev: 1, pa_current: 1, pa_temp: 1, supply: 1 }) };
        let t = touched(&i);
        for (bit, bytes) in groups {
            let set = STATUS_FILL & (1 << bit) != 0;
            let any = bytes.iter().any(|n| t.contains(n));
            assert_eq!(set, any, "status_fill bit {bit}");
        }
        assert_eq!(STATUS_FILL >> 11, 0);
        // Byte 4 is never filled in v1.0: its bits 0-2 stay clear.
        assert_eq!(STATUS_FILL & 0b111, 0);
    }

    /// The times at which packets go, polling every `step` ms from `from` to `to`.
    fn sends(c: &mut StatusClock, from: u64, to: u64, step: u64, tx: impl Fn(u64) -> bool, inputs: impl Fn(u64) -> [u8; 2]) -> std::vec::Vec<u64> {
        let mut v = std::vec::Vec::new();
        let mut t = from;
        while t < to {
            if c.due(t, tx(t), inputs(t)) {
                v.push(t);
            }
            t += step;
        }
        v
    }

    #[test]
    fn status_every_50_ms_from_the_session_start_b9_4() {
        let mut c = StatusClock::default();
        c.start(1_000);
        assert!(!c.due(999, false, [0, 0]), "not before the start");
        let v = sends(&mut c, 1_000, 1_200, 1, |_| false, |_| [0, 0]);
        assert_eq!(v, [1_000, 1_050, 1_100, 1_150]);
        assert_eq!(STATUS_PERIOD_MS, 50);
    }

    #[test]
    fn status_every_1_ms_while_transmitting_b9_4() {
        let mut c = StatusClock::default();
        c.start(0);
        // Keyed from 120 ms to 130 ms: the period drops to 1 ms at once; the packet due 1 ms
        // after the last keyed one still goes (at 130, the first one unkeyed), then every 50 ms.
        let v = sends(&mut c, 0, 300, 1, |t| (120..130).contains(&t), |_| [0, 0]);
        let want: std::vec::Vec<u64> = [0, 50, 100].into_iter().chain(120..=130).chain([180, 230, 280]).collect();
        assert_eq!(v, want);
    }

    #[test]
    fn status_at_once_on_an_input_change_at_most_one_per_ms_b9_4() {
        let mut c = StatusClock::default();
        c.start(0);
        assert!(c.due(0, false, [0, 0]));
        // A change at 10.0 ms goes at once; the periodic packet then counts from it.
        assert!(c.due(10, false, [0x02, 0]), "byte 4 bit [1] set");
        assert!(!c.due(10, false, [0x02, 0x01]), "a second change in the same ms waits");
        assert!(c.due(11, false, [0x02, 0x01]), "byte 5 change, 1 ms later");
        assert!(!c.due(12, false, [0x02, 0x01]), "no change, no packet");
        assert!(!c.due(60, false, [0x02, 0x01]));
        assert!(c.due(61, false, [0x02, 0x01]), "50 ms after the last packet");
        // Polled every 0.25 ms (in quarter steps) with the inputs toggling each step: never two
        // packets less than 1 ms apart.
        let mut c = StatusClock::default();
        c.start(0);
        let mut last: Option<u64> = None;
        for q in 0..4_000u64 {
            let t = q / 4;
            if c.due(t, false, [(q % 2) as u8, 0]) {
                assert!(last.is_none_or(|l| t >= l + 1), "{t} after {last:?}");
                last = Some(t);
            }
        }
    }

    #[test]
    fn status_rates_in_the_record_match_the_clock() {
        let r = crate::record::build(&crate::record::Params { fw_version: 1, tx_implemented: false, tx_calibrated: false, rate_384: false, rx_rates: None });
        assert_eq!(r[0xBD], (STATUS_PERIOD_MS as u32) << 16 | STATUS_FAST_MS as u32, "status_rates");
    }

    #[test]
    fn without_a_calibration_every_register_is_invalid() {
        // P-SEN-1 has no encoding yet: no set yields a sensor calibration.
        assert_eq!(SensorCal::from_entries(&[]), None);
        assert_eq!(SensorCal::from_entries(&[6, b'P', b'-', b'S', b'E', b'N', b'-', 0, 1, 7]), None);
        let r = Registers::from_reading(Some(&R), None);
        assert_eq!(r, Registers::default());
        assert!(r.pairs().iter().all(|&(_, v)| v == 0), "TLM_* and SENSOR_VALID read 0");
        assert!(!r.valid_changed(&Registers::default()), "no SENSOR_VALID push");
    }

    #[test]
    fn pairs_hold_the_present_registers_and_never_an_absent_one_t_b9_06() {
        let a: [u16; 4] = Registers::default().pairs().map(|(a, _)| a);
        assert_eq!(a, [0x0300, 0x0304, 0x0306, 0x0307]);
        for absent in [0x0301, 0x0302, 0x0303, 0x0305] {
            assert!(!present(absent), "{absent:#06x}");
        }
    }

    #[test]
    fn tlm_desc_describes_exactly_the_present_registers() {
        let (n, d) = tlm_desc();
        assert_eq!(n, 3);
        let described: std::vec::Vec<u16> = (0..n as usize).map(|i| (d[2 * i] >> 16) as u16).collect();
        assert_eq!(described, PRESENT);
        for i in 0..n as usize {
            assert_eq!(d[2 * i] & 0xFFFF, pending::SENSOR_READ_MS as u32, "update period");
            assert_eq!(d[2 * i + 1], 0, "resolution and hysteresis not reported (P-SEN-1, P-SEN-2)");
        }
        assert!(d[2 * n as usize..].iter().all(|&w| w == 0), "unused entries 0");
    }

    #[test]
    fn pending_values_are_the_safe_placeholders() {
        assert_eq!(pending::COUPLER, 0, "P-SEN-1: coupler not reported");
        assert_eq!(pending::SENSOR_PLAUSIBLE_MS, None, "P-SEN-2: no plausibility judgement");
        assert_eq!(pending::PA_TEMP_TAU_MS, None, "P-SEN-4");
        assert!(pending::SENSOR_READ_MS <= 10, "B9.4: fast registers every 10 ms");
    }

    /// Test constants (not measured values): a power law with full scale at 100 W, linear supply
    /// and current laws, a 3-point NTC table.
    fn test_cal() -> SensorCal {
        // W = (x / N × c1)² / c2: c1 = 10, c2 = 1 gives 100 W at full scale.
        let p = PowerLaw { c1_micro: 10_000_000, c2_micro: 1_000_000, n: 4095 };
        let mut pts = [(0u16, 0i32); 8];
        pts[..3].copy_from_slice(&[(500, 120_000), (2000, 60_000), (3500, 0)]);
        SensorCal {
            fwd: Some(p),
            rev: Some(p),
            pa_temp: Some(Table { points: pts, n: 3 }),
            supply_mv: Some(Linear { num: 20_000, den: 4095, offset: 0 }),
            pa_current_ma: Some(Linear { num: 30_000, den: 4095, offset: -100 }),
            p_min_mw: Some(1_000),
        }
    }

    #[test]
    fn pending_constants_leave_every_register_invalid() {
        let r = Registers::from_reading(Some(&R), Some(&SensorCal::PENDING));
        assert_eq!(r, Registers::default());
        assert_eq!(SensorCal::PENDING.values(&R), Values::default());
        assert_eq!(Registers::from_reading(None, Some(&test_cal())), Registers::default(), "no reading");
    }

    #[test]
    fn laws_with_test_constants() {
        let c = test_cal();
        let p = c.fwd.unwrap();
        assert_eq!(p.mw(4095), Some(100_000), "full scale: 100 W");
        assert_eq!(p.mw(2048), Some(25_012), "half scale: a quarter, square law");
        assert_eq!(p.mw(0), Some(0));
        assert_eq!(PowerLaw { c1_micro: 1, c2_micro: 0, n: 4095 }.mw(100), None);
        let t = c.pa_temp.unwrap();
        assert_eq!((t.eval(500), t.eval(1250), t.eval(2000), t.eval(3500)), (Some(120_000), Some(90_000), Some(60_000), Some(0)));
        assert_eq!(t.eval(4000), Some(-20_000), "the end segment goes on");
        assert_eq!(c.supply_mv.unwrap().eval(4095), Some(20_000));
        assert_eq!(c.values(&Raw { pa_current: 0, ..R }).pa_current_ma, Some(0), "negative clamped to 0");
    }

    #[test]
    fn swr_from_the_two_powers() {
        assert_eq!(swr_x1000(100_000, 0), 1000);
        assert_eq!(swr_x1000(90_000, 10_000), 2000, "Γ = 1/3");
        assert_eq!(swr_x1000(40_000, 10_000), 3000, "Γ = 1/2");
        assert_eq!(swr_x1000(10_000, 10_000), u32::MAX, "all reflected");
        // Consistent with the limit check of the safety core.
        assert!(!g7250_safety::limits::swr_above(90_000, 10_000, 2000));
    }

    #[test]
    fn registers_and_sensor_valid_with_test_constants() {
        let c = test_cal();
        let raw = Raw { fwd: 4095, rev: 1365, pa_current: 4095, pa_temp: 2000, supply: 2730 };
        let r = Registers::from_reading(Some(&raw), Some(&c));
        assert_eq!(r.pa_temp, 60_000);
        assert_eq!(r.pa_current, 29_900);
        assert_eq!(r.sensor_valid, valid::FWD_POWER | valid::REV_POWER | valid::PA_TEMP | valid::SUPPLY_V | valid::PA_CURRENT);
        // rev = 1365/4095 = 1/3 of full scale: P = 100 W / 9, Γ = 1/3, SWR 2.
        assert!((1995..=2005).contains(&r.swr), "{}", r.swr);
        // Forward power at or below P_min: SWR not valid (the safety core does not evaluate it).
        let low = Registers::from_reading(Some(&Raw { fwd: 12, rev: 1, ..raw }), Some(&c));
        assert_eq!(low.swr, 0);
        // A missing law: that value invalid, its bit clear, the others kept.
        let no_temp = SensorCal { pa_temp: None, ..c };
        let r = Registers::from_reading(Some(&raw), Some(&no_temp));
        assert_eq!((r.pa_temp, r.sensor_valid & valid::PA_TEMP), (0, 0));
        assert_ne!(r.sensor_valid & valid::PA_CURRENT, 0);
        // No SWR without P_min.
        let no_pmin = SensorCal { p_min_mw: None, ..c };
        assert_eq!(Registers::from_reading(Some(&raw), Some(&no_pmin)).swr, 0);
    }

    #[test]
    fn boundaries_of_the_status_clock_a_two_point_table_and_swr_at_p_min_item_22() {
        // The status packet: the first one of a session goes at its start, not a ms later (B9.4).
        let mut c = StatusClock::default();
        c.start(100);
        assert!(c.due(100, false, [0, 0]), "the first packet at the start");
        // A table of two points is a law (the least B9.3 allows); one point is none.
        let mut pts = [(0u16, 0i32); 8];
        pts[..2].copy_from_slice(&[(0, 0), (100, 1000)]);
        assert_eq!(Table { points: pts, n: 2 }.eval(50), Some(500));
        assert_eq!(Table { points: pts, n: 1 }.eval(50), None);
        // SWR only strictly above P_min, as the safety core judges it (A3.4a).
        let f = test_cal().fwd.unwrap().mw(1365).unwrap();
        let raw = Raw { fwd: 1365, rev: 400, pa_current: 0, pa_temp: 2000, supply: 0 };
        let at = Registers::from_reading(Some(&raw), Some(&SensorCal { p_min_mw: Some(f), ..test_cal() }));
        let above = Registers::from_reading(Some(&raw), Some(&SensorCal { p_min_mw: Some(f - 1), ..test_cal() }));
        assert_eq!(at.swr, 0, "forward power exactly P_min: no SWR");
        assert_ne!(above.swr, 0, "one mW above P_min: SWR");
    }
}
