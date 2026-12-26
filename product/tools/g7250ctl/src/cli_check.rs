// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! `g7250ctl check <host>`: the read-only first-power-up check for the open firmware on a radio.
//! It runs the no-keying parts of tests/live.rs and prints one pass, note or STOP line each:
//! management, P2 discovery, the capability record, registers, a receive session with
//! WATCHDOG_STATE, and the arm refusal. It never arms: the refusal is tried only while the record
//! says TX is not calibrated (tx bit 4 = 0), when every arm must be refused (B10.2 item 3).

use std::time::{Duration, Instant};

use g7250_proto::mgmt::payload::Identify;
use g7250ctl::p2::regs;
use g7250ctl::p2::session::{self, Incoming, Setup};
use g7250ctl::p2::timeline::Timeline;
use g7250ctl::transport::{self, Client, Policy};
use g7250ctl::{caps, discover, exit, reads, render};

use crate::cli_p2::Target;
use crate::Outcome;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Level {
    Pass,
    Note,
    Stop,
}

struct Report<'a> {
    lines: Vec<(Level, String)>,
    /// Where each line goes: stdout for `check`, the bundle for `report`.
    out: &'a mut dyn FnMut(&str),
}

impl Report<'_> {
    fn add(&mut self, level: Level, text: impl Into<String>) {
        let text = text.into();
        let tag = match level {
            Level::Pass => "pass",
            Level::Note => "note",
            Level::Stop => "STOP",
        };
        (self.out)(&format!("{tag:<4}  {text}"));
        self.lines.push((level, text));
    }
    fn check(&mut self, ok: bool, text: impl Into<String>) -> bool {
        self.add(if ok { Level::Pass } else { Level::Stop }, text);
        ok
    }
    fn stops(&self) -> usize {
        self.lines.iter().filter(|l| l.0 == Level::Stop).count()
    }
}

pub fn run(policy: Policy, target: &Target) -> Outcome {
    let stops = collect(policy, target, &mut |l| println!("{l}"))?;
    if stops == 0 { Ok(exit::OK) } else { Err((exit::STATUS, format!("{stops} STOP"))) }
}

/// Run the check, giving each line and the closing line to `out`; the number of STOP lines.
pub fn collect(policy: Policy, target: &Target, out: &mut dyn FnMut(&str)) -> Result<usize, (u8, String)> {
    let mut r = Report { lines: Vec::new(), out };
    steps(policy, target, &mut r)?;
    let stops = r.stops();
    (r.out)(&if stops == 0 { "check passed: no STOP".to_string() } else { format!("check: {stops} STOP line(s); do not go on before each is understood") });
    Ok(stops)
}

