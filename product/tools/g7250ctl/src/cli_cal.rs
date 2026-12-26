// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl calibration status|save|restore|add`: the calibration set as a stored result with
//! a way back (A1.12; CALIBRATION.md). Every change saves the set first.

use std::fs::OpenOptions;
use std::io::Write;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};

use clap::Args;
use g7250ctl::calset::{self, backup_text, hex};
use g7250ctl::reads::{self, Calibration};
use g7250ctl::render::Json;
use g7250ctl::secret::Secret;
use g7250ctl::transport::{Client, Policy};
use g7250ctl::{exit, writes};

use crate::cli_write::SecretArg;
use crate::{fail, open, Outcome};

#[derive(Args)]
pub struct SaveArgs {
    /// Radio address, `host` or `host:port` (port 7251 by default).
    pub addr: String,
    /// File to write the set to; it must not exist.
    #[arg(long, value_name = "FILE")]
    pub out: PathBuf,
}

#[derive(Args)]
pub struct RestoreArgs {
    /// Radio address, `host` or `host:port` (port 7251 by default).
    pub addr: String,
    #[command(flatten)]
    pub secret: SecretArg,
    /// The saved set to write back (from `calibration save`, `add` or `measure rx`).
    #[arg(long, value_name = "FILE")]
    pub from: PathBuf,
    /// Where to save the set in force before it is replaced; must not exist.
    #[arg(long, value_name = "FILE")]
    pub backup: PathBuf,
}

#[derive(Args)]
pub struct AddArgs {
    /// Radio address, `host` or `host:port` (port 7251 by default).
    pub addr: String,
    #[command(flatten)]
    pub secret: SecretArg,
    /// The entry to set, ID=HEX (Table P-1 id; value as its encoding). The other entries stay.
    #[arg(long, value_name = "ID=HEX", value_parser = g7250ctl::args::parse_entry)]
    pub entry: (String, Vec<u8>),
    /// Where the value comes from (ASCII, at most 255 characters); becomes the set's source.
    #[arg(long)]
    pub source: String,
    /// Where to save the set in force before the change; must not exist.
    #[arg(long, value_name = "FILE")]
    pub backup: PathBuf,
}

fn write_new(path: &Path, text: &str) -> Result<(), (u8, String)> {
    let mut f = OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| (exit::USAGE, format!("{}: {e}", path.display())))?;
    f.write_all(text.as_bytes()).and_then(|_| f.sync_all()).map_err(|e| (exit::ERROR, format!("{}: {e}", path.display())))
}

/// Read the set and save it to `path` (which must not exist).
fn save(c: &mut Client, to: SocketAddr, path: &Path) -> Result<Calibration, (u8, String)> {
    let set = reads::get_calibration(c, to).map_err(fail)?;
    write_new(path, &backup_text(&to.to_string(), &set))?;
    Ok(set)
}

/// Write a saved set back and check it by its id (a set and its id come from its content,
/// A1.12, Table M-1).
pub fn restore(c: &mut Client, to: SocketAddr, secret: &Secret, old: &Calibration) -> Result<(), (u8, String)> {
    if old.is_none() {
        return writes::clear_calibration(c, to, secret).map_err(fail);
    }
    let (id, _) = writes::set_calibration(c, to, secret, old.date, &old.source, &old.entries).map_err(fail)?;
    if id != old.id {
        return Err((exit::NOT_CONFIRMED, format!("the restored set has id {}, the saved one {}", hex(&id), hex(&old.id))));
    }
    Ok(())
}

fn freeze_lines(set: &Calibration) -> (Vec<&'static str>, Vec<&'static str>) {
    calset::freeze_status(&set.entries)
}

