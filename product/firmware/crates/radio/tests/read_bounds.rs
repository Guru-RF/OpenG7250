// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The read bounds of ports 1027 (0054 item 2) and 1029 (0141 item 2), as spec bca3978f reads
//! them: with packets at least 1 ms apart and two held by each socket, no packet is lost; a
//! third fits only once the first has been read out, so each packet is out within 2 ms of its
//! arrival, its read included.
//!
//! A model of the net loop's order around the DDC0 slot (board net.rs, pinned as text by layout
//! tests/forbidden.rs): a check (read_hp) empties 1027, then reads 1029 one datagram at a time
//! with 1027 emptied again after each; the DDC0 slot (one packet, ddc::DDC0_PER_SLOT) runs only
//! after a check that ended finding both sockets empty (net.rs read_hp_drained: its last look at
//! 1029 found it empty, 1027 checked right before), whatever it read before, and a check follows
//! it. SPI times are
//! ddc::PACKET_SPI_US, DATAGRAM_SPI_US, HP_READ_US and CHECK_US at 16 MHz; a socket's room is
//! freed when its read ends. The DDC0 ring always holds a packet (the worst case for the reads).
//! Every build: with P-RF-4 set (the emulator keying build) a High Priority read takes byte 1443
//! alone (session::HP_TAIL), so HP_READ_US stays near a 346-byte read.

use g7250_radio::ddc::{CHECK_US, DATAGRAM_SPI_US, DUC_DISCARD_US, HP_READ_US, PACKET_SPI_US, READ_BOUND_US, SAMPLES};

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

/// When the DDC0 slot runs after a check.
#[derive(Clone, Copy, PartialEq)]
enum Gate {
    /// The check ended finding both sockets empty (the board's rule, read_hp_drained).
    Drained,
    /// The check read nothing at all (the rule up to 8f62d9e2; emu's 0142 runs).
    ReadNothing,
    /// After every check (no rule).
    Every,
    /// Never: the keyed pause (0142 item 1, DDC0 above ddc0_keyed_max).
    Never,
}

struct Loop {
    t: u64,
    duc: Socket,
    hp: Socket,
    gate: Gate,
    /// Work of other entries between two checks in every round, µs.
    other_us: u64,
    /// One 1029 read, µs: DATAGRAM_SPI_US whole, DUC_DISCARD_US while TX is not armed.
    duc_us: u64,
    /// DDC0 slots run.
    slots: u32,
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
    /// read_hp_drained: 1027, then 1029 one datagram at a time with 1027 after each (two at
    /// most). (Read anything, ended on a look that found 1029 empty.)
    fn check(&mut self) -> (bool, bool) {
        let mut any = self.read_1027();
        for _ in 0..2 {
            self.work(CHECK_US);
            if self.duc.held.is_empty() {
                return (any, true);
            }
            self.work(self.duc_us);
            self.duc.held.remove(0);
            any = true;
            any |= self.read_1027();
        }
        (any, false)
    }
    fn run(&mut self, until: u64) {
        while self.t < until {
            let (any, drained) = self.check();
            let slot = match self.gate {
                Gate::Drained => drained,
                Gate::ReadNothing => !any,
                Gate::Every => true,
                Gate::Never => false,
            };
            if slot {
                self.work(PACKET_SPI_US);
                self.slots += 1;
            }
            if self.other_us > 0 {
                self.work(self.other_us);
            }
        }
    }
}

/// The span each run models, µs.
const SPAN_US: u64 = 80_000;

/// Drops on 1029 and 1027 over `phases` of each schedule's start.
fn drops(duc: impl Fn(u64) -> Vec<u64>, hp: impl Fn(u64) -> Vec<u64>, phases: impl Iterator<Item = (u64, u64)> + Clone, gate: Gate, other_us: u64) -> (u32, u32) {
    let (d, h, _) = runs(duc, hp, phases, gate, other_us, DATAGRAM_SPI_US);
    (d, h)
}

/// The worst drops on 1029 and 1027, and the fewest DDC0 slots, over `phases`.
fn runs(duc: impl Fn(u64) -> Vec<u64>, hp: impl Fn(u64) -> Vec<u64>, phases: impl Iterator<Item = (u64, u64)> + Clone, gate: Gate, other_us: u64, duc_us: u64) -> (u32, u32, u32) {
    let mut worst = (0, 0, u32::MAX);
    for (a, h) in phases {
        let mut l = Loop { t: 0, duc: Socket::new(duc(a)), hp: Socket::new(hp(h)), gate, other_us, duc_us, slots: 0 };
        l.run(SPAN_US);
        worst = (worst.0.max(l.duc.dropped), worst.1.max(l.hp.dropped), worst.2.min(l.slots));
    }
    worst
}

/// DDC0 packets per `SPAN_US` at `rate` samples per second.
fn packets_needed(rate: u64) -> u32 {
    (rate * SPAN_US).div_ceil(SAMPLES as u64 * 1_000_000) as u32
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
    assert_eq!(drops(every(1000, 60), none, phases(1000, 7), Gate::Drained, 0), (0, 0));
    // Two back to back, no third within 2.5 ms (0141 item 1).
    let pairs = |p: u64| (0..20).flat_map(|k| [p + k * 2500, p + k * 2500 + 1]).collect::<Vec<_>>();
    assert_eq!(drops(pairs, none, phases(2500, 11), Gate::Drained, 0), (0, 0));
}

#[test]
fn high_priority_packets_1_ms_apart_lose_nothing_while_ddc0_runs_between_empty_checks_0054_t_b5_20() {
    // 0054 item 2 and T-B5-20: 20 High Priority packets 1 ms apart, and a stream without end.
    assert_eq!(drops(none, every(1000, 20), phases(1000, 7), Gate::Drained, 0), (0, 0));
    assert_eq!(drops(none, every(1000, 60), phases(1000, 7), Gate::Drained, 0), (0, 0));
}

#[test]
fn duc_i_q_at_192_ksps_with_a_high_priority_burst_1_ms_apart_loses_nothing() {
    // DUC I&Q at 192 kS/s (one packet every 1.25 ms) and T-B5-20's burst, at all relative phases.
    let both = (0..1250).step_by(13).flat_map(|a| (0..1000).step_by(37).map(move |h| (a, h)));
    assert_eq!(drops(every(1250, 40), every(1000, 20), both, Gate::Drained, 0), (0, 0));
}

#[test]
fn without_the_empty_check_gate_a_ddc0_packet_in_every_round_loses_ducs_1_ms_apart() {
    // The rule matters: a DDC0 packet after every check, as an uncapped or ungated slot would
    // put it, leaves a 1029 packet more than 2 ms in its socket (spec bca3978f's p0, p1, p2).
    let (duc, _) = drops(every(1000, 60), none, phases(1000, 7), Gate::Every, 0);
    assert!(duc > 0);
}