fn steps(policy: Policy, target: &Target, r: &mut Report) -> Result<(), (u8, String)> {
    let radio = target.radio()?;
    let io = |e: std::io::Error| (exit::ERROR, e.to_string());

    // 1. Management: IDENTIFY (A1.5).
    let mut c = Client::on_port(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    c.policy = policy;
    let mac;
    let mut session_ok = true;
    match reads::identify(&mut c, radio.addr(7251)) {
        Err(f) => {
            r.add(Level::Stop, format!("management: {f}"));
            return Ok(());
        }
        Ok(a) => {
            let i = Identify::decode(&a.payload).expect("checked by reads::identify");
            mac = i.mac;
            r.add(Level::Pass, format!("management answers: {} {}, uptime {}", String::from_utf8_lossy(i.model), render::mac(&i.mac), render::uptime(i.uptime_ms)));
            r.check(i.integrity[0] == 1, format!("running image {}.{}.{} in slot {}: integrity {}", i.running.major, i.running.minor, i.running.build, if i.running_slot == 2 { "B" } else { "A" }, ["none", "good", "bad"].get(i.integrity[0] as usize).unwrap_or(&"unknown")));
            match i.update_state {
                0 => r.add(Level::Pass, "update state normal"),
                1 => r.add(Level::Note, "update state: trial boot (the new image has not confirmed itself yet)"),
                s => {
                    r.add(Level::Stop, format!("update state {s} ({}): read `g7250ctl logs` first", if s == 2 { "rolled back" } else { "installer" }));
                }
            }
            r.add(Level::Note, format!("reset cause {} (tag 17)", i.reset_cause));
            if i.secret_set {
                r.add(Level::Note, "a secret is set");
            } else {
                r.add(Level::Note, format!("no secret set; first-secret window {}", if i.window.0 { format!("open, {} s left", i.window.1) } else { "closed".into() }));
            }
            r.add(Level::Note, format!("TX calibrated: {} (A1.12)", if i.tx_calibrated { "yes" } else { "no" }));
            if i.ll_unprobed {
                r.add(Level::Note, "the link-local address was taken without a complete probe (tag 24)");
            }
            if i.owner.0 != [0; 4] {
                r.add(Level::Stop, format!("a P2 session runs (owner {}.{}.{}.{}:{}): the session steps are skipped, so as not to take it over", i.owner.0[0], i.owner.0[1], i.owner.0[2], i.owner.0[3], i.owner.1));
                session_ok = false;
            }
        }
    }
    drop(c);

    // 2. P2 discovery (B3).
    let disc = radio.addr(1024);
    match discover::p2_all_on(policy.local_port, &[disc], disc.port(), Duration::from_secs(1), policy.interval, policy.retransmits) {
        Err(e) => {
            r.add(Level::Stop, format!("P2 discovery: {e}"));
        }
        Ok(found) => match found.first() {
            None => {
                r.add(Level::Stop, "P2 discovery: no answer from port 1024");
            }
            Some(f) => {
                r.check(f.reply.is_g7250(), format!("P2 discovery: {}", render::p2_human(f.from, &f.reply)));
                r.check(f.reply.mac == mac, "P2 discovery MAC equals the management MAC");
                if let Some(t) = render::test_build(f.reply.beta) {
                    r.add(Level::Note, format!("{t}: an emulator test build, a measurement build or a beta; its start lines in READ_LOG name which"));
                }
            }
        },
    }

    // 3. Capability record (B4).
    let record_at = Instant::now();
    let record = {
        let sock = caps::socket_on(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
        let mut skipped = caps::Skipped::default();
        caps::request(&sock, radio.addr(7250), caps::INTERVAL, caps::TRIES, &mut skipped)
    };
    let tx_calibrated = match &record {
        Err(e) => {
            r.add(Level::Stop, format!("capability record: {e}"));
            None
        }
        Ok(rec) => {
            let (major, minor) = rec.version();
            r.add(Level::Pass, format!("capability record {major}.{minor}, {} registers", rec.len()));
            let tx = rec.get(0x20).unwrap_or(0);
            r.add(Level::Note, format!("record tx: implemented {}, calibrated {}; streams 0x{:x}", tx & 2 != 0, tx & 16 != 0, rec.get(0x0C).unwrap_or(0)));
            Some(tx & 16 != 0)
        }
    };

    // 4. Registers without a session (B8.4a).
    {
        let sock = transport::bind(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
        let want = [regs::LINK_STATUS, regs::SAFETY_STATE, regs::FAULT_CODE, regs::TX_STATE];
        let got = session::read_registers(&sock, radio, &want, Duration::from_secs(2)).map_err(io)?;
        if r.check(got.len() == want.len(), format!("registers read without a session: {} of {}", got.len(), want.len())) {
            let link = got[&regs::LINK_STATUS];
            r.check(link & 0xFFFF >= 100 && link >> 24 == 0, format!("LINK_STATUS: {}", regs::describe(regs::LINK_STATUS, link)));
            r.check(got[&regs::SAFETY_STATE] == 0, format!("SAFETY_STATE {} (FAULT_CODE {})", got[&regs::SAFETY_STATE], got[&regs::FAULT_CODE]));
            r.check(got[&regs::TX_STATE] & 1 == 0, format!("TX_STATE: {}", regs::describe(regs::TX_STATE, got[&regs::TX_STATE])));
        }
    }
    if !session_ok {
        return Ok(());
    }

    // 5. A receive session (B5): status every 50 ms, the record unasked, the token, the timer.
    // B4.4 item 2 leaves out the unasked record to a destination that got one less than 1 s
    // before, and the CAP_REQUEST answer of step 3 went to this same port: wait it out.
    if let Some(left) = (record_at + Duration::from_millis(1100)).checked_duration_since(Instant::now()) {
        std::thread::sleep(left);
    }
    let sock = transport::bind(policy.local_port).map_err(|e| (exit::ERROR, format!("cannot open a UDP socket: {e}")))?;
    let mut s = target.session(sock)?;
    s.start(Setup { hw_timer: true, ddc0_rate: None, ddc0_hz: 7_100_000 }).map_err(io)?;
    let t0 = Instant::now();
    let (mut status_ms, mut record_pushed) = (Vec::new(), false);
    s.pump(t0 + Duration::from_secs(2), &mut |i| match i {
        Incoming::HpStatus(_) => status_ms.push(t0.elapsed().as_millis() as u64),
        Incoming::Registers(p) => record_pushed |= p.contains(&(0x0000, 0x4737_3235)),
        _ => {}
    })
    .map_err(io)?;
    let t = Timeline { status_ms, taken_over: s.taken_over(), end_ms: t0.elapsed().as_millis() as u64, stopped: false };
    let (ok, line) = status_rate_line(&t, &g7250ctl::hostload::text);
    r.check(ok, line);
    r.check(record_pushed, "session: the capability record came unasked at the start (B4.4)");
    r.check(s.registers.get(&regs::TX_ARM_TOKEN).is_some_and(|t| *t != 0), "session: TX_ARM_TOKEN pushed (B10.2)");
    let w = s.read_ro(&[regs::WATCHDOG_STATE], Duration::from_millis(600)).map_err(io)?.get(&regs::WATCHDOG_STATE).copied();
    r.check(w == Some(3), format!("session: WATCHDOG_STATE {} (written 1, effective 1, B5.6)", w.map(|v| regs::describe(regs::WATCHDOG_STATE, v)).unwrap_or("no answer".into())));

    // 6. The arm refusal, only while TX is not calibrated (then every arm is refused).
    match tx_calibrated {
        Some(false) => {
            let a = s.arm(4, Duration::from_secs(1)).map_err(io)?;
            if a.armed {
                let _ = s.disarm();
                r.add(Level::Stop, "the arm was ACCEPTED although record tx bit 4 is 0: disarmed at once; report this");
            } else {
                let why = regs::arm_reject(a.reject_reason());
                r.check(why == "NOT_CALIBRATED", format!("arm refused: {why} (expected NOT_CALIBRATED while TX is not calibrated)"));
            }
        }
        Some(true) => r.add(Level::Note, "TX is calibrated: the arm refusal is not tried (this check never arms)"),
        None => r.add(Level::Note, "no capability record: the arm refusal is not tried"),
    }
    s.stop().map_err(io)?;
    Ok(())
}

/// The status-rate line of step 5: 30 to 50 packets in 2 s (every 50 ms, B9.4). On a STOP it
/// gives the session's timeline (PLAN 27: a late start, a gap or an early end) and the host's
/// load (`load`), since a busy host also slows the count, and says to repeat the check once
/// (RUNBOOK).
fn status_rate_line(t: &Timeline, load: &dyn Fn() -> String) -> (bool, String) {
    let hp = t.status_ms.len();
    let ok = (30..=50).contains(&hp);
    let mut line = format!("session: {hp} status packets in 2 s (every 50 ms, B9.4)");
    if !ok {
        line.push_str(&format!("; timeline: {}; {}; repeat the check once before this STOP counts", t.text(), load()));
    }
    (ok, line)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rate_stop_names_the_load() {
        let load = || "host load 12.9 (1 min) on 12 logical cores".to_string();
        let every = |n: u64, step: u64| Timeline { status_ms: (0..n).map(|i| 5 + i * step).collect(), end_ms: 2000, ..Default::default() };
        assert_eq!(status_rate_line(&every(40, 50), &load), (true, "session: 40 status packets in 2 s (every 50 ms, B9.4)".into()));
        // A STOP on the count gives the timeline (PLAN 27), then the load.
        let (ok, line) = status_rate_line(&every(14, 50), &load);
        assert!(!ok);
        assert_eq!(line, "session: 14 status packets in 2 s (every 50 ms, B9.4); timeline: 14 status packets: the first 5 ms after the run packet, the last at 655 ms, the longest gap 50 ms; the counting window closed at 2000 ms; host load 12.9 (1 min) on 12 logical cores; repeat the check once before this STOP counts");
        assert!(!status_rate_line(&every(51, 39), &load).0);
        assert!(status_rate_line(&Timeline { end_ms: 2000, ..Default::default() }, &load).1.contains("timeline: no status packet; the counting window closed at 2000 ms"));
    }
}
