// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! P-RF-3 in threshold mode (mode 0) from protocol 4 step 5, the RF-gone decay (decision 0116;
//! spec analysis/measurement-protocols.md 4, a4bceb42). Kind: board, so nothing is written to the
//! radio: the bytes are printed for the spec change. It only feeds a later mode-0 P-RF-3; the
//! measurement build stays in mode 1 (0.7).
//!
//! - The rows, one per unkey from step 3's scope traces, at the band maximum on each band:
//!   `band_index`, `freq_hz`, `power_mw`, `t_unkey_us`, `t_below_p_rf_off_us`, `note`.
//! - Decay = `t_below_p_rf_off_us` - `t_unkey_us`; `t_rf_off_us` = the longest decay + 10 %,
//!   rounded up.
//! - `P_rf_off`: given by the operator. The protocol proposes step 2's threshold (the P-SEN-3
//!   file's `threshold_mw`), the lowest 0119 allows; ON8ST decides (O5).
//! - Check 4-d: `t_rf_off_us` + the `t_settle_us` in force is at most 98 750 (B10.5).
//! - The value in Table P-4's form: mode 0, `p_rf_off_mw`, `t_rf_off_us`; the bytes u8 mode, u32
//!   `P_rf_off` (mW), u32 `t_rf_off` (µs), MSB first.

use crate::measure::datafile::{Check, Csv};
use crate::measure::rfpath::BOUND_US;
use crate::render::Json;

pub const PARAMETER: &str = "P-RF-3";
pub const SECTION: &str = "4";
pub const COLUMNS: [&str; 6] = ["band_index", "freq_hz", "power_mw", "t_unkey_us", "t_below_p_rf_off_us", "note"];

/// The value: mode 0, P_rf_off and t_rf_off.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Value {
    pub p_rf_off_mw: u32,
    pub t_rf_off_us: Option<u32>,
}

impl Value {
    pub fn json(&self) -> String {
        Json::obj().raw("mode", 0).raw("p_rf_off_mw", self.p_rf_off_mw).raw("t_rf_off_us", self.t_rf_off_us.map_or("null".into(), |t| t.to_string())).end()
    }

    /// Table P-4's 9 bytes: mode (u8, 0), P_rf_off (u32 mW), t_rf_off (u32 µs).
    pub fn encode(&self) -> Option<Vec<u8>> {
        let t = self.t_rf_off_us?;
        let mut b = vec![0u8];
        b.extend(self.p_rf_off_mw.to_be_bytes());
        b.extend(t.to_be_bytes());
        Some(b)
    }
}

pub struct Derived {
    pub value: Value,
    pub checks: Vec<Check>,
    /// Every row is used.
    pub used: Vec<bool>,
}

/// `t_rf_off_us` from the longest decay: + 10 %, rounded up.
pub fn t_rf_off_us(longest_us: u32) -> u32 {
    ((longest_us as u64 * 11).div_ceil(10)).min(u32::MAX as u64) as u32
}

/// The derivation. A row that does not parse is an error naming its line, not a failed check.
pub fn derive(rows: &Csv, bands: usize, p_rf_off_mw: u32, t_settle_us: u32) -> Result<Derived, String> {
    if let Some(m) = COLUMNS.iter().find(|k| rows.col(k).is_none()) {
        return Err(format!("no column {m} (columns: {})", COLUMNS.join(",")));
    }
    let text = |r: usize, k: &str| rows.text(r, k).unwrap_or("").trim().to_string();
    let int = |r: usize, k: &str, max: u64| -> Result<u64, String> {
        let t = text(r, k);
        t.parse::<u64>().ok().filter(|v| *v <= max).ok_or_else(|| format!("line {}: {k} {t:?}: an integer 0-{max}", r + 2))
    };
    let mut longest: Option<u32> = None;
    for r in 0..rows.rows.len() {
        int(r, "band_index", bands.saturating_sub(1) as u64)?;
        int(r, "freq_hz", u64::MAX)?;
        int(r, "power_mw", u32::MAX as u64)?;
        let (a, b) = (int(r, "t_unkey_us", u32::MAX as u64)?, int(r, "t_below_p_rf_off_us", u32::MAX as u64)?);
        if b < a {
            return Err(format!("line {}: t_below_p_rf_off_us {b} is before t_unkey_us {a}", r + 2));
        }
        longest = longest.max(Some((b - a) as u32));
    }
    let t_rf_off = longest.map(t_rf_off_us);
    let sum = t_rf_off.map(|t| t as i64 + t_settle_us as i64);
    let check = Check::new(
        "4-d",
        sum.is_some_and(|s| s <= BOUND_US),
        match (longest, t_rf_off, sum) {
            (Some(l), Some(t), Some(s)) => format!("longest decay {l} us, t_rf_off {t} us; t_rf_off + t_settle {t_settle_us} us = {s} us, {} 98750 (B10.5)", if s <= BOUND_US { "at most" } else { "above" }),
            _ => "no unkey measured".to_string(),
        },
    );
    Ok(Derived { value: Value { p_rf_off_mw, t_rf_off_us: t_rf_off }, checks: vec![check], used: vec![true; rows.rows.len()] })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::measure::datafile::parse_csv;

    fn rows(body: &str) -> Csv {
        parse_csv(&format!("{}\n{body}", COLUMNS.join(","))).unwrap()
    }

    #[test]
    fn the_decay_and_check_4_d() {
        let d = derive(&rows("0,7100000,100000,1000,3500,\n1,14100000,100000,2000,6000,\n"), 2, 50, 6710).unwrap();
        // The longest decay 4000 us, + 10 %.
        assert_eq!(d.value, Value { p_rf_off_mw: 50, t_rf_off_us: Some(4400) });
        assert!(d.checks[0].pass, "{}", d.checks[0].detail);
        assert_eq!(d.checks[0].detail, "longest decay 4000 us, t_rf_off 4400 us; t_rf_off + t_settle 6710 us = 11110 us, at most 98750 (B10.5)");
        assert_eq!(d.value.json(), "{\"mode\":0,\"p_rf_off_mw\":50,\"t_rf_off_us\":4400}");
        assert_eq!(d.value.encode().unwrap(), [0, 0, 0, 0, 50, 0, 0, 0x11, 0x30]);
        assert_eq!(t_rf_off_us(3), 4, "rounded up");
        // Above the bound: 4-d fails.
        let d = derive(&rows("0,7100000,100000,0,90000,\n"), 1, 50, 6710).unwrap();
        assert!(!d.checks[0].pass && d.checks[0].detail.contains("above 98750"), "{}", d.checks[0].detail);
        // No row: 4-d fails, no bytes.
        let d = derive(&rows(""), 1, 50, 6710).unwrap();
        assert!(!d.checks[0].pass && d.value.encode().is_none());
    }

    #[test]
    fn rows_that_do_not_parse() {
        let e = |b: &str| derive(&rows(b), 2, 50, 0).err().unwrap();
        assert!(e("2,7100000,1,0,1,\n").contains("band_index \"2\": an integer 0-1"));
        assert!(e("0,7100000,1,500,400,\n").contains("before t_unkey_us 500"));
        assert!(e("0,7100000,1.5,0,1,\n").contains("power_mw \"1.5\""));
        assert!(derive(&parse_csv("band_index\n").unwrap(), 1, 0, 0).err().unwrap().contains("no column freq_hz"));
    }
}
