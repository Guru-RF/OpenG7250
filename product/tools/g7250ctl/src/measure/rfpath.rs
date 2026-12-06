// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The unkeyed RF-path checks of spec analysis/measurement-protocols.md 0.7 (0123): the record of
//! the chain A TX filter bit per band (check 1), the relay settle times (check 2) and the guard
//! time (check 3), with the provisional values a measurement build is built with. Kind: board,
//! so nothing is written to the radio; fw builds `encoded` in unchanged (P-RF-2 and P-RF-3 in
//! Table P-4's encodings; P-RF-1 has none and is built from `chain_a_bit`).
//!
//! The fields are spec's (spec/draft b00262a7, "The 0.7 data file"):
//! - the operator's rows file, one CSV with the columns of `ROW_COLUMNS`. A check 1 row
//!   (`check` 0.7-1) gives a band, a bit 0-6 tried for it, the relay that clicked (empty: none)
//!   and the edge measured (3 dB below the passband level; empty when none was measured). A check 2 row (`check` 0.7-2) gives
//!   a change (`from`, `to`: "band N", "rx" or "tx") and its settle time in whole µs.
//! - A bit is confirmed for a band when a relay clicked for it and its edge is at or above the
//!   band's stop and below twice the band's start. Where several bits qualify, the lowest edge
//!   wins. A band with none is not keyable (`chain_a_bit` null); that is not a fail. One `0.7-1`
//!   check per band.
//! - `t_settle_us` = the longest × 1.1, rounded up; `t_rf_off_us` = 98 750 − `t_settle_us`.
//! - The verdict is pass when check 3 (`t_rf_off_us` above 0) passes and at least one band is
//!   confirmed.
//!
//! - `0.7-2` passes when every change of step 2 was timed: each pair of adjacent confirmed bands
//!   (either direction), rx to tx, and tx to rx (spec 92bc86df). The verdict needs 0.7-2, 0.7-3
//!   and at least one confirmed band.

use crate::measure::datafile::{Check, Csv, Reading};
use crate::render::Json;

pub const PARAMETER: &str = "P-RF-path";
pub const SECTION: &str = "0.7";
pub const ROW_COLUMNS: [&str; 8] = ["check", "band_index", "bit", "relay_clicked", "edge_hz", "from", "to", "settle_us"];
pub const METHODS: [&str; 2] = ["receive_path", "power_meter"];
/// B10.5's bound on `t_rf_off` + `t_settle`, µs (P-RF-3 mode 1).
pub const BOUND_US: i64 = 98_750;

/// A band of the record (`tx_band` entry), Hz.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Band {
    pub start_hz: u64,
    pub stop_hz: u64,
}

/// The `value` object of 0.7.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    pub chain_a_bit: Vec<Option<u8>>,
    pub t_settle_us: Option<u32>,
    pub t_rf_off_us: Option<i64>,
}

impl Value {
    pub fn json(&self) -> String {
        let bits = Json::array(self.chain_a_bit.iter().map(|b| b.map_or("null".into(), |b| b.to_string())));
        let opt = |v: Option<i64>| v.map_or("null".into(), |v| v.to_string());
        Json::obj()
            .raw("chain_a_bit", bits)
            .raw("t_settle_us", opt(self.t_settle_us.map(i64::from)))
            .raw("recommand_before_settled", 0)
            .raw("mode", 1)
            .raw("p_rf_off_mw", 0)
            .raw("t_rf_off_us", opt(self.t_rf_off_us))
            .end()
    }

