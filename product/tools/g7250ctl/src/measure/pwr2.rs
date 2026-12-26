// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! P-PWR-2, the limit values (spec analysis/measurement-protocols.md 5; readings fixed with ctl on
//! 2026-12-06, a4bceb42 and e80c863a). Kind: board (0094 (b)): the 60 bytes of Table P-3 are
//! printed for the spec change, and nothing is written to the radio.
//!
//! One file of rows, one row per step:
//! - a measured row: `field` (`s1_s2`, `p_min`, `temp`, `uv`, `p_ssb_mean`, `max_50mhz`), `run` (1,
//!   or 2 for 5-b), `band_index`, `freq_hz`, `supply_mv`, `drive`, `fwd_mw` (wattmeter), `pep_mw`
//!   (the wattmeter's PEP, for `p_ssb_mean`), `swr_meter`, `swr_radio`, `harmonic2_dbc`,
//!   `imd_dbc` (spectrum analyser through the attenuator), `tc_mc` (thermocouple), `sensor_raw`
//!   with `source`, `sensor_mc` (only once P-SEN-6 is set), `note`;
//! - a chosen row: `field` (`s1`, `s2`, `t1_mc`..`t4_mc` before the offset,
//!   `temperature_hysteresis_mc`, `p_swr_mw`, `p_temp_mw`, `overvoltage_mv`), `chosen` true,
//!   `value`, `rating_source` (the HIS-12 rating or [G7250-MAN] it comes from).
//!
//! The derivations, from run 1:
//! - `p_min_mw` = 2 x the highest, over the bands, of each band's lowest `fwd_mw` whose
//!   `swr_radio` is within 10 % of 2.0;
//! - per band, CW (`harmonic2_dbc` given) or two-tone (`imd_dbc` given), against that band and
//!   signal's 13.8 V row: `REDUCE` = the highest supply where CW `fwd_mw` is 1 dB under the
//!   reference, + 300 mV; `UNKEY` = the highest supply where the harmonic or the IMD is 6 dB
//!   above the reference, + 300 mV; over the bands, the higher;
//! - `t1_mc`..`t4_mc` = each chosen rating - (the largest `tc_mc` - `sensor_mc`) - 5 000; null,
//!   with 5-temp open, while no row has `sensor_mc` (P-SEN-6 not set);
//! - `p_ssb_mean_mw` = the mean of `fwd_mw` x 100 000 / `pep_mw`;
//! - `max_power_50mhz_mw`: fit `fwd_mw` = a x drive^b over the rows at or below a quarter of the
//!   highest drive (at least three); in drive order, the first row where the harmonic reaches
//!   -43 dBc or `fwd_mw` is 1 dB under the fit; its `fwd_mw` x 0.9, or the highest `fwd_mw` x 0.9
//!   if neither is reached.
//!
//! Checks: 5-a the order rules of Table P-3, with `UNKEY` at least 0.5 V below `REDUCE` (never
//! moved: the value stays as measured); 5-b each measured field of run 2 within 5 % of run 1
//! (voltages 100 mV), open with no run 2; 5-c the 50 MHz maximum above 0, with the AM field of
//! 0087's entry stated; 5-swr the radio's SWR within 10 % of the meter's in the `s1_s2` rows;
//! 5-temp the thresholds derived (open before P-SEN-6); 5-chosen every chosen field given once.

use std::collections::BTreeMap;

use crate::measure::datafile::{Check, Csv};
use crate::render::Json;

pub const PARAMETER: &str = "P-PWR-2";
pub const SECTION: &str = "5";
/// The columns a rows file needs; `sensor_raw`, `source` and `sensor_mc` are optional.
pub const COLUMNS: [&str; 17] = [
    "field", "run", "band_index", "freq_hz", "supply_mv", "drive", "fwd_mw", "pep_mw", "swr_meter", "swr_radio", "harmonic2_dbc", "imd_dbc", "tc_mc", "chosen", "value", "rating_source", "note",
];
pub const MEASURED: [&str; 6] = ["s1_s2", "p_min", "temp", "uv", "p_ssb_mean", "max_50mhz"];
pub const CHOSEN: [&str; 10] = ["s1", "s2", "t1_mc", "t2_mc", "t3_mc", "t4_mc", "temperature_hysteresis_mc", "p_swr_mw", "p_temp_mw", "overvoltage_mv"];
/// The supply the under-voltage steps start from, and never go below (5).
pub const NOMINAL_MV: i64 = 13_800;
pub const FLOOR_MV: i64 = 11_000;

