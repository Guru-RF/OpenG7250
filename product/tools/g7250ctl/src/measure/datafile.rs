// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The measurement data file of spec analysis/measurement-protocols.md 0.5 (spec/draft
//! 6c0e125; the encodings of Tables P-2 to P-4, in Table P-1 since 0095 and 0106 were accepted):
//! one JSON file per protocol run and unit, named `<mac>-<parameter>-<YYYYMMDD>T<HHMMSS>Z.json`,
//! never overwritten. The readings are the logging tools' CSV rows, one object per row keyed by
//! the CSV column names, with `"used": true` on the rows the derivation uses.

use std::fmt::Write as _;

use crate::render::Json;

/// The spec commit of the protocols file these forms follow.
pub const PROTOCOLS_COMMIT: &str = "6c0e125";
pub const FORMAT: &str = "g7250-measurement/1";

/// Where the raw words came from (0.5): the High Priority status (B9.3), which the session
/// loggers of protocols 1, 2 and 6 read, or `GET_SENSORS_RAW` (0098), which `measure
/// sensors-log` reads for protocols 3 and 4.
pub const SOURCE_HP_STATUS: &str = "hp_status";
pub const SOURCE_SENSORS_RAW: &str = "get_sensors_raw";

/// One CSV, parsed: the header and the rows, each as many fields as the header.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Csv {
    pub header: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

impl Csv {
    pub fn col(&self, name: &str) -> Option<usize> {
        self.header.iter().position(|h| h == name)
    }

    /// Field `name` of row `r` as a number; None if the column is missing or the cell is empty
    /// or not a number.
    pub fn num(&self, r: usize, name: &str) -> Option<f64> {
        self.col(name).and_then(|c| self.rows[r].get(c)).and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite())
    }

    pub fn text(&self, r: usize, name: &str) -> Option<&str> {
        self.col(name).and_then(|c| self.rows[r].get(c)).map(String::as_str)
    }
}

fn split_line(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                cur.push('"');
                chars.next();
            }
            ('"', _) => quoted = !quoted,
            (',', false) => out.push(std::mem::take(&mut cur)),
            (c, _) => cur.push(c),
        }
    }
    out.push(cur);
    out
}

/// Parse a CSV the loggers wrote: a header line, then rows with as many fields.
pub fn parse_csv(text: &str) -> Result<Csv, String> {
    let mut lines = text.lines().filter(|l| !l.trim().is_empty());
    let header = split_line(lines.next().ok_or("empty file")?);
    let mut rows = Vec::new();
    for (i, l) in lines.enumerate() {
        let r = split_line(l);
        if r.len() != header.len() {
            return Err(format!("row {}: {} fields, the header has {}", i + 1, r.len(), header.len()));
        }
        rows.push(r);
    }
    Ok(Csv { header, rows })
}

/// What the operator gives in the meta file: `KEY = VALUE` lines, `#` starts a comment.
/// `operator`, `serial` (the label on the radio), `supply_mV`, `ambient_mC`, and one
/// `equipment = ROLE, MODEL, SERIAL, CAL_DATE` per instrument.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Meta {
    pub operator: String,
    pub serial: Option<String>,
    pub equipment: Vec<[String; 4]>,
    pub supply_mv: Option<i64>,
    pub ambient_mc: Option<i64>,
}

pub fn parse_meta(text: &str) -> Result<Meta, String> {
    let mut m = Meta::default();
    for (no, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let at = |e: &str| format!("line {}: {e}", no + 1);
        let (k, v) = line.split_once('=').ok_or_else(|| at("expected KEY = VALUE"))?;
        let (k, v) = (k.trim(), v.trim());
        let int = |v: &str| v.parse::<i64>().map_err(|_| at(&format!("{k} = {v}: an integer")));
        match k {
            "operator" => m.operator = v.to_string(),
            "serial" => m.serial = Some(v.to_string()),
            "supply_mV" => m.supply_mv = Some(int(v)?),
            "ambient_mC" => m.ambient_mc = Some(int(v)?),
            "equipment" => {
                let f: Vec<String> = v.split(',').map(|s| s.trim().to_string()).collect();
                let f: [String; 4] = f.try_into().map_err(|_| at("equipment = ROLE, MODEL, SERIAL, CAL_DATE"))?;
                if f[0].is_empty() {
                    return Err(at("equipment: the role is needed"));
                }
                m.equipment.push(f);
            }
            _ => return Err(at(&format!("{k}: unknown (operator, serial, supply_mV, ambient_mC, equipment)"))),
        }
    }
    if m.operator.is_empty() {
        return Err("operator = NAME is needed".into());
    }
    if m.equipment.is_empty() {
        return Err("at least one equipment = ROLE, MODEL, SERIAL, CAL_DATE line is needed".into());
    }
    Ok(m)
}

