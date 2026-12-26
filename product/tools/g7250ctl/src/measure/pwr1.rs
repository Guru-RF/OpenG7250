// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The P-PWR-1 data file, drive to forward power (spec analysis/measurement-protocols.md 6.2,
//! spec/draft 6c0e125; the encoding of Table P-4, 0106): from the CSVs of the keyed
//! sweeps (`measure pwr --section 6.2`), the mean power per drive and band, the checks of 6.2,
//! and the bytes.
//!
//! A row is used when it is a 6.2 step that was keyed, has a wattmeter reading, did not stop
//! the sweep, and was not limited by the radio ("a point the cap stops is left out"). A drive
//! read more than once in a set enters the value as the mean of its readings (6.2).

use std::collections::BTreeMap;

use super::datafile::{Check, Csv};
use super::pwr::Band;

pub const PARAMETER: &str = "P-PWR-1";
/// Table P-4: 2 to 32 points per set.
pub const POINTS: std::ops::RangeInclusive<usize> = 2..=32;
/// 6.2-b and 6.2-c: within 5 %.
pub const TOLERANCE_PCT: f64 = 5.0;

/// One set: (drive, power in mW), drives increasing.
pub type Set = Vec<(u8, u32)>;

/// The `value` object of 6.2; `copied[i]` names the band set i was copied from (6.2-e, a 0 W
/// entry with one set per band; spec 6670be7e). Not in the bytes.
pub fn value_json(sets: &[Set], copied: &[Option<usize>]) -> String {
    let s: Vec<String> = sets
        .iter()
        .enumerate()
        .map(|(i, set)| {
            let from = copied.get(i).copied().flatten().map_or(String::new(), |b| format!(",\"copied_from\":{b}"));
            format!("{{\"points\":[{}]{from}}}", set.iter().map(|(d, p)| format!("{{\"drive\":{d},\"power_mw\":{p}}}")).collect::<Vec<_>>().join(","))
        })
        .collect();
    format!("{{\"sets\":[{}]}}", s.join(","))
}

/// Table P-4: n (u8); per set k (u8), then k × (drive u8, power u32), MSB first.
pub fn encode(sets: &[Set]) -> Vec<u8> {
    let mut v = vec![sets.len() as u8];
    for s in sets {
        v.push(s.len() as u8);
        for (d, p) in s {
            v.push(*d);
            v.extend(p.to_be_bytes());
        }
    }
    v
}

pub fn rule_errors(sets: &[Set], tx_band_count: usize) -> Vec<String> {
    let mut e = Vec::new();
    if !(sets.len() == 1 || (sets.len() == tx_band_count && tx_band_count > 0)) {
        e.push(format!("{} sets: 1 or tx_band_count ({tx_band_count})", sets.len()));
    }
    for (i, s) in sets.iter().enumerate() {
        if !POINTS.contains(&s.len()) {
            e.push(format!("set {i}: {} points, 2 to 32", s.len()));
        }
        if s.windows(2).any(|w| w[1].0 <= w[0].0) {
            e.push(format!("set {i}: the drives do not increase"));
        }
    }
    e
}

/// A row of a sweep file that the derivation uses.
fn usable(c: &Csv, r: usize) -> bool {
    let reg = |name: &str| c.text(r, name).and_then(|v| u32::from_str_radix(v.trim_start_matches("0x"), 16).ok());
    c.text(r, "section") == Some("6.2")
        && c.num(r, "keyed_ms").is_some_and(|k| k > 0.0)
        && c.num(r, "meter_fwd_mW").is_some()
        && c.num(r, "band_index").is_some()
        && c.num(r, "drive").is_some()
        && !c.text(r, "note").unwrap_or("").starts_with("STOP")
        && !reg("tx_state").is_some_and(|v| v & 4 != 0)
        && !reg("limit_status").is_some_and(|v| v & 0xFFFF != 0)
}

pub struct Derived {
    pub sets: Vec<Set>,
    /// Per set: the band it was copied from (a 0 W entry with one set per band), else None.
    pub copied: Vec<Option<usize>>,
    pub checks: Vec<Check>,
    /// Per file, per row: used.
    pub used: Vec<Vec<bool>>,
}

fn pct(a: f64, mean: f64) -> f64 {
    if mean == 0.0 { if a == 0.0 { 0.0 } else { f64::INFINITY } } else { 100.0 * (a - mean).abs() / mean }
}

