// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `g7250ctl report <host>`: a read-only bundle for a fault report. One folder (and, with
//! `--tar`, a tar of it) with what `info`, `stats`, `config get`, `calibration get`, `caps --raw`,
//! `logs` (the whole log) and `check` show, in text and JSON, and `report.txt` / `report.json`
//! naming the time, g7250ctl's version and what could not be read. It sends no write and asks
//! for no secret, so none can go into the bundle.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use g7250_proto::mgmt::payload::{self, Identify};
use g7250_proto::mgmt::Command;
use g7250ctl::reads::{self, LogEvent};
use g7250ctl::render::{self, Json};
use g7250ctl::transport::{Client, Policy};
use g7250ctl::{caps, exit};

use crate::cli_p2::Target;
use crate::Outcome;

#[derive(clap::Args)]
pub struct ReportArgs {
    #[command(flatten)]
    pub target: Target,
    /// Folder to write the bundle to; it must not exist yet. Default: g7250-report-<UTC time>
    /// in the current folder.
    #[arg(long, value_name = "DIR")]
    pub out: Option<PathBuf>,
    /// Also write <DIR>.tar, the folder as one file to attach to the report.
    #[arg(long)]
    pub tar: bool,
}

/// The folder being written and what went into it.
struct Bundle {
    dir: PathBuf,
    files: Vec<String>,
    /// Per section: its name and `None` when read, else why not.
    sections: Vec<(&'static str, Option<String>)>,
}

impl Bundle {
    fn put(&mut self, name: &str, text: &str) -> io::Result<()> {
        fs::write(self.dir.join(name), text)?;
        self.files.push(name.to_string());
        Ok(())
    }

    /// Write the text and JSON files of a section that was read, or note why it was not.
    fn section(&mut self, name: &'static str, got: Result<(String, String), String>) -> io::Result<()> {
        match got {
            Ok((text, json)) => {
                self.put(&format!("{name}.txt"), &text)?;
                self.put(&format!("{name}.json"), &format!("{json}\n"))?;
                self.sections.push((name, None));
            }
            Err(e) => self.sections.push((name, Some(e))),
        }
        Ok(())
    }
}

fn now() -> u32 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs() as u32).unwrap_or(0)
}

/// `2026-11-30 21:34:05 UTC` as `20261130T213405Z`.
fn stamp(secs: u32) -> String {
    let d: String = render::utc(secs).chars().filter(char::is_ascii_digit).collect();
    format!("{}T{}Z", &d[..8], &d[8..])
}

pub fn run(json: bool, policy: Policy, a: &ReportArgs) -> Outcome {
    let radio = a.target.radio()?;
    let started = now();
    let dir = a.out.clone().unwrap_or_else(|| PathBuf::from(format!("g7250-report-{}", stamp(started))));
    fs::create_dir(&dir).map_err(|e| (exit::USAGE, format!("cannot create {}: {e} (the folder must not exist yet)", dir.display())))?;
    let mut b = Bundle { dir: dir.clone(), files: Vec::new(), sections: Vec::new() };
    let local = |e: io::Error| (exit::ERROR, format!("writing {}: {e}", dir.display()));

    let mgmt = radio.addr(g7250_proto::mgmt::PORT);
    let mut c = Client::on_port(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    c.policy = policy;

    let info = reads::identify(&mut c, mgmt).map_err(|f| f.to_string()).map(|a| {
        let i = Identify::decode(&a.payload).expect("checked by reads::identify");
        (render::identify_human(&i), render::identify_json(&i))
    });
    let answered = info.is_ok();
    b.section("info", info).map_err(local)?;
    let stats = reads::call(&mut c, mgmt, Command::GetStats, &[]).map_err(|f| f.to_string()).and_then(|a| {
        let entries = payload::stats(&a.payload)
            .map(|e| e.map(|(n, v)| (String::from_utf8_lossy(n).into_owned(), v)))
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "the GET_STATS reply does not decode (Table M-1)".to_string())?;
        Ok((render::stats_human(&entries), render::stats_json(&entries)))
    });
    b.section("stats", stats).map_err(local)?;
    let config = reads::get_config(&mut c, mgmt).map(|cfg| (render::config_human(&cfg), render::config_json(&cfg)));
    b.section("config", config.map_err(|f| f.to_string())).map_err(local)?;
    let cal = reads::get_calibration(&mut c, mgmt).map(|cal| (render::calibration_human(&cal), render::calibration_json(&cal)));
    b.section("calibration", cal.map_err(|f| f.to_string())).map_err(local)?;
    let (mut text, mut entries) = (String::new(), Vec::new());
    let log = reads::read_log(&mut c, mgmt, 0, &mut |ev| match ev {
        LogEvent::Entry(e) => {
            text.push_str(&render::log_human(&e));
            text.push('\n');
            entries.push(render::log_json(&e));
        }
        LogEvent::Gap { wanted, got } => text.push_str(&format!("(entries {wanted}..{} are no longer in the log)\n", got.wrapping_sub(1))),
        LogEvent::Restarted => text.push_str("(the radio restarted and its log started empty)\n"),
    });
    b.section("log", log.map(|_| (text, Json::array(entries))).map_err(|f| f.to_string())).map_err(local)?;
    drop(c);

    // The check: the only step that starts anything (its receive session, skipped while another
    // host owns one).
    let mut lines = String::new();
    match crate::cli_check::collect(policy, &a.target, &mut |l| {
        lines.push_str(l);
        lines.push('\n');
    }) {
        Ok(_) => {
            b.put("check.txt", &lines).map_err(local)?;
            b.sections.push(("check", None));
        }
        Err((_, e)) => {
            lines.push_str(&format!("check ended early: {e}\n"));
            b.put("check.txt", &lines).map_err(local)?;
            b.sections.push(("check", Some(e)));
        }
    }

    // The whole capability record, every register (`caps --raw`).
    let record = caps::socket_on(policy.local_port)
        .map_err(|e| format!("cannot open a UDP socket: {e}"))
        .and_then(|sock| caps::request(&sock, radio.addr(caps_port()), caps::INTERVAL, caps::TRIES, &mut caps::Skipped::default()).map_err(|e| e.to_string()));
    b.section("caps", record.map(|r| (caps::human(&r, true), caps::json(&r)))).map_err(local)?;

    let finished = now();
    let summary = summary_text(&a.target, started, finished, &b);
    let summary_json = summary_json(&a.target, started, finished, &b);
    b.put("report.txt", &summary).map_err(local)?;
    b.put("report.json", &format!("{summary_json}\n")).map_err(local)?;
    let tar = if a.tar {
        let t = tar_path(&dir);
        write_tar(&dir, &b.files, &t, finished as u64).map_err(|e| (exit::ERROR, format!("writing {}: {e}", t.display())))?;
        Some(t)
    } else {
        None
    };
    if json {
        println!("{summary_json}");
    } else {
        print!("{summary}");
        println!("bundle: {}", dir.display());
        if let Some(t) = &tar {
            println!("tar: {}", t.display());
        }
    }
    if answered { Ok(exit::OK) } else { Err((exit::NO_REPLY, format!("bundle written to {}, but the management port did not answer", dir.display()))) }
}

