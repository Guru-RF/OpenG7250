// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! `g7250ctl p2 ...`: the level-1 P2 host client (spec part B).

use std::collections::BTreeMap;
use std::net::IpAddr;
use std::time::{Duration, Instant};

use clap::{Args, Subcommand};
use g7250ctl::p2::packets::HpStatus;
use g7250ctl::measure::capture;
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
    /// Send every High Priority packet with number 0, as plain openHPSDR P2 does (unnumbered mode,
    /// B11.6a). By default they are numbered from 1, so the radio drops stale copies.
    #[arg(long)]
    pub hp_unnumbered: bool,
}

impl Target {
    pub fn radio(&self) -> Result<Radio, (u8, String)> {
        let ip: IpAddr = resolve(&self.host, 0).map_err(|e| (exit::USAGE, e))?.ip();
        Ok(Radio { ip, offset: self.port_offset })
    }

    /// A session on `sock` to this target, numbered or not as asked. Another host's running
    /// session is not taken over: on fw/v2 any C&C packet from another IP:port takes the session,
    /// so the IDENTIFY owner (tag 14) is read first, over the same socket, and a session that
    /// runs refuses the start. A target with no management answer gets a note.
    pub fn session(&self, sock: std::net::UdpSocket) -> Result<Session, (u8, String)> {
        let radio = self.radio()?;
        let mut c = g7250ctl::transport::Client::with_socket(sock.try_clone().map_err(|e| (exit::ERROR, e.to_string()))?).map_err(|e| (exit::ERROR, e.to_string()))?;
        c.policy.interval = std::time::Duration::from_millis(150);
        c.policy.retransmits = 2;
        match g7250ctl::reads::identify(&mut c, radio.addr(7251)) {
            Ok(a) => {
                let i = g7250_proto::mgmt::payload::Identify::decode(&a.payload).expect("checked by reads::identify");
                if i.owner != ([0; 4], 0) {
                    let o = i.owner.0;
                    return Err((exit::STATUS, format!("a P2 session runs (owner {}.{}.{}.{}:{}): end it first; starting one would take it over", o[0], o[1], o[2], o[3], i.owner.1)));
                }
            }
            Err(e) => eprintln!("note: the session owner not checked (no IDENTIFY answer: {e})"),
        }
        drop(c);
        let mut s = Session::new(sock, radio);
        s.hp_numbered = !self.hp_unnumbered;
        Ok(s)
    }
}

#[derive(Subcommand)]
pub enum P2Cmd {
    /// DDC0 receive check (T-B6-08), read-only: at each offered rate, the packet rate against
    /// rate / 238 per second, and the sequence gaps, losses and reorders over --seconds. Uses
    /// a receive session; never arms or keys.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl p2 rate HOST --seconds 10")]
    Rate {
        #[command(flatten)]
        target: Target,
        /// Capture time per rate, in seconds.
        #[arg(long, default_value_t = 5.0, value_name = "S")]
        seconds: f64,
        /// Rates in ksps to check; by default every rate the capability record offers.
        #[arg(long = "rate", value_name = "KSPS")]
        rates: Vec<u16>,
        /// Allowed deviation of the packet rate, in per cent.
        #[arg(long, default_value_t = 1.0, value_name = "PCT")]
        tolerance: f64,
        /// DDC0 frequency in Hz (B6.8).
        #[arg(long, default_value_t = 7_100_000, value_name = "HZ")]
        freq: u64,
    },
    /// Select the antenna connector: `ANT_SELECT` 0x0501 (0099), in a session of its
    /// own, then `ANT_STATE`. Refused until P-ANT-1 is set (record antennas bit 8) and while
    /// keyed. The choice is kept for this host until another host starts a session.
    Antenna {
        #[command(flatten)]
        target: Target,
        /// The connector, from 1 (the record's `antennas` gives how many there are).
        #[arg(value_parser = clap::value_parser!(u8).range(1..))]
        connector: u8,
    },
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
    /// Put the ATU in line or bypass it: `ATU_MODE` 0x0402 (0100), in a session of its
    /// own, then `ATU_STATE`. Refused until P-ATU-1 is set, while keyed and during a tune cycle.
    /// In line uses the tuned state stored for the frequency in use, else bypass (0103).
    Atu {
        #[command(flatten)]
        target: Target,
        /// `in` (in line) or `out` (bypass).
        #[arg(value_parser = ["in", "out"])]
        mode: String,
    },
    /// Run a receive-only session for a while (B5): set-up packets, run, keepalive, stop.
    /// Shows the registers pushed, the High Priority status and the DDC0 packets. Never arms
    /// or keys.
    #[command(after_help = "Example (RUNBOOK):\n  g7250ctl p2 session HOST --seconds 70")]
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
        /// Pause between the set-up packets and the run bit, in ms (openHPSDR P2 orders nothing
        /// between ports).
        #[arg(long, default_value_t = 50, value_name = "MS")]
        setup_gap: u64,
        /// Print every register pair as it arrives, with the time since the start (stderr).
        #[arg(long)]
        trace: bool,
    },
    /// Set the receive front end (0101) in a session of its own, then show
    /// `FRONTEND_STATE`: the step attenuator by High Priority byte 1443 (the nearest step once
    /// P-RF-4 is set, ignored before) and the preamplifier by `RX_PREAMP` 0x0600 (group 6, absent
    /// until P-RF-4). Both are kept for this host until another host starts a session.
    #[command(group = clap::ArgGroup::new("what").required(true).multiple(true).args(["att", "preamp"]))]
    Frontend {
        #[command(flatten)]
        target: Target,
        /// Attenuation of ADC0 in dB, 0 to 31 ([P2]).
        #[arg(long, value_name = "DB", value_parser = clap::value_parser!(u8).range(0..=31))]
        att: Option<u8>,
        /// The preamplifier.
        #[arg(long, value_parser = ["on", "off"])]
        preamp: Option<String>,
    },
}

