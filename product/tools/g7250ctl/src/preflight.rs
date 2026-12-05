// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `g7250ctl preflight HOST`: before a radio day, what the radio says about itself (read only),
//! and from it which protocols of measurement-protocols.md can start now, in the order of 0.1,
//! and why not otherwise. A reason the radio cannot show (a test or measurement build)
//! is named as such, never guessed.

use std::fmt::Write as _;

use crate::measure::pwr::Band;

/// What the radio said. `None` where it was not read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Facts {
    /// The P2 session owner (IDENTIFY tag 14), if a session runs.
    pub owner: Option<String>,
    /// IDENTIFY tag 10: 0 normal.
    pub update_state: u8,
    pub secret_set: bool,
    /// Record `tx` (0x20) bits 1 and 4.
    pub tx_implemented: bool,
    pub tx_calibrated: bool,
    /// Record `streams` bit 0 and `ddc_rates`.
    pub ddc0_offered: bool,
    pub ddc_rates: Vec<u16>,
    /// Record `status_fill` (0x00B9).
    pub status_fill: Option<u32>,
    pub bands: Vec<Band>,
    /// The calibration set's entry ids.
    pub entries: Vec<String>,
    /// The P-SEN-1 entry's `filled` byte (Table P-2 offset 2), if the set holds one.
    pub sen1_filled: Option<u8>,
    pub safety_state: Option<u32>,
    pub fault_code: Option<u32>,
}

impl Facts {
    fn filled(&self, bit: u32) -> bool {
        self.status_fill.is_none_or(|f| f >> bit & 1 == 1)
    }
}

/// One protocol: its section, what it gives, the command, and why it cannot start (empty: it
/// can). `notes` are what the radio cannot show.
#[derive(Clone, Debug, PartialEq)]
pub struct Protocol {
    pub section: &'static str,
    pub what: &'static str,
    pub command: &'static str,
    pub blocked: Vec<String>,
    pub notes: Vec<&'static str>,
}

/// The common blockers of a P2 session: another owner, an update in progress, a fault.
fn session(f: &Facts) -> Vec<String> {
    let mut b = Vec::new();
    if let Some(o) = &f.owner {
        b.push(format!("a P2 session runs (owner {o}); end it first"));
    }
    if f.update_state != 0 {
        b.push(format!("update state {} (not normal): finish or roll back the update first", f.update_state));
    }
    if f.safety_state.is_some_and(|s| s != 0) || f.fault_code.is_some_and(|c| c != 0) {
        b.push(format!("a fault (SAFETY_STATE {}, FAULT_CODE {})", f.safety_state.unwrap_or(0), f.fault_code.unwrap_or(0)));
    }
    b
}

fn keyed(f: &Facts) -> Vec<String> {
    let mut b = session(f);
    if !f.tx_implemented {
        b.push("record tx bit 1 is 0: TX not implemented in this build".into());
    }
    if !f.bands.iter().any(|b| b.max_mw > 0) {
        b.push("no tx_band entry with a maximum above 0 W".into());
    }
    if !f.filled(5) || !f.filled(6) {
        b.push("status_fill: the forward or reverse word is not filled".into());
    }
    b
}

/// fw/v2 offers DDC0 only with a P-RX-2 (stored or candidate) and the FPGA bus permit together;
/// no register shows the gate. With a P-RX-2 stored and DDC0 not offered, the closed gate is the
/// only cause left.
fn gate_closed(f: &Facts) -> bool {
    !f.ddc0_offered && f.entries.iter().any(|e| e == "P-RX-2")
}

