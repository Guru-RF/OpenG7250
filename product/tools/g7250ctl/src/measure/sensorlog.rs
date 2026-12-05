// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The `GET_SENSORS_RAW` logger of protocols 3 and 4 (spec analysis/measurement-protocols.md;
//! 0098): it polls the raw words at a fixed rate and writes one CSV row per sensor entry per
//! reply. It needs no secret and no P2 session, so it runs beside a keyed sweep of `measure pwr`
//! (the temperature log of 3 step 3, the forward words of 4 step 1).
//!
//! Each run carries a `label`, the protocol step it logs (for example `3.1`, `4.1 40m`, `4.2`,
//! `4.3`). The derivations of `sen2-file` and `sen3-file` select rows by it, so one CSV can hold
//! several steps.

use std::fmt::Write as _;

use crate::measure::datafile::Csv;
use crate::sensors::SensorRaw;

/// The CSV columns, in order.
pub const COLUMNS: [&str; 8] = ["unix_time", "t_ms", "label", "uptime_ms", "kind", "index", "raw", "read_ms"];

/// The header line.
pub fn header() -> String {
    COLUMNS.join(",")
}

/// The rows of one reply: `unix_time` (s, the host's clock), `t_ms` since the run's start, the
/// label, the reply's uptime, then each entry.
pub fn rows(unix_time: f64, t_ms: f64, label: &str, uptime_ms: u32, entries: &[SensorRaw]) -> String {
    let mut s = String::new();
    for e in entries {
        let _ = writeln!(s, "{unix_time:.3},{t_ms:.1},{},{uptime_ms},{},{},{},{}", csv_text(label), e.kind, e.index, e.raw, e.read_ms);
    }
    s
}

/// A text cell: quoted when it holds a comma or a quote.
fn csv_text(v: &str) -> String {
    if v.contains([',', '"']) { format!("\"{}\"", v.replace('"', "\"\"")) } else { v.to_string() }
}

/// One logged reading of one sensor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// The CSV row it came from.
    pub row: usize,
    pub t_ms: f64,
    /// The reply's uptime, ms.
    pub uptime_ms: u32,
    pub raw: u16,
    pub read_ms: u32,
}

impl Point {
    /// How old the word was when the reply went: the reply's uptime less the entry's read time
    /// (0098), ms.
    pub fn age_ms(&self) -> u32 {
        self.uptime_ms.wrapping_sub(self.read_ms)
    }
}

/// The readings of sensor (`kind`, `index`) in the rows labelled `label`, in time order.
pub fn series(csv: &Csv, label: &str, kind: u8, index: u8) -> Vec<Point> {
    let mut v: Vec<Point> = (0..csv.rows.len())
        .filter(|&r| csv.text(r, "label") == Some(label) && csv.num(r, "kind") == Some(kind as f64) && csv.num(r, "index") == Some(index as f64))
        .filter_map(|r| Some(Point { row: r, t_ms: csv.num(r, "t_ms")?, uptime_ms: csv.num(r, "uptime_ms")? as u32, raw: csv.num(r, "raw")? as u16, read_ms: csv.num(r, "read_ms")? as u32 }))
        .collect();
    v.sort_by(|a, b| a.t_ms.total_cmp(&b.t_ms));
    v
}

/// The (kind, index) pairs that appear in the rows labelled `label`, in order of first sight.
pub fn sensors(csv: &Csv, label: &str) -> Vec<(u8, u8)> {
    let mut out: Vec<(u8, u8)> = Vec::new();
    for r in 0..csv.rows.len() {
        if csv.text(r, "label") != Some(label) {
            continue;
        }
        if let (Some(k), Some(i)) = (csv.num(r, "kind"), csv.num(r, "index"))
            && !out.contains(&(k as u8, i as u8))
        {
            out.push((k as u8, i as u8));
        }
    }
    out
}

/// The span of the rows labelled `label`, in ms (last `t_ms` less the first); 0 with fewer than
/// two rows.
pub fn span_ms(csv: &Csv, label: &str) -> f64 {
    let t: Vec<f64> = (0..csv.rows.len()).filter(|&r| csv.text(r, "label") == Some(label)).filter_map(|r| csv.num(r, "t_ms")).collect();
    match (t.iter().copied().reduce(f64::min), t.iter().copied().reduce(f64::max)) {
        (Some(a), Some(b)) => b - a,
        _ => 0.0,
    }
}

/// Mean and sample standard deviation; None for fewer than two values.
pub fn mean_sd(v: &[f64]) -> Option<(f64, f64)> {
    if v.len() < 2 {
        return None;
    }
    let n = v.len() as f64;
    let m = v.iter().sum::<f64>() / n;
    let var = v.iter().map(|x| (x - m).powi(2)).sum::<f64>() / (n - 1.0);
    Some((m, var.sqrt()))
}

/// The median; None for an empty slice.
pub fn median(v: &[f64]) -> Option<f64> {
    if v.is_empty() {
        return None;
    }
    let mut s = v.to_vec();
    s.sort_by(f64::total_cmp);
    let n = s.len();
    Some(if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::datafile::parse_csv;

    #[test]
    fn rows_parse_back_by_label_and_sensor() {
        let e = [SensorRaw { kind: 0, index: 0, raw: 100, read_ms: 1000 }, SensorRaw { kind: 2, index: 0, raw: 2000, read_ms: 990 }];
        let mut text = header() + "\n";
        text += &rows(1_797_328_800.0, 0.0, "3.1", 1005, &e);
        text += &rows(1_797_328_800.1, 100.0, "3.1", 1105, &[SensorRaw { kind: 0, index: 0, raw: 101, read_ms: 1100 }]);
        text += &rows(1_797_328_800.2, 200.0, "4.1 40m, keyed", 1205, &[SensorRaw { kind: 0, index: 0, raw: 300, read_ms: 1200 }]);
        let c = parse_csv(&text).unwrap();
        assert_eq!(c.header, COLUMNS.map(String::from).to_vec());
        let s = series(&c, "3.1", 0, 0);
        assert_eq!(s.iter().map(|p| (p.raw, p.read_ms)).collect::<Vec<_>>(), [(100, 1000), (101, 1100)]);
        assert_eq!(sensors(&c, "3.1"), [(0, 0), (2, 0)]);
        assert_eq!(series(&c, "4.1 40m, keyed", 0, 0)[0].raw, 300, "a label with a comma is quoted");
        assert_eq!(span_ms(&c, "3.1"), 100.0);
        assert_eq!(span_ms(&c, "none"), 0.0);
    }

    #[test]
    fn statistics() {
        assert_eq!(median(&[3.0, 1.0, 2.0]), Some(2.0));
        assert_eq!(median(&[4.0, 1.0, 2.0, 3.0]), Some(2.5));
        assert_eq!(median(&[]), None);
        let (m, sd) = mean_sd(&[2.0, 4.0, 4.0, 4.0, 5.0, 5.0, 7.0, 9.0]).unwrap();
        assert!((m - 5.0).abs() < 1e-12 && (sd - 2.138).abs() < 1e-3, "{m} {sd}");
        assert_eq!(mean_sd(&[1.0]), None);
    }
}
