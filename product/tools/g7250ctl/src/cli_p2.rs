// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `g7250ctl p2 ...`: the level-1 P2 host client (spec part B).

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

use clap::{Args, Subcommand};
use g7250ctl::p2::packets::HpStatus;
use g7250ctl::p2::regs;
use g7250ctl::p2::session::{self, Incoming, Radio, Session, Setup};
use g7250ctl::render::Json;
use g7250ctl::transport::{self, Policy};
use g7250ctl::{exit, resolve};

use crate::Outcome;

/// The radio's address and, for an emulator, the distance of its mapped ports.
#[derive(Args, Clone, Debug)]
pub struct Target {
    /// Radio address (IPv4 or a name).
    pub host: String,
    /// Reach radio port p at local port p + N (an emulator that maps its ports at a fixed
    /// distance); 0 on a real network.
    #[arg(long, default_value_t = 0, value_name = "N")]
    pub port_offset: u16,
    /// Send every High Priority packet with number 0, as plain [P2] does (unnumbered mode,
    /// B11.6a). By default they are numbered from 1, so the radio drops stale copies.
    #[arg(long)]
    pub hp_unnumbered: bool,
}

impl Target {
    pub fn radio(&self) -> Result<Radio, (u8, String)> {
        let ip: IpAddr = resolve(&self.host, 0).map_err(|e| (exit::USAGE, e))?.ip();
        Ok(Radio { ip, offset: self.port_offset })
    }

    /// A session on `sock` to this target, numbered or not as asked.
    pub fn session(&self, sock: std::net::UdpSocket) -> Result<Session, (u8, String)> {
        let mut s = Session::new(sock, self.radio()?);
        s.hp_numbered = !self.hp_unnumbered;
        Ok(s)
    }
}

#[derive(Subcommand)]
pub enum P2Cmd {
    /// Read read-only registers (Table B8-2), without a session (B8.4a, B8.5).
    Regs {
        #[command(flatten)]
        target: Target,
        /// Register names or hex addresses; read-only ones only.
        #[arg(required = true, value_name = "REG")]
        regs: Vec<String>,
        /// How long to wait for the answers, in seconds.
        #[arg(long, default_value_t = 2.0, value_name = "S")]
        wait: f64,
    },
    /// Run a receive-only session for a while (B5): set-up packets, run, keepalive, stop.
    /// Shows the registers pushed, the High Priority status and the DDC0 packets. Never arms
    /// or keys.
    Session {
        #[command(flatten)]
        target: Target,
        /// How long the session runs, in seconds.
        #[arg(long, default_value_t = 3.0, value_name = "S")]
        seconds: f64,
        /// Enable DDC0 at this rate in ksps (B6.7); without it DDC0 stays disabled.
        #[arg(long, value_name = "KSPS")]
        rate: Option<u16>,
        /// DDC0 frequency in Hz (B6.8).
        #[arg(long, default_value_t = 7_100_000, value_name = "HZ")]
        freq: u64,
        /// Pause between the set-up packets and the run bit, in ms ([P2] orders nothing
        /// between ports).
        #[arg(long, default_value_t = 50, value_name = "MS")]
        setup_gap: u64,
        /// Print every register pair as it arrives, with the time since the start (stderr).
        #[arg(long)]
        trace: bool,
    },
}

