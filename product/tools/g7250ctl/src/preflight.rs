// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl preflight HOST`: before a radio day, what the radio says about itself (read only),
//! and from it which protocols of measurement-protocols.md can start now, in the order of 0.1,
//! and why not otherwise. A reason the radio cannot show (a test or measurement build)
//! is named as such, never guessed.
//!
//! Step 3b (spec step 0, protocol 0.7; 0123) gates every keyed step until its values run in the
//! measurement build. A keyed protocol waits on 3b until the operator names 3b's passing
//! P-RF-path file (`--rf-path FILE`) and fw's start lines in the log since the last start
//! ("measurement build: P-RF-2 ... P-RF-3 ..." and "... chain A bits ...", fw/v2-m1 0bb3282)
//! show the file's `encoded` P-RF-2 and P-RF-3 and its `chain_a_bit`.
//!
//! The power-off rule (0127 item 4; spec c54361ab): after a 5-byte `RF_PATH_TEST` (step 5, the
//! ATU latches) DC power is removed before any keyed step. A keyed protocol waits while the log
//! (A1.7) shows a 5-byte test state ("rf-path test latches ...") since the last "start after
//! power-on". Since no register can
//! prove the power was removed, once step 5 is known (in the log or in the 3b file) a keyed
//! protocol also waits for the operator's word, `--dc-removed`, even when the log looks clean.

use std::fmt::Write as _;

use crate::json::{self, Value};
use crate::measure::pwr::Band;
use crate::measure::{check, rfpath};

/// What the log (A1.7) says about the ATU latches (0127 item 4; spec c54361ab).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LatchLog {
    /// A 5-byte test state logged after the last "start after power-on" (or with no such start in
    /// the log): "seq N: text".
    pub since_power_on: Option<String>,
    /// Any 5-byte test state in the log.
    pub any: bool,
}

/// The start entry's prefix (A1.7, 0068: `start after <cause>: log kept|lost`) for a power-on.
/// Only "power-on" counts: brown-out does not (c54361ab).
pub const POWER_ON_START: &str = "start after power-on:";
/// The entry a 5-byte test state logs after its 2-byte line `rf-path test: frame 0x<hh> tr <t>
/// source <address>:<port>`: `rf-path test latches 0x<hh> 0x<hh> 0x<hh>` (PD13, PG2, PG5; spec
/// f9a9650a, since an entry holds at most 72 text bytes).
pub const LATCH_ENTRY: &str = "rf-path test latches";

/// The log entries (sequence, text) in order.
pub fn latch_log(entries: &[(u32, String)]) -> LatchLog {
    let is_latch = |t: &str| t.starts_with(LATCH_ENTRY);
    let start = entries.iter().rposition(|(_, t)| t.starts_with(POWER_ON_START)).map_or(0, |i| i + 1);
    LatchLog {
        since_power_on: entries[start..].iter().rev().find(|(_, t)| is_latch(t)).map(|(n, t)| format!("seq {n}: {t}")),
        any: entries.iter().any(|(_, t)| is_latch(t)),
    }
}

/// Step 3b's data file, as the operator named it with `--rf-path`. fw's start lines show whether
/// the build carries its values (`waits_on_3b`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RfPath {
    pub file: String,
    /// Why the file does not clear the gate (empty: it does).
    pub problems: Vec<String>,
    /// The filter bit per tx_band entry (`None`: not keyable).
    pub chain_a_bit: Vec<Option<u8>>,
    /// The file has step 5's rows (`0.7-4`): the ATU latches were written (0127).
    pub step5: bool,
    /// Its `encoded` P-RF-2 and P-RF-3 as hex (`None`: the file has none).
    pub encoded: Option<(String, String)>,
}

impl RfPath {
    /// The start lines a build with this file's values logs: P-RF-2 and P-RF-3 ("none" when the
    /// file has no `encoded`), and one character per tx_band entry ('-' not keyable).
    pub fn expected(&self) -> ((String, String), String) {
        let rf = self.encoded.clone().unwrap_or(("none".into(), "none".into()));
        (rf, self.chain_a_bit.iter().map(|b| b.map_or('-', |b| char::from(b'0' + b))).collect())
    }
}

