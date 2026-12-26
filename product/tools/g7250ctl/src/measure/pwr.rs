// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The drive sweep (Annex P: P-PWR-2, and the TX calibration steps of spec
//! analysis/measurement-protocols.md 2.3, 2.4-cw, 2.5 and 6.2): a grid of TX frequencies and
//! drive levels into a dummy load. At each step the tool sets DUC0 and the drive, and either
//! captures the sensors without a key (dry run) or, with a `KeyPermit`, keys a CW carrier for
//! the step only and captures the sensors while keyed. PTT is set only while a step lasts: it
//! is clear while the operator reads the wattmeter and types the reading.
//!
//! The sweep stops on any fault (`SAFETY_STATE`, `FAULT_CODE`, a limit trip, a key the radio
//! ended itself, the arm lost, or SWR above 2 into 50 ohm on the operator's meter). On a
//! frequency it stops at the band limit (the record's `tx_band` maximum, or the session power
//! limit if lower) or when the radio limits: the higher drives of that frequency are skipped.
//! One CSV row per step, in the columns `measure sen1-file` takes; the values are decided
//! offline.

use std::io::{self, Write};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::capture::{self, Capture, Stats};
use super::psen1::POWER_COLUMNS;
use crate::p2::regs;
use crate::p2::packets::Signal;
use crate::p2::session::{Carrier, Incoming, KeyPermit, Session};

/// A TX range of the capability record (`tx_band`, B4.8): start and stop in Hz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    pub start_hz: u64,
    pub stop_hz: u64,
    /// Maximum power SSB/CW/FM, `tx_band` register 3 bits \[31:16\] in 0.1 W, as mW (0 at
    /// 50 MHz until P-PWR-2, 0079).
    pub max_mw: u32,
}

/// `tx_band[0..tx_band_count]` from the record registers (B4.8: 0x21 count, 0x22 + 3i start,
/// stop, power).
pub fn bands(record: &[u32]) -> Vec<Band> {
    let n = record.get(0x21).copied().unwrap_or(0) as usize;
    (0..n.min(16))
        .filter_map(|i| Some(Band { start_hz: *record.get(0x22 + 3 * i)? as u64, stop_hz: *record.get(0x23 + 3 * i)? as u64, max_mw: (record.get(0x24 + 3 * i).copied().unwrap_or(0) >> 16) * 100 }))
        .collect()
}

/// The index of the TX range that holds `hz`.
pub fn band_index(bands: &[Band], hz: u64) -> Option<usize> {
    bands.iter().position(|b| (b.start_hz..=b.stop_hz).contains(&hz))
}

/// Protocol 5's 50 MHz step keys 50.1 MHz (0128).
pub const P50_HZ: u64 = 50_100_000;

/// 0128 (a), item 1: in a measurement build under the flag, the cap in force at 50 MHz is the
/// flag's cap, not the 0 W of 0079; every other band keeps the lower of the cap and its maximum.
/// Only for `--section 5` (item 5). Returns the bands in force and the index of the 50 MHz band
/// when it was opened this way (its record maximum is 0 W).
pub fn open_50mhz(bands: &[Band], cap_mw: u32) -> (Vec<Band>, Option<usize>) {
    let mut v = bands.to_vec();
    match band_index(bands, P50_HZ) {
        Some(i) if bands[i].max_mw == 0 => {
            v[i].max_mw = cap_mw;
            (v, Some(i))
        }
        _ => (v, None),
    }
}

/// 0128 item 2: 50 MHz keys only with its TX filter bit confirmed by protocol 0.7 (0123). `bits`
/// is the passing P-RF-path file's `chain_a_bit`.
pub fn confirmed_bit_rule(band: usize, bits: &[Option<u8>]) -> Result<u8, String> {
    bits.get(band).copied().flatten().ok_or_else(|| format!("tx_band {band} (50 MHz) has no TX filter bit confirmed by 0.7 (0123, 0128 item 2): not keyed"))
}

/// 5-sen1 (spec 98b5fb00, 6670be7e): at protocol 5's 50 MHz step, with a P-SEN-1 of one set per
/// band, the radio's forward reading, converted with that file's 50 MHz set, must be within 5 % of
/// the wattmeter at each step; else the sweep stops before the cap is raised.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FwdCheck {
    /// The `tx_band` entry it applies to (50 MHz).
    pub band: usize,
    /// N (Table P-2) and the forward k of that band's set (c1 / sqrt(c2)).
    pub n: f64,
    pub k: f64,
}

impl FwdCheck {
    /// The radio's forward power for a mean raw word, in mW (2.1).
    pub fn mw(&self, raw: f64) -> f64 {
        (self.k * raw / self.n).powi(2) * 1000.0
    }

    /// None when the reading is within 5 % of the wattmeter, else why the sweep stops.
    pub fn judge(&self, raw: Option<f64>, meter_mw: f64) -> Option<String> {
        let Some(raw) = raw else { return Some("5-sen1: no forward word under the key to compare with the wattmeter".into()) };
        let radio = self.mw(raw);
        let off = if meter_mw > 0.0 { 100.0 * (radio - meter_mw).abs() / meter_mw } else if radio == 0.0 { 0.0 } else { f64::INFINITY };
        (off > 5.0).then(|| format!("5-sen1: the radio reads {radio:.0} mW forward at 50 MHz, the wattmeter {meter_mw:.0} mW ({off:.1} % apart, 5 % allowed); the cap is not raised"))
    }

    /// From a P-SEN-1 data file that passed: None with one set (n = 1: nothing changes), the
    /// band's set with one per band.
    pub fn from_psen1(v: &crate::json::Value, band: usize, tx_band_count: usize) -> Result<Option<FwdCheck>, String> {
        let law = super::psen3::Law::from_file(v)?;
        match law.k.len() {
            1 => Ok(None),
            n if n == tx_band_count => Ok(Some(FwdCheck { band, n: law.n, k: law.k[band] })),
            n => Err(format!("{n} forward sets: 1 or tx_band_count ({tx_band_count})")),
        }
    }
}