pub fn run(json: bool, policy: Policy, cmd: &P2Cmd) -> Outcome {
    let sock = transport::bind(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    if sock.local_addr().is_ok_and(|a| a.port() == 7250) {
        return Err((exit::USAGE, "refusing local port 7250: the radio drops register packets from it (B8.5)".into()));
    }
    match cmd {
        P2Cmd::Regs { target, regs: names, wait } => {
            let radio = target.radio()?;
            let mut addrs = Vec::new();
            for n in names {
                let a = regs::parse(n).ok_or((exit::USAGE, format!("{n}: not a register name or hex address")))?;
                if !regs::is_read_only(a) {
                    return Err((exit::USAGE, format!("{n}: not read-only; reading it would write it (B8.4a)")));
                }
                addrs.push(a);
            }
            let got = session::read_registers(&sock, radio, &addrs, Duration::from_secs_f64(wait.max(0.1))).map_err(|e| (exit::ERROR, e.to_string()))?;
            print_registers(json, &got);
            if got.len() < addrs.len() {
                let missing: Vec<String> = addrs.iter().filter(|a| !got.contains_key(a)).map(|a| format!("0x{a:04x}")).collect();
                return Err((exit::NO_REPLY, format!("no answer for {}", missing.join(", "))));
            }
            Ok(exit::OK)
        }
        P2Cmd::Session { target, seconds, rate, freq, setup_gap, trace } => {
            let mut s = target.session(sock)?;
            s.setup_gap = Duration::from_millis(*setup_gap);
            let r = session_run(&mut s, *seconds, *rate, *freq, *trace);
            let stop = s.stop();
            let report = r.map_err(|e| (exit::ERROR, e.to_string()))?;
            stop.map_err(|e| (exit::ERROR, format!("stop not sent: {e}")))?;
            report.print(json, &s.registers);
            if report.registers == 0 && report.hp == 0 {
                return Err((exit::NO_REPLY, "no packet from the radio during the session".into()));
            }
            Ok(exit::OK)
        }
    }
}

#[derive(Default)]
struct Report {
    registers: u32,
    hp: u32,
    hp_last: Option<HpStatus>,
    ddc: u32,
    samples: u64,
    ddc_gaps: u32,
    other: u32,
}

impl Report {
    fn print(&self, json: bool, regs_seen: &BTreeMap<u16, u32>) {
        if json {
            let mut o = Json::obj()
                .raw("register_packets", self.registers)
                .raw("hp_status_packets", self.hp)
                .raw("ddc_packets", self.ddc)
                .raw("ddc_samples", self.samples)
                .raw("ddc_sequence_gaps", self.ddc_gaps)
                .raw("other_packets", self.other);
            if let Some(h) = self.hp_last {
                o = o.raw("hp_forward_power", h.forward_power).raw("hp_reverse_power", h.reverse_power).raw("hp_supply", h.supply);
            }
            println!("{}", o.raw("registers", registers_json(regs_seen)).end());
            return;
        }
        println!("register packets   {}", self.registers);
        println!("HP status packets  {}", self.hp);
        if let Some(h) = self.hp_last {
            println!("  last raw words   forward {} reverse {} exciter {} supply {} ADC0 max {}{}", h.forward_power, h.reverse_power, h.exciter_power, h.supply, h.adc0_max, if h.adc0_overload { " OVERLOAD" } else { "" });
        }
        println!("DDC0 packets       {} ({} samples, {} sequence gaps)", self.ddc, self.samples, self.ddc_gaps);
        if self.other > 0 {
            println!("other packets      {}", self.other);
        }
        print_registers(false, regs_seen);
    }
}

fn session_run(s: &mut Session, seconds: f64, rate: Option<u16>, freq: u64, trace: bool) -> std::io::Result<Report> {
    let t0 = Instant::now();
    s.start(Setup { hw_timer: true, ddc0_rate: rate, ddc0_hz: freq })?;
    let mut rep = Report::default();
    let mut next_seq: Option<u32> = None;
    let end = Instant::now() + Duration::from_secs_f64(seconds.max(0.0));
    s.pump(end, &mut |i| match i {
        Incoming::Registers(pairs) => {
            rep.registers += 1;
            if trace {
                for (a, v) in pairs.iter().filter(|p| p.0 > 0x00FF) {
                    eprintln!("{:>8.1} ms  0x{a:04x} {:<16} {}", t0.elapsed().as_secs_f64() * 1e3, regs::name(*a).unwrap_or("-"), regs::describe(*a, *v));
                }
            }
        }
        Incoming::HpStatus(h) => {
            rep.hp += 1;
            rep.hp_last = Some(*h);
        }
        Incoming::Ddc(d) => {
            rep.ddc += 1;
            rep.samples += d.samples.len() as u64;
            if next_seq.is_some_and(|n| n != d.seq) {
                rep.ddc_gaps += 1;
            }
            next_seq = Some(d.seq.wrapping_add(1));
        }
        Incoming::Other { .. } => rep.other += 1,
    })?;
    Ok(rep)
}

fn registers_json(got: &BTreeMap<u16, u32>) -> String {
    Json::array(got.iter().map(|(a, v)| {
        Json::obj().s("address", &format!("0x{a:04x}")).s("name", regs::name(*a).unwrap_or("")).raw("value", v).s("meaning", &regs::describe(*a, *v)).end()
    }))
}

fn print_registers(json: bool, got: &BTreeMap<u16, u32>) {
    if json {
        println!("{}", registers_json(got));
        return;
    }
    for (a, v) in got {
        println!("0x{a:04x} {:<18} 0x{v:08x}  {}", regs::name(*a).unwrap_or("-"), regs::describe(*a, *v));
    }
}
