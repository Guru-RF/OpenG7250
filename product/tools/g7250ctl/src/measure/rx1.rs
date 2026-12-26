// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The P-RX-2 data file (spec analysis/measurement-protocols.md 1, spec/draft 6c0e125; the
//! Table P-1 encoding): from the logic capture of 1.1 (a CSV, one row per captured 0x01 frame),
//! the candidate parameter file, and the result files of the two `measure rx` runs of 1.2 (the
//! second after a power cycle, with `--compare`).
//!
//! Checks: 1.1-a to 1.1-c on the capture; 1.3-a, the parameter file agrees with the capture;
//! 1.2-a and 1.2-e from the runs' verdict lines; 1.2-b to 1.2-d recomputed from the runs'
//! numbers, so that the file alone gives them again; 1.3-b, the value holds exactly the rates
//! both runs measured.

use std::collections::{BTreeMap, BTreeSet};

use super::datafile::{Check, Csv};
use super::rx::{rate_index, Params, RESULT_COLUMNS};
use super::spectrum;

pub const PARAMETER: &str = "P-RX-2";

/// The capture CSV of 1.1: `settings` is `default` for a frame at the default settings, else
/// the one setting changed (step 4); `frame_hex` holds all frame bytes.
pub const CAPTURE_COLUMNS: [&str; 5] = ["capture_time", "rate_ksps", "freq_Hz", "settings", "frame_hex"];

/// A frame is at least 24 bytes: status byte 0, tuning words at 1 and 5, bytes 9-18, the word
/// at 19, the rate index at 23 (\[HIS\] HIS 80, Table P-1).
pub const FRAME_MIN: usize = 24;
/// The bytes the encoding takes from a frame besides the tuning words: 0, 9-18, 19-22, 23.
pub const USED_BYTES: [usize; 16] = [0, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23];

#[derive(Clone, Debug, PartialEq)]
pub struct Frame {
    pub row: usize,
    pub ksps: u16,
    pub hz: u64,
    pub default: bool,
    pub bytes: Vec<u8>,
}

pub fn frames(c: &Csv) -> Result<Vec<Frame>, String> {
    let mut v = Vec::new();
    for r in 0..c.rows.len() {
        let at = |e: &str| format!("capture row {}: {e}", r + 1);
        let ksps = c.num(r, "rate_ksps").filter(|k| rate_index(*k as u16).is_some()).ok_or_else(|| at("rate_ksps: 48, 96, 192 or 384"))? as u16;
        let hz = c.num(r, "freq_Hz").filter(|h| *h > 0.0).ok_or_else(|| at("freq_Hz"))? as u64;
        let hex = c.text(r, "frame_hex").unwrap_or("").trim();
        let bytes: Option<Vec<u8>> = (0..hex.len()).step_by(2).map(|i| hex.get(i..i + 2).and_then(|b| u8::from_str_radix(b, 16).ok())).collect();
        let bytes = bytes.filter(|b| b.len() >= FRAME_MIN && hex.len().is_multiple_of(2)).ok_or_else(|| at(&format!("frame_hex: at least {FRAME_MIN} bytes in hex")))?;
        v.push(Frame { row: r, ksps, hz, default: c.text(r, "settings").is_some_and(|s| s.trim() == "default"), bytes });
    }
    Ok(v)
}

fn word(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// One `measure rx` run, from its result file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Run {
    pub f0_hz: u64,
    pub delta_hz: f64,
    /// Per rate: the numbers of `RESULT_COLUMNS`.
    pub rows: Vec<[f64; 7]>,
    /// The verdict lines (the `#` comments).
    pub lines: Vec<String>,
}

