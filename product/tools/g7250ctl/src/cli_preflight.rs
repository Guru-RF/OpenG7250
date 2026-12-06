// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `g7250ctl preflight HOST`: before a radio day, read only. The radio's identity and build
//! (IDENTIFY, P2 discovery), the record's tx bits, DDC0 rates, status_fill and TX ranges, the
//! calibration set and its P-SEN-1 filled bits, the session and safety state; then which
//! protocols can start now (g7250ctl::preflight). Asks for no secret and writes nothing.
//! `--rf-path FILE` names step 3b's P-RF-path file, which the keyed protocols wait on (0123).
//! The log (READ_LOG, read only) shows any ATU latch write since the last power-on start, and
//! `--dc-removed` is the operator's word that DC power was removed since step 5 (0127).

use std::path::Path;
use std::time::Duration;

use g7250_proto::mgmt::payload::Identify;
use g7250ctl::measure::{pwr, rate};
use g7250ctl::p2::{regs, session};
use g7250ctl::preflight::{self as pf, Facts, RfPath};
use g7250ctl::transport::{self, Client, Policy};
use g7250ctl::{caps, discover, exit, reads, render};

use crate::cli_p2::Target;
use crate::{fail, Outcome};

pub fn run(policy: Policy, target: &Target, rf_path: Option<&Path>, dc_removed: bool) -> Outcome {
    // The file first: a name that cannot be read is a usage error, before the radio is asked.
    let rf_path = match rf_path {
        Some(p) => Some(RfPath::from_text(&p.display().to_string(), &std::fs::read_to_string(p).map_err(|e| (exit::USAGE, format!("--rf-path {}: {e}", p.display())))?)),
        None => None,
    };
    let radio = target.radio()?;
    let mut c = Client::on_port(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    c.policy = policy;
    let id = reads::identify(&mut c, radio.addr(7251)).map_err(fail)?;
    let i = Identify::decode(&id.payload).expect("checked by reads::identify");
    print!("{}", render::identify_human(&i));
    let mut not_read = Vec::new();
    let cal = match reads::get_calibration(&mut c, radio.addr(7251)) {
        Ok(s) => Some(s),
        Err(e) => {
            not_read.push(format!("calibration set: {e}"));
            None
        }
    };
    // The log, for the latch writes of 0127 (A1.7).
    let mut entries = Vec::new();
    let log_read = reads::read_log(&mut c, radio.addr(7251), 0, &mut |ev| {
        if let reads::LogEvent::Entry(e) = ev {
            entries.push((e.seq, e.text));
        }
    });
    let latch_log = match log_read {
        Ok(_) => Some(pf::latch_log(&entries)),
        Err(e) => {
            not_read.push(format!("log: {e}"));
            None
        }
    };
    drop(c);
    let disc = radio.addr(1024);
    match discover::p2_all_on(policy.local_port, &[disc], disc.port(), Duration::from_secs(1), policy.interval, policy.retransmits) {
        Ok(f) if !f.is_empty() => println!("P2 discovery   {}", render::p2_human(f[0].from, &f[0].reply)),
        Ok(_) => not_read.push("P2 discovery: no reply".into()),
        Err(e) => not_read.push(format!("P2 discovery: {e}")),
    }
    let record = {
        let sock = caps::socket_on(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
        caps::request(&sock, radio.addr(7250), caps::INTERVAL, caps::TRIES, &mut caps::Skipped::default()).map_err(|e| (exit::NO_REPLY, format!("capability record: {e}")))?
    };
    // SAFETY_STATE and FAULT_CODE without a session (B8.4a: read-only, so writing reads them).
    let sock = transport::bind(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    let state = session::read_registers(&sock, target.radio()?, &[regs::SAFETY_STATE, regs::FAULT_CODE], Duration::from_millis(600)).unwrap_or_default();
    if state.is_empty() {
        not_read.push("SAFETY_STATE and FAULT_CODE: no answer".into());
    }
    let tx = record.get(0x20).unwrap_or(0);
    let entries: Vec<String> = cal.as_ref().map(|s| s.entries.iter().map(|e| e.0.clone()).collect()).unwrap_or_default();
    let facts = Facts {
        owner: (i.owner != ([0; 4], 0)).then(|| format!("{}.{}.{}.{}:{}", i.owner.0[0], i.owner.0[1], i.owner.0[2], i.owner.0[3], i.owner.1)),
        update_state: i.update_state,
        secret_set: i.secret_set,
        tx_implemented: tx & 2 != 0,
        tx_calibrated: tx & 16 != 0,
        ddc0_offered: record.get(0x0C).unwrap_or(0) & 1 != 0,
        ddc_rates: rate::offered(record.get(0x10).unwrap_or(0)),
        status_fill: record.get(0xB9),
        bands: pwr::bands(record.registers()),
        sen1_filled: cal.as_ref().and_then(|s| s.entries.iter().find(|e| e.0 == "P-SEN-1")).and_then(|e| e.1.get(2).copied()),
        entries,
        safety_state: state.get(&regs::SAFETY_STATE).copied(),
        fault_code: state.get(&regs::FAULT_CODE).copied(),
        rf_path,
        latch_log,
        dc_removed,
    };
    println!();
    print!("{}", g7250ctl::preflight::text(&facts));
    for n in &not_read {
        println!("NOT READ: {n}");
    }
    if not_read.is_empty() { Ok(exit::OK) } else { Err((exit::NO_REPLY, format!("{} part(s) not read", not_read.len()))) }
}