/// The unit and its build, read from the radio (IDENTIFY and P2 discovery).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unit {
    /// 12 lower-case hex digits.
    pub mac: String,
    pub serial: String,
    /// As P2 discovery reports it (B3).
    pub fw_version: u8,
    pub beta: u8,
    pub version_string: String,
    /// fw's "measurement build:" start lines in READ_LOG since the last start (fw/v2-m1 0bb3282;
    /// spec bb2b5d7a): none for a release, or when the log was not read.
    pub start_lines: Vec<String>,
}

/// One check of the protocol, by the protocols file's id.
#[derive(Clone, Debug, PartialEq)]
pub struct Check {
    pub id: String,
    pub pass: bool,
    pub detail: String,
}

impl Check {
    pub fn new(id: &str, pass: bool, detail: impl Into<String>) -> Check {
        Check { id: id.into(), pass, detail: detail.into() }
    }
}

/// One reading: a CSV row and whether the derivation uses it.
#[derive(Clone, Debug, PartialEq)]
pub struct Reading {
    pub fields: Vec<(String, String)>,
    pub used: bool,
}

pub fn readings(csv: &Csv, used: &[bool]) -> Vec<Reading> {
    csv.rows.iter().zip(used).map(|(r, u)| Reading { fields: csv.header.iter().cloned().zip(r.iter().cloned()).collect(), used: *u }).collect()
}

/// Columns written as text even when they read as a number: the section ids ("2.3" is not
/// 2.3), labels, settings, hex frames, notes and the relay names of 0.7.
pub const TEXT_COLUMNS: [&str; 12] = ["section", "label", "settings", "frame_hex", "note", "relay_clicked", "latch", "antenna_port", "send_line", "pull_up", "field", "rating_source"];

/// Columns of a JSON boolean (0.7-5 `pull_up`, 0127; 6.1's `keyed`; 5's `chosen`).
pub const BOOL_COLUMNS: [&str; 3] = ["pull_up", "keyed", "chosen"];

fn cell(k: &str, v: &str) -> String {
    if v.is_empty() && k == "relay_clicked" {
        // 0.7: "" when no relay clicked (spec c54361ab).
        Json::str("")
    } else if v.is_empty() {
        "null".into()
    } else if BOOL_COLUMNS.contains(&k) && (v == "true" || v == "false") {
        v.to_string()
    } else if TEXT_COLUMNS.contains(&k) {
        Json::str(v)
    } else if v.parse::<f64>().is_ok_and(f64::is_finite) && !v.starts_with('+') && !v.starts_with('.') && !v.ends_with('.') {
        v.to_string()
    } else {
        Json::str(v)
    }
}

pub struct File<'a> {
    pub parameter: &'a str,
    pub kind: &'a str,
    pub section: &'a str,
    pub unit: &'a Unit,
    /// UTC start of the protocol, seconds since 1970.
    pub start: u64,
    pub meta: &'a Meta,
    /// `SOURCE_HP_STATUS` or `SOURCE_SENSORS_RAW`; empty for a file with no raw words (0.7).
    pub source: &'a str,
    pub readings: &'a [Reading],
    /// The `value` object, as JSON.
    pub value: String,
    pub checks: &'a [Check],
    /// The value bytes, written only when the verdict is pass.
    pub encoded: Option<&'a [u8]>,
}