/// 0105 item 4: before P-PWR-1 exists, a keyed sweep starts at 10 % of full scale.
pub const FIRST_DRIVE_MAX: u8 = 25;

/// The sections of the protocols file a keyed sweep can log; `2.4-two_tone` keys the two-tone
/// signal, `5` (P-PWR-2) either (its under-voltage steps key CW and a two-tone; spec a4bceb42),
/// `6.1` (the PA bias) and `4.1` (protocol 4 step 1) key zero I&Q (`ZERO_IQ_SECTIONS`), every
/// other one CW.
pub const SECTIONS: [&str; 8] = ["2.3", "2.4-cw", "2.4-two_tone", "2.5", "6.2", "5", "6.1", "4.1"];

/// The sections that key all-zero DUC samples (openg7250's choice (a), 2026-12-06; spec
/// ee10ae5a): `6.1`, a PA bias current read with no signal, and `4.1`, protocol 4 step 1's key
/// per band with `measure sensors-log --label 4.1-B` beside it. The PTT and the arm are as in any
/// keyed step, and the samples stream for the whole key (B10.5); no power file takes their rows.
pub const ZERO_IQ_SECTIONS: [&str; 2] = ["6.1", "4.1"];

/// The longest key per step in ms: 10 s in section 4.1 (protocol 4 step 1: 10 s per band; within
/// 0.2's 30 s of continuous TX), 2 s in every other section (openg7250, 2026-12-06).
pub fn max_key_ms(section: &str) -> u64 {
    if section == "4.1" { 10_000 } else { 2_000 }
}

/// The rules of a zero-I&Q section: `--amplitude 0` exactly (no other amplitude is keyed in it),
/// and every drive at the drive cap in force (the drive in force, 0085), one per frequency.
pub fn zero_iq_rule(section: &str, amplitude: f64, drives: &[u8], drive_cap: Option<u8>) -> Result<(), String> {
    if !ZERO_IQ_SECTIONS.contains(&section) {
        return Ok(());
    }
    if amplitude != 0.0 {
        return Err(format!("--section {section} keys zero I&Q only: give --amplitude 0 (it is {amplitude})"));
    }
    match drive_cap {
        Some(cap) if drives.iter().any(|d| *d != cap) || drives.len() != 1 => Err(format!("--section {section} keys at the drive cap in force: give one --drive {cap}")),
        _ => Ok(()),
    }
}

/// The drive cap (0105 item 4, spec a321d95): before P-PWR-1 the radio keys at the lower of
/// the drive asked and the drive cap in force, so a drive above the cap would be keyed at the cap
/// and its reading would belong to another drive. Every drive must be at or below the cap.
pub fn drive_cap_rule(drives: &[u8], cap: u8) -> Result<(), String> {
    match drives.iter().find(|d| **d > cap) {
        Some(d) => Err(format!("--drive {d} is above the drive cap in force ({cap}): the radio would key it at {cap} (0105 item 4); sweep up to the cap, and raise it between sessions")),
        None => Ok(()),
    }
}

/// The keyed grid rules: on each frequency the drives rise, and the first is at most 10 % of full
/// scale (0105 item 4); a frequency whose band maximum is 0 W (50 MHz until P-PWR-2) is not keyed
/// (give the bands from `open_50mhz` for protocol 5 under the flag, 0128).
pub fn keyed_rules(steps: &[Step], bands: &[Band]) -> Result<(), String> {
    let mut last: Option<Step> = None;
    for s in steps {
        match last {
            Some(l) if l.duc_hz == s.duc_hz && s.drive <= l.drive => return Err(format!("{} Hz: drive {} after {}: the drives must rise on each frequency", s.duc_hz, s.drive, l.drive)),
            Some(l) if l.duc_hz == s.duc_hz => {}
            _ if s.drive > FIRST_DRIVE_MAX => return Err(format!("{} Hz: the first drive is {}; a keyed sweep starts at {FIRST_DRIVE_MAX} or below (10 % of full scale, 0105 item 4)", s.duc_hz, s.drive)),
            _ => {}
        }
        if band_index(bands, s.duc_hz).is_some_and(|i| bands[i].max_mw == 0) {
            return Err(format!("{} Hz: the band maximum is 0 W in the record (50 MHz until P-PWR-2, 0079; under the measurement flag, --section 5 keys it at the cap, 0128): not keyed", s.duc_hz));
        }
        last = Some(*s);
    }
    Ok(())
}