impl RfPath {
    /// The file's text, named `file`: it clears the gate when it is a P-RF-path file that
    /// `measure check` passes with the verdict pass.
    pub fn from_text(file: &str, text: &str) -> RfPath {
        let name = std::path::Path::new(file).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let mut problems = Vec::new();
        let mut chain_a_bit = Vec::new();
        let mut step5 = false;
        let mut encoded = None;
        match json::parse(text) {
            Err(e) => problems.push(format!("not JSON: {e}")),
            Ok(v) => {
                let parameter = v.get("parameter").and_then(Value::str).unwrap_or_default().to_string();
                if parameter != rfpath::PARAMETER {
                    problems.push(format!("parameter {parameter:?}, not {}", rfpath::PARAMETER));
                } else {
                    let d = check::check(&name, text);
                    if !d.is_empty() {
                        problems.push(format!("measure check finds {} deviation(s), the first: {}", d.len(), d[0]));
                    } else if v.get("verdict").and_then(Value::str) != Some("pass") {
                        problems.push("its verdict is not pass".into());
                    }
                    if let Some(Value::Arr(a)) = v.get("value").and_then(|x| x.get("chain_a_bit")) {
                        chain_a_bit = a.iter().map(|b| b.int().and_then(|n| u8::try_from(n).ok())).collect();
                    }
                    if let Some(e) = v.get("encoded") {
                        let hex = |k: &str| e.get(k).and_then(Value::str).map(|h| h.to_ascii_lowercase());
                        encoded = hex("P-RF-2").zip(hex("P-RF-3"));
                    }
                    if let Some(Value::Arr(r)) = v.get("readings") {
                        step5 = r.iter().any(|x| x.get("check").and_then(Value::str) == Some("0.7-4"));
                    }
                }
            }
        }
        RfPath { file: file.to_string(), problems, chain_a_bit, step5, encoded }
    }
}

/// The prefix of a start entry (A1.7, 0068: `start after <cause>: log kept|lost`).
pub const START: &str = "start after ";
/// fw's start lines of a measurement build (fw/v2-m1 0bb3282; FORBID text, never in a release):
/// `measurement build: P-RF-2 <hex|none> P-RF-3 <hex|none>` and `measurement build: chain A bits
/// <0-6 or - per tx_band>`. They are the proof that a measurement build runs (no version string
/// carries `-measure`; openg7250, spec 612091ef).
pub const RF_LINE: &str = "measurement build: P-RF-2 ";
pub const BITS_LINE: &str = "measurement build: chain A bits ";

/// fw's start lines since the last start entry (the whole log if it holds none).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StartLines {
    /// P-RF-2 and P-RF-3 as logged: lower-case hex, or "none".
    pub rf: Option<(String, String)>,
    /// One character per tx_band entry: its chain A bit, or '-'.
    pub bits: Option<String>,
    /// The log holds a start entry. Without one the ring (about 80 entries) may have wrapped past
    /// the last start and its lines.
    pub start_seen: bool,
}

impl StartLines {
    /// A measurement build runs: both lines are in the log since the last start.
    pub fn measurement(&self) -> bool {
        self.rf.is_some() && self.bits.is_some()
    }
}

/// The log entries (sequence, text) in order.
pub fn start_lines(entries: &[(u32, String)]) -> StartLines {
    let last = entries.iter().rposition(|(_, t)| t.starts_with(START));
    let from = last.map_or(0, |i| i + 1);
    let mut l = StartLines { start_seen: last.is_some(), ..Default::default() };
    for (_, t) in &entries[from..] {
        if let Some(r) = t.strip_prefix(RF_LINE) {
            if let Some((a, b)) = r.split_once(" P-RF-3 ") {
                l.rf = Some((a.trim().to_string(), b.trim().to_string()));
            }
        } else if let Some(r) = t.strip_prefix(BITS_LINE) {
            l.bits = Some(r.trim().to_string());
        }
    }
    l
}

/// fw's start lines as logged since the last start (the whole log if it holds no start entry),
/// for a data file's `build.start_lines` (spec bb2b5d7a).
pub fn start_line_texts(entries: &[(u32, String)]) -> Vec<String> {
    let from = entries.iter().rposition(|(_, t)| t.starts_with(START)).map_or(0, |i| i + 1);
    entries[from..].iter().filter(|(_, t)| t.starts_with("measurement build:")).map(|(_, t)| t.clone()).collect()
}

/// The running slot's name (IDENTIFY tag 23: 1 slot A, 2 slot B; 0043).
pub fn slot_name(slot: u8) -> Option<&'static str> {
    match slot {
        1 => Some("A"),
        2 => Some("B"),
        _ => None,
    }
}

/// IDENTIFY tag 10 values that hold a flash or a protocol back: 1 trial boot (the next start could
/// pick the other slot; a trial runs no protocol) and 3 installer. 2 (rolled back) stays until the
/// next `UPDATE_ACTIVATE`, with the running slot active and confirmed: no block (fw-m2's review).
pub fn update_state_blocks(state: u8) -> bool {
    !matches!(state, 0 | 2)
}

/// The note for update state 2.
pub const ROLLED_BACK_NOTE: &str = "update state 2 (rolled back): the last update was rolled back; the running slot is active and confirmed, and the state stays until the next UPDATE_ACTIVATE";

/// The `t_settle` of a stored P-RF-2 entry's bytes (u32 µs, big-endian, Table P-4).
pub fn rf2_settle_us(bytes: &[u8]) -> Option<u32> {
    bytes.get(..4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
}

/// The first line of the file `--flash-before` writes and `--flash-after` reads.
pub const FLASH_HEAD: &str = "g7250ctl preflight --flash-before (checklist 4.5)";

/// What `--flash-before` saw: the radio and its running slot (checklist 4.5 (a1), spec 72d7ef6).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flash {
    pub mac: [u8; 6],
    pub running_slot: u8,
}

