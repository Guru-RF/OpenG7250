// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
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
/// Whether the sensors are read every read period, session or not (spec's answer to fw-m2 on
/// protocol 3 and 0090): once `tx` bit 4 = 1 (0090 judges at every read, armed or not), while a
/// measurement build's flag is set, and once the stored set makes "RF while not keyed" live
/// (P-SEN-1 and P-SEN-3, A3.9a item 6). Otherwise on demand: a reading when the loop wakes, kept
/// for the read period, and GET_SENSORS_RAW returns the cached words (0098).
pub const fn regular_reads(tx_calibrated: bool, measurement_flag: bool, rf_check_live: bool) -> bool {
    tx_calibrated || measurement_flag || rf_check_live
}

/// A bounded wait (board telemetry.rs `wait`, the ADC1 calibration, ready and every conversion):
/// `done` is tested until it holds, and the wait gives up once `waited_us()` is past `bound_us`,
/// with one more test of `done` after the bound. Without that last test an interrupt between a
/// failed test and the time check that outlasted the bound gave up on a condition that had come
/// true meanwhile (an ADC conversion ended while EXTI15_10 held the core: ADC1 marked failed, and
/// with it every limit of Table A3-2 inert; emu's f82g on 040ac513, gate on the finding). Returns
/// whether `done` held.
#[inline]
pub fn bounded_wait(mut waited_us: impl FnMut() -> u64, bound_us: u64, mut done: impl FnMut() -> bool) -> bool {
    loop {
        if done() {
            return true;
        }
        if waited_us() > bound_us {
            return done();
        }
    }
}

/// Tries of one ADC1 conversion before the reading counts as failed (board telemetry.rs
/// `convert`; gate's B): a conversion that does not end in its bound is stopped and started
/// again, so one transient cannot latch ADC1 failed; three in a row are an ADC that does not
/// convert. Worst case, every try failing: 3 x (the 200 us bound + the stop's 200 us), 1.2 ms of
/// the tick, once (the reading then stops).
pub const CONVERSION_TRIES: u32 = 3;

/// The first `Some` of up to `tries` calls of `f` (board telemetry.rs `convert`), `None` when
/// every try gave none.
#[inline]
pub fn first_of<T>(tries: u32, mut f: impl FnMut() -> Option<T>) -> Option<T> {
    for _ in 0..tries {
        if let Some(v) = f() {
            return Some(v);
        }
    }
    None
}

/// The longest gap between two limits steps while armed or keyed (gate on the net-task sections,
/// 30 Dec): Table A3-2's rows act only at a step, so this gap, plus the step, is their reaction
/// time. The board takes a step's time at board telemetry.rs limits_step's entry on the backstop's
/// TIM6 clock (backstop::now_us, priority 0, which the DRDY load cannot hold off; a stopped DWT
/// counter does not touch it) and prints the maximum on the net load line, where it is reset, so
/// each line shows its own period's. Unarmed and unkeyed the tick may sleep up to the idle bound:
/// those gaps are not counted, nor a gap that starts before the arm or the key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LimitsGap {
    /// The previous step's time while armed or keyed, us; `None` after a step that was neither.
    last_us: Option<u32>,
    /// The previous step's time, live or not, us.
    prev_us: Option<u32>,
    max_us: u32,
}

impl LimitsGap {
    pub const fn new() -> Self {
        LimitsGap { last_us: None, prev_us: None, max_us: 0 }
    }

    /// A limits step at `now_us` (a u32 us clock, wrapping); `live`: armed or keyed at this step;
    /// `edge_us`: when the radio last became armed or keyed (the board's arm or key on the same
    /// clock). The first live step after a stretch that was not live counts its gap from the
    /// later of the previous step and that edge (gate 602 N2): the time from the arm or the key
    /// to the first limits step is a gap too. Before any step, nothing is counted.
    pub fn step(&mut self, now_us: u32, live: bool, edge_us: u32) {
        if live {
            let from = match (self.last_us, self.prev_us) {
                (Some(last), _) => Some(last),
                // The later of the previous step and the edge: the one nearer now.
                (None, Some(prev)) => Some(if now_us.wrapping_sub(edge_us) < now_us.wrapping_sub(prev) { edge_us } else { prev }),
                (None, None) => None,
            };
            if let Some(from) = from {
                let gap = now_us.wrapping_sub(from);
                if gap > self.max_us {
                    self.max_us = gap;
                }
            }
            self.last_us = Some(now_us);
        } else {
            self.last_us = None;
        }
        self.prev_us = Some(now_us);
    }

    /// The maximum since the last take, us, and a new period from now (the load line's field).
    pub fn take(&mut self) -> u32 {
        core::mem::take(&mut self.max_us)
    }
}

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

/// The build's sensor inventory: the (kind, index) of every sensor this firmware reads, in
/// [`Raw`]'s order (forward, reflected, PA temperature 0, supply voltage, PA current; HIS 85),
/// the list `GET_SENSORS_RAW` gives (0098) and the plausibility row's slots
/// (calset::plausibility_of). A built-in P-SEN-2 lists only these (spec e2eef642; calset's
/// build check).
pub const SENSORS: [(u8, u8); 5] = {
    use g7250_proto::mgmt::payload::sensor_kind as k;
    [(k::FWD_POWER, 0), (k::REV_POWER, 0), (k::PA_TEMP, 0), (k::SUPPLY_V, 0), (k::PA_CURRENT, 0)]
};

/// The `GET_SENSORS_RAW` reply (0098 points 2-3): the words of the latest reading `last`, the
/// ones the status packet and the limits use, read at uptime `read_ms`, as the five sensors
/// [HIS] HIS 85 has (forward, reflected, PA temperature index 0 only, supply voltage, PA
/// current), each with that read time; no reading yet: no entry. `now_ms` is the reply's uptime.
/// The length written, 0 if `out` is too short.
pub fn sensors_raw(last: Option<&Raw>, read_ms: u64, now_ms: u64, out: &mut [u8]) -> usize {
    use g7250_proto::mgmt::payload::{SensorRaw, encode_sensors_raw};
    let mut e = [SensorRaw { kind: 0, index: 0, raw: 0, read_ms: 0 }; SENSORS.len()];
    let n = match last {
        Some(w) => {
            for (i, ((kind, index), raw)) in SENSORS.into_iter().zip([w.fwd, w.rev, w.pa_temp, w.supply, w.pa_current]).enumerate() {
                e[i] = SensorRaw { kind, index, raw, read_ms: read_ms as u32 };
            }
            SENSORS.len()
        }
        None => 0,
    };
    encode_sensors_raw(now_ms as u32, &e[..n], out).unwrap_or(0)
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
/// High Priority status period while transmitting beside a DUC stream (while the owner's DUC I&Q
/// feeds the DUC, B2.3 "Beside a DUC stream" items 1 and 2), ms: 2, not [`STATUS_FAST_MS`] (B9.4;
/// 0152 (b1), spec 81711261; Annex X1 D37). Fixed by B9.4, not in record `status_rates`.
/// Immediate sends on an input change stay at most one per [`STATUS_FAST_MS`].
pub const STATUS_BESIDE_DUC_MS: u64 = 2;

/// When the High Priority status packet goes (B9.4): every [`STATUS_PERIOD_MS`], every
/// [`STATUS_FAST_MS`] while transmitting, and at once when an input bit (bytes 4, 5) changes,
/// with immediate sends at most one per [`STATUS_FAST_MS`]. Kept in microseconds, so that the
/// 1 ms while transmitting is a schedule and not whole-millisecond ticks (emu on 736638d5: 399 of
/// 618 keyed gaps over 1 ms, the largest 3.264 ms): the net task wakes at [`StatusClock::next_due_us`]
/// while keyed, and a packet sent late does not move the ones after it. Beside a DUC stream
/// ([`StatusClock::set_beside_duc`]) the period while transmitting is [`STATUS_BESIDE_DUC_MS`];
/// a change counts from the next packet (B9.4 (3): when the stream starts, *T* changes from the
/// first packet after it; when it ends, the 1 ms period counts from the last packet at once).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StatusClock {
    next_us: u64,
    last_us: Option<u64>,
    inputs: [u8; 2],
    beside_duc: bool,
}

impl StatusClock {
    /// Whether the radio transmits beside a DUC stream now (the caller's judgement: keyed, the
    /// owner's DUC I&Q feeding the DUC, the stream running; P2::status_pass). Set before each
    /// [`StatusClock::due_us`]; it acts only while transmitting.
    pub fn set_beside_duc(&mut self, on: bool) {
        self.beside_duc = on;
    }

    /// The period while transmitting, ms: [`STATUS_BESIDE_DUC_MS`] beside a DUC stream, else
    /// [`STATUS_FAST_MS`].
    fn fast_ms(&self) -> u64 {
        if self.beside_duc { STATUS_BESIDE_DUC_MS } else { STATUS_FAST_MS }
    }

