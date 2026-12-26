// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl` command line. See README.md.

mod cli_bench;
mod cli_cal;
mod cli_check;
mod cli_measure;
mod cli_p2;
mod cli_preflight;
mod cli_report;
mod cli_stock;
mod cli_update;
mod cli_write;

use std::net::{Ipv4Addr, SocketAddr};
use std::process::ExitCode;
use std::time::Duration;

use clap::{Parser, Subcommand};
use g7250_proto::mgmt::payload::{self, Identify};
use g7250_proto::mgmt::Command;
use g7250_proto::{discovery, mgmt};

use g7250ctl::reads::{self, Failure, LogEvent};
use g7250ctl::render::{self, Json};
use g7250ctl::transport::{Client, Policy};
use g7250ctl::{discover, exit, resolve};

/// The version `--version` shows, also written into a `report` bundle.
pub(crate) const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), " (commit ", env!("G7250CTL_REV"), ")");

#[derive(Parser)]
#[command(name = "g7250ctl", version = VERSION, about = "Manage a G7250 running the OpenG7250 firmware (management channel, UDP 7251)")]
struct Cli {
    /// Print JSON instead of text.
    #[arg(long, global = true)]
    json: bool,
    /// Time without a reply before a retransmission, in ms (A1.4: 500).
    #[arg(long, global = true, default_value_t = 500, value_name = "MS")]
    interval: u64,
    /// Retransmissions of an ordinary request (A1.4: 5). Requests that may do flash work keep
    /// retransmitting for at least 16 s (0069).
    #[arg(long, global = true, default_value_t = 5, value_name = "N")]
    retries: u32,
    /// Send from this local UDP port instead of an ephemeral one, for a firewall or a network
    /// that passes only known ports. Not 7250 for `caps` (B8.5), not 1024 for `discover --p2`
    /// (B3.2).
    #[arg(long, global = true, value_name = "PORT", value_parser = clap::value_parser!(u16).range(1..))]
    local_port: Option<u16>,
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Find G7250s: IDENTIFY to the broadcast address on the management port (A1.5).
    Discover {
        /// How long to collect replies, in seconds.
        #[arg(long, default_value_t = 2.0, value_name = "S")]
        wait: f64,
        /// Also send to this address (a directed broadcast such as 192.168.1.255, or a unicast
        /// address). Repeatable. The limited broadcast 255.255.255.255 is always used.
        #[arg(long, value_name = "ADDR")]
        broadcast: Vec<Ipv4Addr>,
        /// Management port to send to (A1.3: 7251).
        #[arg(long, default_value_t = mgmt::PORT)]
        port: u16,
        /// Use P2 discovery on port 1024 (B3.2) instead; lists any P2 radio. A radio with
        /// discovery byte 23 set is marked "TEST BUILD, not a release" (an emulator test build, a
        /// measurement build or a beta; JSON `test_build`).
        #[arg(long)]
        p2: bool,
        /// Discovery port for --p2 (B3.1: 1024); replies are taken only from this port.
        #[arg(long, default_value_t = discovery::PORT, value_name = "PORT")]
        p2_port: u16,
    },
    /// Show the P2 capability record (B4): CAP_REQUEST to the register port, read-only; it
    /// starts no session (B4.5).
    Caps {
        /// Radio address, `host` or `host:port` (register port 7250 by default).
        addr: String,
        /// Also list every register.
        #[arg(long)]
        raw: bool,
    },
    /// Check the network path to a radio, read only (B11.15). From P2 discovery, IDENTIFY and
    /// GET_CONFIG: the radio's address and netmask against this host's, whether this host is in
    /// the radio's own subnet (a P2 session can be opened) or outside it, behind a router
    /// (discovery and identification only: it needs a bridged link), whether the radio is
    /// link-local, and the interface this host would use. Exit 0: a P2 session can be opened;
    /// 1: it cannot, or it cannot be told; 3: no answer.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl net-check ADDR")]
    NetCheck {
        /// Radio address, `host` or `host:port` (management port 7251 by default).
        addr: String,
        /// P2 discovery port (B3.1: 1024).
        #[arg(long, default_value_t = discovery::PORT, value_name = "PORT")]
        p2_port: u16,
        /// Seconds to wait for the discovery reply.
        #[arg(long, default_value_t = 1.0, value_name = "S")]
        wait: f64,
    },
    /// Show identification: model, MAC, firmware versions, update state, owner (A1.5).
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl info ADDR")]
    Info {
        /// Radio address, `host` or `host:port` (port 7251 by default).
        addr: String,
    },
    /// Show the packet, error and gap counters (GET_STATS; A1.7, B11): every name the radio
    /// sends, in reply order, the 48 of Table M-6 first (rx_lost and rx_late among them, 0130).
    /// The names after them are the firmware's own and may change between versions.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl stats ADDR")]
    Stats {
        /// Radio address, `host` or `host:port` (port 7251 by default).
        addr: String,
    },
    /// Raw sensor words (GET_SENSORS_RAW 0x0063, decision 0098): read-only, no secret,
    /// no P2 session.
    Sensors {
        #[command(subcommand)]
        op: SensorsOp,
    },
    /// Read the log (READ_LOG, in pages; A1.7).
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl logs ADDR")]
    Logs {
        /// Radio address, `host` or `host:port` (port 7251 by default).
        addr: String,
        /// First sequence number wanted; 0 = the oldest entry kept.
        #[arg(long, default_value_t = 0, value_name = "SEQ")]
        from: u32,
        /// Keep reading new entries until interrupted; goes on across a restart of the radio.
        #[arg(long, short)]
        follow: bool,
        /// Poll period of --follow, in seconds.
        #[arg(long, default_value_t = 1.0, value_name = "S")]
        poll: f64,
    },
    /// Read or change the configuration (GET_CONFIG, SET_CONFIG; A1.6, Table M-3).
    Config {
        #[command(subcommand)]
        op: ConfigOp,
    },
    /// Read, set or clear the calibration set (A1.12).
    Calibration {
        #[command(subcommand)]
        op: CalibrationOp,
    },
    #[command(flatten)]
    Write(cli_write::WriteCmd),
    #[command(flatten)]
    Update(cli_update::UpdateCmd),
    #[command(flatten)]
    Stock(cli_stock::StockCmd),
    /// Level-1 P2 host client (part B): registers and a receive-only session.
    P2 {
        #[command(subcommand)]
        op: cli_p2::P2Cmd,
    },
    /// A scope's CSV export into the testbench's readings file (tb's radio harness, the RF-path
    /// tests): per trigger, the events of each mapped kind ({kind, value, t_ms}, t_ms from the
    /// trigger) under "scope T<n>" of the test. The map file names each kind's scope channels and
    /// probe points (the testbench's names, HIS 85), thresholds and, for a bus, its decode table
    /// with each row's source. A trigger that cannot be decoded is left out whole (exit 1); the
    /// file is never overwritten. Reads only files.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl capture --map scope-map.txt --test T-A3-20 --scope 0=t0.csv --scope 1=t1.csv --into readings.json --out readings-T-A3-20.json")]
    Capture {
        /// The map file (see README "capture").
        #[arg(long, value_name = "FILE")]
        map: std::path::PathBuf,
        /// The testbench test id the captures belong to.
        #[arg(long, value_name = "ID")]
        test: String,
        /// One trigger's capture: N=FILE.csv, N the trigger (0 the test's start). Repeatable.
        #[arg(long = "scope", value_name = "N=FILE", required = true)]
        scopes: Vec<String>,
        /// The unit of the CSV's time column.
        #[arg(long, default_value = "s", value_parser = ["s", "ms", "us"])]
        time_unit: String,
        /// A readings file to merge into: its other entries are kept, this test's scope keys
        /// replaced.
        #[arg(long, value_name = "FILE")]
        into: Option<std::path::PathBuf>,
        /// The readings file to write; it must not exist.
        #[arg(long, value_name = "FILE")]
        out: std::path::PathBuf,
    },
    /// Before a radio day, read only: the radio's identity and build, the record's tx bits,
    /// DDC0 rates, status words and TX ranges, the calibration set, the session and safety
    /// state, and which protocols of measurement-protocols.md can start now and why not
    /// otherwise. Asks for no secret and writes nothing to the radio.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl preflight HOST\n  g7250ctl preflight HOST --rf-path 3b/MAC-P-RF-path-STAMP.json\n  g7250ctl preflight HOST --flash-before flash.txt\n  g7250ctl preflight HOST --flash-after flash.txt --rf-path 3b/MAC-P-RF-path-STAMP.json")]
    Preflight {
        #[command(flatten)]
        target: cli_p2::Target,
        /// Step 3b's P-RF-path file (protocol 0.7), once fw's measurement build with its values
        /// runs on the radio. Every keyed protocol waits on step 3b until the file passes and fw's
        /// "measurement build:" start lines in the log show its P-RF-2, P-RF-3 and chain A bits.
        #[arg(long, value_name = "FILE")]
        rf_path: Option<std::path::PathBuf>,
        /// The operator's word that DC power was removed since step 5 wrote the ATU latches
        /// (0127). No register can prove it, so after step 5 the keyed protocols wait for it.
        #[arg(long)]
        dc_removed: bool,
        /// Before a measurement build is flashed by SWD (checklist 4.5 (a1)): check the running
        /// slot (IDENTIFY tag 23), no trial pending (tag 10) and no staging open (UPDATE_STATUS),
        /// and write the radio and its slot to FILE. Exit 1 and no file when one fails.
        #[arg(long, value_name = "FILE", conflicts_with = "flash_after")]
        flash_before: Option<std::path::PathBuf>,
        /// After the flash and the reset: the same radio and running slot as FILE (from
        /// --flash-before), no trial, discovery byte 23 non-zero and fw's "measurement build:" start
        /// lines in the log since the last start (READ_LOG; 0105 addendum). Exit 1 if not.
        #[arg(long, value_name = "FILE")]
        flash_after: Option<std::path::PathBuf>,
    },
    /// Read-only first-power-up check of a radio (or emulator): management, P2 discovery, the
    /// capability record, registers, a receive session, WATCHDOG_STATE and the arm refusal; one
    /// pass, note or STOP line each. A test build (discovery byte 23 set) gets a note; LINK_STATUS
    /// says "link down" at speed 0 and "below 100 Mbit/s" only for a real speed (B5.8). Never arms
    /// or keys.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl check HOST")]
    Check {
        #[command(flatten)]
        target: cli_p2::Target,
    },
    /// Collect a read-only bundle for a fault report: info, stats, config, calibration, the
    /// capability record, the whole log and the check, with the time and g7250ctl's version.
    /// Asks for no secret and writes nothing to the radio.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl report HOST --tar")]
    Report(cli_report::ReportArgs),
    /// Measurement tools for the pending hardware parameters (Annex P).
    Measure {
        #[command(subcommand)]
        op: cli_measure::MeasureCmd,
    },
    /// For a test bench (T-A1-93, the reference model): send one command of Table A1-2 by name,
    /// or run the update flow, without a question; the last stdout line is one JSON object:
    /// command, status (the reply's; null if none), ids (every request id used), retransmits,
    /// requests, reset_done {how: identify|log} for RESTART, FACTORY_RESET, UPDATE_ACTIVATE,
    /// ROLLBACK and update, refused {reason, detail} for a package file refused before
    /// UPDATE_BEGIN (reason: length, magic, header_version, signature_length, hash, unreadable or
    /// slot), and error. A write that may hold a write session is followed by END_WRITE_SESSION.
    #[command(after_help = "Examples:\n  g7250ctl bench HOST:PORT --secret-file F IDENTIFY\n  g7250ctl bench HOST:PORT --secret-file F RESTART\n  g7250ctl bench HOST:PORT --secret-file F SWITCH_LEVEL --payload 01\n  g7250ctl bench HOST:PORT --secret-file F CHANGE_SECRET --new-secret-file F2\n  g7250ctl bench HOST:PORT --secret-file F update b.g7pk")]
    Bench(cli_bench::BenchArgs),
}