pub fn run(json: bool, policy: Policy, cmd: &P2Cmd) -> Outcome {
    let sock = transport::bind(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    if sock.local_addr().is_ok_and(|a| a.port() == 7250) {
        return Err((exit::USAGE, "refusing local port 7250: the radio drops register packets from it (B8.5)".into()));
    }
    match cmd {
        P2Cmd::Rate { target, seconds, rates, tolerance, freq } => {
            drop(sock);
            rate_cmd(policy, target, *seconds, rates, *tolerance, *freq)
        }
        P2Cmd::Antenna { target, connector } => {
            let n = *connector as u32;
            let mut s = target.session(sock)?;
            let (a, shown) = session::write_once(&mut s, regs::ANT_SELECT, n, &[regs::ANT_STATE], Duration::from_secs(2)).map_err(|e| (exit::ERROR, e.to_string()))?;
            let r = regs::write_outcome(regs::ANT_SELECT, n, &a, &|r| antenna_refusal(r, n));
            if let (Ok(line), false) = (&r, json) {
                println!("{line}");
            }
            print_registers(json, &shown);
            r.map(|_| exit::OK)
        }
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
            let (got, absent) = session::read_registers_known(&sock, radio, &addrs, Duration::from_secs_f64(wait.max(0.1))).map_err(|e| (exit::ERROR, e.to_string()))?;
            print_registers(json, &got);
            for a in &absent {
                // A record field beyond cap_length, or an address answered UNKNOWN_ADDRESS: the
                // radio does not have it (B4.8 rule 2), so no value is shown.
                if json {
                    println!("{{\"address\":\"0x{a:04x}\",\"absent\":true}}");
                } else {
                    println!("0x{a:04x} {:<18} absent (not in this radio's record or register map)", regs::name(*a).unwrap_or("-"));
                }
            }
            if got.len() + absent.len() < addrs.len() {
                let missing: Vec<String> = addrs.iter().filter(|a| !got.contains_key(a) && !absent.contains(a)).map(|a| format!("0x{a:04x}")).collect();
                return Err((exit::NO_REPLY, format!("no answer for {}", missing.join(", "))));
            }
            Ok(exit::OK)
        }
        P2Cmd::Atu { target, mode } => {
            let v = (mode == "in") as u32;
            let mut s = target.session(sock)?;
            let (a, shown) = session::write_once(&mut s, regs::ATU_MODE, v, &[regs::ATU_STATE], Duration::from_secs(2)).map_err(|e| (exit::ERROR, e.to_string()))?;
            let r = regs::write_outcome(regs::ATU_MODE, v, &a, &atu_refusal);
            if let (Ok(line), false) = (&r, json) {
                println!("{line}");
            }
            print_registers(json, &shown);
            r.map(|_| exit::OK)
        }
        P2Cmd::Session { target, seconds, rate, freq, setup_gap, trace } => {
            let radio = target.radio()?;
            let rx_lost_before = rx_lost(&sock, radio);
            let probe = sock.try_clone().map_err(|e| (exit::ERROR, e.to_string()))?;
            let mut s = target.session(sock)?;
            s.setup_gap = Duration::from_millis(*setup_gap);
            let r = session_run(&mut s, *seconds, *rate, *freq, *trace);
            let stop = s.stop();
            let mut report = r.map_err(|e| (exit::ERROR, e.to_string()))?;
            stop.map_err(|e| (exit::ERROR, format!("stop not sent: {e}")))?;
            report.rx_lost = (rx_lost_before, rx_lost(&probe, radio));
            report.print(json, &s.registers);
            if report.registers == 0 && report.hp == 0 {
                return Err((exit::NO_REPLY, "no packet from the radio during the session".into()));
            }
            Ok(exit::OK)
        }
        P2Cmd::Frontend { target, att, preamp } => frontend_cmd(json, target, sock, *att, preamp.as_deref().map(|p| (p == "on") as u32)),
    }
}

