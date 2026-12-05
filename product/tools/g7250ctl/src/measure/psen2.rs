// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! P-SEN-2, sensor read rates, response and detection times: the derivation and checks of spec
//! analysis/measurement-protocols.md 3, and the encoding of Table P-4 (0106). Kind: board (0094
//! (b)), so the value goes into Table P-1 by a spec change: the tool prints its bytes and writes
//! nothing to the radio (0.5).
//!
//! Inputs:
//! - the `measure sensors-log` CSV with the rows of step 1 (label `3.1`: unkeyed, 10 polls a
//!   second for 60 s), which lists the sensors `GET_SENSORS_RAW` has;
//! - the operator's sensor file, a CSV with one row per sensor (`SENSOR_COLUMNS`):
//!   - `measured_us`: the scope rise time of steps 2 and 4, or the time constant of step 3;
//!   - `detection_readings`: the readings fw's build needs to judge a sensor missing, stuck or
//!     out of range (step 5, stated by fw);
//!   - `reaction_us` and `processing_us`: the reaction time of Table A3-2 for the limit that
//!     uses the sensor, and the firmware's processing time (check 3-a).

use crate::measure::datafile::{Check, Csv};
use crate::measure::sensorlog::{self, median};

pub const PARAMETER: &str = "P-SEN-2";
/// The label of step 1's rows in the logger's CSV.
pub const STEP1: &str = "3.1";
/// Step 1 logs for 60 s; a log shorter than this (1 s of slack) fails 3-b.
pub const MIN_SPAN_MS: f64 = 59_000.0;
pub const SENSOR_COLUMNS: [&str; 8] = ["kind", "index", "step", "measured_us", "detection_readings", "reaction_us", "processing_us", "note"];

/// One sensor's entry of Table P-4.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub kind: u8,
    pub index: u8,
    pub read_period_us: u32,
    pub response_us: u32,
    pub detection_ms: u32,
}

/// Table P-4, P-SEN-2: count (u8), then per sensor kind, index (u8, u8), read period (u32, µs),
/// response time (u32, µs), detection time (u32, ms); MSB first (B2.5).
pub fn encode(e: &[Entry]) -> Vec<u8> {
    let mut v = vec![e.len() as u8];
    for s in e {
        v.extend([s.kind, s.index]);
        for x in [s.read_period_us, s.response_us, s.detection_ms] {
            v.extend(x.to_be_bytes());
        }
    }
    v
}

/// The rules of Table P-4 for P-SEN-2; each broken rule is one line (a radio answers 48).
pub fn rule_errors(e: &[Entry]) -> Vec<String> {
    let mut out = Vec::new();
    if e.is_empty() || e.len() > 255 {
        out.push(format!("{} sensors: 1 to 255", e.len()));
    }
    for (i, s) in e.iter().enumerate() {
        if e[..i].iter().any(|t| (t.kind, t.index) == (s.kind, s.index)) {
            out.push(format!("kind {} index {} given twice", s.kind, s.index));
        }
        for (v, what) in [(s.read_period_us, "read period"), (s.response_us, "response time"), (s.detection_ms, "detection time")] {
            if v == 0 {
                out.push(format!("kind {} index {}: {what} 0; each is above 0", s.kind, s.index));
            }
        }
    }
    out
}

/// The `value` object of 3.
pub fn value_json(e: &[Entry]) -> String {
    let rows: Vec<String> = e
        .iter()
        .map(|s| format!("{{\"kind\":{},\"index\":{},\"read_period_us\":{},\"response_us\":{},\"detection_ms\":{}}}", s.kind, s.index, s.read_period_us, s.response_us, s.detection_ms))
        .collect();
    format!("{{\"sensors\":[{}]}}", rows.join(","))
}

/// The read period of one sensor from step 1: the median interval between successive changes of
/// its read time (in the radio's uptime, ms), with the medians of the run's two halves for 3-b.
pub struct Period {
    pub median_ms: f64,
    pub halves_ms: (f64, f64),
    pub changes: usize,
    pub rows: Vec<usize>,
}

pub fn period(log: &Csv, kind: u8, index: u8) -> Option<Period> {
    let s = sensorlog::series(log, STEP1, kind, index);
    let mut changes: Vec<(f64, u32)> = Vec::new();
    for p in &s {
        if changes.last().is_none_or(|c| c.1 != p.read_ms) {
            changes.push((p.t_ms, p.read_ms));
        }
    }
    let gaps: Vec<(f64, f64)> = changes.windows(2).map(|w| (w[1].0, w[1].1.wrapping_sub(w[0].1) as f64)).collect();
    let all: Vec<f64> = gaps.iter().map(|g| g.1).collect();
    let mid = (s.first()?.t_ms + s.last()?.t_ms) / 2.0;
    let first: Vec<f64> = gaps.iter().filter(|g| g.0 <= mid).map(|g| g.1).collect();
    let second: Vec<f64> = gaps.iter().filter(|g| g.0 > mid).map(|g| g.1).collect();
    Some(Period { median_ms: median(&all)?, halves_ms: (median(&first)?, median(&second)?), changes: changes.len(), rows: s.iter().map(|p| p.row).collect() })
}