#[derive(Subcommand)]
enum SensorsOp {
    /// The raw ADC word of every sensor, with the time it was read.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl sensors raw ADDR")]
    Raw {
        /// Radio address, `host` or `host:port` (port 7251 by default).
        addr: String,
    },
}

#[derive(Subcommand)]
enum ConfigOp {
    /// Show every configuration item.
    Get {
        /// Radio address, `host` or `host:port` (port 7251 by default).
        addr: String,
    },
    /// Change the items given, validated as a whole by the radio; read back afterwards.
    Set(cli_write::ConfigSetArgs),
}

#[derive(Subcommand)]
enum CalibrationOp {
    /// Show the calibration set: id, date, source and the Table M-5 entries.
    Get {
        /// Radio address, `host` or `host:port` (port 7251 by default).
        addr: String,
    },
    /// Replace the calibration set as a whole (SET_CALIBRATION); read back afterwards.
    Set(cli_write::CalibrationSetArgs),
    /// Remove the calibration set (CLEAR_CALIBRATION).
    Clear {
        /// Radio address, `host` or `host:port` (port 7251 by default).
        addr: String,
        #[command(flatten)]
        secret: cli_write::SecretArg,
    },
    /// Which parameters of the Annex P freeze rule the set holds, and which it lacks.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl calibration status ADDR")]
    Status {
        /// Radio address, `host` or `host:port` (port 7251 by default).
        addr: String,
    },
    /// Save the set to a file, to restore it later (A1.12 item 2: keep it before a return to
    /// stock).
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl calibration save ADDR --out start-set.txt")]
    Save(cli_cal::SaveArgs),
    /// Write a saved set back, checked by its id; the set it replaces is saved first.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl calibration restore ADDR --secret-file F --from start-set.txt --backup FILE2")]
    Restore(cli_cal::RestoreArgs),
    /// Set one entry and keep the others; the set in force is saved first.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl calibration add ADDR --secret-file F --entry P-PWR-5=000a000b000c --source bias-step-1 --backup FILE")]
    Add(cli_cal::AddArgs),
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let policy = Policy { interval: Duration::from_millis(cli.interval.max(1)), retransmits: cli.retries, local_port: cli.local_port.unwrap_or(0), ..Policy::default() };
    let code = match run(&cli, policy) {
        Ok(c) => c,
        Err((c, msg)) => {
            eprintln!("g7250ctl: {msg}");
            c
        }
    };
    ExitCode::from(code)
}

