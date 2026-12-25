// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Decision 0132 (B5.4 "Bound on the stop"; T-B6-14, T-B5-08) for the High Priority status
//! packet and the register pushes to the owner (r1.0 readiness A2). DDC0 has its own test
//! (ddc0_path.rs, `no_ddc0_packet_after_a_stop_the_standby_or_a_link_loss_..._0132`).
//!
//! The board is not host-tested, so this rig restates what `P2::tick`, `status_keyed` (the keyed
//! status packet before every entry of the net pass, which runs no session tick), `push_changed`,
//! `flush_events`, `push_telemetry`, `sync_faults` and the session events of p2.rs do with these
//! sends, with the crate parts p2.rs uses: `Session`, `StatusClock`, `TlmClock`, `Pushed` and
//! `Events`. Each send goes only to `Session::owner` (status) or `Session::register_destination`
//! (pushes), and the session end clears the waiting pushes and stops the telemetry clock.
//! forbidden.rs (`p2_s_status_and_push_sends_stay_as_stop_bound_s_rig_restates_them_0132`) keeps
//! p2.rs as the rig restates it.
//!
//! The bound, worst case: a stop waits in the 1027 socket at most until the next check of 1027
//! (at least every 2 ms while a session runs; B2.3 "High Priority bursts", 0054), and the session
//! ends inside that read; the watchdog's standby and a link loss end it in the pass's first
//! statement, the session tick. After that, nothing more goes to the owner: well inside 100 ms.

use g7250_radio::pushed::{Events, Pushed};
use g7250_radio::regmap::addr;
use g7250_radio::session::{Addr, CnC, EndReason, Event, Session};
use g7250_radio::telemetry::{StatusClock, TlmClock, STATUS_PERIOD_MS};
use g7250_radio::unasked::{Unasked, WINDOW_MS};

const A: Addr = ([192, 168, 1, 5], 50000);
/// General bytes 31-32: the owner's register port (B8.1).
const REG_PORT: u16 = 50010;
/// The latest check of port 1027 after a packet arrives while a session runs, ms (B2.3; 0054).
const HP_CHECK_MS: u64 = 2;
/// The bound of 0132, ms.
const BOUND_MS: u64 = 100;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    /// The High Priority status packet, port 1025 (B9.4).
    Status,
    /// A register packet to the owner on port 7250: the session-start pairs, an event batch or a
    /// telemetry push (B8.2, B9.4).
    Push,
    /// A part of the unasked record, port 7250 to the register destination (B4.4 item 2).
    Record,
}

#[derive(Debug)]
struct Sent {
    kind: Kind,
    to: Addr,
    at: u64,
}

struct Radio {
    s: Session,
    status: StatusClock,
    tlm: TlmClock,
    pushed: Pushed,
    batch: Events,
    /// The unasked record of B4.4 item 2, sent in parts to the register destination.
    unasked: Unasked,
    link_ok: bool,
    /// STREAM_STATUS in force, changed by the test so that push_changed has pushes to send.
    stream_status: u32,
    /// The radio transmits: the status packet every 1 ms, and p2.rs's status_keyed sends it
    /// between the entries of the net pass too (T-B9-01).
    keyed: bool,
    out: Vec<Sent>,
}

impl Radio {
    fn new() -> Self {
        Radio { s: Session::new(), status: StatusClock::default(), tlm: TlmClock::new(), pushed: Pushed::new(), batch: Events::new(), unasked: Unasked::new(), link_ok: true, stream_status: 0, keyed: false, out: vec![] }
    }

    fn send(&mut self, kind: Kind, to: Addr, at: u64) {
        self.out.push(Sent { kind, to, at });
    }

