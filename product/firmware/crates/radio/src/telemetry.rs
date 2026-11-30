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

/// Calibration of the engineering-unit values, from the calibration set (A1.12). Its
/// encodings are fixed in Table P-1 when P-SEN-1 is measured; this build has none, so
/// [`SensorCal::from_entries`] finds nothing and every value stays invalid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SensorCal {
    _pending: (),
}

impl SensorCal {
    /// The sensor calibration in a set's entries (Table M-5): `None` in this build (P-SEN-1
    /// has no encoding in Table P-1 yet), whatever the set holds.
    pub fn from_entries(_entries: &[u8]) -> Option<Self> {
        None
    }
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
    /// The registers for one reading. Without a sensor calibration every value is 0 and
    /// `SENSOR_VALID` is 0 (P-SEN-1; record `telemetry`, `cal_info`).
    /// No [`SensorCal`] can exist in this build, so this is always the all-zero set; the
    /// conversions come with P-SEN-1's encoding in Table P-1.
    pub fn from_reading(_raw: Option<&Raw>, _cal: Option<&SensorCal>) -> Self {
        Registers::default()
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
}