pub(crate) type Outcome = Result<u8, (u8, String)>;

pub(crate) fn fail(f: Failure) -> (u8, String) {
    (f.exit_code(), f.to_string())
}

fn client(policy: Policy) -> Result<Client, (u8, String)> {
    let mut c = Client::on_port(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    c.policy = policy;
    Ok(c)
}

/// A client and the resolved radio address.
pub(crate) fn open(policy: Policy, addr: &str) -> Result<(Client, SocketAddr), (u8, String)> {
    let to = resolve(addr, mgmt::PORT).map_err(|e| (exit::USAGE, e))?;
    Ok((client(policy)?, to))
}

fn run(cli: &Cli, policy: Policy) -> Outcome {
    match &cli.cmd {
        Cmd::Discover { wait, broadcast, port, p2, p2_port } => discover_cmd(cli.json, policy, *wait, broadcast, *port, *p2, *p2_port),
        Cmd::Caps { addr, raw } => caps_cmd(cli.json, policy, addr, *raw),
        Cmd::NetCheck { addr, p2_port, wait } => net_check(cli.json, policy, addr, *p2_port, *wait),
        Cmd::Info { addr } => {
            let (mut c, to) = open(policy, addr)?;
            let a = reads::identify(&mut c, to).map_err(fail)?;
            let i = Identify::decode(&a.payload).expect("checked by reads::identify");
            if cli.json {
                println!("{}", render::identify_json(&i));
            } else {
                print!("{}", render::identify_human(&i));
            }
            Ok(exit::OK)
        }
        Cmd::Sensors { op: SensorsOp::Raw { addr } } => {
            let (mut c, to) = open(policy, addr)?;
            let (uptime, entries) = g7250ctl::sensors::get(&mut c, to).map_err(|e| (e.exit_code(), e.to_string()))?;
            if cli.json {
                let rows = entries.iter().map(|e| {
                    Json::obj()
                        .raw("kind", e.kind)
                        .s("name", g7250ctl::sensors::kind_name(e.kind).unwrap_or("unknown"))
                        .raw("index", e.index)
                        .raw("raw", e.raw)
                        .raw("read_ms", e.read_ms)
                        .end()
                });
                println!("{}", Json::obj().raw("uptime_ms", uptime).raw("sensors", Json::array(rows)).end());
            } else if entries.is_empty() {
                println!("no sensor reading yet (uptime {})", render::uptime(uptime));
            } else {
                for e in &entries {
                    let name = g7250ctl::sensors::kind_name(e.kind).map(str::to_string).unwrap_or(format!("kind {}", e.kind));
                    println!("{name:<16} {:>2}  raw {:>5} (0x{:03x})  read {} ms before the reply", e.index, e.raw, e.raw, uptime.wrapping_sub(e.read_ms));
                }
            }
            Ok(exit::OK)
        }
        Cmd::Stats { addr } => {
            let (mut c, to) = open(policy, addr)?;
            let a = reads::call(&mut c, to, Command::GetStats, &[]).map_err(fail)?;
            let mut entries = Vec::new();
            for e in payload::stats(&a.payload) {
                let (name, v) = e.map_err(|_| (exit::ERROR, format!("{}: GET_STATS reply does not decode (Table M-1)", a.from)))?;
                entries.push((String::from_utf8_lossy(name).into_owned(), v));
            }
            if cli.json {
                println!("{}", render::stats_json(&entries));
            } else {
                print!("{}", render::stats_human(&entries));
            }
            Ok(exit::OK)
        }
        Cmd::Logs { addr, from, follow, poll } => logs_cmd(cli.json, policy, addr, *from, *follow, *poll),
        Cmd::Config { op: ConfigOp::Get { addr } } => {
            let (mut c, to) = open(policy, addr)?;
            let cfg = reads::get_config(&mut c, to).map_err(fail)?;
            if cli.json {
                println!("{}", render::config_json(&cfg));
            } else {
                print!("{}", render::config_human(&cfg));
            }
            Ok(exit::OK)
        }
        Cmd::Config { op: ConfigOp::Set(a) } => cli_write::config_set(cli.json, policy, a),
        Cmd::Calibration { op: CalibrationOp::Set(a) } => cli_write::calibration_set(cli.json, policy, a),
        Cmd::Calibration { op: CalibrationOp::Clear { addr, secret } } => cli_write::calibration_clear(cli.json, policy, addr, secret),
        Cmd::Calibration { op: CalibrationOp::Status { addr } } => cli_cal::status(cli.json, policy, addr),
        Cmd::Calibration { op: CalibrationOp::Save(a) } => cli_cal::save_cmd(cli.json, policy, a),
        Cmd::Calibration { op: CalibrationOp::Restore(a) } => cli_cal::restore_cmd(cli.json, policy, a),
        Cmd::Calibration { op: CalibrationOp::Add(a) } => cli_cal::add_cmd(cli.json, policy, a),
        Cmd::Write(w) => cli_write::run(cli.json, policy, w),
        Cmd::Update(u) => cli_update::run(cli.json, policy, u),
        Cmd::Stock(c) => cli_stock::run(cli.json, policy, c),
        Cmd::P2 { op } => cli_p2::run(cli.json, policy, op),
        Cmd::Measure { op } => cli_measure::run(cli.json, policy, op),
        Cmd::Check { target } => cli_check::run(policy, target),
        Cmd::Preflight { target, rf_path, dc_removed, flash_before, flash_after } => {
            let flash = match (flash_before, flash_after) {
                (Some(f), _) => Some(cli_preflight::FlashStep::Before(f.clone())),
                (_, Some(f)) => Some(cli_preflight::FlashStep::After(f.clone())),
                _ => None,
            };
            cli_preflight::run(policy, target, rf_path.as_deref(), *dc_removed, flash)
        }
        Cmd::Capture { map, test, scopes, time_unit, into, out } => capture(map, test, scopes, time_unit, into.as_deref(), out),
        Cmd::Report(a) => cli_report::run(cli.json, policy, a),
        Cmd::Bench(a) => cli_bench::run(policy, a),
        Cmd::Calibration { op: CalibrationOp::Get { addr } } => {
            let (mut c, to) = open(policy, addr)?;
            let cal = reads::get_calibration(&mut c, to).map_err(fail)?;
            if cli.json {
                println!("{}", render::calibration_json(&cal));
            } else {
                print!("{}", render::calibration_human(&cal));
            }
            Ok(exit::OK)
        }
    }
}

fn net_check(json: bool, policy: Policy, addr: &str, p2_port: u16, wait: f64) -> Outcome {
    use g7250ctl::netcheck::{self, RadioSide};
    let to = resolve(addr, mgmt::PORT).map_err(|e| (exit::USAGE, e))?;
    let std::net::IpAddr::V4(radio) = to.ip() else {
        return Err((exit::USAGE, format!("{addr}: an IPv4 address is needed (the radio has no IPv6)")));
    };
    let mut r = RadioSide { addr: Some(radio), ..Default::default() };
    let p2_to = SocketAddr::new(radio.into(), p2_port);
    // Discovery first, then the management client: both bind --local-port, one at a time.
    let found = discover::p2_all_on(policy.local_port, &[p2_to], p2_port, Duration::from_secs_f64(wait.max(0.1)), policy.interval, policy.retransmits).map_err(|e| (exit::ERROR, e.to_string()))?;
    let mut c = client(policy)?;
    if let Some(f) = found.iter().find(|f| f.from.ip() == to.ip()) {
        r.discovered = true;
        r.in_use = f.reply.status == g7250_proto::discovery_host::STATUS_IN_USE;
    }
    if let Ok(a) = reads::identify(&mut c, to)
        && let Ok(i) = Identify::decode(&a.payload)
    {
        r.identified = true;
        r.ll_unprobed = i.ll_unprobed;
        r.owner = Some(i.owner);
    }
    if !r.discovered && !r.identified {
        return Err((exit::NO_REPLY, format!("{radio}: no answer to P2 discovery (port {p2_port}) or IDENTIFY (port {}): no radio there, or a firewall between", to.port())));
    }
    if let Ok(cfg) = reads::get_config(&mut c, to) {
        r.mode = cfg.address_mode;
        r.static_addr = cfg.address.map(Ipv4Addr::from);
        r.static_mask = cfg.netmask.map(Ipv4Addr::from);
    }
    // The source address this host's system picks toward the radio, and the interface with it.
    let host = std::net::UdpSocket::bind(("0.0.0.0", 0))
        .and_then(|s| s.connect(p2_to).and_then(|_| s.local_addr()))
        .map_err(|e| (exit::ERROR, format!("no route to {radio}: {e}")))?;
    let std::net::IpAddr::V4(host) = host.ip() else { return Err((exit::ERROR, "no IPv4 source address toward the radio".into())) };
    let iface = netcheck::interfaces().into_iter().find(|i| i.addr == host);
    let v = netcheck::judge(&r, radio, host, iface);
    if !r.discovered {
        eprintln!("note: no reply to P2 discovery on port {p2_port}; IDENTIFY answered");
    }
    if json {
        println!("{}", v.json());
    } else {
        print!("{}", v.human());
    }
    Ok(if v.in_subnet == Some(true) { exit::OK } else { exit::STATUS })
}

fn caps_cmd(json: bool, policy: Policy, addr: &str, raw: bool) -> Outcome {
    let to = resolve(addr, g7250_proto::caprec_host::REGISTER_PORT).map_err(|e| (exit::USAGE, e))?;
    let sock = g7250ctl::caps::socket_on(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    let mut skipped = g7250ctl::caps::Skipped::default();
    let r = g7250ctl::caps::request(&sock, to, g7250ctl::caps::INTERVAL, g7250ctl::caps::TRIES, &mut skipped).map_err(|e| {
        let code = if matches!(e, g7250ctl::caps::CapsError::NoAnswer { .. }) { exit::NO_REPLY } else { exit::ERROR };
        (code, e.to_string())
    })?;
    if json {
        println!("{}", g7250ctl::caps::json(&r));
    } else {
        print!("{}", g7250ctl::caps::human(&r, raw));
    }
    Ok(exit::OK)
}

fn logs_cmd(json: bool, policy: Policy, addr: &str, from: u32, follow: bool, poll: f64) -> Outcome {
    let (mut c, to) = open(policy, addr)?;
    // Without --follow, JSON is one array; with it, one object per line as entries come.
    let mut collected = Vec::new();
    let mut each = |ev: LogEvent| match ev {
        LogEvent::Entry(e) => {
            if json && !follow {
                collected.push(render::log_json(&e));
            } else if json {
                println!("{}", render::log_json(&e));
            } else {
                println!("{}", render::log_human(&e));
            }
        }
        LogEvent::Gap { wanted, got } => eprintln!("g7250ctl: entries {wanted}..{} are no longer in the log", got.wrapping_sub(1)),
        LogEvent::Restarted => eprintln!("g7250ctl: the radio restarted and its log started empty; reading from 0"),
    };
    if !follow {
        reads::read_log(&mut c, to, from, &mut each).map_err(fail)?;
        drop(each);
        if json {
            println!("{}", Json::array(collected));
        }
        return Ok(exit::OK);
    }
    // Runs until interrupted (Ctrl-C ends the process).
    let mut on_silence = |f: &Failure| eprintln!("g7250ctl: {f}; still following");
    reads::follow_log(&mut c, to, from, Duration::from_secs_f64(poll.max(0.05)), &mut each, &mut on_silence, &|| false)
        .map_err(fail)?;
    Ok(exit::OK)
}

fn discover_cmd(json: bool, policy: Policy, wait: f64, broadcast: &[Ipv4Addr], port: u16, p2: bool, p2_port: u16) -> Outcome {
    let wait = Duration::from_secs_f64(wait.max(0.0));
    if p2 {
        let found = discover::p2_all_on(policy.local_port, &discover::targets(broadcast, p2_port), p2_port, wait, policy.interval, policy.retransmits)
            .map_err(|e| (exit::ERROR, e.to_string()))?;
        if json {
            println!("{}", Json::array(found.iter().map(|f| render::p2_json(f.from, &f.reply))));
        } else {
            for f in &found {
                println!("{}", render::p2_human(f.from, &f.reply));
            }
        }
        return if found.is_empty() { Err((exit::NO_REPLY, "no P2 radio answered".into())) } else { Ok(exit::OK) };
    }
    let mut c = client(policy)?;
    let found = discover::identify_all(&mut c, &discover::targets(broadcast, port), wait).map_err(|e| (exit::ERROR, e.to_string()))?;
    let rows: Vec<_> = found.iter().map(|a| (a, if a.ok() { Identify::decode(&a.payload).ok() } else { None })).collect();
    if json {
        println!(
            "{}",
            Json::array(rows.iter().map(|(a, id)| {
                Json::obj()
                    .s("address", &a.from.to_string())
                    .raw("status", a.status_code)
                    .raw("identify", id.as_ref().map(render::identify_json).unwrap_or_else(|| "null".into()))
                    .end()
            }))
        );
    } else {
        for (a, id) in &rows {
            match id {
                Some(i) => println!(
                    "{:<21} {}  {}  fw {}.{}.{} slot {}  level {}  {}",
                    a.from.to_string(),
                    render::mac(&i.mac),
                    String::from_utf8_lossy(i.model),
                    i.running.major,
                    i.running.minor,
                    i.running.build,
                    match i.running_slot {
                        1 => "A",
                        2 => "B",
                        _ => "?",
                    },
                    i.active_level,
                    if i.owner == ([0; 4], 0) { "free" } else { "in use" }
                ),
                None => println!("{:<21} status {}: {}", a.from.to_string(), a.status_code, render::status_text(a.status_code)),
            }
        }
    }
    if found.is_empty() { Err((exit::NO_REPLY, "no G7250 answered".into())) } else { Ok(exit::OK) }
}

/// `g7250ctl capture`: the scope CSVs of one test into the testbench's readings file.
fn capture(map: &std::path::Path, test: &str, scopes: &[String], unit: &str, into: Option<&std::path::Path>, out: &std::path::Path) -> Outcome {
    use g7250ctl::scope;
    let read = |p: &std::path::Path| std::fs::read_to_string(p).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())));
    let rules = scope::parse_map(&read(map)?).map_err(|e| (exit::USAGE, format!("{}: {e}", map.display())))?;
    let scale = match unit {
        "ms" => 1e-3,
        "us" => 1e-6,
        _ => 1.0,
    };
    let mut triggers: Vec<(u32, std::path::PathBuf)> = Vec::new();
    for s in scopes {
        let (n, f) = s.split_once('=').ok_or((exit::USAGE, format!("--scope {s}: N=FILE")))?;
        let n: u32 = n.parse().map_err(|_| (exit::USAGE, format!("--scope {s}: N is the trigger number")))?;
        if triggers.iter().any(|t| t.0 == n) {
            return Err((exit::USAGE, format!("--scope: trigger {n} twice")));
        }
        triggers.push((n, std::path::PathBuf::from(f)));
    }
    triggers.sort();
    let mut captures = Vec::new();
    let mut left_out = Vec::new();
    // The last bus values written, from trigger to trigger (changes only, buses too).
    let mut last = std::collections::BTreeMap::new();
    for (n, f) in &triggers {
        let sc = scope::parse_scope(&read(f)?, scale).map_err(|e| (exit::USAGE, format!("{}: {e}", f.display())))?;
        match scope::events(&sc, &rules, *n == 0, &mut last) {
            Ok(ev) => {
                println!("scope T{n}: {} events from {}", ev.len(), f.display());
                captures.push((*n, ev));
            }
            // tb: a trigger that cannot be decoded is left out whole, never written without a kind.
            Err(e) => {
                println!("scope T{n}: LEFT OUT ({e}); the bench names the rest of the test a part");
                left_out.push(*n);
            }
        }
    }
    let new = scope::readings_json(test, &scope::map_json(&rules), &captures);
    let text = match into {
        Some(p) => scope::merge(&read(p)?, &new).map_err(|e| (exit::USAGE, format!("{}: {e}", p.display())))?,
        None => new,
    };
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(out).map_err(|e| (exit::USAGE, format!("{}: {e} (never overwritten)", out.display())))?;
    use std::io::Write as _;
    f.write_all(text.as_bytes()).map_err(|e| (exit::ERROR, format!("{}: {e}", out.display())))?;
    println!("{} written: {} trigger(s) of {test}", out.display(), captures.len());
    if left_out.is_empty() { Ok(exit::OK) } else { Err((exit::STATUS, format!("trigger(s) {left_out:?} left out: they could not be decoded"))) }
}

