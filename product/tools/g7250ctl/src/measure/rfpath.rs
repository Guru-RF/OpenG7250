// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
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
//! - `t_settle_us` = the longest × 1.1, rounded up; `t_rf_off_us` = 97 750 − `t_settle_us`
//!   (98.75 ms less `t_step` 1 ms, 0153).
//! - The verdict is pass when check 3 (`t_rf_off_us` above 0) passes and at least one band is
//!   confirmed.
//!
//! - Steps 5 and 6 (0127, accepted 2026-12-06; spec 47d9333e, c54361ab): a `0.7-4` row per ATU
//!   latch bit (`latch` PD13, PG2 or PG5; `bit` 0-7; `relay_clicked`, "" when none clicked;
//!   first the reference row, `latch` "all" and `bit` null, the relays that changed at the
//!   reference command, which is the power-on state (spec 311fc288);
//!   `antenna_port` ANT1, ANT2 or none, for PD13 bits 4-5 only) and a `0.7-5` row per SEND
//!   reading (`send_line` PF4, PF6, PC7, PH11 or null; `send_mv_rx` and `send_mv_tx` in whole mV;
//!   `pull_up` true or false, the resistor and voltage in `note`). They are hardware facts for
//!   the HIS: readings only, not in `value` or `encoded`, and judged by no check.
//!
//! - `0.7-2` passes when every change of step 2 was timed: each pair of adjacent confirmed bands
//!   whose bits differ (either direction; two bands on one filter bit move no relay), rx to tx,
//!   and tx to rx (spec 92bc86df). The verdict needs 0.7-2, 0.7-3
//!   and at least one confirmed band.

use crate::measure::datafile::{Check, Csv, Reading};
use crate::render::Json;