/// Record `tx` (0x20): bit 1 TX implemented, bit 4 TX calibrated (B4.8).
pub fn tx_bits(record: &[u32]) -> (bool, bool) {
    let tx = record.get(0x20).copied().unwrap_or(0);
    (tx & 2 != 0, tx & 16 != 0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub duc_hz: u64,
    pub drive: u8,
}

/// Every frequency with every drive level, in that order; a frequency outside every TX range
/// is refused (a TX request there does not key, B10, A3.4).
pub fn grid(freqs: &[u64], drives: &[u8], bands: &[Band]) -> Result<Vec<Step>, String> {
    if let Some(f) = freqs.iter().find(|f| !bands.iter().any(|b| (b.start_hz..=b.stop_hz).contains(*f))) {
        return Err(format!("{f} Hz is outside every TX range of the capability record"));
    }
    if freqs.is_empty() || drives.is_empty() {
        return Err("give at least one --freq and one --drive".into());
    }
    Ok(freqs.iter().flat_map(|&f| drives.iter().map(move |&d| Step { duc_hz: f, drive: d })).collect())
}

/// The status words of a key are taken from this long after the PTT edge to the end of the key:
/// the detector's rise is left out (its response time is P-SEN-2, pending; ctl's choice).
pub const SETTLE: Duration = Duration::from_millis(50);

/// Registers read after each step besides the telemetry group: the state the stop rules use.
pub const STATE: [u16; 5] = [regs::TX_STATE, regs::LIMIT_STATUS, regs::TX_ARM_STATE, regs::SAFETY_STATE, regs::FAULT_CODE];

/// The columns after `POWER_COLUMNS`.
const EXTRA: [&str; 7] = ["raw_rev_min", "raw_rev_max", "raw_exc_min", "raw_exc_max", "raw_supply_mean", "hp_packets", "adc0_overloads"];

pub fn csv_header() -> String {
    let mut h: Vec<String> = POWER_COLUMNS.iter().chain(&EXTRA).map(|s| s.to_string()).collect();
    h.extend(regs::TELEMETRY.iter().chain(&STATE).map(|a| regs::name(*a).unwrap_or("-").to_lowercase()));
    h.extend(["band_limit_mW".to_string(), "pa_temp_C".into(), "note".into()]);
    h.join(",")
}

/// The operator's wattmeter reading after a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meter {
    pub fwd_mw: f64,
    pub rev_mw: Option<f64>,
    /// The PA heat spreader's thermometer, °C (0.2: read between keyed steps).
    pub pa_c: Option<f64>,
}

/// 0.2: the PA temperature at which a keyed step may start, °C; outside it the sweep stops (the
/// testbench's radio-day uses the same limits). A bench choice until P-SEN-4 and P-PWR-2.
pub const PA_TEMP_C: (f64, f64) = (-10.0, 60.0);

/// `fwd_mW=VALUE [rev_mW=VALUE] [pa_C=VALUE]`; `q` stops the sweep (`Ok(None)`).
pub fn parse_meter(line: &str) -> Result<Option<Meter>, String> {
    let line = line.trim();
    if line == "q" {
        return Ok(None);
    }
    let (mut fwd, mut rev, mut pa) = (None, None, None);
    for w in line.split_whitespace() {
        let (k, v) = w.split_once('=').ok_or(format!("{w}: expected fwd_mW=VALUE [rev_mW=VALUE] [pa_C=VALUE], or q"))?;
        if k == "pa_C" {
            pa = Some(v.parse::<f64>().ok().filter(|x| x.is_finite()).ok_or(format!("pa_C={v}: degrees C"))?);
            continue;
        }
        let x = v.parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.0).ok_or(format!("{k}={v}: mW, 0 or more"))?;
        match k {
            "fwd_mW" => fwd = Some(x),
            "rev_mW" => rev = Some(x),
            _ => return Err(format!("{k}: fwd_mW, rev_mW or pa_C")),
        }
    }
    Ok(Some(Meter { fwd_mw: fwd.ok_or("fwd_mW= is needed")?, rev_mw: rev, pa_c: pa }))
}

/// `pa_C=VALUE`, the thermometer before the first key; `q` stops (`Ok(None)`).
pub fn parse_pa(line: &str) -> Result<Option<f64>, String> {
    let line = line.trim();
    if line == "q" {
        return Ok(None);
    }
    line.strip_prefix("pa_C=").and_then(|v| v.parse::<f64>().ok()).filter(|x| x.is_finite()).map(Some).ok_or(format!("{line}: expected pa_C=VALUE (degrees C), or q"))
}

/// Why a PA temperature stops the sweep, if it does.
pub fn pa_stop(t: f64, when: &str) -> Option<String> {
    (!(PA_TEMP_C.0..=PA_TEMP_C.1).contains(&t)).then(|| format!("the PA at {t} degC {when}, outside {} to {} degC (0.2): let it cool, then go on", PA_TEMP_C.0, PA_TEMP_C.1))
}

/// Why the sweep must stop after a step, from the state read after it.
pub fn fault(st: &std::collections::BTreeMap<u16, u32>, keyed: bool) -> Option<String> {
    let get = |a| st.get(&a).copied();
    if let Some(v) = get(regs::SAFETY_STATE).filter(|v| *v != 0) {
        return Some(format!("SAFETY_STATE {v} (fault)"));
    }
    if let Some(v) = get(regs::FAULT_CODE).filter(|v| *v != 0) {
        return Some(format!("FAULT_CODE {v}"));
    }
    if let Some(v) = get(regs::LIMIT_STATUS).filter(|v| v >> 16 != 0) {
        return Some(format!("a limit tripped (LIMIT_STATUS 0x{v:08x})"));
    }
    if keyed {
        match get(regs::TX_STATE).map(|v| (v >> 16) as u8) {
            Some(0) | Some(1) => {}
            Some(r) => return Some(format!("the radio ended the key itself (TX_STATE unkey reason {r})")),
            None => return Some("no TX_STATE answer after the key".into()),
        }
        if get(regs::TX_ARM_STATE).is_none_or(|v| v & 0xF != 1) {
            return Some("the arm was lost".into());
        }
    }
    None
}

/// The radio limits on this step (`REDUCE` in `TX_STATE`, or a limit limiting in `LIMIT_STATUS`).
pub fn limiting(st: &std::collections::BTreeMap<u16, u32>) -> bool {
    st.get(&regs::TX_STATE).is_some_and(|v| v & 4 != 0) || st.get(&regs::LIMIT_STATUS).is_some_and(|v| v & 0xFFFF != 0)
}

pub struct Row<'a> {
    pub unix_time: f64,
    pub section: &'a str,
    pub band: Option<usize>,
    pub step: Step,
    pub load_ohm: u32,
    pub keyed: Option<Duration>,
    pub meter: Option<Meter>,
    pub capture: &'a Capture,
    pub supply: Stats,
    pub limit_mw: Option<u32>,
    pub note: &'a str,
}

