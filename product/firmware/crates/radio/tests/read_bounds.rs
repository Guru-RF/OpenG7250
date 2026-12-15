// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The read bounds of ports 1027 (0054 item 2) and 1029 (0141 item 2), as spec bca3978f reads
//! them: with packets at least 1 ms apart and two held by each socket, no packet is lost; a
//! third fits only once the first has been read out, so each packet is out within 2 ms of its
//! arrival, its read included.
//!
//! A model of the net loop's order around the DDC0 slot (board net.rs, pinned as text by layout
//! tests/forbidden.rs): a check (read_hp) empties 1027, then reads 1029 one datagram at a time
//! with 1027 emptied again after each; the DDC0 slot (one packet, ddc::DDC0_PER_SLOT) runs only
//! after a check that found both sockets empty, and a check follows it. SPI times are
//! ddc::PACKET_SPI_US, DATAGRAM_SPI_US, HP_READ_US and CHECK_US at 16 MHz; a socket's room is
//! freed when its read ends. The DDC0 ring always holds a packet (the worst case for the reads).
//! Not in the emulator keying build, which reads whole High Priority packets and runs no DDC0
//! (ddc::DDC0_PER_SLOT).
#![cfg(not(feature = "emu-keys"))]

use g7250_radio::ddc::{CHECK_US, DATAGRAM_SPI_US, HP_READ_US, PACKET_SPI_US};

/// One socket of two datagrams: arrivals in time order, a drop when both places are taken.
struct Socket {
    arrivals: Vec<u64>,
    next: usize,
    held: Vec<u64>,
    dropped: u32,
}

impl Socket {
    fn new(arrivals: Vec<u64>) -> Self {
        Socket { arrivals, next: 0, held: Vec::new(), dropped: 0 }
    }
    /// Arrivals up to `t` (a read frees its place at its end, so this runs before the pop).
    fn arrive(&mut self, t: u64) {
        while self.next < self.arrivals.len() && self.arrivals[self.next] <= t {
            if self.held.len() >= 2 {
                self.dropped += 1;
            } else {
                self.held.push(self.arrivals[self.next]);
            }
            self.next += 1;
        }
    }
}

struct Loop {
    t: u64,
    duc: Socket,
    hp: Socket,
    /// The DDC0 slot only after an empty check (the board's rule); false: after every check.
    gated: bool,
    /// Work of other entries between two checks in every round, µs.
    other_us: u64,
}

impl Loop {
    fn work(&mut self, us: u64) {
        self.t += us;
        self.duc.arrive(self.t);
        self.hp.arrive(self.t);
    }
    /// read_1027: 1027 emptied, two datagrams at most. True if one was read.
    fn read_1027(&mut self) -> bool {
        self.work(CHECK_US);
        let mut n = 0;
        while !self.hp.held.is_empty() && n < 2 {
            self.work(HP_READ_US);
            self.hp.held.remove(0);
            n += 1;
        }
        n > 0
    }
    /// read_hp: 1027, then 1029 one datagram at a time with 1027 after each (two at most).
    fn check(&mut self) -> bool {
        let mut any = self.read_1027();
        for _ in 0..2 {
            self.work(CHECK_US);
            if self.duc.held.is_empty() {
                break;
            }
            self.work(DATAGRAM_SPI_US);
            self.duc.held.remove(0);
            any = true;
            any |= self.read_1027();
        }
        any
    }
    fn run(&mut self, until: u64) {
        while self.t < until {
            let busy = self.check();
            if !self.gated || !busy {
                self.work(PACKET_SPI_US);
            }
            if self.other_us > 0 {
                self.work(self.other_us);
            }
        }
    }
}

/// Drops on 1029 and 1027 over `phases` of each schedule's start.
fn drops(duc: impl Fn(u64) -> Vec<u64>, hp: impl Fn(u64) -> Vec<u64>, phases: impl Iterator<Item = (u64, u64)> + Clone, gated: bool, other_us: u64) -> (u32, u32) {
    let mut worst = (0, 0);
    for (a, h) in phases {
        let mut l = Loop { t: 0, duc: Socket::new(duc(a)), hp: Socket::new(hp(h)), gated, other_us };
        l.run(80_000);
        worst = (worst.0.max(l.duc.dropped), worst.1.max(l.hp.dropped));
    }
    worst
}

fn every(period: u64, n: u64) -> impl Fn(u64) -> Vec<u64> {
    move |p| (0..n).map(|k| p + k * period).collect()
}

fn none(_: u64) -> Vec<u64> {
    Vec::new()
}

fn phases(span: u64, step: u64) -> impl Iterator<Item = (u64, u64)> + Clone {
    (0..span).step_by(step as usize).map(|p| (p, p))
}

#[test]
fn ducs_1_ms_apart_lose_nothing_while_ddc0_runs_between_empty_checks_0141_t_b10_54() {
    // 0141 item 2: any sequence at least 1 ms apart, here without end, at every phase.
    assert_eq!(drops(every(1000, 60), none, phases(1000, 7), true, 0), (0, 0));
    // Two back to back, no third within 2.5 ms (0141 item 1).
    let pairs = |p: u64| (0..20).flat_map(|k| [p + k * 2500, p + k * 2500 + 1]).collect::<Vec<_>>();
    assert_eq!(drops(pairs, none, phases(2500, 11), true, 0), (0, 0));
}

#[test]
fn high_priority_packets_1_ms_apart_lose_nothing_while_ddc0_runs_between_empty_checks_0054_t_b5_20() {
    // 0054 item 2 and T-B5-20: 20 High Priority packets 1 ms apart, and a stream without end.
    assert_eq!(drops(none, every(1000, 20), phases(1000, 7), true, 0), (0, 0));
    assert_eq!(drops(none, every(1000, 60), phases(1000, 7), true, 0), (0, 0));
}

#[test]
fn duc_i_q_at_192_ksps_with_a_high_priority_burst_1_ms_apart_loses_nothing() {
    // DUC I&Q at 192 kS/s (one packet every 1.25 ms) and T-B5-20's burst, at all relative phases.
    let both = (0..1250).step_by(13).flat_map(|a| (0..1000).step_by(37).map(move |h| (a, h)));
    assert_eq!(drops(every(1250, 40), every(1000, 20), both, true, 0), (0, 0));
}

#[test]
fn without_the_empty_check_gate_a_ddc0_packet_in_every_round_loses_ducs_1_ms_apart() {
    // The rule matters: a DDC0 packet after every check, as an uncapped or ungated slot would
    // put it, leaves a 1029 packet more than 2 ms in its socket (spec bca3978f's p0, p1, p2).
    let (duc, _) = drops(every(1000, 60), none, phases(1000, 7), false, 0);
    assert!(duc > 0);
}
