// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! P-SEN-1, detector laws and calibration (spec analysis/measurement-protocols.md 2, spec/draft
//! cf08668; the encoding of Table P-2, 0095): the supply logger of 2.2, and the data
//! file built from its CSV and the power CSV of the keyed steps (2.3 to 2.5).
//!
//! The formulas are those of B9.3: supply `V = x / N × c`; power `W = (x / N × c1)² / c2`, with
//! *c2* = 50 for every filled power quantity (2.1); the exciter is not filled (O7). Both fits are least squares through the origin:
//! V against x / N gives *c*; √W against x / N gives *c1* / √*c2*.
//!
//! Until 0098 is in force the raw words come from the High Priority status (source
//! `hp_status`): the supply word of bytes 49-50 and the power words of bytes 6-7, 14-15, 22-23.

use std::fmt::Write as _;
use std::io::{self, Write};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use super::capture::Stats;
use super::datafile::{Check, Csv};
use crate::p2::session::{Incoming, Session};

pub const PARAMETER: &str = "P-SEN-1";

/// 2.1: *c2* for every power quantity, in 10⁻⁶.
pub const C2: u32 = 50_000_000;
/// 2.2 and 2.3: words per point.
pub const WORDS_PER_POINT: u32 = 20;
/// 2.2: supply points.
pub const SUPPLY_POINTS: usize = 7;
/// 2.3: drive points per band.
pub const DRIVE_POINTS: usize = 5;

// ---- 2.2: the supply logger ----

pub const SUPPLY_COLUMNS: [&str; 8] = ["unix_time", "label", "supply_set_mV", "dmm_mV", "words", "raw_mean", "raw_min", "raw_max"];

/// A supply point line: `LABEL supply_set_mV=VALUE dmm_mV=VALUE`. `Ok(None)` ends the run.
pub fn parse_supply_point(line: &str) -> Result<Option<(String, u32, u32)>, String> {
    let mut words = line.split_whitespace();
    let Some(label) = words.next() else { return Ok(None) };
    if label == "q" {
        return Ok(None);
    }
    if label.contains('=') || label.contains(',') || label.contains('"') {
        return Err(format!("{label}: a point starts with its label, then supply_set_mV= and dmm_mV="));
    }
    let (mut set, mut dmm) = (None, None);
    for w in words {
        let (k, v) = w.split_once('=').ok_or(format!("{w}: expected NAME=VALUE"))?;
        let mv = v.parse::<u32>().ok().filter(|v| (1..=30_000).contains(v)).ok_or(format!("{k}={v}: millivolts, 1 to 30000"))?;
        match k {
            "supply_set_mV" => set = Some(mv),
            "dmm_mV" => dmm = Some(mv),
            _ => return Err(format!("{k}: supply_set_mV or dmm_mV")),
        }
    }
    match (set, dmm) {
        (Some(s), Some(d)) => Ok(Some((label.to_string(), s, d))),
        _ => Err(format!("{label}: give supply_set_mV= and dmm_mV=")),
    }
}

/// Take `n` supply words from the High Priority status, or what comes before `limit`.
pub fn supply_words(s: &mut Session, n: u32, limit: Duration) -> io::Result<Stats> {
    let mut st = Stats::default();
    let end = Instant::now() + limit;
    while st.n < n && Instant::now() < end {
        s.pump((Instant::now() + Duration::from_millis(50)).min(end), &mut |i| {
            if let Incoming::HpStatus(h) = i
                && st.n < n
            {
                st.add(h.supply);
            }
        })?;
    }
    Ok(st)
}

pub fn supply_row(t: f64, label: &str, set_mv: u32, dmm_mv: u32, w: &Stats) -> String {
    format!("{t:.3},{label},{set_mv},{dmm_mv},{},{},{},{}", w.n, w.mean().map(|m| format!("{m:.2}")).unwrap_or_default(), w.min, w.max)
}

/// Log supply points until the input ends; the session's keepalive runs while the operator
/// types. A point with fewer than 20 words is still written (2.2-b then fails on it).
pub fn log_supply(s: &mut Session, lines: &Receiver<String>, out: &mut dyn Write, say: &mut dyn FnMut(&str)) -> io::Result<u32> {
    let mut n = 0;
    loop {
        say("point (LABEL supply_set_mV=V dmm_mV=V, empty to end)> ");
        let line = loop {
            match lines.try_recv() {
                Ok(l) => break Some(l),
                Err(TryRecvError::Empty) => s.pump(Instant::now() + Duration::from_millis(50), &mut |_| {})?,
                Err(TryRecvError::Disconnected) => break None,
            }
        };
        let Some(line) = line else { break };
        let (label, set, dmm) = match parse_supply_point(&line) {
            Ok(Some(p)) => p,
            Ok(None) => break,
            Err(e) => {
                say(&format!("{e}\n"));
                continue;
            }
        };
        let w = supply_words(s, WORDS_PER_POINT, Duration::from_secs(5))?;
        let t = SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs_f64()).unwrap_or(0.0);
        writeln!(out, "{}", supply_row(t, &label, set, dmm, &w))?;
        out.flush()?;
        n += 1;
        say(&format!("{label}: {} supply words, mean {}, {} to {}\n", w.n, w.mean().map(|m| format!("{m:.1}")).unwrap_or("-".into()), w.min, w.max));
    }
    Ok(n)
}