    /// p2.rs `events`: the Started arm starts the status clock, sends the session-start pairs
    /// and starts the telemetry clock; the Ended arm clears what the next owner must not get.
    fn events(&mut self, ev: &[Event], now: u64) {
        for e in ev {
            match *e {
                Event::Started { .. } => {
                    self.unasked.session_started();
                    self.status.start(now);
                    if let Some(dest) = self.s.register_destination() {
                        let pairs = [(addr::LINK_STATUS, 1), (addr::STREAM_STATUS, self.stream_status)];
                        self.send(Kind::Push, dest, now);
                        self.pushed.note(&pairs);
                    }
                    self.tlm.start(now);
                    // The set-up had a General packet: the record is due (B4.4 item 2).
                    if self.s.general.is_some() {
                        self.unasked.mark_due();
                    }
                }
                Event::Ended { .. } => {
                    self.pushed.session_end();
                    self.tlm.stop();
                    self.batch.session_end();
                }
                // A run bit on a slow link: answered to the sender, not a session (B5.8); none here.
                Event::Refused { .. } => {}
            }
        }
    }

    /// A C&C packet read from its socket at `now` (the read is where the session acts on it).
    fn cnc(&mut self, kind: CnC, p: &[u8], now: u64) -> Vec<Event> {
        let ev = self.s.on_cnc(A, kind, p, now, self.link_ok).to_vec();
        self.events(&ev, now);
        ev
    }

    /// p2.rs `flush_events`.
    fn flush(&mut self, now: u64) {
        let Some(dest) = self.s.register_destination() else { return };
        if let Some(p) = self.batch.take(now) {
            self.send(Kind::Push, dest, now);
            self.pushed.note(&p);
        }
    }

    /// p2.rs `status_keyed`, which net.rs calls before every entry of the pass at `now_us`:
    /// keyed with an owner only, the same clock and owner check as the tick's (status_pass). It
    /// runs no session tick: an end the tick finds waits for the pass's end.
    fn status_keyed(&mut self, now_us: u64) {
        if self.keyed
            && let Some(owner) = self.s.owner()
            && self.status.due_us(now_us, true, [0, 0])
        {
            self.send(Kind::Status, owner, now_us / 1_000);
        }
    }

    /// p2.rs's safety tick from a check (net.rs read_hp_drained: P2::tick_key, then
    /// P2::tick_limits, once due): tick_key first ends a running session on a down link
    /// (P2::end_if_link_down; gate review 166 F1 on 6e2488be), then tick_limits'
    /// update_stream_status pushes STREAM_STATUS to the register destination when it changed (the
    /// link is one of its inputs). `guard` false restates 6e2488be, without the end. Returns
    /// whether the session ended here (the board's events then unkey and drop the arm:
    /// regmap::end_session).
    fn safety_tick(&mut self, now: u64, guard: bool) -> bool {
        let mut ended = false;
        if guard
            && !self.link_ok
            && let Some(e) = self.s.end_on_link_down()
        {
            self.events(&[e], now);
            ended = true;
        }
        let v = if self.link_ok { self.stream_status } else { 0x0808_0808 };
        if let Some(dest) = self.s.register_destination()
            && !self.pushed.due(&[(addr::STREAM_STATUS, v)]).is_empty()
        {
            self.send(Kind::Push, dest, now);
            self.pushed.note(&[(addr::STREAM_STATUS, v)]);
        }
        ended
    }

    /// One pass: `sync_faults` (an event register that changes at every pass, so the batch is
    /// never empty for long), then `P2::tick`: the session tick first, and `P2::tick_sends`, which
    /// net.rs runs right after it in the same pass: the status packet to the owner,
    /// `push_changed`, `push_telemetry`.
    fn pass(&mut self, now: u64) {
        if self.s.register_destination().is_some() {
            self.batch.add(&[(addr::FAULT_CODE, now as u32)]);
        }
        self.flush(now);
        if let Some(e) = self.s.tick(now, true, self.link_ok) {
            self.events(&[e], now);
        }
        if let Some(p) = self.unasked.tick(self.s.register_destination(), now) {
            self.send(Kind::Record, p.dest, now);
        }
        if let Some(owner) = self.s.owner()
            && self.status.due(now, self.keyed, [0, 0])
        {
            self.send(Kind::Status, owner, now);
        }
        if self.s.register_destination().is_some() {
            let due = self.pushed.due(&[(addr::LINK_STATUS, 1), (addr::STREAM_STATUS, self.stream_status)]);
            self.batch.add(&due);
            self.flush(now);
        }
        if self.tlm.due(now, false).is_some()
            && let Some(dest) = self.s.register_destination()
        {
            self.send(Kind::Push, dest, now);
        }
        // net.rs after the tick: `record_catch_up`, the record's later parts once late.
        while let Some(p) = self.unasked.catch_up(self.s.register_destination(), now) {
            self.send(Kind::Record, p.dest, now);
        }
    }
}