    /// The period in force, µs.
    fn period_us(&self, transmitting: bool) -> u64 {
        1000 * if transmitting { self.fast_ms() } else { STATUS_PERIOD_MS }
    }

    /// The least spacing of a periodic packet after the last one, µs: half the period while
    /// transmitting in force, so that a packet sent late is not followed by one a few µs later
    /// when the schedule catches up (the gap after it is then between half a period and a period).
    fn min_gap_us(&self) -> u64 {
        if self.beside_duc { STATUS_BESIDE_DUC_MS * 1000 / 2 } else { STATUS_MIN_GAP_US }
    }
}

/// The least spacing of a periodic packet after the last one with the 1 ms period, µs: half of
/// it ([`StatusClock::min_gap_us`]).
const STATUS_MIN_GAP_US: u64 = STATUS_FAST_MS * 1000 / 2;

impl StatusClock {
    /// A session starts at `now` ms: the first packet goes at once.
    pub fn start(&mut self, now: u64) {
        self.next_us = now * 1000;
    }

    /// [`StatusClock::due_us`] at whole milliseconds.
    pub fn due(&mut self, now: u64, transmitting: bool, inputs: [u8; 2]) -> bool {
        self.due_us(now * 1000, transmitting, inputs)
    }

    /// Whether a packet goes at `now` µs, given whether the radio is transmitting and bytes 4 and
    /// 5 of the packet that would go. Call often; when it answers `true` the packet must be sent.
    pub fn due_us(&mut self, now: u64, transmitting: bool, inputs: [u8; 2]) -> bool {
        let period = self.period_us(transmitting);
        // The period in force counts from the last packet, so the start of a transmission
        // shortens it at once (and so does a DUC stream's end while transmitting).
        let periodic = now >= self.next_us || self.last_us.is_some_and(|l| now >= l + period);
        let changed = self.last_us.is_some() && inputs != self.inputs;
        // An input change at most one per fast period; a periodic packet half a fast period after
        // the last one at the least.
        let gap = if periodic { self.min_gap_us() } else { STATUS_FAST_MS * 1000 };
        let spaced = self.last_us.is_none_or(|l| now >= l + gap);
        if spaced && (periodic || changed) {
            self.last_us = Some(now);
            // The next packet is due one period after this one's due time, not after the pass
            // that sent it, so a late pass does not push every later packet back (T-B9-01: 51 ms
            // gaps on the emulator). Late by a whole period or more, the schedule restarts from
            // now: no burst to catch up. A send before its due time (an input change, the start
            // of a transmission) counts the period from itself, as before.
            let next = self.next_us + period;
            self.next_us = if now >= self.next_us && next > now { next } else { now + period };
            self.inputs = inputs;
            true
        } else {
            false
        }
    }

    /// When the next periodic packet goes, µs (the earliest `now` at which [`StatusClock::due_us`]
    /// answers `true` with the inputs unchanged): the net task's wake time while transmitting.
    pub fn next_due_us(&self, transmitting: bool) -> u64 {
        let period = self.period_us(transmitting);
        match self.last_us {
            None => self.next_us,
            Some(l) => self.next_us.min(l + period).max(l + self.min_gap_us()),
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
    ///
    /// Out of line (flash headroom for the keyer, openg7250's go): its u128 product and division
    /// came inlined at five sites, about 890 bytes each. It is on the safety tick's path
    /// (limits_input: the Sample's forward and reverse power), allowed there because one call
    /// costs a few cycles against the division's hundreds; the result is the same (host test
    /// `powerlaw_mw_out_of_line_gives_the_inlined_formula_s_result`).
    #[inline(never)]
    pub fn mw(&self, x: u16) -> Option<u32> {
        if self.c2_micro == 0 || self.n == 0 {
            return None;
        }
        let n = self.n as u128;
        let num = x as u128 * x as u128 * self.c1_micro as u128 * self.c1_micro as u128;
        let den = n * n * 1000 * self.c2_micro as u128;
        // The result is capped at u32::MAX, so only 32 quotient bits count (0152 (a) cut T4: the
        // u128 division was an inline loop over all 128, about 1300 instructions a call, twice a
        // tick): at or past den × 2^32 the cap, else 32 shift-and-subtract steps give the exact
        // quotient. num < 2^96 and den < 2^75, so den << 32 fits. The same result as the division.
        if num >= den << 32 {
            return Some(u32::MAX);
        }
        let (mut q, mut rem) = (0u32, num);
        for i in (0..32).rev() {
            let d = den << i;
            if rem >= d {
                rem -= d;
                q |= 1 << i;
            }
        }
        Some(q)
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

/// The most points of a P-SEN-6 table (Table P-4: 2-32).
pub const TABLE_MAX: usize = 32;

/// A piecewise-linear law through up to 32 points (raw word, value), raw rising: the NTC of the
/// PA temperature (no logarithm on the target). Outside the points the end segments go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Table {
    pub points: [(u16, i32); TABLE_MAX],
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

/// A sensor law of P-SEN-6 (0102 point 4): from the raw word to milli-units (m°C, mA).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(clippy::large_enum_variant)] // no heap in this no_std firmware: no Box; the size is accepted
pub enum SenLaw {
    /// value = `offset` + x × `scale` / 10⁶: offset in milli-units, scale in 10⁻⁶ milli-units per
    /// count.
    Linear { offset: i32, scale: i32 },
    /// Piecewise linear through the points (raw rising).
    Table(Table),
}

impl SenLaw {
    pub fn eval(&self, x: u16) -> Option<i32> {
        match self {
            SenLaw::Linear { offset, scale } => Some((*offset as i64 + x as i64 * *scale as i64 / 1_000_000).clamp(i32::MIN as i64, i32::MAX as i64) as i32),
            SenLaw::Table(t) => t.eval(x),
        }
    }
}

/// P-SEN-6 (0102; HIS-11): the conversion of each PA temperature sensor (0-3) and of
/// the PA and supply current sensors. A board value (0094 kind), with a per-unit offset if the
/// measurements show one; in the freeze rule.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PSen6 {
    pub pa_temp: [Option<SenLaw>; 4],
    pub pa_current: Option<SenLaw>,
    pub supply_current: Option<SenLaw>,
}

/// P-SEN-6 of this build: pending (Annex P). Placeholder: the registers invalid in
/// `SENSOR_VALID`, the raw words readable (0098).
pub const P_SEN_6: Option<PSen6> = None;

/// A P-SEN-6 encoding that does not decode (0102 point 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BadPSen6;

/// Decode P-SEN-6 (0102 point 4, with 0095's rules; MSB first, B2.5). Per sensor: kind (u8, as
/// 0098: 2 PA temperature, 4 supply current, 5 PA current), index (u8), law (u8: 0 linear, 1
/// table); for linear an offset (i32, milli-units) and a scale (i32, 10⁻⁶ milli-units per
/// count); for a table a point count (u8, 2 to 8) and the points (raw u16, value i32), raw rising.
/// A sensor given twice, an unknown kind, index or law, or a cut entry: refused whole.
pub fn decode_p_sen_6(mut b: &[u8]) -> Result<PSen6, BadPSen6> {
    fn take<'a>(b: &mut &'a [u8], n: usize) -> Result<&'a [u8], BadPSen6> {
        if b.len() < n {
            return Err(BadPSen6);
        }
        let (h, t) = b.split_at(n);
        *b = t;
        Ok(h)
    }
    let i32_of = |s: &[u8]| i32::from_be_bytes([s[0], s[1], s[2], s[3]]);
    let mut p = PSen6::default();
    // The count of sensors, at least 1; nothing may follow the last (Table P-4).
    let count = take(&mut b, 1)?[0];
    if count == 0 {
        return Err(BadPSen6);
    }
    for _ in 0..count {
        let h = take(&mut b, 3)?;
        let (kind, index, law) = (h[0], h[1], h[2]);
        let l = match law {
            0 => {
                let v = take(&mut b, 8)?;
                // A scale of 0 is a constant reading, no law (fw review L5).
                let scale = i32_of(&v[4..]);
                if scale == 0 {
                    return Err(BadPSen6);
                }
                SenLaw::Linear { offset: i32_of(&v[..4]), scale }
            }
            1 => {
                let n = take(&mut b, 1)?[0] as usize;
                if !(2..=TABLE_MAX).contains(&n) {
                    return Err(BadPSen6);
                }
                let mut t = Table { points: [(0, 0); TABLE_MAX], n };
                for p in &mut t.points[..n] {
                    let v = take(&mut b, 6)?;
                    *p = (u16::from_be_bytes([v[0], v[1]]), i32_of(&v[2..]));
                }
                if t.points[..n].windows(2).any(|w| w[1].0 <= w[0].0) {
                    return Err(BadPSen6);
                }
                SenLaw::Table(t)
            }
            _ => return Err(BadPSen6),
        };
        let slot = match (kind, index) {
            (2, 0..=3) => &mut p.pa_temp[index as usize],
            (4, 0) => &mut p.supply_current,
            (5, 0) => &mut p.pa_current,
            _ => return Err(BadPSen6),
        };
        if slot.replace(l).is_some() {
            return Err(BadPSen6);
        }
    }
    if !b.is_empty() {
        return Err(BadPSen6);
    }
    Ok(p)
}

/// Calibration of the engineering-unit values (P-SEN-1; HIS-11): the laws of the stored set's
/// valid P-SEN-1 for the band in force ([`crate::calset::sensor_cal_for`]; Table P-1, 0095, 0097)
/// and its P-SEN-6 ([`SensorCal::with_p_sen_6`], 0102). Without them [`SensorCal::PENDING`] has no
/// law: every value is invalid, every register 0 and `SENSOR_VALID` clear. A law per sensor; `p_min_mw` is the `P_min` of the SWR row (P-PWR-2), below which the
/// safety core does not evaluate SWR, so `TLM_SWR` is not valid there.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SensorCal {
    pub fwd: Option<PowerLaw>,
    pub rev: Option<PowerLaw>,
    /// The PA temperature (sensor 0) and PA current laws come from P-SEN-6 (0102), not P-SEN-1.
    pub pa_temp: Option<SenLaw>,
    pub supply_mv: Option<Linear>,
    pub pa_current_ma: Option<SenLaw>,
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

