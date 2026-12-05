// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `measure check FILE...`: a data file against spec analysis/measurement-protocols.md 0.5 (the
//! envelope) and the value forms ctl knows (1.3 P-RX-2, 2.6 P-SEN-1, 6.2 P-PWR-1): fields and
//! their types, the integer units, the readings and their `used`, the verdict and `encoded`
//! rules, and the file name. Every deviation is listed; a file passes only with none. Any
//! tool's file can be checked, not only ctl's.

use crate::json::{self, Value};
use crate::measure::datafile::FORMAT;
use crate::measure::{psen1, psen2, psen3, pwr1, rx};

/// Check one data file's text, named `name` (its file name, for the name rule). Returns the
/// deviations; empty means the file passes.
pub fn check(name: &str, text: &str) -> Vec<String> {
    let v = match json::parse(text) {
        Ok(v) => v,
        Err(e) => return vec![format!("not JSON: {e}")],
    };
    let mut d = Vec::new();
    let Value::Obj(top) = &v else { return vec!["the file is not a JSON object".into()] };
    let known = ["format", "parameter", "kind", "protocol", "unit", "build", "date", "operator", "equipment", "conditions", "source", "readings", "value", "checks", "verdict", "encoded"];
    for (k, _) in top {
        if !known.contains(&k.as_str()) {
            d.push(format!("{k}: not a field of 0.5"));
        }
    }
    let s = |k: &str, d: &mut Vec<String>| -> Option<String> {
        match v.get(k) {
            None => {
                d.push(format!("{k}: missing"));
                None
            }
            Some(Value::Str(x)) if !x.is_empty() => Some(x.clone()),
            Some(x) => {
                d.push(format!("{k}: a non-empty string, not {}", x.kind()));
                None
            }
        }
    };
    if let Some(f) = s("format", &mut d)
        && f != FORMAT
    {
        d.push(format!("format: {f}, not {FORMAT}"));
    }
    let parameter = s("parameter", &mut d);
    let kind = s("kind", &mut d);
    if let Some(k) = &kind
        && k != "unit"
        && k != "board"
    {
        d.push(format!("kind: {k}, not unit or board"));
    }
    if let Some(p) = s("protocol", &mut d)
        && !(p.starts_with("measurement-protocols.md ") && p.contains(", spec/draft "))
    {
        d.push(format!("protocol: {p}, not \"measurement-protocols.md <section>, spec/draft <commit>\""));
    }
    // unit
    let mut mac = None;
    match v.get("unit") {
        Some(u @ Value::Obj(_)) => {
            match u.get("mac").and_then(Value::str) {
                Some(m) if m.len() == 12 && m.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)) => mac = Some(m.to_string()),
                _ => d.push("unit.mac: 12 lower-case hex digits".into()),
            }
            if u.get("serial").and_then(Value::str).is_none_or(str::is_empty) {
                d.push("unit.serial: a non-empty string".into());
            }
        }
        _ => d.push("unit: missing or not an object".into()),
    }
    // build
    match v.get("build") {
        Some(b @ Value::Obj(_)) => {
            if b.get("fw_version").and_then(Value::int).is_none_or(|x| !(0..=255).contains(&x)) {
                d.push("build.fw_version: an integer 0-255 (as discovery reports it, B3)".into());
            }
            if b.get("beta").and_then(Value::int).is_none_or(|x| !(0..=1).contains(&x)) {
                d.push("build.beta: 0 or 1".into());
            }
            if b.get("version_string").and_then(Value::str).is_none() {
                d.push("build.version_string: a string".into());
            }
        }
        _ => d.push("build: missing or not an object".into()),
    }
    let date = s("date", &mut d);
    if let Some(t) = &date
        && !iso_utc(t)
    {
        d.push(format!("date: {t}, not YYYY-MM-DDTHH:MM:SSZ"));
    }
    s("operator", &mut d);
    match v.get("equipment") {
        Some(Value::Arr(e)) if !e.is_empty() => {
            for (i, x) in e.iter().enumerate() {
                for f in ["role", "model", "serial", "cal_date"] {
                    if x.get(f).and_then(Value::str).is_none() {
                        d.push(format!("equipment[{i}].{f}: a string"));
                    }
                }
            }
        }
        _ => d.push("equipment: a non-empty array".into()),
    }
    match v.get("conditions") {
        Some(c @ Value::Obj(_)) => {
            for f in ["supply_mV", "ambient_mC"] {
                match c.get(f) {
                    Some(Value::Null) => {}
                    Some(x) if x.int().is_some() => {}
                    _ => d.push(format!("conditions.{f}: an integer or null")),
                }
            }
        }
        _ => d.push("conditions: missing or not an object".into()),
    }
    let sources = ["get_sensors_raw", "hp_status"];
    if let Some(src) = s("source", &mut d)
        && !sources.contains(&src.as_str())
    {
        d.push(format!("source: {src}, not get_sensors_raw or hp_status"));
    }
    // readings
    let mut used = 0;
    match v.get("readings") {
        Some(Value::Arr(r)) => {
            for (i, row) in r.iter().enumerate() {
                let Value::Obj(m) = row else {
                    d.push(format!("readings[{i}]: not an object"));
                    continue;
                };
                match row.get("used") {
                    Some(Value::Bool(u)) => used += *u as usize,
                    _ => d.push(format!("readings[{i}].used: missing or not a boolean")),
                }
                if let Some(x) = row.get("source")
                    && !x.str().is_some_and(|s| sources.contains(&s))
                {
                    d.push(format!("readings[{i}].source: get_sensors_raw or hp_status"));
                }
                if let Some((k, _)) = m.iter().find(|(_, x)| matches!(x, Value::Arr(_) | Value::Obj(_))) {
                    d.push(format!("readings[{i}].{k}: a reading holds values, not arrays or objects"));
                }
            }
        }
        _ => d.push("readings: missing or not an array".into()),
    }
    // checks and verdict
    let mut all_pass = true;
    match v.get("checks") {
        Some(Value::Arr(c)) if !c.is_empty() => {
            for (i, x) in c.iter().enumerate() {
                if x.get("id").and_then(Value::str).is_none_or(str::is_empty) {
                    d.push(format!("checks[{i}].id: a non-empty string"));
                }
                match x.get("pass") {
                    Some(Value::Bool(p)) => all_pass &= *p,
                    _ => d.push(format!("checks[{i}].pass: a boolean")),
                }
                if x.get("detail").and_then(Value::str).is_none() {
                    d.push(format!("checks[{i}].detail: a string"));
                }
            }
        }
        _ => {
            all_pass = false;
            d.push("checks: a non-empty array".into());
        }
    }
    let verdict = s("verdict", &mut d);
    match verdict.as_deref() {
        Some("pass") if !all_pass => d.push("verdict: pass, but a check failed (0.5: pass only if every check passes)".into()),
        Some("fail") if all_pass && v.get("checks").is_some() => d.push("verdict: fail, but every check passed".into()),
        Some("pass") | Some("fail") | None => {}
        Some(x) => d.push(format!("verdict: {x}, not pass or fail")),
    }
    if verdict.as_deref() == Some("pass") && used == 0 {
        d.push("readings: no row is used, yet the verdict is pass".into());
    }
    // value and encoded
    let bytes = match (parameter.as_deref(), v.get("value")) {
        (_, None) => {
            d.push("value: missing".into());
            None
        }
        (Some(p), Some(val)) => value_form(p, val, &mut d),
        (None, Some(_)) => None,
    };
    if let Some(e) = v.get("encoded") {
        match e.str() {
            Some(h) if h.len().is_multiple_of(2) && !h.is_empty() && h.chars().all(|c| c.is_ascii_hexdigit()) => {
                if verdict.as_deref() != Some("pass") {
                    d.push("encoded: present, but the verdict is not pass (a unit value is written only from a file that passed)".into());
                }
                if kind.as_deref() == Some("board") {
                    d.push("encoded: a board value is not written to the radio (0094 (b))".into());
                }
                if let Some(b) = &bytes {
                    let want: String = b.iter().map(|x| format!("{x:02x}")).collect();
                    if h.to_ascii_lowercase() != want {
                        d.push(format!("encoded: does not follow from value (value gives {want})"));
                    }
                }
            }
            _ => d.push("encoded: a string of hex digit pairs".into()),
        }
    }
    // the name: <mac>-<parameter>-<YYYYMMDD>T<HHMMSS>Z.json
    if let (Some(m), Some(p), Some(t)) = (&mac, &parameter, &date)
        && iso_utc(t)
    {
        let stamp: String = t.chars().filter(|c| c.is_ascii_digit()).collect();
        let want = format!("{m}-{p}-{}T{}Z.json", &stamp[..8], &stamp[8..14]);
        let base = name.rsplit('/').next().unwrap_or(name);
        if base != want {
            d.push(format!("file name: {base}, 0.5 gives {want} from unit.mac, parameter and date"));
        }
    }
    d
}