// ---- The fits ----

/// Least squares through the origin: the slope k of y = k x.
pub fn slope(points: &[(f64, f64)]) -> Option<f64> {
    let sxx: f64 = points.iter().map(|p| p.0 * p.0).sum();
    (sxx > 0.0).then(|| points.iter().map(|p| p.0 * p.1).sum::<f64>() / sxx)
}

/// The power CSV of the keyed steps (item 3's sweep): one row per step, with the protocol
/// section it belongs to (`2.3`, `2.4-cw`, `2.4-two_tone`, `2.5`), the load and the readings.
pub const POWER_COLUMNS: [&str; 15] = [
    "unix_time",
    "section",
    "band_index",
    "freq_Hz",
    "drive",
    "load_ohm",
    "keyed_ms",
    "words",
    "meter_fwd_mW",
    "meter_rev_mW",
    "raw_fwd_mean",
    "raw_fwd_min",
    "raw_fwd_max",
    "raw_rev_mean",
    "raw_exc_mean",
];

/// The fixed values of 2.1, and what 2.4 needs from the HIS.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fixed {
    /// N from HIS-11; without it the protocol does not start (2.1-N).
    pub n_divisor: Option<u16>,
    /// 1 or 2, from HIS-08 (2.1).
    pub coupler: Option<u8>,
    /// Envelope samples reach the firmware (HIS-11): a peak detector is then kind 2 (2.4).
    pub envelope_samples: bool,
    /// `tx_band_count` of the record.
    pub tx_band_count: usize,
    /// The `tx_band` entries whose maximum is 0 W (50 MHz until P-PWR-2): not keyed, so not
    /// measured, and not missing (2.3-d, spec 98b5fb00).
    pub zero_w: Vec<usize>,
}

/// One set of power constants, 10⁻⁶ (Table P-2); c2 is `C2` for each.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Set {
    pub fwd_c1: u32,
    pub rev_c1: u32,
    pub exc_c1: u32,
    /// With one set per band: the set of a 0 W `tx_band` entry (50 MHz until P-PWR-2), not
    /// measured, is the highest measured band's, and names that band's index (2.3-d, spec
    /// 98b5fb00; a protocol choice, O5). Not in the bytes.
    pub copied_from: Option<u8>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Value {
    pub detector_kind: u8,
    pub coupler: u8,
    pub filled: u8,
    pub n_divisor: u16,
    pub supply_c: u32,
    pub sets: Vec<Set>,
}

impl Value {
    /// The `value` object of 2.6.
    pub fn json(&self) -> String {
        let sets: Vec<String> = self
            .sets
            .iter()
            .map(|s| {
                let c2 = |c1: u32| if c1 == 0 { 0 } else { C2 };
                let copied = s.copied_from.map_or(String::new(), |b| format!(",\"copied_from\":{b}"));
                format!("{{\"fwd_c1\":{},\"fwd_c2\":{},\"rev_c1\":{},\"rev_c2\":{},\"exc_c1\":{},\"exc_c2\":{}{copied}}}", s.fwd_c1, c2(s.fwd_c1), s.rev_c1, c2(s.rev_c1), s.exc_c1, c2(s.exc_c1))
            })
            .collect();
        format!(
            "{{\"detector_kind\":{},\"coupler\":{},\"filled\":{},\"n_divisor\":{},\"supply_c\":{},\"sets\":[{}]}}",
            self.detector_kind,
            self.coupler,
            self.filled,
            self.n_divisor,
            self.supply_c,
            sets.join(",")
        )
    }

    /// Table P-2: 10 + 24 × n bytes, MSB first (B2.5).
    pub fn encode(&self) -> Vec<u8> {
        let mut v = vec![self.detector_kind, self.coupler, self.filled];
        v.extend(self.n_divisor.to_be_bytes());
        v.extend(self.supply_c.to_be_bytes());
        v.push(self.sets.len() as u8);
        for s in &self.sets {
            // The constants of a quantity not filled are 0 (Table P-2).
            let c2 = |c1: u32| if c1 == 0 { 0 } else { C2 };
            for c in [s.fwd_c1, c2(s.fwd_c1), s.rev_c1, c2(s.rev_c1), s.exc_c1, c2(s.exc_c1)] {
                v.extend(c.to_be_bytes());
            }
        }
        v
    }