fn general() -> Vec<u8> {
    let mut p = vec![0u8; 60];
    p[31..33].copy_from_slice(&REG_PORT.to_be_bytes());
    p[37] = 0x08; // phase word (B3.8)
    p[38] = 0x01; // hardware timer: the watchdog runs (B5.6)
    p
}

fn hp(run: bool) -> Vec<u8> {
    let mut p = vec![0u8; 1444];
    p[4] = run as u8;
    p
}

/// A session of `A` that has run 2.5 s with every send live: the status packet every 50 ms, an
/// event batch every pass, a STREAM_STATUS change every 7 ms, a telemetry snapshot every second,
/// and a High Priority packet every 10 ms. Returns the time of the last pass.
fn running(r: &mut Radio) -> u64 {
    r.cnc(CnC::General, &general(), 0);
    let ev = r.cnc(CnC::HighPriority, &hp(true), 1);
    assert!(matches!(ev.as_slice(), [Event::Started { .. }]), "{ev:?}");
    let mut now: u64 = 1;
    while now < 2_500 {
        now += 1;
        if now.is_multiple_of(10) {
            r.cnc(CnC::HighPriority, &hp(true), now);
        }
        if now.is_multiple_of(7) {
            r.stream_status ^= 1;
        }
        r.pass(now);
    }
    let dest = (A.0, REG_PORT);
    let recent = |k: Kind, within: u64| r.out.iter().any(|s| s.kind == k && s.at + within > now);
    assert!(recent(Kind::Status, STATUS_PERIOD_MS + 1), "the status packet runs");
    assert!(recent(Kind::Push, 2), "the pushes run");
    assert!(r.out.iter().filter(|s| s.kind == Kind::Push).all(|s| s.to == dest), "pushes go to General bytes 31-32");
    assert!(r.out.iter().filter(|s| s.kind == Kind::Status).all(|s| s.to == A), "status goes to the owner's source address");
    assert!(r.out.iter().filter(|s| s.kind == Kind::Push).count() > 2_000, "an event batch nearly every pass");
    now
}