/// The operator's words for a refused `ANT_SELECT` (0099).
fn antenna_refusal(reason: u8, n: u32) -> Option<String> {
    Some(match reason {
        2 => "antenna selection is not available until P-ANT-1 (the antenna latch) is set; record antennas bit 8 is 0 until then".into(),
        3 => "another host owns the session".into(),
        4 => format!("there is no connector {n} (the record's antennas gives how many)"),
        8 => "the radio is keyed: the antenna is an RF-path relay and changes only while unkeyed (A3.9)".into(),
        _ => return None,
    })
}

#[derive(Default)]
struct Report {
    registers: u32,
    hp: u32,
    hp_last: Option<HpStatus>,
    ddc: u32,
    samples: u64,
    ddc_seq: g7250ctl::p2::ddcseq::Tracker,
    other: u32,
    /// `status_fill` of the record (B4.8); `None` if it could not be read.
    fill: Option<u32>,
    /// `GET_STATS` `rx_lost` before the start and after the stop (Table M-6, 0130).
    rx_lost: (Option<u64>, Option<u64>),
}

/// `GET_STATS` `rx_lost` (Table M-6, 0130) over `sock`; `None` without an answer or the name.
fn rx_lost(sock: &std::net::UdpSocket, radio: Radio) -> Option<u64> {
    let mut c = transport::Client::with_socket(sock.try_clone().ok()?).ok()?;
    c.policy.interval = Duration::from_millis(150);
    c.policy.retransmits = 2;
    let a = g7250ctl::reads::call(&mut c, radio.addr(7251), g7250_proto::mgmt::Command::GetStats, &[]).ok()?;
    g7250ctl::p2::ddcseq::rx_lost_of(&a.payload)
}