impl Flash {
    pub fn to_text(&self) -> String {
        let mac: String = self.mac.iter().map(|b| format!("{b:02x}")).collect();
        format!("{FLASH_HEAD}\nmac {mac}\nrunning_slot {}\n", self.running_slot)
    }

    pub fn from_text(text: &str) -> Result<Flash, String> {
        let mut lines = text.lines();
        if lines.next() != Some(FLASH_HEAD) {
            return Err(format!("not a file of --flash-before (its first line is not {FLASH_HEAD:?})"));
        }
        let (mut mac, mut slot) = (None, None);
        for l in lines {
            match l.split_once(' ') {
                Some(("mac", v)) if v.len() == 12 => {
                    let b: Result<Vec<u8>, _> = (0..6).map(|i| u8::from_str_radix(&v[2 * i..2 * i + 2], 16)).collect();
                    mac = b.ok().and_then(|b| <[u8; 6]>::try_from(b).ok());
                }
                Some(("running_slot", v)) => slot = v.parse::<u8>().ok().filter(|s| slot_name(*s).is_some()),
                _ => {}
            }
        }
        match (mac, slot) {
            (Some(mac), Some(running_slot)) => Ok(Flash { mac, running_slot }),
            _ => Err("its mac or running_slot line is missing or not valid".into()),
        }
    }
}

/// Why the measurement build may not be flashed now (checklist 4.5 (a1) item 1): the running slot
/// must be named, no trial pending (IDENTIFY tag 10 normal) and no staging open (UPDATE_STATUS
/// idle; `None`: not answered). With a trial pending, the next start could pick the other slot.
pub fn before_flash(running_slot: u8, update_state: u8, update_status: Option<u8>) -> Vec<String> {
    let mut b = Vec::new();
    if slot_name(running_slot).is_none() {
        b.push(format!("IDENTIFY tag 23 is {running_slot}: the radio names no running slot (1 A, 2 B), so no slot range can be chosen"));
    }
    if update_state_blocks(update_state) {
        b.push(format!("update state {update_state} (IDENTIFY tag 10; 1 trial boot, 3 installer): the next start could pick the other slot. Confirm or roll back the trial, restart, and run this again"));
    }
    match update_status {
        None => b.push("UPDATE_STATUS not answered: no staging open cannot be shown".into()),
        Some(0) => {}
        Some(s) => b.push(format!("UPDATE_STATUS state {s} (1 receiving, 2 verified, 3-4 installer), not idle: a staging is open. End it (`g7250ctl abort`) first")),
    }
    b
}

/// Why the flash did not give the measurement build in the same slot (checklist 4.5 (a1) item 3).
/// `start` is fw's start lines since the last start (`None`: the log was not read); `beta` P2
/// discovery byte 23 (`None`: no reply). A measurement build shows both (0105 addendum, ON8ST
/// 2026-12-07; spec 9742786a).
pub fn after_flash(before: &Flash, mac: [u8; 6], running_slot: u8, update_state: u8, start: Option<&StartLines>, beta: Option<u8>) -> Vec<String> {
    let mut b = Vec::new();
    let name = |s: u8| slot_name(s).map_or_else(|| format!("{s} (none)"), String::from);
    if mac != before.mac {
        b.push("another radio than --flash-before read (its MAC differs)".into());
    }
    if running_slot != before.running_slot {
        b.push(format!("running slot {}, before the flash {}: the image written is not the one that runs. Do not key; flash that slot's release image back (4.5 item 4)", name(running_slot), name(before.running_slot)));
    }
    if update_state_blocks(update_state) {
        b.push(format!("update state {update_state} (IDENTIFY tag 10; 1 trial boot, 3 installer): a measurement build is never a trial"));
    }
    match start {
        None => b.push("the log (READ_LOG) could not be read: fw's \"measurement build:\" start lines cannot be shown".into()),
        Some(l) if !l.measurement() => b.push("the log holds no \"measurement build:\" start lines since the last start: not a measurement build (a release never logs them)".into()),
        Some(_) => {}
    }
    match beta {
        None => b.push("P2 discovery not answered: byte 23 (non-zero in a measurement build, 0105) cannot be shown".into()),
        Some(0) => b.push("P2 discovery byte 23 is 0: not a measurement build (0105 addendum)".into()),
        Some(_) => {}
    }
    b
}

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
    /// Step 3b's file, if the operator named one (`--rf-path`); not read from the radio.
    pub rf_path: Option<RfPath>,
    /// fw's start lines since the last start; `None` when the log was not read.
    pub start: Option<StartLines>,
    /// A P-RF-2 in the stored set: its `t_settle`, µs (the first 4 bytes, Table P-4).
    pub stored_rf2_settle_us: Option<u32>,
    /// The log's latch entries; `None` when the log was not read.
    pub latch_log: Option<LatchLog>,
    /// The operator's word that DC power was removed since step 5 (`--dc-removed`).
    pub dc_removed: bool,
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
    pub notes: Vec<String>,
}