/// Table P-3's fields, in its order; `None` where not derived (yet).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Value {
    pub s1: Option<i64>,
    pub s2: Option<i64>,
    pub p_min_mw: Option<i64>,
    pub t_mc: [Option<i64>; 4],
    pub hysteresis_mc: Option<i64>,
    pub unkey_mv: Option<i64>,
    pub reduce_mv: Option<i64>,
    pub overvoltage_mv: Option<i64>,
    pub p_swr_mw: Option<i64>,
    pub p_temp_mw: Option<i64>,
    pub p_ssb_mean_mw: Option<i64>,
    pub max_50mhz_mw: Option<i64>,
}

fn opt(v: Option<i64>) -> String {
    v.map_or("null".into(), |v| v.to_string())
}

impl Value {
    /// The `value` object of 5, in the protocol's key order.
    pub fn json(&self) -> String {
        Json::obj()
            .raw("s1", opt(self.s1))
            .raw("s2", opt(self.s2))
            .raw("p_min_mw", opt(self.p_min_mw))
            .raw("t1_mc", opt(self.t_mc[0]))
            .raw("t2_mc", opt(self.t_mc[1]))
            .raw("t3_mc", opt(self.t_mc[2]))
            .raw("t4_mc", opt(self.t_mc[3]))
            .raw("temperature_hysteresis_mc", opt(self.hysteresis_mc))
            .raw("undervoltage_unkey_mv", opt(self.unkey_mv))
            .raw("undervoltage_reduce_mv", opt(self.reduce_mv))
            .raw("overvoltage_mv", opt(self.overvoltage_mv))
            .raw("p_swr_mw", opt(self.p_swr_mw))
            .raw("p_temp_mw", opt(self.p_temp_mw))
            .raw("p_ssb_mean_mw", opt(self.p_ssb_mean_mw))
            .raw("max_power_50mhz_mw", opt(self.max_50mhz_mw))
            .end()
    }

    /// Table P-3's 60 bytes, MSB first: u32 except T1-T4 (i32). None while a field is missing or
    /// out of its type.
    pub fn encode(&self) -> Option<Vec<u8>> {
        let u = |v: Option<i64>| v.and_then(|v| u32::try_from(v).ok()).map(u32::to_be_bytes);
        let i = |v: Option<i64>| v.and_then(|v| i32::try_from(v).ok()).map(i32::to_be_bytes);
        let mut b = Vec::with_capacity(60);
        for x in [u(self.s1), u(self.s2), u(self.p_min_mw), i(self.t_mc[0]), i(self.t_mc[1]), i(self.t_mc[2]), i(self.t_mc[3]), u(self.hysteresis_mc), u(self.unkey_mv), u(self.reduce_mv), u(self.overvoltage_mv), u(self.p_swr_mw), u(self.p_temp_mw), u(self.p_ssb_mean_mw), u(self.max_50mhz_mw)] {
            b.extend(x?);
        }
        Some(b)
    }
}

/// One measured row, parsed.
#[derive(Clone, Debug, Default)]
struct Row {
    field: String,
    band: Option<i64>,
    supply: Option<i64>,
    drive: Option<i64>,
    fwd: Option<f64>,
    pep: Option<f64>,
    swr_meter: Option<f64>,
    swr_radio: Option<f64>,
    h2: Option<f64>,
    imd: Option<f64>,
    tc: Option<i64>,
    sensor_mc: Option<i64>,
}

/// What one run's measured fields give.
#[derive(Clone, Debug, PartialEq)]
pub struct Measured {
    pub p_min_mw: Result<i64, String>,
    pub reduce_mv: Result<i64, String>,
    pub unkey_mv: Result<i64, String>,
    pub p_ssb_mean_mw: Result<i64, String>,
    pub max_50mhz_mw: Result<i64, String>,
}

pub struct Derived {
    pub value: Value,
    pub checks: Vec<Check>,
    pub used: Vec<bool>,
    /// `get_sensors_raw` or `hp_status` when a row has a raw word.
    pub source: Option<String>,
}

fn db_down(reference: f64, db: f64) -> f64 {
    reference * 10f64.powf(-db / 10.0)
}

