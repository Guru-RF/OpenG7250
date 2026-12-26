// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! P-SEN-3, "RF while not keyed": the derivation and checks of spec
//! analysis/measurement-protocols.md 4, and the encoding of Table P-4 (0106): threshold (u32,
//! mW), `t_blank` (u32, µs), shortest CW element gap (u32, µs). Kind: unit or board (0094: per
//! unit if the leakage differs per unit); the operator says which.
//!
//! Inputs:
//! - the `measure sensors-log` CSV with the forward words (kind 0, index 0) of step 1 per band
//!   (label `4.1-B`, B the `tx_band` index: keyed, all-zero DUC samples, full drive), the unkeyed
//!   noise of step 2 (label `4.2`), and the 600 s of check 4-c (label `4.3`);
//! - the leakage file: per band `band_index`, `freq_Hz`, `leakage_dBm` (at the load: the
//!   attenuator added back), `note`;
//! - the unkey file: per unkey `t_send_release_us`, `t_below_threshold_us` (the scope, step 3),
//!   `note`;
//! - the forward law of P-SEN-1 (N and the c1, c2 of each set) and the forward read period of
//!   P-SEN-2, from their data files, to bring the raw words to mW and to add the read periods.
//!
//! The shortest CW element gap is `t_blank` plus two read periods (step 4). It is a value stated
//! for hosts, not a further condition: the radio starts the check `t_blank` after each element,
//! in every gap (Table P-1, P-SEN-3; A3.9a item 6; spec e9cf198). So no check judges it.

use crate::json::Value;
use crate::measure::datafile::{Check, Csv};
use crate::measure::sensorlog::{self, mean_sd};

pub const PARAMETER: &str = "P-SEN-3";
pub const LEAKAGE_COLUMNS: [&str; 4] = ["band_index", "freq_Hz", "leakage_dBm", "note"];
pub const UNKEY_COLUMNS: [&str; 3] = ["t_send_release_us", "t_below_threshold_us", "note"];
/// Step 1 reads 20 forward words per band.
pub const WORDS_PER_BAND: usize = 20;
/// Check 4-c logs 600 s; a log shorter than this (1 s of slack) fails it.
pub const MIN_QUIET_MS: f64 = 599_000.0;
/// `t_reset_wait` (A3.9a item 6): `t_blank` must be below it (4-b).
pub const T_RESET_WAIT_US: u32 = 2_000_000;

/// The label of step 1's rows for band `b`.
pub fn step1_label(b: usize) -> String {
    format!("4.1-{b}")
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Value3 {
    pub threshold_mw: u32,
    pub t_blank_us: u32,
    pub cw_gap_us: u32,
}

impl Value3 {
    /// Table P-4: 12 bytes, MSB first (B2.5).
    pub fn encode(&self) -> Vec<u8> {
        [self.threshold_mw, self.t_blank_us, self.cw_gap_us].iter().flat_map(|x| x.to_be_bytes()).collect()
    }
    pub fn json(&self) -> String {
        format!("{{\"threshold_mw\":{},\"t_blank_us\":{},\"cw_gap_us\":{}}}", self.threshold_mw, self.t_blank_us, self.cw_gap_us)
    }
}

/// The forward law of P-SEN-1: W = (k·x/N)², with k = c1 / √c2 (both in 10⁻⁶), per set.
#[derive(Clone, Debug, PartialEq)]
pub struct Law {
    pub n: f64,
    pub k: Vec<f64>,
}

impl Law {
    /// The highest power any set gives for raw word `x`, in mW: the strictest reading for a
    /// threshold that must stay above the noise and below every reading of 4-c.
    pub fn mw(&self, x: f64) -> f64 {
        self.k.iter().map(|k| (k * x / self.n).powi(2) * 1000.0).fold(0.0, f64::max)
    }

    /// From a P-SEN-1 data file that passed.
    pub fn from_file(v: &Value) -> Result<Law, String> {
        if v.get("parameter").and_then(Value::str) != Some("P-SEN-1") {
            return Err("not a P-SEN-1 data file".into());
        }
        if v.get("verdict").and_then(Value::str) != Some("pass") {
            return Err("its verdict is not pass".into());
        }
        let val = v.get("value").ok_or("no value")?;
        let n = val.get("n_divisor").and_then(Value::int).filter(|n| *n > 0).ok_or("no n_divisor")? as f64;
        let Some(Value::Arr(sets)) = val.get("sets") else { return Err("no sets".into()) };
        let k: Vec<f64> = sets
            .iter()
            .filter_map(|s| Some((s.get("fwd_c1")?.int()? as f64 / 1e6, s.get("fwd_c2")?.int()? as f64 / 1e6)))
            .filter(|(c1, c2)| *c1 > 0.0 && *c2 > 0.0)
            .map(|(c1, c2)| c1 / c2.sqrt())
            .collect();
        if k.is_empty() {
            return Err("no forward constants".into());
        }
        Ok(Law { n, k })
    }
}

/// The forward-power read period (kind 0, index 0) from a P-SEN-2 data file that passed, in µs.
pub fn read_period_us(v: &Value) -> Result<u32, String> {
    if v.get("parameter").and_then(Value::str) != Some("P-SEN-2") {
        return Err("not a P-SEN-2 data file".into());
    }
    if v.get("verdict").and_then(Value::str) != Some("pass") {
        return Err("its verdict is not pass".into());
    }
    let Some(Value::Arr(s)) = v.get("value").and_then(|x| x.get("sensors")) else { return Err("no sensors".into()) };
    s.iter()
        .find(|x| x.get("kind").and_then(Value::int) == Some(0) && x.get("index").and_then(Value::int) == Some(0))
        .and_then(|x| x.get("read_period_us")?.int())
        .filter(|p| *p > 0)
        .map(|p| p as u32)
        .ok_or_else(|| "no forward-power entry (kind 0, index 0)".into())
}

pub struct Inputs<'a> {
    pub log: &'a Csv,
    pub leakage: &'a Csv,
    pub unkeys: &'a Csv,
    pub law: Result<Law, String>,
    pub read_period_us: Result<u32, String>,
    /// P-RF-3's `P_rf_off`, once set (4-a).
    pub p_rf_off_mw: Option<u32>,
    pub tx_band_count: usize,
    /// The `tx_band` entries at 0 W (50 MHz until P-PWR-2): not keyed in step 1, so named and
    /// not missing (4-bands, spec 98b5fb00).
    pub zero_w: Vec<usize>,
}

