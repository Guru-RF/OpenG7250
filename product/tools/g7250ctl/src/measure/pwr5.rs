// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! P-PWR-5, the PA bias (spec analysis/measurement-protocols.md 6.1; readings fixed with ctl on
//! 2026-12-06, a4bceb42 and 5f440ce2). Kind: unit. Encoding of Table P-4: the DAC codes of
//! channels 2, 7 and 8 (3 x u16, MSB first).
//!
//! - The rows, one per step: `run` (1, or 2 after a power cycle for 6.1-c), `channel` (2, 7, 8),
//!   `code` (u16), `supply_current_ma` (the bench supply's readout or the DMM, 0.3), `target_ma`
//!   (the quiescent current HIS-12 gives for the device the channel biases, typed in), `keyed`
//!   (true), `note`; optionally `raw_current` with `source` (the radio's word, 0098: information
//!   only, since P-SEN-6 converts it only once set).
//! - Per channel, in run 1: the rise is the current over the current with that channel at 0 (its
//!   row at code 0); the value is the last code whose rise is at or below the target.
//! - 6.1-a per channel: the rise at that code within 10 % of the target.
//! - 6.1-b: the P-SEN-3 file used (protocol 4 step 1) was measured with these codes: every used
//!   step 1 row (label `4.1-B`) carries the same three codes. Without the file, or with other
//!   codes, the check stays open (not a pass) and protocol 4 runs again.
//! - 6.1-c per channel: run 2's current at the found code within 10 % of run 1's.

use crate::json::Value as Json;
use crate::measure::datafile::{Check, Csv};
use crate::render::Json as Out;

pub const PARAMETER: &str = "P-PWR-5";
pub const SECTION: &str = "6.1";
pub const COLUMNS: [&str; 7] = ["run", "channel", "code", "supply_current_ma", "target_ma", "keyed", "note"];
/// The bias channels, in the order they are found and encoded.
pub const CHANNELS: [u8; 3] = [2, 7, 8];

/// The value: the codes of channels 2, 7 and 8.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Value {
    pub codes: [u16; 3],
}

impl Value {
    pub fn json(&self) -> String {
        Out::obj().raw("bias_ch2", self.codes[0]).raw("bias_ch7", self.codes[1]).raw("bias_ch8", self.codes[2]).end()
    }

    pub fn encode(&self) -> Vec<u8> {
        self.codes.iter().flat_map(|c| c.to_be_bytes()).collect()
    }
}

pub struct Derived {
    pub value: Value,
    pub checks: Vec<Check>,
    pub used: Vec<bool>,
    /// The source of the raw current words, when a row has one.
    pub source: Option<String>,
}

#[derive(Clone, Copy)]
struct Row {
    row: usize,
    run: u8,
    channel: u8,
    code: u16,
    ma: i64,
    target: i64,
}

/// 6.1-b from a P-SEN-3 data file: every used step 1 reading names `codes`. Err is the reason the
/// check stays open.
pub fn check_b(psen3: Option<&Json>, codes: [u16; 3]) -> Result<String, String> {
    let Some(f) = psen3 else { return Err("no P-SEN-3 file given (--psen3): run protocol 4 with these codes, then write this file again".into()) };
    if f.get("parameter").and_then(Json::str) != Some("P-SEN-3") {
        return Err("--psen3 is not a P-SEN-3 data file".into());
    }
    let Some(Json::Arr(rows)) = f.get("readings") else { return Err("the P-SEN-3 file has no readings".into()) };
    let step1: Vec<&Json> = rows.iter().filter(|r| r.get("used") == Some(&Json::Bool(true)) && r.get("label").and_then(Json::str).is_some_and(|l| l.starts_with("4.1-"))).collect();
    if step1.is_empty() {
        return Err("the P-SEN-3 file has no used step 1 row (label 4.1-B)".into());
    }
    for (n, r) in step1.iter().enumerate() {
        let got: Vec<Option<i64>> = ["bias_ch2", "bias_ch7", "bias_ch8"].iter().map(|k| r.get(k).and_then(Json::int)).collect();
        if got != codes.iter().map(|c| Some(*c as i64)).collect::<Vec<_>>() {
            let show = |v: &Option<i64>| v.map_or("none".to_string(), |x| x.to_string());
            return Err(format!(
                "step 1 row {n} of the P-SEN-3 file was logged with codes {}/{}/{}, not {}/{}/{}: run protocol 4 again with these codes",
                show(&got[0]),
                show(&got[1]),
                show(&got[2]),
                codes[0],
                codes[1],
                codes[2]
            ));
        }
    }
    Ok(format!("{} used step 1 rows of the P-SEN-3 file were logged with codes {}/{}/{}", step1.len(), codes[0], codes[1], codes[2]))
}