#[test]
fn under_a_duc_i_q_stream_ddc0_gets_its_slots_after_checks_that_drained_both_sockets_emu_0142() {
    // emu's 0142 runs (ek45 on 8f62d9e2): DUC I&Q at 192 kS/s (one packet every 1.25 ms) with
    // DDC0; at 48 kS/s 895 of about 5800 DDC0 packets went. With whole reads and the rest of a
    // pass between two checks, the old rule (a slot only after a check that read nothing) gets no
    // slot at all; the drained rule gets slots, and no packet of 1029 is lost either way.
    let feed = || every(1250, 64);
    let span = || phases(1250, 13);
    let (duc, _, old) = runs(feed(), none, span(), Gate::ReadNothing, 400, DATAGRAM_SPI_US);
    assert_eq!((duc, old), (0, 0), "the old rule starves DDC0");
    let (duc, _, new) = runs(feed(), none, span(), Gate::Drained, 400, DATAGRAM_SPI_US);
    assert_eq!(duc, 0);
    assert!(new > 0, "{new}");
    // Not armed: only the sequence number is read (net.rs duc_want; 0142 item 3). DDC0 at
    // 48 kS/s and 96 kS/s then has its slots with room to spare, at the same rest of the pass.
    let (duc, _, prefix) = runs(feed(), none, span(), Gate::Drained, 400, DUC_DISCARD_US);
    assert_eq!(duc, 0);
    assert!(prefix >= packets_needed(96_000), "{prefix} slots, {} needed", packets_needed(96_000));
    // With little else in the pass, 192 kS/s as well.
    let (duc, _, fast) = runs(feed(), none, span(), Gate::Drained, 200, DUC_DISCARD_US);
    assert_eq!(duc, 0);
    assert!(fast >= packets_needed(192_000), "{fast} slots, {} needed", packets_needed(192_000));
}

#[test]
fn a_prefix_read_of_1029_costs_a_tenth_of_a_whole_one() {
    // 4 bytes and the headers against 1444: about 70 µs against 790 at 16 MHz (emu's 0142: 815 µs
    // of each 1250 µs packet period on the SPI, unkeyed).
    assert_eq!((DUC_DISCARD_US, DATAGRAM_SPI_US), (68, 788));
}

/// DDC0 first (B10.7 "DDC0 beside a DUC stream" item 2; 0142; net.rs read_hp_drained): DDC0
/// produces a packet every `period_us`, its ring holds about 8 (ddc::RING_SAMPLES); a check empties
/// 1027 and reads at most one 1029 datagram, none while a DDC0 packet waits; the slot follows every
/// check that leaves a packet waiting, then a check, then the rest of the pass.
struct First {
    t: u64,
    duc: Socket,
    hp: Socket,
    duc_us: u64,
    other_us: u64,
    period_us: u64,
    sent: u64,
    ring_lost: u64,
    hp_wait_max: u64,
}

impl First {
    fn backlog(&self) -> u64 {
        (self.t / self.period_us).saturating_sub(self.sent + self.ring_lost)
    }
    fn work(&mut self, us: u64) {
        self.t += us;
        self.duc.arrive(self.t);
        self.hp.arrive(self.t);
        let room = (g7250_radio::ddc::RING_SAMPLES / SAMPLES) as u64;
        let b = self.backlog();
        if b > room {
            self.ring_lost += b - room;
        }
    }
    fn read_1027(&mut self) {
        self.work(CHECK_US);
        let mut n = 0;
        while !self.hp.held.is_empty() && n < 2 {
            self.hp_wait_max = self.hp_wait_max.max(self.t + HP_READ_US - self.hp.held[0]);
            self.work(HP_READ_US);
            self.hp.held.remove(0);
            n += 1;
        }
    }
    fn check(&mut self) {
        self.read_1027();
        if self.backlog() == 0 {
            self.work(CHECK_US);
            if !self.duc.held.is_empty() {
                self.work(self.duc_us);
                self.duc.held.remove(0);
                self.read_1027();
            }
        }
    }
    fn run(&mut self, until: u64) {
        while self.t < until {
            self.check();
            if self.backlog() > 0 {
                self.work(PACKET_SPI_US);
                self.sent += 1;
            }
            self.check();
            self.work(self.other_us);
        }
    }
}

#[test]
fn ddc0_first_at_192_ksps_beside_a_duc_stream_loses_no_ddc0_and_no_high_priority_packet_t_b10_56_t_b5_25() {
    // DDC0 at 192 kS/s (a packet every 1240 µs), a DUC stream at 192 kS/s, High Priority packets
    // 10 ms apart and in back-to-back pairs (T-B5-25), at many phases; whole 1029 reads (armed)
    // and header-only reads (not armed, 0142 item 3). DUC packets may be lost (item 2).
    for duc_us in [DATAGRAM_SPI_US, DUC_DISCARD_US] {
        for ph in (0..1250).step_by(31) {
            let pairs: Vec<u64> = (0..30).flat_map(|k| [ph + k * 10_000, ph + k * 10_000 + 1]).collect();
            for hp in [every(10_000, 30)(ph), pairs] {
                let mut l = First { t: 0, duc: Socket::new(every(1250, 240)((ph * 7) % 1250)), hp: Socket::new(hp), duc_us, other_us: 200, period_us: 1240, sent: 0, ring_lost: 0, hp_wait_max: 0 };
                l.run(300_000);
                assert_eq!((l.hp.dropped, l.ring_lost), (0, 0), "duc_us {duc_us} phase {ph}");
                assert!(l.hp_wait_max < READ_BOUND_US, "a 1027 packet out within 2 ms: {}", l.hp_wait_max);
            }
        }
    }
}

#[test]
fn keyed_beside_a_duc_stream_with_ddc0_paused_1029_and_1027_lose_nothing_t_b5_25_t_b10_55() {
    // Keyed, ddc0_keyed_max below the rate: no slot (the keyed pause), 1029 first; DUC at
    // 192 kS/s with High Priority packets 10 ms apart and in pairs: nothing lost on either.
    let (duc, hp, _) = runs(every(1250, 64), every(10_000, 8), phases(1250, 13), Gate::Never, 200, DATAGRAM_SPI_US);
    assert_eq!((duc, hp), (0, 0));
    let pairs = |p: u64| (0..8).flat_map(|k| [p + k * 10_000, p + k * 10_000 + 1]).collect::<Vec<_>>();
    let (duc, hp, _) = runs(every(1250, 64), pairs, phases(1250, 13), Gate::Never, 200, DATAGRAM_SPI_US);
    assert_eq!((duc, hp), (0, 0));
}

/// The step times of emu's T-B10-55 run on 1c2f46b2-emu-keys-ddc0 (emulator cefa4971, bus timed;
/// the console's load line after the 192 kS/s session), µs: the longest of each step since the
/// start, so the worst case of each. The models above count SPI time only (PACKET_SPI_US and the
/// reads); the board's pass also spends CPU time, with the DRDY interrupt's share (about 47 % on
/// the emulator) on top, and those steps are as long as a DDC0 frame or longer.
mod run_t_b10_55 {
    pub const TICK_US: u64 = 1913;
    pub const MGMT_US: u64 = 3692;
}

/// Where the DDC0 slot runs in the board's pass.
#[derive(Clone, Copy, PartialEq)]
enum Slots {
    /// Right after each of the pass's two ticks, one packet each (net.rs up to 1c2f46b2).
    AfterTicks,
    /// After every check that leaves a DDC0 packet waiting, up to this many packets, then 1027
    /// again (net.rs read_hp_drained while DDC0 is first); the two slots after the ticks too.
    EveryCheck(usize),
}

