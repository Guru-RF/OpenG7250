// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! T-B6-28 confirmation of a candidate P-RX-2 (Annex P "P-RX-2 route", 0060): the candidate
//! entry from a parameter file, its encoding (Table P-1), and the verdict over the tones
//! measured at every rate. The values themselves come from the logic capture on the radio,
//! not from this tool.
//!
//! Parameter file, one item per line, `#` starts a comment:
//! ```text
//! flags = 0                 # bit 0 I and Q swapped, bit 1 spectrum inverted
//! tuning_offset = 1         # 1 or 5
//! other_word = 0x00000000   # the other receive tuning word, as captured
//! word19 = 0x00000000       # the word at offset 19, as captured
//! rate = 48 byte0=0x00 bytes9_18=00000000000000000000
//! ```
//! Multi-byte values are written MSB first, in frame order (Table P-1, spec 8da4764). The rate
//! index is byte 23 of the captured frame: 0, 1, 2, 3 for 384, 192, 96, 48 kS/s, the reverse of
//! the `ddc_rates` bits (Table P-1, spec 8da4764). The tool derives it from the rate; an
//! `index=` in the file must agree with it.

use std::fmt::Write as _;

use super::spectrum::{self, Tone};
use crate::reads::Calibration;

/// The calibration entry id (Table P-1).
pub const ENTRY_ID: &str = "P-RX-2";