pub fn protocols(f: &Facts) -> Vec<Protocol> {
    let p = |section, what, command, blocked, notes| Protocol { section, what, command, blocked, notes };
    let mut rx = session(f);
    if !f.secret_set {
        rx.push("no secret set: measure rx writes the candidate (authenticated)".into());
    }
    if gate_closed(f) {
        rx.push("DDC0 not offered although the stored set holds a P-RX-2: the FPGA bus gate is closed (DDC0 needs P-RX-2 and the FPGA bus permit)".into());
    }
    let mut level = session(f);
    if gate_closed(f) {
        level.push("DDC0 not offered although the stored set holds a P-RX-2: the FPGA bus gate is closed".into());
    } else if !f.ddc0_offered {
        level.push("DDC0 not offered (record streams bit 0 = 0): no P-RX-2 yet, or the FPGA bus gate closed (B6.1)".into());
    }
    let mut supply = session(f);
    if !f.filled(10) {
        supply.push("status_fill: the supply word (bytes 49-50) is not filled".into());
    }
    let waits = |what: &str| vec![what.to_string()];
    // tx bit 4 = 0: a key needs the measurement flag of a measurement build (0105). Whether this
    // is one, only an authenticated request shows (`measure flag`), so it is a note, not a block.
    let flag_note = "record tx bit 4 is 0: each key needs the measurement flag of a measurement build (0105); a release answers measure flag with 16";
    let keyed_notes = |mut n: Vec<&'static str>| {
        if !f.tx_calibrated {
            n.insert(0, flag_note);
        }
        n
    };
    vec![
        p(
            "1.2",
            "P-RX-2 confirmation (T-B6-28)",
            "measure rx, then measure rx1-file",
            rx,
            vec![
                "needs the prx2-candidate test build (a product build answers the candidate with 48); the radio does not say which build this is",
                "DDC0 also needs the FPGA bus permit, which no register shows: measure rx stops at once if the candidate does not bring DDC0",
                "the capture of 1.1 comes first, on the factory firmware",
            ],
        ),
        p("4a", "receive levels per rate (P-SEN-5, provisional)", "measure rxlevel", level, vec![]),
        p("2.2", "P-SEN-1 supply constant (no RF)", "measure supply", supply, vec!["N comes from the HIS (HIS-11), not from the radio"]),
        p("6.1", "P-PWR-5 bias", "calibration add, between keyed steps", keyed(f), keyed_notes(vec!["a measurement build takes its bias while keyed from P-PWR-5 in the stored set, also when the set is incomplete (0112)"])),
        p("2.3-2.5", "P-SEN-1 forward and reverse power, detector kind", "measure pwr --key --measurement (2.3, 2.4-cw, 2.4-two_tone, 2.5), then measure sen1-file", keyed(f), keyed_notes(vec!["the coupler comes from the HIS (HIS-08)"])),
        p("6.2", "P-PWR-1 drive to power", "measure pwr --key --measurement --section 6.2 (twice), then measure pwr1-file", keyed(f), keyed_notes(vec![])),
        p(
            "3",
            "P-SEN-2 read rates and response",
            "measure sensors-log --label 3.1 (beside p2 session), then measure sen2-file",
            keyed(f),
            keyed_notes(vec!["GET_SENSORS_RAW (0098): a firmware without it answers 16", "the detection times come from fw for the build (step 5)"]),
        ),
        p("4", "P-SEN-3 RF while not keyed", "measure sensors-log (4.1-B, 4.2, 4.3), then measure sen3-file", keyed(f), keyed_notes(vec!["check 4-a stays open until P-RF-3 (P_rf_off) is in the build"])),
        p("5", "P-PWR-2 limit values (board)", "(no command yet)", [keyed(f), waits("no ctl command yet for protocol 5; a board value (0094 (b)) goes into Table P-1 by a spec change")].concat(), keyed_notes(vec![])),
    ]
}

