// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl preflight HOST`: before a radio day, read only. The radio's identity and build
//! (IDENTIFY, P2 discovery), the record's tx bits, DDC0 rates, status_fill and TX ranges, the
//! calibration set and its P-SEN-1 filled bits, the session and safety state; then which
//! protocols can start now (g7250ctl::preflight). Asks for no secret and writes nothing.
//! `--rf-path FILE` names step 3b's P-RF-path file, which the keyed protocols wait on (0123),
//! until fw's "measurement build:" start lines in the log show its values (fw/v2-m1 0bb3282).
//! The log (READ_LOG, read only) shows any ATU latch write since the last power-on start, and
//! `--dc-removed` is the operator's word that DC power was removed since step 5 (0127).
//! `--flash-before FILE` and `--flash-after FILE` frame the SWD flash of a measurement build
//! (checklist 4.5 (a1), spec 72d7ef6): the running slot, no trial and no staging before; the
//! same radio and slot, discovery byte 23 non-zero and fw's "measurement build:" start lines in
//! the log since the last start, after (0105 addendum). Only `--flash-before` writes, to FILE.

use std::path::{Path, PathBuf};
use std::time::Duration;

use g7250_proto::mgmt::payload::Identify;
use g7250ctl::measure::{pwr, rate};
use g7250ctl::p2::{regs, session};
use g7250ctl::preflight::{self as pf, Facts, RfPath};
use g7250ctl::transport::{self, Client, Policy};
use g7250ctl::{caps, discover, exit, reads, render};

use crate::cli_p2::Target;
use crate::{fail, Outcome};

/// The flash step of checklist 4.5 (a1) this preflight frames, with its file.
pub enum FlashStep {
    Before(PathBuf),
    After(PathBuf),
}

pub fn run(policy: Policy, target: &Target, rf_path: Option<&Path>, dc_removed: bool, flash: Option<FlashStep>) -> Outcome {
    // --flash-after's file, read before the radio is asked, like --rf-path's.
    let before = match &flash {
        Some(FlashStep::After(p)) => {
            let t = std::fs::read_to_string(p).map_err(|e| (exit::USAGE, format!("--flash-after {}: {e}", p.display())))?;
            Some(pf::Flash::from_text(&t).map_err(|e| (exit::USAGE, format!("--flash-after {}: {e}", p.display())))?)
        }
        _ => None,
    };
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
    // Before the flash: no staging open (UPDATE_STATUS, no authentication).
    let update_status = match &flash {
        Some(FlashStep::Before(_)) => g7250ctl::update::update_status(&mut c, radio.addr(7251)).ok().map(|u| u.state),
        _ => None,
    };
    // The log, for the latch writes of 0127 (A1.7).
    let mut entries = Vec::new();
    let log_read = reads::read_log(&mut c, radio.addr(7251), 0, &mut |ev| {
        if let reads::LogEvent::Entry(e) = ev {
            entries.push((e.seq, e.text));
        }
    });
    let start = log_read.is_ok().then(|| pf::start_lines(&entries));
    let latch_log = match log_read {
        Ok(_) => Some(pf::latch_log(&entries)),
        Err(e) => {
            not_read.push(format!("log: {e}"));
            None
        }
    };
    drop(c);
    let disc = radio.addr(1024);
    let mut beta = None;
    match discover::p2_all_on(policy.local_port, &[disc], disc.port(), Duration::from_secs(1), policy.interval, policy.retransmits) {
        Ok(f) if !f.is_empty() => {
            beta = Some(f[0].reply.beta);
            println!("P2 discovery   {}", render::p2_human(f[0].from, &f[0].reply))
        }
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
        start: start.clone(),
        stored_rf2_settle_us: cal.as_ref().and_then(|s| s.entries.iter().find(|e| e.0 == "P-RF-2")).and_then(|e| pf::rf2_settle_us(&e.1)),
        latch_log,
        dc_removed,
    };
    println!();
    print!("{}", g7250ctl::preflight::text(&facts));
    for n in &not_read {
        println!("NOT READ: {n}");
    }
    if let Some(step) = &flash {
        flash_check(step, before.as_ref(), &i, update_status, start.as_ref(), beta)?;
    }
    if not_read.is_empty() { Ok(exit::OK) } else { Err((exit::NO_REPLY, format!("{} part(s) not read", not_read.len()))) }
}

/// Checklist 4.5 (a1) items 1 and 3, after the preflight's own output.
fn flash_check(step: &FlashStep, before: Option<&pf::Flash>, i: &Identify<'_>, update_status: Option<u8>, start: Option<&pf::StartLines>, beta: Option<u8>) -> Result<(), (u8, String)> {
    let slot = |s: u8| pf::slot_name(s).unwrap_or("none");
    println!();
    match step {
        FlashStep::Before(path) => {
            let problems = pf::before_flash(i.running_slot, i.update_state, update_status);
            println!("flash (checklist 4.5, before): running slot {}, update state {}, UPDATE_STATUS {}", slot(i.running_slot), i.update_state, update_status.map_or("not answered".into(), |s| s.to_string()));
            for p in &problems {
                println!("  - {p}");
            }
            if i.update_state == 2 {
                println!("  note: {}", pf::ROLLED_BACK_NOTE);
            }
            if !problems.is_empty() {
                return Err((exit::STATUS, format!("do not flash: {} reason(s) above; nothing written", problems.len())));
            }
            let f = pf::Flash { mac: i.mac, running_slot: i.running_slot };
            std::fs::write(path, f.to_text()).map_err(|e| (exit::ERROR, format!("--flash-before {}: {e}", path.display())))?;
            let l = i.layout;
            let (start, count) = if i.running_slot == 1 { (l[0], l[1]) } else { (l[2], l[3]) };
            println!("  flash slot {} only: its image for that slot, into sectors {}..{} (IDENTIFY tag 25, 128 KiB each), never the store or the boot stage; read it back against SHA256SUMS", slot(i.running_slot), start, u16::from(start) + u16::from(count.max(1)) - 1);
            println!("  then, after the reset: g7250ctl preflight HOST --flash-after {} --rf-path FILE", path.display());
        }
        FlashStep::After(path) => {
            let before = before.expect("read in run");
            let problems = pf::after_flash(before, i.mac, i.running_slot, i.update_state, start, beta);
            println!("flash (checklist 4.5, after): running slot {} (before {}), update state {}, start lines {}, discovery byte 23 {}", slot(i.running_slot), slot(before.running_slot), i.update_state, start.map_or("not read", |l| if l.measurement() { "of a measurement build" } else { "none" }), beta.map_or("not answered".into(), |b| b.to_string()));
            for p in &problems {
                println!("  - {p}");
            }
            if i.update_state == 2 {
                println!("  note: {}", pf::ROLLED_BACK_NOTE);
            }
            if !problems.is_empty() {
                return Err((exit::STATUS, format!("the flash of {} is not confirmed: {} reason(s) above", path.display(), problems.len())));
            }
            println!("  the same slot runs a measurement build (discovery byte 23 and fw's \"measurement build:\" start lines)");
        }
    }
    Ok(())
}
