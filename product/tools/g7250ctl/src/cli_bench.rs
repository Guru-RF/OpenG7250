// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `g7250ctl bench`, part of the `g7250ctl` binary (T-A1-93; see `g7250ctl::bench`).

use std::path::PathBuf;

use clap::Args;

use g7250ctl::bench::{self, Report};
use g7250ctl::secret::Secret;
use g7250ctl::update::PackageFile;
use g7250ctl::exit;

use crate::cli_write::SecretArg;
use crate::{open, Outcome};

#[derive(Args)]
pub struct BenchArgs {
    /// Radio address, `host` or `host:port` (port 7251 by default).
    pub addr: String,
    #[command(flatten)]
    pub secret: SecretArg,
    /// A command of Table A1-2 by name (IDENTIFY, RESTART, RF_PATH_TEST, ...; any case), or
    /// `update` for the update flow.
    #[arg(value_name = "COMMAND")]
    pub command: String,
    /// For `update`: the package file(s); the one for the slot not running is sent.
    #[arg(value_name = "PACKAGE")]
    pub packages: Vec<PathBuf>,
    /// The request payload (Annex M), in hex. Needed for the commands that carry one other than
    /// READ_LOG (from 0), UPDATE_ACTIVATE (permanent 0) and SET_FIRST_SECRET (the secret).
    #[arg(long, value_name = "HEX")]
    pub payload: Option<String>,
    /// CHANGE_SECRET: file with the new secret (64 hex digits); it is sent masked.
    #[arg(long, value_name = "FILE")]
    pub new_secret_file: Option<PathBuf>,
    /// `update`: allow an image older than the running one (A1.8, U-8).
    #[arg(long)]
    pub downgrade: bool,
}

fn hex(s: &str) -> Result<Vec<u8>, String> {
    let s: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    if s.len() % 2 != 0 || !s.chars().all(|c| c.is_ascii_hexdigit()) {
        return Err(format!("--payload {s}: an even number of hex digits"));
    }
    Ok((0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect())
}

/// The JSON line is printed for every run, also for one that ends before anything is sent.
pub fn run(policy: g7250ctl::transport::Policy, a: &BenchArgs) -> Outcome {
    let rep = match report(policy, a) {
        Ok(r) => r,
        Err((code, msg)) => {
            let name = bench::code_of(&a.command).map_or(a.command.clone(), bench::name_of);
            Report { command: name, error: Some(msg), exit: code, ..Default::default() }
        }
    };
    if let Some(e) = &rep.error {
        eprintln!("g7250ctl: {e}");
    }
    println!("{}", rep.json());
    Ok(rep.exit)
}

fn report(policy: g7250ctl::transport::Policy, a: &BenchArgs) -> Result<Report, (u8, String)> {
    if a.command.eq_ignore_ascii_case("update") {
        if a.packages.is_empty() {
            return Err((exit::USAGE, "update: give the package file(s)".into()));
        }
        // Every file is checked before anything is sent (Annex M "Package file"; 0071).
        let files = match a.packages.iter().map(|p| PackageFile::load(p)).collect::<Result<Vec<_>, _>>() {
            Ok(f) => f,
            Err(reason) => return Ok(bench::refused(reason)),
        };
        let s = a.secret.load()?;
        let (mut c, to) = open(policy, &a.addr)?;
        return Ok(bench::update(&mut c, to, &s, &files, a.downgrade));
    }
    let code = bench::code_of(&a.command).ok_or_else(|| (exit::USAGE, format!("{}: not a command of Table A1-2, nor `update`", a.command)))?;
    if !a.packages.is_empty() {
        return Err((exit::USAGE, format!("{}: package files are for `update` only", a.command)));
    }
    let needs_secret = bench::needs_auth(code) || code == g7250_proto::mgmt::Command::SetFirstSecret as u16;
    let secret = if needs_secret { Some(a.secret.load()?) } else { None };
    let new_secret = match &a.new_secret_file {
        Some(f) => Some(Secret::from_file(f).map_err(|e| (exit::USAGE, e))?),
        None => None,
    };
    let payload = match &a.payload {
        Some(h) => hex(h).map_err(|e| (exit::USAGE, e))?,
        None => match bench::default_payload(code, secret.as_ref()) {
            Some(p) => p,
            // CHANGE_SECRET builds its own (masked) payload.
            None if code == g7250_proto::mgmt::Command::ChangeSecret as u16 => Vec::new(),
            None => return Err((exit::USAGE, format!("{} carries a payload: give --payload HEX (Annex M)", bench::name_of(code)))),
        },
    };
    let (mut c, to) = open(policy, &a.addr)?;
    Ok(bench::command(&mut c, to, code, &payload, secret.as_ref(), new_secret.as_ref()))
}

#[cfg(test)]
mod tests {
    #[test]
    fn hex_payloads() {
        assert_eq!(super::hex("0a FF").unwrap(), vec![0x0a, 0xff]);
        assert!(super::hex("abc").is_err());
        assert!(super::hex("zz").is_err());
        assert_eq!(super::hex("").unwrap(), Vec::<u8>::new());
    }
}