pub fn csv_row(r: &Row) -> String {
    let c = r.capture;
    let w = &c.words;
    // words: forward, reverse, exciter, supply, adc0_max (capture::WORDS). An unfilled field (B4.8
    // status_fill) gives empty cells, not a 0.
    let st = |i: usize, f: fn(&Stats) -> String| if c.word_filled(i) && w[i].n > 0 { f(&w[i]) } else { String::new() };
    let mean = |s: &Stats| s.mean().map(|m| format!("{m:.2}")).unwrap_or_default();
    let min = |s: &Stats| s.min.to_string();
    let max = |s: &Stats| s.max.to_string();
    let mut f = vec![
        format!("{:.3}", r.unix_time),
        r.section.to_string(),
        r.band.map(|b| b.to_string()).unwrap_or_default(),
        r.step.duc_hz.to_string(),
        r.step.drive.to_string(),
        r.load_ohm.to_string(),
        r.keyed.map(|d| d.as_millis().to_string()).unwrap_or("0".into()),
        w[0].n.to_string(),
        r.meter.map(|m| format!("{}", m.fwd_mw)).unwrap_or_default(),
        r.meter.and_then(|m| m.rev_mw).map(|v| format!("{v}")).unwrap_or_default(),
        st(0, mean),
        st(0, min),
        st(0, max),
        st(1, mean),
        st(2, mean),
        st(1, min),
        st(1, max),
        st(2, min),
        st(2, max),
        if r.supply.n > 0 && c.word_filled(3) { mean(&r.supply) } else { String::new() },
        w[0].n.to_string(),
        if c.overload_filled() { c.overloads.to_string() } else { String::new() },
    ];
    // A telemetry register the radio does not have, or whose SENSOR_VALID bits are clear, is an
    // empty cell, not a 0.
    f.extend(regs::TELEMETRY.iter().map(|a| match regs::telemetry_value(&c.registers, *a) {
        None => String::new(),
        Some(v) if *a == regs::SENSOR_VALID => format!("0x{v:08x}"),
        Some(v) => (v as i32).to_string(),
    }));
    f.extend(STATE.iter().map(|a| c.registers.get(a).map(|v| format!("0x{v:08x}")).unwrap_or_default()));
    f.push(r.limit_mw.map(|l| l.to_string()).unwrap_or_default());
    f.push(r.meter.and_then(|m| m.pa_c).map(|t| format!("{t}")).unwrap_or_default());
    f.push(if r.note.contains([',', '"']) { format!("\"{}\"", r.note.replace('"', "\"\"")) } else { r.note.to_string() });
    f.join(",")
}

/// How each step runs.
pub struct Plan<'a> {
    pub steps: &'a [Step],
    /// Key time per step; ignored without a permit.
    pub key_for: Duration,
    pub amplitude: f64,
    /// Sensor window per step without a key.
    pub window: Duration,
    /// Pause after each keyed step (cooling).
    pub rest: Duration,
    /// The protocols file section the rows belong to (`SECTIONS`, or "dry" for a dry run).
    pub section: &'a str,
    pub load_ohm: u32,
    /// The record's TX ranges, for the band index and the band maximum.
    pub bands: &'a [Band],
    /// The session limit on forward power, if one is set.
    pub power_limit_mw: Option<u32>,
    /// What each key sends: CW, or two tones for 2.4.
    pub signal: Signal,
    /// 5-sen1 at protocol 5's 50 MHz step, with a per-band P-SEN-1.
    pub fwd_check: Option<FwdCheck>,
}

/// How a sweep ended.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    pub rows: u32,
    pub keyed_steps: u32,
    pub skipped: u32,
    /// Why it stopped before the last step, if it did.
    pub stopped: Option<String>,
}

/// The next typed line; the session keeps its keepalive meanwhile (PTT is clear here).
fn next_line(s: &mut Session, lines: &Receiver<String>) -> io::Result<Option<String>> {
    loop {
        match lines.try_recv() {
            Ok(l) => return Ok(Some(l)),
            Err(TryRecvError::Empty) => s.pump(Instant::now() + Duration::from_millis(50), &mut |_| {})?,
            Err(TryRecvError::Disconnected) => return Ok(None),
        }
    }
}

/// The wattmeter after a step; after a keyed step the PA thermometer too (0.2).
fn read_meter(s: &mut Session, lines: &Receiver<String>, keyed: bool, say: &mut dyn FnMut(&str)) -> io::Result<Option<Meter>> {
    loop {
        say(if keyed { "wattmeter: fwd_mW=VALUE [rev_mW=VALUE] pa_C=VALUE, or q to stop> " } else { "wattmeter: fwd_mW=VALUE [rev_mW=VALUE], or q to stop> " });
        let Some(line) = next_line(s, lines)? else { return Ok(None) };
        match parse_meter(&line) {
            Ok(Some(m)) if keyed && m.pa_c.is_none() => say("pa_C= is needed after a keyed step (0.2: the PA temperature between keyed steps)\n"),
            Ok(m) => return Ok(m),
            Err(e) => say(&format!("{e}\n")),
        }
    }
}

/// Run the steps; with `permit` None nothing is keyed. With `meter` the operator's wattmeter
/// reading is asked after each step (needed for a keyed sweep: the drive rises only after the
/// wattmeter has been read, 6.2). Returns how the sweep ended; a stop is not an error.
/// The columns of the words file beside a sweep CSV (`<out>.words.csv`): per status packet of
/// each keyed step, the step's row in the CSV (1 = the first data row), its time from the PTT
/// edge in ms (negative before it) and the raw words. A later re-derivation with another settle
/// time (`resettle`) needs no new keying.
pub const WORD_COLUMNS: [&str; 7] = ["step", "t_ms", "forward", "reverse", "exciter", "supply", "adc0_max"];

