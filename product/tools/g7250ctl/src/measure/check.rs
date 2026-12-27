// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `measure check FILE...`: a data file against spec analysis/measurement-protocols.md 0.5 (the
//! envelope) and the value forms ctl knows (1.3 P-RX-2, 2.6 P-SEN-1, 6.2 P-PWR-1): fields and
//! their types, the integer units, the readings and their `used`, the verdict and `encoded`
//! rules, and the file name. Every deviation is listed; a file passes only with none. Any
//! tool's file can be checked, not only ctl's.

use crate::json::{self, Value};
use crate::measure::datafile::FORMAT;
use crate::measure::{prf3, psen1, psen2, psen3, pwr1, pwr2, pwr5, rfpath, rx};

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
    // 0.7's file (P-RF-path): no raw words, so no source; check1_method; encoded an object.
    let rf_path = v.get("parameter").and_then(Value::str) == Some(rfpath::PARAMETER);
    // P-RF-3 from protocol 4 step 5: scope times only, so no source either.
    let no_source = rf_path || v.get("parameter").and_then(Value::str) == Some(prf3::PARAMETER);
    // 6.1 and 5 read bench instruments; a raw word beside them (with its source) is optional, so
    // their files have a source only when a reading has one.
    let source_optional = matches!(v.get("parameter").and_then(Value::str), Some("P-PWR-5" | "P-PWR-2"));
    for (k, _) in top {
        if !known.contains(&k.as_str()) && !(rf_path && k == "check1_method") {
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
            // fw's start lines (spec bb2b5d7a): optional, so files from before them still read.
            match b.get("start_lines") {
                None => {}
                Some(Value::Arr(a)) if a.iter().all(|l| l.str().is_some_and(|t| t.starts_with("measurement build:"))) => {}
                Some(_) => d.push("build.start_lines: an array of fw's \"measurement build: ...\" lines".into()),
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
    if rf_path {
        if v.get("source").is_some() {
            d.push("source: 0.7 reads no raw words, so its file has none".into());
        }
        if let Some(m) = s("check1_method", &mut d)
            && !rfpath::METHODS.contains(&m.as_str())
        {
            d.push(format!("check1_method: {m}, not receive_path or power_meter"));
        }
        if kind.as_deref().is_some_and(|k| k != "board") {
            d.push("kind: P-RF-path is board (0123)".into());
        }
    } else if no_source {
        if v.get("source").is_some() {
            d.push("source: the file holds no raw words (scope times only), so it has none".into());
        }
    } else if source_optional && v.get("source").is_none() {
        // No raw word beside the bench readings: no source.
    } else if let Some(src) = s("source", &mut d)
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
    if rf_path {
        rf_path_value(&v, verdict.as_deref() == Some("pass"), &mut d);
    }
    let bytes = match (parameter.as_deref(), v.get("value")) {
        _ if rf_path => None,
        (_, None) => {
            d.push("value: missing".into());
            None
        }
        // Table P-2/P-3/P-4's rules apply to the value of a file that passed. A fail or open file
        // is judged on its form only (the common fields, checks, verdict): its value may be
        // partial or placeholders, and it carries no `encoded` (0.5, spec 98b5fb00).
        (Some(p), Some(val)) if verdict.as_deref() == Some("pass") => value_form(p, val, &mut d),
        (Some(_), Some(_)) | (None, Some(_)) => None,
    };
    if let Some(e) = v.get("encoded").filter(|_| !rf_path) {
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

/// 0.7's value and its `encoded` object: `chain_a_bit` one per band (0-6 or null), the fixed
/// fields, `t_rf_off_us` = 97 750 - `t_settle_us` (0153), and on a pass {"P-RF-2", "P-RF-3"} as the value
/// gives them (fw builds them in unchanged).
fn rf_path_value(v: &Value, pass: bool, d: &mut Vec<String>) {
    let Some(val) = v.get("value") else {
        d.push("value: missing".into());
        return;
    };
    fields(val, &["chain_a_bit", "t_settle_us", "recommand_before_settled", "mode", "p_rf_off_mw", "t_rf_off_us"], "value.", d);
    let before = d.len();
    let bits: Vec<Option<u8>> = match val.get("chain_a_bit") {
        Some(Value::Arr(a)) if !a.is_empty() => a
            .iter()
            .enumerate()
            .map(|(i, b)| match b {
                Value::Null => None,
                b => match b.int() {
                    Some(n) if (0..=6).contains(&n) => Some(n as u8),
                    _ => {
                        d.push(format!("value.chain_a_bit[{i}]: 0-6 or null"));
                        None
                    }
                },
            })
            .collect(),
        _ => {
            d.push("value.chain_a_bit: a non-empty array, one per tx_band entry".into());
            Vec::new()
        }
    };
    for (k, want) in [("recommand_before_settled", 0), ("mode", 1), ("p_rf_off_mw", 0)] {
        if let Some(n) = int(val, k, 0, U32, "value.", d)
            && n != want
        {
            d.push(format!("value.{k}: {n}, 0.7 gives {want}"));
        }
    }
    let opt = |k: &str, lo: i64, d: &mut Vec<String>| match val.get(k) {
        Some(Value::Null) => None,
        _ => int(val, k, lo, U32, "value.", d),
    };
    let settle = opt("t_settle_us", 0, d);
    let off = opt("t_rf_off_us", -U32, d);
    match (settle, off) {
        (Some(s), Some(o)) if o != rfpath::BOUND_US - s => d.push(format!("value.t_rf_off_us: {o}, 97750 - t_settle_us gives {}", rfpath::BOUND_US - s)),
        (Some(_), None) | (None, Some(_)) => d.push("value: t_settle_us and t_rf_off_us both or neither".into()),
        _ => {}
    }
    if pass && !bits.iter().any(Option::is_some) {
        d.push("verdict: pass, but no band has a confirmed bit (0.7)".into());
    }
    if pass && off.is_none_or(|o| o <= 0) {
        d.push("verdict: pass, but t_rf_off_us is not above 0 (0.7 step 3)".into());
    }
    let want = (d.len() == before).then(|| rfpath::Value { chain_a_bit: bits, t_settle_us: settle.map(|s| s as u32), t_rf_off_us: off }.encoded()).flatten();
    match (v.get("encoded"), pass) {
        (None, false) => {}
        (None, true) => d.push("encoded: missing; a P-RF-path file that passed carries P-RF-2 and P-RF-3 for fw's build".into()),
        (Some(_), false) => d.push("encoded: present, but the verdict is not pass".into()),
        (Some(e @ Value::Obj(m)), true) => {
            for (k, _) in m {
                if k != "P-RF-2" && k != "P-RF-3" {
                    d.push(format!("encoded.{k}: not P-RF-2 or P-RF-3"));
                }
            }
            if let Some(w) = &want {
                for (k, b) in w {
                    let h = rfpath::hex(b);
                    if e.get(k).and_then(Value::str).map(str::to_ascii_lowercase).as_deref() != Some(h.as_str()) {
                        d.push(format!("encoded.{k}: does not follow from value (value gives {h})"));
                    }
                }
            }
        }
        (Some(_), true) => d.push("encoded: an object {\"P-RF-2\": hex, \"P-RF-3\": hex} (0.7)".into()),
    }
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
                        fields(s, &["fwd_c1", "fwd_c2", "rev_c1", "rev_c2", "exc_c1", "exc_c2", "copied_from"], &at, d);
                        // copied_from (2.3-d, spec 98b5fb00): the band whose set a 0 W entry takes.
                        let copied_from = s.get("copied_from").and_then(|_| int(s, "copied_from", 0, U8, &at, d)).map(|b| b as u8);
                        let set = psen1::Set { fwd_c1: int(s, "fwd_c1", 0, U32, &at, d).unwrap_or(0) as u32, rev_c1: int(s, "rev_c1", 0, U32, &at, d).unwrap_or(0) as u32, exc_c1: int(s, "exc_c1", 0, U32, &at, d).unwrap_or(0) as u32, copied_from };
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
            // A copied set names a measured band and carries that band's constants.
            for (i, s) in val.sets.iter().enumerate() {
                if let Some(b) = s.copied_from {
                    match val.sets.get(b as usize) {
                        Some(o) if o.copied_from.is_none() && (o.fwd_c1, o.rev_c1, o.exc_c1) == (s.fwd_c1, s.rev_c1, s.exc_c1) => {}
                        _ => d.push(format!("value.sets[{i}].copied_from: {b}, not a measured band's set with the same constants (2.3-d)")),
                    }
                }
            }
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
            let raw = arr("sets", d);
            let sets: Vec<pwr1::Set> = raw
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    fields(s, &["points", "copied_from"], &format!("value.sets[{i}]."), d);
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
            // A copied set (6.2-e, spec 6670be7e) names a band whose set it repeats.
            for (i, s) in raw.iter().enumerate() {
                if s.get("copied_from").is_some() {
                    let at = format!("value.sets[{i}].");
                    let b = int(s, "copied_from", 0, U8, &at, d);
                    if !b.is_some_and(|b| sets.get(b as usize).is_some_and(|o| *o == sets[i] && raw[b as usize].get("copied_from").is_none())) {
                        d.push(format!("{at}copied_from: {}, not a measured band's set with the same points (6.2-e)", b.map_or("?".into(), |b| b.to_string())));
                    }
                }
            }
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
                    fields(x, &["kind", "index", "read_period_us", "response_us", "detection_ms", "raw_low", "raw_high"], &at, d);
                    psen2::Entry {
                        kind: int(x, "kind", 0, U8, &at, d).unwrap_or(0) as u8,
                        index: int(x, "index", 0, U8, &at, d).unwrap_or(0) as u8,
                        read_period_us: int(x, "read_period_us", 0, U32, &at, d).unwrap_or(0) as u32,
                        response_us: int(x, "response_us", 0, U32, &at, d).unwrap_or(0) as u32,
                        detection_ms: int(x, "detection_ms", 0, U32, &at, d).unwrap_or(0) as u32,
                        raw_low: int(x, "raw_low", 0, U16, &at, d).unwrap_or(0) as u16,
                        raw_high: int(x, "raw_high", 0, U16, &at, d).unwrap_or(0) as u16,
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
        "P-PWR-2" => {
            // Table P-3; T1-T4 null while P-SEN-6 is not set (5-temp open), and then no bytes.
            let keys = ["s1", "s2", "p_min_mw", "t1_mc", "t2_mc", "t3_mc", "t4_mc", "temperature_hysteresis_mc", "undervoltage_unkey_mv", "undervoltage_reduce_mv", "overvoltage_mv", "p_swr_mw", "p_temp_mw", "p_ssb_mean_mw", "max_power_50mhz_mw"];
            fields(v, &keys, "value.", d);
            let f = |k: &str, d: &mut Vec<String>| match v.get(k) {
                Some(Value::Null) => None,
                _ if k.starts_with('t') && k.ends_with("_mc") && k.len() == 5 => int(v, k, i64::from(i32::MIN), i64::from(i32::MAX), "value.", d),
                _ => int(v, k, 0, U32, "value.", d),
            };
            let x = pwr2::Value {
                s1: f("s1", d),
                s2: f("s2", d),
                p_min_mw: f("p_min_mw", d),
                t_mc: [f("t1_mc", d), f("t2_mc", d), f("t3_mc", d), f("t4_mc", d)],
                hysteresis_mc: f("temperature_hysteresis_mc", d),
                unkey_mv: f("undervoltage_unkey_mv", d),
                reduce_mv: f("undervoltage_reduce_mv", d),
                overvoltage_mv: f("overvoltage_mv", d),
                p_swr_mw: f("p_swr_mw", d),
                p_temp_mw: f("p_temp_mw", d),
                p_ssb_mean_mw: f("p_ssb_mean_mw", d),
                max_50mhz_mw: f("max_power_50mhz_mw", d),
            };
            x.encode()
        }
        "P-PWR-5" => {
            fields(v, &["bias_ch2", "bias_ch7", "bias_ch8"], "value.", d);
            let c = |k: &str, d: &mut Vec<String>| int(v, k, 0, U16, "value.", d).unwrap_or(0) as u16;
            Some(pwr5::Value { codes: [c("bias_ch2", d), c("bias_ch7", d), c("bias_ch8", d)] }.encode())
        }
        "P-RF-3" => {
            // Mode 0 from protocol 4 step 5 (0116; spec a4bceb42).
            fields(v, &["mode", "p_rf_off_mw", "t_rf_off_us"], "value.", d);
            if let Some(m) = int(v, "mode", 0, U8, "value.", d)
                && m != 0
            {
                d.push(format!("value.mode: {m}, protocol 4 step 5 gives mode 0"));
            }
            let x = prf3::Value { p_rf_off_mw: int(v, "p_rf_off_mw", 0, U32, "value.", d).unwrap_or(0) as u32, t_rf_off_us: int(v, "t_rf_off_us", 0, U32, "value.", d).map(|t| t as u32) };
            x.encode()
        }
        p => {
            d.push(format!("value: ctl knows no value form for {p} (it checks P-RX-2, P-SEN-1, P-SEN-2, P-SEN-3, P-PWR-1, P-PWR-2, P-PWR-5, P-RF-path and P-RF-3)"));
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
        let unit = Unit { mac: "0200000000aa".into(), serial: "7250-0042".into(), fw_version: 1, beta: 1, version_string: "1.2.300".into(), start_lines: vec![] };
        let meta = parse_meta("operator = ON8ST\nequipment = dmm, M, 1, 2026-06-01\n").unwrap();
        let csv = crate::measure::datafile::parse_csv("label,dmm_mV\np1,13800\n").unwrap();
        let r = readings(&csv, &[true]);
        let f = File { parameter, kind: "unit", section: "2", unit: &unit, start: 1_797_328_800, meta: &meta, source: crate::measure::datafile::SOURCE_HP_STATUS, readings: &r, value: value.into(), checks, encoded };
        (f.name(), f.json())
    }

    fn sen1() -> psen1::Value {
        psen1::Value { detector_kind: 1, coupler: 1, filled: 11, n_divisor: 4000, supply_c: 20_000_000, sets: vec![psen1::Set { fwd_c1: 14_142_136, rev_c1: 11_313_708, exc_c1: 0, copied_from: None }] }
    }

    #[test]
    fn a_file_ctl_wrote_passes() {
        let v = sen1();
        let (n, j) = file(&v.json(), &[Check::new("2.2-a", true, "")], Some(&v.encode()), "P-SEN-1");
        assert_eq!(check(&n, &j), Vec::<String>::new());
        // build.start_lines (spec bb2b5d7a): fw's lines, or none; a file without the field still reads.
        assert!(j.contains("\"start_lines\":[]"), "{j}");
        let lines = j.replace("\"start_lines\":[]", "\"start_lines\":[\"measurement build: chain A bits 1\"]");
        assert_eq!(check(&n, &lines), Vec::<String>::new());
        assert_eq!(check(&n, &j.replace(",\"start_lines\":[]", "")), Vec::<String>::new());
        assert_eq!(check(&n, &j.replace("\"start_lines\":[]", "\"start_lines\":[\"x\"]")), ["build.start_lines: an array of fw's \"measurement build: ...\" lines"]);
        // A failed one with no encoded value passes the check too: it is well formed.
        let (n, j) = file(&v.json(), &[Check::new("2.1-N", false, "")], None, "P-SEN-1");
        assert_eq!(check(&n, &j), Vec::<String>::new());
        // Its value is judged by form only: placeholders that break Table P-2 (coupler 0, N 0)
        // are no deviation in a failed file, and are one in a passing file (0.5, 98b5fb00).
        let bad = v.json().replace("\"coupler\":1", "\"coupler\":0");
        let (n, j) = file(&bad, &[Check::new("2.1-coupler", false, "")], None, "P-SEN-1");
        assert_eq!(check(&n, &j), Vec::<String>::new());
        let (n, j) = file(&bad, &[Check::new("2.2-a", true, "")], None, "P-SEN-1");
        assert!(check(&n, &j).iter().any(|x| x.contains("coupler 0: 1 or 2")), "{:?}", check(&n, &j));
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
        // A copied set (2.3-d) must name a band with the same constants.
        let two = psen1::Value { sets: vec![v.sets[0], psen1::Set { copied_from: Some(0), ..v.sets[0] }], ..v.clone() };
        let (n, j) = file(&two.json(), &[Check::new("2.2-a", true, "")], Some(&two.encode()), "P-SEN-1");
        assert_eq!(check(&n, &j), Vec::<String>::new());
        let off = psen1::Value { sets: vec![v.sets[0], psen1::Set { fwd_c1: 1, copied_from: Some(0), ..v.sets[0] }], ..v.clone() };
        let (n, j) = file(&off.json(), &[Check::new("2.2-a", true, "")], Some(&off.encode()), "P-SEN-1");
        assert!(check(&n, &j).iter().any(|x| x.contains("copied_from: 0, not a measured band's set")), "{:?}", check(&n, &j));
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
        let (n, j) = file("{}", &[Check::new("x", true, "")], None, "P-SEN-4");
        assert!(check(&n, &j).iter().any(|x| x.contains("no value form for P-SEN-4")));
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
        let (n, j) = file(&pwr1::value_json(&sets, &[]), &[Check::new("6.2-a", true, "")], Some(&pwr1::encode(&sets)), "P-PWR-1");
        assert_eq!(check(&n, &j), Vec::<String>::new());
        assert!(check(&n, &j.replace("{\"drive\":16", "{\"drive\":0")).iter().any(|x| x.contains("do not increase")));
        assert!(check(&n, &j.replace("\"power_mw\":394", "\"power_mw\":-1")).iter().any(|x| x.contains("outside 0-")));
        // A copied set (6.2-e, spec 6670be7e): accepted when it repeats the named set.
        let two = vec![sets[0].clone(), sets[0].clone()];
        let (n, j) = file(&pwr1::value_json(&two, &[None, Some(0)]), &[Check::new("6.2-a", true, "")], Some(&pwr1::encode(&two)), "P-PWR-1");
        assert_eq!(check(&n, &j), Vec::<String>::new());
        let off = vec![sets[0].clone(), vec![(0u8, 0u32), (16, 395)]];
        let (n, j) = file(&pwr1::value_json(&off, &[None, Some(0)]), &[Check::new("6.2-a", true, "")], Some(&pwr1::encode(&off)), "P-PWR-1");
        assert!(check(&n, &j).iter().any(|x| x.contains("copied_from: 0, not a measured band's set")), "{:?}", check(&n, &j));
    }

    /// A P-RF-path file as `measure rfpath` writes it (0.7).
    fn rf_path_file(rows_body: &str) -> (String, String) {
        let unit = Unit { mac: "0200000000aa".into(), serial: "7250-0042".into(), fw_version: 1, beta: 1, version_string: "1.2.300".into(), start_lines: vec![] };
        let meta = parse_meta("operator = ON8ST\nequipment = scope, M, 1, 2026-06-01\n").unwrap();
        let rows = crate::measure::datafile::parse_csv(&format!("{}\n{rows_body}", rfpath::ROW_COLUMNS[..rfpath::NEEDED_COLUMNS].join(","))).unwrap();
        let bands = [rfpath::Band { start_hz: 7_000_000, stop_hz: 7_200_000 }, rfpath::Band { start_hz: 14_000_000, stop_hz: 14_350_000 }];
        let d = rfpath::derive(&rows, &bands).unwrap();
        let f = File { parameter: rfpath::PARAMETER, kind: "board", section: rfpath::SECTION, unit: &unit, start: 1_797_328_800, meta: &meta, source: "", readings: &d.readings, value: d.value.json(), checks: &d.checks, encoded: None };
        let e = d.value.encoded().filter(|_| d.verdict());
        (f.name(), rfpath::json(&f.json(), "receive_path", e.as_ref().map(|e| &e[..])))
    }

    const RF_ROWS: &str = "0.7-1,0,1,K2,8100000,,,\n0.7-1,1,,K3,15000000,,,\n0.7-2,,,,,band 0,band 1,4200\n0.7-2,,,,,rx,tx,6100\n0.7-2,,,,,tx,rx,5800\n";

    #[test]
    fn a_p_rf_path_file() {
        let (n, j) = rf_path_file(&RF_ROWS.replace("0.7-1,1,,", "0.7-1,1,2,"));
        assert_eq!(n, "0200000000aa-P-RF-path-20261215T100000Z.json");
        assert_eq!(check(&n, &j), Vec::<String>::new(), "{j}");
        assert!(!j.contains("\"source\""), "0.7 reads no raw words: {j}");
        assert!(j.contains("\"check1_method\": \"receive_path\""));
        assert!(j.contains("\"encoded\": {\"P-RF-2\":\"00001a3600\",\"P-RF-3\":\"0100000000000163a0\"}"), "{j}");
        let has = |text: &str, why: &str| {
            let d = check(&n, text);
            assert!(d.iter().any(|x| x.contains(why)), "{why}: {d:?}");
        };
        has(&j.replace("\"t_rf_off_us\":91040", "\"t_rf_off_us\":91041"), "97750 - t_settle_us gives 91040");
        has(&j.replace("00001a3600", "00001a3700"), "encoded.P-RF-2: does not follow");
        has(&j.replace("\"chain_a_bit\":[1,2]", "\"chain_a_bit\":[1,7]"), "chain_a_bit[1]: 0-6 or null");
        has(&j.replace("\"mode\":1", "\"mode\":0"), "value.mode: 0, 0.7 gives 1");
        has(&j.replace("\"check1_method\": \"receive_path\"", "\"check1_method\": \"eye\""), "check1_method: eye");
        has(&j.replace("\"kind\": \"board\"", "\"kind\": \"unit\""), "P-RF-path is board");
        has(&j.replace("\"check1_method\"", "\"source\": \"hp_status\",\n  \"check1_method\""), "0.7 reads no raw words");
        has(&j.replacen(",\n  \"encoded\": {\"P-RF-2\":\"00001a3600\",\"P-RF-3\":\"0100000000000163a0\"}", "", 1), "encoded: missing");
        // A run with a check 2 change missing: verdict fail, no encoded, still well formed.
        let (n, j) = rf_path_file("0.7-1,0,1,K2,8100000,,,\n0.7-1,1,2,K3,15000000,,,\n0.7-2,,,,,rx,tx,6100\n0.7-2,,,,,tx,rx,5800\n");
        assert!(j.contains("\"verdict\": \"fail\"") && !j.contains("encoded"), "{j}");
        assert_eq!(check(&n, &j), Vec::<String>::new());
    }
}