fn measured(rows: &[Row]) -> Measured {
    let of = |f: &str| rows.iter().filter(|r| r.field == f).collect::<Vec<_>>();
    // P_min: per band the lowest power with the SWR within 10 % of 2.0; the highest over the bands.
    let p_min = {
        let mut per: BTreeMap<i64, Option<f64>> = BTreeMap::new();
        for r in of("p_min") {
            let e = per.entry(r.band.unwrap_or(-1)).or_insert(None);
            if let (Some(f), Some(s)) = (r.fwd, r.swr_radio)
                && (s - 2.0).abs() <= 0.2
            {
                *e = Some(e.map_or(f, |x: f64| x.min(f)));
            }
        }
        if per.is_empty() {
            Err("no p_min rows".to_string())
        } else if let Some((b, _)) = per.iter().find(|(_, v)| v.is_none()) {
            Err(format!("band {b}: the SWR never read within 10 % of 2.0"))
        } else {
            Ok((2.0 * per.values().flatten().fold(0.0, |a: f64, b| a.max(*b))).round() as i64)
        }
    };
    // Under-voltage: per band and signal against its 13.8 V row; the higher over the bands.
    let (reduce, unkey) = {
        let uv = of("uv");
        let mut groups: BTreeMap<(i64, bool), Vec<&Row>> = BTreeMap::new();
        for r in &uv {
            groups.entry((r.band.unwrap_or(-1), r.imd.is_some())).or_default().push(r);
        }
        let (mut red, mut unk): (Option<i64>, Option<i64>) = (None, None);
        let mut why = Vec::new();
        for ((band, two_tone), g) in &groups {
            let Some(reference) = g.iter().find(|r| r.supply == Some(NOMINAL_MV)) else {
                why.push(format!("band {band} {}: no row at 13.8 V", if *two_tone { "two-tone" } else { "CW" }));
                continue;
            };
            let high = |pick: &dyn Fn(&Row) -> bool| g.iter().filter(|r| pick(r)).filter_map(|r| r.supply).max();
            if !two_tone
                && let Some(f0) = reference.fwd
                && let Some(v) = high(&|r: &Row| r.fwd.is_some_and(|f| f <= db_down(f0, 1.0)))
            {
                red = red.max(Some(v + 300));
            }
            let d0 = if *two_tone { reference.imd } else { reference.h2 };
            if let Some(d0) = d0
                && let Some(v) = high(&|r: &Row| (if *two_tone { r.imd } else { r.h2 }).is_some_and(|d| d >= d0 + 6.0))
            {
                unk = unk.max(Some(v + 300));
            }
        }
        let none = |what: &str| if uv.is_empty() { "no uv rows".to_string() } else if !why.is_empty() { why.join("; ") } else { format!("{what} not reached down to {FLOOR_MV} mV") };
        (red.ok_or_else(|| none("the 1 dB fall")), unk.ok_or_else(|| none("the 6 dB rise")))
    };
    let ssb = {
        let v: Vec<f64> = of("p_ssb_mean").iter().filter_map(|r| Some(r.fwd? * 100_000.0 / r.pep.filter(|p| *p > 0.0)?)).collect();
        if v.is_empty() { Err("no p_ssb_mean row with fwd_mw and pep_mw".to_string()) } else { Ok((v.iter().sum::<f64>() / v.len() as f64).round() as i64) }
    };
    let max50 = {
        let mut m: Vec<&Row> = of("max_50mhz").into_iter().filter(|r| r.drive.is_some() && r.fwd.is_some()).collect();
        m.sort_by_key(|r| r.drive);
        let top = m.last().and_then(|r| r.drive).unwrap_or(0);
        let low: Vec<(f64, f64)> = m.iter().filter(|r| r.drive.is_some_and(|d| d > 0 && d * 4 <= top) && r.fwd.is_some_and(|f| f > 0.0)).map(|r| ((r.drive.unwrap() as f64).ln(), r.fwd.unwrap().ln())).collect();
        if m.is_empty() {
            Err("no max_50mhz rows".to_string())
        } else if low.len() < 3 {
            Err(format!("{} rows at or below a quarter of the highest drive {top}; the fit needs three", low.len()))
        } else {
            // Least squares on ln fwd = ln a + b ln drive.
            let n = low.len() as f64;
            let (sx, sy) = low.iter().fold((0.0, 0.0), |(a, b), (x, y)| (a + x, b + y));
            let (sxx, sxy) = low.iter().fold((0.0, 0.0), |(a, b), (x, y)| (a + x * x, b + x * y));
            let b = (n * sxy - sx * sy) / (n * sxx - sx * sx);
            let ln_a = (sy - b * sx) / n;
            let fit = |d: i64| (ln_a + b * (d as f64).ln()).exp();
            let hit = m.iter().find(|r| r.h2.is_some_and(|h| h >= -43.0) || r.fwd.unwrap() <= db_down(fit(r.drive.unwrap()), 1.0));
            let p = hit.map_or_else(|| m.iter().map(|r| r.fwd.unwrap()).fold(0.0, f64::max), |r| r.fwd.unwrap());
            Ok((p * 0.9).floor() as i64)
        }
    };
    Measured { p_min_mw: p_min, reduce_mv: reduce, unkey_mv: unkey, p_ssb_mean_mw: ssb, max_50mhz_mw: max50 }
}