/// The words file of a sweep CSV: `X.csv` gives `X.words.csv`.
pub fn words_path(csv: &std::path::Path) -> std::path::PathBuf {
    let s = csv.to_string_lossy();
    std::path::PathBuf::from(format!("{}.words.csv", s.strip_suffix(".csv").unwrap_or(&s)))
}

/// Re-derive a sweep CSV's raw columns from its words file with another settle time: for every
/// keyed step, the forward, reverse and exciter mean, minimum and maximum, the supply mean and
/// `words`, from the packets at `settle_ms` or later after the PTT edge. A `settle_ms` column
/// is added (empty on rows without words). Returns the steps re-derived; a step whose packets
/// all fall before the settle time is refused.
pub fn resettle(csv: &mut super::datafile::Csv, words: &super::datafile::Csv, settle_ms: f64) -> Result<usize, String> {
    if let Some(m) = WORD_COLUMNS.iter().find(|k| words.col(k).is_none()) {
        return Err(format!("the words file has no column {m}"));
    }
    let mut by_step: std::collections::BTreeMap<usize, [Stats; 4]> = std::collections::BTreeMap::new();
    for r in 0..words.rows.len() {
        let (Some(step), Some(t)) = (words.num(r, "step"), words.num(r, "t_ms")) else { return Err(format!("words row {}: no step or t_ms", r + 1)) };
        let e = by_step.entry(step as usize).or_default();
        if t >= settle_ms {
            for (i, k) in ["forward", "reverse", "exciter", "supply"].iter().enumerate() {
                e[i].add(words.num(r, k).unwrap_or(0.0) as u16);
            }
        }
    }
    let col = |n: &str| csv.col(n).ok_or(format!("the sweep CSV has no column {n}"));
    let cols = [
        ("raw_fwd_mean", 0, 'm'),
        ("raw_fwd_min", 0, 'l'),
        ("raw_fwd_max", 0, 'h'),
        ("raw_rev_mean", 1, 'm'),
        ("raw_rev_min", 1, 'l'),
        ("raw_rev_max", 1, 'h'),
        ("raw_exc_mean", 2, 'm'),
        ("raw_exc_min", 2, 'l'),
        ("raw_exc_max", 2, 'h'),
        ("raw_supply_mean", 3, 'm'),
    ];
    let idx: Vec<(usize, usize, char)> = cols.iter().map(|(n, w, k)| col(n).map(|c| (c, *w, *k))).collect::<Result<_, _>>()?;
    let wc = col("words")?;
    let sc = match csv.col("settle_ms") {
        Some(c) => c,
        None => {
            csv.header.push("settle_ms".into());
            csv.rows.iter_mut().for_each(|r| r.push(String::new()));
            csv.header.len() - 1
        }
    };
    for (step, st) in &by_step {
        let row = csv.rows.get_mut(step.wrapping_sub(1)).ok_or(format!("words for step {step}, which the sweep CSV does not have"))?;
        if st[0].n == 0 {
            return Err(format!("step {step}: no status packet {settle_ms} ms or more after the PTT edge (a longer key is needed)"));
        }
        for (c, w, k) in &idx {
            row[*c] = match k {
                'm' => st[*w].mean().map(|m| format!("{m:.2}")).unwrap_or_default(),
                'l' => st[*w].min.to_string(),
                _ => st[*w].max.to_string(),
            };
        }
        row[wc] = st[0].n.to_string();
        row[sc] = format!("{settle_ms}");
    }
    Ok(by_step.len())
}