/// `YYYYMMDDTHHMMSSZ` and the ISO form, from seconds since 1970 (UTC).
pub fn utc_stamp(secs: u64) -> (String, String) {
    let days = secs / 86_400;
    let (h, mi, s) = (secs % 86_400 / 3600, secs % 3600 / 60, secs % 60);
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + (m <= 2) as i64;
    (format!("{y:04}{m:02}{d:02}T{h:02}{mi:02}{s:02}Z"), format!("{y:04}-{m:02}-{d:02}T{h:02}:{mi:02}:{s:02}Z"))
}

impl File<'_> {
    pub fn verdict(&self) -> bool {
        !self.checks.is_empty() && self.checks.iter().all(|c| c.pass)
    }

    pub fn name(&self) -> String {
        format!("{}-{}-{}.json", self.unit.mac, self.parameter, utc_stamp(self.start).0)
    }

    pub fn json(&self) -> String {
        let mut s = String::from("{\n");
        let mut field = |k: &str, v: String| {
            let _ = writeln!(s, "  {}: {v},", Json::str(k));
        };
        field("format", Json::str(FORMAT));
        field("parameter", Json::str(self.parameter));
        field("kind", Json::str(self.kind));
        field("protocol", Json::str(&format!("measurement-protocols.md {}, spec/draft {PROTOCOLS_COMMIT}", self.section)));
        field("unit", Json::obj().s("mac", &self.unit.mac).s("serial", &self.unit.serial).end());
        field("build", Json::obj().raw("fw_version", self.unit.fw_version).raw("beta", self.unit.beta).s("version_string", &self.unit.version_string).raw("start_lines", Json::array(self.unit.start_lines.iter().map(|l| Json::str(l)))).end());
        field("date", Json::str(&utc_stamp(self.start).1));
        field("operator", Json::str(&self.meta.operator));
        field("equipment", Json::array(self.meta.equipment.iter().map(|e| Json::obj().s("role", &e[0]).s("model", &e[1]).s("serial", &e[2]).s("cal_date", &e[3]).end())));
        let opt = |v: Option<i64>| v.map(|v| v.to_string()).unwrap_or("null".into());
        field("conditions", Json::obj().raw("supply_mV", opt(self.meta.supply_mv)).raw("ambient_mC", opt(self.meta.ambient_mc)).end());
        // A file with no raw words (0.7's) has no source.
        if !self.source.is_empty() {
            field("source", Json::str(self.source));
        }
        let rows: Vec<String> = self
            .readings
            .iter()
            .map(|r| {
                let mut o = String::from("{");
                for (k, v) in &r.fields {
                    let _ = write!(o, "{}:{},", Json::str(k), cell(k, v));
                }
                let _ = write!(o, "\"used\":{}}}", r.used);
                o
            })
            .collect();
        field("readings", format!("[\n    {}\n  ]", rows.join(",\n    ")));
        field("value", self.value.clone());
        field("checks", format!("[\n    {}\n  ]", self.checks.iter().map(|c| Json::obj().s("id", &c.id).raw("pass", c.pass).s("detail", &c.detail).end()).collect::<Vec<_>>().join(",\n    ")));
        let pass = self.verdict();
        let encoded = self.encoded.filter(|_| pass);
        let _ = write!(s, "  \"verdict\": {}", Json::str(if pass { "pass" } else { "fail" }));
        if let Some(e) = encoded {
            let _ = write!(s, ",\n  \"encoded\": {}", Json::str(&e.iter().map(|b| format!("{b:02x}")).collect::<String>()));
        }
        s.push_str("\n}\n");
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_with_a_quoted_field() {
        let c = parse_csv("a,b,c\n1,\"x,\"\"y\"\"\",\n").unwrap();
        assert_eq!(c.rows, vec![vec!["1".to_string(), "x,\"y\"".into(), "".into()]]);
        assert_eq!((c.num(0, "a"), c.num(0, "c"), c.num(0, "z")), (Some(1.0), None, None));
        assert!(parse_csv("a,b\n1\n").unwrap_err().contains("1 fields"));
    }

    #[test]
    fn meta_file() {
        let m = parse_meta("operator = ON8ST\nserial = 7250-0042 # label\nsupply_mV = 13800\nequipment = dmm, Fluke 87V, 123, 2026-06-01\n").unwrap();
        assert_eq!((m.operator.as_str(), m.serial.as_deref(), m.supply_mv, m.ambient_mc), ("ON8ST", Some("7250-0042"), Some(13800), None));
        assert_eq!(m.equipment[0][1], "Fluke 87V");
        assert!(parse_meta("equipment = a, b, c, d\n").unwrap_err().contains("operator"));
        assert!(parse_meta("operator = x\n").unwrap_err().contains("equipment"));
        assert!(parse_meta("operator = x\nequipment = a, b\n").unwrap_err().contains("ROLE, MODEL"));
        assert!(parse_meta("operator = x\nsupply_mV = 13.8\n").unwrap_err().contains("integer"));
        assert!(parse_meta("operator = x\ncolour = red\n").unwrap_err().contains("unknown"));
    }

    #[test]
    fn utc_stamps() {
        assert_eq!(utc_stamp(0).0, "19700101T000000Z");
        // 2026-12-15T10:00:00Z, the protocols file's example.
        assert_eq!(utc_stamp(1_797_328_800), ("20261215T100000Z".to_string(), "2026-12-15T10:00:00Z".to_string()));
        assert_eq!(utc_stamp(951_782_400).1, "2000-02-29T00:00:00Z", "a leap day");
    }

    fn file<'a>(unit: &'a Unit, meta: &'a Meta, readings: &'a [Reading], checks: &'a [Check]) -> File<'a> {
        File { parameter: "P-SEN-1", kind: "unit", section: "2", unit, start: 1_797_328_800, meta, source: SOURCE_HP_STATUS, readings, value: "{\"n\":1}".into(), checks, encoded: Some(&[0xab, 0x01]) }
    }

    #[test]
    fn the_envelope() {
        let unit = Unit { mac: "0011223344aa".into(), serial: "7250-0042".into(), fw_version: 10, beta: 1, version_string: "0.1.0".into(), start_lines: vec!["measurement build: chain A bits 1".into()] };
        let meta = parse_meta("operator = ON8ST\nequipment = dmm, \"M\", 1, 2026-06-01\n").unwrap();
        let csv = parse_csv("label,dmm_mV,note,section\np1,13800,,2.3\n2,,x,2.4-cw\n").unwrap();
        let r = readings(&csv, &[true, false]);
        let checks = [Check::new("2.2-a", true, "ok")];
        let f = file(&unit, &meta, &r, &checks);
        assert_eq!(f.name(), "0011223344aa-P-SEN-1-20261215T100000Z.json");
        let j = f.json();
        assert!(j.starts_with("{\n  \"format\": \"g7250-measurement/1\",\n  \"parameter\": \"P-SEN-1\",\n  \"kind\": \"unit\",\n"), "{j}");
        assert!(j.contains("\"protocol\": \"measurement-protocols.md 2, spec/draft 6c0e125\""));
        assert!(j.contains("\"date\": \"2026-12-15T10:00:00Z\""));
        assert!(j.contains("\"model\":\"\\\"M\\\"\""), "{j}");
        assert!(j.contains("\"conditions\": {\"supply_mV\":null,\"ambient_mC\":null}"));
        assert!(j.contains("\"source\": \"hp_status\""));
        assert!(j.contains("{\"label\":\"p1\",\"dmm_mV\":13800,\"note\":null,\"section\":\"2.3\",\"used\":true}"), "{j}");
        assert!(j.contains("{\"label\":\"2\",\"dmm_mV\":null,\"note\":\"x\",\"section\":\"2.4-cw\",\"used\":false}"), "text columns stay text: {j}");
        assert!(j.ends_with("  \"verdict\": \"pass\",\n  \"encoded\": \"ab01\"\n}\n"), "{j}");
        // A failed check: verdict fail, and no encoded value.
        let failed = [Check::new("2.2-a", true, ""), Check::new("2.1-N", false, "N not given")];
        let j = file(&unit, &meta, &r, &failed).json();
        assert!(j.ends_with("  \"verdict\": \"fail\"\n}\n"), "{j}");
        assert!(!file(&unit, &meta, &r, &[]).verdict(), "no check: no pass");
    }
}