pub fn parse_run(text: &str) -> Result<Run, String> {
    let mut r = Run::default();
    for l in text.lines() {
        if let Some(c) = l.strip_prefix("# ") {
            if let Some(rest) = c.strip_prefix("f0_hz=") {
                let mut it = rest.split_whitespace();
                r.f0_hz = it.next().and_then(|v| v.parse().ok()).ok_or("f0_hz: not a number")?;
                r.delta_hz = it.next().and_then(|v| v.strip_prefix("delta_hz=")).and_then(|v| v.parse().ok()).ok_or("delta_hz: not a number")?;
            } else {
                r.lines.push(c.to_string());
            }
            continue;
        }
        if l.trim().is_empty() {
            continue;
        }
        let f: Vec<f64> = l.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        let f: [f64; 7] = f.try_into().map_err(|_| format!("{l}: not a result line of {} columns (a result file from measure rx 8a01fb0 or later is needed)", RESULT_COLUMNS.len()))?;
        r.rows.push(f);
    }
    if r.f0_hz == 0 {
        return Err("no f0_hz line: a result file from measure rx 8a01fb0 or later is needed".into());
    }
    Ok(r)
}

/// The `value` object of 1.3.
pub fn value_json(p: &Params) -> String {
    let rates: Vec<String> = p
        .rates
        .iter()
        .map(|r| format!("{{\"rate_index\":{},\"byte_0\":{},\"bytes_9_18\":\"{}\"}}", r.index, r.byte0, r.bytes9_18.iter().map(|b| format!("{b:02x}")).collect::<String>()))
        .collect();
    format!(
        "{{\"flags\":{},\"tuning_word_offset\":{},\"other_tuning_word\":{},\"word_at_offset_19\":{},\"rates\":[{}]}}",
        p.flags,
        p.tuning_offset,
        p.other_word,
        p.word19,
        rates.join(",")
    )
}

pub struct Derived {
    pub checks: Vec<Check>,
    /// Per capture row: used.
    pub used: Vec<bool>,
}

