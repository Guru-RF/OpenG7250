// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! P-SEN-2, sensor read rates, response and detection times: the derivation and checks of spec
//! analysis/measurement-protocols.md 3, and the encoding of Table P-4 (0106). Kind: board (0094
//! (b)), so the value goes into Table P-1 by a spec change: the tool prints its bytes and writes
//! nothing to the radio (0.5).
//!
//! Inputs:
//! - the `measure sensors-log` CSV with the rows of step 1 (label `3.1`: unkeyed, 10 polls a
//!   second for 60 s, while the radio reads on its own clock: during a P2 session or with the
//!   measurement flag set; spec c7d7100), which lists the sensors `GET_SENSORS_RAW` has;
//! - the operator's sensor file, a CSV with one row per sensor (`SENSOR_COLUMNS`):
//!   - `measured_us`: the scope rise time of steps 2 and 4, or the time constant of step 3;
//!   - `detection_ms`: the sensor's detection time, as fw states it for the build (step 5; the
//!     firmware judges by time, not by a count of readings);
//!   - `reaction_us` and `processing_us`: the reaction time of Table A3-2 for the limit that
//!     uses the sensor, and the firmware's processing time (check 3-a);
//!   - `raw_low` and `raw_high`: the plausible range of the sensor's raw words, a board fact
//!     from the sensor circuit and the ADC (HIS-11), low below high (0137). Every raw word step 1
//!     logged must lie in it (check 3-c, protocol 3 step 6).
//!
//! The read period (step 1, spec 6c0e125) is the largest age of the word seen over the run:
//! reply uptime less read time (0098). It approaches the period from below at 1 ms resolution
//! whatever the poll rate, so a period shorter than the poll interval is measured too (A1.10
//! caps replies at 20 a second). Where the period is longer than the poll interval, the median
//! interval between changes of the read time must agree with it within 10 %.

use crate::measure::datafile::{Check, Csv};
use crate::measure::sensorlog::{self, median};

pub const PARAMETER: &str = "P-SEN-2";
/// The label of step 1's rows in the logger's CSV.
pub const STEP1: &str = "3.1";
/// Step 1 logs for 60 s; a log shorter than this (1 s of slack) fails 3-b.
pub const MIN_SPAN_MS: f64 = 59_000.0;
pub const SENSOR_COLUMNS: [&str; 10] = ["kind", "index", "step", "measured_us", "detection_ms", "reaction_us", "processing_us", "raw_low", "raw_high", "note"];

/// One sensor's entry of Table P-4.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub kind: u8,
    pub index: u8,
    pub read_period_us: u32,
    pub response_us: u32,
    pub detection_ms: u32,
    /// The plausible range of raw words, low below high (0137).
    pub raw_low: u16,
    pub raw_high: u16,
}

/// Table P-4, P-SEN-2: count (u8), then per sensor kind, index (u8, u8), read period (u32, µs),
/// response time (u32, µs), detection time (u32, ms), plausible raw range low and high (u16,
/// u16; 0137): 18 bytes a sensor, MSB first (B2.5).
pub fn encode(e: &[Entry]) -> Vec<u8> {
    let mut v = vec![e.len() as u8];
    for s in e {
        v.extend([s.kind, s.index]);
        for x in [s.read_period_us, s.response_us, s.detection_ms] {
            v.extend(x.to_be_bytes());
        }
        v.extend(s.raw_low.to_be_bytes());
        v.extend(s.raw_high.to_be_bytes());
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
        if s.raw_low >= s.raw_high {
            out.push(format!("kind {} index {}: raw range low {} not below high {} (0137)", s.kind, s.index, s.raw_low, s.raw_high));
        }
    }
    out
}

/// The `value` object of 3.
pub fn value_json(e: &[Entry]) -> String {
    let rows: Vec<String> = e
        .iter()
        .map(|s| format!("{{\"kind\":{},\"index\":{},\"read_period_us\":{},\"response_us\":{},\"detection_ms\":{},\"raw_low\":{},\"raw_high\":{}}}", s.kind, s.index, s.read_period_us, s.response_us, s.detection_ms, s.raw_low, s.raw_high))
        .collect();
    format!("{{\"sensors\":[{}]}}", rows.join(","))
}

/// The read period of one sensor from step 1: the largest age of its word over the run, and over
/// each half (3-b); and the median interval between changes of its read time, for the
/// agreement check where the period is longer than the poll interval.
pub struct Period {
    pub max_age_ms: u32,
    pub halves_ms: (u32, u32),
    pub change_ms: Option<f64>,
    pub rows: Vec<usize>,
    /// The least and the largest raw word logged.
    pub raw: (u16, u16),
}