/// The rate index of a rate in kS/s: byte 23 of the captured frame, 0 = 384, 1 = 192, 2 = 96,
/// 3 = 48 (Table P-1, spec 8da4764).
pub fn rate_index(ksps: u16) -> Option<u8> {
    match ksps {
        384 => Some(0),
        192 => Some(1),
        96 => Some(2),
        48 => Some(3),
        _ => None,
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RateFrame {
    pub ksps: u16,
    pub index: u8,
    pub byte0: u8,
    pub bytes9_18: [u8; 10],
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Params {
    pub flags: u8,
    pub tuning_offset: u8,
    pub other_word: u32,
    pub word19: u32,
    pub rates: Vec<RateFrame>,
}

fn num(s: &str) -> Result<u64, String> {
    let r = match s.strip_prefix("0x") {
        Some(h) => u64::from_str_radix(h, 16),
        None => s.parse(),
    };
    r.map_err(|_| format!("{s}: not a number"))
}

fn small<T: TryFrom<u64>>(s: &str, what: &str) -> Result<T, String> {
    T::try_from(num(s)?).map_err(|_| format!("{what} = {s}: out of range"))
}

pub fn parse_params(text: &str) -> Result<Params, String> {
    let mut p = Params::default();
    let mut seen = [false; 4];
    for (no, raw) in text.lines().enumerate() {
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let at = |e: String| format!("line {}: {e}", no + 1);
        let (k, v) = line.split_once('=').ok_or_else(|| at("expected KEY = VALUE".into()))?;
        let (k, v) = (k.trim(), v.trim());
        match k {
            "flags" => {
                p.flags = small(v, k).map_err(at)?;
                if p.flags > 3 {
                    return Err(at("flags: only bits 0 and 1 exist".into()));
                }
                seen[0] = true;
            }
            "tuning_offset" => {
                p.tuning_offset = small(v, k).map_err(at)?;
                if !matches!(p.tuning_offset, 1 | 5) {
                    return Err(at("tuning_offset: 1 or 5".into()));
                }
                seen[1] = true;
            }
            "other_word" => {
                p.other_word = small(v, k).map_err(at)?;
                seen[2] = true;
            }
            "word19" => {
                p.word19 = small(v, k).map_err(at)?;
                seen[3] = true;
            }
            "rate" => {
                let mut it = v.split_whitespace();
                let mut f = RateFrame { ksps: small(it.next().unwrap_or(""), "rate").map_err(at)?, ..Default::default() };
                f.index = rate_index(f.ksps).ok_or_else(|| at(format!("rate {}: one of 48, 96, 192, 384 kS/s (B6.7)", f.ksps)))?;
                let mut have = [true, false, false];
                for kv in it {
                    let (a, b) = kv.split_once('=').ok_or_else(|| at(format!("{kv}: expected NAME=VALUE")))?;
                    match a {
                        "index" => {
                            let i: u8 = small(b, a).map_err(at)?;
                            if i != f.index {
                                return Err(at(format!("index={i} does not match rate {} (frame byte 23: {} for {} kS/s)", f.ksps, f.index, f.ksps)));
                            }
                        }
                        "byte0" => (f.byte0, have[1]) = (small(b, a).map_err(at)?, true),
                        "bytes9_18" => {
                            let bytes: Result<Vec<u8>, _> = (0..b.len()).step_by(2).map(|i| u8::from_str_radix(b.get(i..i + 2).unwrap_or("x"), 16)).collect();
                            f.bytes9_18 = bytes.ok().and_then(|v| v.try_into().ok()).ok_or_else(|| at("bytes9_18: 20 hex digits".into()))?;
                            have[2] = true;
                        }
                        _ => return Err(at(format!("{a}: unknown (index, byte0, bytes9_18)"))),
                    }
                }
                if have != [true; 3] {
                    return Err(at("rate needs byte0= and bytes9_18=".into()));
                }
                if p.rates.iter().any(|r| r.ksps == f.ksps) {
                    return Err(at(format!("rate {} given twice", f.ksps)));
                }
                p.rates.push(f);
            }
            _ => return Err(at(format!("{k}: unknown key"))),
        }
    }
    if seen != [true; 4] {
        return Err("flags, tuning_offset, other_word and word19 are all needed".into());
    }
    if p.rates.is_empty() {
        return Err("no rate: a rate without a captured frame is not offered".into());
    }
    Ok(p)
}

/// The entry value of Table P-1.
pub fn encode(p: &Params) -> Vec<u8> {
    let mut v = vec![p.flags, p.tuning_offset];
    v.extend(p.other_word.to_be_bytes());
    v.extend(p.word19.to_be_bytes());
    for r in &p.rates {
        v.push(r.index);
        v.push(r.byte0);
        v.extend(r.bytes9_18);
    }
    v
}

/// What was measured at one rate: the tone at f0 + delta and at f0 - delta.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RateResult {
    pub ksps: u16,
    pub upper: Tone,
    pub lower: Tone,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub pass: bool,
    pub lines: Vec<String>,
}

/// T-B6-28 against the results: offsets, images, the level spread over the rates, and that
/// nothing was keyed.
pub fn evaluate(results: &[RateResult], f0_hz: u64, delta_hz: f64, keyed_seen: bool) -> Verdict {
    let mut lines = Vec::new();
    let mut pass = !results.is_empty();
    let up_hz = f0_hz as f64 + delta_hz;
    let down_hz = f0_hz as f64 - delta_hz;
    for r in results {
        let ok_up = spectrum::offset_ok(r.upper.offset_hz, delta_hz, up_hz);
        let ok_down = spectrum::offset_ok(r.lower.offset_hz, -delta_hz, down_hz);
        let ok_img = r.upper.image_db >= spectrum::IMAGE_MIN_DB && r.lower.image_db >= spectrum::IMAGE_MIN_DB;
        pass &= ok_up && ok_down && ok_img;
        lines.push(format!(
            "{:>4} ksps  +delta at {:+.1} Hz {}  -delta at {:+.1} Hz {}  images {:.1} / {:.1} dB {}  level {:.2} dBFS",
            r.ksps,
            r.upper.offset_hz,
            if ok_up { "ok" } else { "FAIL" },
            r.lower.offset_hz,
            if ok_down { "ok" } else { "FAIL" },
            r.upper.image_db,
            r.lower.image_db,
            if ok_img { "ok" } else { "FAIL" },
            r.upper.level_dbfs
        ));
    }
    if let (Some(lo), Some(hi)) = (
        results.iter().map(|r| r.upper.level_dbfs).reduce(f64::min),
        results.iter().map(|r| r.upper.level_dbfs).reduce(f64::max),
    ) {
        let ok = hi - lo <= spectrum::LEVEL_SPREAD_DB;
        pass &= ok;
        lines.push(format!("level spread over the rates {:.2} dB {}", hi - lo, if ok { "ok" } else { "FAIL (more than 1 dB)" }));
    }
    if keyed_seen {
        pass = false;
        lines.push("TX_STATE showed keyed during the run: FAIL (writing the frame must key nothing)".into());
    }
    lines.push(if pass { "T-B6-28 on this run: PASS".into() } else { "T-B6-28 on this run: FAIL".into() });
    Verdict { pass, lines }
}

/// One line per rate, for the result file and the repeat after a power cycle.
pub fn result_text(results: &[RateResult]) -> String {
    let mut s = String::from("# ksps upper_offset_hz upper_level_dbfs lower_offset_hz lower_level_dbfs\n");
    for r in results {
        let _ = writeln!(s, "{} {:.3} {:.3} {:.3} {:.3}", r.ksps, r.upper.offset_hz, r.upper.level_dbfs, r.lower.offset_hz, r.lower.level_dbfs);
    }
    s
}

/// The repeat after a power cycle: the same rates, levels within 1 dB, offsets within 10 Hz.
pub fn compare(previous: &str, now: &[RateResult]) -> Result<Vec<String>, Vec<String>> {
    let mut lines = Vec::new();
    let mut ok = true;
    for line in previous.lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
        let f: Vec<f64> = line.split_whitespace().filter_map(|x| x.parse().ok()).collect();
        if f.len() != 5 {
            return Err(vec![format!("{line}: not a result line")]);
        }
        let Some(r) = now.iter().find(|r| r.ksps as f64 == f[0]) else {
            ok = false;
            lines.push(format!("{} ksps: in the earlier run, not in this one", f[0]));
            continue;
        };
        let d_lvl = (r.upper.level_dbfs - f[2]).abs().max((r.lower.level_dbfs - f[4]).abs());
        let d_off = (r.upper.offset_hz - f[1]).abs().max((r.lower.offset_hz - f[3]).abs());
        let good = d_lvl <= spectrum::LEVEL_SPREAD_DB && d_off <= 10.0;
        ok &= good;
        lines.push(format!("{} ksps: level within {d_lvl:.2} dB, offset within {d_off:.1} Hz of the earlier run {}", r.ksps, if good { "ok" } else { "FAIL" }));
    }
    if ok { Ok(lines) } else { Err(lines) }
}

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

/// The saved calibration set, with the command that restores it by hand.
pub fn backup_text(addr: &str, c: &Calibration) -> String {
    let mut s = format!("# calibration set before `measure rx`\nid {}\ndate {}\nsource {}\n", hex(&c.id), c.date, c.source);
    for (id, v) in &c.entries {
        s.push_str(&format!("entry {id} {}\n", hex(v)));
    }
    if c.is_none() {
        s.push_str(&format!("# restore by hand: g7250ctl calibration clear {addr} --secret-file FILE\n"));
    } else {
        let entries: String = c.entries.iter().map(|(id, v)| format!(" --entry {id}={}", hex(v))).collect();
        s.push_str(&format!("# restore by hand: g7250ctl calibration set {addr} --secret-file FILE --date {} --source '{}'{entries}\n", c.date, c.source.replace('\'', "'\\''")));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = "flags = 3\ntuning_offset = 5  # DDC0\nother_word = 0x01020304\nword19 = 7\n\
        rate = 48 byte0=0x11 bytes9_18=000102030405060708ff\nrate = 96 index=2 byte0=0 bytes9_18=00000000000000000000\n";

    #[test]
    fn rate_indices_are_frame_byte_23() {
        assert_eq!(rate_index(48), Some(3), "48 kS/s is index 3");
        assert_eq!(rate_index(96), Some(2));
        assert_eq!(rate_index(192), Some(1));
        assert_eq!(rate_index(384), Some(0));
        assert_eq!(rate_index(768), None);
    }

    #[test]
    fn params_and_encoding() {
        let p = parse_params(FILE).unwrap();
        assert_eq!((p.flags, p.tuning_offset, p.rates.len()), (3, 5, 2));
        let e = encode(&p);
        assert_eq!(&e[..10], &[3, 5, 1, 2, 3, 4, 0, 0, 0, 7]);
        // 48 kS/s is rate index 3 (frame byte 23, Table P-1), 96 kS/s index 2.
        assert_eq!(&e[10..22], &[3, 0x11, 0, 1, 2, 3, 4, 5, 6, 7, 8, 0xff]);
        assert_eq!(e[22], 2);
        assert_eq!(e.len(), 10 + 2 * 12);
    }

    #[test]
    fn bad_params() {
        for (bad, why) in [
            (FILE.replace("tuning_offset = 5", "tuning_offset = 2"), "1 or 5"),
            (FILE.replace("flags = 3", "flags = 4"), "bits 0 and 1"),
            (FILE.replace("word19 = 7\n", ""), "all needed"),
            (FILE.replace("rate = 96 index=2", "rate = 48"), "twice"),
            (FILE.replace("index=2", "index=1"), "does not match rate 96"),
            (FILE.replace("rate = 96", "rate = 768"), "one of 48, 96, 192, 384"),
            (FILE.replace("bytes9_18=000102030405060708ff", "bytes9_18=0001"), "20 hex"),
            ("flags=0\ntuning_offset=1\nother_word=0\nword19=0\n".to_string(), "no rate"),
        ] {
            let e = parse_params(&bad).unwrap_err();
            assert!(e.contains(why), "{why}: {e}");
        }
    }

    fn tone(off: f64, lvl: f64, img: f64) -> Tone {
        Tone { offset_hz: off, level_dbfs: lvl, image_db: img }
    }

    #[test]
    fn verdicts() {
        let good = [
            RateResult { ksps: 48, upper: tone(1000.5, -20.0, 45.0), lower: tone(-999.0, -20.1, 44.0) },
            RateResult { ksps: 96, upper: tone(1001.0, -20.6, 41.0), lower: tone(-1000.2, -20.5, 40.0) },
        ];
        assert!(evaluate(&good, 14_000_000, 1000.0, false).pass);
        assert!(!evaluate(&good, 14_000_000, 1000.0, true).pass, "keyed");
        let mut img = good;
        img[1].lower.image_db = 29.0;
        assert!(!evaluate(&img, 14_000_000, 1000.0, false).pass);
        let mut inv = good;
        inv[0].upper.offset_hz = -1000.0;
        assert!(!evaluate(&inv, 14_000_000, 1000.0, false).pass, "spectrum inverted");
        let mut lvl = good;
        lvl[1].upper.level_dbfs = -21.2;
        assert!(!evaluate(&lvl, 14_000_000, 1000.0, false).pass, "1.2 dB spread");
        assert!(!evaluate(&[], 14_000_000, 1000.0, false).pass);
        // The repeat after a power cycle.
        let text = result_text(&good);
        assert!(compare(&text, &good).is_ok());
        assert!(compare(&text, &lvl).is_ok(), "0.6 dB from the earlier run");
        let mut moved = good;
        moved[0].lower.level_dbfs = -21.5;
        assert!(compare(&text, &moved).is_err(), "1.4 dB from the earlier run");
        assert!(compare(&text, &good[..1]).is_err(), "a rate missing");
    }

    #[test]
    fn backups_name_the_way_back() {
        let set = Calibration { id: [1; 32], date: 7, source: "bench".into(), entries: vec![("P-RF-2".into(), vec![0, 10])] };
        let t = backup_text("10.0.0.5:7251", &set);
        assert!(t.contains("entry P-RF-2 000a"));
        assert!(t.contains("calibration set 10.0.0.5:7251 --secret-file FILE --date 7 --source 'bench' --entry P-RF-2=000a"), "{t}");
        let quoted = Calibration { source: "the bench's set".into(), ..set.clone() };
        assert!(backup_text("a", &quoted).contains("--source 'the bench'\\''s set'"));
        let none = Calibration { id: [0; 32], date: 0, source: String::new(), entries: vec![] };
        assert!(backup_text("10.0.0.5:7251", &none).contains("calibration clear 10.0.0.5:7251"));
    }
}