#[test]
fn no_status_packet_or_register_push_after_a_stop_the_standby_or_a_link_loss_0132() {
    for end in [EndReason::Stop, EndReason::Watchdog, EndReason::LinkDown] {
        let mut r = Radio::new();
        let mut now = running(&mut r);
        // `bound_from`: where 0132's 100 ms count starts. `ended_at`: the session's end.
        let (bound_from, ended_at) = match end {
            EndReason::Stop => {
                // The stop arrives at `arrives` and is read at the latest check of 1027; the
                // passes in between still send, as the session still runs.
                let arrives = now + 1;
                for t in arrives..arrives + HP_CHECK_MS {
                    r.stream_status ^= 1;
                    r.pass(t);
                }
                now = arrives + HP_CHECK_MS;
                let ev = r.cnc(CnC::HighPriority, &hp(false), now);
                assert!(matches!(ev.as_slice(), [Event::Ended { reason: EndReason::Stop, .. }]), "{ev:?}");
                (arrives, now)
            }
            EndReason::Watchdog => {
                // The host goes silent; the passes go on, and the standby begins at the pass
                // whose session tick finds the timer run out.
                let last_cnc = now - now % 10;
                loop {
                    now += 1;
                    r.pass(now);
                    if !r.s.running() {
                        break;
                    }
                    assert!(now < last_cnc + 1_100, "the watchdog never ran out");
                }
                assert_eq!(now, last_cnc + 1_000, "the standby at the first pass after 1 s");
                (now, now)
            }
            EndReason::LinkDown => {
                r.link_ok = false;
                now += 1;
                r.pass(now);
                assert!(!r.s.running(), "the session tick ends it at the pass's start");
                (now, now)
            }
            EndReason::Takeover => unreachable!(),
        };
        assert_eq!((r.s.owner(), r.s.register_destination()), (None, None), "{end:?}: no destination left");
        assert!(!r.batch.waiting(), "{end:?}: the waiting event batch is dropped at the end");
        // 500 ms more passes: STREAM_STATUS still changes, faults still churn (the end itself
        // changes several registers), and nothing goes to the old owner.
        let sent_before = r.out.len();
        for t in now + 1..now + 500 {
            r.stream_status ^= 1;
            r.pass(t);
        }
        assert_eq!(r.out.len(), sent_before, "{end:?}: nothing after the end: {:?}", &r.out[sent_before..]);
        let last = r.out.iter().map(|s| s.at).max().unwrap();
        assert!(last <= ended_at, "{end:?}: the last send at {last}, the end at {ended_at}");
        assert!(last <= bound_from + BOUND_MS, "{end:?}: within 0132's bound");
        if end == EndReason::Stop {
            assert!(ended_at - bound_from <= HP_CHECK_MS, "the stop acts at its read, within the 1027 check");
        }
    }
}

#[test]
fn the_next_owner_gets_its_session_start_pairs_first_not_the_ended_session_s_waiting_pushes_0132() {
    // The Ended arm clears what waited for the old owner: after a stop and a new run, the first
    // send is the new session's start pairs, and the status clock and the telemetry clock start
    // again from the new session.
    let mut r = Radio::new();
    let now = running(&mut r);
    r.batch.add(&[(addr::FAULT_CODE, 7)]);
    r.cnc(CnC::HighPriority, &hp(false), now + 1);
    assert!(!r.batch.waiting());
    let before = r.out.len();
    r.cnc(CnC::HighPriority, &hp(true), now + 20);
    let first = &r.out[before];
    assert_eq!((first.kind, first.at), (Kind::Push, now + 20), "the start pairs at the restart");
    r.pass(now + 21);
    assert!(r.out[before + 1..].iter().any(|s| s.kind == Kind::Status), "the status packet at once after a start");
}

#[test]
fn the_unasked_record_s_later_parts_do_not_go_after_a_stop_0132() {
    // fw-m2's G1 on 69a9eeb0: the unasked record (B4.4 item 2) goes in parts, one per pass after
    // the first (`record_catch_up` sends the rest at once after a long step). A stop right after
    // the first part ends it: no later part goes to the old owner. Control: without the stop
    // the record's three parts go at three passes.
    let records = |r: &Radio| -> Vec<(u64, Addr)> { r.out.iter().filter(|s| s.kind == Kind::Record).map(|s| (s.at, s.to)).collect() };
    let dest = (A.0, REG_PORT);
    let first_part = |r: &mut Radio| {
        r.cnc(CnC::General, &general(), 0);
        r.cnc(CnC::HighPriority, &hp(true), 1);
        r.pass(2);
        assert_eq!(records(r), [(2, dest)], "the record's first part at the first pass, to the register destination");
    };
    let mut control = Radio::new();
    first_part(&mut control);
    for t in 3..=2 + WINDOW_MS {
        control.pass(t);
    }
    assert_eq!(records(&control), [(2, dest), (3, dest), (4, dest)], "the control: the later parts at the next passes");
    let mut r = Radio::new();
    first_part(&mut r);
    r.cnc(CnC::HighPriority, &hp(false), 2);
    let n = r.out.len();
    for t in 3..500 {
        r.pass(t);
    }
    assert!(r.out[n..].is_empty(), "nothing after the stop: {:?}", &r.out[n..]);
}