/// The board's pass as net.rs runs it while DDC0 is first (unkeyed beside a DUC stream; 0142
/// item 2), with the CPU steps between the checks: a check; the tick; a check, the slot, a check;
/// then the P2 pass (session::P2_PASS: six 1027 entries, each a check, with the other entries'
/// work between them); the tick; a check, the slot, a check. A management request of `mgmt_us`
/// comes every `mgmt_every_us`, with a check after it. A check empties 1027 and reads at most one
/// 1029 datagram, none while a DDC0 packet waits (read_hp_drained).
struct Board {
    t: u64,
    duc: Socket,
    hp: Socket,
    duc_us: u64,
    period_us: u64,
    tick_us: u64,
    entry_us: u64,
    mgmt_us: u64,
    mgmt_every_us: u64,
    mgmt_next: u64,
    slots: Slots,
    sent: u64,
    ring_lost: u64,
    hp_wait_max: u64,
    /// The longest stretch between two checks of 1027 (session::GapMeter, GET_STATS
    /// hp_gap_max_us / hp_gap_beside_us), and the last check's time.
    gap_max: u64,
    last_check: Option<u64>,
    /// The CPU time to pack one DDC0 packet, µs; its SPI time (PACKET_SPI_US) comes after it, as
    /// the slot ends with the DMA's end (P2::ddc0_slot's chip.complete(); emu's prove run on
    /// 3e99a61f: about 300 µs a packet with the DRDY service).
    pack_us: u64,
    /// The DRDY service's share of the CPU, %: CPU steps take 100 / (100 - share) times as long,
    /// SPI transfers (DMA) do not (emu's prove run on 3e99a61f: about 47 % at 192 kS/s).
    drdy_pct: u64,
    /// The tick in this many parts, a check of 1027 between two (P2::tick, tick_key,
    /// tick_limits; proposal item 3 on emu's prove run on 3e99a61f); 1: one stretch.
    tick_parts: u64,
}

impl Board {
    fn new(duc: Vec<u64>, hp: Vec<u64>, duc_us: u64, period_us: u64, tick_us: u64, slots: Slots) -> Self {
        Board { t: 0, duc: Socket::new(duc), hp: Socket::new(hp), duc_us, period_us, tick_us, entry_us: 50, mgmt_us: 0, mgmt_every_us: u64::MAX, mgmt_next: u64::MAX, slots, sent: 0, ring_lost: 0, hp_wait_max: 0, gap_max: 0, last_check: None, pack_us: 0, drdy_pct: 0, tick_parts: 1 }
    }
    fn backlog(&self) -> u64 {
        (self.t / self.period_us).saturating_sub(self.sent + self.ring_lost)
    }
    fn work(&mut self, us: u64) {
        self.t += us;
        self.duc.arrive(self.t);
        self.hp.arrive(self.t);
        let room = (g7250_radio::ddc::RING_SAMPLES / SAMPLES) as u64;
        let b = self.backlog();
        if b > room {
            self.ring_lost += b - room;
        }
    }
    /// CPU work of `us`, stretched by the DRDY service's share.
    fn cpu(&mut self, us: u64) {
        self.work(us * 100 / (100 - self.drdy_pct));
    }
    fn read_1027(&mut self) {
        if let Some(l) = self.last_check {
            self.gap_max = self.gap_max.max(self.t - l);
        }
        self.cpu(CHECK_US);
        self.last_check = Some(self.t);
        let mut n = 0;
        while !self.hp.held.is_empty() && n < 2 {
            self.hp_wait_max = self.hp_wait_max.max(self.t + HP_READ_US - self.hp.held[0]);
            self.work(HP_READ_US);
            self.hp.held.remove(0);
            n += 1;
        }
    }
    fn check(&mut self) {
        self.read_1027();
        if let Slots::EveryCheck(n) = self.slots
            && self.backlog() > 0
        {
            self.slot(n);
            self.read_1027();
        }
        if self.backlog() == 0 {
            self.cpu(CHECK_US);
            if !self.duc.held.is_empty() {
                self.work(self.duc_us);
                self.duc.held.remove(0);
                self.read_1027();
            }
        }
    }
    fn slot(&mut self, n: usize) {
        for _ in 0..n {
            if self.backlog() > 0 {
                self.cpu(self.pack_us);
                self.work(PACKET_SPI_US);
                self.sent += 1;
            }
        }
    }
    fn tick_and_slot(&mut self) {
        for k in 0..self.tick_parts {
            if k > 0 {
                self.read_1027();
            }
            self.cpu(self.tick_us / self.tick_parts);
        }
        let n = match self.slots {
            Slots::AfterTicks => 1,
            Slots::EveryCheck(n) => n,
        };
        self.check();
        self.slot(n);
        self.check();
    }
    fn pass(&mut self) {
        self.check();
        self.tick_and_slot();
        for _ in 0..6 {
            self.check();
            self.cpu(self.entry_us);
        }
        self.tick_and_slot();
        if self.t >= self.mgmt_next {
            self.mgmt_next += self.mgmt_every_us;
            self.cpu(self.mgmt_us);
            self.check();
        }
    }
    fn run(&mut self, until: u64) {
        while self.t < until {
            self.pass();
        }
    }
}

/// Item 1 of the proposal on emu's prove run on 3e99a61f (F3 on 3e99a61f-emu-ddc0, no DUC stream:
/// 4649 numbers missing at 192 kS/s in 60 s, none worth naming at 96): a slot costs the packing and
/// the packet's SPI time one after the other (the slot ends with the DMA's end), and the DRDY
/// service takes about 47 % of the CPU at 192. With 1-packet slots (the 2 ms bounds) and the run's
/// tick (493 µs with the service, so about 260 µs of CPU), DDC0 at 192 falls behind; at 96 it keeps
/// up; and without the service's share it would keep up at 192 too: the share, not the slot rule,
/// is what is missing (a cheaper DRDY handler, HIS 80).
#[test]
fn with_no_stream_the_drdy_service_s_cpu_share_holds_ddc0_at_192_below_its_rate_in_1_packet_slots_f3() {
    let run = |period: u64, drdy_pct: u64| {
        let mut lost = 0;
        for ph in (0..1250).step_by(61) {
            let mut b = Board::new(Vec::new(), every(10_000, 30)(ph), DUC_DISCARD_US, period, 260, Slots::EveryCheck(g7250_radio::ddc::DDC0_PER_SLOT));
            b.pack_us = 160;
            b.drdy_pct = drdy_pct;
            b.run(300_000);
            assert_eq!(b.hp.dropped, 0);
            lost = lost.max(b.ring_lost);
        }
        lost
    };
    assert!(run(1240, 47) > 0, "192 kS/s with the service's share falls behind");
    assert_eq!(run(2480, 47), 0, "96 kS/s keeps up");
    assert_eq!(run(1240, 0), 0, "192 kS/s without the share keeps up");
}

/// Item 3 of the proposal on emu's prove run on 3e99a61f (hp_gap_max_us 2115 before the key with
/// no stream, 3333 in F3 at 192; the tick up to 1983 us as one stretch): with no stream and 1-packet
/// slots the tick as one stretch holds 1027 over the 2 ms bound; in its three parts with a check
/// between (session; key path; DUC and limits) every stretch is within it, and nothing is lost.
#[test]
fn the_tick_in_three_parts_with_a_check_between_keeps_1027_within_2_ms_with_no_stream_0054() {
    let gap = |parts: u64, period: u64| {
        let mut gap = 0;
        for ph in (0..1250).step_by(61) {
            let mut b = Board::new(Vec::new(), every(10_000, 30)(ph), DUC_DISCARD_US, period, run_t_b10_55::TICK_US, Slots::EveryCheck(g7250_radio::ddc::DDC0_PER_SLOT));
            b.tick_parts = parts;
            b.run(300_000);
            assert_eq!((b.ring_lost, b.hp.dropped), (0, 0), "parts {parts} period {period} phase {ph}");
            gap = gap.max(b.gap_max);
        }
        gap
    };
    for period in [2480, 1240] {
        assert!(gap(1, period) > READ_BOUND_US, "one stretch: over 2 ms");
        assert!(gap(3, period) < READ_BOUND_US, "three parts: within 2 ms ({})", gap(3, period));
    }
}