    /// The rules of Table P-2; each broken rule is one line (a radio answers it with 48).
    pub fn rule_errors(&self, tx_band_count: usize) -> Vec<String> {
        let mut e = Vec::new();
        if self.detector_kind > 2 {
            e.push(format!("detector kind {}: 0, 1 or 2", self.detector_kind));
        }
        if !matches!(self.coupler, 1 | 2) {
            e.push(format!("coupler {}: 1 or 2", self.coupler));
        }
        if self.filled & 0xF0 != 0 || self.filled & 3 != 3 {
            e.push(format!("filled 0b{:04b}: bits 0 (forward) and 1 (reverse) must be set, bits 4-7 clear", self.filled));
        }
        if self.n_divisor == 0 {
            e.push("N is 0".into());
        }
        if (self.filled & 8 == 0) != (self.supply_c == 0) {
            e.push("supply c is 0 exactly when bit 3 of filled is clear".into());
        }
        if !(self.sets.len() == 1 || (self.sets.len() == tx_band_count && tx_band_count > 0)) {
            e.push(format!("{} sets: 1 or tx_band_count ({tx_band_count})", self.sets.len()));
        }
        for (i, s) in self.sets.iter().enumerate() {
            for (bit, c, what) in [(1, s.fwd_c1, "forward"), (2, s.rev_c1, "reverse"), (4, s.exc_c1, "exciter")] {
                if (self.filled & bit != 0) != (c != 0) {
                    e.push(format!("set {i}: {what} c1 is 0 exactly when its filled bit is clear"));
                }
            }
        }
        e
    }
}

/// The derivation and checks of protocol 2 over the supply and power CSVs.
pub struct Derived {
    pub value: Value,
    pub checks: Vec<Check>,
    /// Per row of the supply CSV, then per row of the power CSV: used by the derivation.
    pub used_supply: Vec<bool>,
    pub used_power: Vec<bool>,
}

fn pct(a: f64, b: f64) -> f64 {
    if b == 0.0 { f64::INFINITY } else { 100.0 * (a - b).abs() / b.abs() }
}

/// k of √W = k × x / N for the rows given, W from `meter` (mW), x from `raw`.
fn power_k(p: &Csv, rows: &[usize], n: f64, raw: &str, meter: &str) -> Option<f64> {
    let pts: Vec<(f64, f64)> = rows.iter().filter_map(|&r| Some((p.num(r, raw)? / n, (p.num(r, meter)? / 1000.0).max(0.0).sqrt()))).collect();
    slope(&pts)
}

/// c1 in 10⁻⁶ from k = c1 / √c2.
fn c1_of(k: f64) -> u32 {
    (k * (C2 as f64 / 1e6).sqrt() * 1e6).round().clamp(0.0, u32::MAX as f64) as u32
}

/// Predicted power in mW at raw word x.
fn watts_mw(x: f64, n: f64, k: f64) -> f64 {
    (x / n * k).powi(2) * 1000.0
}

/// One set per band, in `tx_band` order: a measured band's own set, and for a 0 W entry the
/// highest measured band's set, marked `copied_from` (2.3-d, spec 98b5fb00; O5). A band that is
/// neither is left out, and 2.3-d and 2.6-a fail.
fn per_entry(per_band: &[(usize, f64, Option<f64>)], sets: &[Set], fx: &Fixed) -> Vec<Set> {
    let highest = per_band.iter().zip(sets).max_by_key(|(x, _)| x.0);
    (0..fx.tx_band_count)
        .filter_map(|b| match per_band.iter().position(|x| x.0 == b) {
            Some(i) => Some(sets[i]),
            None if fx.zero_w.contains(&b) => highest.map(|(x, s)| Set { copied_from: Some(x.0 as u8), ..*s }),
            None => None,
        })
        .collect()
}