/// The derivation. A row that does not parse is an error naming its line, not a failed check.
pub fn derive(rows: &Csv, bands: usize) -> Result<Derived, String> {
    if let Some(m) = COLUMNS.iter().find(|k| rows.col(k).is_none()) {
        return Err(format!("no column {m} (columns: {}; optional sensor_raw, source, sensor_mc)", COLUMNS.join(",")));
    }
    let text = |r: usize, k: &str| rows.text(r, k).unwrap_or("").trim().to_string();
    let at = |r: usize, e: String| format!("line {}: {e}", r + 2);
    let int = |r: usize, k: &str, lo: i64, hi: i64| -> Result<Option<i64>, String> {
        let t = text(r, k);
        if t.is_empty() {
            return Ok(None);
        }
        t.parse::<i64>().ok().filter(|v| (lo..=hi).contains(v)).map(Some).ok_or_else(|| at(r, format!("{k} {t:?}: an integer {lo} to {hi}")))
    };
    let num = |r: usize, k: &str| -> Result<Option<f64>, String> {
        let t = text(r, k);
        if t.is_empty() {
            return Ok(None);
        }
        t.parse::<f64>().ok().filter(|v| v.is_finite()).map(Some).ok_or_else(|| at(r, format!("{k} {t:?}: a number")))
    };
    let mut runs: [Vec<Row>; 2] = [Vec::new(), Vec::new()];
    let mut chosen: BTreeMap<String, (i64, usize)> = BTreeMap::new();
    let mut dup = Vec::new();
    let mut source: Option<String> = None;
    for r in 0..rows.rows.len() {
        let field = text(r, "field");
        if text(r, "chosen") == "true" {
            if !CHOSEN.contains(&field.as_str()) {
                return Err(at(r, format!("chosen field {field:?}: one of {}", CHOSEN.join(", "))));
            }
            if text(r, "rating_source").is_empty() {
                return Err(at(r, format!("chosen {field}: rating_source names the rating it comes from (HIS-12 or [G7250-MAN])")));
            }
            let v = int(r, "value", i64::from(i32::MIN), i64::from(u32::MAX))?.ok_or_else(|| at(r, format!("chosen {field}: no value")))?;
            if chosen.insert(field.clone(), (v, r)).is_some() {
                dup.push(field);
            }
            continue;
        }
        if !text(r, "chosen").is_empty() && text(r, "chosen") != "false" {
            return Err(at(r, format!("chosen {:?}: true, or empty for a measured row", text(r, "chosen"))));
        }
        if !MEASURED.contains(&field.as_str()) {
            return Err(at(r, format!("field {field:?}: one of {}, or a chosen row", MEASURED.join(", "))));
        }
        let run = int(r, "run", 1, 2)?.ok_or_else(|| at(r, "run: 1, or 2 for 5-b".into()))? as u8;
        let supply = int(r, "supply_mv", 0, i64::from(u32::MAX))?;
        if field == "uv" && supply.is_some_and(|s| s < FLOOR_MV) {
            return Err(at(r, format!("supply_mv {}: the under-voltage steps never go below {FLOOR_MV} mV", supply.unwrap())));
        }
        if !text(r, "sensor_raw").is_empty() {
            let s = text(r, "source");
            if s != "get_sensors_raw" && s != "hp_status" {
                return Err(at(r, format!("source {s:?}: get_sensors_raw or hp_status for sensor_raw")));
            }
            source.get_or_insert(s);
        }
        runs[run as usize - 1].push(Row {
            field,
            band: int(r, "band_index", 0, bands.saturating_sub(1) as i64)?,
            supply,
            drive: int(r, "drive", 0, 255)?,
            fwd: num(r, "fwd_mw")?,
            pep: num(r, "pep_mw")?,
            swr_meter: num(r, "swr_meter")?,
            swr_radio: num(r, "swr_radio")?,
            h2: num(r, "harmonic2_dbc")?,
            imd: num(r, "imd_dbc")?,
            tc: int(r, "tc_mc", i64::from(i32::MIN), i64::from(i32::MAX))?,
            sensor_mc: if rows.col("sensor_mc").is_some() { int(r, "sensor_mc", i64::from(i32::MIN), i64::from(i32::MAX))? } else { None },
        });
    }
    let c = |k: &str| chosen.get(k).map(|v| v.0);
    let one = measured(&runs[0]);
    let mut checks = Vec::new();
    // Chosen fields, each once.
    let missing: Vec<&str> = CHOSEN.iter().copied().filter(|k| !chosen.contains_key(*k)).collect();
    checks.push(Check::new(
        "5-chosen",
        missing.is_empty() && dup.is_empty(),
        if missing.is_empty() && dup.is_empty() { format!("{} chosen fields, each with its rating_source", CHOSEN.len()) } else { format!("missing: {}; given twice: {}", if missing.is_empty() { "none".into() } else { missing.join(", ") }, if dup.is_empty() { "none".into() } else { dup.join(", ") }) },
    ));
    // The temperature thresholds: the ratings less the largest offset and 5 °C (P-SEN-6 first).
    let offsets: Vec<i64> = runs[0].iter().filter(|r| r.field == "temp").filter_map(|r| Some(r.tc? - r.sensor_mc?)).collect();
    let offset = offsets.iter().max().copied();
    let t_mc = [c("t1_mc"), c("t2_mc"), c("t3_mc"), c("t4_mc")].map(|t| Some(t? - offset? - 5_000));
    checks.push(match offset {
        Some(o) => Check::new("5-temp", t_mc.iter().all(Option::is_some), format!("offset {o} m°C (the largest thermocouple - sensor of {} temp rows); each rating less it and 5 °C", offsets.len())),
        None => Check::new("5-temp", false, "open: no temp row has sensor_mc; T1-T4 wait on P-SEN-6 (O4)".to_string()),
    });
    // S1, S2 checked: the radio's SWR within 10 % of the meter's.
    let swr: Vec<&Row> = runs[0].iter().filter(|r| r.field == "s1_s2").collect();
    let off: Vec<String> = swr.iter().filter(|r| !matches!((r.swr_radio, r.swr_meter), (Some(a), Some(m)) if (a - m).abs() <= 0.1 * m)).map(|r| format!("{:?} vs {:?}", r.swr_radio, r.swr_meter)).collect();
    checks.push(Check::new("5-swr", !swr.is_empty() && off.is_empty(), if swr.is_empty() { "no s1_s2 rows".to_string() } else if off.is_empty() { format!("{} readings: the radio's SWR within 10 % of the meter's", swr.len()) } else { format!("not within 10 % (radio vs meter): {}", off.join(", ")) }));
    let value = Value {
        s1: c("s1"),
        s2: c("s2"),
        p_min_mw: one.p_min_mw.clone().ok(),
        t_mc,
        hysteresis_mc: c("temperature_hysteresis_mc"),
        unkey_mv: one.unkey_mv.clone().ok(),
        reduce_mv: one.reduce_mv.clone().ok(),
        overvoltage_mv: c("overvoltage_mv"),
        p_swr_mw: c("p_swr_mw"),
        p_temp_mw: c("p_temp_mw"),
        p_ssb_mean_mw: one.p_ssb_mean_mw.clone().ok(),
        max_50mhz_mw: one.max_50mhz_mw.clone().ok(),
    };
    // 5-a: the order rules of Table P-3, and every measured field derived.
    let mut bad = Vec::new();
    for (name, r) in [("P_min", &one.p_min_mw), ("REDUCE", &one.reduce_mv), ("UNKEY", &one.unkey_mv), ("P_ssb_mean", &one.p_ssb_mean_mw), ("the 50 MHz maximum", &one.max_50mhz_mw)] {
        if let Err(e) = r {
            bad.push(format!("{name}: {e}"));
        }
    }
    let rule = |bad: &mut Vec<String>, ok: Option<bool>, what: &str| {
        if ok == Some(false) {
            bad.push(what.to_string());
        }
    };
    let gt = |a: Option<i64>, b: Option<i64>| Some(a? > b?);
    rule(&mut bad, value.s1.map(|s| s > 1000), "S1 above 1000 (SWR 1.0)");
    rule(&mut bad, gt(value.s2, value.s1), "S2 above S1");
    if value.t_mc.iter().all(Option::is_some) {
        rule(&mut bad, Some(value.t_mc.windows(2).all(|w| w[0] < w[1])), "T1 < T2 < T3 < T4");
    }
    rule(&mut bad, value.hysteresis_mc.map(|h| h != 0), "the hysteresis not 0");
    rule(&mut bad, gt(value.reduce_mv, value.unkey_mv), "UNKEY below REDUCE");
    rule(&mut bad, value.reduce_mv.zip(value.unkey_mv).map(|(r, u)| u <= r - 500), "UNKEY at least 0.5 V below REDUCE (never moved)");
    rule(&mut bad, gt(value.overvoltage_mv, value.reduce_mv), "REDUCE below the over-voltage value");
    rule(&mut bad, gt(value.p_swr_mw, value.p_min_mw), "P_swr above P_min (A3.4a)");
    checks.push(Check::new("5-a", bad.is_empty(), if bad.is_empty() { "the order rules of Table P-3 hold; every measured field derived".to_string() } else { format!("not met: {}", bad.join("; ")) }));
    // 5-b: run 2 repeats run 1.
    checks.push(if runs[1].is_empty() {
        Check::new("5-b", false, "open: no run 2 (not done, not failed)")
    } else {
        let two = measured(&runs[1]);
        let mut off = Vec::new();
        for (name, a, b, volts) in [
            ("P_min", &one.p_min_mw, &two.p_min_mw, false),
            ("REDUCE", &one.reduce_mv, &two.reduce_mv, true),
            ("UNKEY", &one.unkey_mv, &two.unkey_mv, true),
            ("P_ssb_mean", &one.p_ssb_mean_mw, &two.p_ssb_mean_mw, false),
            ("the 50 MHz maximum", &one.max_50mhz_mw, &two.max_50mhz_mw, false),
        ] {
            match (a, b) {
                (Ok(a), Ok(b)) if if volts { (a - b).abs() <= 100 } else { (a - b).abs() * 20 <= *a } => {}
                (Ok(a), Ok(b)) => off.push(format!("{name} {b} against {a}")),
                (_, Err(e)) => off.push(format!("{name} not derived in run 2 ({e})")),
                (Err(_), _) => {}
            }
        }
        Check::new("5-b", off.is_empty(), if off.is_empty() { "run 2 within 5 % of run 1 (voltages 100 mV)".to_string() } else { format!("not repeated: {}", off.join("; ")) })
    });
    // 5-c: the 50 MHz entry under 0087.
    checks.push(match value.max_50mhz_mw {
        Some(m) if m > 0 => Check::new("5-c", true, format!("the 50 MHz maximum {m} mW; the AM field of 0087's tx_band entry: {} mW (25 W, or the maximum / 4 if lower)", (m / 4).min(25_000))),
        _ => Check::new("5-c", false, "no 50 MHz maximum above 0"),
    });
    Ok(Derived { value, checks, used: vec![true; rows.rows.len()], source })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::datafile::parse_csv;

    /// The header: the needed columns, then sensor_mc.
    fn header() -> String {
        COLUMNS.join(",") + ",sensor_mc"
    }

    fn row(field: &str, run: u8, cols: &[(&str, &str)]) -> String {
        COLUMNS
            .iter()
            .chain(&["sensor_mc"])
            .map(|k| match *k {
                "field" => field.to_string(),
                "run" => run.to_string(),
                k => cols.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string()).unwrap_or_default(),
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    fn chosen(field: &str, v: i64) -> String {
        COLUMNS
            .iter()
            .chain(&["sensor_mc"])
            .map(|k| match *k {
                "field" => field.to_string(),
                "chosen" => "true".into(),
                "value" => v.to_string(),
                "rating_source" => "HIS-12".into(),
                _ => String::new(),
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// A run: two bands into SWR 2.0, the under-voltage sweep on two bands with CW and a
    /// two-tone, SSB, 50 MHz, one SWR check, temperature with sensor_mc when `sensor`. `scale`
    /// moves the CW powers, SSB and 50 MHz readings for 5-b.
    fn run(r: u8, scale: f64, sensor: bool) -> Vec<String> {
        let mut v = Vec::new();
        // p_min: both bands first read within 10 % of 2.0 at 2000 mW.
        for (b, swr) in [(0, [1.6, 1.85, 2.1]), (1, [1.7, 1.95, 2.0])] {
            for (n, s) in swr.iter().enumerate() {
                v.push(row("p_min", r, &[("band_index", &b.to_string()), ("fwd_mw", &(1000 * (n + 1)).to_string()), ("swr_radio", &s.to_string())]));
            }
        }
        for b in [0, 8] {
            for (mv, fwd, h2, imd) in [(13_800, 100_000.0, -60.0, -35.0), (12_800, 98_000.0, -59.0, -34.0), (12_000, 79_000.0, -55.0, -30.0), (11_400, 70_000.0, -53.0, -28.0)] {
                v.push(row("uv", r, &[("band_index", &b.to_string()), ("supply_mv", &mv.to_string()), ("fwd_mw", &(fwd * scale).to_string()), ("harmonic2_dbc", &h2.to_string())]));
                v.push(row("uv", r, &[("band_index", &b.to_string()), ("supply_mv", &mv.to_string()), ("fwd_mw", &fwd.to_string()), ("imd_dbc", &imd.to_string())]));
            }
        }
        v.push(row("p_ssb_mean", r, &[("fwd_mw", &(5_000.0 * scale).to_string()), ("pep_mw", "25000")]));
        for (d, f, h) in [(4, 100.0, -60.0), (8, 400.0, -60.0), (12, 900.0, -58.0), (16, 1600.0, -55.0), (32, 6400.0, -50.0), (48, 12_000.0, -46.0), (64, 15_000.0, -44.0)] {
            v.push(row("max_50mhz", r, &[("freq_hz", "50100000"), ("drive", &d.to_string()), ("fwd_mw", &(f * scale).to_string()), ("harmonic2_dbc", &h.to_string())]));
        }
        v.push(row("s1_s2", r, &[("swr_meter", "2.0"), ("swr_radio", "2.1")]));
        v.push(row("temp", r, &[("tc_mc", "61000"), ("sensor_mc", if sensor { "57000" } else { "" })]));
        v
    }

    fn file(rows: &[String]) -> Csv {
        parse_csv(&format!("{}\n{}\n", header(), rows.join("\n"))).unwrap()
    }

    fn all_chosen() -> Vec<String> {
        [("s1", 1500), ("s2", 3000), ("t1_mc", 70_000), ("t2_mc", 80_000), ("t3_mc", 90_000), ("t4_mc", 100_000), ("temperature_hysteresis_mc", 5_000), ("p_swr_mw", 20_000), ("p_temp_mw", 30_000), ("overvoltage_mv", 15_870)].iter().map(|(k, v)| chosen(k, *v)).collect()
    }

    fn check<'a>(d: &'a Derived, id: &str) -> &'a Check {
        d.checks.iter().find(|c| c.id == id).unwrap()
    }

    #[test]
    fn a_full_file() {
        let rows: Vec<String> = all_chosen().into_iter().chain(run(1, 1.0, true)).chain(run(2, 1.01, true)).collect();
        let d = derive(&file(&rows), 10).unwrap();
        assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
        let v = &d.value;
        assert_eq!(v.p_min_mw, Some(4000), "2 x the higher of the two bands' 2000");
        // REDUCE: 1 dB under 100 W is 79.4 W, first at 12.0 V: 12.3 V. UNKEY: the harmonic (-54
        // needed) and the IMD (-29 needed) first at 11.4 V: 11.7 V, 0.6 V below REDUCE.
        assert_eq!((v.reduce_mv, v.unkey_mv), (Some(12_300), Some(11_700)));
        assert_eq!(v.p_ssb_mean_mw, Some(20_000), "5 W mean at 25 W PEP, to 100 W PEP");
        // The fit over drives up to 16 is the square law here. At 48, 12 W is not 1 dB under the
        // fit's 14.4 W; at 64, 15 W is under 25.6 W - 1 dB: 15 000 x 0.9.
        assert_eq!(v.max_50mhz_mw, Some(13_500));
        // Offset 61 - 57 = 4 °C, + 5: each rating less 9 °C.
        assert_eq!(v.t_mc, [Some(61_000), Some(71_000), Some(81_000), Some(91_000)]);
        assert!(check(&d, "5-c").detail.contains("the AM field of 0087's tx_band entry: 3375 mW"), "{}", check(&d, "5-c").detail);
        let b = v.encode().unwrap();
        assert_eq!(b.len(), 60);
        assert_eq!(&b[..4], &1500u32.to_be_bytes());
        assert_eq!(&b[32..40], &[11_700u32.to_be_bytes(), 12_300u32.to_be_bytes()].concat()[..], "UNKEY at 32, REDUCE at 36");
        assert!(v.json().starts_with("{\"s1\":1500,\"s2\":3000,\"p_min_mw\":4000,\"t1_mc\":61000,"));
    }

    #[test]
    fn open_and_failing_checks() {
        // No run 2: 5-b open, not failed.
        let d = derive(&file(&all_chosen().into_iter().chain(run(1, 1.0, true)).collect::<Vec<_>>()), 10).unwrap();
        assert!(!check(&d, "5-b").pass && check(&d, "5-b").detail.starts_with("open: no run 2"));
        // Before P-SEN-6: T1-T4 null, 5-temp open, no bytes.
        let rows: Vec<String> = all_chosen().into_iter().chain(run(1, 1.0, false)).chain(run(2, 1.0, false)).collect();
        let d = derive(&file(&rows), 10).unwrap();
        assert_eq!(d.value.t_mc, [None; 4]);
        assert!(check(&d, "5-temp").detail.starts_with("open: no temp row has sensor_mc"));
        assert!(d.value.encode().is_none());
        // Run 2 off by 10 %: 5-b fails.
        let rows: Vec<String> = all_chosen().into_iter().chain(run(1, 1.0, true)).chain(run(2, 1.1, true)).collect();
        let d = derive(&file(&rows), 10).unwrap();
        assert!(!check(&d, "5-b").pass && check(&d, "5-b").detail.contains("P_ssb_mean 22000 against 20000"), "{}", check(&d, "5-b").detail);
        // A chosen field missing; P_swr below P_min.
        let c: Vec<String> = all_chosen().into_iter().filter(|r| !r.starts_with("s2,")).map(|r| if r.starts_with("p_swr_mw,") { chosen("p_swr_mw", 3000) } else { r }).collect();
        let d = derive(&file(&c.into_iter().chain(run(1, 1.0, true)).collect::<Vec<_>>()), 10).unwrap();
        assert!(check(&d, "5-chosen").detail.contains("missing: s2"));
        assert!(check(&d, "5-a").detail.contains("P_swr above P_min"), "{}", check(&d, "5-a").detail);
        // UNKEY too close to REDUCE: a 5-a failure; the value stays as measured.
        let close: Vec<String> = run(1, 1.0, true).into_iter().map(|r| r.replace("12000,,79000", "11600,,79000")).collect();
        let d = derive(&file(&all_chosen().into_iter().chain(close).collect::<Vec<_>>()), 10).unwrap();
        assert_eq!((d.value.reduce_mv, d.value.unkey_mv), (Some(11_900), Some(11_700)));
        assert!(check(&d, "5-a").detail.contains("UNKEY at least 0.5 V below REDUCE (never moved)"), "{}", check(&d, "5-a").detail);
    }

    #[test]
    fn rows_that_do_not_parse() {
        let e = |r: &str| derive(&file(&[r.to_string()]), 10).err().unwrap();
        assert!(e(&row("uv", 1, &[("supply_mv", "10900")])).contains("never go below 11000 mV"));
        assert!(e(&row("x", 1, &[])).contains("field \"x\": one of s1_s2"));
        assert!(e(&row("uv", 3, &[])).contains("run \"3\""));
        assert!(e(&chosen("p_min", 1)).contains("chosen field \"p_min\""));
        assert!(e(&chosen("s1", 1500).replace("HIS-12", "")).contains("rating_source names the rating"));
        assert!(e(&row("p_min", 1, &[("swr_radio", "two")])).contains("swr_radio \"two\": a number"));
    }
}