#[test]
fn with_the_board_s_cpu_steps_ddc0_first_at_192_ksps_falls_behind_as_in_emu_s_t_b10_55_run() {
    // emu's T-B10-55 run on 1c2f46b2: unkeyed, DDC0 at 192 kS/s beside a DUC stream at 192 kS/s,
    // about one DDC0 packet per 4.3 ms sent and the rest lost (rx_lost +7551). With the slot only
    // after the pass's two ticks, the tick's measured time alone holds DDC0 to about two packets
    // per pass, far below one per 1240 µs: the ring overflows. The model of 0142 (First, above)
    // counted SPI time only and so kept up; that is the gap between the host model and the run.
    let feed = every(1250, 240)(0);
    let mut b = Board::new(feed.clone(), Vec::new(), DUC_DISCARD_US, 1240, run_t_b10_55::TICK_US, Slots::AfterTicks);
    b.run(300_000);
    assert!(b.ring_lost >= 50 && b.ring_lost > b.sent / 2, "{} lost, {} sent", b.ring_lost, b.sent);
    let mut b = Board::new(feed, Vec::new(), DUC_DISCARD_US, 1240, run_t_b10_55::TICK_US, Slots::AfterTicks);
    b.mgmt_us = run_t_b10_55::MGMT_US;
    b.mgmt_every_us = 100_000;
    b.mgmt_next = 50_000;
    b.run(300_000);
    assert!(b.ring_lost >= 50, "with management: {} lost, {} sent", b.ring_lost, b.sent);
}

#[test]
fn ddc0_first_with_the_slot_after_every_check_keeps_up_at_192_ksps_with_the_board_s_cpu_steps_t_b10_56() {
    // The fix for emu's T-B10-55 run on 1c2f46b2 (0142 item 2; spec 4358a9a0): unkeyed beside a
    // DUC stream at 192 kS/s, DDC0 at 192 kS/s, with the run's step times (each at its longest,
    // a management request every 100 ms), High Priority packets 10 ms apart and in pairs
    // (T-B5-25), at many phases, whole 1029 reads (armed) and header-only (not armed): the slot
    // after every check, up to ddc::DDC0_PER_SLOT_BESIDE_DUC packets, loses no DDC0 sample, and
    // each 1027 packet is out within the 10 ms of B2.3 beside a DUC stream.
    use g7250_radio::ddc::{DDC0_PER_SLOT_BESIDE_DUC, READ_BOUND_BESIDE_DUC_US};
    for duc_us in [DATAGRAM_SPI_US, DUC_DISCARD_US] {
        for ph in (0..1250).step_by(31) {
            let pairs: Vec<u64> = (0..30).flat_map(|k| [ph + k * 10_000, ph + k * 10_000 + 1]).collect();
            for hp in [every(10_000, 30)(ph), pairs] {
                let mut b = Board::new(every(1250, 240)((ph * 7) % 1250), hp, duc_us, 1240, run_t_b10_55::TICK_US, Slots::EveryCheck(DDC0_PER_SLOT_BESIDE_DUC));
                b.mgmt_us = run_t_b10_55::MGMT_US;
                b.mgmt_every_us = 100_000;
                b.mgmt_next = 50_000;
                b.run(300_000);
                assert_eq!((b.ring_lost, b.hp.dropped), (0, 0), "duc_us {duc_us} phase {ph}: {} sent", b.sent);
                assert!(b.hp_wait_max < READ_BOUND_BESIDE_DUC_US, "a 1027 packet out within 10 ms: {}", b.hp_wait_max);
            }
        }
    }
}

/// openg7250's (A), 16 Dec (F3 on 1c2f46b2: hp_gap_max_us 2178 and 2450 at DDC0 96 and 192 beside
/// a DUC stream at 192, unkeyed): with the slot after every check, beside a DUC stream, the
/// longest stretch between two checks of 1027 is a slot of up to four DDC0 packets with the check
/// before it, over 2 ms but far within the 10 ms that holds there (B2.3 "Beside a DUC stream";
/// 4358a9a0, 0143). So it counts in hp_gap_beside_us, not in hp_gap_max_us (session::GapMeter).
/// The prediction for the rerun on afaac685 and later, without management requests, which the
/// model takes as one stretch while the board checks in the middle of one.
#[test]
fn beside_a_duc_stream_the_1027_gap_is_a_four_packet_slot_over_2_ms_within_10_ms_f3() {
    use g7250_radio::ddc::{DDC0_PER_SLOT_BESIDE_DUC, READ_BOUND_BESIDE_DUC_US};
    // A check (two High Priority reads at most) and a slot of four packets, then the next check.
    // About 3.7 ms (HP_READ_US 239, 251 once P-RF-4 adds the tail read).
    let slot_gap = 2 * CHECK_US + 2 * HP_READ_US + DDC0_PER_SLOT_BESIDE_DUC as u64 * PACKET_SPI_US;
    assert!((3600..3800).contains(&slot_gap), "{slot_gap}");
    for period in [2480, 1240] {
        let mut gap = 0;
        for duc_us in [DATAGRAM_SPI_US, DUC_DISCARD_US] {
            for ph in (0..1250).step_by(31) {
                let pairs: Vec<u64> = (0..30).flat_map(|k| [ph + k * 10_000, ph + k * 10_000 + 1]).collect();
                for hp in [every(10_000, 30)(ph), pairs] {
                    let mut b = Board::new(every(1250, 240)((ph * 7) % 1250), hp, duc_us, period, run_t_b10_55::TICK_US, Slots::EveryCheck(DDC0_PER_SLOT_BESIDE_DUC));
                    b.run(300_000);
                    assert_eq!((b.ring_lost, b.hp.dropped), (0, 0), "period {period} duc_us {duc_us} phase {ph}");
                    gap = gap.max(b.gap_max);
                }
            }
        }
        // Over the 2 ms of no stream (so F3's figures over 2 ms are expected here), within the
        // slot's own bound and far within 10 ms (Python port of this model: 2485 us at 96 kS/s,
        // 3678 us at 192).
        assert!(gap > READ_BOUND_US && gap <= slot_gap && gap < READ_BOUND_BESIDE_DUC_US, "period {period}: {gap}");
    }
}