/// The common blockers of a P2 session: another owner, an update in progress, a fault.
fn session(f: &Facts) -> Vec<String> {
    let mut b = Vec::new();
    if let Some(o) = &f.owner {
        b.push(format!("a P2 session runs (owner {o}); end it first"));
    }
    if update_state_blocks(f.update_state) {
        b.push(format!("update state {} (1 trial boot, 3 installer): finish or roll back the update first", f.update_state));
    }
    if f.safety_state.is_some_and(|s| s != 0) || f.fault_code.is_some_and(|c| c != 0) {
        b.push(format!("a fault (SAFETY_STATE {}, FAULT_CODE {})", f.safety_state.unwrap_or(0), f.fault_code.unwrap_or(0)));
    }
    b
}

/// Why step 3b's gate is still closed (0123; RUNBOOK "Step 3b gates every keyed step").
fn waits_on_3b(f: &Facts) -> Option<String> {
    match &f.rf_path {
        None => Some("waits on step 3b (0.7, 0123): the unkeyed RF-path checks, then fw's measurement build with their values, flashed. The radio cannot show this: once that build runs, give 3b's P-RF-path file with --rf-path FILE".into()),
        Some(r) if !r.problems.is_empty() => Some(format!("waits on step 3b (0.7): --rf-path {}: {}", r.file, r.problems.join("; "))),
        Some(r) if r.chain_a_bit.len() != f.bands.len() => Some(format!("waits on step 3b (0.7): --rf-path {} has {} filter bit(s), the record {} tx_band entries: not this radio's bands", r.file, r.chain_a_bit.len(), f.bands.len())),
        Some(r) => runs_3b(r, f.start.as_ref()).map(|why| format!("waits on step 3b (0.7): {why}")),
    }
}

/// Why fw's start lines do not show that the build runs the file's values (`None`: they do).
fn runs_3b(r: &RfPath, start: Option<&StartLines>) -> Option<String> {
    let ((rf2, rf3), bits) = r.expected();
    let Some(l) = start else {
        return Some("the log could not be read, so fw's \"measurement build:\" start lines cannot show that the build runs 3b's values".into());
    };
    let (Some((a, b)), Some(c)) = (&l.rf, &l.bits) else {
        return Some(if l.start_seen {
            "the log holds no \"measurement build:\" start lines since the last start: the radio does not run a measurement build with 3b's values (fw's build with them, flashed, then preflight again)".into()
        } else {
            "the log holds no start entry and no \"measurement build:\" start lines: the ring (about 80 entries) may have wrapped past the last start. Restart the radio and preflight again".into()
        });
    };
    let mut d = Vec::new();
    if (a, b) != (&rf2, &rf3) {
        d.push(format!("the build logs P-RF-2 {a} P-RF-3 {b}, {} has P-RF-2 {rf2} P-RF-3 {rf3}", r.file));
    }
    if *c != bits {
        d.push(format!("the build logs chain A bits {c}, {} has {bits}", r.file));
    }
    (!d.is_empty()).then(|| format!("{}: the build on the radio does not carry 3b's values", d.join("; ")))
}

/// Step 5 (the ATU latches) is known: in the 3b file or in the log.
fn step5(f: &Facts) -> bool {
    f.rf_path.as_ref().is_some_and(|r| r.step5) || f.latch_log.as_ref().is_some_and(|l| l.any)
}

/// Why the power-off rule of 0127 item 4 still holds a key back.
fn waits_on_power_off(f: &Facts) -> Option<String> {
    let step5 = step5(f);
    match &f.latch_log {
        Some(LatchLog { since_power_on: Some(e), .. }) => Some(format!("waits on the power-off rule (0127): the log shows the ATU latches written since the last power-on start ({e}); remove DC power, then preflight again")),
        None if step5 => Some("waits on the power-off rule (0127): step 5 wrote the ATU latches, and the log could not be read".into()),
        _ if step5 && !f.dc_removed => Some("waits on the power-off rule (0127): step 5 wrote the ATU latches, and no register can prove the power was removed. Once DC power was removed since step 5, give --dc-removed".into()),
        _ => None,
    }
}