#[test]
fn the_keyed_mid_pass_status_sends_stop_at_the_end_the_pass_s_tick_finds_0132() {
    // fw-m2's T2 on 6bac8dcc: keyed, status_keyed sends the status packet before every entry of
    // the net pass, with no session tick of its own. A watchdog end or a link loss is found by
    // the tick at the pass's end, so the sends of that pass before the tick may still go; after
    // the end none does, within 0132's bound. A stop read at a check of 1027 inside the pass
    // ends the session there, and the next entry's check sends nothing. Each pass here is 1 ms
    // with entries 100, 400 and 700 µs into it.
    let keyed_pass = |r: &mut Radio, now: u64| {
        for at in [100, 400, 700] {
            r.status_keyed((now - 1) * 1_000 + at);
        }
        r.pass(now);
    };
    for end in [EndReason::Stop, EndReason::Watchdog, EndReason::LinkDown] {
        let mut r = Radio::new();
        r.keyed = true;
        r.cnc(CnC::General, &general(), 0);
        r.cnc(CnC::HighPriority, &hp(true), 1);
        let mut now: u64 = 1;
        while now < 1_000 {
            now += 1;
            if now.is_multiple_of(10) {
                r.cnc(CnC::HighPriority, &hp(true), now);
            }
            keyed_pass(&mut r, now);
        }
        let status = |r: &Radio| r.out.iter().filter(|s| s.kind == Kind::Status).count();
        assert!(status(&r) >= 990, "{end:?}: keyed, the status packet every 1 ms: {}", status(&r));
        let (bound_from, ended_at) = match end {
            EndReason::Stop => {
                // Read at the entry 400 µs into the next pass, between the two checks around it.
                now += 1;
                r.status_keyed((now - 1) * 1_000 + 100);
                let ev = r.cnc(CnC::HighPriority, &hp(false), now);
                assert!(matches!(ev.as_slice(), [Event::Ended { reason: EndReason::Stop, .. }]), "{ev:?}");
                let n = r.out.len();
                r.status_keyed((now - 1) * 1_000 + 700);
                r.pass(now);
                assert_eq!(r.out.len(), n, "nothing after the stop inside its pass");
                (now, now)
            }
            EndReason::Watchdog => {
                let last_cnc = now - now % 10;
                loop {
                    now += 1;
                    keyed_pass(&mut r, now);
                    if !r.s.running() {
                        break;
                    }
                    assert!(now < last_cnc + 1_100, "the watchdog never ran out");
                }
                (last_cnc + 1_000, now)
            }
            EndReason::LinkDown => {
                r.link_ok = false;
                now += 1;
                keyed_pass(&mut r, now);
                assert!(!r.s.running());
                (now, now)
            }
            EndReason::Takeover => unreachable!(),
        };
        let n = r.out.len();
        for t in now + 1..now + 500 {
            keyed_pass(&mut r, t);
        }
        assert_eq!(r.out.len(), n, "{end:?}: no mid-pass send after the end: {:?}", &r.out[n..]);
        let last = r.out.iter().filter(|s| s.kind == Kind::Status).map(|s| s.at).max().unwrap();
        assert!(last <= ended_at && last <= bound_from + BOUND_MS, "{end:?}: the last status packet at {last}, the end at {ended_at}");
    }
}