/// The derivation. A row that does not parse is an error naming its line, not a failed check.
pub fn derive(rows: &Csv, psen3: Option<&Json>) -> Result<Derived, String> {
    if let Some(m) = COLUMNS.iter().find(|k| rows.col(k).is_none()) {
        return Err(format!("no column {m} (columns: {}; optional raw_current, source)", COLUMNS.join(",")));
    }
    let text = |r: usize, k: &str| rows.text(r, k).unwrap_or("").trim().to_string();
    let int = |r: usize, k: &str, max: i64| -> Result<i64, String> {
        let t = text(r, k);
        t.parse::<i64>().ok().filter(|v| (0..=max).contains(v)).ok_or_else(|| format!("line {}: {k} {t:?}: an integer 0-{max}", r + 2))
    };
    let mut all = Vec::new();
    let mut source: Option<String> = None;
    for r in 0..rows.rows.len() {
        let run = int(r, "run", 2)? as u8;
        let channel = int(r, "channel", 8)? as u8;
        if run == 0 {
            return Err(format!("line {}: run 0: 1, or 2 after a power cycle", r + 2));
        }
        if !CHANNELS.contains(&channel) {
            return Err(format!("line {}: channel {channel}: 2, 7 or 8", r + 2));
        }
        if text(r, "keyed") != "true" {
            return Err(format!("line {}: keyed {:?}: every step is keyed with all-zero DUC samples (true)", r + 2, text(r, "keyed")));
        }
        if !text(r, "raw_current").is_empty() {
            let s = text(r, "source");
            if s != "get_sensors_raw" && s != "hp_status" {
                return Err(format!("line {}: source {s:?}: get_sensors_raw or hp_status for raw_current", r + 2));
            }
            source.get_or_insert(s);
        }
        all.push(Row { row: r, run, channel, code: int(r, "code", u16::MAX as i64)? as u16, ma: int(r, "supply_current_ma", i64::from(u32::MAX))?, target: int(r, "target_ma", i64::from(u32::MAX))? });
    }
    let mut codes = [0u16; 3];
    let mut checks = Vec::new();
    for (i, ch) in CHANNELS.iter().enumerate() {
        let one: Vec<Row> = all.iter().copied().filter(|x| x.run == 1 && x.channel == *ch).collect();
        let Some(base) = one.iter().find(|x| x.code == 0) else { return Err(format!("channel {ch}: no run 1 row at code 0, the base of its rise")) };
        let target = base.target;
        if let Some(x) = one.iter().find(|x| x.target != target) {
            return Err(format!("line {}: target_ma {} for channel {ch}, whose other rows give {target}", x.row + 2, x.target));
        }
        let found = one.iter().filter(|x| x.ma - base.ma <= target).max_by_key(|x| x.code).copied().unwrap_or(*base);
        codes[i] = found.code;
        let rise = found.ma - base.ma;
        checks.push(Check::new(
            "6.1-a",
            (rise - target).abs() * 10 <= target,
            format!("channel {ch}: code {} gives a rise of {rise} mA over {} mA, target {target} mA ({}within 10 %)", found.code, base.ma, if (rise - target).abs() * 10 <= target { "" } else { "not " }),
        ));
        let two = all.iter().rev().find(|x| x.run == 2 && x.channel == *ch && x.code == found.code);
        checks.push(match two {
            Some(t) => {
                let ok = (t.ma - found.ma).abs() * 10 <= found.ma;
                Check::new("6.1-c", ok, format!("channel {ch}: after the power cycle {} mA at code {}, run 1 {} mA ({}within 10 %)", t.ma, found.code, found.ma, if ok { "" } else { "not " }))
            }
            None => Check::new("6.1-c", false, format!("channel {ch}: no run 2 row at code {} (after a power cycle)", found.code)),
        });
    }
    let value = Value { codes };
    checks.push(match check_b(psen3, codes) {
        Ok(d) => Check::new("6.1-b", true, d),
        Err(why) => Check::new("6.1-b", false, format!("open: {why}")),
    });
    Ok(Derived { value, checks, used: vec![true; rows.rows.len()], source })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::datafile::parse_csv;

    const H: &str = "run,channel,code,supply_current_ma,target_ma,keyed,note";

    /// Channel 2 reaches 300 mA of rise at code 40; channel 7, 200 mA at 20; channel 8, 100 at 10.
    fn good() -> String {
        let mut t = format!("{H}\n");
        let mut base = 500;
        for (ch, target, per) in [(2, 300, 75), (7, 200, 100), (8, 100, 100)] {
            for (n, code) in [0, 10, 20, 30, 40, 50].iter().enumerate() {
                let ma = base + n as i64 * per;
                if ma - base > target + per / 2 {
                    break;
                }
                t += &format!("1,{ch},{code},{ma},{target},true,\n");
            }
            base += target;
        }
        t + "2,2,40,800,300,true,\n2,7,20,1000,200,true,\n2,8,10,1100,100,true,\n"
    }

    fn psen3(codes: [i64; 3]) -> Json {
        crate::json::parse(&format!(
            "{{\"parameter\":\"P-SEN-3\",\"readings\":[{{\"label\":\"4.1-0\",\"bias_ch2\":{},\"bias_ch7\":{},\"bias_ch8\":{},\"used\":true}},{{\"label\":\"4.2\",\"used\":true}}]}}",
            codes[0], codes[1], codes[2]
        ))
        .unwrap()
    }

    fn check<'a>(d: &'a Derived, id: &str, n: usize) -> &'a Check {
        d.checks.iter().filter(|c| c.id == id).nth(n).unwrap()
    }

    #[test]
    fn a_good_run() {
        let d = derive(&parse_csv(&good()).unwrap(), Some(&psen3([40, 20, 10]))).unwrap();
        assert_eq!(d.value.codes, [40, 20, 10]);
        assert!(d.checks.iter().all(|c| c.pass), "{:?}", d.checks);
        assert_eq!(check(&d, "6.1-a", 0).detail, "channel 2: code 40 gives a rise of 300 mA over 500 mA, target 300 mA (within 10 %)");
        assert_eq!(d.value.json(), "{\"bias_ch2\":40,\"bias_ch7\":20,\"bias_ch8\":10}");
        assert_eq!(d.value.encode(), [0, 40, 0, 20, 0, 10]);
        assert_eq!(d.source, None);
    }

    #[test]
    fn the_checks_that_stay_open_or_fail() {
        // 6.1-b: no file, other codes, or no step 1 row.
        let d = derive(&parse_csv(&good()).unwrap(), None).unwrap();
        assert!(!check(&d, "6.1-b", 0).pass && check(&d, "6.1-b", 0).detail.starts_with("open: no P-SEN-3 file given"));
        let d = derive(&parse_csv(&good()).unwrap(), Some(&psen3([40, 20, 11]))).unwrap();
        assert!(check(&d, "6.1-b", 0).detail.contains("logged with codes 40/20/11, not 40/20/10"), "{}", check(&d, "6.1-b", 0).detail);
        // 6.1-c: run 2 off by more than 10 %, or missing.
        let d = derive(&parse_csv(&good().replace("2,2,40,800,", "2,2,40,900,")).unwrap(), Some(&psen3([40, 20, 10]))).unwrap();
        assert!(!check(&d, "6.1-c", 0).pass && check(&d, "6.1-c", 0).detail.contains("900 mA at code 40, run 1 800 mA (not within 10 %)"));
        let d = derive(&parse_csv(&good().replace("2,8,10,1100,100,true,\n", "")).unwrap(), Some(&psen3([40, 20, 10]))).unwrap();
        assert!(check(&d, "6.1-c", 2).detail.contains("no run 2 row at code 10"));
        // 6.1-a: the last code under the target is far below it.
        let t = format!("{H}\n1,2,0,500,300,true,\n1,2,10,600,300,true,\n1,2,20,900,300,true,\n1,7,0,600,1,true,\n1,8,0,600,1,true,\n");
        let d = derive(&parse_csv(&t).unwrap(), None).unwrap();
        assert_eq!(d.value.codes[0], 10, "the rise at 20 (400) is above the target");
        assert!(!check(&d, "6.1-a", 0).pass);
    }

    #[test]
    fn rows_that_do_not_parse() {
        let e = |b: &str| derive(&parse_csv(&format!("{H}\n{b}")).unwrap(), None).err().unwrap();
        assert!(e("1,3,0,500,300,true,\n").contains("channel 3: 2, 7 or 8"));
        assert!(e("1,2,0,500,300,false,\n").contains("keyed \"false\""));
        assert!(e("3,2,0,500,300,true,\n").contains("run \"3\""));
        assert!(e("1,2,10,500,300,true,\n").contains("channel 2: no run 1 row at code 0"));
        assert!(e("1,2,0,500,300,true,\n1,2,10,600,250,true,\n").contains("target_ma 250 for channel 2"));
        let raw = derive(&parse_csv("run,channel,code,supply_current_ma,target_ma,keyed,note,raw_current,source\n1,2,0,500,1,true,,812,carrier\n").unwrap(), None).err().unwrap();
        assert!(raw.contains("source \"carrier\""), "{raw}");
        let d = derive(&parse_csv("run,channel,code,supply_current_ma,target_ma,keyed,note,raw_current,source\n1,2,0,500,1,true,,812,get_sensors_raw\n1,7,0,500,1,true,,,\n1,8,0,500,1,true,,,\n").unwrap(), None).unwrap();
        assert_eq!(d.source.as_deref(), Some("get_sensors_raw"));
    }
}