pub fn derive(files: &[Csv], bands: &[Band]) -> Derived {
    let mut checks = Vec::new();
    // band -> drive -> readings (mW)
    let mut read: BTreeMap<usize, BTreeMap<u8, Vec<f64>>> = BTreeMap::new();
    let used: Vec<Vec<bool>> = files
        .iter()
        .map(|c| {
            (0..c.rows.len())
                .map(|r| {
                    let u = usable(c, r);
                    if u {
                        read.entry(c.num(r, "band_index").unwrap() as usize).or_default().entry(c.num(r, "drive").unwrap() as u8).or_default().push(c.num(r, "meter_fwd_mW").unwrap());
                    }
                    u
                })
                .collect()
        })
        .collect();
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    let per_band: BTreeMap<usize, Vec<(u8, f64)>> = read.iter().map(|(b, d)| (*b, d.iter().map(|(dr, v)| (*dr, mean(v))).collect())).collect();

    // 6.2-a: power increases with drive.
    let flat: Vec<String> = per_band.iter().filter(|(_, pts)| pts.windows(2).any(|w| w[1].1 <= w[0].1)).map(|(b, _)| format!("band {b}")).collect();
    checks.push(Check::new("6.2-a", !per_band.is_empty() && flat.is_empty(), if per_band.is_empty() { "no usable 6.2 step".to_string() } else if flat.is_empty() { "power increases with drive on every band".to_string() } else { format!("power does not increase with drive on {}", flat.join(", ")) }));

    // 6.2-b: every point read at least twice, each reading within 5 % of the point's mean.
    let mut bad = Vec::new();
    for (b, d) in &read {
        for (dr, v) in d {
            let m = mean(v);
            if v.len() < 2 {
                bad.push(format!("band {b} drive {dr}: read once"));
            } else if let Some(x) = v.iter().find(|x| pct(**x, m) > TOLERANCE_PCT) {
                bad.push(format!("band {b} drive {dr}: {x} mW is {:.1} % from the mean {m:.0}", pct(*x, m)));
            }
        }
    }
    checks.push(Check::new("6.2-b", !read.is_empty() && bad.is_empty(), if bad.is_empty() { "every point repeats within 5 % on a second run".to_string() } else { bad.join("; ") }));

    // 6.2-d: every tx_band entry with a maximum above 0 W has points.
    let missing: Vec<String> = bands.iter().enumerate().filter(|(i, b)| b.max_mw > 0 && !per_band.contains_key(i)).map(|(i, _)| format!("band {i}")).collect();
    let zero: Vec<usize> = bands.iter().enumerate().filter(|(_, b)| b.max_mw == 0).map(|(i, _)| i).collect();
    checks.push(Check::new("6.2-d", missing.is_empty() && !per_band.is_empty(), {
        let mut s = if missing.is_empty() { format!("every tx_band entry with a maximum above 0 W has points ({} bands)", per_band.len()) } else { format!("no points on {}", missing.join(", ")) };
        if !zero.is_empty() {
            s += &format!("; band(s) {zero:?} at 0 W are not keyed (50 MHz until P-PWR-2)");
        }
        s
    }));

    // 6.2-c: one set if every band is within 5 % of the mean over the bands at every point.
    let to_set = |pts: &[(u8, f64)]| -> Set { pts.iter().map(|(d, p)| (*d, p.round().clamp(0.0, u32::MAX as f64) as u32)).collect() };
    let drives: Vec<Vec<u8>> = per_band.values().map(|p| p.iter().map(|x| x.0).collect()).collect();
    let same_drives = drives.windows(2).all(|w| w[0] == w[1]);
    // One set per band, in tx_band order: a 0 W entry takes the highest measured band's set,
    // marked copied_from, so there are tx_band_count sets (6.2-e, spec 6670be7e; O5).
    let per_entry = |own: Vec<Set>| -> (Vec<Set>, Vec<Option<usize>>) {
        let keys: Vec<usize> = per_band.keys().copied().collect();
        let highest = keys.last().copied();
        let mut out = (Vec::new(), Vec::new());
        for (b, band) in bands.iter().enumerate() {
            if let Some(i) = keys.iter().position(|k| *k == b) {
                out.0.push(own[i].clone());
                out.1.push(None);
            } else if band.max_mw == 0
                && let Some(h) = highest
            {
                out.0.push(own[keys.len() - 1].clone());
                out.1.push(Some(h));
            }
        }
        out
    };
    let sets = if per_band.is_empty() {
        Vec::new()
    } else if same_drives {
        let pts: Vec<(u8, f64)> = drives[0].iter().enumerate().map(|(i, d)| (*d, per_band.values().map(|p| p[i].1).sum::<f64>() / per_band.len() as f64)).collect();
        let close = per_band.values().all(|p| p.iter().zip(&pts).all(|(a, m)| pct(a.1, m.1) <= TOLERANCE_PCT));
        checks.push(Check::new("6.2-c", true, if close { format!("the {} band(s) within 5 % of their mean at every point: n = 1", per_band.len()) } else { format!("the bands differ by more than 5 %: n = {}, one set per band", per_band.len()) }));
        if close { vec![to_set(&pts)] } else { per_band.values().map(|p| to_set(p)).collect() }
    } else {
        checks.push(Check::new("6.2-c", true, format!("the bands were read at different drives: n = {}, one set per band", per_band.len())));
        per_band.values().map(|p| to_set(p)).collect()
    };
    let (sets, copied) = if sets.len() > 1 { per_entry(sets) } else { let n = sets.len(); (sets, vec![None; n]) };

    // 6.2-e: the rules of Table P-4.
    let errs = rule_errors(&sets, bands.len());
    checks.push(Check::new("6.2-e", !sets.is_empty() && errs.is_empty(), if sets.is_empty() { "no set".to_string() } else if errs.is_empty() { format!("the rules of Table P-4 hold ({} bytes)", encode(&sets).len()) } else { errs.join("; ") }));
    checks.sort_by(|a, b| a.id.cmp(&b.id));
    Derived { sets, copied, checks, used }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::datafile::parse_csv;
    use crate::measure::pwr::csv_header;

    fn bands(n: usize) -> Vec<Band> {
        (0..n).map(|i| Band { start_hz: 7_000_000 + i as u64 * 1_000_000, stop_hz: 7_200_000 + i as u64 * 1_000_000, max_mw: 100_000 }).collect()
    }

    /// A sweep file: per band, drives 16..=80 step 16 with power = k × drive², a reading
    /// off by `err` (fraction) on the second run's drive 48.
    fn sweep(ks: &[f64], run: usize, err: f64) -> Csv {
        let header = csv_header();
        let cols: Vec<&str> = header.split(',').collect();
        let mut t = header.clone() + "\n";
        for (b, k) in ks.iter().enumerate() {
            for d in (16..=80).step_by(16) {
                let mut mw = k * (d * d) as f64;
                if run == 2 && d == 48 {
                    mw *= 1.0 + err;
                }
                let row: Vec<String> = cols
                    .iter()
                    .map(|c| match *c {
                        "unix_time" => "1797328800".into(),
                        "section" => "6.2".into(),
                        "band_index" => b.to_string(),
                        "drive" => d.to_string(),
                        "keyed_ms" => "300".into(),
                        "meter_fwd_mW" => format!("{mw}"),
                        "tx_state" => "0x00010000".into(),
                        "limit_status" => "0x00000000".into(),
                        _ => String::new(),
                    })
                    .collect();
                t += &(row.join(",") + "\n");
            }
        }
        parse_csv(&t).unwrap()
    }

    fn get<'a>(d: &'a Derived, id: &str) -> &'a Check {
        d.checks.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("{id}: {:?}", d.checks))
    }

    #[test]
    fn two_runs_on_two_close_bands_give_one_set_of_means() {
        let d = derive(&[sweep(&[1.0, 1.02], 1, 0.0), sweep(&[1.0, 1.02], 2, 0.04)], &bands(2));
        assert!(d.checks.iter().all(|c| c.pass), "{:#?}", d.checks);
        assert_eq!(d.sets.len(), 1);
        assert_eq!(d.sets[0].len(), 5);
        // Drive 48: run 1 gives 2304 and 2350, run 2 4 % more: the mean of the four readings.
        let want: f64 = (2304.0 + 2304.0 * 1.04 + 2350.08 + 2350.08 * 1.04) / 4.0;
        assert_eq!(d.sets[0][2], (48, want.round() as u32));
        assert!(get(&d, "6.2-c").detail.contains("n = 1"));
        let e = encode(&d.sets);
        assert_eq!((e[0], e[1], e.len()), (1, 5, 2 + 5 * 5));
        // Drive 16: the mean of 256 and 261.12 mW over the two bands, 259.
        assert_eq!(&e[2..7], &[16, 0, 0, 1, 3], "drive 16, 259 mW");
        assert!(value_json(&d.sets, &d.copied).starts_with("{\"sets\":[{\"points\":[{\"drive\":16,\"power_mw\":259},"));
        assert!(d.used.iter().all(|f| f.iter().all(|u| *u)));
    }

    #[test]
    fn failing_checks() {
        // One run only: 6.2-b.
        let d = derive(&[sweep(&[1.0], 1, 0.0)], &bands(1));
        assert!(!get(&d, "6.2-b").pass && get(&d, "6.2-b").detail.contains("read once"));
        // A repeat 8 % off: 6.2-b.
        assert!(!get(&derive(&[sweep(&[1.0], 1, 0.0), sweep(&[1.0], 2, 0.16)], &bands(1)), "6.2-b").pass);
        // Bands 20 % apart: one set per band, still valid with two tx_band entries.
        let d = derive(&[sweep(&[1.0, 1.2], 1, 0.0), sweep(&[1.0, 1.2], 2, 0.0)], &bands(2));
        assert_eq!(d.sets.len(), 2);
        assert!(get(&d, "6.2-e").pass);
        // A third entry at 0 W (50 MHz until P-PWR-2): its set is band 1's, marked copied_from,
        // so there are tx_band_count sets (6.2-e, spec 6670be7e).
        let mut three = bands(3);
        three[2].max_mw = 0;
        let d = derive(&[sweep(&[1.0, 1.2], 1, 0.0), sweep(&[1.0, 1.2], 2, 0.0)], &three);
        assert_eq!((d.sets.len(), d.copied.clone()), (3, vec![None, None, Some(1)]));
        assert_eq!(d.sets[2], d.sets[1]);
        assert!(get(&d, "6.2-e").pass && get(&d, "6.2-d").pass, "{:?}", d.checks);
        assert!(value_json(&d.sets, &d.copied).ends_with(",\"copied_from\":1}]}"));
        // With one set nothing is copied.
        let d = derive(&[sweep(&[1.0, 1.01], 1, 0.0), sweep(&[1.0, 1.01], 2, 0.0)], &three);
        assert_eq!((d.sets.len(), d.copied.clone()), (1, vec![None]));
        // ... but with three tx_band entries, a band without points: 6.2-d, and 2 sets break P-4.
        let d = derive(&[sweep(&[1.0, 1.2], 1, 0.0), sweep(&[1.0, 1.2], 2, 0.0)], &bands(3));
        assert!(!get(&d, "6.2-d").pass && !get(&d, "6.2-e").pass);
        // A 0 W band is named, not missing.
        let mut b = bands(2);
        b[1].max_mw = 0;
        let d = derive(&[sweep(&[1.0], 1, 0.0), sweep(&[1.0], 2, 0.0)], &b);
        assert!(get(&d, "6.2-d").pass && get(&d, "6.2-d").detail.contains("[1] at 0 W"));
        // Power not increasing: 6.2-a.
        let mut s = sweep(&[1.0], 1, 0.0);
        let c = s.col("meter_fwd_mW").unwrap();
        s.rows[3][c] = "100".into();
        assert!(!get(&derive(&[s], &bands(1)), "6.2-a").pass);
    }

    #[test]
    fn rows_left_out() {
        let mut s = sweep(&[1.0], 1, 0.0);
        let col = |n: &str| s.col(n).unwrap();
        let (note, tx, keyed, sec) = (col("note"), col("tx_state"), col("keyed_ms"), col("section"));
        s.rows[0][note] = "STOP: SAFETY_STATE 1 (fault)".into();
        s.rows[1][tx] = "0x00010004".into(); // REDUCE: the cap stopped it
        s.rows[2][keyed] = "0".into();
        s.rows[3][sec] = "2.3".into();
        // A zero-I&Q key of the bias (6.1) is no power reading either.
        s.rows[4][sec] = "6.1".into();
        let d = derive(&[s], &bands(1));
        assert_eq!(d.used[0], vec![false, false, false, false, false]);
        assert!(!get(&d, "6.2-a").pass, "no usable 6.2 step");
    }

    #[test]
    fn table_p4_rules() {
        assert!(rule_errors(&[vec![(0, 0), (16, 10)]], 4).is_empty());
        let e = rule_errors(&[vec![(16, 10), (16, 20)], vec![(0, 0)]], 4).join("\n");
        assert!(e.contains("2 sets") && e.contains("do not increase") && e.contains("1 points"), "{e}");
    }
}