#[test]
fn after_a_ch394_reset_the_safety_tick_ends_the_session_before_it_pushes_anything_0132_f1() {
    // Gate review 166 F1 on 6e2488be: after a CH394 reset the link is taken as down
    // (chip_reset_link_down), and the safety tick, due after the reset's 200 ms, can run at the
    // pass's first check, before the pass's p2.tick ends the session. tick_limits'
    // update_stream_status then pushed the changed STREAM_STATUS to the owner, against 0132.
    // With tick_key ending the session first, nothing goes to the owner after the reset, and the
    // session end (which unkeys and drops the arm) comes at that safety tick, not a pass later.
    for guard in [false, true] {
        let mut r = Radio::new();
        r.keyed = true;
        let now = running(&mut r);
        let n = r.out.len();
        // The reset: the link taken as down. The pass's first check runs the safety tick.
        r.link_ok = false;
        let ended = r.safety_tick(now + 200, guard);
        if guard {
            assert!(ended, "the session ends at the safety tick");
            assert_eq!(r.s.owner(), None);
            assert_eq!(r.out.len(), n, "nothing to the owner after the reset");
            // The pass's tick and its sends after it: still nothing.
            r.pass(now + 200);
            r.status_keyed((now + 200) * 1_000 + 500);
            assert_eq!(r.out.len(), n);
        } else {
            assert!(r.out.len() > n, "without the end first, STREAM_STATUS went to the ended owner (F1)");
        }
    }
}

/// The whole chain of Table A3-2 under load, from a threshold crossing (T-A3-81 (b) and (c): the
/// injected sample, at a random phase) to its action (A3.10: at most 10 ms). The limits act at
/// tick_limits on the reading they take there. Each step at its maximum in emu's proving rerun on
/// 3683aa56-emu-keys-ddc0 (emulator 535c02bd, its ADC model from the image's clock; refreshed from
/// 2a89969e's 555, 884 and 2964 at gate's O1): tick_limits 294 us, tick_key 897 us, the longest stretch before a check
/// of 1027 (a DDC0 slot, step_slot_us 3005), a check (about 100 us); the five conversions at most
/// 200 us more in each tick_limits. The sample is taken near the start of tick_limits (after the
/// DUC take), the action is at its end; the next safety tick is due SAFETY_TICK_DUE_US after the
/// end of one (P2::safety_tick_due). `read_period_us`: the reading is new only when the last one is
/// this old (the published reading's SENSOR_READ_MS, 10 ms, before 1a); 0: a new reading at every
/// tick (telemetry::fresh). Returns the latest crossing-to-action time over the phases.
fn limits_chain_worst_us(read_period_us: u64) -> u64 {
    use g7250_radio::session::SAFETY_TICK_DUE_US;
    let (tick_limits, conv, tick_key, check, stretch) = (294u64, 200u64, 897u64, 100u64, 3_005u64);
    // Every tick at its slowest: from the end of one tick_limits to the sample in the next.
    let to_sample = SAFETY_TICK_DUE_US + stretch + check + tick_key;
    let period = to_sample + tick_limits + conv;
    // The ticks' sample times, each tick's reading time, and its action.
    let mut ticks = Vec::new();
    let mut last_read: Option<u64> = None;
    for k in 0..40u64 {
        let sample = 1_000 + k * period;
        let read = match last_read {
            Some(r) if sample - r < read_period_us => r,
            _ => sample,
        };
        last_read = Some(read);
        ticks.push((read, sample + tick_limits + conv));
    }
    let mut worst = 0;
    for c in (2_000..30_000).step_by(10) {
        // The first tick whose reading came after the crossing.
        let action = ticks.iter().find(|(read, _)| *read > c).expect("a later reading").1;
        worst = worst.max(action - c);
    }
    worst
}

#[test]
fn a_limit_acts_within_7_5_ms_of_the_crossing_with_a_new_reading_at_every_safety_tick_t_a3_81() {
    let fresh = limits_chain_worst_us(0);
    assert_eq!(g7250_radio::session::SAFETY_TICK_DUE_US, 2_000);
    assert!(fresh <= 7_500, "a new reading at every safety tick: at most {fresh} us");
    // At 3683aa56's maxima: 6990 us at most (one tick period, 6496 us, and the next tick_limits).
    assert!(fresh <= 7_000, "3683aa56's maxima: {fresh} us");
    assert!(fresh < 10_000, "A3.10");
    // The reading new only every 10 ms (as up to 8d74f1fb): the chain passes 10 ms.
    let lazy = limits_chain_worst_us(10_000);
    assert!(lazy > 10_000, "the 10 ms read cadence on top: {lazy} us");
}