pub fn period(log: &Csv, kind: u8, index: u8) -> Option<Period> {
    let s = sensorlog::series(log, STEP1, kind, index);
    let mid = (s.first()?.t_ms + s.last()?.t_ms) / 2.0;
    let max = |f: &dyn Fn(&&sensorlog::Point) -> bool| s.iter().filter(f).map(|p| p.age_ms()).max();
    let mut changes: Vec<u32> = Vec::new();
    for p in &s {
        if changes.last() != Some(&p.read_ms) {
            changes.push(p.read_ms);
        }
    }
    let gaps: Vec<f64> = changes.windows(2).map(|w| w[1].wrapping_sub(w[0]) as f64).collect();
    Some(Period { max_age_ms: max(&|_| true)?, halves_ms: (max(&|p| p.t_ms <= mid)?, max(&|p| p.t_ms > mid)?), change_ms: median(&gaps), rows: s.iter().map(|p| p.row).collect(), raw: (s.iter().map(|p| p.raw).min()?, s.iter().map(|p| p.raw).max()?) })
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

fn within(a: f64, b: f64, pct: f64) -> bool {
    (a - b).abs() <= pct / 100.0 * b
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
    let (mut missing, mut unstable, mut disagree, mut slow, mut early, mut outside) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for &(k, i) in &listed {
        let name = format!("kind {k} index {i}");
        let Some(p) = period(log, k, i) else {
            unstable.push(format!("{name}: no reading in one half of step 1"));
            continue;
        };
        p.rows.iter().for_each(|&r| used_log[r] = true);
        let whole = p.max_age_ms as f64;
        if !within(p.halves_ms.0 as f64, whole, 10.0) || !within(p.halves_ms.1 as f64, whole, 10.0) {
            unstable.push(format!("{name}: {} ms over the run, halves {} and {} ms", p.max_age_ms, p.halves_ms.0, p.halves_ms.1));
        }
        if let (Some(poll), Some(change)) = (poll, p.change_ms)
            && whole > poll
            && !within(change, whole, 10.0)
        {
            disagree.push(format!("{name}: largest age {} ms, median change interval {change:.1} ms", p.max_age_ms));
        }
        let read_us = p.max_age_ms.saturating_mul(1000);
        let Some(r) = row_of(k, i) else {
            missing.push(name);
            continue;
        };
        used_sensors[r] = true;
        let (Some(measured), Some(detection)) = (sensors.num(r, "measured_us"), sensors.num(r, "detection_ms")) else {
            missing.push(format!("{name} (measured_us or detection_ms empty)"));
            continue;
        };
        let word = |c: &str| sensors.num(r, c).filter(|v| v.fract() == 0.0 && (0.0..=65_535.0).contains(v)).map(|v| v as u16);
        let (Some(raw_low), Some(raw_high)) = (word("raw_low"), word("raw_high")) else {
            missing.push(format!("{name} (raw_low or raw_high empty or not a raw word 0 to 65535)"));
            continue;
        };
        if raw_low >= raw_high {
            outside.push(format!("{name}: raw_low {raw_low} not below raw_high {raw_high}"));
        } else if p.raw.0 < raw_low || p.raw.1 > raw_high {
            outside.push(format!("{name}: raw words {} to {} logged, range {raw_low} to {raw_high}", p.raw.0, p.raw.1));
        }
        let response_us = (measured.max(0.0) + read_us as f64).round() as u32;
        let detection_ms = detection.max(0.0).round() as u32;
        if (detection_ms as u64) * 1000 < read_us as u64 {
            early.push(format!("{name}: detection {detection_ms} ms < read period {} ms", p.max_age_ms));
        }
        match (sensors.num(r, "reaction_us"), sensors.num(r, "processing_us")) {
            (Some(reaction), Some(processing)) if response_us as f64 <= reaction - processing => {}
            (Some(reaction), Some(processing)) => slow.push(format!("{name}: response {response_us} us > {reaction} - {processing} us")),
            _ => slow.push(format!("{name}: reaction_us or processing_us empty")),
        }
        entries.push(Entry { kind: k, index: i, read_period_us: read_us, response_us, detection_ms, raw_low, raw_high });
    }
    let detail = |v: &[String], ok: &str| if v.is_empty() { ok.to_string() } else { v.join("; ") };
    checks.push(Check::new("3-sensors", !listed.is_empty() && missing.is_empty(), if listed.is_empty() { "no step 1 rows (label 3.1) in the log".to_string() } else { detail(&missing, &format!("every sensor GET_SENSORS_RAW lists ({}) has its row", listed.len())) }));
    checks.push(Check::new(
        "3-b",
        !listed.is_empty() && unstable.is_empty() && span >= MIN_SPAN_MS,
        if span < MIN_SPAN_MS { format!("step 1 logged {:.1} s; it is 60 s", span / 1000.0) } else { detail(&unstable, "every read period stable within 10 % (the largest age of each half against the whole run's)") },
    ));
    checks.push(Check::new("3-agree", disagree.is_empty(), detail(&disagree, "where a read period is longer than the poll interval, the median change interval agrees with it within 10 %")));
    checks.push(Check::new("3-a", !entries.is_empty() && slow.is_empty(), detail(&slow, "every response time is within its reaction time less the processing time (Table A3-2)")));
    checks.push(Check::new("3-c", !entries.is_empty() && outside.is_empty(), detail(&outside, "every sensor has raw_low below raw_high, and every raw word of step 1 lies in its range (0137)")));
    checks.push(Check::new("3-detection", !entries.is_empty() && early.is_empty(), detail(&early, "every detection time is at least its read period (step 5)")));
    let rules = rule_errors(&entries);
    checks.push(Check::new("3-rules", rules.is_empty(), detail(&rules, "Table P-4 rules hold")));
    Derived { entries, checks, used_log, used_sensors }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::datafile::parse_csv;
    use crate::sensors::SensorRaw;

    /// A step 1 log: polls every 100 ms of the host's clock, the radio's uptime moving 101 ms a
    /// poll, so the polls fall at every phase of the reads; sensor (0,0) read every `p0` ms, (2,0)
    /// every `p2` ms (doubling after half the run when `drift`).
    fn log(secs: u32, p0: u32, p2: u32, drift: bool) -> Csv {
        let mut t = sensorlog::header() + "\n";
        for n in 0..secs * 10 {
            let up = 10_000 + n * 101;
            let p2 = if drift && n >= secs * 5 { p2 * 2 } else { p2 };
            let e = [SensorRaw { kind: 0, index: 0, raw: 100, read_ms: up - up % p0 }, SensorRaw { kind: 2, index: 0, raw: 2000, read_ms: up - up % p2 }];
            t += &sensorlog::rows(0.0, n as f64 * 100.0, STEP1, up, &e);
        }
        parse_csv(&t).unwrap()
    }

    fn sensors(rows: &str) -> Csv {
        parse_csv(&format!("{}\n{rows}", SENSOR_COLUMNS.join(","))).unwrap()
    }

    const BOTH: &str = "0,0,3.2,800,1500,1000000,1000,0,4095,forward\n2,0,3.3,4000000,3000,6000000,100000,0,4095,temperature\n";

    #[test]
    fn read_periods_from_the_largest_age() {
        let d = derive(&log(60, 500, 1000, false), &sensors(BOTH));
        assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
        // The largest age reaches the period less 1 ms (1 ms resolution, from below).
        assert_eq!(
            d.entries,
            [
                Entry { kind: 0, index: 0, read_period_us: 499_000, response_us: 499_800, detection_ms: 1500, raw_low: 0, raw_high: 4095 },
                Entry { kind: 2, index: 0, read_period_us: 999_000, response_us: 4_999_000, detection_ms: 3000, raw_low: 0, raw_high: 4095 }
            ]
        );
        assert!(d.used_log.iter().all(|u| *u) && d.used_sensors.iter().all(|u| *u));
        let b = encode(&d.entries);
        assert_eq!(b.len(), 1 + 18 * 2);
        assert_eq!(&b[..7], &[2, 0, 0, 0, 0x07, 0x9D, 0x38], "count, kind, index, 499 000 us");
        assert!(crate::json::parse(&value_json(&d.entries)).is_ok());
    }

    #[test]
    fn a_period_shorter_than_the_poll_interval_is_measured() {
        // Forward read every 10 ms, as in a session; polled every 100 ms.
        let d = derive(&log(60, 10, 1000, false), &sensors(BOTH));
        assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
        assert_eq!(d.entries[0].read_period_us, 9_000);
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
        // A sensor without its row, a response too slow for its limit, a detection time below
        // the read period.
        let d = derive(&log(60, 500, 1000, false), &sensors("0,0,3.2,9900,400,10000,1000,0,4095,\n"));
        assert!(fail(&d, "3-sensors").is_some_and(|t| t == "kind 2 index 0"), "{:?}", d.checks);
        assert!(fail(&d, "3-a").is_some_and(|t| t.contains("response 508900 us > 10000 - 1000")), "{:?}", d.checks);
        assert!(fail(&d, "3-detection").is_some_and(|t| t.contains("detection 400 ms < read period 499 ms")), "{:?}", d.checks);
        // A range the logged words leave (forward logs 100, temperature 2000), and one not given.
        let d = derive(&log(60, 500, 1000, false), &sensors("0,0,3.2,800,1500,1000000,1000,200,4095,\n2,0,3.3,4000000,3000,6000000,100000,0,1999,\n"));
        assert!(fail(&d, "3-c").is_some_and(|t| t == "kind 0 index 0: raw words 100 to 100 logged, range 200 to 4095; kind 2 index 0: raw words 2000 to 2000 logged, range 0 to 1999"), "{:?}", d.checks);
        // Low not below high: 3-c, and the Table P-4 rule.
        let d = derive(&log(60, 500, 1000, false), &sensors("0,0,3.2,800,1500,1000000,1000,4095,4095,\n2,0,3.3,4000000,3000,6000000,100000,0,4095,\n"));
        assert!(fail(&d, "3-c").is_some_and(|t| t == "kind 0 index 0: raw_low 4095 not below raw_high 4095"), "{:?}", d.checks);
        assert!(fail(&d, "3-rules").is_some_and(|t| t.contains("raw range low 4095 not below high 4095")), "{:?}", d.checks);
        let d = derive(&log(60, 500, 1000, false), &sensors("0,0,3.2,800,1500,1000000,1000,0,,\n2,0,3.3,4000000,3000,6000000,100000,0,70000,\n"));
        assert!(fail(&d, "3-sensors").is_some_and(|t| t.contains("kind 0 index 0 (raw_low or raw_high") && t.contains("kind 2 index 0 (raw_low")), "{:?}", d.checks);
        // No step 1 rows at all.
        let empty = parse_csv(&(sensorlog::header() + "\n")).unwrap();
        assert!(fail(&derive(&empty, &sensors(BOTH)), "3-sensors").is_some_and(|t| t.contains("no step 1 rows")));
    }

    #[test]
    fn the_change_interval_must_agree_with_the_age() {
        // Ages that say 499 ms, read times that change every 1000 ms: they disagree.
        let mut t = sensorlog::header() + "\n";
        for n in 0..600u32 {
            let up = 10_000 + n * 101;
            let read = up - up % 1000;
            let e = [SensorRaw { kind: 0, index: 0, raw: 1, read_ms: read }];
            t += &sensorlog::rows(0.0, n as f64 * 100.0, STEP1, read + (up % 500), &e);
        }
        let d = derive(&parse_csv(&t).unwrap(), &sensors(BOTH));
        assert!(d.checks.iter().any(|c| c.id == "3-agree" && !c.pass && c.detail.contains("median change interval 1000.0 ms")), "{:?}", d.checks);
    }

    #[test]
    fn table_p4_rules() {
        let e = Entry { kind: 0, index: 0, read_period_us: 1, response_us: 1, detection_ms: 1, raw_low: 0, raw_high: 1 };
        assert!(rule_errors(&[e]).is_empty());
        assert!(rule_errors(&[]).iter().any(|r| r.contains("1 to 255")));
        assert!(rule_errors(&[e, e]).iter().any(|r| r.contains("given twice")));
        assert!(rule_errors(&[Entry { read_period_us: 0, ..e }]).iter().any(|r| r.contains("read period 0")));
        // 0137: low below high, else 48.
        assert!(rule_errors(&[Entry { raw_low: 7, raw_high: 7, ..e }]).iter().any(|r| r.contains("raw range low 7 not below high 7")));
        assert!(rule_errors(&[Entry { raw_low: 9, raw_high: 7, ..e }]).iter().any(|r| r.contains("raw range low 9 not below high 7")));
    }

    /// The sample fw's tests/ctl_encodings.rs decodes (P_SEN_2): (0, 0) read every 1 ms, response
    /// 2 ms, detection 50 ms; (2, 0) every 100 ms, 5 s, 2 s; both with the range 0 to 4095 (0137).
    /// 18-byte entries; the string before 0137 had 14.
    #[test]
    fn the_string_fw_decodes() {
        let e = [
            Entry { kind: 0, index: 0, read_period_us: 1_000, response_us: 2_000, detection_ms: 50, raw_low: 0, raw_high: 4095 },
            Entry { kind: 2, index: 0, read_period_us: 100_000, response_us: 5_000_000, detection_ms: 2_000, raw_low: 0, raw_high: 4095 },
        ];
        assert!(rule_errors(&e).is_empty());
        let hex: String = encode(&e).iter().map(|b| format!("{b:02x}")).collect();
        assert_eq!(hex, "020000000003e8000007d00000003200000fff0200000186a0004c4b40000007d000000fff");
    }
}