/// The poll period of step 1: the median interval between successive polls (distinct `t_ms`).
pub fn poll_ms(log: &Csv) -> Option<f64> {
    let mut t: Vec<f64> = (0..log.rows.len()).filter(|&r| log.text(r, "label") == Some(STEP1)).filter_map(|r| log.num(r, "t_ms")).collect();
    t.sort_by(f64::total_cmp);
    t.dedup();
    median(&t.windows(2).map(|w| w[1] - w[0]).collect::<Vec<_>>())
}

pub struct Derived {
    pub entries: Vec<Entry>,
    pub checks: Vec<Check>,
    pub used_log: Vec<bool>,
    pub used_sensors: Vec<bool>,
}

pub fn derive(log: &Csv, sensors: &Csv) -> Derived {
    let mut checks = Vec::new();
    let mut used_log = vec![false; log.rows.len()];
    let mut used_sensors = vec![false; sensors.rows.len()];
    let listed = sensorlog::sensors(log, STEP1);
    let span = sensorlog::span_ms(log, STEP1);
    let poll = poll_ms(log);
    let row_of = |k: u8, i: u8| (0..sensors.rows.len()).find(|&r| sensors.num(r, "kind") == Some(k as f64) && sensors.num(r, "index") == Some(i as f64));
    let mut entries = Vec::new();
    let (mut missing, mut unstable, mut unresolved, mut slow) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for &(k, i) in &listed {
        let name = format!("kind {k} index {i}");
        let Some(p) = period(log, k, i) else {
            unstable.push(format!("{name}: too few changes of its read time in step 1"));
            continue;
        };
        p.rows.iter().for_each(|&r| used_log[r] = true);
        let read_us = (p.median_ms * 1000.0).round() as u32;
        if (p.halves_ms.0 - p.median_ms).abs() > 0.1 * p.median_ms || (p.halves_ms.1 - p.median_ms).abs() > 0.1 * p.median_ms {
            unstable.push(format!("{name}: {:.1} ms overall, halves {:.1} and {:.1} ms", p.median_ms, p.halves_ms.0, p.halves_ms.1));
        }
        if let Some(poll) = poll
            && p.median_ms <= 1.5 * poll
        {
            unresolved.push(format!("{name}: {:.1} ms at a poll period of {poll:.1} ms", p.median_ms));
        }
        let Some(r) = row_of(k, i) else {
            missing.push(name);
            continue;
        };
        used_sensors[r] = true;
        let (Some(measured), Some(readings)) = (sensors.num(r, "measured_us"), sensors.num(r, "detection_readings")) else {
            missing.push(format!("{name} (measured_us or detection_readings empty)"));
            continue;
        };
        let response_us = (measured.max(0.0) + read_us as f64).round() as u32;
        let detection_ms = (read_us as f64 * readings.max(0.0) / 1000.0).ceil() as u32;
        match (sensors.num(r, "reaction_us"), sensors.num(r, "processing_us")) {
            (Some(reaction), Some(processing)) if response_us as f64 <= reaction - processing => {}
            (Some(reaction), Some(processing)) => slow.push(format!("{name}: response {response_us} us > {reaction} - {processing} us")),
            _ => slow.push(format!("{name}: reaction_us or processing_us empty")),
        }
        entries.push(Entry { kind: k, index: i, read_period_us: read_us, response_us, detection_ms });
    }
    let detail = |v: &[String], ok: &str| if v.is_empty() { ok.to_string() } else { v.join("; ") };
    checks.push(Check::new("3-sensors", !listed.is_empty() && missing.is_empty(), if listed.is_empty() { "no step 1 rows (label 3.1) in the log".to_string() } else { detail(&missing, &format!("every sensor GET_SENSORS_RAW lists ({}) has its row", listed.len())) }));
    checks.push(Check::new(
        "3-b",
        !listed.is_empty() && unstable.is_empty() && span >= MIN_SPAN_MS,
        if span < MIN_SPAN_MS { format!("step 1 logged {:.1} s; it is 60 s", span / 1000.0) } else { detail(&unstable, "every read period stable within 10 % (each half of the 60 s against the whole)") },
    ));
    checks.push(Check::new(
        "3-poll",
        unresolved.is_empty(),
        detail(&unresolved, "every read period is longer than 1.5 poll periods, so the poll rate resolves it"),
    ));
    checks.push(Check::new("3-a", !entries.is_empty() && slow.is_empty(), detail(&slow, "every response time is within its reaction time less the processing time (Table A3-2)")));
    let rules = rule_errors(&entries);
    checks.push(Check::new("3-rules", rules.is_empty(), detail(&rules, "Table P-4 rules hold")));
    Derived { entries, checks, used_log, used_sensors }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::datafile::parse_csv;
    use crate::sensors::SensorRaw;

    /// A step 1 log: 10 polls a second for `secs`; sensor (0,0) read every `p0` ms, (2,0) every
    /// `p2` ms (its period doubling after half the run when `drift`).
    fn log(secs: u32, p0: u32, p2: u32, drift: bool) -> Csv {
        let mut t = sensorlog::header() + "\n";
        for n in 0..secs * 10 {
            let up = 10_000 + n * 100;
            let p2 = if drift && n >= secs * 5 { p2 * 2 } else { p2 };
            let e = [SensorRaw { kind: 0, index: 0, raw: 100, read_ms: up - up % p0 }, SensorRaw { kind: 2, index: 0, raw: 2000, read_ms: up - up % p2 }];
            t += &sensorlog::rows(0.0, n as f64 * 100.0, STEP1, up, &e);
        }
        parse_csv(&t).unwrap()
    }

    fn sensors(rows: &str) -> Csv {
        parse_csv(&format!("{}\n{rows}", SENSOR_COLUMNS.join(","))).unwrap()
    }

    const BOTH: &str = "0,0,3.2,800,3,1000000,1000,forward\n2,0,3.3,4000000,3,6000000,100000,temperature\n";

    #[test]
    fn read_periods_responses_and_detection() {
        let d = derive(&log(60, 500, 1000, false), &sensors(BOTH));
        assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
        assert_eq!(d.entries, [Entry { kind: 0, index: 0, read_period_us: 500_000, response_us: 500_800, detection_ms: 1500 }, Entry { kind: 2, index: 0, read_period_us: 1_000_000, response_us: 5_000_000, detection_ms: 3000 }]);
        assert!(d.used_log.iter().all(|u| *u) && d.used_sensors.iter().all(|u| *u));
        let b = encode(&d.entries);
        assert_eq!(b.len(), 1 + 14 * 2);
        assert_eq!(&b[..7], &[2, 0, 0, 0, 0x07, 0xA1, 0x20], "count, kind, index, 500 000 us");
        assert!(crate::json::parse(&value_json(&d.entries)).is_ok());
    }

    #[test]
    fn the_checks_fail_where_they_should() {
        let fail = |d: &Derived, id: &str| d.checks.iter().find(|c| c.id == id).map(|c| (!c.pass).then(|| c.detail.clone())).unwrap();
        // A read period that doubles halfway: 3-b.
        let d = derive(&log(60, 500, 1000, true), &sensors(BOTH));
        assert!(fail(&d, "3-b").is_some_and(|t| t.contains("kind 2 index 0")), "{:?}", d.checks);
        // 30 s logged: 3-b.
        let d = derive(&log(30, 500, 1000, false), &sensors(BOTH));
        assert!(fail(&d, "3-b").is_some_and(|t| t.contains("logged 29.9 s")), "{:?}", d.checks);
        // A sensor read every 100 ms, polled every 100 ms: not resolved.
        let d = derive(&log(60, 100, 1000, false), &sensors(BOTH));
        assert!(fail(&d, "3-poll").is_some_and(|t| t.contains("kind 0 index 0")), "{:?}", d.checks);
        // A sensor without its row, and a response too slow for its limit.
        let d = derive(&log(60, 500, 1000, false), &sensors("0,0,3.2,9900,3,10000,1000,\n"));
        assert!(fail(&d, "3-sensors").is_some_and(|t| t == "kind 2 index 0"), "{:?}", d.checks);
        assert!(fail(&d, "3-a").is_some_and(|t| t.contains("response 509900 us > 10000 - 1000")), "{:?}", d.checks);
        // No step 1 rows at all.
        let empty = parse_csv(&(sensorlog::header() + "\n")).unwrap();
        assert!(fail(&derive(&empty, &sensors(BOTH)), "3-sensors").is_some_and(|t| t.contains("no step 1 rows")));
    }

    #[test]
    fn table_p4_rules() {
        let e = Entry { kind: 0, index: 0, read_period_us: 1, response_us: 1, detection_ms: 1 };
        assert!(rule_errors(&[e]).is_empty());
        assert!(rule_errors(&[]).iter().any(|r| r.contains("1 to 255")));
        assert!(rule_errors(&[e, e]).iter().any(|r| r.contains("given twice")));
        assert!(rule_errors(&[Entry { read_period_us: 0, ..e }]).iter().any(|r| r.contains("read period 0")));
    }
}