/// 0143 (B2.3 "Beside a DUC stream" items 1 and 2): a DUC stream runs from the owner's first DUC
/// packet that feeds the DUC to 25 ms after its last one, a datagram held in 1029 counting as an
/// arrival; it ends at once when the I&Q stops feeding the DUC (B10.7 item 3) or the owner
/// changes, and a held datagram never starts one (its sender is unknown until read).
#[test]
fn a_duc_stream_runs_from_the_owner_s_first_feeding_packet_to_25_ms_after_its_last_0143_t_b5_26() {
    use g7250_radio::ddc::{DUC_STREAM_END_MS, DucStream};
    let owner: g7250_radio::session::Addr = ([192, 168, 1, 10], 50_000);
    let other: g7250_radio::session::Addr = ([192, 168, 1, 11], 50_000);
    // A copy, so asking past the end leaves the stream itself as it was.
    let at = |s: DucStream, owner, feeds, now| {
        let mut c = s;
        c.running(owner, feeds, now)
    };
    let mut s = DucStream::default();
    // No stream before a packet; a held datagram alone does not start one.
    assert!(!s.running(Some(owner), true, 0));
    s.held(Some(owner), true, 1);
    assert!(!s.running(Some(owner), true, 1));
    // Another host's packet starts none; one of the owner's that feeds no DUC starts none.
    s.read(other, Some(owner), true, 2);
    assert!(!s.running(Some(owner), true, 2));
    s.read(owner, Some(owner), false, 3);
    assert!(!s.running(Some(owner), true, 3));
    // The owner's feeding packet starts it; it runs to 25 ms after the last arrival.
    s.read(owner, Some(owner), true, 10);
    assert!(s.running(Some(owner), true, 10 + DUC_STREAM_END_MS));
    assert!(!at(s, Some(owner), true, 11 + DUC_STREAM_END_MS));
    // A held datagram is an arrival of a running stream.
    s.held(Some(owner), true, 30);
    assert!(s.running(Some(owner), true, 30 + DUC_STREAM_END_MS));
    assert!(!at(s, Some(owner), true, 31 + DUC_STREAM_END_MS));
    // Item 2: ended at once when the I&Q stops feeding the DUC, and stays ended after.
    let mut t = s;
    assert!(!t.running(Some(owner), false, 31));
    assert!(!t.running(Some(owner), true, 32));
    t.held(Some(owner), true, 33);
    assert!(!t.running(Some(owner), true, 33));
    // Item 2: ended at once on an owner change, even back to the same host later.
    let mut t = s;
    assert!(!t.running(Some(other), true, 31));
    assert!(!t.running(Some(owner), true, 32));
    assert!(!at(s, None, true, 31));
    // The owner's packet that no longer feeds the DUC ends it too.
    s.read(owner, Some(owner), false, 40);
    assert!(!s.running(Some(owner), true, 40));
    // A packet from another host leaves a running stream as it is.
    s.read(owner, Some(owner), true, 50);
    s.read(other, Some(owner), true, 51);
    assert!(s.running(Some(owner), true, 51));
    assert_eq!(DUC_STREAM_END_MS, 25);
}

/// The keyed loop at 192 kS/s with DDC0 paused (0142 item 1), as emu's proving rerun on
/// 9e0edb2e measured it: the pass's stretches (the tick's parts and the rest), a check of 1027 and
/// 1029 after each, up to two DUC I&Q datagrams a check (each its read and its handling), and the
/// keyed status packet at its 1 ms period (B9.4). DUC I&Q arrives every 1250 us; port 1029 holds
/// two datagrams (Table B2-2) and drops the next.
/// A DUC I&Q datagram's 1444 bytes of data on SPI6 at 16 MHz: the part of its read the handling
/// of the datagram before overlaps (item 3).
const DUC_DATA_SPI_US: u64 = (g7250_radio::duc_fifo::PACKET_LEN as u64 * 8 * 1_000_000).div_ceil(g7250_radio::ddc::SPI_HZ);

struct Keyed {
    t: u64,
    next: u64,
    held: u32,
    dropped: u32,
    read: u32,
    status_at: u64,
    read_us: u64,
    handle_us: u64,
    status_us: u64,
    /// The safety tick from any check once this old (session::SAFETY_TICK_DUE_US); None: only at
    /// the pass's two tick sites, as before 9e0edb2e's rerun found the 48 to 62 ms passes.
    due_us: Option<u64>,
    /// When the safety tick last ran, and the longest gap between two.
    safety_at: u64,
    safety_gap_max: u64,
    /// Item 3 (gate review 172): the handling of a datagram runs while the next one's data comes
    /// in over SPI6 (DUC_DATA_SPI_US of its read), so only what is left of it after that counts.
    overlap: bool,
}

impl Keyed {
    /// The safety tick: tick_key (15 us), a check, tick_limits (a fixed 100 us plus its DUC take,
    /// about 40 us per ms since the last one: the run's 942 us after a 45 ms pass, the take scaling
    /// with the samples), a check.
    fn safety(&mut self) {
        self.safety_gap_max = self.safety_gap_max.max(self.t - self.safety_at);
        let elapsed = self.t - self.safety_at;
        self.work(15);
        self.work(CHECK_US);
        self.work(100 + 40 * elapsed / 1000);
        self.work(CHECK_US);
        self.safety_at = self.t;
    }
    fn work(&mut self, us: u64) {
        self.t += us;
        while self.next <= self.t {
            if self.held >= 2 {
                self.dropped += 1;
            } else {
                self.held += 1;
            }
            self.next += 1250;
        }
    }
    fn status(&mut self) {
        if self.t >= self.status_at {
            self.work(self.status_us);
            self.status_at += 1000;
        }
    }
    fn check(&mut self, max: u32) {
        self.work(CHECK_US);
        if self.due_us.is_some_and(|d| self.t - self.safety_at >= d) {
            self.safety();
        }
        let mut n = 0;
        while self.held > 0 && n < max {
            self.status();
            self.held -= 1;
            let handle = if self.overlap { self.handle_us.saturating_sub(DUC_DATA_SPI_US) } else { self.handle_us };
            self.work(self.read_us + handle);
            self.read += 1;
            n += 1;
        }
    }
    /// `span_us` of keyed time; the datagrams dropped by port 1029.
    fn run(handle_us: u64, status_us: u64, phase_us: u64, span_us: u64) -> (u32, u32) {
        let k = Self::run_with(handle_us, status_us, phase_us, span_us, None);
        (k.dropped, k.read)
    }
    fn run_with(handle_us: u64, status_us: u64, phase_us: u64, span_us: u64, due_us: Option<u64>) -> Keyed {
        Self::run_full(handle_us, status_us, phase_us, span_us, due_us, false)
    }
    fn run_full(handle_us: u64, status_us: u64, phase_us: u64, span_us: u64, due_us: Option<u64>, overlap: bool) -> Keyed {
        let mut k = Keyed { t: 0, next: phase_us, held: 0, dropped: 0, read: 0, status_at: 0, read_us: 890, handle_us, status_us, due_us, safety_at: 0, safety_gap_max: 0, overlap };
        // The run's pass, keyed at 192: tick 15, its sends 290, tick_key 15, tick_limits 470, at
        // each of the pass's two ticks; the untimed rest (about 1.6 ms) in 200 us pieces; then the
        // P2 pass's six 1027 entries and its two 1029 entries (one datagram each).
        let parts = [15, 290, 15, 470, 15, 290, 15, 470, 200, 200, 200, 200, 200, 200, 200, 200];
        while k.t < span_us {
            for (i, p) in parts.into_iter().enumerate() {
                k.status();
                // The pass's own tick_limits (parts 3 and 7) is a safety tick once it runs from the
                // checks too.
                if k.due_us.is_some() && (i == 3 || i == 7) {
                    k.safety();
                } else {
                    if i == 3 || i == 7 {
                        // Once a pass: the tick's gap measured at its own sites.
                        k.safety_gap_max = k.safety_gap_max.max(k.t - k.safety_at);
                        k.safety_at = k.t;
                    }
                    k.work(p);
                }
                k.check(2);
            }
            for _ in 0..6 {
                k.status();
                k.check(2);
                k.work(50);
            }
            for _ in 0..2 {
                k.status();
                k.check(1);
            }
        }
        k
    }
}