/// The facts and the protocols, for a person.
pub fn text(f: &Facts) -> String {
    let mut s = String::new();
    let yes = |b: bool| if b { "yes" } else { "no" };
    let _ = writeln!(s, "session        {}", f.owner.as_deref().map(|o| format!("running, owner {o}")).unwrap_or("none".into()));
    let _ = writeln!(s, "update state   {}", if f.update_state == 0 { "normal".to_string() } else { f.update_state.to_string() });
    let _ = writeln!(s, "secret set     {}", yes(f.secret_set));
    let _ = writeln!(s, "safety         SAFETY_STATE {}, FAULT_CODE {}", f.safety_state.map(|v| v.to_string()).unwrap_or("-".into()), f.fault_code.map(|v| v.to_string()).unwrap_or("-".into()));
    let _ = writeln!(s, "record tx      implemented {}, calibrated {}", yes(f.tx_implemented), yes(f.tx_calibrated));
    let _ = writeln!(s, "DDC0           {}", if f.ddc0_offered { format!("offered at {:?} ksps", f.ddc_rates) } else { "not offered".into() });
    let fill = |bit: u32| if f.status_fill.is_none() { "unknown" } else if f.filled(bit) { "filled" } else { "not filled" };
    let _ = writeln!(s, "status words   forward {}, reverse {}, supply {}", fill(5), fill(6), fill(10));
    for (i, b) in f.bands.iter().enumerate() {
        let _ = writeln!(s, "tx_band[{i}]     {}-{} Hz, maximum {} W", b.start_hz, b.stop_hz, b.max_mw as f64 / 1000.0);
    }
    let (have, missing) = crate::calset::freeze_status(&f.entries.iter().map(|e| (e.clone(), Vec::new())).collect::<Vec<_>>());
    let _ = writeln!(s, "calibration    {} entries; freeze rule set: {}; missing: {}", f.entries.len(), if have.is_empty() { "none".into() } else { have.join(" ") }, if missing.is_empty() { "none".into() } else { missing.join(" ") });
    if let Some(b) = f.sen1_filled {
        let _ = writeln!(s, "P-SEN-1 filled forward {}, reverse {}, exciter {}, supply {}", yes(b & 1 != 0), yes(b & 2 != 0), yes(b & 4 != 0), yes(b & 8 != 0));
    }
    let _ = writeln!(s, "\nprotocols (measurement-protocols.md 0.1):");
    for p in protocols(f) {
        let _ = writeln!(s, "  {:<8} {:<52} {}", p.section, p.what, if p.blocked.is_empty() { "can start" } else { "not now" });
        let _ = writeln!(s, "           {}", p.command);
        for b in &p.blocked {
            let _ = writeln!(s, "           - {b}");
        }
        for n in &p.notes {
            let _ = writeln!(s, "           note: {n}");
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ready() -> Facts {
        Facts {
            secret_set: true,
            tx_implemented: true,
            tx_calibrated: true,
            ddc0_offered: true,
            ddc_rates: vec![48, 96],
            status_fill: Some(0x7FF),
            bands: vec![Band { start_hz: 7_000_000, stop_hz: 7_200_000, max_mw: 100_000 }],
            safety_state: Some(0),
            fault_code: Some(0),
            ..Default::default()
        }
    }

    fn by(f: &Facts, section: &str) -> Protocol {
        protocols(f).into_iter().find(|p| p.section == section).unwrap()
    }

    #[test]
    fn a_ready_radio() {
        let f = ready();
        for s in ["1.2", "4a", "2.2", "2.3-2.5", "6.2"] {
            assert!(by(&f, s).blocked.is_empty(), "{s}: {:?}", by(&f, s).blocked);
        }
        // 0098, 0105 and 0112 are accepted: protocols 3, 4 and 6.1 have their commands and notes.
        for s in ["3", "4", "6.1"] {
            assert!(by(&f, s).blocked.is_empty(), "{s}: {:?}", by(&f, s).blocked);
        }
        assert!(by(&f, "3").notes.iter().any(|n| n.contains("GET_SENSORS_RAW (0098)")));
        assert!(by(&f, "3").command.contains("sen2-file") && by(&f, "4").command.contains("sen3-file"));
        assert!(by(&f, "4").notes.iter().any(|n| n.contains("4-a stays open until P-RF-3")));
        assert!(by(&f, "6.1").notes.iter().any(|n| n.contains("0112")));
        // Protocol 5 has no ctl command yet.
        assert!(by(&f, "5").blocked.iter().any(|b| b.contains("no ctl command yet") && b.contains("0094 (b)")));
        assert!(!by(&f, "6.2").notes.iter().any(|n| n.contains("measurement flag")), "a calibrated radio: no flag note");
        assert!(by(&f, "1.2").notes[0].contains("does not say") && by(&f, "1.2").notes[1].contains("FPGA bus permit"));
    }

    #[test]
    fn a_radio_before_calibration() {
        let f = Facts { tx_calibrated: false, ddc0_offered: false, ..ready() };
        assert!(by(&f, "2.2").blocked.is_empty(), "the supply step needs no TX");
        assert!(by(&f, "4a").blocked[0].contains("no P-RX-2 yet, or the FPGA bus gate closed"));
        // tx bit 4 = 0: a key needs a measurement build's flag (0105), which the radio does not
        // show without the secret: a note, not a block.
        assert!(by(&f, "2.3-2.5").blocked.is_empty(), "{:?}", by(&f, "2.3-2.5").blocked);
        assert!(by(&f, "2.3-2.5").notes[0].contains("needs the measurement flag of a measurement build (0105)"));
        assert!(by(&f, "1.2").blocked.is_empty(), "the candidate makes DDC0: not a blocker");
    }

    #[test]
    fn the_closed_bus_gate() {
        // A P-RX-2 stored and DDC0 still not offered: the gate is the only cause (fw/v2).
        let f = Facts { ddc0_offered: false, entries: vec!["P-RX-2".into()], ..ready() };
        assert!(by(&f, "1.2").blocked.iter().any(|b| b.contains("the FPGA bus gate is closed")), "{:?}", by(&f, "1.2").blocked);
        assert!(by(&f, "4a").blocked.iter().any(|b| b.contains("the FPGA bus gate is closed")));
        // With DDC0 offered, the stored P-RX-2 is no blocker.
        assert!(by(&Facts { entries: vec!["P-RX-2".into()], ..ready() }, "1.2").blocked.is_empty());
    }

    #[test]
    fn session_blockers() {
        let f = Facts { owner: Some("192.168.1.10:50000".into()), safety_state: Some(1), secret_set: false, status_fill: Some(0), ..ready() };
        let rx = by(&f, "1.2").blocked;
        assert!(rx.iter().any(|b| b.contains("a P2 session runs")) && rx.iter().any(|b| b.contains("a fault")) && rx.iter().any(|b| b.contains("no secret")), "{rx:?}");
        assert!(by(&f, "2.2").blocked.iter().any(|b| b.contains("supply word")));
        let t = text(&f);
        assert!(t.contains("session        running, owner 192.168.1.10:50000") && t.contains("status words   forward not filled"), "{t}");
        assert!(t.contains("  2.2      P-SEN-1 supply constant (no RF)") && t.contains("not now"), "{t}");
    }
}