fn caps_port() -> u16 {
    g7250_proto::caprec_host::REGISTER_PORT
}

fn tar_path(dir: &Path) -> PathBuf {
    let mut s = dir.as_os_str().to_os_string();
    s.push(".tar");
    PathBuf::from(s)
}

fn summary_text(t: &Target, started: u32, finished: u32, b: &Bundle) -> String {
    let mut s = String::from("g7250ctl report (read-only; no secret is read or kept)\n");
    s.push_str(&format!("version     g7250ctl {}\n", crate::VERSION));
    s.push_str(&format!("radio       {}{}\n", t.host, if t.port_offset != 0 { format!(" (port offset {})", t.port_offset) } else { String::new() }));
    s.push_str(&format!("started     {}\nfinished    {}\n", render::utc(started), render::utc(finished)));
    for (name, err) in &b.sections {
        match err {
            None => s.push_str(&format!("{name:<12}read\n")),
            Some(e) => s.push_str(&format!("{name:<12}NOT READ: {e}\n")),
        }
    }
    s
}

fn summary_json(t: &Target, started: u32, finished: u32, b: &Bundle) -> String {
    let sections = Json::array(b.sections.iter().map(|(name, err)| {
        Json::obj().s("name", name).raw("read", err.is_none()).raw("error", err.as_deref().map(Json::str).unwrap_or_else(|| "null".into())).end()
    }));
    Json::obj()
        .s("version", crate::VERSION)
        .s("radio", &t.host)
        .raw("port_offset", t.port_offset)
        .raw("started_unix", started)
        .raw("finished_unix", finished)
        .raw("sections", sections)
        .end()
}

/// A ustar archive of `files` in `dir`, under the folder's own name: owner 0, modes 0755 and
/// 0644, every mtime `mtime`.
fn write_tar(dir: &Path, files: &[String], out: &Path, mtime: u64) -> io::Result<()> {
    let base = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| "g7250-report".into());
    let mut v = Vec::new();
    header(&mut v, &format!("{base}/"), 0, b'5', 0o755, mtime)?;
    for f in files {
        let data = fs::read(dir.join(f))?;
        header(&mut v, &format!("{base}/{f}"), data.len() as u64, b'0', 0o644, mtime)?;
        v.extend_from_slice(&data);
        v.resize(v.len().div_ceil(512) * 512, 0);
    }
    v.resize(v.len() + 1024, 0);
    fs::write(out, v)
}

fn header(v: &mut Vec<u8>, name: &str, size: u64, kind: u8, mode: u32, mtime: u64) -> io::Result<()> {
    if name.len() > 99 {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("name too long for the tar: {name}")));
    }
    let mut h = [0u8; 512];
    for (at, s) in [(0, name.to_string()), (100, format!("{mode:07o}")), (108, "0000000".into()), (116, "0000000".into()), (124, format!("{size:011o}")), (136, format!("{mtime:011o}")), (148, " ".repeat(8)), (257, "ustar".into()), (263, "00".into())] {
        h[at..at + s.len()].copy_from_slice(s.as_bytes());
    }
    h[156] = kind;
    let sum: u32 = h.iter().map(|b| *b as u32).sum();
    h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
    v.extend_from_slice(&h);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamp_from_utc() {
        assert_eq!(stamp(0), "19700101T000000Z");
        assert_eq!(stamp(1_795_000_000), "20261118T110640Z");
    }

    #[test]
    fn tar_header_checksum() {
        let mut v = Vec::new();
        header(&mut v, "r/info.txt", 5, b'0', 0o644, 0).unwrap();
        assert_eq!(v.len(), 512);
        let stored = u32::from_str_radix(std::str::from_utf8(&v[148..154]).unwrap(), 8).unwrap();
        let sum: u32 = v.iter().enumerate().map(|(i, b)| if (148..156).contains(&i) { 32 } else { *b as u32 }).sum();
        assert_eq!(stored, sum);
        assert!(header(&mut v, &"x".repeat(100), 0, b'0', 0o644, 0).is_err());
    }
}
