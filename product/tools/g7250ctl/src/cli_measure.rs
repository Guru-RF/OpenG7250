// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `g7250ctl measure ...`: the measurement tools of Annex P.

use std::fs::OpenOptions;
use std::io::{BufRead, Write};
use std::path::PathBuf;
use std::sync::mpsc;
use std::time::Duration;

use clap::Subcommand;
use g7250ctl::measure::sen;
use g7250ctl::p2::session::{Session, Setup};
use g7250ctl::transport::{self, Policy};
use g7250ctl::exit;

use crate::cli_p2::Target;
use crate::Outcome;

#[derive(Subcommand)]
pub enum MeasureCmd {
    /// P-SEN logger: at each point, type what the reference instruments show; the radio's raw
    /// status words and telemetry registers are captured over a window and written as one CSV
    /// row. Runs a receive-only session; never arms or keys; writes nothing to the radio.
    Sen {
        #[command(flatten)]
        target: Target,
        /// CSV file to write; it must not exist.
        #[arg(long, value_name = "FILE")]
        out: PathBuf,
        /// Name of a reference value typed at each point (for example supply_v, fwd_w,
        /// temp_c). Repeatable; one CSV column each.
        #[arg(long = "ref", value_name = "NAME")]
        refs: Vec<String>,
        /// Capture window per point, in seconds.
        #[arg(long, default_value_t = 1.0, value_name = "S")]
        window: f64,
        /// Read the point lines from this file instead of the keyboard.
        #[arg(long, value_name = "FILE")]
        points: Option<PathBuf>,
    },
}

pub fn run(_json: bool, policy: Policy, cmd: &MeasureCmd) -> Outcome {
    match cmd {
        MeasureCmd::Sen { target, out, refs, window, points } => {
            if let Some(r) = refs.iter().find(|r| r.is_empty() || !r.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) {
                return Err((exit::USAGE, format!("--ref {r:?}: letters, digits and _ only")));
            }
            let radio = target.radio()?;
            let mut file = OpenOptions::new().write(true).create_new(true).open(out).map_err(|e| (exit::USAGE, format!("{}: {e}", out.display())))?;
            writeln!(file, "{}", sen::csv_header(refs)).map_err(|e| (exit::ERROR, e.to_string()))?;
            let (tx, rx) = mpsc::channel();
            match points {
                Some(p) => {
                    let f = std::fs::File::open(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())))?;
                    for l in std::io::BufReader::new(f).lines() {
                        let _ = tx.send(l.map_err(|e| (exit::ERROR, e.to_string()))?);
                    }
                    drop(tx);
                }
                None => {
                    // The keyboard is read on its own thread, so the session keeps its keepalive.
                    std::thread::spawn(move || {
                        for l in std::io::stdin().lock().lines() {
                            let Ok(l) = l else { break };
                            if tx.send(l).is_err() {
                                break;
                            }
                        }
                    });
                }
            }
            let sock = transport::bind(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
            let mut s = Session::new(sock, radio);
            s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 0 }).map_err(|e| (exit::ERROR, e.to_string()))?;
            let mut say = |m: &str| {
                eprint!("{m}");
                let _ = std::io::stderr().flush();
            };
            let r = sen::log_points(&mut s, &rx, refs, Duration::from_secs_f64(window.max(0.05)), &mut file, &mut say);
            let stop = s.stop();
            let n = r.map_err(|e| (exit::ERROR, e.to_string()))?;
            stop.map_err(|e| (exit::ERROR, format!("stop not sent: {e}")))?;
            eprintln!("{n} points written to {}", out.display());
            Ok(exit::OK)
        }
    }
}
