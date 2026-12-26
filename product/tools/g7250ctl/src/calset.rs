// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Calibration set handling on the host (A1.12, Annex P): the saved form of a set and its
//! reading back, merging one entry into a set, and which parameters of the Annex P freeze rule
//! a set holds.
//!
//! `SET_CALIBRATION` replaces the stored set as a whole (A1.12 item 1), so every change here
//! starts from the set as read, keeps the other entries, and is preceded by a saved copy that
//! `calibration restore` writes back.

use crate::reads::Calibration;

/// Parameters the freeze rule names (Annex P: every parameter of groups P-RF, P-PWR, P-SEN and
/// P-TIM, and P-RX-2, P-TX-1, P-ATU-1, P-ANT-1 and P-SYS-9; Table P-1).
pub const FREEZE_RULE: [&str; 21] = [
    "P-RF-1", "P-RF-2", "P-RF-3", "P-RF-4", "P-RF-5", "P-PWR-1", "P-PWR-2", "P-PWR-3", "P-PWR-4", "P-PWR-5", "P-SEN-1", "P-SEN-2", "P-SEN-3", "P-SEN-4",
    "P-SEN-5", "P-TIM-1", "P-TIM-2", "P-RX-2", "P-TX-1", "P-ATU-1", "P-ANT-1",
];

/// P-SYS-9 is in the freeze rule too; kept apart so the list above reads as the groups.
pub const FREEZE_RULE_SYS: &str = "P-SYS-9";

pub fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn unhex(s: &str) -> Option<Vec<u8>> {
    if !s.len().is_multiple_of(2) {
        return None;
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok()).collect()
}

fn shell_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// The saved set, with the command that restores it by hand.
pub fn backup_text(addr: &str, c: &Calibration) -> String {
    let mut s = format!("# g7250ctl calibration set\nid {}\ndate {}\nsource {}\n", hex(&c.id), c.date, c.source);
    for (id, v) in &c.entries {
        s.push_str(&format!("entry {id} {}\n", hex(v)));
    }
    if c.is_none() {
        s.push_str(&format!("# restore by hand: g7250ctl calibration clear {addr} --secret-file FILE\n"));
    } else {
        let entries: String = c.entries.iter().map(|(id, v)| format!(" --entry {id}={}", hex(v))).collect();
        s.push_str(&format!("# restore by hand: g7250ctl calibration set {addr} --secret-file FILE --date {} --source {}{entries}\n", c.date, shell_quote(&c.source)));
    }
    s
}

/// Read a saved set back (the form of `backup_text`).
pub fn parse_backup(text: &str) -> Result<Calibration, String> {
    let mut id = None;
    let mut date = None;
    let mut source = None;
    let mut entries = Vec::new();
    for (no, line) in text.lines().enumerate() {
        if line.starts_with('#') || line.trim().is_empty() {
            continue;
        }
        let at = |e: &str| format!("line {}: {e}", no + 1);
        let (k, v) = line.split_once(' ').unwrap_or((line, ""));
        match k {
            "id" => id = Some(unhex(v).and_then(|b| <[u8; 32]>::try_from(b).ok()).ok_or_else(|| at("id: 64 hex digits"))?),
            "date" => date = Some(v.parse::<u32>().map_err(|_| at("date: seconds since 1970"))?),
            "source" => source = Some(v.to_string()),
            "entry" => {
                let (pid, val) = v.split_once(' ').ok_or_else(|| at("entry ID HEX"))?;
                entries.push((pid.to_string(), unhex(val).ok_or_else(|| at("entry value: hex digits"))?));
            }
            _ => return Err(at(&format!("{k}: unknown"))),
        }
    }
    Ok(Calibration { id: id.ok_or("no id line")?, date: date.ok_or("no date line")?, source: source.ok_or("no source line")?, entries })
}

/// The entries with `id` set to `value`: replaced where it was, else added at the end.
pub fn merge(entries: &[(String, Vec<u8>)], id: &str, value: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = entries.to_vec();
    match out.iter_mut().find(|e| e.0 == id) {
        Some(e) => e.1 = value.to_vec(),
        None => out.push((id.to_string(), value.to_vec())),
    }
    out
}