#[cfg(test)]
mod runbook {
    //! Every command line the operator's pages tell them to type parses with the CLI as built.
    use super::Cli;
    use clap::error::ErrorKind;
    use clap::{CommandFactory, Parser};

    /// A placeholder of the pages, filled with a value of its kind; `prev` is the word before it
    /// (the option it is the value of). The notation: `[...]` optional, `A|B` alternatives (the
    /// first is taken), a trailing `...` repeats.
    fn fill(prev: &str, t: &str) -> String {
        if t == "ID=HEX" {
            return "P-RX-2=00".into();
        }
        let bare = t.trim_start_matches('[').trim_end_matches(']').trim_end_matches("...");
        let bare = bare.split('|').next().unwrap_or("");
        let by_option = [("--coupler", "1"), ("--section", "2.3"), ("--mode-class", "4"), ("--window", "1"), ("--rest", "1")];
        if bare.chars().all(|c| c.is_ascii_uppercase())
            && !bare.is_empty()
            && let Some((_, v)) = by_option.iter().find(|(o, _)| *o == prev)
        {
            return v.to_string();
        }
        let numeric = [("HZ", "7100000"), ("N", "25"), ("MW", "5000"), ("MS", "300"), ("KSPS", "48"), ("OHM", "50"), ("S", "1"), ("C", "4")];
        match numeric.iter().find(|(k, _)| *k == bare) {
            Some((_, v)) => v.to_string(),
            None if bare.is_empty() => "x".to_string(),
            None => bare.to_string(),
        }
    }