/// Proposal item 1 on emu's proving rerun on 9e0edb2e (T-B10-55 keyed at 192: DUC0 underflow in 72
/// of 1242 status packets, gap_1029 +207; long-pass lines: a datagram's read 890 us, of which 728 us
/// is its SPI, its handling 260 us, the keyed status packet 145 us at its 1 ms period). The bound:
/// with the run's handling and status costs the loop falls behind and 1029 drops datagrams (about
/// 110 a second, close to the run); with the handling at or below 150 us and the status packet at
/// or below 80 us it keeps up with no drop. The read itself (the bus) stays as it is.
#[test]
fn keyed_at_192_the_duc_i_q_keeps_up_only_with_handling_and_status_cut_to_150_and_80_us_0141() {
    for phase in [0, 400, 900] {
        let (dropped, _) = Keyed::run(260, 145, phase, 2_000_000);
        assert!(dropped > 150, "the run's costs: 1029 drops ({dropped} in 2 s)");
        let (dropped, read) = Keyed::run(150, 80, phase, 2_000_000);
        assert_eq!(dropped, 0, "the target costs: no drop");
        assert!(read >= 1590, "every datagram of 2 s read: {read}");
        // Either cost alone is not enough.
        assert!(Keyed::run(150, 145, phase, 2_000_000).0 > 0, "handling alone");
        assert!(Keyed::run(260, 80, phase, 2_000_000).0 > 0, "status alone");
    }
}

/// Item 5 (a) on emu's proving rerun on 9e0edb2e, the firmware side of T-A3-81 (A3.10 under a full
/// DUC stream at 192 keyed: the keyed timeout within KEYED_TIMEOUT + 10 ms, an SWR UNKEY and REDUCE
/// within 10 ms of the sample, at random phase): those act at the safety tick, so the bound is on
/// its period. Once a pass it was up to 45 ms apart in this model (48 to 62 ms in the run); from any
/// check once 2 ms old (session::SAFETY_TICK_DUE_US; 2.5 ms up to 8d74f1fb) it is at most 5 ms at every phase tried,
/// and with the handling at or below 110 us and the status packet at or below 50 us (120 and 60
/// at the 2.5 ms due time up to 8d74f1fb) no DUC I&Q datagram is dropped (the safety tick's own cost tightens item 1's 150 and 80).
#[test]
fn keyed_at_192_the_safety_tick_from_any_check_keeps_its_gap_within_5_ms_t_a3_81() {
    use g7250_radio::session::SAFETY_TICK_DUE_US;
    assert_eq!(SAFETY_TICK_DUE_US, 2_000);
    for phase in (0..1250).step_by(125) {
        let once_a_pass = Keyed::run_with(120, 60, phase, 2_000_000, None);
        assert!(once_a_pass.safety_gap_max > 20_000, "phase {phase}: once a pass the gap is long: {}", once_a_pass.safety_gap_max);
        // At 2 ms (fw-m4's 1a) the extra ticks tighten the targets to 110 and 50 us (120 and 60 at
        // 2.5 ms); 120 and 60 now drop.
        let k = Keyed::run_with(110, 50, phase, 2_000_000, Some(SAFETY_TICK_DUE_US));
        assert!(k.safety_gap_max <= 4_000, "phase {phase}: the safety tick's longest gap {} us", k.safety_gap_max);
        assert_eq!(k.dropped, 0, "phase {phase}: no DUC I&Q datagram dropped at the target costs");
        assert_eq!(Keyed::run_with(110, 50, phase, 2_000_000, Some(2_500)).dropped, 0, "phase {phase}: at 2.5 ms too");
        // The run's costs still fall behind; the gap holds there too.
        let run = Keyed::run_with(260, 145, phase, 2_000_000, Some(SAFETY_TICK_DUE_US));
        assert!(run.dropped > 0 && run.safety_gap_max <= 6_000, "phase {phase}: {} dropped, gap {}", run.dropped, run.safety_gap_max);
    }
}

/// 0145 (c) (B10.7 "DDC0 beside a DUC stream" item 1; T-B10-58): keyed beside the owner's DUC
/// stream at 192 kS/s with DDC0 at 48 kS/s at or below ddc0_keyed_max, a DDC0 slot (one packet)
/// goes ahead of port 1029 only right after a 1029 read and only while the DUC FIFO holds at least
/// 5 ms of samples. The keyed loop of Keyed with the safety tick, the DUC FIFO's level (240 samples
/// a datagram read, 192 a millisecond taken by the DUC) and DDC0's ring (eight packets).
fn keyed_ddc0(fifo_start: u64, phase_us: u64) -> (u32, u32, u64) {
    let (read_us, handle_us, status_us, due_us, period_us, pack_us) = (890u64, 120u64, 60u64, g7250_radio::session::SAFETY_TICK_DUE_US, 4_960u64, 300u64);
    let (mut t, mut next, mut held, mut st, mut last) = (0u64, phase_us, 0u32, 0u64, 0u64);
    // The FIFO in 1/1000 samples, so the DUC's 0.192 a microsecond is exact.
    let mut fifo = fifo_start * 1000;
    let (mut sent, mut lost, mut slots) = (0u64, 0u64, 0u32);
    let mut fifo_min_at_slot = u64::MAX;
    let work = |us: u64, t: &mut u64, next: &mut u64, held: &mut u32, fifo: &mut u64, sent: u64, lost: &mut u64| {
        *t += us;
        while *next <= *t {
            if *held < 2 {
                *held += 1;
            }
            *next += 1250;
        }
        *fifo = fifo.saturating_sub(192 * us);
        let backlog = (*t / period_us).saturating_sub(sent + *lost);
        if backlog > 8 {
            *lost += backlog - 8;
        }
    };
    let parts = [15u64, 290, 15, 470, 15, 290, 15, 470, 200, 200, 200, 200, 200, 200, 200, 200];
    while t < 2_000_000 {
        for (i, p) in parts.into_iter().enumerate() {
            if t >= st {
                work(status_us, &mut t, &mut next, &mut held, &mut fifo, sent, &mut lost);
                st += 1000;
            }
            if i == 3 || i == 7 || t - last >= due_us {
                let el = t - last;
                work(155 + 40 * el / 1000, &mut t, &mut next, &mut held, &mut fifo, sent, &mut lost);
                last = t;
            }
            if i != 3 && i != 7 {
                work(p, &mut t, &mut next, &mut held, &mut fifo, sent, &mut lost);
            }
            work(CHECK_US, &mut t, &mut next, &mut held, &mut fifo, sent, &mut lost);
            let mut n = 0;
            while held > 0 && n < 2 {
                held -= 1;
                work(read_us + handle_us, &mut t, &mut next, &mut held, &mut fifo, sent, &mut lost);
                fifo += 240 * 1000;
                n += 1;
                work(CHECK_US, &mut t, &mut next, &mut held, &mut fifo, sent, &mut lost);
                let backlog = (t / period_us).saturating_sub(sent + lost);
                if backlog > 0 && g7250_radio::ddc::keyed_slot_allowed(fifo / 1000) {
                    fifo_min_at_slot = fifo_min_at_slot.min(fifo / 1000);
                    work(pack_us + PACKET_SPI_US, &mut t, &mut next, &mut held, &mut fifo, sent, &mut lost);
                    sent += 1;
                    slots += 1;
                    work(CHECK_US, &mut t, &mut next, &mut held, &mut fifo, sent, &mut lost);
                }
            }
        }
    }
    (slots, lost as u32, fifo_min_at_slot)
}