/// Run the steps; with `permit` None nothing is keyed. `words`, if given, gets the rows of
/// `WORD_COLUMNS` for every keyed step (no header).
#[allow(clippy::too_many_arguments)]
pub fn run(
    s: &mut Session,
    plan: &Plan,
    permit: Option<&KeyPermit>,
    meter: Option<&Receiver<String>>,
    out: &mut dyn Write,
    mut words_out: Option<&mut dyn Write>,
    say: &mut dyn FnMut(&str),
) -> io::Result<Summary> {
    let mut sum = Summary::default();
    let mut done_on: Option<u64> = None;
    // 0.2: the PA temperature before the first key.
    if let (Some(_), Some(lines)) = (permit, meter) {
        let t = loop {
            say("thermometer: the PA heat spreader before the first key, pa_C=VALUE, or q to stop> ");
            let Some(line) = next_line(s, lines)? else { break None };
            match parse_pa(&line) {
                Ok(t) => break t,
                Err(e) => say(&format!("{e}\n")),
            }
        };
        match t {
            None => {
                sum.stopped = Some("the operator stopped the sweep".into());
                return Ok(sum);
            }
            Some(t) => {
                if let Some(w) = pa_stop(t, "before the first key") {
                    say(&format!("STOP: {w}\n"));
                    sum.stopped = Some(w);
                    return Ok(sum);
                }
            }
        }
    }
    for step in plan.steps {
        if done_on == Some(step.duc_hz) {
            say(&format!("{} Hz drive {}: skipped, the band limit was reached on this frequency\n", step.duc_hz, step.drive));
            sum.skipped += 1;
            continue;
        }
        let band = band_index(plan.bands, step.duc_hz);
        let limit = band.map(|b| plan.bands[b].max_mw).map(|m| plan.power_limit_mw.map_or(m, |p| p.min(m)));
        s.set_tx(step.duc_hz, step.drive)?;
        // This step's status packets with their time from the PTT edge, in ms.
        let mut key_words: Vec<(f64, crate::p2::packets::HpStatus)> = Vec::new();
        let (keyed, mut c) = match permit {
            None => {
                say(&format!("{} Hz drive {}: dry run, no key\n", step.duc_hz, step.drive));
                (None, capture::capture(s, plan.window)?)
            }
            Some(p) => {
                let mut c = Capture { fill: capture::status_fill(s)?, ..Default::default() };
                let mut seen: Vec<(Instant, crate::p2::packets::HpStatus)> = Vec::new();
                let car = Carrier { duc_hz: step.duc_hz, drive: step.drive, amplitude: plan.amplitude, duration: plan.key_for, signal: plan.signal };
                // PTT is set inside key_carrier only, and cleared before it returns, error or not.
                let keyed = s.key_carrier(p, &car, &mut |i| {
                    if let Incoming::HpStatus(h) = i {
                        seen.push((Instant::now(), *h));
                    }
                })?;
                // The words of the key once settled: from SETTLE after the PTT edge to the PTT
                // release (the edge plus how long PTT was set); the rise is left out, and so are
                // the words after the release, while the session waits to clear PA enable.
                let edge = s.ptt_edge();
                let until = edge.map(|e| e + keyed);
                if let Some(e) = edge {
                    key_words = seen.iter().filter(|(t, _)| *t <= e + keyed).map(|(t, h)| (if *t >= e { (*t - e).as_secs_f64() } else { -(e - *t).as_secs_f64() } * 1e3, *h)).collect();
                }
                let from = edge.map(|edge| edge + SETTLE);
                let mut words = [Stats::default(); 5];
                let mut overloads = 0;
                for (_, h) in seen.iter().filter(|(t, _)| from.is_none_or(|f| *t >= f) && until.is_none_or(|u| *t <= u)) {
                    for (k, v) in [h.forward_power, h.reverse_power, h.exciter_power, h.supply, h.adc0_max].into_iter().enumerate() {
                        words[k].add(v);
                    }
                    overloads += h.adc0_overload as u32;
                }
                sum.keyed_steps += 1;
                c.words = words;
                c.overloads = overloads;
                let present = capture::telemetry(s)?;
                c.registers = s.read_ro(&present, Duration::from_millis(600))?;
                say(&format!("{} Hz drive {}: keyed {} ms\n", step.duc_hz, step.drive, keyed.as_millis()));
                (Some(keyed), c)
            }
        };
        let supply = c.words[3];
        c.registers.extend(s.read_ro(&STATE, Duration::from_millis(600))?);
        let why = fault(&c.registers, keyed.is_some());
        let m = match (&why, meter) {
            (None, Some(lines)) => match read_meter(s, lines, keyed.is_some(), say)? {
                Some(m) => Some(m),
                None => {
                    sum.stopped = Some("the operator stopped the sweep".into());
                    None
                }
            },
            _ => None,
        };
        let swr = keyed.is_some() && plan.load_ohm == 50 && m.is_some_and(|m| m.rev_mw.is_some_and(|r| m.fwd_mw > 0.0 && r * 9.0 > m.fwd_mw));
        let at_limit = keyed.is_some() && (m.zip(limit).is_some_and(|(m, l)| m.fwd_mw >= l as f64) || limiting(&c.registers));
        let hot = m.and_then(|m| m.pa_c).filter(|_| keyed.is_some()).and_then(|t| pa_stop(t, "after this step"));
        let sen1 = match (plan.fwd_check, band, keyed, m) {
            (Some(f), Some(b), Some(_), Some(m)) if f.band == b => f.judge(c.words[0].mean(), m.fwd_mw),
            _ => None,
        };
        let hot = hot.or(sen1);
        let note = match (&why, swr, &hot, at_limit) {
            (Some(w), _, _, _) => format!("STOP: {w}"),
            (None, true, _, _) => "STOP: SWR above 2 into 50 ohm on the wattmeter".to_string(),
            (None, false, Some(h), _) => format!("STOP: {h}"),
            (None, false, None, true) => "band limit reached: the higher drives of this frequency are skipped".to_string(),
            _ => sum.stopped.clone().map(|s| format!("STOP: {s}")).unwrap_or_default(),
        };
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        let row = Row { unix_time: t, section: plan.section, band, step: *step, load_ohm: plan.load_ohm, keyed, meter: m, capture: &c, supply, limit_mw: limit, note: &note };
        writeln!(out, "{}", csv_row(&row))?;
        out.flush()?;
        sum.rows += 1;
        if let Some(w) = words_out.as_mut() {
            for (t, h) in &key_words {
                writeln!(w, "{},{t:.1},{},{},{},{},{}", sum.rows, h.forward_power, h.reverse_power, h.exciter_power, h.supply, h.adc0_max)?;
            }
            w.flush()?;
        }
        if !note.is_empty() {
            say(&format!("{note}\n"));
        }
        if let Some(w) = why {
            sum.stopped = Some(w);
            return Ok(sum);
        }
        if swr {
            sum.stopped = Some("SWR above 2 into 50 ohm on the wattmeter".into());
            return Ok(sum);
        }
        if let Some(h) = hot {
            sum.stopped = Some(h);
            return Ok(sum);
        }
        if sum.stopped.is_some() {
            return Ok(sum);
        }
        if at_limit {
            done_on = Some(step.duc_hz);
        }
        if keyed.is_some() {
            s.pump(Instant::now() + plan.rest, &mut |_| {})?;
        }
    }
    Ok(sum)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn record() -> Vec<u32> {
        let mut r = vec![0u32; 0x40];
        r[0x20] = 0b0_1111;
        r[0x21] = 2;
        r[0x22] = 7_000_000;
        r[0x23] = 7_200_000;
        r[0x24] = 1000 << 16 | 250;
        r[0x25] = 50_000_000;
        r[0x26] = 54_000_000;
        r
    }

    #[test]
    fn bands_and_bits() {
        assert_eq!(bands(&record()), vec![Band { start_hz: 7_000_000, stop_hz: 7_200_000, max_mw: 100_000 }, Band { start_hz: 50_000_000, stop_hz: 54_000_000, max_mw: 0 }]);
        assert_eq!((band_index(&bands(&record()), 51_000_000), band_index(&bands(&record()), 14_000_000)), (Some(1), None));
        assert_eq!(tx_bits(&record()), (true, false));
        let mut cal = record();
        cal[0x20] |= 16;
        assert_eq!(tx_bits(&cal), (true, true));
    }

    #[test]
    fn grids() {
        let b = bands(&record());
        assert_eq!(grid(&[7_100_000], &[10, 20], &b).unwrap(), vec![Step { duc_hz: 7_100_000, drive: 10 }, Step { duc_hz: 7_100_000, drive: 20 }]);
        assert!(grid(&[14_100_000], &[10], &b).unwrap_err().contains("outside"));
        assert!(grid(&[7_100_000], &[], &b).is_err());
    }

    #[test]
    fn keyed_grid_rules() {
        let b = bands(&record());
        let st = |f, d| Step { duc_hz: f, drive: d };
        assert!(keyed_rules(&[st(7_100_000, 25), st(7_100_000, 60), st(7_150_000, 10)], &b).is_ok());
        assert!(keyed_rules(&[st(7_100_000, 26)], &b).unwrap_err().contains("starts at 25 or below"));
        assert!(keyed_rules(&[st(7_100_000, 20), st(7_100_000, 20)], &b).unwrap_err().contains("must rise"));
        assert!(keyed_rules(&[st(51_000_000, 10)], &b).unwrap_err().contains("0 W"));
        // Section 6.1 keys zero I&Q at the drive cap only; other sections are not touched.
        assert!(zero_iq_rule("6.1", 0.0, &[25], Some(25)).is_ok());
        assert!(zero_iq_rule("6.1", 0.5, &[25], Some(25)).unwrap_err().contains("give --amplitude 0"));
        assert!(zero_iq_rule("6.1", 0.0, &[10], Some(25)).unwrap_err().contains("one --drive 25"));
        assert!(zero_iq_rule("6.1", 0.0, &[10, 25], Some(25)).unwrap_err().contains("one --drive 25"));
        assert!(zero_iq_rule("6.2", 0.5, &[10, 25], Some(25)).is_ok());
        // 4.1 the same, with up to 10 s a key; every other section 2 s.
        assert!(zero_iq_rule("4.1", 0.5, &[25], Some(25)).unwrap_err().contains("--section 4.1 keys zero I&Q only"));
        assert_eq!((max_key_ms("4.1"), max_key_ms("6.1"), max_key_ms("6.2"), max_key_ms("5")), (10_000, 2_000, 2_000, 2_000));
        // 0128: under the flag, protocol 5 opens 50 MHz at the cap; other bands keep their maximum.
        let (open, i) = open_50mhz(&b, 5000);
        assert_eq!(i, Some(1));
        assert_eq!((open[0].max_mw, open[1].max_mw), (100_000, 5000));
        assert!(keyed_rules(&[st(P50_HZ, 10)], &open).is_ok());
        // A 50 MHz band with a maximum (P-PWR-2 set) is left as it is.
        let set = [Band { start_hz: 50_000_000, stop_hz: 54_000_000, max_mw: 40_000 }];
        assert_eq!(open_50mhz(&set, 5000), (set.to_vec(), None));
        assert_eq!(confirmed_bit_rule(1, &[Some(0), Some(5)]), Ok(5));
        assert!(confirmed_bit_rule(1, &[Some(0), None]).unwrap_err().contains("0.7"));
        assert!(confirmed_bit_rule(1, &[Some(0)]).is_err());
        // 5-sen1: within 5 % of the wattmeter passes, further stops; no word stops too.
        let f = FwdCheck { band: 1, n: 4000.0, k: 2.0 };
        let raw = 2000.0; // (2 x 2000 / 4000)^2 x 1000 = 1000 mW
        assert!((f.mw(raw) - 1000.0).abs() < 1e-9);
        assert_eq!(f.judge(Some(raw), 1040.0), None);
        assert!(f.judge(Some(raw), 1100.0).is_some_and(|w| w.contains("5-sen1") && w.contains("the cap is not raised")));
        assert!(f.judge(None, 1000.0).is_some_and(|w| w.contains("no forward word")));
        // From the P-SEN-1 file: one set gives nothing to check, one per band the band's set.
        let file = |sets: &str, verdict: &str| crate::json::parse(&format!("{{\"parameter\":\"P-SEN-1\",\"verdict\":\"{verdict}\",\"value\":{{\"n_divisor\":4000,\"sets\":[{sets}]}}}}")).unwrap();
        let set = |c1: u32| format!("{{\"fwd_c1\":{c1},\"fwd_c2\":4000000}}");
        assert_eq!(FwdCheck::from_psen1(&file(&set(4_000_000), "pass"), 1, 2), Ok(None));
        let two = file(&format!("{},{}", set(4_000_000), set(6_000_000)), "pass");
        assert_eq!(FwdCheck::from_psen1(&two, 1, 2), Ok(Some(FwdCheck { band: 1, n: 4000.0, k: 3.0 })));
        assert!(FwdCheck::from_psen1(&two, 1, 3).unwrap_err().contains("2 forward sets: 1 or tx_band_count (3)"));
        assert!(FwdCheck::from_psen1(&file(&set(4_000_000), "fail"), 1, 2).unwrap_err().contains("not pass"));
    }

    #[test]
    fn the_drive_cap() {
        assert!(drive_cap_rule(&[0, 16, 25], 25).is_ok());
        assert!(drive_cap_rule(&[0, 16, 32], 25).unwrap_err().contains("--drive 32 is above the drive cap in force (25)"));
        assert!(drive_cap_rule(&[255], 255).is_ok());
    }

    #[test]
    fn meter_lines() {
        assert_eq!(parse_meter("fwd_mW=12500 rev_mW=10 pa_C=-2.5").unwrap(), Some(Meter { fwd_mw: 12500.0, rev_mw: Some(10.0), pa_c: Some(-2.5) }));
        assert_eq!(parse_meter("fwd_mW=0").unwrap(), Some(Meter { fwd_mw: 0.0, rev_mw: None, pa_c: None }));
        assert_eq!((parse_pa("pa_C=31.5"), parse_pa("q")), (Ok(Some(31.5)), Ok(None)));
        assert!(parse_pa("31.5").is_err());
        assert_eq!(pa_stop(60.0, "x"), None);
        assert!(pa_stop(60.1, "after this step").unwrap().contains("outside -10 to 60 degC (0.2)"));
        assert!(pa_stop(-11.0, "x").is_some());
        assert_eq!(parse_meter(" q ").unwrap(), None);
        assert!(parse_meter("rev_mW=3").unwrap_err().contains("fwd_mW= is needed"));
        assert!(parse_meter("fwd_mW=-1").unwrap_err().contains("0 or more"));
        assert!(parse_meter("watts=3").is_err());
    }

    #[test]
    fn stop_rules() {
        use std::collections::BTreeMap;
        let ok: BTreeMap<u16, u32> = [(regs::TX_STATE, 1 << 16), (regs::TX_ARM_STATE, 1), (regs::LIMIT_STATUS, 0), (regs::SAFETY_STATE, 0), (regs::FAULT_CODE, 0)].into();
        assert_eq!(fault(&ok, true), None);
        let with = |a: u16, v: u32| {
            let mut m = ok.clone();
            m.insert(a, v);
            m
        };
        assert!(fault(&with(regs::SAFETY_STATE, 1), false).unwrap().contains("SAFETY_STATE 1"));
        assert!(fault(&with(regs::FAULT_CODE, 7), false).unwrap().contains("FAULT_CODE 7"));
        assert!(fault(&with(regs::LIMIT_STATUS, 1 << 17), false).unwrap().contains("tripped"));
        assert!(fault(&with(regs::TX_STATE, 3 << 16), true).unwrap().contains("unkey reason 3"), "an underrun");
        assert_eq!(fault(&with(regs::TX_STATE, 3 << 16), false), None, "the last unkey reason counts only after a key");
        assert!(fault(&with(regs::TX_ARM_STATE, 0), true).unwrap().contains("arm was lost"));
        assert!(!limiting(&ok) && limiting(&with(regs::LIMIT_STATUS, 2)) && limiting(&with(regs::TX_STATE, 4)));
    }

    #[test]
    fn a_longer_settle_from_the_words_file() {
        use crate::measure::datafile::parse_csv;
        let h = csv_header();
        let cols: Vec<&str> = h.split(',').collect();
        let blank = vec![String::new(); cols.len()];
        let mut csv = parse_csv(&format!("{h}\n{}\n{}\n", blank.join(","), blank.join(","))).unwrap();
        // Step 1: forward 0 before the edge, 500 while rising (20 ms), 1000 settled.
        let words = parse_csv(&format!("{}\n1,-10,0,0,0,2760,0\n1,20,500,5,50,2760,0\n1,60,1000,10,100,2761,0\n1,110,1000,10,100,2760,0\n", WORD_COLUMNS.join(","))).unwrap();
        assert_eq!(resettle(&mut csv, &words, 50.0), Ok(1));
        let get = |c: &super::super::datafile::Csv, r: usize, n: &str| c.rows[r][c.col(n).unwrap()].clone();
        assert_eq!((get(&csv, 0, "raw_fwd_mean"), get(&csv, 0, "raw_fwd_min"), get(&csv, 0, "words"), get(&csv, 0, "settle_ms")), ("1000.00".into(), "1000".into(), "2".into(), "50".into()));
        assert_eq!(get(&csv, 0, "raw_supply_mean"), "2760.50");
        assert_eq!(get(&csv, 1, "settle_ms"), "", "a row without words");
        // A settle of 15 ms takes the rise too; one of 200 ms leaves nothing.
        assert_eq!(resettle(&mut csv, &words, 15.0), Ok(1));
        assert_eq!((get(&csv, 0, "raw_fwd_mean"), get(&csv, 0, "settle_ms")), ("833.33".into(), "15".into()));
        assert!(resettle(&mut csv, &words, 200.0).unwrap_err().contains("a longer key is needed"));
        let far = parse_csv(&format!("{}\n9,60,1,1,1,1,0\n", WORD_COLUMNS.join(","))).unwrap();
        assert!(resettle(&mut csv, &far, 50.0).unwrap_err().contains("step 9"));
        assert_eq!(words_path(std::path::Path::new("d/pwr-2.3.csv")), std::path::PathBuf::from("d/pwr-2.3.words.csv"));
    }

    #[test]
    fn csv_columns_match() {
        let c = Capture::default();
        let r = Row { unix_time: 1.0, section: "2.3", band: Some(0), step: Step { duc_hz: 7_100_000, drive: 9 }, load_ohm: 50, keyed: Some(Duration::from_millis(500)), meter: Some(Meter { fwd_mw: 5000.0, rev_mw: None, pa_c: Some(31.5) }), capture: &c, supply: Stats::default(), limit_mw: Some(100_000), note: "a, b" };
        let row = csv_row(&r);
        let h = csv_header();
        assert!(h.starts_with(&POWER_COLUMNS.join(",")) && h.ends_with(",band_limit_mW,pa_temp_C,note"), "{h}");
        assert_eq!(row.matches(',').count() - 1, h.matches(',').count(), "the quoted note holds one comma: {row}");
        assert!(row.starts_with("1.000,2.3,0,7100000,9,50,500,0,5000,,"), "{row}");
        assert!(row.ends_with(",100000,31.5,\"a, b\""), "{row}");
    }
}