    /// The PA temperature and current laws of P-SEN-6 (0102): until it is set these registers
    /// stay invalid in `SENSOR_VALID`. This unit has one temperature sensor (index 0) and no
    /// separate supply current input (record `telemetry`).
    pub fn with_p_sen_6(self, p: Option<&PSen6>) -> Self {
        SensorCal { pa_temp: p.and_then(|p| p.pa_temp[0]), pa_current_ma: p.and_then(|p| p.pa_current), ..self }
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

/// 1000 × SWR of forward power `f` and reflected power `r` (B9.5): SWR = (1 + Γ) / (1 - Γ), Γ =
/// sqrt(r / f); `u32::MAX` when all is reflected (Γ >= 1).
pub fn swr_x1000(f_mw: u32, r_mw: u32) -> u32 {
    if f_mw == 0 || r_mw >= f_mw {
        return u32::MAX;
    }
    const ONE: u128 = 1_000_000_000; // Γ in 10⁻⁹, the result rounded to the nearest thousandth
    // Γ² in 10⁻¹⁸ is below 10¹⁸ (r < f), so it fits a u64, and its floor square root is core's
    // u64 isqrt (the forward-power window's too). The u128 Newton this replaces started at v and
    // took about thirty u128 divisions, each an inline loop on the target: 460 to 700 µs a call
    // with reflected power (fw-m4's cost report on dedd9601, 0152 (a)). The same floor.
    let g2 = (r_mw as u128 * ONE * ONE / f_mw as u128) as u64;
    let g = g2.isqrt() as u128;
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
        Self::from_values(&cal.values(raw), cal.p_min_mw)
    }

    /// [`Registers::from_reading`] from a reading's values already computed (`cal.values(raw)`)
    /// and the calibration's P_min (item D: limits_input converts each reading once).
    pub fn from_values(v: &Values, p_min_mw: Option<u32>) -> Self {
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
        if let (Some(f), Some(rv), Some(p_min)) = (v.fwd_mw, v.rev_mw, p_min_mw)
            && f > p_min {
                r.swr = swr_x1000(f, rv);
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

/// The periodic register pushes of B9.4 (placeholders until HIS-11, HIS-14, HIS-18): a snapshot
/// of every telemetry register every [`SNAPSHOT_MS`] in one memory-mapped packet, and the fast
/// registers every [`FAST_MS`] while transmitting. The periods are the ones record field
/// `tlm_rates` states (1000, 10, 1; record.rs). Analogue registers on change beyond their
/// hysteresis are not pushed while `tlm_desc` states no hysteresis (0 until P-SEN-1 and
/// P-SEN-2 are measured).
pub const SNAPSHOT_MS: u64 = 1000;
/// See [`SNAPSHOT_MS`].
pub const FAST_MS: u64 = 10;

/// The registers of the 1 s snapshot: every present telemetry register and `SENSOR_VALID`
/// (Table B8-2 group 3; an absent register is never pushed, [`PRESENT`]).
pub const SNAPSHOT: [u16; 4] = [PRESENT[0], PRESENT[1], PRESENT[2], crate::regmap::addr::SENSOR_VALID];
/// The fast registers of Table B8-2 that are present: `TLM_PA_CURRENT` and `TLM_SWR`
/// (`TLM_SUPPLY_CURRENT` is absent).
pub const FAST: [u16; 2] = [crate::regmap::addr::TLM_PA_CURRENT, crate::regmap::addr::TLM_SWR];

/// Which periodic push is due.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TlmPush {
    /// The registers of [`SNAPSHOT`], in one packet.
    Snapshot,
    /// The registers of [`FAST`] (while transmitting).
    Fast,
}

/// The clock of the periodic register pushes of one session (B9.4).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TlmClock {
    next_snapshot: Option<u64>,
    next_fast: u64,
}

impl TlmClock {
    pub const fn new() -> Self {
        Self { next_snapshot: None, next_fast: 0 }
    }

    /// A session starts at `now`: the first snapshot one period later (the session-start pairs
    /// carry `SENSOR_VALID` already).
    pub fn start(&mut self, now: u64) {
        *self = Self { next_snapshot: Some(now + SNAPSHOT_MS), next_fast: now };
    }

    /// The session ended: no pushes until the next start.
    pub fn stop(&mut self) {
        *self = Self::new();
    }

    /// The push due at `now`, if any; `transmitting`: from the key to the unkey, the relay settle
    /// and key sequence included (the board's P2::transmitting; 0140 point 3). A snapshot also
    /// carries the fast registers, so it restarts their period. A late step sends one push, not
    /// the ones it missed: the next period counts from now.
    pub fn due(&mut self, now: u64, transmitting: bool) -> Option<TlmPush> {
        let snap = self.next_snapshot?;
        if now >= snap {
            self.next_snapshot = Some(if now - snap >= SNAPSHOT_MS { now + SNAPSHOT_MS } else { snap + SNAPSHOT_MS });
            self.next_fast = now + FAST_MS;
            return Some(TlmPush::Snapshot);
        }
        if !transmitting {
            // Not transmitting: the fast registers go with the snapshot; the first fast push of
            // a transmission is due at once.
            self.next_fast = now;
            return None;
        }
        if now >= self.next_fast {
            self.next_fast = if now - self.next_fast >= FAST_MS { now + FAST_MS } else { self.next_fast + FAST_MS };
            return Some(TlmPush::Fast);
        }
        None
    }
}

/// One sensor step's inputs, from the latest reading (B9; Table A3-2): the sample the limits act
/// on (keypath.rs `on_sample`) and the telemetry registers, through the laws in force: the
/// stored set's valid P-SEN-1 for the band of the DUC0 frequency in force
/// ([`crate::calset::sensor_cal_for`]) and the stored set's held P-SEN-6
/// ([`crate::calset::p_sen_6_of_set`]). With no reading
/// or no law a value is `None` (not judged as a value; the plausibility row judges a missing
/// sensor). The board's sensor step is this and the key path (PLAN 34: host-testable).
pub fn limits_input(raw: Option<&Raw>, p_sen_1: Option<&crate::calset::PSen1>, p_sen_6: Option<&PSen6>, band: Option<usize>, now_ms: u64) -> (g7250_safety::limits::Sample, Registers) {
    limits_input_cal(raw, &sensor_cal_in_force(p_sen_1, p_sen_6, band, raw), now_ms, true)
}

/// The laws in force for a reading: P-SEN-1's for the band (calset::sensor_cal_for), with P-SEN-6:
/// the stored set's held one (calset::p_sen_6_of_set), this build's own only if it has one (none:
/// Table P-1 names no build value).
#[inline(never)]
pub fn sensor_cal_in_force(p_sen_1: Option<&crate::calset::PSen1>, p_sen_6: Option<&PSen6>, band: Option<usize>, raw: Option<&Raw>) -> SensorCal {
    crate::calset::sensor_cal_for(p_sen_1, band, raw).with_p_sen_6(p_sen_6.or(P_SEN_6.as_ref()))
}

/// Whether [`sensor_cal_in_force`] depends on the reading: only with several P-SEN-1 sets and no
/// band among them, where the highest law per word is taken (calset::sensor_cal_for). Otherwise
/// the board keeps the laws from one reading to the next (item D).
pub fn sensor_cal_follows_reading(p_sen_1: Option<&crate::calset::PSen1>, band: Option<usize>) -> bool {
    p_sen_1.is_some_and(|p| p.set_count != 1 && band.is_none_or(|b| b >= p.set_count))
}

/// [`limits_input`] with the laws in force given ([`sensor_cal_in_force`]): each reading converted
/// once, for the sample and the registers both.
/// `regs`: whether the registers are wanted. The board's tick takes the sample of every new
/// reading but publishes the registers of one reading in 10 ms (B9.4), so it asks for them only
/// for that one, and the SWR register's square root is not taken for the others (0152 (a));
/// without them the registers are the default. The sample is the same either way.
#[inline(never)]
pub fn limits_input_cal(raw: Option<&Raw>, cal: &SensorCal, now_ms: u64, regs: bool) -> (g7250_safety::limits::Sample, Registers) {
    let v = raw.map(|r| cal.values(r)).unwrap_or_default();
    let regs = if regs && raw.is_some() { Registers::from_values(&v, cal.p_min_mw) } else { Registers::default() };
    // The raw words too: the plausibility row judges them, not the converted values (0137).
    let raw_words = raw.map(|r| [r.fwd, r.rev, r.pa_temp, r.supply, r.pa_current]);
    let s = g7250_safety::limits::Sample { now_ms, fwd_mw: v.fwd_mw, rev_mw: v.rev_mw, pa_temp_mc: v.pa_temp_mc, supply_mv: v.supply_mv, current_ma: v.pa_current_ma, raw: raw_words, missing: if raw.is_none() { g7250_safety::limits::missing::ALL } else { 0 }, ..Default::default() };
    (s, regs)
}

#[cfg(test)]
mod tests {

    /// Gate's C: the Sample's missing mask. No reading (ADC1 failed): every input, whatever the
    /// laws. A reading: none, the laws pending or in force (a law in force gives a value for every
    /// word).
    #[test]
    fn the_sample_marks_every_input_missing_only_without_a_reading() {
        use g7250_safety::limits::missing as m;
        let none = SensorCal::PENDING;
        let r = Raw { fwd: 900, rev: 800, pa_current: 100, pa_temp: 2000, supply: 3000 };
        assert_eq!(limits_input_cal(None, &none, 5, false).0.missing, m::ALL, "no reading, even with every law pending");
        assert_eq!(limits_input_cal(Some(&r), &none, 5, false).0.missing, 0, "a reading, every law pending");
        let with_fwd = SensorCal { fwd: Some(PowerLaw { c1_micro: 1, c2_micro: 1, n: 4095 }), ..SensorCal::PENDING };
        assert_eq!(limits_input_cal(Some(&r), &with_fwd, 5, false).0.missing, 0, "a reading, a law in force");
        assert_eq!(limits_input_cal(None, &with_fwd, 5, false).0.missing, m::ALL);
    }

    /// Gate 602 N2: the first live step after a stretch that was not live counts from the later of
    /// the previous step and the arm or key edge: an arm 1.5 ms after an idle step and the first
    /// limits step 3 ms after the arm counts 3 ms, not the idle 4.5 ms, and not nothing.
    #[test]
    fn the_first_live_gap_counts_from_the_arm_or_the_key() {
        let mut g = LimitsGap::new();
        g.step(10_000, false, 0);
        // The arm at 11_500, the first step live at 14_500.
        g.step(14_500, true, 11_500);
        assert_eq!(g.take(), 3_000, "from the arm");
        // An edge older than the previous step: from the previous step.
        let mut g = LimitsGap::new();
        g.step(20_000, false, 5_000);
        g.step(22_000, true, 5_000);
        assert_eq!(g.take(), 2_000, "from the previous step, later than the edge");
        // Before any step: nothing.
        let mut g = LimitsGap::new();
        g.step(30_000, true, 29_000);
        assert_eq!(g.take(), 0);
    }

    /// The limits-gap measure (gate on the net-task sections): armed or keyed gaps only, never
    /// across an idle stretch or from before the arm; the clock's wrap; the reset at the disarm
    /// and at each take (each load line its own period).
    #[test]
    fn the_limits_gap_counts_armed_or_keyed_gaps_only_and_restarts_at_each_line() {
        // The arm at 101_500 (on the board, before the step that sees it live).
        const EDGE: u32 = 101_500;
        let mut g = LimitsGap::new();
        // Unarmed: an idle sleep of 100 ms between steps is no gap.
        g.step(1_000, false, EDGE);
        g.step(101_000, false, EDGE);
        assert_eq!(g.take(), 0);
        // Armed from 101_500: the first live step starts the count, no gap from the idle one.
        g.step(101_500, true, EDGE);
        assert_eq!(g.take(), 0, "the first live step at the arm itself: no gap, none from before the arm");
        g.step(103_500, true, EDGE);
        g.step(105_100, true, EDGE);
        g.step(112_300, true, EDGE);
        assert_eq!(g.take(), 7_200, "the longest live gap");
        assert_eq!(g.take(), 0, "reset at the take: the next line's period starts empty");
        // The take does not forget the last step: the next gap counts from it.
        g.step(114_300, true, EDGE);
        assert_eq!(g.take(), 2_000);
        // The disarm: a step neither armed nor keyed ends the count; the next live step starts it.
        g.step(116_300, false, EDGE);
        // The re-arm at 189_000 (its edge): the first live step counts from it, not across the
        // unarmed stretch (gate 602 N2).
        g.step(190_000, true, 189_000);
        assert_eq!(g.take(), 1_000, "from the re-arm, no gap across the unarmed stretch");
        g.step(192_000, true, 189_000);
        assert_eq!(g.take(), 2_000);
        // The u32 us clock's wrap (71.6 min): the gap is the wrapping difference.
        let mut g = LimitsGap::new();
        g.step(u32::MAX - 999, true, EDGE);
        g.step(1_000, true, EDGE);
        assert_eq!(g.take(), 2_000, "across the wrap");
    }

    /// Gate's B: a conversion that fails once or twice is tried again and its word kept; only
    /// CONVERSION_TRIES failures in a row give none (the reading's failure); a first success
    /// makes no second try.
    #[test]
    fn a_conversion_is_tried_three_times_before_the_reading_fails() {
        use core::cell::Cell;
        assert_eq!(CONVERSION_TRIES, 3);
        for fails in 0..=4u32 {
            let n = Cell::new(0u32);
            let r = first_of(CONVERSION_TRIES, || {
                n.set(n.get() + 1);
                (n.get() > fails).then_some(0x0abc_u16)
            });
            if fails < CONVERSION_TRIES {
                assert_eq!(r, Some(0x0abc), "{fails} transient failures: the word kept");
                assert_eq!(n.get(), fails + 1, "tried until it ended, no further");
            } else {
                assert_eq!(r, None, "{fails} failures: the reading fails");
                assert_eq!(n.get(), CONVERSION_TRIES, "never more than the tries");
            }
        }
    }

    /// The bounded wait's last test (A): a clock jump between a failed test and the time check
    /// (an interrupt outlasting the bound) with the condition true meanwhile is a success, not a
    /// give-up; a condition still false after the bound is a give-up; a condition true at once
    /// costs one test and no clock read.
    #[test]
    fn a_bounded_wait_tests_once_more_after_its_bound_so_a_preemption_past_it_is_not_a_failure() {
        use core::cell::Cell;
        // The condition comes true while the clock jumps past the bound (one preemption).
        let clock = Cell::new(0u64);
        let tests = Cell::new(0u32);
        let ok = bounded_wait(
            || {
                // The first time check: the preemption happened between the test and here.
                clock.set(clock.get() + 750);
                clock.get()
            },
            200,
            || {
                tests.set(tests.get() + 1);
                // False at the first test, true from the second (it ended during the preemption).
                tests.get() >= 2
            },
        );
        assert!(ok, "ended during the preemption: not a failure");
        assert_eq!(tests.get(), 2, "the test before the time check and the one after the bound");
        // Never true: a give-up after the bound, with the last test made.
        let tests = Cell::new(0u32);
        let t = Cell::new(0u64);
        assert!(!bounded_wait(|| { t.set(t.get() + 1); t.get() }, 200, || { tests.set(tests.get() + 1); false }));
        assert_eq!(tests.get(), 202, "a test per clock read up to the bound, and the last one");
        // True at once: no clock read.
        let reads = Cell::new(0u32);
        assert!(bounded_wait(|| { reads.set(reads.get() + 1); 0 }, 200, || true));
        assert_eq!(reads.get(), 0);
        // True only at the bound's last test.
        let t = Cell::new(0u64);
        assert!(bounded_wait(|| { t.set(t.get() + 100); t.get() }, 200, || t.get() > 200));
    }
    use super::*;

    const R: Raw = Raw { fwd: 0x0123, rev: 0x0456, pa_current: 0x0789, pa_temp: 0x0abc, supply: 0x0def };

    #[test]
    fn the_limits_sample_carries_the_raw_words_in_the_plausibility_rows_order_0137() {
        let (s, _) = limits_input(Some(&R), None, None, None, 7);
        assert_eq!(s.raw, Some([R.fwd, R.rev, R.pa_temp, R.supply, R.pa_current]), "fwd, rev, PA temperature, supply, current");
        assert_eq!(limits_input(None, None, None, None, 7).0.raw, None, "no reading: no words");
    }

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
    fn get_sensors_raw_gives_the_five_sensors_of_his_85_with_their_read_time_and_none_without_a_reading_0098() {
        use g7250_proto::mgmt::payload::{SensorRaw, decode_sensors_raw, sensor_kind as k};
        let mut out = [0u8; 64];
        // No reading yet: no entry, only the reply's uptime and a count of 0 (0098 point 3).
        let n = sensors_raw(None, 0, 1234, &mut out);
        assert_eq!(&out[..n], &[0, 0, 0x04, 0xD2, 0]);
        // A reading at 1000 ms, the reply at 1234 ms: forward, reflected, PA temperature index
        // 0, supply voltage, PA current, each with the raw word as read (not cut to N) and the
        // reading's time (0098 point 2).
        let w = Raw { fwd: 0xffff, ..R };
        let n = sensors_raw(Some(&w), 1000, 1234, &mut out);
        assert_eq!(n, 5 + 5 * 8);
        let (up, e) = decode_sensors_raw(&out[..n]).unwrap();
        assert_eq!(up, 1234);
        let at = |kind, raw| SensorRaw { kind, index: 0, raw, read_ms: 1000 };
        assert_eq!(
            e.collect::<std::vec::Vec<_>>(),
            [at(k::FWD_POWER, 0xffff), at(k::REV_POWER, R.rev), at(k::PA_TEMP, R.pa_temp), at(k::SUPPLY_V, R.supply), at(k::PA_CURRENT, R.pa_current)]
        );
        // Too short for the reply: nothing.
        assert_eq!(sensors_raw(Some(&w), 1000, 1234, &mut out[..44]), 0);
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
        for (n, &v) in b[..60].iter().enumerate() {
            if !filled.contains(&n) {
                assert_eq!(v, 0, "byte {n}");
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
    fn status_every_50_ms_from_the_session_start_b9_4_t_b6_26() {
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
        // Keyed from exactly 1 ms after the last packet: it goes at once (boundary mutation,
        // m4-plan H1; the last packet plus the period in force).
        let mut c = StatusClock::default();
        c.start(0);
        let v = sends(&mut c, 0, 104, 1, |t| t >= 101, |_| [0, 0]);
        assert_eq!(v, [0, 50, 100, 101, 102, 103]);
    }

    #[test]
    fn a_late_tick_does_not_push_later_status_packets_back_t_b9_01() {
        // The tick of every due time is missed: each packet goes 1 ms late, at the next tick.
        // The next one is due 50 ms after the due time, not after the late tick, so the
        // lateness does not add up (before: 0, 51, 102, ...).
        let mut c = StatusClock::default();
        c.start(0);
        let mut v = std::vec::Vec::new();
        for t in 0..10_000u64 {
            if (t == 0 || t % 50 != 0) && c.due(t, false, [0, 0]) {
                v.push(t);
            }
        }
        assert_eq!(v.len(), 200);
        assert_eq!(v[..4], [0, 51, 101, 151]);
        assert!(v.windows(2).all(|w| w[1] - w[0] <= STATUS_PERIOD_MS + 1), "{v:?}");
        assert!(v[1..].iter().enumerate().all(|(i, &t)| t == (i as u64 + 1) * 50 + 1), "{v:?}");
        // Late by a whole period or more (no tick from 50 to 150): one packet, then 50 ms from
        // it, no burst to catch up. Late by exactly one period (no tick from 50 to 99) is the
        // boundary: the packet at 100 is the one due then, the next goes at 150, not at 101.
        for (gap_end, want) in [(150u64, &[0u64, 151, 201][..]), (149, &[0, 150, 200]), (99, &[0, 100, 150, 200])] {
            let mut c = StatusClock::default();
            c.start(0);
            let v: std::vec::Vec<u64> = (0..210u64).filter(|&t| !(50..=gap_end).contains(&t) && c.due(t, false, [0, 0])).collect();
            assert_eq!(v, want, "no tick from 50 to {gap_end}");
        }
    }

    #[test]
    fn keyed_status_holds_0139_while_no_check_is_more_than_a_period_late_t_b9_01() {
        // T-B9-01 (0139): keyed, no gap over 2 ms and every 100 gaps within 99 to 101 ms. Both
        // hold while no status check comes more than a period (1 ms) after a due time: here a
        // stretch of a pass with no check, 0.8 ms, once in ten periods, and checks otherwise every
        // 100 us. The net task checks the status at every check of 1027 (net.rs read_1027), so
        // its stretches without a check stay that short. A packet later than a period cannot
        // keep the 100-gap sum within 101 ms in every window, whatever the schedule does after it
        // (the window ending at the late packet spans 99 periods and the late gap).
        let mut c = StatusClock::default();
        c.start(0);
        let mut sent = std::vec::Vec::new();
        let mut t = 0u64;
        while t < 2_000_000 {
            let in_hole = (t % 10_000) < 800 && t >= 10_000;
            if !in_hole && c.due_us(t, true, [0, 0]) {
                sent.push(t);
            }
            t += 100;
        }
        let gaps: std::vec::Vec<u64> = sent.windows(2).map(|w| w[1] - w[0]).collect();
        assert_eq!(gaps.iter().max().copied(), Some(1_800), "the longest gap: a period and the stretch");
        assert!(gaps.iter().all(|&g| g >= STATUS_MIN_GAP_US), "never closer than the minimum gap");
        for w in gaps.windows(100) {
            let sum: u64 = w.iter().sum();
            assert!((99_000..=101_000).contains(&sum), "a 100-gap sum of {sum} us");
        }
    }

    #[test]
    fn unkeyed_status_packets_hold_50_ms_when_the_net_task_wakes_at_next_due_us_t_b9_01() {
        // emu ek23 on b95e09d2: unkeyed, a gap of 51.013 ms against T-B9-01's 51.002 ms. The net
        // task woke only at its 2 ms tick (the ms of the pass plus 2), so a packet waited up to
        // 2 ms past its due time. p2.status_due_us now gives the 50 ms due time unkeyed too; the
        // rig wakes at the earlier of the tick and next_due_us, plus 0 to 40 µs, each pass 150 µs
        // but one of 1 ms at 20 ms (away from any due time), which moves the tick's phase by a ms.
        let run = |status_wake: bool| {
            let mut c = StatusClock::default();
            c.start(0);
            let mut now = 0u64;
            let mut sent = std::vec::Vec::new();
            let mut k = 0u64;
            while now < 2_000_000 {
                if c.due_us(now, false, [0, 0]) {
                    sent.push(now);
                }
                now += if (20_000..21_000).contains(&now) { 1_000 } else { 150 };
                let tick = (now / 1_000 + 2) * 1_000;
                let wake = if status_wake { tick.min(c.next_due_us(false)) } else { tick };
                k += 1;
                now = now.max(wake) + (k * 7_919) % 41;
            }
            sent
        };
        let gaps = |s: &[u64]| s.windows(2).map(|w| w[1] - w[0]).max().unwrap();
        let sent = run(true);
        assert!(sent.len() >= 40, "{} packets in 2 s", sent.len());
        assert!(gaps(&sent) <= 50_000 + 40, "the largest gap {} µs", gaps(&sent));
        let tick_only = run(false);
        assert!(gaps(&tick_only) > 51_002, "the control: woken by the tick alone, {} µs", gaps(&tick_only));
    }

    #[test]
    fn keyed_status_packets_hold_1_ms_through_a_pass_reading_two_full_duc_iq_datagrams_t_b9_01() {
        // emu on 1aa884f7 (PTT, the host's DUC I&Q stream): mean gap 1.16 ms, the pass reading two
        // DUC I&Q datagrams (about 0.75 ms each over SPI) and the status packet sent only by the
        // tick at the pass's end. The net task checks the clock before every entry of P2_PASS
        // (p2.status_keyed; forbidden.rs pins it) and at the tick. The rig: every pass with two
        // full DUC I&Q datagrams and one High Priority datagram at each check of 1027, a datagram
        // costing its SPI bytes at 0.75 ms per RX_BUF plus 20 µs, the tick 100 µs. Over 1 s
        // keyed: the mean gap 1 ms, every gap from half a ms to under 2 ms. Checked only at the
        // tick, as before, the same rig loses time (the test's own control). What the rig leaves
        // out (fw-m2's R1): the DDC-specific, DUC-specific and register entries cost 0, a High
        // Priority entry one datagram (HP_DUC_PER_PASS is 2), handling a datagram (the FIFO,
        // register_packet) 0, and the pass's top is in the tick's 100 µs. The bound it shows is
        // one entry's reads between two checks; "under 2 ms" holds for this pass only, and a
        // long entry (a register packet with a store write) can still stretch one gap.
        use crate::session::{P2_PASS, P2Socket, RX_BUF};
        let cost = |s: P2Socket| (s.spi_bytes() as u64 * 750).div_ceil(RX_BUF as u64) + 20;
        let run = |between: bool| {
            let mut c = StatusClock::default();
            c.start(0);
            let mut now = 0u64;
            let mut sent = std::vec::Vec::new();
            let mut check = |c: &mut StatusClock, now: u64| {
                if c.due_us(now, true, [0, 0]) {
                    sent.push(now);
                }
            };
            while now < 1_000_000 {
                for (s, _) in P2_PASS {
                    if between {
                        check(&mut c, now);
                    }
                    now += match s {
                        P2Socket::DucIq | P2Socket::HighPriority => cost(s),
                        _ => 0,
                    };
                }
                check(&mut c, now);
                now += 100;
            }
            sent
        };
        let sent = run(true);
        let gaps: std::vec::Vec<u64> = sent.windows(2).map(|w| w[1] - w[0]).collect();
        let span = sent[sent.len() - 1] - sent[0];
        assert!(span.abs_diff(1_000 * gaps.len() as u64) < 1_000, "mean gap 1 ms: {} packets in {span} µs", sent.len());
        assert!(gaps.iter().all(|g| (STATUS_MIN_GAP_US..2_000).contains(g)), "gaps {:?}", gaps.iter().max());
        let tick_only = run(false);
        let span = tick_only[tick_only.len() - 1] - tick_only[0];
        assert!(span > 1_100 * (tick_only.len() as u64 - 1), "the control: checked only at the tick, the mean is over 1.1 ms");
    }

    #[test]
    fn keyed_status_packets_hold_1_ms_when_the_net_task_wakes_at_next_due_us_b9_4() {
        // emu on 736638d5: keyed gaps up to 3.264 ms, the net task waking every 2 ms and the clock
        // in whole ms. Here the task wakes at next_due_us plus a wake latency of 0 to 40 µs, one
        // wake 300 µs late: each packet goes within its due ms, a late one moves none after it,
        // and no two go less than half a ms apart.
        let mut c = StatusClock::default();
        c.start(5);
        let mut sent = std::vec::Vec::new();
        for k in 0..2_000u64 {
            let due = c.next_due_us(true);
            let mut probe = c;
            assert!(!probe.due_us(due - 1, true, [0, 0]), "not 1 µs before next_due_us ({k})");
            let late = if k == 700 { 300 } else { (k * 7919) % 41 };
            assert!(c.due_us(due + late, true, [0, 0]), "a packet at next_due_us + {late} ({k})");
            sent.push(due + late);
        }
        for (k, &t) in sent.iter().enumerate() {
            let on_time = 5_000 + k as u64 * 1_000;
            assert!((on_time..=on_time + 300).contains(&t), "packet {k} at {t}, due {on_time}");
        }
        for w in sent.windows(2) {
            let gap = w[1] - w[0];
            assert!((STATUS_MIN_GAP_US..=1_000 + 300).contains(&gap), "gap {gap}");
        }
        let over = sent.windows(2).filter(|w| w[1] - w[0] > 1_040).count();
        assert_eq!(over, 1, "only the gap into the one late wake is over 1 ms plus the latency");
        // Unkeyed, next_due_us is the 50 ms schedule; an input change still waits a whole ms.
        let mut c = StatusClock::default();
        c.start(0);
        assert!(c.due_us(0, false, [0, 0]));
        assert_eq!(c.next_due_us(false), 50_000);
        assert!(!c.due_us(999, false, [1, 0]), "an input change within the ms waits");
        assert!(c.due_us(1_000, false, [1, 0]));
        // A packet 900 µs late keyed: the next is due on the schedule's ms but half a ms after
        // it at the least, then the schedule again.
        let mut c = StatusClock::default();
        c.start(0);
        assert!(c.due_us(0, true, [0, 0]));
        assert!(c.due_us(1_900, true, [0, 0]));
        assert_eq!(c.next_due_us(true), 2_400);
        assert!(!c.due_us(2_399, true, [0, 0]));
        assert!(c.due_us(2_400, true, [0, 0]));
        assert_eq!(c.next_due_us(true), 3_000);
    }

    /// The square root as it was (Newton from `v`, u128): the reference swr_x1000 must match.
    fn isqrt_ref(v: u128) -> u128 {
        if v < 2 {
            return v;
        }
        let mut x = v;
        let mut y = x.div_ceil(2);
        while y < x {
            x = y;
            y = (x + v / x) / 2;
        }
        x
    }

    fn swr_ref(f: u32, r: u32) -> u32 {
        if f == 0 || r >= f {
            return u32::MAX;
        }
        let g = isqrt_ref(r as u128 * 1_000_000_000 * 1_000_000_000 / f as u128);
        let (num, den) = (1000 * (1_000_000_000 + g), 1_000_000_000 - g);
        ((num + den / 2) / den).min(u32::MAX as u128) as u32
    }

    #[test]
    fn swr_x1000_with_the_u64_square_root_is_the_u128_newton_s_0152_a() {
        // Γ² in 10⁻¹⁸ stays below 10¹⁸ < 2⁶⁴ for every r < f, the largest at r = f - 1.
        assert!((u32::MAX as u128 - 1) * 1_000_000_000 * 1_000_000_000 / u32::MAX as u128 <= u64::MAX as u128);
        let mut pairs = std::vec::Vec::new();
        for f in [1u32, 2, 3, 10, 999, 1000, 1001, 25_000, 100_000, 125_000, 1 << 31, u32::MAX] {
            for r in [0u32, 1, 2, 5, 99, 500, 24_999, 99_999, f / 4, f / 2, f.saturating_sub(1), f] {
                pairs.push((f, r));
            }
        }
        let mut x = 0x9e37_79b9_7f4a_7c15u64;
        for _ in 0..50_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let f = (x >> 32) as u32;
            pairs.push((f, (x as u32) % f.max(1)));
            pairs.push(((x >> 40) as u32 + 1, (x >> 52) as u32));
        }
        for (f, r) in pairs {
            assert_eq!(swr_x1000(f, r), swr_ref(f, r), "{f} {r}");
        }
        // The floor at the squares' edges (Γ² of k² - 1, k² and k² + 1 in 10⁻¹⁸).
        for k in [1u64, 2, 3, 999_999, 1_000_000, 999_999_999] {
            for v in [k * k - 1, k * k, k * k + 1] {
                assert_eq!(v.isqrt() as u128, isqrt_ref(v as u128), "{v}");
            }
        }
    }

    #[test]
    fn limits_input_cal_s_sample_is_the_same_with_or_without_the_registers_0152_a() {
        let cal = SensorCal::default();
        for raw in [None, Some(R)] {
            let (with, regs) = limits_input_cal(raw.as_ref(), &cal, 7, true);
            let (without, none) = limits_input_cal(raw.as_ref(), &cal, 7, false);
            assert_eq!(with, without);
            assert_eq!(none, Registers::default());
            if raw.is_none() {
                assert_eq!(regs, Registers::default());
            }
        }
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
                assert!(last.is_none_or(|l| t > l), "{t} after {last:?}");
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
        // No law (no reading converted): every register 0 and invalid.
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
        const { assert!(pending::SENSOR_READ_MS <= 10, "B9.4: fast registers every 10 ms") };
    }

    /// Test constants (not measured values): a power law with full scale at 100 W, linear supply
    /// and current laws, a 3-point NTC table.
    fn test_cal() -> SensorCal {
        // W = (x / N × c1)² / c2: c1 = 10, c2 = 1 gives 100 W at full scale.
        let p = PowerLaw { c1_micro: 10_000_000, c2_micro: 1_000_000, n: 4095 };
        let mut pts = [(0u16, 0i32); TABLE_MAX];
        pts[..3].copy_from_slice(&[(500, 120_000), (2000, 60_000), (3500, 0)]);
        SensorCal {
            fwd: Some(p),
            rev: Some(p),
            pa_temp: Some(SenLaw::Table(Table { points: pts, n: 3 })),
            supply_mv: Some(Linear { num: 20_000, den: 4095, offset: 0 }),
            // 30 A at full scale: 30 000 / 4095 mA per count, in 10⁻⁶ mA.
            pa_current_ma: Some(SenLaw::Linear { offset: -100, scale: 7_326_008 }),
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

    /// The formula as it was inlined, restated, against the out-of-line PowerLaw::mw over every
    /// 12-bit word and the extremes of the constants (openg7250's condition on the out-of-line mw).
    #[test]
    fn powerlaw_mw_out_of_line_gives_the_inlined_formula_s_result() {
        fn inlined(c1: u32, c2: u32, n: u16, x: u16) -> Option<u32> {
            if c2 == 0 || n == 0 {
                return None;
            }
            let n = n as u128;
            Some(((x as u128 * x as u128 * c1 as u128 * c1 as u128) / (n * n * 1000 * c2 as u128)).min(u32::MAX as u128) as u32)
        }
        let mut laws = std::vec::Vec::from([(10_000_000u32, 1_000_000u32, 4095u16), (1, 1, 1), (u32::MAX, 1, 1), (u32::MAX, u32::MAX, u16::MAX), (20_000_000, 7, 4095), (3, 0, 4095), (3, 5, 0), (1, u32::MAX, u16::MAX), (u32::MAX, 1, u16::MAX), (65_536, 4_294_967, 4095)]);
        // 0152 (a) T4: the 32-step quotient against the division over random laws too.
        let mut r = 0x6a09_e667_f3bc_c909u64;
        for _ in 0..60 {
            r ^= r << 13;
            r ^= r >> 7;
            r ^= r << 17;
            laws.push(((r as u32) >> (r % 32), ((r >> 32) as u32) >> ((r >> 8) % 32), ((r >> 16) as u16).max(1)));
        }
        for (c1, c2, n) in laws {
            let p = PowerLaw { c1_micro: c1, c2_micro: c2, n };
            for x in (0..=4095u16).chain([4096, 32_768, u16::MAX]) {
                assert_eq!(p.mw(x), inlined(c1, c2, n, x), "c1 {c1} c2 {c2} n {n} x {x}");
            }
        }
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
        let mut pts = [(0u16, 0i32); TABLE_MAX];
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

    /// A P-SEN-6 entry as 0102 point 4 encodes it.
    fn p_sen_6_bytes() -> std::vec::Vec<u8> {
        // Two sensors (Table P-4's count).
        let mut v = std::vec![2u8];
        // PA temperature 0: a table of 3 points (raw rising), m°C.
        v.extend_from_slice(&[2, 0, 1, 3]);
        for (raw, val) in [(500u16, 120_000i32), (2000, 60_000), (3500, 0)] {
            v.extend_from_slice(&raw.to_be_bytes());
            v.extend_from_slice(&val.to_be_bytes());
        }
        // PA current: linear, -100 mA offset, 7.326008 mA per count.
        v.extend_from_slice(&[5, 0, 0]);
        v.extend_from_slice(&(-100i32).to_be_bytes());
        v.extend_from_slice(&7_326_008i32.to_be_bytes());
        v
    }

    #[test]
    fn p_sen_6_converts_the_pa_temperature_and_current_words_0102() {
        // A simulated P-SEN-6: a raw temperature word gives the expected m°C in TLM_PA_TEMP and
        // the sensor's bit in SENSOR_VALID; so does the current.
        let p = decode_p_sen_6(&p_sen_6_bytes()).unwrap();
        assert!(p.pa_temp[1].is_none() && p.supply_current.is_none());
        let cal = SensorCal::PENDING.with_p_sen_6(Some(&p));
        let r = Registers::from_reading(Some(&Raw { pa_temp: 1250, pa_current: 4095, ..R }), Some(&cal));
        assert_eq!(r.pa_temp, 90_000);
        assert_eq!(r.pa_current, 29_900, "-100 + 4095 x 7.326008");
        assert_eq!(r.sensor_valid, valid::PA_TEMP | valid::PA_CURRENT);
        // Pending (this build): both invalid, the registers 0.
        assert!(P_SEN_6.is_none());
        let r = Registers::from_reading(Some(&R), Some(&SensorCal::PENDING.with_p_sen_6(P_SEN_6.as_ref())));
        assert_eq!((r.pa_temp, r.sensor_valid), (0, 0));
    }

    #[test]
    fn p_sen_6_refuses_what_does_not_decode_table_p4() {
        let ok = p_sen_6_bytes();
        assert!(decode_p_sen_6(&ok).is_ok());
        assert!(decode_p_sen_6(&ok[..ok.len() - 1]).is_err(), "cut");
        assert!(decode_p_sen_6(&[]).is_err(), "empty");
        assert!(decode_p_sen_6(&[1]).is_err(), "a count with no sensor");
        // A table's raw points strictly rising: two at the same raw word refused (boundary
        // mutation, m4-plan H1). The second point's raw word (bytes 11-12) set to the first's.
        let mut same = ok.clone();
        same[11..13].copy_from_slice(&500u16.to_be_bytes());
        assert!(decode_p_sen_6(&same).is_err(), "raw words not rising");
        // The count: at least 1, and exactly the sensors that follow.
        let lin = |k: u8, i: u8, scale: i32| { let mut v = std::vec![k, i, 0, 0, 0, 0, 0]; v.extend_from_slice(&scale.to_be_bytes()); v };
        let with = |n: u8, parts: &[std::vec::Vec<u8>]| { let mut v = std::vec![n]; for p in parts { v.extend_from_slice(p); } v };
        assert!(decode_p_sen_6(&with(1, &[lin(5, 0, 1)])).is_ok());
        assert!(decode_p_sen_6(&with(0, &[lin(5, 0, 1)])).is_err(), "count 0");
        assert!(decode_p_sen_6(&with(2, &[lin(5, 0, 1)])).is_err(), "count above the sensors given");
        assert!(decode_p_sen_6(&with(1, &[lin(5, 0, 1), lin(4, 0, 1)])).is_err(), "bytes after the last sensor");
        assert!(decode_p_sen_6(&with(2, &[lin(5, 0, 1), lin(5, 0, 1)])).is_err(), "a sensor given twice");
        // Every kind and index Table P-4 lists, once each: six sensors.
        let all = with(6, &[lin(2, 0, 1), lin(2, 1, 1), lin(2, 2, 1), lin(2, 3, 1), lin(4, 0, 1), lin(5, 0, 1)]);
        assert!(decode_p_sen_6(&all).is_ok());
        assert!(decode_p_sen_6(&with(1, &[lin(0, 0, 1)])).is_err(), "kind 0 is no P-SEN-6 sensor");
        assert!(decode_p_sen_6(&with(1, &[lin(2, 4, 1)])).is_err(), "temperature index 4");
        assert!(decode_p_sen_6(&with(1, &[lin(5, 1, 1)])).is_err(), "PA current index 1");
        let mut law2 = lin(5, 0, 1);
        law2[2] = 2;
        assert!(decode_p_sen_6(&with(1, &[law2])).is_err(), "law 2");
        assert!(decode_p_sen_6(&with(1, &[lin(5, 0, 0)])).is_err(), "a linear law with scale 0 (fw review L5)");
        // A table: 2 to 32 points, raw increasing.
        let table = |n: u8, rising: bool| {
            let mut v = std::vec![2u8, 0, 1, n];
            for k in 0..n as u16 {
                let raw = if rising { 100 + k * 100 } else { 5000 - k * 100 };
                v.extend_from_slice(&raw.to_be_bytes());
                v.extend_from_slice(&(k as i32 * -1000).to_be_bytes());
            }
            v
        };
        for n in [2u8, 8, 9, 32] {
            let p = decode_p_sen_6(&with(1, &[table(n, true)])).unwrap();
            assert!(matches!(p.pa_temp[0], Some(SenLaw::Table(t)) if t.n == n as usize), "{n} points");
        }
        for n in [0u8, 1, 33] {
            assert!(decode_p_sen_6(&with(1, &[table(n, true)])).is_err(), "{n} points");
        }
        assert!(decode_p_sen_6(&with(1, &[table(3, false)])).is_err(), "raw not rising");
        let p = decode_p_sen_6(&with(1, &[table(32, true)])).unwrap();
        assert_eq!(p.pa_temp[0].unwrap().eval(3250), Some(-31_500), "the end segment goes on past the last point");
    }

    #[test]
    fn the_snapshot_comes_every_1_s_and_the_fast_registers_every_10_ms_only_while_transmitting_b9_4() {
        // B9.4 (PLAN 22): a periodic snapshot of all telemetry registers every 1 s; fast
        // registers every 10 ms while transmitting, otherwise with the snapshot; the periods
        // record field tlm_rates states (record.rs: 1000, 10, 1).
        let mut c = TlmClock::new();
        assert_eq!(c.due(5_000, false), None, "no session: nothing");
        c.start(10_000);
        let pushes = |c: &mut TlmClock, from: u64, to: u64, tx: bool| (from..=to).filter_map(|t| c.due(t, tx).map(|p| (t, p))).collect::<std::vec::Vec<_>>();
        // Not transmitting: one snapshot a second, nothing else.
        assert_eq!(pushes(&mut c, 10_000, 12_000, false), [(11_000, TlmPush::Snapshot), (12_000, TlmPush::Snapshot)]);
        // Transmitting from 12 001: the snapshot at 12 000 carried the fast registers, so the
        // first fast push is 10 ms after it, then every 10 ms; a snapshot restarts the period.
        let p = pushes(&mut c, 12_001, 13_000, true);
        assert_eq!(&p[..3], &[(12_010, TlmPush::Fast), (12_020, TlmPush::Fast), (12_030, TlmPush::Fast)]);
        assert_eq!(p.iter().filter(|e| e.1 == TlmPush::Snapshot).count(), 1);
        assert_eq!(p.iter().find(|e| e.1 == TlmPush::Snapshot).map(|e| e.0), Some(13_000));
        assert!(p.windows(2).all(|w| w[1].0 - w[0].0 <= FAST_MS), "never more than 10 ms apart while transmitting");
        assert_eq!(c.due(13_009, true), None, "the snapshot at 13 000 counts as the fast push");
        assert_eq!(c.due(13_010, true), Some(TlmPush::Fast));
        // Stopped: nothing until the next start.
        c.stop();
        assert_eq!(c.due(20_000, true), None);
    }

    #[test]
    fn transmitting_from_the_key_gives_the_first_fast_push_at_the_key_through_a_20_ms_key_sequence_0140() {
        // 0140 point 3 (T-B9-05): the first fast-register push within 15 ms of the key, every gap
        // at most 15 ms. The board gives `transmitting` from the key (keyed or a key under way,
        // KeyPath::keyed_or_keying); keyed only at the sequence's end, 20 ms on, the first push
        // came 20.418 ms after the key (emu ek27 on 5e330be9).
        let mut c = TlmClock::new();
        c.start(0);
        let key = 400u64;
        let sequence_end = key + 20;
        let pushes = |c: &mut TlmClock, keyed_or_keying: &dyn Fn(u64) -> bool| (key - 1..key + 100).filter_map(|t| c.due(t, keyed_or_keying(t)).map(|_| t)).collect::<std::vec::Vec<_>>();
        let from_the_key = pushes(&mut c, &|t| t >= key);
        assert_eq!(from_the_key[0], key, "at the key");
        assert!(from_the_key.windows(2).all(|w| w[1] - w[0] <= 15), "{from_the_key:?}");
        // The keyed state alone: the first push only at the sequence's end, over the bound.
        let mut c = TlmClock::new();
        c.start(0);
        let keyed_only = pushes(&mut c, &|t| t >= sequence_end);
        assert!(keyed_only[0] - key > 15, "{keyed_only:?}");
    }

    #[test]
    fn a_step_exactly_one_period_late_counts_the_next_period_from_now() {
        // Boundary mutation, m4-plan H1: late by exactly the period, the next push is a period
        // after this one, not due again at once.
        let mut c = TlmClock::new();
        c.start(0);
        assert_eq!(c.due(2_000, false), Some(TlmPush::Snapshot), "due at 1 000, exactly 1 s late");
        assert_eq!(c.due(2_001, false), None);
        assert_eq!(c.due(2_999, false), None);
        assert_eq!(c.due(3_000, false), Some(TlmPush::Snapshot));
        // Fast pushes: the first at once, then one exactly 10 ms late.
        let mut c = TlmClock::new();
        c.start(0);
        assert_eq!(c.due(0, true), Some(TlmPush::Fast));
        assert_eq!(c.due(20, true), Some(TlmPush::Fast), "due at 10, exactly 10 ms late");
        assert_eq!(c.due(21, true), None);
        assert_eq!(c.due(29, true), None);
        assert_eq!(c.due(30, true), Some(TlmPush::Fast));
    }

    #[test]
    fn a_late_step_sends_one_push_and_the_period_restarts_from_it() {
        let mut c = TlmClock::new();
        c.start(0);
        assert_eq!(c.due(3_500, false), Some(TlmPush::Snapshot), "one snapshot for the three missed");
        assert_eq!(c.due(3_600, false), None);
        assert_eq!(c.due(4_499, false), None);
        assert_eq!(c.due(4_500, false), Some(TlmPush::Snapshot));
        // Fast: 10 ms after the snapshot; a 35 ms stall then gives one push, and 10 ms from it.
        assert_eq!(c.due(4_501, true), None);
        assert_eq!(c.due(4_510, true), Some(TlmPush::Fast));
        assert_eq!(c.due(4_555, true), Some(TlmPush::Fast));
        assert_eq!(c.due(4_564, true), None);
        assert_eq!(c.due(4_565, true), Some(TlmPush::Fast));
        // A transmission that starts away from a snapshot gets its first fast push at once.
        assert_eq!(c.due(4_700, false), None);
        assert_eq!(c.due(4_701, true), Some(TlmPush::Fast));
    }

    #[test]
    fn the_snapshot_holds_every_present_telemetry_register_and_sensor_valid_and_fast_ones_are_present() {
        use crate::regmap::addr::*;
        assert_eq!(SNAPSHOT, [TLM_PA_TEMP0, TLM_PA_CURRENT, TLM_SWR, SENSOR_VALID]);
        assert!(FAST.iter().all(|a| present(*a)), "an absent register is never pushed (T-B9-06)");
        assert!(!SNAPSHOT.contains(&TLM_SUPPLY_CURRENT) && !SNAPSHOT.contains(&(TLM_PA_TEMP0 + 1)));
        // The periods are those of record field tlm_rates.
        let r = crate::record::build(&crate::record::Params { fw_version: 0, tx_implemented: false, tx_calibrated: false, rate_384: false, rx_rates: None });
        assert_eq!(r[0xBC], ((SNAPSHOT_MS as u32) << 16) | ((FAST_MS as u32) << 8) | 1);
    }

    /// 0152 (b1) (B9.4, spec 81711261; T-B9-01's 2 ms case and the change while keyed): while
    /// transmitting beside a DUC stream the periodic packets come every 2 ms, judged by B9.4's
    /// tolerance with *T* = 2 ms (100 gaps sum to 200 ms within 1 %, no gap over 3 ms); at the
    /// stream's start *T* changes from the first packet after it, at its end the 1 ms rules hold
    /// at once from the last packet; the gap across either change is at most 3 ms. Immediate sends
    /// on an input change stay at most one per 1 ms; unkeyed the flag changes nothing.
    #[test]
    fn beside_a_duc_stream_the_keyed_period_is_2_ms_and_changes_at_the_next_packet_0152_b1() {
        assert_eq!((STATUS_FAST_MS, STATUS_BESIDE_DUC_MS, STATUS_PERIOD_MS), (1, 2, 50));
        // Keyed, 1 ms, then a DUC stream starts at 20.3 ms and ends at 520.7 ms; the loop asks
        // every 50 µs with a latency of up to 300 µs, as on the board.
        let mut c = StatusClock::default();
        c.start(0);
        let (start, end) = (20_300u64, 520_700u64);
        let mut sent = std::vec::Vec::new();
        let mut t = 0u64;
        while t < 700_000 {
            c.set_beside_duc((start..end).contains(&t));
            if c.due_us(t, true, [0, 0]) {
                sent.push(t);
            }
            t += 50 + (t / 50 * 7919) % 7 * 40;
        }
        let gaps = |from: u64, to: u64| sent.windows(2).filter(|w| w[0] >= from && w[1] <= to).map(|w| w[1] - w[0]).collect::<std::vec::Vec<_>>();
        // Before: 1 ms, every gap at most 2 ms.
        let before = gaps(0, start);
        assert!(before.iter().all(|&g| g <= 2_000) && before.len() >= 18, "{before:?}");
        // Beside: from the first packet after the start, 2 ms; 100 consecutive gaps sum to
        // 200 ms within 1 %, none over 3 ms, none under 1 ms (half the period).
        let first = *sent.iter().find(|&&s| s >= start).unwrap();
        let beside = gaps(first, end);
        assert!(beside.len() >= 240, "{}", beside.len());
        for w in beside.windows(100) {
            let sum: u64 = w.iter().sum();
            assert!((198_000..=202_000).contains(&sum), "100 gaps sum to {sum}");
        }
        assert!(beside.iter().all(|&g| (1_000..=3_000).contains(&g)), "{:?}", (beside.iter().min(), beside.iter().max()));
        // After the end: 1 ms again from the last packet, each gap at most 2 ms; across each
        // change at most 3 ms.
        let after = gaps(end, 700_000);
        assert!(after.iter().all(|&g| g <= 2_000) && after.len() >= 170, "{after:?}");
        for at in [start, end] {
            let i = sent.iter().position(|&s| s >= at).unwrap();
            assert!(sent[i] - sent[i - 1] <= 3_000, "the gap across {at}: {}", sent[i] - sent[i - 1]);
        }
        // An input change beside a DUC stream: at once, at most one per 1 ms.
        let mut c = StatusClock::default();
        c.set_beside_duc(true);
        c.start(0);
        assert!(c.due_us(0, true, [0, 0]));
        assert!(!c.due_us(999, true, [1, 0]), "an input change within the ms waits");
        assert!(c.due_us(1_000, true, [1, 0]), "then goes, 1 ms after the last");
        assert!(!c.due_us(1_999, true, [1, 0]), "no change, no packet before the 2 ms period");
        assert_eq!(c.next_due_us(true), 3_000, "the period counts from the input change's packet");
        // Unkeyed the flag changes nothing: 50 ms, and the 1 ms input spacing.
        let mut c = StatusClock::default();
        c.set_beside_duc(true);
        c.start(0);
        assert!(c.due_us(0, false, [0, 0]));
        assert_eq!(c.next_due_us(false), 50_000);
        assert!(!c.due_us(49_999, false, [0, 0]) && c.due_us(50_000, false, [0, 0]));
    }
}