fn iso_utc(t: &str) -> bool {
    let b = t.as_bytes();
    b.len() == 20 && b[4] == b'-' && b[7] == b'-' && b[10] == b'T' && b[13] == b':' && b[16] == b':' && b[19] == b'Z' && [0, 1, 2, 3, 5, 6, 8, 9, 11, 12, 14, 15, 17, 18].iter().all(|i| b[*i].is_ascii_digit())
}

/// An integer field of `o` within `lo..=hi`.
fn int(o: &Value, k: &str, lo: i64, hi: i64, at: &str, d: &mut Vec<String>) -> Option<i64> {
    match o.get(k) {
        Some(x) => match x.int() {
            Some(n) if (lo..=hi).contains(&n) => Some(n),
            Some(n) => {
                d.push(format!("{at}{k}: {n} outside {lo}-{hi}"));
                None
            }
            None => {
                d.push(format!("{at}{k}: an integer, not {}", x.kind()));
                None
            }
        },
        None => {
            d.push(format!("{at}{k}: missing"));
            None
        }
    }
}

fn fields(o: &Value, want: &[&str], at: &str, d: &mut Vec<String>) {
    if let Value::Obj(m) = o {
        for (k, _) in m {
            if !want.contains(&k.as_str()) {
                d.push(format!("{at}{k}: not a field of this form"));
            }
        }
    } else {
        d.push(format!("{at}: not an object"));
    }
}