/// The entries whose Table P-1 encoding fw/v2 checks when a set is written (d449c38, the
/// firmware on ctl/main: P-SEN-1 and P-RX-2 by their own decoders, the others by its Table P-1
/// checker). A malformed value of one of them is refused with 48 (INVALID_CONFIG).
pub const FW_CHECKED: [&str; 15] = [
    "P-RX-2", "P-SEN-1", "P-RF-2", "P-RF-3", "P-PWR-1", "P-PWR-3", "P-PWR-4", "P-PWR-5", "P-SEN-2", "P-SEN-3", "P-SEN-4", "P-SEN-5", "P-SEN-6", "P-TIM-1", "P-TIM-2",
];

/// What storing an entry does on fw/v2 (d449c38): an entry of [`FW_CHECKED`] is checked against
/// its encoding and needs no note; any other is stored as given, unchecked. `None` for a checked
/// one.
pub fn effect_note(id: &str) -> Option<String> {
    (!FW_CHECKED.contains(&id)).then(|| format!("note: fw/v2 (d449c38) checks no encoding for {id}: it is stored as given; check its data file with measure check first"))
}

/// Freeze-rule parameters the set holds, and those it lacks, in the order of Annex P.
pub fn freeze_status(entries: &[(String, Vec<u8>)]) -> (Vec<&'static str>, Vec<&'static str>) {
    FREEZE_RULE.iter().copied().chain([FREEZE_RULE_SYS]).partition(|p| entries.iter().any(|e| e.0 == *p))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set() -> Calibration {
        Calibration { id: [7; 32], date: 1_700_000_000, source: "the bench's set".into(), entries: vec![("P-RF-2".into(), vec![0, 10]), ("P-RX-2".into(), vec![1, 2, 3])] }
    }

    #[test]
    fn what_an_entry_does_on_fw_v2() {
        assert_eq!(effect_note("P-RX-2"), None);
        assert_eq!(effect_note("P-SEN-1"), None, "fw d449c38 decodes it");
        assert_eq!(effect_note("P-PWR-5"), None);
        assert!(effect_note("P-ATU-1").unwrap().contains("checks no encoding for P-ATU-1: it is stored as given"));
    }

    #[test]
    fn backups_read_back_as_written() {
        let t = backup_text("10.0.0.5:7251", &set());
        assert_eq!(parse_backup(&t).unwrap(), set());
        assert!(t.contains("--source 'the bench'\\''s set' --entry P-RF-2=000a --entry P-RX-2=010203"), "{t}");
        let none = Calibration { id: [0; 32], date: 0, source: String::new(), entries: vec![] };
        let t = backup_text("a", &none);
        assert!(t.contains("calibration clear a"));
        assert_eq!(parse_backup(&t).unwrap(), none);
    }

    #[test]
    fn bad_backups() {
        assert!(parse_backup("id 00\ndate 1\nsource x\n").unwrap_err().contains("64 hex"));
        assert!(parse_backup(&format!("id {}\nsource x\n", "00".repeat(32))).unwrap_err().contains("no date"));
        assert!(parse_backup(&format!("id {}\ndate 1\nsource x\nentry P-RF-2 0g\n", "00".repeat(32))).unwrap_err().contains("hex"));
    }

    #[test]
    fn merging_keeps_the_others() {
        let s = set();
        assert_eq!(merge(&s.entries, "P-RX-2", &[9]), vec![("P-RF-2".to_string(), vec![0, 10]), ("P-RX-2".to_string(), vec![9])]);
        assert_eq!(merge(&s.entries, "P-SEN-1", &[1]).len(), 3);
    }

    #[test]
    fn freeze_rule_status() {
        let (have, missing) = freeze_status(&set().entries);
        assert_eq!(have, vec!["P-RF-2", "P-RX-2"]);
        assert_eq!(missing.len(), 20);
        assert!(missing.contains(&"P-SYS-9") && !missing.contains(&"P-RF-2"));
    }
}
