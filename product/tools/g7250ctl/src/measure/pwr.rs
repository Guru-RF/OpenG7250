// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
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

/// 0105 item 4: before P-PWR-1 exists, a keyed sweep starts at 10 % of full scale.
pub const FIRST_DRIVE_MAX: u8 = 25;

/// The sections of the protocols file a keyed sweep can log; `2.4-two_tone` keys the two-tone
/// signal, every other one CW.
pub const SECTIONS: [&str; 5] = ["2.3", "2.4-cw", "2.4-two_tone", "2.5", "6.2"];

/// The keyed grid rules: on each frequency the drives rise, and the first is at most 10 % of full
/// scale (0105 item 4); a frequency whose band maximum is 0 W (50 MHz until P-PWR-2) is not keyed.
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
            return Err(format!("{} Hz: the band maximum is 0 W in the record (50 MHz until P-PWR-2, 0079): not keyed", s.duc_hz));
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
    h.extend(["band_limit_mW".to_string(), "note".into()]);
    h.join(",")
}

/// The operator's wattmeter reading after a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Meter {
    pub fwd_mw: f64,
    pub rev_mw: Option<f64>,
}

/// `fwd_mW=VALUE [rev_mW=VALUE]`; `q` stops the sweep (`Ok(None)`).
pub fn parse_meter(line: &str) -> Result<Option<Meter>, String> {
    let line = line.trim();
    if line == "q" {
        return Ok(None);
    }
    let (mut fwd, mut rev) = (None, None);
    for w in line.split_whitespace() {
        let (k, v) = w.split_once('=').ok_or(format!("{w}: expected fwd_mW=VALUE [rev_mW=VALUE], or q"))?;
        let x = v.parse::<f64>().ok().filter(|x| x.is_finite() && *x >= 0.0).ok_or(format!("{k}={v}: mW, 0 or more"))?;
        match k {
            "fwd_mW" => fwd = Some(x),
            "rev_mW" => rev = Some(x),
            _ => return Err(format!("{k}: fwd_mW or rev_mW")),
        }
    }
    Ok(Some(Meter { fwd_mw: fwd.ok_or("fwd_mW= is needed")?, rev_mw: rev }))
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
    f.extend(regs::TELEMETRY.iter().chain(&STATE).map(|a| match c.registers.get(a) {
        None => String::new(),
        Some(v) if regs::TELEMETRY[..7].contains(a) => (*v as i32).to_string(),
        Some(v) => format!("0x{v:08x}"),
    }));
    f.push(r.limit_mw.map(|l| l.to_string()).unwrap_or_default());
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

fn read_meter(s: &mut Session, lines: &Receiver<String>, say: &mut dyn FnMut(&str)) -> io::Result<Option<Meter>> {
    loop {
        say("wattmeter: fwd_mW=VALUE [rev_mW=VALUE], or q to stop> ");
        let line = loop {
            match lines.try_recv() {
                Ok(l) => break Some(l),
                // PTT is clear here: the session only keeps its keepalive.
                Err(TryRecvError::Empty) => s.pump(Instant::now() + Duration::from_millis(50), &mut |_| {})?,
                Err(TryRecvError::Disconnected) => break None,
            }
        };
        let Some(line) = line else { return Ok(None) };
        match parse_meter(&line) {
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
                // The words of the key once settled: from SETTLE after the PTT edge (the end of
                // the key less how long PTT was set) to the end; the rise is left out.
                let edge = Instant::now().checked_sub(keyed);
                if let Some(e) = edge {
                    key_words = seen.iter().map(|(t, h)| (if *t >= e { (*t - e).as_secs_f64() } else { -(e - *t).as_secs_f64() } * 1e3, *h)).collect();
                }
                let from = edge.map(|edge| edge + SETTLE);
                let mut words = [Stats::default(); 5];
                let mut overloads = 0;
                for (_, h) in seen.iter().filter(|(t, _)| from.is_none_or(|f| *t >= f)) {
                    for (k, v) in [h.forward_power, h.reverse_power, h.exciter_power, h.supply, h.adc0_max].into_iter().enumerate() {
                        words[k].add(v);
                    }
                    overloads += h.adc0_overload as u32;
                }
                sum.keyed_steps += 1;
                c.words = words;
                c.overloads = overloads;
                c.registers = s.read_ro(&regs::TELEMETRY, Duration::from_millis(600))?;
                say(&format!("{} Hz drive {}: keyed {} ms\n", step.duc_hz, step.drive, keyed.as_millis()));
                (Some(keyed), c)
            }
        };
        let supply = c.words[3];
        c.registers.extend(s.read_ro(&STATE, Duration::from_millis(600))?);
        let why = fault(&c.registers, keyed.is_some());
        let m = match (&why, meter) {
            (None, Some(lines)) => match read_meter(s, lines, say)? {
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
        let note = match (&why, swr, at_limit) {
            (Some(w), _, _) => format!("STOP: {w}"),
            (None, true, _) => "STOP: SWR above 2 into 50 ohm on the wattmeter".to_string(),
            (None, false, true) => "band limit reached: the higher drives of this frequency are skipped".to_string(),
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
    }

    #[test]
    fn meter_lines() {
        assert_eq!(parse_meter("fwd_mW=12500 rev_mW=10").unwrap(), Some(Meter { fwd_mw: 12500.0, rev_mw: Some(10.0) }));
        assert_eq!(parse_meter("fwd_mW=0").unwrap(), Some(Meter { fwd_mw: 0.0, rev_mw: None }));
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
        let r = Row { unix_time: 1.0, section: "2.3", band: Some(0), step: Step { duc_hz: 7_100_000, drive: 9 }, load_ohm: 50, keyed: Some(Duration::from_millis(500)), meter: Some(Meter { fwd_mw: 5000.0, rev_mw: None }), capture: &c, supply: Stats::default(), limit_mw: Some(100_000), note: "a, b" };
        let row = csv_row(&r);
        let h = csv_header();
        assert!(h.starts_with(&POWER_COLUMNS.join(",")) && h.ends_with(",band_limit_mW,note"), "{h}");
        assert_eq!(row.matches(',').count() - 1, h.matches(',').count(), "the quoted note holds one comma: {row}");
        assert!(row.starts_with("1.000,2.3,0,7100000,9,50,500,0,5000,,"), "{row}");
        assert!(row.ends_with(",100000,\"a, b\""), "{row}");
    }
}