const U8: i64 = 255;
const U16: i64 = 65_535;
const U32: i64 = 4_294_967_295;

/// The value form of `parameter`, and its bytes when it holds.
fn value_form(parameter: &str, v: &Value, d: &mut Vec<String>) -> Option<Vec<u8>> {
    let before = d.len();
    let arr = |k: &str, d: &mut Vec<String>| -> Vec<Value> {
        match v.get(k) {
            Some(Value::Arr(a)) => a.clone(),
            _ => {
                d.push(format!("value.{k}: an array"));
                Vec::new()
            }
        }
    };
    let bytes = match parameter {
        "P-SEN-1" => {
            fields(v, &["detector_kind", "coupler", "filled", "n_divisor", "supply_c", "sets"], "value.", d);
            let val = psen1::Value {
                detector_kind: int(v, "detector_kind", 0, U8, "value.", d).unwrap_or(0) as u8,
                coupler: int(v, "coupler", 0, U8, "value.", d).unwrap_or(0) as u8,
                filled: int(v, "filled", 0, U8, "value.", d).unwrap_or(0) as u8,
                n_divisor: int(v, "n_divisor", 0, U16, "value.", d).unwrap_or(0) as u16,
                supply_c: int(v, "supply_c", 0, U32, "value.", d).unwrap_or(0) as u32,
                sets: arr("sets", d)
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        let at = format!("value.sets[{i}].");
                        fields(s, &["fwd_c1", "fwd_c2", "rev_c1", "rev_c2", "exc_c1", "exc_c2"], &at, d);
                        let set = psen1::Set { fwd_c1: int(s, "fwd_c1", 0, U32, &at, d).unwrap_or(0) as u32, rev_c1: int(s, "rev_c1", 0, U32, &at, d).unwrap_or(0) as u32, exc_c1: int(s, "exc_c1", 0, U32, &at, d).unwrap_or(0) as u32 };
                        // c2: 50 for a filled quantity, 0 for an unfilled one (2.1).
                        for (c1, k) in [(set.fwd_c1, "fwd_c2"), (set.rev_c1, "rev_c2"), (set.exc_c1, "exc_c2")] {
                            let want = if c1 == 0 { 0 } else { psen1::C2 as i64 };
                            if let Some(c2) = int(s, k, 0, U32, &at, d)
                                && c2 != want
                            {
                                d.push(format!("{at}{k}: {c2}, 2.1 gives {want}"));
                            }
                        }
                        set
                    })
                    .collect(),
            };
            // n is 1 or tx_band_count; the record is not at hand here, so any n the bytes hold.
            d.extend(val.rule_errors(val.sets.len()).into_iter().map(|e| format!("value: {e} (Table P-2)")));
            Some(val.encode())
        }
        "P-RX-2" => {
            fields(v, &["flags", "tuning_word_offset", "other_tuning_word", "word_at_offset_19", "rates"], "value.", d);
            let mut p = rx::Params {
                flags: int(v, "flags", 0, 3, "value.", d).unwrap_or(0) as u8,
                tuning_offset: int(v, "tuning_word_offset", 0, U8, "value.", d).unwrap_or(0) as u8,
                other_word: int(v, "other_tuning_word", 0, U32, "value.", d).unwrap_or(0) as u32,
                word19: int(v, "word_at_offset_19", 0, U32, "value.", d).unwrap_or(0) as u32,
                rates: Vec::new(),
            };
            if !matches!(p.tuning_offset, 1 | 5) {
                d.push(format!("value.tuning_word_offset: {}, 1 or 5", p.tuning_offset));
            }
            let rates = arr("rates", d);
            if rates.is_empty() {
                d.push("value.rates: at least one rate (a rate without a captured frame is not offered)".into());
            }
            for (i, r) in rates.iter().enumerate() {
                let at = format!("value.rates[{i}].");
                fields(r, &["rate_index", "byte_0", "bytes_9_18"], &at, d);
                let index = int(r, "rate_index", 0, 3, &at, d).unwrap_or(0) as u8;
                let byte0 = int(r, "byte_0", 0, U8, &at, d).unwrap_or(0) as u8;
                let b = r.get("bytes_9_18").and_then(Value::str).and_then(|h| (0..h.len()).step_by(2).map(|j| h.get(j..j + 2).and_then(|x| u8::from_str_radix(x, 16).ok())).collect::<Option<Vec<u8>>>()).and_then(|v| <[u8; 10]>::try_from(v).ok());
                if b.is_none() {
                    d.push(format!("{at}bytes_9_18: 20 hex digits"));
                }
                if p.rates.iter().any(|x| x.index == index) {
                    d.push(format!("{at}rate_index: {index} twice"));
                }
                p.rates.push(rx::RateFrame { ksps: [384, 192, 96, 48][index as usize & 3], index, byte0, bytes9_18: b.unwrap_or_default() });
            }
            Some(rx::encode(&p))
        }
        "P-PWR-1" => {
            fields(v, &["sets"], "value.", d);
            let sets: Vec<pwr1::Set> = arr("sets", d)
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    fields(s, &["points"], &format!("value.sets[{i}]."), d);
                    let pts = match s.get("points") {
                        Some(Value::Arr(p)) => p.clone(),
                        _ => {
                            d.push(format!("value.sets[{i}].points: an array"));
                            Vec::new()
                        }
                    };
                    pts.iter()
                        .enumerate()
                        .map(|(j, p)| {
                            let at = format!("value.sets[{i}].points[{j}].");
                            fields(p, &["drive", "power_mw"], &at, d);
                            (int(p, "drive", 0, U8, &at, d).unwrap_or(0) as u8, int(p, "power_mw", 0, U32, &at, d).unwrap_or(0) as u32)
                        })
                        .collect()
                })
                .collect();
            d.extend(pwr1::rule_errors(&sets, sets.len()).into_iter().map(|e| format!("value: {e} (Table P-4)")));
            Some(pwr1::encode(&sets))
        }
        "P-SEN-2" => {
            fields(v, &["sensors"], "value.", d);
            let e: Vec<psen2::Entry> = arr("sensors", d)
                .iter()
                .enumerate()
                .map(|(i, x)| {
                    let at = format!("value.sensors[{i}].");
                    fields(x, &["kind", "index", "read_period_us", "response_us", "detection_ms"], &at, d);
                    psen2::Entry {
                        kind: int(x, "kind", 0, U8, &at, d).unwrap_or(0) as u8,
                        index: int(x, "index", 0, U8, &at, d).unwrap_or(0) as u8,
                        read_period_us: int(x, "read_period_us", 0, U32, &at, d).unwrap_or(0) as u32,
                        response_us: int(x, "response_us", 0, U32, &at, d).unwrap_or(0) as u32,
                        detection_ms: int(x, "detection_ms", 0, U32, &at, d).unwrap_or(0) as u32,
                    }
                })
                .collect();
            d.extend(psen2::rule_errors(&e).into_iter().map(|x| format!("value: {x} (Table P-4)")));
            Some(psen2::encode(&e))
        }
        "P-SEN-3" => {
            fields(v, &["threshold_mw", "t_blank_us", "cw_gap_us"], "value.", d);
            let x = psen3::Value3 {
                threshold_mw: int(v, "threshold_mw", 0, U32, "value.", d).unwrap_or(0) as u32,
                t_blank_us: int(v, "t_blank_us", 0, U32, "value.", d).unwrap_or(0) as u32,
                cw_gap_us: int(v, "cw_gap_us", 0, U32, "value.", d).unwrap_or(0) as u32,
            };
            Some(x.encode())
        }
        p => {
            d.push(format!("value: ctl knows no value form for {p} (it checks P-RX-2, P-SEN-1, P-SEN-2, P-SEN-3 and P-PWR-1)"));
            None
        }
    };
    // Bytes only from a value that holds.
    bytes.filter(|_| d.len() == before)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::datafile::{parse_meta, readings, Check, File, Unit};

    fn file(value: &str, checks: &[Check], encoded: Option<&[u8]>, parameter: &str) -> (String, String) {
        let unit = Unit { mac: "0200000000aa".into(), serial: "7250-0042".into(), fw_version: 1, beta: 1, version_string: "1.2.300".into() };
        let meta = parse_meta("operator = ON8ST\nequipment = dmm, M, 1, 2026-06-01\n").unwrap();
        let csv = crate::measure::datafile::parse_csv("label,dmm_mV\np1,13800\n").unwrap();
        let r = readings(&csv, &[true]);
        let f = File { parameter, kind: "unit", section: "2", unit: &unit, start: 1_797_328_800, meta: &meta, source: crate::measure::datafile::SOURCE_HP_STATUS, readings: &r, value: value.into(), checks, encoded };
        (f.name(), f.json())
    }

    fn sen1() -> psen1::Value {
        psen1::Value { detector_kind: 1, coupler: 1, filled: 11, n_divisor: 4000, supply_c: 20_000_000, sets: vec![psen1::Set { fwd_c1: 14_142_136, rev_c1: 11_313_708, exc_c1: 0 }] }
    }

    #[test]
    fn a_file_ctl_wrote_passes() {
        let v = sen1();
        let (n, j) = file(&v.json(), &[Check::new("2.2-a", true, "")], Some(&v.encode()), "P-SEN-1");
        assert_eq!(check(&n, &j), Vec::<String>::new());
        // A failed one with no encoded value passes the check too: it is well formed.
        let (n, j) = file(&v.json(), &[Check::new("2.1-N", false, "")], None, "P-SEN-1");
        assert_eq!(check(&n, &j), Vec::<String>::new());
    }

    #[test]
    fn every_deviation_is_named() {
        let v = sen1();
        let good = file(&v.json(), &[Check::new("2.2-a", true, "")], Some(&v.encode()), "P-SEN-1");
        let has = |text: &str, why: &str| {
            let d = check(&good.0, text);
            assert!(d.iter().any(|x| x.contains(why)), "{why}: {d:?}");
        };
        has(&good.1.replace("\"verdict\": \"pass\"", "\"verdict\": \"fail\""), "every check passed");
        has(&good.1.replace("\"pass\":true", "\"pass\":false"), "but a check failed");
        has(&good.1.replace("\"hp_status\"", "\"dmm\""), "source: dmm");
        has(&good.1.replace("\"mac\":\"0200000000aa\"", "\"mac\":\"02:00:00:00:00:aa\""), "unit.mac");
        has(&good.1.replace("\"supply_c\":20000000", "\"supply_c\":20000000.5"), "value.supply_c: an integer");
        has(&good.1.replace("\"supply_c\":20000000", "\"supply_c\":20000001"), "encoded: does not follow from value");
        has(&good.1.replace("\"exc_c2\":0", "\"exc_c2\":50000000"), "exc_c2: 50000000, 2.1 gives 0");
        has(&good.1.replace("\"coupler\":1", "\"coupler\":3"), "coupler 3: 1 or 2 (Table P-2)");
        has(&good.1.replace("\"used\":true", "\"used\":\"yes\""), "used: missing or not a boolean");
        has(&good.1.replace("\"date\": \"2026-12-15T10:00:00Z\"", "\"date\": \"2026-12-15 10:00\""), "date: ");
        has(&good.1.replace("\"date\": \"2026-12-15T10:00:00Z\"", "\"date\": \"2026-12-15T10:00:01Z\""), "file name: ");
        has(&good.1.replace("\"format\"", "\"formatx\""), "format: missing");
        has(&good.1.replacen("{\n", "{\n  \"extra\": 1,\n", 1), "extra: not a field of 0.5");
        has("{", "not JSON");
        // ctl never writes encoded on a fail; another tool might.
        let (n, j) = file(&v.json(), &[Check::new("x", false, "")], None, "P-SEN-1");
        let hex: String = v.encode().iter().map(|b| format!("{b:02x}")).collect();
        let j = j.replace("\"verdict\": \"fail\"", &format!("\"verdict\": \"fail\",\n  \"encoded\": \"{hex}\""));
        assert!(check(&n, &j).iter().any(|x| x.contains("encoded: present, but the verdict is not pass")), "{:?}", check(&n, &j));
        let (n, j) = file("{}", &[Check::new("x", true, "")], None, "P-PWR-2");
        assert!(check(&n, &j).iter().any(|x| x.contains("no value form for P-PWR-2")));
    }

    #[test]
    fn the_other_value_forms() {
        let p = rx::parse_params("flags = 0\ntuning_offset = 1\nother_word = 3\nword19 = 7\nrate = 48 byte0=0x11 bytes9_18=a0a0a0a0a0a0a0a0a0a0\n").unwrap();
        let rx_value = crate::measure::rx1::value_json(&p);
        let (n, j) = file(&rx_value, &[Check::new("1.1-a", true, "")], Some(&rx::encode(&p)), "P-RX-2");
        assert_eq!(check(&n, &j), Vec::<String>::new());
        assert!(check(&n, &j.replace("\"tuning_word_offset\":1", "\"tuning_word_offset\":2")).iter().any(|x| x.contains("1 or 5")));
        assert!(check(&n, &j.replace("a0a0a0a0a0a0a0a0a0a0", "a0a0")).iter().any(|x| x.contains("20 hex digits")));
        let sets = vec![vec![(0u8, 0u32), (16, 394)]];
        let (n, j) = file(&pwr1::value_json(&sets), &[Check::new("6.2-a", true, "")], Some(&pwr1::encode(&sets)), "P-PWR-1");
        assert_eq!(check(&n, &j), Vec::<String>::new());
        assert!(check(&n, &j.replace("{\"drive\":16", "{\"drive\":0")).iter().any(|x| x.contains("do not increase")));
        assert!(check(&n, &j.replace("\"power_mw\":394", "\"power_mw\":-1")).iter().any(|x| x.contains("outside 0-")));
    }
}