impl Report {
    fn print(&self, json: bool, regs_seen: &BTreeMap<u16, u32>) {
        if json {
            let mut o = Json::obj()
                .raw("register_packets", self.registers)
                .raw("hp_status_packets", self.hp)
                .raw("ddc_packets", self.ddc)
                .raw("ddc_samples", self.samples)
                .raw("ddc_sequence_gaps", self.ddc_seq.gaps)
                .raw("ddc_numbers_skipped", self.ddc_seq.lost)
                .raw("ddc_late_packets", self.ddc_seq.late)
                .raw("ddc_counter_restarts", self.ddc_seq.restarts)
                .raw("ddc_overrun_flags", self.ddc_seq.overrun_flags)
                .raw("ddc_unintended_gaps", self.ddc_seq.unintended_gaps)
                .raw("ddc_unintended_lost", self.ddc_seq.unintended_lost)
                .raw("ddc_planned_gaps", self.ddc_seq.planned_gaps)
                .raw("ddc_planned_skipped", self.ddc_seq.planned_skipped)
                .raw("ddc_gaps_not_judged", self.ddc_seq.undecided().0)
                .raw("rx_lost_before", self.rx_lost.0.map_or("null".into(), |v| v.to_string()))
                .raw("rx_lost_after", self.rx_lost.1.map_or("null".into(), |v| v.to_string()))
                .raw("other_packets", self.other);
            if let Some(h) = self.hp_last {
                // A field the firmware does not fill (B4.8 status_fill) is null, not 0.
                let w = |v: u16, i: usize| if self.filled(i) { v.to_string() } else { "null".into() };
                o = o.raw("hp_forward_power", w(h.forward_power, 0)).raw("hp_reverse_power", w(h.reverse_power, 1)).raw("hp_supply", w(h.supply, 3));
            }
            println!("{}", o.raw("registers", registers_json(regs_seen)).end());
            return;
        }
        println!("register packets   {}", self.registers);
        println!("HP status packets  {}", self.hp);
        if let Some(h) = self.hp_last {
            let w = |v: u16, i: usize| if self.filled(i) { v.to_string() } else { "not filled".into() };
            let overload = if self.fill.is_some_and(|f| f >> capture::OVERLOAD_FILL_BIT & 1 == 0) {
                ", overload not read"
            } else if h.adc0_overload {
                " OVERLOAD"
            } else {
                ""
            };
            println!(
                "  last raw words   forward {} reverse {} exciter {} supply {} ADC0 max {}{overload}",
                w(h.forward_power, 0),
                w(h.reverse_power, 1),
                w(h.exciter_power, 2),
                w(h.supply, 3),
                w(h.adc0_max, 4)
            );
        }
        println!("DDC0 packets       {} ({} samples, {})", self.ddc, self.samples, self.ddc_seq.text());
        println!("{}", g7250ctl::p2::ddcseq::rx_lost_line(self.ddc_seq.unintended_lost, self.rx_lost.0, self.rx_lost.1));
        if self.other > 0 {
            println!("other packets      {}", self.other);
        }
        print_registers(false, regs_seen);
    }
}

impl Report {
    /// Whether word `i` of `capture::WORDS` is filled (unknown: as before, filled).
    fn filled(&self, i: usize) -> bool {
        self.fill.is_none_or(|f| f >> capture::WORD_FILL_BIT[i] & 1 == 1)
    }
}

fn session_run(s: &mut Session, seconds: f64, rate: Option<u16>, freq: u64, trace: bool) -> std::io::Result<Report> {
    let t0 = Instant::now();
    s.start(Setup { hw_timer: true, ddc0_rate: rate, ddc0_hz: freq })?;
    let mut rep = Report::default();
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
            rep.ddc_seq.status(h);
        }
        Incoming::Ddc(d) => {
            rep.ddc += 1;
            rep.samples += d.samples.len() as u64;
            rep.ddc_seq.ddc(d.seq);
        }
        Incoming::Other { .. } => rep.other += 1,
    })?;
    rep.fill = capture::status_fill(s)?;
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

/// `p2 frontend`: byte 1443 with the run bit, `RX_PREAMP` as the owner, `FRONTEND_STATE`, stop.
fn frontend_cmd(json: bool, target: &Target, sock: std::net::UdpSocket, att: Option<u8>, preamp: Option<u32>) -> Outcome {
    let mut s = target.session(sock)?;
    let wait = Duration::from_secs(2);
    let r = (|| -> std::io::Result<_> {
        if let Some(db) = att {
            s.set_att0(db)?;
        }
        s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 7_100_000 })?;
        let a = match preamp {
            Some(v) => Some(s.write_answered(regs::RX_PREAMP, v, wait)?),
            None => {
                if s.wait_register(regs::TX_ARM_TOKEN, Instant::now() + wait, &|t| t != 0)?.is_none() {
                    return Err(std::io::Error::new(std::io::ErrorKind::TimedOut, "no TX_ARM_TOKEN from the radio: the session is not up"));
                }
                None
            }
        };
        Ok((a, s.read_ro(&[regs::FRONTEND_STATE], Duration::from_millis(600))?))
    })();
    let stop = s.stop();
    let (a, shown) = r.map_err(|e| (exit::ERROR, e.to_string()))?;
    stop.map_err(|e| (exit::ERROR, format!("stop not sent: {e}")))?;
    let outcome = a.map(|a| regs::write_outcome(regs::RX_PREAMP, preamp.unwrap_or(0), &a, &frontend_refusal)).transpose();
    if !json {
        if let Some(db) = att {
            println!("byte 1443: {db} dB asked (the nearest step once P-RF-4 is set; ignored before)");
        }
        if let Ok(Some(line)) = &outcome {
            println!("{line}");
        }
        if shown.is_empty() {
            println!("FRONTEND_STATE: no answer (group 6 is absent until P-RF-4 is set; record regmap_groups bit 6)");
        }
    }
    print_registers(json, &shown);
    outcome.map(|_| exit::OK)
}