pub fn status(json: bool, policy: Policy, addr: &str) -> Outcome {
    let (mut c, to) = open(policy, addr)?;
    let set = reads::get_calibration(&mut c, to).map_err(fail)?;
    let (have, missing) = freeze_lines(&set);
    if json {
        let list = |v: &[&str]| Json::array(v.iter().map(|p| format!("\"{p}\"")));
        println!("{}", Json::obj().s("id", &hex(&set.id)).raw("date", set.date).s("source", &set.source).raw("entries", set.entries.len()).raw("freeze_rule_set", list(&have)).raw("freeze_rule_missing", list(&missing)).end());
        return Ok(exit::OK);
    }
    if set.is_none() {
        println!("no calibration set");
    } else {
        println!("set id      {}\nsource      {}\nentries     {}", hex(&set.id), set.source, set.entries.iter().map(|e| e.0.as_str()).collect::<Vec<_>>().join(" "));
    }
    println!("freeze rule {} of {} parameters set (Annex P)", have.len(), have.len() + missing.len());
    if !missing.is_empty() {
        println!("missing     {}", missing.join(" "));
    }
    println!("TX stays locked until every one is set and the radio accepts them: `g7250ctl info` shows \"TX calibrated\" (A1.12 item 3)");
    Ok(exit::OK)
}

pub fn save_cmd(json: bool, policy: Policy, a: &SaveArgs) -> Outcome {
    let (mut c, to) = open(policy, &a.addr)?;
    let set = save(&mut c, to, &a.out)?;
    if json {
        println!("{}", Json::obj().s("id", &hex(&set.id)).s("file", &a.out.display().to_string()).end());
    } else {
        println!("calibration set {} saved to {}", hex(&set.id), a.out.display());
    }
    Ok(exit::OK)
}

pub fn restore_cmd(json: bool, policy: Policy, a: &RestoreArgs) -> Outcome {
    let text = std::fs::read_to_string(&a.from).map_err(|e| (exit::USAGE, format!("{}: {e}", a.from.display())))?;
    let old = calset::parse_backup(&text).map_err(|e| (exit::USAGE, format!("{}: {e}", a.from.display())))?;
    let s = a.secret.load()?;
    let (mut c, to) = open(policy, &a.addr)?;
    let now = save(&mut c, to, &a.backup)?;
    if now.id == old.id {
        println!("the set in force is already the saved one ({}); nothing written", hex(&old.id));
        return Ok(exit::OK);
    }
    restore(&mut c, to, &s, &old)?;
    if json {
        println!("{}", Json::obj().s("id", &hex(&old.id)).s("replaced", &hex(&now.id)).end());
    } else {
        println!("calibration set {} restored (the set it replaced is saved in {})", hex(&old.id), a.backup.display());
    }
    Ok(exit::OK)
}

pub fn add_cmd(json: bool, policy: Policy, a: &AddArgs) -> Outcome {
    if a.source.len() > 255 || !a.source.is_ascii() {
        return Err((exit::USAGE, "--source is at most 255 ASCII characters".into()));
    }
    let s = a.secret.load()?;
    let (mut c, to) = open(policy, &a.addr)?;
    let old = save(&mut c, to, &a.backup)?;
    let entries = calset::merge(&old.entries, &a.entry.0, &a.entry.1);
    let date = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as u32).unwrap_or(0);
    let (id, tx) = writes::set_calibration(&mut c, to, &s, date, &a.source, &entries).map_err(|f| {
        let (code, text) = fail(f);
        (code, format!("{text}; nothing changed, the set in force is saved in {}", a.backup.display()))
    })?;
    let (have, missing) = calset::freeze_status(&entries);
    if json {
        println!("{}", Json::obj().s("id", &hex(&id)).raw("tx_calibrated", tx).raw("freeze_rule_set", have.len()).raw("freeze_rule_missing", missing.len()).end());
    } else {
        println!("calibration set {} stored with {}; TX calibrated: {}", hex(&id), a.entry.0, if tx { "yes" } else { "no" });
        if let Some(n) = calset::effect_note(&a.entry.0) {
            println!("{n}");
        }
        println!("freeze rule {} of {} set; the way back: g7250ctl calibration restore {} --from {} ...", have.len(), have.len() + missing.len(), a.addr, a.backup.display());
    }
    Ok(exit::OK)
}