/// The checks of protocol 1 over the capture, the parameter file and the two runs.
pub fn derive(capture: &[Frame], n_rows: usize, p: &Params, runs: &[Run; 2]) -> Derived {
    let mut checks = Vec::new();
    let mut used = vec![false; n_rows];
    let rates: Vec<u16> = p.rates.iter().map(|r| r.ksps).collect();
    let base = |k: u16| capture.iter().filter(move |f| f.default && f.ksps == k);

    // 1.1-a: every offered rate has frames at two frequencies or more.
    let short: Vec<String> = rates.iter().filter(|&&k| base(k).map(|f| f.hz).collect::<BTreeSet<_>>().len() < 2).map(|k| format!("{k} ksps")).collect();
    checks.push(Check::new("1.1-a", short.is_empty(), if short.is_empty() { format!("frames at two frequencies or more at every rate ({})", rates.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(", ")) } else { format!("fewer than two frequencies at {}", short.join(", ")) }));

    // 1.1-b: bytes 0 and 9-18 the same at every frequency, per rate.
    let mut moved = Vec::new();
    for &k in &rates {
        let set: BTreeSet<Vec<u8>> = base(k).map(|f| [&f.bytes[0..1], &f.bytes[9..19]].concat()).collect();
        if set.len() > 1 {
            moved.push(format!("{k} ksps"));
        }
        base(k).for_each(|f| used[f.row] = true);
    }
    checks.push(Check::new("1.1-b", moved.is_empty(), if moved.is_empty() { "bytes 0 and 9-18 the same at every frequency, per rate".to_string() } else { format!("bytes 0 or 9-18 change with frequency at {}: to ON8ST", moved.join(", ")) }));

    // 1.1-c: no byte used is dependent on another setting (a frame with one other setting
    // changed, against the default frame at the same rate and frequency).
    let mut dependent: BTreeMap<usize, BTreeSet<String>> = BTreeMap::new();
    let mut compared = 0;
    for f in capture.iter().filter(|f| !f.default) {
        if let Some(b) = capture.iter().find(|b| b.default && b.ksps == f.ksps && b.hz == f.hz) {
            compared += 1;
            for &i in &USED_BYTES {
                if f.bytes.get(i) != b.bytes.get(i) {
                    dependent.entry(i).or_default().insert(format!("row {}", f.row + 1));
                }
            }
        }
    }
    checks.push(Check::new("1.1-c", compared > 0 && dependent.is_empty(), match (compared, dependent.is_empty()) {
        (0, _) => "no frame with another setting next to a default frame at the same rate and frequency (1.1 step 4)".to_string(),
        (n, true) => format!("no byte used changes with another setting ({n} frames compared)"),
        (_, false) => format!("dependent: {}", dependent.iter().map(|(i, r)| format!("byte {i} ({})", r.iter().cloned().collect::<Vec<_>>().join(", "))).collect::<Vec<_>>().join("; ")),
    }));

    // 1.3-a: the parameter file agrees with the capture.
    let mut wrong = Vec::new();
    for r in &p.rates {
        match base(r.ksps).next() {
            None => wrong.push(format!("{} ksps: no default frame", r.ksps)),
            Some(f) => {
                if f.bytes[0] != r.byte0 || f.bytes[9..19] != r.bytes9_18 {
                    wrong.push(format!("{} ksps: byte 0 or bytes 9-18 differ from the capture", r.ksps));
                }
                if f.bytes[23] != r.index {
                    wrong.push(format!("{} ksps: frame byte 23 is {}, the rate index {}", r.ksps, f.bytes[23], r.index));
                }
            }
        }
    }
    // The two u32 words, from the capture at its lowest frequency (1.3).
    match capture.iter().filter(|f| f.default && rates.contains(&f.ksps)).min_by_key(|f| (f.hz, rates.iter().position(|k| *k == f.ksps))) {
        None => wrong.push("no default frame at an offered rate".into()),
        Some(f) => {
            let other_at = if p.tuning_offset == 1 { 5 } else { 1 };
            if word(&f.bytes, other_at) != p.other_word {
                wrong.push(format!("other_tuning_word 0x{:08x}, the capture at {} Hz has 0x{:08x} at offset {other_at}", p.other_word, f.hz, word(&f.bytes, other_at)));
            }
            if word(&f.bytes, 19) != p.word19 {
                wrong.push(format!("word_at_offset_19 0x{:08x}, the capture at {} Hz has 0x{:08x}", p.word19, f.hz, word(&f.bytes, 19)));
            }
        }
    }
    checks.push(Check::new("1.3-a", wrong.is_empty(), if wrong.is_empty() { "the parameter file agrees with the capture".to_string() } else { wrong.join("; ") }));

    // 1.2-a and 1.2-e from the verdict lines; 1.2-b to 1.2-d from the numbers, per run.
    let line_ok = |run: &Run, id: &str| run.lines.iter().find(|l| l.starts_with(&format!("{id} "))).map(|l| l.trim_end().ends_with(" ok"));
    let a: Vec<Option<bool>> = runs.iter().map(|r| line_ok(r, "1.2-a")).collect();
    checks.push(Check::new("1.2-a", a.iter().all(|x| *x == Some(true)), format!("writing the frame keyed nothing: run 1 {}, run 2 {}", ok_text(a[0]), ok_text(a[1]))));
    let (mut b, mut c, mut d) = (Vec::new(), Vec::new(), Vec::new());
    for (n, run) in runs.iter().enumerate() {
        let up = run.f0_hz as f64 + run.delta_hz;
        let down = run.f0_hz as f64 - run.delta_hz;
        for r in &run.rows {
            if !spectrum::offset_ok(r[1], run.delta_hz, up) {
                b.push(format!("run {} {} ksps at {:+.1} Hz", n + 1, r[0], r[1]));
            }
            if !spectrum::offset_ok(r[3], -run.delta_hz, down) || r[5] < spectrum::IMAGE_MIN_DB || r[6] < spectrum::IMAGE_MIN_DB {
                c.push(format!("run {} {} ksps", n + 1, r[0]));
            }
        }
        let lv: Vec<f64> = run.rows.iter().map(|r| r[2]).collect();
        let spread = lv.iter().cloned().fold(f64::MIN, f64::max) - lv.iter().cloned().fold(f64::MAX, f64::min);
        if run.rows.is_empty() || spread > spectrum::LEVEL_SPREAD_DB {
            d.push(format!("run {}: {}", n + 1, if run.rows.is_empty() { "no rate".to_string() } else { format!("{spread:.2} dB") }));
        }
    }
    checks.push(Check::new("1.2-b", b.is_empty(), if b.is_empty() { "f0 + delta at +delta within 10 Hz + 1 ppm, every rate, both runs".to_string() } else { b.join("; ") }));
    checks.push(Check::new("1.2-c", c.is_empty(), if c.is_empty() { "f0 - delta below the centre, each image at least 30 dB down, every rate, both runs".to_string() } else { format!("below the centre or an image less than 30 dB down: {}", c.join("; ")) }));
    checks.push(Check::new("1.2-d", d.is_empty(), if d.is_empty() { "the same level within 1 dB at every rate, both runs".to_string() } else { format!("level spread above 1 dB: {}", d.join("; ")) }));
    let e = line_ok(&runs[1], "1.2-e");
    checks.push(Check::new("1.2-e", e == Some(true), match e {
        Some(true) => "run 2 (after a power cycle, --compare) repeats run 1".to_string(),
        Some(false) => "run 2 does not repeat run 1".to_string(),
        None => "run 2 has no 1.2-e line: run it after a power cycle with --compare and --result".to_string(),
    }));

    // 1.3-b: the value holds exactly the rates both runs measured.
    let measured = |r: &Run| r.rows.iter().map(|x| x[0] as u16).collect::<BTreeSet<_>>();
    let want: BTreeSet<u16> = rates.iter().copied().collect();
    let ok = measured(&runs[0]) == want && measured(&runs[1]) == want;
    checks.push(Check::new("1.3-b", ok, if ok { "the value holds exactly the rates both runs measured".to_string() } else { format!("rates in the value {:?}, run 1 {:?}, run 2 {:?}", want, measured(&runs[0]), measured(&runs[1])) }));
    Derived { checks, used }
}