#[test]
fn keyed_ddc0_takes_a_slot_only_in_the_duc_s_slack_of_5_ms_and_its_losses_are_unintended_0145_t_b10_58() {
    use g7250_radio::ddc::{keyed_slot_allowed, KEYED_SLOT_DUC_MARGIN_MS};
    assert_eq!(KEYED_SLOT_DUC_MARGIN_MS, 5);
    assert!(!keyed_slot_allowed(959) && keyed_slot_allowed(960), "5 ms at 192 samples a millisecond");
    for phase in (0..1250).step_by(250) {
        // The host less than 5 ms ahead: no slot ahead of 1029; DDC0 waits and loses (counted as
        // an unintended loss by the ring, never a pause).
        let (slots, lost, _) = keyed_ddc0(100, phase);
        assert_eq!(slots, 0, "phase {phase}: no DDC0 slot while the FIFO is under 5 ms");
        assert!(lost > 0, "phase {phase}: DDC0 waits and its ring overflows");
        // The host 10 ms ahead: slots are taken, each with the FIFO at 5 ms or more.
        let (slots, _, fifo_min) = keyed_ddc0(1920, phase);
        assert!(slots > 0, "phase {phase}: slots in the DUC's slack");
        assert!(fifo_min >= KEYED_SLOT_DUC_MARGIN_MS * 192, "phase {phase}: a slot with the FIFO at {fifo_min} samples");
    }
}

/// The unkeyed pass with no DUC stream, DDC0 first, as net.rs runs it at 9e0edb2e and after the
/// empty-check gate: a check reads up to two High Priority packets (the read, then their handling,
/// about 300 us of CPU each: the long-pass lines' hp=610 for two), a DDC0 slot is one packet (its
/// packing, 160 us of CPU, then its SPI), and the CPU steps are stretched by the DRDY service's
/// share. `gate`: the slot only after a check that found 1027 empty (a check more first if the last
/// handled packets), at read_hp_drained's slot and at the tick site's. The longest time a High
/// Priority packet waits from its arrival to the end of its read, and the packets the 1027 socket
/// dropped.
fn hp_wait_no_stream(period_us: u64, drdy_pct: u64, gate: bool, hp: &[u64]) -> (u64, u32) {
    struct M<'a> {
        t: u64,
        hp: &'a [u64],
        next: usize,
        held: Vec<u64>,
        dropped: u32,
        wait: u64,
        sent: u64,
        lost: u64,
        period: u64,
        pct: u64,
    }
    impl M<'_> {
        fn work(&mut self, us: u64) {
            self.t += us;
            while self.next < self.hp.len() && self.hp[self.next] <= self.t {
                if self.held.len() >= 2 {
                    self.dropped += 1;
                } else {
                    self.held.push(self.hp[self.next]);
                }
                self.next += 1;
            }
            let b = (self.t / self.period).saturating_sub(self.sent + self.lost);
            if b > 8 {
                self.lost += b - 8;
            }
        }
        fn cpu(&mut self, us: u64) {
            self.work(us * 100 / (100 - self.pct));
        }
        fn backlog(&self) -> bool {
            self.t / self.period > self.sent + self.lost
        }
        fn read27(&mut self) -> bool {
            self.cpu(CHECK_US);
            let mut n = 0;
            while !self.held.is_empty() && n < 2 {
                let a = self.held.remove(0);
                self.work(HP_READ_US);
                self.wait = self.wait.max(self.t - a);
                self.cpu(300);
                n += 1;
            }
            n > 0
        }
        fn slot(&mut self) {
            if self.backlog() {
                self.cpu(160);
                self.work(PACKET_SPI_US);
                self.sent += 1;
            }
        }
        fn check(&mut self, gate: bool) -> bool {
            let mut h = self.read27();
            if self.backlog() {
                if gate && h {
                    h = self.read27();
                }
                if !gate || !h {
                    self.slot();
                    h = self.read27();
                }
            }
            h
        }
        fn tick_site(&mut self, gate: bool) {
            self.cpu(260);
            let h = self.check(gate);
            if self.backlog() && (!gate || !h) {
                self.slot();
                self.read27();
            }
            for p in [300, 15, 200] {
                self.cpu(p);
                self.check(gate);
            }
        }
    }
    let mut m = M { t: 0, hp, next: 0, held: Vec::new(), dropped: 0, wait: 0, sent: 0, lost: 0, period: period_us, pct: drdy_pct };
    while m.t < 300_000 {
        m.check(gate);
        m.tick_site(gate);
        for _ in 0..6 {
            m.check(gate);
            m.cpu(50);
        }
        m.tick_site(gate);
    }
    (m.wait, m.dropped)
}

/// emu's F3 on 9e0edb2e (no DUC stream): hp_gap_max_us 1869 at 48, 2227 at 96, 2838 at 192; the
/// long-pass lines: a slot about 1.1 ms with its SPI, two High Priority packets handled about
/// 610 us. A check that handled packets, then a slot, held 1027 for over 2 ms. With the slot only
/// after a check that found 1027 empty, at 96 kS/s (the DRDY service at about 40 % of the CPU) the
/// worst wait falls by more than 0.5 ms and no High Priority packet is dropped; at 48 (about 26 %)
/// both stay within 2 ms. At 192 (about 67 %) the CPU steps alone pass 2 ms: that waits on the
/// core clock (gate's board check), not on the order.
#[test]
fn with_no_stream_the_ddc0_slot_follows_only_an_empty_check_of_1027_f3_0054() {
    let (mut worst, mut worst_gate, mut drop96, mut drop96_gate, mut worst48) = (0, 0, 0, 0, 0);
    for ph in (0..1000).step_by(37) {
        let ones: Vec<u64> = (0..290).map(|k| ph + k * 1000).collect();
        let pairs: Vec<u64> = (0..140).flat_map(|k| [ph + k * 2100, ph + k * 2100 + 5]).collect();
        for hp in [&ones, &pairs] {
            let (w, d) = hp_wait_no_stream(2480, 40, false, hp);
            let (wg, dg) = hp_wait_no_stream(2480, 40, true, hp);
            worst = worst.max(w);
            worst_gate = worst_gate.max(wg);
            drop96 += d;
            drop96_gate += dg;
            worst48 = worst48.max(hp_wait_no_stream(4960, 26, false, hp).0).max(hp_wait_no_stream(4960, 26, true, hp).0);
        }
    }
    assert!(worst_gate + 500 < worst, "96 kS/s: the gate cuts the worst wait ({worst} to {worst_gate} us)");
    assert!(drop96 > 0 && drop96_gate == 0, "96 kS/s: no High Priority packet dropped with the gate ({drop96} without)");
    assert!(worst48 < READ_BOUND_US, "48 kS/s: within 2 ms ({worst48} us)");
}

/// Item 3 (gate review 172): keyed beside a DUC stream at 192 kS/s with the 2 ms safety tick, at
/// the costs emu's proving rerun on 2a89969e measured (a datagram's handling 176 us, the keyed
/// status packet 125 us), the loop that reads each datagram and then handles it falls behind and
/// port 1029 drops datagrams (over 200 in 2 s at the worst phase); with the handling overlapped by
/// the next datagram's 722 us of data on SPI6, none is dropped at any phase. At 9e0edb2e's costs
/// (260, 145) the overlap still cuts the drops. The model leaves out the tick's conversions
/// (60ba7743) and the bus's register accesses around the data, so emu's rerun is the measure.
#[test]
fn keyed_at_192_the_overlapped_read_keeps_up_at_emu_s_measured_costs_item_3() {
    use g7250_radio::session::SAFETY_TICK_DUE_US;
    assert_eq!(DUC_DATA_SPI_US, 722);
    let worst = |h: u64, st: u64, overlap: bool| (0..1250).step_by(125).map(|phase| Keyed::run_full(h, st, phase, 2_000_000, Some(SAFETY_TICK_DUE_US), overlap).dropped).max().unwrap();
    assert!(worst(176, 125, false) > 200, "blocking at emu's costs: {}", worst(176, 125, false));
    assert_eq!(worst(176, 125, true), 0, "overlapped at emu's costs");
    assert!(worst(260, 145, true) < worst(260, 145, false) / 10, "9e0edb2e's costs: {} against {}", worst(260, 145, true), worst(260, 145, false));
    for phase in (0..1250).step_by(125) {
        let k = Keyed::run_full(176, 125, phase, 2_000_000, Some(SAFETY_TICK_DUE_US), true);
        assert!(k.read >= 1590 && k.safety_gap_max <= 4_000, "phase {phase}: every datagram read ({}), the tick's gap {}", k.read, k.safety_gap_max);
    }
}