    /// The command lines of a page: every backtick span whose first word (after an optional
    /// `g7250ctl`) is a g7250ctl command, cut at a pipe.
    pub(super) fn command_lines(page: &str) -> Vec<Vec<String>> {
        let top: Vec<String> = Cli::command().get_subcommands().map(|c| c.get_name().to_string()).collect();
        page.split('`')
            .skip(1)
            .step_by(2)
            .filter_map(|span| {
                // A shell pipe (` | tee FILE`) ends the command; `A|B` inside a word does not.
                let span = span.split(" | ").next().unwrap_or("").trim();
                let words: Vec<&str> = span.strip_prefix("g7250ctl ").unwrap_or(span).split_whitespace().collect();
                let first = words.first()?;
                if !top.iter().any(|t| t == first) {
                    return None;
                }
                // A lone `...` is more of the same: a value after an option, else nothing.
                let words: Vec<&str> = words.iter().enumerate().filter(|(i, w)| **w != "..." || (*i > 0 && words[i - 1].starts_with("--"))).map(|(_, w)| *w).collect();
                Some(words.iter().enumerate().map(|(i, w)| fill(if i == 0 { "" } else { words[i - 1] }, w)).collect())
            })
            .collect()
    }

    /// Parses, or fails only for a missing required argument (the pages give parts of lines).
    pub(super) fn parses(words: &[String]) -> Result<(), String> {
        let argv = std::iter::once("g7250ctl".to_string()).chain(words.iter().cloned());
        match Cli::try_parse_from(argv) {
            Ok(_) => Ok(()),
            Err(e) if matches!(e.kind(), ErrorKind::MissingRequiredArgument | ErrorKind::MissingSubcommand | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand) => Ok(()),
            Err(e) => Err(format!("`{}`: {}", words.join(" "), e.to_string().lines().next().unwrap_or(""))),
        }
    }