pub fn derive(supply: Option<&Csv>, power: Option<&Csv>, fx: &Fixed) -> Derived {
    let mut checks = Vec::new();
    let mut v = Value::default();
    let n = fx.n_divisor.filter(|n| *n > 0);
    checks.push(Check::new("2.1-N", n.is_some(), match n {
        Some(n) => format!("N = {n}, from the HIS (HIS-11)"),
        None => "N not given: the protocol does not start without it (2.1; HIS-11, O2)".to_string(),
    }));
    let coupler = fx.coupler.filter(|c| matches!(c, 1 | 2));
    checks.push(Check::new("2.1-coupler", coupler.is_some(), match coupler {
        Some(c) => format!("coupler {c}, from the HIS (HIS-08)"),
        None => "coupler not given: 1 or 2 from the HIS (HIS-08), or from 2.5 once P-ATU-1 is set".to_string(),
    }));
    v.coupler = coupler.unwrap_or(0);
    v.n_divisor = n.unwrap_or(0);
    let nf = n.unwrap_or(1) as f64;
    let used_supply = supply.map(|c| vec![false; c.rows.len()]).unwrap_or_default();
    let used_power = power.map(|c| vec![false; c.rows.len()]).unwrap_or_default();
    let mut d = Derived { value: v, checks, used_supply, used_power };

    // 2.2: supply.
    if let Some(sc) = supply {
        let rows: Vec<usize> = (0..sc.rows.len()).filter(|&r| sc.num(r, "raw_mean").is_some() && sc.num(r, "dmm_mV").is_some()).collect();
        let pts: Vec<(f64, f64)> = rows.iter().map(|&r| (sc.num(r, "raw_mean").unwrap() / nf, sc.num(r, "dmm_mV").unwrap() / 1000.0)).collect();
        rows.iter().for_each(|&r| d.used_supply[r] = true);
        let c = slope(&pts);
        let mut worst = String::new();
        let ok_a = c.is_some_and(|c| {
            rows.iter().zip(&pts).all(|(&r, p)| {
                let err = (p.0 * c - p.1).abs();
                let lim = (0.01 * p.1).max(0.050);
                if err > lim && worst.is_empty() {
                    worst = format!("; {} off by {:.0} mV (limit {:.0})", sc.text(r, "label").unwrap_or("?"), err * 1e3, lim * 1e3);
                }
                err <= lim
            })
        });
        d.checks.push(Check::new("2.2-a", ok_a && n.is_some(), match c {
            Some(c) => format!("c = {c:.6} over {} points, each within 1 % or 50 mV of the DMM{worst}", pts.len()),
            None => "no supply point with words".to_string(),
        }));
        let spread_bad: Vec<String> = (0..sc.rows.len())
            .filter(|&r| sc.num(r, "words").unwrap_or(0.0) < WORDS_PER_POINT as f64 || sc.num(r, "raw_max").zip(sc.num(r, "raw_min")).is_none_or(|(a, b)| a - b > 4.0))
            .map(|r| sc.text(r, "label").unwrap_or("?").to_string())
            .collect();
        d.checks.push(Check::new("2.2-b", spread_bad.is_empty(), if spread_bad.is_empty() { "20 words at each point, spread at most 4 counts".to_string() } else { format!("fewer than 20 words or a spread above 4 counts at {}", spread_bad.join(", ")) }));
        d.checks.push(Check::new("2.2-c", pts.len() >= SUPPLY_POINTS, format!("{} supply points, {SUPPLY_POINTS} needed (2.2)", pts.len())));
        if let Some(c) = c.filter(|_| ok_a && n.is_some()) {
            d.value.supply_c = (c * 1e6).round() as u32;
            d.value.filled |= 8;
        }
    }

    // 2.3, 2.4, 2.5: the keyed steps.
    let Some(p) = power else {
        d.checks.push(Check::new("2.3-a", false, "no power readings: 2.3 to 2.5 are keyed steps (measurement build, 0105)"));
        return d;
    };
    let rows_of = |sec: &str| -> Vec<usize> { (0..p.rows.len()).filter(|&r| p.text(r, "section") == Some(sec)).collect() };
    let band_of = |r: usize| p.num(r, "band_index").map(|b| b as usize);
    let mut bands: Vec<usize> = rows_of("2.3").into_iter().filter_map(band_of).collect();
    bands.sort_unstable();
    bands.dedup();

    // 2.3: forward, per band. The exciter is not fitted: its word measures before the PA and
    // the wattmeter after it, so the wattmeter is no reference for it (cf08668, O7). Its words
    // are logged; filled bit 2 stays clear and its constants are 0.
    let mut fit_ok = true;
    let mut details = Vec::new();
    // (band, forward k, reverse k from 2.5)
    let mut per_band: Vec<(usize, f64, Option<f64>)> = Vec::new();
    let mut short = Vec::new();
    for &b in &bands {
        let rows: Vec<usize> = rows_of("2.3").into_iter().filter(|&r| band_of(r) == Some(b) && p.num(r, "meter_fwd_mW").is_some() && p.num(r, "raw_fwd_mean").is_some()).collect();
        if rows.len() < DRIVE_POINTS {
            short.push(format!("band {b}: {} drive points", rows.len()));
        }
        rows.iter().for_each(|&r| d.used_power[r] = true);
        let kf = power_k(p, &rows, nf, "raw_fwd_mean", "meter_fwd_mW").unwrap_or(0.0);
        let mut band_ok = kf > 0.0;
        for &r in &rows {
            let meter = p.num(r, "meter_fwd_mW").unwrap();
            let e = pct(watts_mw(p.num(r, "raw_fwd_mean").unwrap(), nf, kf), meter);
            if e > 5.0 {
                band_ok = false;
                details.push(format!("band {b} drive {}: forward {e:.1} % from the wattmeter", p.num(r, "drive").unwrap_or(-1.0)));
            }
        }
        fit_ok &= band_ok;
        per_band.push((b, kf, None));
    }
    d.checks.push(Check::new("2.3-a", !bands.is_empty() && fit_ok && n.is_some(), if bands.is_empty() { "no 2.3 rows".to_string() } else if details.is_empty() { format!("every point of {} band(s) within 5 % of the wattmeter", bands.len()) } else { details.join("; ") }));
    d.checks.push(Check::new("2.3-c", fit_ok, if fit_ok { "the formula fits on every band measured".to_string() } else { "the formula does not fit on a band: the protocol stops, and the readings go to ON8ST (0097)".to_string() }));
    // 2.3-d: every tx_band entry with a maximum above 0 W is measured; a 0 W entry is named,
    // not keyed, not missing (spec 98b5fb00).
    let wanted: Vec<usize> = (0..fx.tx_band_count).filter(|b| !fx.zero_w.contains(b)).collect();
    let missing: Vec<usize> = wanted.iter().copied().filter(|b| !bands.contains(b)).collect();
    d.checks.push(Check::new("2.3-d", !bands.is_empty() && short.is_empty() && missing.is_empty(), {
        let mut s = format!("{} of {} tx_band entries with a maximum above 0 W measured; {DRIVE_POINTS} drive points per band needed (2.3)", wanted.len() - missing.len(), wanted.len());
        if !missing.is_empty() {
            let _ = write!(s, "; not measured: band(s) {missing:?}");
        }
        if !short.is_empty() {
            let _ = write!(s, ": {}", short.join(", "));
        }
        if !fx.zero_w.is_empty() {
            let _ = write!(s, "; band(s) {:?} at 0 W are not keyed (50 MHz until P-PWR-2)", fx.zero_w);
        }
        s
    }));

    // 2.5: reverse, into 25 and 100 ohm (SWR 2: reflected = forward / 9), and below 1 % into 50.
    let mut rev_ok = true;
    let mut rev_detail = Vec::new();
    let mut loads_short = Vec::new();
    for pb in per_band.iter_mut() {
        let b = pb.0;
        let rows: Vec<usize> = rows_of("2.5").into_iter().filter(|&r| band_of(r) == Some(b) && p.num(r, "meter_rev_mW").is_some() && p.num(r, "raw_rev_mean").is_some()).collect();
        let mut loads: Vec<i64> = rows.iter().filter_map(|&r| p.num(r, "load_ohm").map(|l| l as i64)).filter(|l| matches!(l, 25 | 100)).collect();
        loads.sort_unstable();
        loads.dedup();
        if loads.len() < 2 {
            loads_short.push(format!("band {b}"));
        }
        rows.iter().for_each(|&r| d.used_power[r] = true);
        let kr = power_k(p, &rows, nf, "raw_rev_mean", "meter_rev_mW");
        for &r in &rows {
            let e = pct(watts_mw(p.num(r, "raw_rev_mean").unwrap(), nf, kr.unwrap_or(0.0)), p.num(r, "meter_rev_mW").unwrap());
            if e > 10.0 {
                rev_ok = false;
                rev_detail.push(format!("band {b} load {}: reflected {e:.1} % from the wattmeter", p.num(r, "load_ohm").unwrap_or(-1.0)));
            }
        }
        rev_ok &= kr.is_some_and(|k| k > 0.0);
        pb.2 = kr;
    }
    d.checks.push(Check::new("2.5-a", !per_band.is_empty() && rev_ok && loads_short.is_empty(), if !loads_short.is_empty() { format!("the 25 and 100 ohm loads are both needed (2.5) on {}", loads_short.join(", ")) } else if rev_detail.is_empty() { "every reflected point within 10 % of the wattmeter".to_string() } else { rev_detail.join("; ") }));
    // 2.5-b: into 50 ohm, the reverse reading below 1 % of the forward reading.
    let fifty: Vec<usize> = (0..p.rows.len()).filter(|&r| matches!(p.text(r, "section"), Some("2.3") | Some("2.5")) && p.num(r, "load_ohm") == Some(50.0) && p.num(r, "raw_rev_mean").is_some() && p.num(r, "meter_fwd_mW").is_some()).collect();
    let mut b_bad = Vec::new();
    for &r in &fifty {
        let kr = band_of(r).and_then(|b| per_band.iter().find(|x| x.0 == b)).and_then(|x| x.2).unwrap_or(0.0);
        let rev = watts_mw(p.num(r, "raw_rev_mean").unwrap(), nf, kr);
        let fwd = p.num(r, "meter_fwd_mW").unwrap();
        if rev >= 0.01 * fwd {
            b_bad.push(format!("band {} drive {}: {:.2} %", band_of(r).map(|b| b as i64).unwrap_or(-1), p.num(r, "drive").unwrap_or(-1.0), 100.0 * rev / fwd));
        }
    }
    d.checks.push(Check::new("2.5-b", !fifty.is_empty() && b_bad.is_empty(), if fifty.is_empty() { "no step into 50 ohm with reverse words".to_string() } else if b_bad.is_empty() { format!("reverse below 1 % of forward on {} steps into 50 ohm", fifty.len()) } else { b_bad.join("; ") }));

    // 2.4: detector kind from the CW and two-tone readings at the same PEP.
    let mean_of = |sec: &str| -> Option<f64> {
        let x: Vec<f64> = rows_of(sec).into_iter().filter_map(|r| p.num(r, "raw_fwd_mean")).collect();
        (!x.is_empty()).then(|| x.iter().sum::<f64>() / x.len() as f64)
    };
    match (mean_of("2.4-cw"), mean_of("2.4-two_tone")) {
        (Some(cw), Some(tt)) if cw > 0.0 => {
            rows_of("2.4-cw").into_iter().chain(rows_of("2.4-two_tone")).for_each(|r| d.used_power[r] = true);
            // Power goes with the word squared (B9.3).
            let ratio = (tt / cw).powi(2);
            let kind = if ratio > 0.9 {
                Some(if fx.envelope_samples { 2 } else { 1 })
            } else if (0.4..=0.6).contains(&ratio) {
                Some(0)
            } else {
                None
            };
            d.value.detector_kind = kind.unwrap_or(0);
            d.checks.push(Check::new("2.4-a", kind.is_some(), match kind {
                Some(0) => format!("two-tone / CW {ratio:.3}: a mean detector, kind 0"),
                Some(k) => format!("two-tone / CW {ratio:.3}: a peak detector, kind {k}{}", if k == 1 { " (no envelope samples in the HIS)" } else { "" }),
                None => format!("two-tone / CW {ratio:.3}: neither peak (> 0.9) nor mean (0.4 to 0.6): stop, the readings go to ON8ST"),
            }));
        }
        (Some(cw), Some(_)) => d.checks.push(Check::new("2.4-a", false, format!("the CW rows' forward word averages {cw}: no detector reading to compare the two-tone with (a forward word of 0 under a key: the coupler or its sensor reads nothing)"))),
        (cw, tt) => d.checks.push(Check::new(
            "2.4-a",
            false,
            format!("no 2.4 readings (CW and two-tone at the same PEP): {} missing", match (cw, tt) { (None, None) => "both sections", (None, _) => "--section 2.4-cw", _ => "--section 2.4-two_tone" }),
        )),
    }

    // 2.3-b: one set if every constant of every band is within 2 % of its mean.
    if !per_band.is_empty() && per_band.iter().all(|x| x.1 > 0.0) {
        d.value.filled |= 1;
        if per_band.iter().all(|x| x.2.is_some_and(|k| k > 0.0)) {
            d.value.filled |= 2;
        }
        let set_of = |x: &(usize, f64, Option<f64>), filled: u8| Set { fwd_c1: c1_of(x.1), rev_c1: if filled & 2 != 0 { c1_of(x.2.unwrap_or(0.0)) } else { 0 }, exc_c1: 0, copied_from: None };
        let sets: Vec<Set> = per_band.iter().map(|x| set_of(x, d.value.filled)).collect();
        let mean = |f: fn(&Set) -> u32| sets.iter().map(|s| f(s) as f64).sum::<f64>() / sets.len() as f64;
        // 2.3-b over the c1 of every filled quantity: forward, and reverse from 2.5.
        let means = [mean(|s| s.fwd_c1), mean(|s| s.rev_c1)];
        let close = sets.iter().all(|s| [s.fwd_c1, s.rev_c1].iter().zip(&means).all(|(c, m)| *m == 0.0 || pct(*c as f64, *m) <= 2.0));
        d.value.sets = if close { vec![Set { fwd_c1: means[0].round() as u32, rev_c1: means[1].round() as u32, exc_c1: 0, copied_from: None }] } else { per_entry(&per_band, &sets, fx) };
        d.checks.push(Check::new("2.3-b", true, if close { format!("the constants of {} band(s) within 2 % of their mean: n = 1, the mean", per_band.len()) } else { format!("the constants differ by more than 2 %: n = {}, one set per band", per_band.len()) }));
    }

    // 2.6: the rules of Table P-2.
    let errs = d.value.rule_errors(fx.tx_band_count);
    d.checks.push(Check::new("2.6-a", errs.is_empty(), if errs.is_empty() { format!("the rules of Table P-2 hold ({} bytes)", d.value.encode().len()) } else { errs.join("; ") }));
    d
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::datafile::parse_csv;

    #[test]
    fn supply_point_lines() {
        assert_eq!(parse_supply_point("p1 supply_set_mV=11800 dmm_mV=11795").unwrap(), Some(("p1".into(), 11800, 11795)));
        assert_eq!(parse_supply_point("").unwrap(), None);
        assert!(parse_supply_point("p1 dmm_mV=11795").unwrap_err().contains("give"));
        assert!(parse_supply_point("p1 supply_set_mV=11.8 dmm_mV=1").unwrap_err().contains("millivolts"));
        assert!(parse_supply_point("p1 volts=3").unwrap_err().contains("supply_set_mV or dmm_mV"));
    }

    #[test]
    fn slopes_through_the_origin() {
        assert_eq!(slope(&[(1.0, 2.0), (2.0, 4.0)]), Some(2.0));
        assert_eq!(slope(&[(0.0, 1.0)]), None);
    }

    const N: u16 = 4000;

    /// Supply rows from c = 20 (full scale = 20 V) at the seven voltages of 2.2.
    fn supply_csv(err_mv: i64, spread: u32) -> Csv {
        let mut t = SUPPLY_COLUMNS.join(",") + "\n";
        for (i, mv) in [11800u32, 12500, 13200, 13800, 14500, 15200, 15800].iter().enumerate() {
            let raw = *mv as f64 / 1000.0 / 20.0 * N as f64;
            let dmm = *mv as i64 + if i == 3 { err_mv } else { 0 };
            t += &format!("{i}.0,s{i},{mv},{dmm},20,{raw:.2},{},{}\n", raw as u32, raw as u32 + spread);
        }
        parse_csv(&t).unwrap()
    }

    /// Power rows: two bands, forward k = 0.5 (c1 / √c2: full scale reads 0.25 W ... scaled), and
    /// reverse and exciter constants; 2.4 with a peak detector.
    fn power_csv(k_fwd: [f64; 2], drives: usize, two_tone_ratio: f64) -> Csv {
        let mut t = POWER_COLUMNS.join(",") + "\n";
        let n = N as f64;
        let (k_rev, k_exc) = (0.4, 0.1);
        let raw = |mw: f64, k: f64| (mw / 1000.0).sqrt() / k * n;
        for (b, kf) in k_fwd.iter().enumerate() {
            for i in 0..drives {
                let mw = 5_000.0 * (i + 1) as f64;
                t += &format!("1.0,2.3,{b},7100000,{},50,500,20,{mw},0,{:.2},0,0,{:.3},{:.2}\n", 20 * (i + 1), raw(mw, *kf), raw(mw / 1e4, k_rev), raw(mw, k_exc));
            }
            for load in [25, 100] {
                let (fwd, rev) = (12_500.0, 12_500.0 / 9.0);
                t += &format!("1.0,2.5,{b},7100000,40,{load},500,20,{fwd},{rev:.1},{:.2},0,0,{:.2},{:.2}\n", raw(fwd, *kf), raw(rev, k_rev), raw(fwd, k_exc));
            }
        }
        t += &format!("1.0,2.4-cw,0,7100000,50,50,500,20,25000,,{:.2},0,0,,\n", 1000.0);
        t += &format!("1.0,2.4-two_tone,0,7100000,50,50,500,20,25000,,{:.2},0,0,,\n", 1000.0 * two_tone_ratio.sqrt());
        parse_csv(&t).unwrap()
    }

    fn fixed() -> Fixed {
        Fixed { n_divisor: Some(N), coupler: Some(1), envelope_samples: false, tx_band_count: 2, zero_w: vec![] }
    }

    fn check<'a>(d: &'a Derived, id: &str) -> &'a Check {
        d.checks.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("no check {id}: {:?}", d.checks))
    }

    #[test]
    fn a_full_run_passes_with_one_set() {
        let (s, p) = (supply_csv(0, 2), power_csv([0.5, 0.505], 5, 1.0));
        let d = derive(Some(&s), Some(&p), &fixed());
        assert!(d.checks.iter().all(|c| c.pass), "{:#?}", d.checks);
        assert_eq!(d.value.supply_c, 20_000_000, "c = 20");
        assert_eq!((d.value.filled, d.value.detector_kind, d.value.coupler, d.value.n_divisor), (11, 1, 1, N), "the exciter not filled");
        assert_eq!(d.value.sets[0].exc_c1, 0);
        assert_eq!(d.value.sets.len(), 1, "1 % apart: one set");
        // c1 = k × √50, the mean of 0.5 and 0.505.
        let c1 = d.value.sets[0].fwd_c1 as f64 / 1e6;
        assert!((c1 - 0.5025 * 50f64.sqrt()).abs() < 1e-3, "{c1}");
        assert!((d.value.sets[0].rev_c1 as f64 / 1e6 - 0.4 * 50f64.sqrt()).abs() < 1e-3);
        let e = d.value.encode();
        assert_eq!(e.len(), 10 + 24);
        assert_eq!(&e[..10], &[1, 1, 11, (N >> 8) as u8, N as u8, 0x01, 0x31, 0x2d, 0x00, 1]);
        assert_eq!(&e[26..34], &[0; 8], "exciter c1 and c2 are 0");
        assert_eq!(&e[14..18], &C2.to_be_bytes());
        assert!(d.used_supply.iter().all(|u| *u) && d.used_power.iter().all(|u| *u));
        assert!(d.value.json().starts_with("{\"detector_kind\":1,\"coupler\":1,\"filled\":11,\"n_divisor\":4000,\"supply_c\":20000000,\"sets\":[{\"fwd_c1\":"));
    }

    #[test]
    fn bands_apart_give_one_set_per_band() {
        let d = derive(Some(&supply_csv(0, 2)), Some(&power_csv([0.5, 0.55], 5, 1.0)), &fixed());
        assert_eq!(d.value.sets.len(), 2);
        assert!(check(&d, "2.3-b").detail.contains("n = 2"));
        assert!(check(&d, "2.6-a").pass);
        // With three tx_band entries, two sets break the rule (and 2.3-d misses a band).
        let d = derive(Some(&supply_csv(0, 2)), Some(&power_csv([0.5, 0.55], 5, 1.0)), &Fixed { tx_band_count: 3, ..fixed() });
        assert!(!check(&d, "2.6-a").pass && !check(&d, "2.3-d").pass);
        assert!(check(&d, "2.3-d").detail.contains("not measured: band(s) [2]"), "{:?}", check(&d, "2.3-d"));
        // A third entry at 0 W (50 MHz until P-PWR-2): named, not missing, and its set is the
        // highest measured band's, marked copied_from (spec 98b5fb00).
        let d = derive(Some(&supply_csv(0, 2)), Some(&power_csv([0.5, 0.55], 5, 1.0)), &Fixed { tx_band_count: 3, zero_w: vec![2], ..fixed() });
        assert!(check(&d, "2.3-d").pass && check(&d, "2.6-a").pass, "{:?}", d.checks);
        assert!(check(&d, "2.3-d").detail.contains("2 of 2 tx_band entries with a maximum above 0 W") && check(&d, "2.3-d").detail.contains("band(s) [2] at 0 W are not keyed"));
        assert_eq!(d.value.sets.len(), 3);
        assert_eq!(d.value.sets[2], Set { copied_from: Some(1), ..d.value.sets[1] });
        assert!(d.value.json().contains(",\"copied_from\":1}"), "{}", d.value.json());
        assert_eq!(d.value.encode().len(), 10 + 24 * 3, "copied_from is not in the bytes");
        // With one set (n = 1) nothing is copied.
        let d = derive(Some(&supply_csv(0, 2)), Some(&power_csv([0.5, 0.5], 5, 1.0)), &Fixed { tx_band_count: 3, zero_w: vec![2], ..fixed() });
        assert_eq!(d.value.sets.len(), 1);
        assert!(check(&d, "2.3-d").pass && !d.value.json().contains("copied_from"));
    }

    #[test]
    fn failing_checks() {
        // No N: 2.1-N fails, and nothing is fitted as pass.
        let d = derive(Some(&supply_csv(0, 2)), Some(&power_csv([0.5, 0.5], 5, 1.0)), &Fixed { n_divisor: None, ..fixed() });
        assert!(!check(&d, "2.1-N").pass && !check(&d, "2.2-a").pass && !check(&d, "2.3-a").pass);
        // A DMM point 300 mV off at 13.8 V (limit 138 mV): 2.2-a fails, supply not filled.
        let d = derive(Some(&supply_csv(300, 2)), None, &fixed());
        assert!(!check(&d, "2.2-a").pass && check(&d, "2.2-a").detail.contains("s3 off by"), "{:?}", check(&d, "2.2-a"));
        assert_eq!(d.value.filled & 8, 0);
        // A spread of 5 counts: 2.2-b.
        assert!(!check(&derive(Some(&supply_csv(0, 5)), None, &fixed()), "2.2-b").pass);
        // 2.4 rows whose CW forward word is 0 are named as such, not as missing.
        let zero = format!("{}\n1.0,2.4-cw,0,7100000,50,50,500,20,25000,,0,0,0,,\n1.0,2.4-two_tone,0,7100000,50,50,500,20,25000,,0,0,0,,\n", POWER_COLUMNS.join(","));
        let d = derive(None, Some(&parse_csv(&zero).unwrap()), &fixed());
        assert!(check(&d, "2.4-a").detail.contains("forward word averages 0"), "{:?}", check(&d, "2.4-a"));
        // Four drive points: 2.3-d. A mean detector: kind 0. A ratio of 0.7: 2.4-a fails.
        let d = derive(None, Some(&power_csv([0.5, 0.5], 4, 0.5)), &fixed());
        assert!(!check(&d, "2.3-d").pass && check(&d, "2.4-a").pass && d.value.detector_kind == 0);
        assert!(!check(&derive(None, Some(&power_csv([0.5, 0.5], 5, 0.7)), &fixed()), "2.4-a").pass);
        // Envelope samples in the HIS: a peak detector is kind 2.
        assert_eq!(derive(None, Some(&power_csv([0.5, 0.5], 5, 1.0)), &Fixed { envelope_samples: true, ..fixed() }).value.detector_kind, 2);
        // No power CSV: 2.3-a fails and says why.
        let d = derive(Some(&supply_csv(0, 2)), None, &fixed());
        assert!(check(&d, "2.3-a").detail.contains("keyed steps"));
        // No coupler.
        assert!(!check(&derive(None, None, &Fixed { coupler: None, ..fixed() }), "2.1-coupler").pass);
    }

    #[test]
    fn a_point_off_the_law_fails_2_3_a_and_stops() {
        let mut p = power_csv([0.5, 0.5], 5, 1.0);
        let c = p.col("meter_fwd_mW").unwrap();
        p.rows[2][c] = "18000".into(); // 15 W expected
        let d = derive(None, Some(&p), &fixed());
        assert!(!check(&d, "2.3-a").pass && !check(&d, "2.3-c").pass, "{:?}", check(&d, "2.3-a"));
    }

    #[test]
    fn table_p2_rules() {
        let good = Value { detector_kind: 1, coupler: 2, filled: 15, n_divisor: 4095, supply_c: 1, sets: vec![Set { fwd_c1: 1, rev_c1: 1, exc_c1: 1, copied_from: None }] };
        assert!(good.rule_errors(4).is_empty());
        let bad = Value { detector_kind: 3, coupler: 0, filled: 0x19, n_divisor: 0, supply_c: 0, sets: vec![Set::default(); 2] };
        let e = bad.rule_errors(4).join("\n");
        for why in ["detector kind 3", "coupler 0", "filled 0b11001", "N is 0", "supply c is 0", "2 sets", "forward c1"] {
            assert!(e.contains(why), "{why}: {e}");
        }
        // An exciter not filled: its c1 and c2 are 0 in the bytes.
        let noexc = Value { filled: 11, sets: vec![Set { fwd_c1: 1, rev_c1: 1, exc_c1: 0, copied_from: None }], ..good };
        assert_eq!(&noexc.encode()[26..34], &[0; 8]);
        assert!(noexc.json().contains("\"exc_c1\":0,\"exc_c2\":0"));
    }
}