pub struct Derived {
    pub value: Value3,
    pub checks: Vec<Check>,
    /// The leakage file with `raw_fwd_mean` and `raw_fwd_sd` added per band (the readings of 4).
    pub leakage: Csv,
    pub used_log: Vec<bool>,
    pub used_leakage: Vec<bool>,
    pub used_unkeys: Vec<bool>,
}

fn round_up_ms(us: f64) -> u32 {
    ((us / 1000.0).ceil() * 1000.0).clamp(0.0, u32::MAX as f64) as u32
}

pub fn derive(i: &Inputs) -> Derived {
    let mut checks = Vec::new();
    let mut used_log = vec![false; i.log.rows.len()];
    let mut leakage = i.leakage.clone();
    leakage.header.extend(["raw_fwd_mean".to_string(), "raw_fwd_sd".to_string()]);
    let mut used_leakage = vec![false; leakage.rows.len()];
    // Step 1: the leakage per band, and its 20 forward words.
    let (mut short, mut no_row) = (Vec::new(), Vec::new());
    let mut max_leak_mw: Option<f64> = None;
    for r in 0..leakage.rows.len() {
        let (mean, sd) = match leakage.num(r, "band_index") {
            Some(b) => {
                let s = sensorlog::series(i.log, &step1_label(b as usize), 0, 0);
                s.iter().for_each(|p| used_log[p.row] = true);
                if s.len() < WORDS_PER_BAND {
                    short.push(format!("band {b}: {} forward words", s.len()));
                }
                mean_sd(&s.iter().map(|p| p.raw as f64).collect::<Vec<_>>()).map(|(m, d)| (format!("{m:.1}"), format!("{d:.2}"))).unwrap_or_default()
            }
            None => Default::default(),
        };
        leakage.rows[r].extend([mean, sd]);
        if let Some(dbm) = leakage.num(r, "leakage_dBm") {
            used_leakage[r] = true;
            let mw = 10f64.powf(dbm / 10.0);
            max_leak_mw = Some(max_leak_mw.map_or(mw, |m: f64| m.max(mw)));
        }
    }
    for b in (0..i.tx_band_count).filter(|b| !i.zero_w.contains(b)) {
        if !(0..leakage.rows.len()).any(|r| leakage.num(r, "band_index") == Some(b as f64) && leakage.num(r, "leakage_dBm").is_some()) {
            no_row.push(format!("band {b}"));
        }
    }
    let mut problems: Vec<String> = no_row.iter().map(|b| format!("{b}: no leakage reading")).collect();
    problems.extend(short.iter().map(|s| format!("{s}, {WORDS_PER_BAND} needed")));
    let keyable = i.tx_band_count - i.zero_w.iter().filter(|b| **b < i.tx_band_count).count();
    let zero = if i.zero_w.is_empty() { String::new() } else { format!("; band(s) {:?} at 0 W are not keyed (50 MHz until P-PWR-2)", i.zero_w) };
    checks.push(Check::new(
        "4-bands",
        keyable > 0 && problems.is_empty(),
        if problems.is_empty() { format!("a leakage reading and {WORDS_PER_BAND} forward words on each of the {keyable} tx_band entries with a maximum above 0 W{zero}") } else { problems.join("; ") + &zero },
    ));
    // The law and the read period, from the P-SEN-1 and P-SEN-2 data files.
    checks.push(Check::new("4-psen1", i.law.is_ok(), match &i.law { Ok(l) => format!("the forward law of P-SEN-1: N {}, {} set(s)", l.n, l.k.len()), Err(e) => format!("P-SEN-1 data file: {e}") }));
    checks.push(Check::new("4-psen2", i.read_period_us.is_ok(), match &i.read_period_us { Ok(p) => format!("forward read period {p} us (P-SEN-2)"), Err(e) => format!("P-SEN-2 data file: {e}") }));
    // Step 2: the threshold.
    let noise = sensorlog::series(i.log, "4.2", 0, 0);
    noise.iter().for_each(|p| used_log[p.row] = true);
    let noise_raw = mean_sd(&noise.iter().map(|p| p.raw as f64).collect::<Vec<_>>()).map(|(m, s)| m + 5.0 * s);
    let noise_mw = match (&i.law, noise_raw) {
        (Ok(l), Some(x)) => Some(l.mw(x)),
        _ => None,
    };
    let threshold = match (max_leak_mw, noise_mw) {
        (Some(l), Some(n)) => Some((4.0 * l).max(n)),
        _ => None,
    };
    let threshold_mw = threshold.map(|t| t.ceil().clamp(1.0, u32::MAX as f64) as u32).unwrap_or(0);
    checks.push(Check::new(
        "4-threshold",
        threshold.is_some(),
        match (max_leak_mw, noise_mw) {
            (Some(l), Some(n)) => format!(
                "{threshold_mw} mW: 4 x the highest leakage {:.3} mW is {:.3} mW, the unkeyed noise (mean + 5 sd, {} words) is {n:.3} mW; the {} governs",
                l,
                4.0 * l,
                noise.len(),
                if n > 4.0 * l { "noise" } else { "leakage" }
            ),
            (None, _) => "no leakage reading".into(),
            (_, None) => format!("no noise: {} unkeyed forward words (label 4.2), or no P-SEN-1 law", noise.len()),
        },
    ));
    // Step 3 and 4: t_blank and the CW gap.
    let mut used_unkeys = vec![false; i.unkeys.rows.len()];
    let mut fall: Option<f64> = None;
    for (r, used) in used_unkeys.iter_mut().enumerate() {
        if let (Some(a), Some(b)) = (i.unkeys.num(r, "t_send_release_us"), i.unkeys.num(r, "t_below_threshold_us")) {
            *used = true;
            fall = Some(fall.map_or(b - a, |f: f64| f.max(b - a)));
        }
    }
    let rp = *i.read_period_us.as_ref().unwrap_or(&0) as f64;
    let t_blank_us = fall.map(|f| round_up_ms(f.max(0.0) + 2.0 * rp)).unwrap_or(0);
    let cw_gap_us = if t_blank_us > 0 { (t_blank_us as f64 + 2.0 * rp).round() as u32 } else { 0 };
    checks.push(Check::new("4-unkeys", fall.is_some(), match fall { Some(f) => format!("the longest fall below the threshold after SEND released: {f:.0} us, over {} unkey(s)", used_unkeys.iter().filter(|u| **u).count()), None => "no unkey reading".into() }));
    // The checks of 4.
    checks.push(Check::new(
        "4-a",
        matches!(i.p_rf_off_mw, Some(p) if threshold.is_some() && threshold_mw <= p),
        match i.p_rf_off_mw {
            Some(p) => format!("threshold {threshold_mw} mW against P_rf_off {p} mW"),
            None => format!("open: P-RF-3 (P_rf_off) is not set; the threshold {threshold_mw} mW is recorded (4-a)"),
        },
    ));
    checks.push(Check::new("4-b", t_blank_us > 0 && t_blank_us < T_RESET_WAIT_US, format!("t_blank {t_blank_us} us against t_reset_wait {T_RESET_WAIT_US} us")));
    let quiet = sensorlog::series(i.log, "4.3", 0, 0);
    quiet.iter().for_each(|p| used_log[p.row] = true);
    let span = sensorlog::span_ms(i.log, "4.3");
    let above = match &i.law {
        Ok(l) => quiet.iter().filter(|p| l.mw(p.raw as f64) > threshold_mw as f64).count(),
        Err(_) => quiet.len(),
    };
    checks.push(Check::new(
        "4-c",
        threshold.is_some() && span >= MIN_QUIET_MS && above == 0 && !quiet.is_empty(),
        if span < MIN_QUIET_MS { format!("{:.1} s of unkeyed forward words (label 4.3); it is 600 s", span / 1000.0) } else { format!("{above} of {} unkeyed forward words above the threshold over {:.1} s", quiet.len(), span / 1000.0) },
    ));
    Derived { value: Value3 { threshold_mw, t_blank_us, cw_gap_us }, checks, leakage, used_log, used_leakage, used_unkeys }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::datafile::parse_csv;
    use crate::sensors::SensorRaw;

    /// A log: 20 keyed forward words per band at `keyed`, `noise` words unkeyed (alternating
    /// 10 and 12), and `quiet_s` s of 4-c at 10 polls a second (one word `spike` among them).
    fn log(bands: usize, keyed: u16, noise: usize, quiet_s: u32, spike: Option<u16>) -> Csv {
        let mut t = sensorlog::header() + "\n";
        let w = |raw: u16| [SensorRaw { kind: 0, index: 0, raw, read_ms: 0 }];
        let mut ms = 0.0;
        for b in 0..bands {
            for _ in 0..WORDS_PER_BAND {
                t += &sensorlog::rows(0.0, ms, &step1_label(b), 0, &w(keyed));
                ms += 100.0;
            }
        }
        for n in 0..noise {
            t += &sensorlog::rows(0.0, ms, "4.2", 0, &w(if n % 2 == 0 { 10 } else { 12 }));
            ms += 100.0;
        }
        for n in 0..quiet_s * 10 {
            let raw = if n == 5 { spike.unwrap_or(11) } else { 11 };
            t += &sensorlog::rows(0.0, ms, "4.3", 0, &w(raw));
            ms += 100.0;
        }
        parse_csv(&t).unwrap()
    }

    fn csv(cols: &[&str], rows: &str) -> Csv {
        parse_csv(&format!("{}\n{rows}", cols.join(","))).unwrap()
    }

    /// N 4095, one set with k = 1: W = (x/4095)² × 1000 mW.
    fn law() -> Law {
        Law { n: 4095.0, k: vec![1.0] }
    }

    fn inputs<'a>(log: &'a Csv, leak: &'a Csv, unkeys: &'a Csv, p_rf_off: Option<u32>) -> Inputs<'a> {
        Inputs { log, leakage: leak, unkeys, law: Ok(law()), read_period_us: Ok(500), p_rf_off_mw: p_rf_off, tx_band_count: 2, zero_w: vec![] }
    }

    const LEAK: &str = "0,7100000,-10,40m\n1,14100000,-13,20m\n";
    const UNKEYS: &str = "0,3200,\n0,3500,second\n";

    #[test]
    fn threshold_t_blank_and_gap() {
        let (l, k, u) = (log(2, 400, 50, 600, None), csv(&LEAKAGE_COLUMNS, LEAK), csv(&UNKEY_COLUMNS, UNKEYS));
        let d = derive(&inputs(&l, &k, &u, Some(1000)));
        assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
        // 4 x 0.1 mW (-10 dBm) = 0.4 mW; the noise (mean 11 + 5 sd ≈ 16) is ~0.15 mW: leakage governs.
        assert_eq!(d.value, Value3 { threshold_mw: 1, t_blank_us: 5000, cw_gap_us: 6000 }, "0.4 mW rounds up to 1 mW; 3500 + 2 x 500 = 4500 us, up to 5 ms; + 1000 us");
        assert!(d.checks.iter().any(|c| c.id == "4-threshold" && c.detail.contains("the leakage governs")));
        assert_eq!(d.value.encode(), [0, 0, 0, 1, 0, 0, 0x13, 0x88, 0, 0, 0x17, 0x70]);
        assert_eq!(d.leakage.header.last().map(String::as_str), Some("raw_fwd_sd"));
        assert_eq!(d.leakage.text(0, "raw_fwd_mean"), Some("400.0"));
        assert!(d.used_log.iter().all(|u| *u) && d.used_unkeys.iter().all(|u| *u));
    }

    #[test]
    fn the_checks_fail_where_they_should() {
        let fail = |d: &Derived, id: &str| d.checks.iter().find(|c| c.id == id).map(|c| (!c.pass).then(|| c.detail.clone())).unwrap();
        let (k, u) = (csv(&LEAKAGE_COLUMNS, LEAK), csv(&UNKEY_COLUMNS, UNKEYS));
        // P_rf_off not set: 4-a stays open (not passed).
        let l = log(2, 400, 50, 600, None);
        assert!(fail(&derive(&inputs(&l, &k, &u, None)), "4-a").is_some_and(|t| t.starts_with("open: P-RF-3")));
        // A threshold above P_rf_off.
        assert!(fail(&derive(&inputs(&l, &k, &u, Some(0))), "4-a").is_some());
        // 4-c: a word above the threshold among the 600 s, and a run too short.
        let spiked = log(2, 400, 50, 600, Some(4095));
        assert!(fail(&derive(&inputs(&spiked, &k, &u, Some(1000))), "4-c").is_some_and(|t| t.starts_with("1 of 6000")));
        let short = log(2, 400, 50, 100, None);
        assert!(fail(&derive(&inputs(&short, &k, &u, Some(1000))), "4-c").is_some_and(|t| t.contains("it is 600 s")));
        // A band without its reading or its words.
        let one = csv(&LEAKAGE_COLUMNS, "0,7100000,-10,\n");
        assert!(fail(&derive(&inputs(&l, &one, &u, Some(1000))), "4-bands").is_some_and(|t| t.contains("band 1: no leakage reading")));
        // Band 1 at 0 W (50 MHz until P-PWR-2): named, not missing (spec 98b5fb00).
        let d = derive(&Inputs { zero_w: vec![1], ..inputs(&l, &one, &u, Some(1000)) });
        let c = d.checks.iter().find(|c| c.id == "4-bands").unwrap();
        assert!(c.pass && c.detail.contains("each of the 1 tx_band entries with a maximum above 0 W; band(s) [1] at 0 W are not keyed"), "{c:?}");
        let few = log(1, 400, 50, 600, None);
        assert!(fail(&derive(&inputs(&few, &k, &u, Some(1000))), "4-bands").is_some_and(|t| t.contains("band 1: 0 forward words")));
        // A t_blank at or above t_reset_wait.
        let slow = csv(&UNKEY_COLUMNS, "0,2500000,\n");
        assert!(fail(&derive(&inputs(&l, &k, &slow, Some(1000))), "4-b").is_some());
        // Noise above 4 x leakage: the noise governs.
        let quiet_leak = csv(&LEAKAGE_COLUMNS, "0,7100000,-40,\n1,14100000,-40,\n");
        let d = derive(&inputs(&l, &quiet_leak, &u, Some(1000)));
        assert!(d.checks.iter().any(|c| c.id == "4-threshold" && c.detail.contains("the noise governs")), "{:?}", d.checks);
        // No P-SEN-1 law: no threshold, 4-psen1 fails.
        let mut i = inputs(&l, &k, &u, Some(1000));
        i.law = Err("its verdict is not pass".into());
        let d = derive(&i);
        assert!(fail(&d, "4-psen1").is_some() && fail(&d, "4-threshold").is_some());
    }

    #[test]
    fn the_law_and_the_read_period_come_from_their_data_files() {
        let p1 = crate::json::parse(r#"{"parameter":"P-SEN-1","verdict":"pass","value":{"n_divisor":4095,"sets":[{"fwd_c1":50000000,"fwd_c2":50000000},{"fwd_c1":0,"fwd_c2":0}]}}"#).unwrap();
        let l = Law::from_file(&p1).unwrap();
        assert_eq!(l.n, 4095.0);
        assert_eq!(l.k.len(), 1, "an unfilled set is left out");
        assert!((l.k[0] - 50f64.sqrt()).abs() < 1e-9);
        let failed = crate::json::parse(r#"{"parameter":"P-SEN-1","verdict":"fail","value":{}}"#).unwrap();
        assert!(Law::from_file(&failed).unwrap_err().contains("not pass"));
        let p2 = crate::json::parse(r#"{"parameter":"P-SEN-2","verdict":"pass","value":{"sensors":[{"kind":2,"index":0,"read_period_us":9},{"kind":0,"index":0,"read_period_us":500}]}}"#).unwrap();
        assert_eq!(read_period_us(&p2), Ok(500));
        assert!(read_period_us(&p1).unwrap_err().contains("not a P-SEN-2"));
    }
}