pub const PARAMETER: &str = "P-RF-path";
pub const SECTION: &str = "0.7";
/// The rows file's columns: checks 1 and 2 (0123), then steps 5 and 6 (0127).
pub const ROW_COLUMNS: [&str; 15] = ["check", "band_index", "bit", "relay_clicked", "edge_hz", "from", "to", "settle_us", "latch", "antenna_port", "send_line", "send_mv_rx", "send_mv_tx", "pull_up", "note"];
/// The columns a rows file needs (a file typed before 0127 has only these).
pub const NEEDED_COLUMNS: usize = 8;
/// The `latch` of step 5's reference row: all three latches at 0 (spec 311fc288).
pub const REFERENCE: &str = "all";
/// The ATU latches of step 5, in RF_PATH_TEST's order (0127).
pub const LATCHES: [&str; 3] = ["PD13", "PG2", "PG5"];
/// The PD13 bits whose antenna port is recorded (HIS 85 "Antennas", MEDIUM; 0127 item 6).
pub const ANTENNA_BITS: [u8; 2] = [4, 5];
/// The antenna ports a 0.7-4 row of PD13 bits 4-5 names (c54361ab).
pub const PORTS: [&str; 3] = ["ANT1", "ANT2", "none"];
/// The T/R lines a 0.7-5 row may name as SEND (empty: none found).
pub const SEND_LINES: [&str; 4] = ["PF4", "PF6", "PC7", "PH11"];
pub const METHODS: [&str; 2] = ["receive_path", "power_meter"];
/// B10.5's budget for `t_rf_off` + `t_settle`, µs (P-RF-3 mode 1): 98.75 ms less `t_step` 1 ms
/// (0153 (a), spec a3714140).
pub const BOUND_US: i64 = 97_750;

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
    if let Some(m) = ROW_COLUMNS[..NEEDED_COLUMNS].iter().find(|k| rows.col(k).is_none()) {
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
    // Steps 5 and 6 (0127): hardware facts, readings only.
    let mut facts: Vec<Reading> = Vec::new();
    let opt_int = |r: usize, k: &str| -> Result<String, String> {
        let t = text(r, k);
        if t.is_empty() || t.parse::<u32>().is_ok() { Ok(t) } else { Err(format!("line {}: {k} {t:?}: whole mV, or empty when not read", r + 2)) }
    };
    let needs = |r: usize, k: &str| -> Result<(), String> { if rows.col(k).is_none() { Err(format!("line {}: a {} row needs the column {k} (columns: {})", r + 2, text(r, "check"), ROW_COLUMNS.join(","))) } else { Ok(()) } };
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
            "0.7-4" => {
                needs(r, "latch")?;
                needs(r, "antenna_port")?;
                let latch = text(r, "latch");
                if latch == REFERENCE {
                    // The reference command, all latches 0: no bit, no port (311fc288).
                    if !text(r, "bit").is_empty() || !text(r, "antenna_port").is_empty() {
                        return Err(format!("line {}: the reference row (latch all) has no bit and no antenna_port", r + 2));
                    }
                    facts.push(reading(&[("check", "0.7-4".into()), ("latch", latch), ("bit", String::new()), ("relay_clicked", text(r, "relay_clicked"))], false));
                    continue;
                }
                if !LATCHES.contains(&latch.as_str()) {
                    return Err(format!("line {}: latch {latch:?}: PD13, PG2, PG5, or all for the reference", r + 2));
                }
                let bit = int(r, "bit", 7)? as u8;
                let port = text(r, "antenna_port");
                let named = latch == "PD13" && ANTENNA_BITS.contains(&bit);
                if named && !PORTS.contains(&port.as_str()) {
                    return Err(format!("line {}: antenna_port {port:?}: ANT1, ANT2 or none, for PD13 bits 4-5", r + 2));
                }
                if !named && !port.is_empty() {
                    return Err(format!("line {}: antenna_port {port:?}: only PD13 bits 4-5 name one; empty here", r + 2));
                }
                let mut f = vec![("check", "0.7-4".to_string()), ("latch", latch), ("bit", bit.to_string()), ("relay_clicked", text(r, "relay_clicked"))];
                if named {
                    f.push(("antenna_port", port));
                }
                facts.push(reading(&f, false));
            }
            "0.7-5" => {
                for k in ["send_line", "send_mv_rx", "send_mv_tx", "pull_up", "note"] {
                    needs(r, k)?;
                }
                let line = text(r, "send_line");
                if !line.is_empty() && !SEND_LINES.contains(&line.as_str()) {
                    return Err(format!("line {}: send_line {line:?}: PF4, PF6, PC7, PH11, or empty when none was found", r + 2));
                }
                let pull = text(r, "pull_up");
                if pull != "true" && pull != "false" {
                    return Err(format!("line {}: pull_up {pull:?}: true or false (the resistor and voltage in note)", r + 2));
                }
                facts.push(reading(
                    &[("check", "0.7-5".into()), ("send_line", line), ("send_mv_rx", opt_int(r, "send_mv_rx")?), ("send_mv_tx", opt_int(r, "send_mv_tx")?), ("pull_up", pull), ("note", text(r, "note"))],
                    false,
                ));
            }
            c => return Err(format!("line {}: check {c:?}: 0.7-1, 0.7-2, 0.7-4 or 0.7-5", r + 2)),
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
    // Two adjacent bands on one filter bit move no relay: no change to time between them.
    let mut missing: Vec<String> = confirmed
        .windows(2)
        .filter(|w| chain_a_bit[w[0]] != chain_a_bit[w[1]] && !pair(State::Band(w[0]), State::Band(w[1])))
        .map(|w| format!("band {} - band {}", w[0], w[1]))
        .collect();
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
            (Some(s), Some(o)) if o > 0 => format!("t_settle {s} us, t_rf_off = 97750 - {s} = {o} us"),
            (Some(s), Some(o)) => format!("t_rf_off = 97750 - {s} = {o} us, not above 0: stop and report (0.7 step 3)"),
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
    readings.extend(facts);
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
        parse_csv(&format!("{}\n{body}", ROW_COLUMNS[..NEEDED_COLUMNS].join(","))).unwrap()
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
        // 6100 x 1.1 = 6710; 97750 - 6710 = 91040.
        assert_eq!((d.value.t_settle_us, d.value.t_rf_off_us), (Some(6710), Some(91_040)));
        assert_eq!(d.readings.iter().map(|r| r.used).collect::<Vec<_>>(), [true, false, true, true, true, true, true, true]);
        let [rf2, rf3] = d.value.encoded().unwrap();
        assert_eq!((rf2.0, hex(&rf2.1)), ("P-RF-2", "00001a3600".to_string()));
        assert_eq!((rf3.0, hex(&rf3.1)), ("P-RF-3", "0100000000000163a0".to_string()));
        assert_eq!(d.value.json(), "{\"chain_a_bit\":[1,2,6],\"t_settle_us\":6710,\"recommand_before_settled\":0,\"mode\":1,\"p_rf_off_mw\":0,\"t_rf_off_us\":91040}");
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
        // 30 m and 20 m on one filter bit (edge 15 MHz): no band change to time between them.
        let shared = [Band { start_hz: 10_100_000, stop_hz: 10_150_000 }, Band { start_hz: 14_000_000, stop_hz: 14_350_000 }];
        let d = derive(&rows("0.7-1,0,3,K4,15000000,,,\n0.7-1,1,3,K4,15000000,,,\n0.7-2,,,,,rx,tx,6100\n0.7-2,,,,,tx,rx,5900\n"), &shared).unwrap();
        assert_eq!(d.value.chain_a_bit, [Some(3), Some(3)]);
        assert!(d.verdict(), "{:?}", d.checks);
        let d = derive(&rows("0.7-1,0,1,K2,8100000,,,\n"), &bands()).unwrap();
        assert_eq!((d.value.t_settle_us, check(&d, "0.7-3", 0).detail.as_str()), (None, "no settle time measured"));
        assert!(d.value.encoded().is_none());
    }

    #[test]
    fn a_guard_time_not_above_0_stops() {
        // 88864 us x 1.1 = 97751 (rounded up): t_rf_off -1 (97750 - 97751, 0153).
        let body = GOOD.replace("rx,tx,6100", "rx,tx,88864");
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
        assert!(e("0.7-3,,,,,,,\n").contains("0.7-1, 0.7-2, 0.7-4 or 0.7-5"));
        assert!(derive(&parse_csv("check,bit\n").unwrap(), &bands()).err().unwrap().contains("no column band_index"));
        // A 0.7-4 row in a file typed with only the first eight columns.
        assert!(e("0.7-4,,1,K9,,,,\n").contains("a 0.7-4 row needs the column latch"));
    }

    /// The full rows file: steps 5 and 6 (0127) are readings only, judged by no check.
    fn full(body: &str) -> Result<Derived, String> {
        derive(&parse_csv(&format!("{}\n{body}", ROW_COLUMNS.join(","))).unwrap(), &bands())
    }

    #[test]
    fn steps_5_and_6_are_hardware_facts() {
        let rows = GOOD.lines().map(|l| format!("{l},,,,,,,\n")).collect::<String>();
        let base = full(&rows).unwrap();
        let more = rows + "0.7-4,,,K3 K7,,,,,all,,,,,,\n0.7-4,,4,K20,,,,,PD13,ANT2,,,,,\n0.7-4,,0,,,,,,PG2,,,,,,\n0.7-5,,,,,,,,,,PF6,0,4980,false,\n0.7-5,,,,,,,,,,,,,true,10k to 5 V\n";
        let d = full(&more).unwrap();
        assert_eq!((d.value.clone(), d.checks.len(), d.verdict()), (base.value.clone(), base.checks.len(), base.verdict()), "not in value, and no check");
        let facts: Vec<_> = d.readings.iter().filter(|r| r.fields[0].1 == "0.7-4" || r.fields[0].1 == "0.7-5").collect();
        assert_eq!(facts.len(), 5);
        assert!(facts.iter().all(|r| !r.used));
        let kv = |i: usize| facts[i].fields.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>();
        assert_eq!(kv(0), ["check=0.7-4", "latch=all", "bit=", "relay_clicked=K3 K7"], "the reference row (311fc288)");
        assert_eq!(kv(1), ["check=0.7-4", "latch=PD13", "bit=4", "relay_clicked=K20", "antenna_port=ANT2"]);
        assert_eq!(kv(2), ["check=0.7-4", "latch=PG2", "bit=0", "relay_clicked="], "only PD13 bits 4-5 name a port");
        assert_eq!(kv(3), ["check=0.7-5", "send_line=PF6", "send_mv_rx=0", "send_mv_tx=4980", "pull_up=false", "note="]);
        assert_eq!(kv(4)[..2], ["check=0.7-5", "send_line="], "null in the file when no line moves SEND");
        assert_eq!(kv(4)[4..], ["pull_up=true", "note=10k to 5 V"]);
        // What a row may hold.
        let err = |row: &str| full(row).err().unwrap();
        assert!(err("0.7-4,,1,K,,,,,PA10,,,,,,\n").contains("latch \"PA10\": PD13, PG2, PG5, or all for the reference"));
        assert!(err("0.7-4,,0,K,,,,,all,,,,,,\n").contains("the reference row (latch all) has no bit"));
        assert!(err("0.7-4,,8,K,,,,,PG5,,,,,,\n").contains("bit \"8\": an integer 0-7"));
        assert!(err("0.7-4,,3,K,,,,,PD13,ANT1,,,,,\n").contains("only PD13 bits 4-5 name one"));
        assert!(err("0.7-4,,4,K,,,,,PD13,,,,,,\n").contains("ANT1, ANT2 or none"), "not empty (c54361ab)");
        assert!(err("0.7-5,,,,,,,,,,SEND,,,false,\n").contains("send_line \"SEND\": PF4, PF6, PC7, PH11"));
        assert!(err("0.7-5,,,,,,,,,,PF4,4.9,,false,\n").contains("send_mv_rx \"4.9\": whole mV"));
        assert!(err("0.7-5,,,,,,,,,,PF4,,,yes,\n").contains("pull_up \"yes\": true or false"));
    }

    #[test]
    fn the_file_text() {
        let base = "{\n  \"equipment\": [],\n  \"conditions\": {},\n  \"verdict\": \"pass\"\n}\n";
        let d = derive(&rows(GOOD), &bands()).unwrap();
        let e = d.value.encoded().unwrap();
        let j = json(base, "power_meter", Some(&e));
        assert_eq!(j, "{\n  \"equipment\": [],\n  \"check1_method\": \"power_meter\",\n  \"conditions\": {},\n  \"verdict\": \"pass\",\n  \"encoded\": {\"P-RF-2\":\"00001a3600\",\"P-RF-3\":\"0100000000000163a0\"}\n}\n");
        assert!(crate::json::parse(&j).is_ok());
        assert!(!json(base, "receive_path", None).contains("encoded"));
    }
}