fn keyed(f: &Facts) -> Vec<String> {
    let mut b = session(f);
    b.extend(waits_on_3b(f));
    b.extend(waits_on_power_off(f));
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
    // tx bit 4 = 0: a key needs the measurement flag of a measurement build (0105). Whether this
    // is one, only an authenticated request shows (`measure flag`), so it is a note, not a block.
    let flag_note = "record tx bit 4 is 0: each key needs the measurement flag of a measurement build (0105); a release answers measure flag with 16";
    let gate_open = waits_on_3b(f).is_none();
    let not_keyable: Vec<String> = f.rf_path.iter().flat_map(|r| r.chain_a_bit.iter().enumerate().filter(|(_, b)| b.is_none()).map(|(i, _)| i.to_string())).collect();
    let keyed_notes = |n: Vec<&'static str>| {
        let mut n: Vec<String> = n.into_iter().map(String::from).collect();
        if gate_open && !not_keyable.is_empty() {
            n.insert(0, format!("tx_band {} not keyable (step 3b confirmed no filter bit): leave out of every --freq", not_keyable.join(", ")));
        }
        if !f.tx_calibrated {
            n.insert(0, flag_note.into());
        }
        if f.dc_removed && step5(f) && waits_on_power_off(f).is_none() {
            n.push("--dc-removed: DC power was removed since step 5, on the operator's word (0127)".into());
        }
        if let Some(t) = f.stored_rf2_settle_us {
            n.push(format!("the stored set's P-RF-2 is in force: t_settle {t} µs, not the built-in pair the start lines show (0123 point 2; fw 08d43d6)"));
        }
        n
    };
    let mut rf = session(f);
    if !f.secret_set {
        rf.push("no secret set: RF_PATH_TEST is authenticated".into());
    }
    let mut rf_notes = vec!["needs a measurement build with its flag cleared (RF_PATH_TEST 0x0071, 0125: a release answers 16, the flag set 48); the radio does not say which build this is".to_string()];
    if let Some(r) = f.rf_path.as_ref().filter(|_| gate_open) {
        rf_notes.insert(0, format!("done: --rf-path {} passes, and fw's start lines show its P-RF-2, P-RF-3 and chain A bits in the build on the radio", r.file));
    }
    let strs = |v: Vec<&'static str>| v.into_iter().map(String::from).collect::<Vec<_>>();
    vec![
        p(
            "1.2",
            "P-RX-2 confirmation (T-B6-28)",
            "measure rx, then measure rx1-file",
            rx,
            strs(vec![
                "needs the prx2-candidate test build (a product build answers the candidate with 48); the radio does not say which build this is",
                "DDC0 also needs the FPGA bus permit, which no register shows: measure rx stops at once if the candidate does not bring DDC0",
                "the capture of 1.1 comes first, on the factory firmware",
            ]),
        ),
        p("4a", "receive levels per rate (P-SEN-5, provisional)", "measure rxlevel", level, vec![]),
        p("2.2", "P-SEN-1 supply constant (no RF)", "measure supply", supply, strs(vec!["N comes from the HIS (HIS-11), not from the radio"])),
        p("0.7", "RF-path checks, unkeyed (step 3b; gates every keyed step)", "measure rfpath --step filter, settle, atu, send, then record; fw builds the values in", rf, rf_notes),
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
        p(
            "5",
            "P-PWR-2 limit values (board)",
            "measure pwr --key --measurement --section 5, the readings typed into the rows, then measure pwr2-file",
            keyed(f),
            keyed_notes(vec!["a board value (0094 (b)): Table P-3's bytes go into Table P-1 by a spec change", "T1-T4 wait on P-SEN-6 (O4): until it is set, 5-temp stays open"]),
        ),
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
            rf_path: Some(RfPath { file: "3b.json".into(), chain_a_bit: vec![Some(1)], ..Default::default() }),
            start: Some(lines("none", "none", "1")),
            latch_log: Some(LatchLog::default()),
            ..Default::default()
        }
    }

    fn lines(rf2: &str, rf3: &str, bits: &str) -> StartLines {
        StartLines { rf: Some((rf2.into(), rf3.into())), bits: Some(bits.into()), start_seen: true }
    }

    const KEYED: [&str; 6] = ["6.1", "2.3-2.5", "6.2", "3", "4", "5"];

    #[test]
    fn every_keyed_step_waits_on_3b() {
        // No --rf-path: the radio cannot show that the 0.7 values run in its build.
        let f = Facts { rf_path: None, ..ready() };
        for s in KEYED {
            assert!(by(&f, s).blocked.iter().any(|b| b.starts_with("waits on step 3b (0.7, 0123)") && b.contains("--rf-path FILE")), "{s}: {:?}", by(&f, s).blocked);
        }
        // The unkeyed steps and 0.7 itself do not wait on it.
        for s in ["1.2", "4a", "2.2", "0.7"] {
            assert!(!by(&f, s).blocked.iter().any(|b| b.contains("step 3b")), "{s}");
        }
        assert!(by(&f, "0.7").blocked.is_empty() && by(&f, "0.7").notes[0].contains("flag cleared (RF_PATH_TEST 0x0071"));
        // 0.7 comes after 2.2 and before the first keyed step, as in the RUNBOOK.
        let order: Vec<_> = protocols(&f).iter().map(|p| p.section).collect();
        assert_eq!(&order[..5], ["1.2", "4a", "2.2", "0.7", "6.1"]);
        let t = text(&f);
        assert!(t.lines().any(|l| l.starts_with("  2.3-2.5 ") && l.ends_with("not now")), "{t}");
        // A file that does not pass, or that has another radio's bands, keeps the gate shut.
        let bad = Facts { rf_path: Some(RfPath { file: "x.json".into(), problems: vec!["its verdict is not pass".into()], ..Default::default() }), ..ready() };
        assert!(by(&bad, "6.2").blocked.iter().any(|b| b == "waits on step 3b (0.7): --rf-path x.json: its verdict is not pass"));
        let other = Facts { rf_path: Some(RfPath { file: "y.json".into(), chain_a_bit: vec![Some(1), Some(2)], ..Default::default() }), ..ready() };
        assert!(by(&other, "4").blocked.iter().any(|b| b.contains("2 filter bit(s), the record 1 tx_band entries")));
        // No secret: 0.7 cannot run (authenticated).
        assert!(by(&Facts { secret_set: false, ..ready() }, "0.7").blocked.iter().any(|b| b.contains("RF_PATH_TEST is authenticated")));
    }

    #[test]
    fn a_passing_3b_file_opens_the_gate_and_names_unkeyable_bands() {
        let two = vec![Band { start_hz: 7_000_000, stop_hz: 7_200_000, max_mw: 100_000 }, Band { start_hz: 50_000_000, stop_hz: 52_000_000, max_mw: 100_000 }];
        let f = Facts { bands: two, rf_path: Some(RfPath { file: "3b.json".into(), chain_a_bit: vec![Some(1), None], ..Default::default() }), start: Some(lines("none", "none", "1-")), ..ready() };
        for s in ["6.1", "2.3-2.5", "6.2", "3", "4"] {
            assert!(by(&f, s).blocked.is_empty(), "{s}: {:?}", by(&f, s).blocked);
            assert!(by(&f, s).notes[0].starts_with("tx_band 1 not keyable"), "{s}: {:?}", by(&f, s).notes);
        }
        assert!(by(&f, "0.7").notes[0].starts_with("done: --rf-path 3b.json passes"));
    }

    #[test]
    fn fw_s_start_lines_must_show_the_3b_file_s_values() {
        let file = RfPath { file: "3b.json".into(), chain_a_bit: vec![Some(0), None, Some(6)], encoded: Some(("00002af800".into(), "0100000000000156c6".into())), ..Default::default() };
        assert_eq!(file.expected(), (("00002af800".to_string(), "0100000000000156c6".to_string()), "0-6".to_string()));
        let bands = vec![Band { start_hz: 1, stop_hz: 2, max_mw: 1000 }; 3];
        let f = |start: Option<StartLines>| Facts { bands: bands.clone(), rf_path: Some(file.clone()), start, ..ready() };
        let wait = |f: &Facts| by(f, "6.2").blocked.into_iter().find(|b| b.starts_with("waits on step 3b"));
        // The build logs the file's values: the gate opens, and 0.7 says so.
        let ok = f(Some(lines("00002af800", "0100000000000156c6", "0-6")));
        assert_eq!(wait(&ok), None);
        assert!(by(&ok, "0.7").notes[0].contains("fw's start lines show its P-RF-2, P-RF-3 and chain A bits"));
        // Other values, other bits, no lines (a release, or a build before 3b), the log not read.
        assert!(wait(&f(Some(lines("00001a3600", "0100000000000156c6", "0-6")))).unwrap().contains("the build logs P-RF-2 00001a3600 P-RF-3 0100000000000156c6, 3b.json has P-RF-2 00002af800"));
        assert!(wait(&f(Some(lines("00002af800", "0100000000000156c6", "0--")))).unwrap().contains("chain A bits 0--, 3b.json has 0-6"));
        assert!(wait(&f(Some(StartLines { start_seen: true, ..Default::default() }))).unwrap().contains("no \"measurement build:\" start lines since the last start"));
        assert!(wait(&f(None)).unwrap().contains("the log could not be read"));
        // The file's encoded object is read, in lower case.
        let r = RfPath::from_text("a.json", r#"{"parameter": "P-RF-path", "encoded": {"P-RF-2": "00002AF800", "P-RF-3": "0100000000000156c6"}}"#);
        assert_eq!(r.encoded, Some(("00002af800".into(), "0100000000000156c6".into())));
    }

    #[test]
    fn fw_m2_s_review_rolled_back_log_wrap_stored_p_rf_2() {
        // 2 (rolled back) stays until the next UPDATE_ACTIVATE: no block; 1 and 3 block.
        assert!(!update_state_blocks(0) && !update_state_blocks(2) && update_state_blocks(1) && update_state_blocks(3));
        assert!(before_flash(2, 2, Some(0)).is_empty());
        let f = Flash { mac: [2, 0, 0, 0, 0, 0xaa], running_slot: 2 };
        assert!(after_flash(&f, f.mac, 2, 2, Some(&lines("none", "none", "1")), Some(1)).is_empty());
        assert!(by(&Facts { update_state: 2, ..ready() }, "6.2").blocked.is_empty());
        assert!(by(&Facts { update_state: 3, ..ready() }, "6.2").blocked.iter().any(|b| b.contains("update state 3")));
        // A log with no start entry and no lines: the ring may have wrapped.
        let wrapped = Facts { start: Some(StartLines::default()), ..ready() };
        assert!(by(&wrapped, "6.2").blocked.iter().any(|b| b.contains("may have wrapped") && b.contains("Restart the radio")), "{:?}", by(&wrapped, "6.2").blocked);
        let started = Facts { start: Some(StartLines { start_seen: true, ..Default::default() }), ..ready() };
        assert!(by(&started, "6.2").blocked.iter().any(|b| b.contains("since the last start")));
        // A stored P-RF-2: its t_settle is named on the keyed protocols.
        assert_eq!(rf2_settle_us(&[0, 0, 0x2A, 0xF8, 0]), Some(11_000));
        let held = Facts { stored_rf2_settle_us: Some(11_000), ..ready() };
        assert!(by(&held, "6.2").notes.iter().any(|n| n.contains("P-RF-2 is in force: t_settle 11000 µs")));
        assert!(!by(&ready(), "6.2").notes.iter().any(|n| n.contains("in force: t_settle")));
    }

    #[test]
    fn the_log_s_latch_entries() {
        let e = |v: &[&str]| v.iter().enumerate().map(|(i, t)| (i as u32, t.to_string())).collect::<Vec<_>>();
        let w = "rf-path test latches 0x10 0x00 0x00";
        // Written, then a power-on start: clean, but step 5 is known.
        let l = latch_log(&e(&["start after power-on: log kept", w, "start after power-on: log kept"]));
        assert_eq!(l, LatchLog { since_power_on: None, any: true });
        // A brown-out does not count as power-on (c54361ab).
        let l = latch_log(&e(&["start after power-on: log kept", w, "start after brown-out: log kept"]));
        assert_eq!(l.since_power_on.as_deref(), Some(format!("seq 1: {w}").as_str()));
        // No power-on start in the log at all: a latch entry counts.
        assert!(latch_log(&e(&[w, "start after watchdog: log kept"])).since_power_on.is_some());
        // The 2-byte form logs only its first line (f9a9650a).
        assert_eq!(latch_log(&e(&["rf-path test: frame 0x02 tr 0 source 192.168.1.10:50000"])), LatchLog::default());
        let two = latch_log(&e(&["start after power-on: log kept", "rf-path test: frame 0x00 tr 0 source 192.168.1.10:50000", w]));
        assert_eq!(two.since_power_on.as_deref(), Some(format!("seq 2: {w}").as_str()));
    }

    #[test]
    fn the_power_off_rule_of_0127() {
        let w = || Some(LatchLog { since_power_on: Some("seq 4: rf-path test latches 0x01 0x00 0x00".into()), any: true });
        // A latch write since the last power-on: every keyed step waits, --dc-removed or not.
        for dc in [false, true] {
            let f = Facts { latch_log: w(), dc_removed: dc, ..ready() };
            for s in KEYED {
                assert!(by(&f, s).blocked.iter().any(|b| b.contains("since the last power-on start (seq 4:") && b.contains("remove DC power")), "{s}: {:?}", by(&f, s).blocked);
            }
            assert!(by(&f, "1.2").blocked.is_empty() && by(&f, "0.7").blocked.is_empty(), "unkeyed steps do not wait");
        }
        // Step 5 known from the log or the 3b file, the log clean: the operator's word is the rule.
        let clean = Some(LatchLog { since_power_on: None, any: true });
        let f = Facts { latch_log: clean.clone(), ..ready() };
        assert!(by(&f, "6.2").blocked.iter().any(|b| b.contains("give --dc-removed")), "{:?}", by(&f, "6.2").blocked);
        let file = Some(RfPath { file: "3b.json".into(), chain_a_bit: vec![Some(1)], step5: true, ..Default::default() });
        assert!(by(&Facts { rf_path: file.clone(), ..ready() }, "6.2").blocked.iter().any(|b| b.contains("give --dc-removed")));
        let ok = Facts { rf_path: file.clone(), dc_removed: true, ..ready() };
        assert!(by(&ok, "6.2").blocked.is_empty() && by(&ok, "6.2").notes.iter().any(|n| n.contains("on the operator's word")), "{:?}", by(&ok, "6.2"));
        // The log not read, step 5 known: waits.
        assert!(by(&Facts { rf_path: file, latch_log: None, dc_removed: true, ..ready() }, "4").blocked.iter().any(|b| b.contains("the log could not be read")));
        // No step 5 anywhere: no rule, no note.
        assert!(by(&Facts { dc_removed: true, ..ready() }, "6.2").notes.iter().all(|n| !n.contains("--dc-removed")));
    }

    #[test]
    fn the_3b_file_is_read_and_checked() {
        let r = RfPath::from_text("dir/a.json", "{");
        assert!(r.problems[0].starts_with("not JSON"), "{r:?}");
        let r = RfPath::from_text("a.json", r#"{"parameter": "P-SEN-1"}"#);
        assert_eq!(r.problems, ["parameter \"P-SEN-1\", not P-RF-path"]);
        let r = RfPath::from_text("a.json", r#"{"parameter": "P-RF-path", "value": {"chain_a_bit": [1, null]}}"#);
        assert!(r.problems[0].starts_with("measure check finds") && r.chain_a_bit == [Some(1), None], "{r:?}");
        assert!(!r.step5);
        let r = RfPath::from_text("a.json", r#"{"parameter": "P-RF-path", "readings": [{"check": "0.7-4", "latch": "PD13"}]}"#);
        assert!(r.step5, "{r:?}");
    }

    #[test]
    fn the_flash_checks_of_checklist_4_5() {
        let f = Flash { mac: [2, 0, 0, 0, 0, 0xaa], running_slot: 2 };
        assert_eq!(Flash::from_text(&f.to_text()), Ok(f));
        assert!(f.to_text().contains("mac 0200000000aa\nrunning_slot 2\n"));
        assert!(Flash::from_text("x\n").unwrap_err().starts_with("not a file of --flash-before"));
        assert!(Flash::from_text(&format!("{FLASH_HEAD}\nmac 0200000000aa\nrunning_slot 3\n")).is_err());
        // Before: slot named, no trial, no staging.
        assert!(before_flash(1, 0, Some(0)).is_empty());
        let b = before_flash(0, 1, Some(2));
        assert!(b[0].contains("tag 23 is 0") && b[1].contains("update state 1") && b[2].contains("UPDATE_STATUS state 2"), "{b:?}");
        assert!(before_flash(2, 0, None)[0].contains("not answered"));
        // After: same radio, same slot, a measurement build (its start lines).
        let m = StartLines { rf: Some(("none".into(), "none".into())), bits: Some("-".into()), start_seen: true };
        assert!(after_flash(&f, f.mac, 2, 0, Some(&m), Some(1)).is_empty());
        let a = after_flash(&f, [2, 0, 0, 0, 0, 0xbb], 1, 1, Some(&StartLines::default()), Some(0));
        assert!(a[0].contains("MAC differs") && a[1].contains("running slot A, before the flash B") && a[2].contains("never a trial") && a[3].contains("not a measurement build") && a[4].contains("byte 23 is 0"), "{a:?}");
        assert!(after_flash(&f, f.mac, 2, 0, None, Some(1))[0].contains("could not be read"));
        assert!(after_flash(&f, f.mac, 2, 0, Some(&m), None)[0].contains("byte 23 (non-zero in a measurement build, 0105) cannot be shown"));
    }

    #[test]
    fn fw_s_start_lines_since_the_last_start() {
        let e = |v: &[&str]| v.iter().enumerate().map(|(i, t)| (i as u32, t.to_string())).collect::<Vec<_>>();
        let rf = "measurement build: P-RF-2 00002af800 P-RF-3 0100000000000156c6";
        let bits = "measurement build: chain A bits 0--6------";
        let l = start_lines(&e(&["start after power-on: log kept", rf, bits]));
        assert_eq!(l.rf, Some(("00002af800".into(), "0100000000000156c6".into())));
        assert_eq!(l.bits.as_deref(), Some("0--6------"));
        assert!(l.measurement());
        // Lines of an earlier start do not count: a release since logs none.
        assert!(!start_lines(&e(&[rf, bits, "start after reset: log kept"])).measurement());
        // No start entry in the log: the whole log counts.
        assert!(start_lines(&e(&[rf, bits])).measurement());
        assert_eq!(start_line_texts(&e(&[rf, "start after reset: log kept", "x", bits])), [bits]);
        assert_eq!(start_lines(&e(&["start after power-on: log kept", "measurement build: P-RF-2 none P-RF-3 none"])).rf, Some(("none".into(), "none".into())));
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
        // 0098, 0105 and 0112 are accepted, and spec fixed 5's readings (a4bceb42): protocols 3,
        // 4, 6.1 and 5 have their commands and notes.
        for s in ["3", "4", "6.1", "5"] {
            assert!(by(&f, s).blocked.is_empty(), "{s}: {:?}", by(&f, s).blocked);
        }
        assert!(by(&f, "3").notes.iter().any(|n| n.contains("GET_SENSORS_RAW (0098)")));
        assert!(by(&f, "3").command.contains("sen2-file") && by(&f, "4").command.contains("sen3-file"));
        assert!(by(&f, "4").notes.iter().any(|n| n.contains("4-a stays open until P-RF-3")));
        assert!(by(&f, "6.1").notes.iter().any(|n| n.contains("0112")));
        assert!(by(&f, "5").command.contains("pwr2-file") && by(&f, "5").notes.iter().any(|n| n.contains("0094 (b)")));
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