/// B9.4 under a long pass (T-B9-01: unkeyed, every gap at most 55 ms; emu's proving job on
/// e69e873d: gaps of 71 to 77 ms around an 82 ms DDC0 catch-up pass after an unkey, the status
/// packet then sent only at the pass's tick). The pass as emu's line has it: the tick, 20 slots of
/// four DDC0 packets (step_slot_us 3979 at most), a check of 1027 around each, the safety tick from
/// the checks, the tick again. With P2::status_check at every check the clock's late sends never
/// pass 55 ms; at the tick alone they pass 70.
#[test]
fn unkeyed_the_status_packet_keeps_55_ms_through_a_long_catch_up_pass_from_every_check_b9_4() {
    use g7250_radio::telemetry::StatusClock;
    let gaps = |from_checks: bool| -> u64 {
        let mut c = StatusClock::default();
        c.start(0);
        let (mut t, mut last, mut worst) = (0u64, None::<u64>, 0u64);
        let send = |t: u64, c: &mut StatusClock, last: &mut Option<u64>, worst: &mut u64| {
            if c.due_us(t, false, [0, 0]) {
                if let Some(l) = *last {
                    *worst = (*worst).max(t - l);
                }
                *last = Some(t);
            }
        };
        for pass in 0..40u64 {
            // Short passes of 2 ms with the tick, then every fifth pass a catch-up pass.
            send(t, &mut c, &mut last, &mut worst);
            if pass % 5 == 4 {
                for k in 0..20u64 {
                    // A check of 1027 (and the safety tick from it every second one), then a slot.
                    if from_checks {
                        send(t, &mut c, &mut last, &mut worst);
                    }
                    t += CHECK_US + if k % 2 == 0 { 700 } else { 0 };
                    t += 3_979;
                }
            } else {
                t += 2_000;
            }
            send(t, &mut c, &mut last, &mut worst);
            t += 300;
        }
        worst
    };
    let checks = gaps(true);
    let tick_only = gaps(false);
    assert!(checks <= 55_000, "from every check: {checks} us");
    assert!(tick_only > 70_000, "at the tick alone: {tick_only} us");
}

/// 0152 (a), emu's count on 660a2a4e (T-B10-55's 192 half, DDC0 paused): keyed beside the owner's
/// DUC stream at 192 kS/s (a datagram each 1.25 ms, two held by the socket), a management request
/// of about 3.7 ms (GET_STATS, mgmt_us_ps 11301 for three) or the keyed load line run as one
/// stretch with no check lose a 1029 datagram at most phases, as gap_1029 rose 1.3 ms after a
/// GET_STATS answer and 2.5 ms after the load line printed. The same work in parts of at most
/// 1 ms with a check between (net.rs: the management request's checks after its handling and after
/// the limits' update, load_line's between its parts) loses none at any phase.
#[test]
fn keyed_beside_a_duc_stream_a_long_step_in_parts_of_at_most_1_ms_with_a_check_between_loses_no_1029_datagram_0152_a() {
    let step = |parts: &[u64], phase: u64| {
        let mut l = Loop { t: 0, duc: Socket::new(every(1250, 64)(phase)), hp: Socket::new(none(0)), gate: Gate::Never, other_us: 200, duc_us: DATAGRAM_SPI_US, slots: 0 };
        l.run(20_000);
        let before = l.duc.dropped;
        for &p in parts {
            l.work(p);
            l.check();
        }
        l.run(SPAN_US);
        (before, l.duc.dropped - before)
    };
    let (mut whole, mut split, mut line) = (0, 0, 0);
    for phase in (0..1250).step_by(25) {
        let (before, after) = step(&[3_700], phase);
        assert_eq!(before, 0, "phase {phase}: nothing lost before the step");
        whole += (after > 0) as u32;
        // The request in four parts: its receipt and handling, the effects and the limits'
        // update, the reply's send, as net.rs checks between them.
        assert_eq!(step(&[925, 925, 925, 925], phase).1, 0, "phase {phase}: the request in parts");
        split += 1;
        // The load line: 2.6 ms in one stretch, then in parts of about a sixth.
        line += (step(&[2_600], phase).1 > 0) as u32;
        assert_eq!(step(&[440; 6], phase).1, 0, "phase {phase}: the load line in parts");
    }
    assert!(whole * 10 >= split * 9, "one stretch of 3.7 ms loses a datagram at most phases: {whole} of {split}");
    assert!(line > 0, "one stretch of 2.6 ms loses one at some phases: {line} of {split}");
}

/// 0152 (a), emu on f3857a77 (T-B10-55, gap_1029 +1 a half with GET_STATS): keyed beside a DUC
/// stream at 192 kS/s (two datagrams held), what one stretch between two checks may last. Up to
/// 1.4 ms loses nothing at any phase; 1.73 ms (step_mghandle_us, the setup's SET_CALIBRATION)
/// loses one at some phases; 2 ms at every phase. So the reply's 1 ms push spacing as a sleep is
/// safe only while the sleep, the fault sync before it and the event send after it stay under
/// about 1.4 ms; waited out with checks (net.rs: read_hp until it has passed) it loses nothing
/// whatever the wake-up's latency, and every other part of the request must stay under 1.4 ms.
#[test]
fn keyed_beside_a_duc_stream_one_stretch_between_checks_stays_under_1_4_ms_and_the_reply_s_spacing_waits_with_checks_0152_a() {
    let run = |parts: &[(bool, u64)], phase: u64| {
        let mut l = Loop { t: 0, duc: Socket::new(every(1250, 64)(phase)), hp: Socket::new(none(0)), gate: Gate::Never, other_us: 200, duc_us: DATAGRAM_SPI_US, slots: 0 };
        l.run(20_000);
        let before = l.duc.dropped;
        for &(checks, us) in parts {
            if checks {
                let until = l.t + us;
                while l.t < until {
                    l.check();
                }
            } else {
                l.work(us);
            }
            l.check();
        }
        l.run(SPAN_US);
        l.duc.dropped - before
    };
    let phases = || (0..1250).step_by(25);
    let lost = |parts: &[(bool, u64)]| phases().filter(|&p| run(parts, p) > 0).count();
    assert_eq!(lost(&[(false, 1_400)]), 0, "1.4 ms in one stretch: nothing lost");
    assert!(lost(&[(false, 1_730)]) > 0, "1.73 ms: lost at some phases");
    assert_eq!(lost(&[(false, 2_000)]), phases().count(), "2 ms: lost at every phase");
    // A GET_STATS request keyed: its handling, the limits' update, the fault sync, the 1 ms
    // spacing, the reply's send, each followed by a check.
    assert_eq!(lost(&[(false, 900), (false, 300), (false, 300), (true, 1_000), (false, 750)]), 0, "the spacing with checks");
    assert!(lost(&[(false, 900), (false, 300), (false, 300 + 1_000 + 500), (false, 750)]) > 0, "slept, with 0.5 ms of wake-up and send: lost at some phases");
}