/// The operator's words for a refused `RX_PREAMP` (0101).
fn frontend_refusal(reason: u8) -> Option<String> {
    Some(match reason {
        1 => "the front-end registers (group 6) are absent until P-RF-4 is set; record regmap_groups bit 6 is 0 until then".into(),
        3 => "another host owns the session".into(),
        4 => "not a setting (0 off, 1 on)".into(),
        8 => "the radio is keyed: the preamplifier is an RF-path change and is refused while keyed (A3.9)".into(),
        _ => return None,
    })
}

fn rate_cmd(policy: Policy, target: &Target, seconds: f64, asked: &[u16], tolerance: f64, freq: u64) -> Outcome {
    use g7250ctl::measure::rate::{self, RateStats};
    let radio = target.radio()?;
    // The record says whether DDC0 is offered (streams bit 0) and at which rates (ddc_rates).
    let record = {
        let sock = g7250ctl::caps::socket_on(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
        let mut skipped = g7250ctl::caps::Skipped::default();
        g7250ctl::caps::request(&sock, radio.addr(7250), g7250ctl::caps::INTERVAL, g7250ctl::caps::TRIES, &mut skipped).map_err(|e| (exit::NO_REPLY, e.to_string()))?
    };
    let streams = record.get(0x0C).unwrap_or(0);
    let offered = rate::offered(record.get(0x10).unwrap_or(0));
    if streams & 1 == 0 {
        println!("DDC0 is not offered by this firmware (record streams bit 0 = 0; B6.1, P-RX-2): STOP");
        return Err((exit::STATUS, "DDC0 not offered".into()));
    }
    if let Some(r) = asked.iter().find(|r| !offered.contains(r)) {
        return Err((exit::USAGE, format!("{r} ksps is not offered (ddc_rates: {offered:?})")));
    }
    let rates = if asked.is_empty() { offered } else { asked.to_vec() };
    let io = |e: std::io::Error| (exit::ERROR, e.to_string());
    let sock = transport::bind(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    let mut s = target.session(sock)?;
    s.start(Setup { hw_timer: true, ddc0_rate: rates.first().copied(), ddc0_hz: freq }).map_err(io)?;
    let mut all_ok = true;
    for &r in &rates {
        s.set_ddc0_rate(Some(r)).map_err(io)?;
        s.pump(Instant::now() + Duration::from_millis(300), &mut |_| {}).map_err(io)?;
        let st = s.read_ro(&[regs::STREAM_STATUS], Duration::from_millis(600)).map_err(io)?;
        match st.get(&regs::STREAM_STATUS).map(|v| *v as u8) {
            Some(b) if b & 0x80 != 0 => {}
            other => {
                all_ok = false;
                let why = other.map(|b| regs::stream_reason(b & 0x7F)).unwrap_or("no STREAM_STATUS answer");
                println!("{r:>4} ksps: DDC0 does not run ({why}): STOP");
                continue;
            }
        }
        let mut stats = RateStats::default();
        s.pump(Instant::now() + Duration::from_secs_f64(seconds.max(0.5)), &mut |i| {
            if let Incoming::Ddc(d) = i {
                stats.add(d.seq, d.samples.len(), Instant::now());
            }
        })
        .map_err(io)?;
        let (ok, line) = rate::verdict(r, &stats, tolerance);
        all_ok &= ok;
        println!("{line}");
        if !ok {
            println!("           {}; repeat once before a rate STOP counts (RUNBOOK)", g7250ctl::hostload::text());
        }
    }
    s.stop().map_err(io)?;
    if all_ok { Ok(exit::OK) } else { Err((exit::STATUS, "T-B6-08 not met".into())) }
}

/// The operator's words for a refused `ATU_MODE` (0100).
fn atu_refusal(reason: u8) -> Option<String> {
    Some(match reason {
        3 => "another host owns the session".into(),
        4 => "not a mode (0 bypass, 1 in line)".into(),
        8 => "the radio is keyed or a tune cycle runs: the ATU in/out relay changes only while unkeyed (A3.9)".into(),
        11 => "the ATU is not usable until P-ATU-1 (its latches) is set; ATU_STATE stays 5 until then".into(),
        _ => return None,
    })
}