    /// P-RF-2 and P-RF-3 in Table P-4's encodings, when both values hold: P-RF-2 `t_settle`
    /// (u32 µs) and re-command before settled (u8, 0); P-RF-3 mode (u8, 1), `P_rf_off` (u32 mW,
    /// 0 in mode 1) and `t_rf_off` (u32 µs, above 0). MSB first (B2.5).
    pub fn encoded(&self) -> Option<[(&'static str, Vec<u8>); 2]> {
        let settle = self.t_settle_us.filter(|t| *t > 0)?;
        let off = u32::try_from(self.t_rf_off_us?).ok().filter(|t| *t > 0)?;
        let mut rf2 = settle.to_be_bytes().to_vec();
        rf2.push(0);
        let mut rf3 = vec![1];
        rf3.extend(0u32.to_be_bytes());
        rf3.extend(off.to_be_bytes());
        Some([("P-RF-2", rf2), ("P-RF-3", rf3)])
    }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The `encoded` object: {"P-RF-2": hex, "P-RF-3": hex}.
pub fn encoded_json(parts: &[(&str, Vec<u8>)]) -> String {
    parts.iter().fold(Json::obj(), |o, (k, b)| o.s(k, &hex(b))).end()
}

/// `t_settle_us` from the longest settle time: × 1.1, rounded up.
pub fn t_settle_us(longest_us: u32) -> u32 {
    ((longest_us as u64 * 11).div_ceil(10)).min(u32::MAX as u64) as u32
}

/// A state of a check 2 change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    Band(usize),
    Rx,
    Tx,
}

pub fn parse_state(s: &str, bands: usize) -> Result<State, String> {
    match s.trim() {
        "rx" => Ok(State::Rx),
        "tx" => Ok(State::Tx),
        t => {
            let n = t.strip_prefix("band ").and_then(|n| n.trim().parse::<usize>().ok()).ok_or_else(|| format!("{t:?}: \"band N\", \"rx\" or \"tx\""))?;
            if n >= bands {
                return Err(format!("band {n}: the record has {bands} tx_band entries"));
            }
            Ok(State::Band(n))
        }
    }
}

pub struct Derived {
    pub value: Value,
    pub checks: Vec<Check>,
    pub readings: Vec<Reading>,
}

impl Derived {
    pub fn verdict(&self) -> bool {
        self.checks.iter().all(|c| c.pass)
    }
}

fn reading(fields: &[(&str, String)], used: bool) -> Reading {
    Reading { fields: fields.iter().map(|(k, v)| (k.to_string(), v.clone())).collect(), used }
}

/// The derivation of 0.7 from the operator's rows and the record's bands. A row that does not
/// parse is an error (named by its line), not a failed check.
pub fn derive(rows: &Csv, bands: &[Band]) -> Result<Derived, String> {
    if let Some(m) = ROW_COLUMNS.iter().find(|k| rows.col(k).is_none()) {
        return Err(format!("no column {m} (columns: {})", ROW_COLUMNS.join(",")));
    }
    if bands.is_empty() {
        return Err("the record has no tx_band entry".into());
    }
    let text = |r: usize, k: &str| rows.text(r, k).unwrap_or("").trim().to_string();
    let int = |r: usize, k: &str, max: u64| -> Result<u64, String> {
        let t = text(r, k);
        t.parse::<u64>().ok().filter(|v| *v <= max).ok_or_else(|| format!("line {}: {k} {t:?}: an integer 0-{max}", r + 2))
    };
    // Check 1: (row, band, bit, edge, qualifies).
    let mut one: Vec<(usize, usize, u8, Option<u64>, bool)> = Vec::new();
    // Check 2: (row, from, to, settle_us).
    let mut two: Vec<(usize, State, State, u32)> = Vec::new();
    for r in 0..rows.rows.len() {
        match text(r, "check").as_str() {
            "0.7-1" => {
                let band = int(r, "band_index", bands.len() as u64 - 1)? as usize;
                let bit = int(r, "bit", 6)? as u8;
                let edge = if text(r, "edge_hz").is_empty() { None } else { Some(int(r, "edge_hz", u64::MAX)?) };
                let b = bands[band];
                let clicked = !text(r, "relay_clicked").is_empty();
                one.push((r, band, bit, edge, clicked && edge.is_some_and(|e| e >= b.stop_hz && e < 2 * b.start_hz)));
            }
            "0.7-2" => {
                let at = |e: String| format!("line {}: {e}", r + 2);
                let from = parse_state(&text(r, "from"), bands.len()).map_err(at)?;
                let to = parse_state(&text(r, "to"), bands.len()).map_err(at)?;
                if from == to {
                    return Err(format!("line {}: from and to are the same state", r + 2));
                }
                two.push((r, from, to, int(r, "settle_us", u32::MAX as u64)? as u32));
            }
            c => return Err(format!("line {}: check {c:?}: 0.7-1 or 0.7-2", r + 2)),
        }
    }
    // Check 1: per band, the qualifying row with the lowest edge.
    let mut chosen: Vec<Option<usize>> = vec![None; bands.len()];
    for (i, &(_, band, _, edge, ok)) in one.iter().enumerate() {
        if ok && chosen[band].is_none_or(|j| edge < one[j].3) {
            chosen[band] = Some(i);
        }
    }
    let chain_a_bit: Vec<Option<u8>> = chosen.iter().map(|c| c.map(|i| one[i].2)).collect();
    // One 0.7-1 per band: pass when confirmed; a band not confirmed is listed as not keyable and
    // is not a fail, unless no band is confirmed at all (then the verdict is fail, 0.7).
    let any = chain_a_bit.iter().any(Option::is_some);
    let mut checks: Vec<Check> = chain_a_bit
        .iter()
        .enumerate()
        .map(|(b, bit)| match bit {
            Some(bit) => Check::new("0.7-1", true, format!("band {b}: bit {bit} confirmed (edge {} Hz)", one[chosen[b].expect("chosen")].3.unwrap_or(0))),
            None if any => Check::new("0.7-1", true, format!("band {b}: not keyable, no bit confirmed")),
            None => Check::new("0.7-1", false, format!("band {b}: not keyable, and no band has a confirmed bit (a relay clicked, the edge at or above the band's stop and below twice its start)")),
        })
        .collect();
    // Check 2: the changes 0.7 step 2 names, and the longest.
    let pair = |a: State, b: State| two.iter().any(|&(_, f, t, _)| (f, t) == (a, b) || (f, t) == (b, a));
    let confirmed: Vec<usize> = (0..bands.len()).filter(|&b| chain_a_bit[b].is_some()).collect();
    let mut missing: Vec<String> = confirmed.windows(2).filter(|w| !pair(State::Band(w[0]), State::Band(w[1]))).map(|w| format!("band {} - band {}", w[0], w[1])).collect();
    // Receive to transmit and back: each direction (spec 92bc86df).
    for (f, t, name) in [(State::Rx, State::Tx, "rx -> tx"), (State::Tx, State::Rx, "tx -> rx")] {
        if !two.iter().any(|&(_, a, b, _)| (a, b) == (f, t)) {
            missing.push(name.into());
        }
    }
    let longest = two.iter().map(|t| t.3).max();
    checks.push(Check::new(
        "0.7-2",
        missing.is_empty() && longest.is_some(),
        if missing.is_empty() { format!("{} changes measured, the longest {} us", two.len(), longest.unwrap_or(0)) } else { format!("not measured: {}", missing.join(", ")) },
    ));
    let t_settle = longest.map(t_settle_us);
    let t_rf_off = t_settle.map(|t| BOUND_US - t as i64);
    checks.push(Check::new(
        "0.7-3",
        t_rf_off.is_some_and(|t| t > 0),
        match (t_settle, t_rf_off) {
            (Some(s), Some(o)) if o > 0 => format!("t_settle {s} us, t_rf_off = 98750 - {s} = {o} us"),
            (Some(s), Some(o)) => format!("t_rf_off = 98750 - {s} = {o} us, not above 0: stop and report (0.7 step 3)"),
            _ => "no settle time measured".to_string(),
        },
    ));
    let mut readings: Vec<Reading> = one
        .iter()
        .enumerate()
        .map(|(i, &(r, band, bit, edge, _))| {
            let b = bands[band];
            reading(
                &[
                    ("check", "0.7-1".into()),
                    ("band_index", band.to_string()),
                    ("band_start_hz", b.start_hz.to_string()),
                    ("band_stop_hz", b.stop_hz.to_string()),
                    ("bit", bit.to_string()),
                    ("relay_clicked", text(r, "relay_clicked")),
                    ("edge_hz", edge.map(|e| e.to_string()).unwrap_or_default()),
                ],
                chosen[band] == Some(i),
            )
        })
        .collect();
    let name = |s: State| match s {
        State::Band(n) => format!("band {n}"),
        State::Rx => "rx".into(),
        State::Tx => "tx".into(),
    };
    readings.extend(two.iter().map(|&(_, f, t, us)| reading(&[("check", "0.7-2".into()), ("from", name(f)), ("to", name(t)), ("settle_us", us.to_string())], true)));
    Ok(Derived { value: Value { chain_a_bit, t_settle_us: t_settle, t_rf_off_us: t_rf_off }, checks, readings })
}

/// The file's text: the 0.5 envelope (`base`, written with no `source`: 0.7 reads no raw words),
/// with `check1_method` after the equipment and the `encoded` object on a pass.
pub fn json(base: &str, method: &str, encoded: Option<&[(&str, Vec<u8>)]>) -> String {
    let mut j = base.replacen("  \"conditions\":", &format!("  \"check1_method\": {},\n  \"conditions\":", Json::str(method)), 1);
    if let Some(e) = encoded
        && let Some(head) = j.strip_suffix("\n}\n")
    {
        j = format!("{head},\n  \"encoded\": {}\n}}\n", encoded_json(e));
    }
    j
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::datafile::parse_csv;

    /// 40 m, 20 m and 6 m.
    fn bands() -> Vec<Band> {
        vec![Band { start_hz: 7_000_000, stop_hz: 7_200_000 }, Band { start_hz: 14_000_000, stop_hz: 14_350_000 }, Band { start_hz: 50_000_000, stop_hz: 52_000_000 }]
    }

    /// The check with this id (the n-th, for the per-band 0.7-1).
    fn check<'a>(d: &'a Derived, id: &str, n: usize) -> &'a Check {
        d.checks.iter().filter(|c| c.id == id).nth(n).unwrap()
    }

    fn rows(body: &str) -> Csv {
        parse_csv(&format!("{}\n{body}", ROW_COLUMNS.join(","))).unwrap()
    }

    const GOOD: &str = "\
0.7-1,0,1,K2,8100000,,,
0.7-1,0,2,K3,15000000,,,
0.7-1,1,2,K3,15000000,,,
0.7-1,2,6,K7,54000000,,,
0.7-2,,,,,band 0,band 1,4200
0.7-2,,,,,band 2,band 1,3900
0.7-2,,,,,rx,tx,6100
0.7-2,,,,,tx,rx,5800
";

    #[test]
    fn a_good_run() {
        let d = derive(&rows(GOOD), &bands()).unwrap();
        assert!(d.verdict(), "{:?}", d.checks);
        // Band 0: bits 1 and 2 qualify; the lower edge (bit 1) wins.
        assert_eq!(d.value.chain_a_bit, vec![Some(1), Some(2), Some(6)]);
        // 6100 x 1.1 = 6710; 98750 - 6710 = 92040.
        assert_eq!((d.value.t_settle_us, d.value.t_rf_off_us), (Some(6710), Some(92_040)));
        assert_eq!(d.readings.iter().map(|r| r.used).collect::<Vec<_>>(), [true, false, true, true, true, true, true, true]);
        let [rf2, rf3] = d.value.encoded().unwrap();
        assert_eq!((rf2.0, hex(&rf2.1)), ("P-RF-2", "00001a3600".to_string()));
        assert_eq!((rf3.0, hex(&rf3.1)), ("P-RF-3", "010000000000016788".to_string()));
        assert_eq!(d.value.json(), "{\"chain_a_bit\":[1,2,6],\"t_settle_us\":6710,\"recommand_before_settled\":0,\"mode\":1,\"p_rf_off_mw\":0,\"t_rf_off_us\":92040}");
        assert_eq!(d.checks.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(), ["0.7-1", "0.7-1", "0.7-1", "0.7-2", "0.7-3"], "one 0.7-1 per band");
        assert_eq!(check(&d, "0.7-1", 0).detail, "band 0: bit 1 confirmed (edge 8100000 Hz)");
    }

    #[test]
    fn t_settle_is_rounded_up() {
        assert_eq!((t_settle_us(10), t_settle_us(11), t_settle_us(0)), (11, 13, 0));
        assert_eq!(t_settle_us(89_773), 98_751, "98750.3 rounds up");
    }

    #[test]
    fn the_confirmation_rule() {
        // No click; an edge below the band's stop; an edge at twice the start (the next filter's
        // harmonic region): none confirms band 0, which is then not keyable, not a fail.
        // An empty edge (none measured) does not confirm either.
        let body = "0.7-1,0,1,,8100000,,,\n0.7-1,0,2,K3,7100000,,,\n0.7-1,0,3,K4,14000000,,,\n0.7-1,0,4,K5,,,,\n0.7-1,1,2,K3,14350000,,,\n0.7-1,2,6,K7,54000000,,,\n0.7-2,,,,,band 1,band 2,100\n0.7-2,,,,,tx,rx,100\n0.7-2,,,,,rx,tx,100\n";
        let d = derive(&rows(body), &bands()).unwrap();
        assert_eq!(d.value.chain_a_bit, vec![None, Some(2), Some(6)], "an edge equal to the stop qualifies");
        assert!(d.verdict(), "{:?}", d.checks);
        let c = check(&d, "0.7-1", 0);
        assert!(c.pass && c.detail == "band 0: not keyable, no bit confirmed", "{c:?}");
        assert!(d.readings[3].fields.contains(&("edge_hz".to_string(), String::new())), "an empty edge stays empty (null in the file)");
        assert!(d.value.json().starts_with("{\"chain_a_bit\":[null,2,6],"));
        // No band confirmed at all: fail.
        let d = derive(&rows("0.7-1,0,1,,8100000,,,\n0.7-2,,,,,band 0,band 1,1\n0.7-2,,,,,band 1,band 2,1\n0.7-2,,,,,rx,tx,1\n"), &bands()).unwrap();
        assert!(!check(&d, "0.7-1", 0).pass && !d.verdict());
    }

    #[test]
    fn check_2_needs_every_named_change() {
        // Bands 0 and 2 confirmed, 1 not: the change between 0 and 2 is the adjacent one.
        let one = "0.7-1,0,1,K2,8100000,,,\n0.7-1,2,6,K7,54000000,,,\n";
        let d = derive(&rows(&format!("{one}0.7-2,,,,,band 0,band 1,100\n")), &bands()).unwrap();
        assert_eq!(check(&d, "0.7-2", 0).detail, "not measured: band 0 - band 2, rx -> tx, tx -> rx");
        assert!(!d.verdict());
        let d = derive(&rows(&format!("{one}0.7-2,,,,,band 2,band 0,100\n0.7-2,,,,,tx,rx,90\n")), &bands()).unwrap();
        assert_eq!(check(&d, "0.7-2", 0).detail, "not measured: rx -> tx", "each direction");
        let d = derive(&rows(&format!("{one}0.7-2,,,,,band 2,band 0,100\n0.7-2,,,,,tx,rx,90\n0.7-2,,,,,rx,tx,95\n")), &bands()).unwrap();
        assert!(d.verdict(), "{:?}", d.checks);
        let d = derive(&rows("0.7-1,0,1,K2,8100000,,,\n"), &bands()).unwrap();
        assert_eq!((d.value.t_settle_us, check(&d, "0.7-3", 0).detail.as_str()), (None, "no settle time measured"));
        assert!(d.value.encoded().is_none());
    }

    #[test]
    fn a_guard_time_not_above_0_stops() {
        // 89773 us x 1.1 = 98751 (rounded up): t_rf_off -1.
        let body = GOOD.replace("rx,tx,6100", "rx,tx,89773");
        let d = derive(&rows(&body), &bands()).unwrap();
        assert_eq!(d.value.t_rf_off_us, Some(-1));
        let c = check(&d, "0.7-3", 0);
        assert!(!c.pass && c.detail.contains("not above 0: stop and report"), "{c:?}");
        assert!(d.value.encoded().is_none() && !d.verdict());
        assert!(d.value.json().ends_with("\"t_rf_off_us\":-1}"));
    }

    #[test]
    fn rows_that_do_not_parse() {
        let e = |body: &str| derive(&rows(body), &bands()).err().unwrap();
        assert!(e("0.7-1,0,7,K,8100000,,,\n").contains("line 2: bit \"7\": an integer 0-6"));
        assert!(e("0.7-1,3,1,K,8100000,,,\n").contains("band_index \"3\": an integer 0-2"));
        assert!(e("0.7-2,,,,,band 3,rx,10\n").contains("band 3: the record has 3"));
        assert!(e("0.7-2,,,,,rx,rx,10\n").contains("the same state"));
        assert!(e("0.7-2,,,,,rx,tx,1.5\n").contains("settle_us \"1.5\""), "whole us (0.5)");
        assert!(e("0.7-2,,,,,rx,TX,1\n").contains("\"band N\", \"rx\" or \"tx\""));
        assert!(e("0.7-3,,,,,,,\n").contains("0.7-1 or 0.7-2"));
        assert!(derive(&parse_csv("check,bit\n").unwrap(), &bands()).err().unwrap().contains("no column band_index"));
    }

    #[test]
    fn the_file_text() {
        let base = "{\n  \"equipment\": [],\n  \"conditions\": {},\n  \"verdict\": \"pass\"\n}\n";
        let d = derive(&rows(GOOD), &bands()).unwrap();
        let e = d.value.encoded().unwrap();
        let j = json(base, "power_meter", Some(&e));
        assert_eq!(j, "{\n  \"equipment\": [],\n  \"check1_method\": \"power_meter\",\n  \"conditions\": {},\n  \"verdict\": \"pass\",\n  \"encoded\": {\"P-RF-2\":\"00001a3600\",\"P-RF-3\":\"010000000000016788\"}\n}\n");
        assert!(crate::json::parse(&j).is_ok());
        assert!(!json(base, "receive_path", None).contains("encoded"));
    }
}