fn ok_text(v: Option<bool>) -> &'static str {
    match v {
        Some(true) => "ok",
        Some(false) => "FAIL",
        None => "no 1.2-a line",
    }
}

/// The result rows of both runs as one CSV, for the readings.
pub fn runs_csv(runs: &[Run; 2]) -> Csv {
    let mut header = vec!["run".to_string(), "f0_hz".into(), "delta_hz".into()];
    header.extend(RESULT_COLUMNS.iter().map(|s| s.to_string()));
    let rows = runs.iter().enumerate().flat_map(|(n, r)| r.rows.iter().map(move |x| [vec![(n + 1).to_string(), r.f0_hz.to_string(), r.delta_hz.to_string()], x.iter().map(|v| v.to_string()).collect()].concat())).collect();
    Csv { header, rows }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::datafile::parse_csv;
    use crate::measure::rx::{encode, parse_params};

    /// A frame: status 0x11, DDC0 word at 1, the other word at 5, bytes 9-18 per rate, word 19,
    /// the rate index.
    fn frame(ddc0: u32, other: u32, b9: u8, idx: u8) -> String {
        let mut b = vec![0x11];
        b.extend(ddc0.to_be_bytes());
        b.extend(other.to_be_bytes());
        b.extend([b9; 10]);
        b.extend(0x0000_0007u32.to_be_bytes());
        b.push(idx);
        b.iter().map(|x| format!("{x:02x}")).collect()
    }

    fn capture(extra: &str) -> Csv {
        let mut t = CAPTURE_COLUMNS.join(",") + "\n";
        for (k, idx, b9) in [(48u16, 3u8, 0xa0u8), (96, 2, 0xb0)] {
            for (hz, w) in [(1_850_000u64, 0x0100_0000u32), (50_100_000, 0x2000_0000)] {
                t += &format!("1797328800,{k},{hz},default,{}\n", frame(w, 0x0300_0000, b9, idx));
            }
        }
        t += &format!("1797328900,48,1850000,attenuator 10 dB,{}\n", frame(0x0100_0000, 0x0300_0000, 0xa0, 3));
        t += extra;
        parse_csv(&t).unwrap()
    }

    const PARAMS: &str = "flags = 0\ntuning_offset = 1\nother_word = 0x03000000\nword19 = 7\n\
        rate = 48 byte0=0x11 bytes9_18=a0a0a0a0a0a0a0a0a0a0\nrate = 96 byte0=0x11 bytes9_18=b0b0b0b0b0b0b0b0b0b0\n";

    fn run(e: Option<bool>, level96: f64) -> Run {
        let mut lines = vec!["1.2-a writing the frame keys nothing: forward word idle 10..12 ok".to_string()];
        if let Some(e) = e {
            lines.push(format!("1.2-e the results repeat after a power cycle: {}", if e { "ok" } else { "FAIL" }));
        }
        Run { f0_hz: 14_000_000, delta_hz: 1000.0, rows: vec![[48.0, 1000.5, -20.0, -999.5, -20.1, 45.0, 44.0], [96.0, 1001.0, level96, -1000.2, -20.5, 41.0, 40.0]], lines }
    }

    fn checks(c: &Csv, p: &str, runs: &[Run; 2]) -> Vec<Check> {
        derive(&frames(c).unwrap(), c.rows.len(), &parse_params(p).unwrap(), runs).checks
    }

    fn get<'a>(c: &'a [Check], id: &str) -> &'a Check {
        c.iter().find(|x| x.id == id).unwrap_or_else(|| panic!("{id}: {c:?}"))
    }

    #[test]
    fn a_full_set_passes() {
        let c = capture("");
        let d = derive(&frames(&c).unwrap(), c.rows.len(), &parse_params(PARAMS).unwrap(), &[run(None, -20.6), run(Some(true), -20.6)]);
        assert!(d.checks.iter().all(|x| x.pass), "{:#?}", d.checks);
        assert_eq!(d.used, vec![true, true, true, true, false], "the default frames are used");
        let p = parse_params(PARAMS).unwrap();
        assert_eq!(value_json(&p), "{\"flags\":0,\"tuning_word_offset\":1,\"other_tuning_word\":50331648,\"word_at_offset_19\":7,\"rates\":[{\"rate_index\":3,\"byte_0\":17,\"bytes_9_18\":\"a0a0a0a0a0a0a0a0a0a0\"},{\"rate_index\":2,\"byte_0\":17,\"bytes_9_18\":\"b0b0b0b0b0b0b0b0b0b0\"}]}");
        assert_eq!(encode(&p).len(), 10 + 2 * 12);
    }

    #[test]
    fn each_check_fails_on_its_own() {
        let ok = [run(None, -20.6), run(Some(true), -20.6)];
        // 1.1-b: byte 12 changes with frequency at 96.
        let c = capture(&format!("1797328900,96,7100000,default,{}\n", frame(0x0400_0000, 0x0300_0000, 0xb1, 2)));
        assert!(!get(&checks(&c, PARAMS, &ok), "1.1-b").pass);
        // 1.1-c: the attenuator changes byte 0.
        let mut f = frame(0x0100_0000, 0x0300_0000, 0xa0, 3);
        f.replace_range(0..2, "12");
        let c = capture(&format!("1797328900,48,50100000,preamp on,{f}\n"));
        let x = checks(&c, PARAMS, &ok);
        assert!(!get(&x, "1.1-c").pass && get(&x, "1.1-c").detail.contains("byte 0 (row 6)"), "{:?}", get(&x, "1.1-c"));
        // 1.1-a: a rate at one frequency only.
        let c = parse_csv(&(CAPTURE_COLUMNS.join(",") + "\n" + &format!("1,48,1850000,default,{}\n1,96,1850000,default,{}\n1,96,50100000,default,{}\n", frame(1, 0x0300_0000, 0xa0, 3), frame(1, 0x0300_0000, 0xb0, 2), frame(2, 0x0300_0000, 0xb0, 2)))).unwrap();
        let x = checks(&c, PARAMS, &ok);
        assert!(!get(&x, "1.1-a").pass && get(&x, "1.1-a").detail.contains("48 ksps"));
        assert!(!get(&x, "1.1-c").pass, "no frame with another setting");
        // 1.3-a: the parameter file's bytes, words or index differ from the capture.
        for bad in [PARAMS.replace("byte0=0x11 bytes9_18=a0", "byte0=0x12 bytes9_18=a0"), PARAMS.replace("word19 = 7", "word19 = 8"), PARAMS.replace("other_word = 0x03000000", "other_word = 0")] {
            assert!(!get(&checks(&capture(""), &bad, &ok), "1.3-a").pass, "{bad}");
        }
        // tuning_offset 5: the other word is the one at offset 1 (0x01000000 at 1.85 MHz).
        let five = PARAMS.replace("tuning_offset = 1", "tuning_offset = 5").replace("other_word = 0x03000000", "other_word = 0x01000000");
        assert!(get(&checks(&capture(""), &five, &ok), "1.3-a").pass);
        // 1.2-d: 1.4 dB spread in run 2; 1.2-e missing or failed; 1.2-b/c from the numbers.
        let c = capture("");
        assert!(!get(&checks(&c, PARAMS, &[run(None, -20.6), run(Some(true), -21.4)]), "1.2-d").pass);
        assert!(get(&checks(&c, PARAMS, &[run(None, -20.6), run(None, -20.6)]), "1.2-e").detail.contains("--compare"));
        assert!(!get(&checks(&c, PARAMS, &[run(None, -20.6), run(Some(false), -20.6)]), "1.2-e").pass);
        let mut inv = run(Some(true), -20.6);
        inv.rows[0][1] = -1000.0;
        assert!(!get(&checks(&c, PARAMS, &[run(None, -20.6), inv]), "1.2-b").pass, "spectrum inverted");
        let mut img = run(Some(true), -20.6);
        img.rows[1][6] = 29.0;
        assert!(!get(&checks(&c, PARAMS, &[run(None, -20.6), img]), "1.2-c").pass);
        // 1.2-a failed in run 1.
        let mut keyed = run(None, -20.6);
        keyed.lines[0] = "1.2-a writing the frame keys nothing: TX_STATE showed keyed FAIL".into();
        assert!(!get(&checks(&c, PARAMS, &[keyed, run(Some(true), -20.6)]), "1.2-a").pass);
        // 1.3-b: run 2 measured one rate only.
        let mut one = run(Some(true), -20.6);
        one.rows.pop();
        assert!(!get(&checks(&c, PARAMS, &[run(None, -20.6), one]), "1.3-b").pass);
    }

    #[test]
    fn result_files_and_capture_rows() {
        let text = crate::measure::rx::result_text(&[], 14_000_000, 1000.0, &["1.2-a x ok".to_string()]) + "48 1000.5 -20 -999.5 -20.1 45 44\n";
        let r = parse_run(&text).unwrap();
        assert_eq!((r.f0_hz, r.delta_hz, r.rows.len(), r.lines.len()), (14_000_000, 1000.0, 1, 2), "{r:?}");
        assert!(parse_run("48 1000.5 -20 -999.5 -20.1\n").unwrap_err().contains("8a01fb0 or later"));
        let bad = parse_csv(&(CAPTURE_COLUMNS.join(",") + "\n1,768,1850000,default,00\n")).unwrap();
        assert!(frames(&bad).unwrap_err().contains("rate_ksps"));
        let short = parse_csv(&(CAPTURE_COLUMNS.join(",") + "\n1,48,1850000,default,0011\n")).unwrap();
        assert!(frames(&short).unwrap_err().contains("at least 24 bytes"));
        let csv = runs_csv(&[run(None, -20.6), run(Some(true), -20.6)]);
        assert_eq!((csv.header.len(), csv.rows.len()), (10, 4));
        assert_eq!(&csv.rows[2][..4], &["2".to_string(), "14000000".into(), "1000".into(), "48".into()]);
    }
}