    /// The command a line runs: its first word, and the second if that is a subcommand of it.
    fn path(words: &[String]) -> Vec<String> {
        let cmd = Cli::command();
        let Some(top) = cmd.get_subcommands().find(|c| c.get_name() == words[0]) else { return vec![] };
        match words.get(1).filter(|w| top.get_subcommands().any(|c| c.get_name() == w.as_str())) {
            Some(sub) => vec![words[0].clone(), sub.clone()],
            None => vec![words[0].clone()],
        }
    }

    /// The `--help` text of a command path.
    fn help(p: &[String]) -> String {
        let mut cmd = Cli::command();
        let mut c = &mut cmd;
        for w in p {
            c = c.find_subcommand_mut(w).unwrap();
        }
        c.render_long_help().to_string()
    }

    /// The example lines of a help text: `  g7250ctl ...`.
    fn examples(help: &str) -> Vec<Vec<String>> {
        help.lines().filter_map(|l| l.trim_start().strip_prefix("g7250ctl ")).map(|l| l.split_whitespace().enumerate().map(|(i, w)| fill(if i == 0 { "" } else { l.split_whitespace().nth(i - 1).unwrap() }, w)).collect()).collect()
    }

    #[test]
    fn every_command_the_runbook_uses_shows_an_example_that_parses() {
        let mut paths: Vec<Vec<String>> = command_lines(include_str!("../RUNBOOK.md")).iter().map(|l| path(l)).filter(|p| !p.is_empty()).collect();
        paths.sort();
        paths.dedup();
        let mut missing = Vec::new();
        for p in &paths {
            let h = help(p);
            let ex: Vec<Vec<String>> = examples(&h).into_iter().filter(|e| e.starts_with(p)).collect();
            if ex.is_empty() {
                missing.push(p.join(" "));
            }
            for e in ex {
                let argv = std::iter::once("g7250ctl".to_string()).chain(e.iter().cloned());
                if let Err(err) = Cli::try_parse_from(argv) {
                    missing.push(format!("{}: the example `{}` does not parse: {}", p.join(" "), e.join(" "), err.to_string().lines().next().unwrap_or("")));
                }
            }
        }
        assert!(missing.is_empty(), "no example, or one that does not parse:\n{}", missing.join("\n"));
    }

    #[test]
    fn every_command_line_of_the_runbook_parses() {
        let lines: Vec<Vec<String>> = [include_str!("../RUNBOOK.md"), include_str!("../OPERATOR.md"), include_str!("../CALIBRATION.md")].iter().flat_map(|p| command_lines(p)).collect();
        assert!(lines.len() > 60, "{} command lines", lines.len());
        let bad: Vec<String> = lines.iter().filter_map(|l| parses(l).err()).collect();
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
