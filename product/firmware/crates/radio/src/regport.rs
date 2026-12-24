// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The 7250 register port's dispatch (B8): a register (memory-mapped) packet from the subnet
//! check to the answer's destination, apart from the board's sends and its fault latch.
//!
//! - [`Dispatch::receive`]: the subnet in force (B11.15), Table B11-1 and B8.5
//!   ([`crate::reggate::before`]), the old owner's notice (A2.4), and the register map
//!   ([`RegMap::handle`]). The session is only read: a register packet never starts a session,
//!   takes one over or feeds its watchdog, and the requesting port does not become the owner
//!   (B4.5; D11; T-B4-04, T-B4-13).
//! - [`route`]: where the answer goes: nowhere when empty, the slow-link extra (B5.8), the
//!   limits on answers to non-owners (B4.4 item 3, B8.5; [`crate::reggate::AnswerLimits`]), and the
//!   owner's or the non-owner counter (B2.7).
//!
//! The board (p2.rs `register_packet`) sends, counts the drops, clears its fault latch after an
//! accepted `FAULT_CLEAR`, unkeys at a mode class change and pushes `TX_STATE` between the two.

use crate::notice::{Notice, Notices};
use crate::reggate::{self, AnswerLimits};
use crate::regmap::{Answer, Pair, RegMap, WriteCtx};
use crate::session::{Addr, OwnSubnet, Session, SlowLinkAnswer, SUBNET_7250};
use g7250_safety::keypath::{KeyPath, Keyer};
use g7250_safety::tx::{ArmContext, KeyContext, TxCore};

/// What became of a register packet (the board counts the drops).
#[allow(clippy::large_enum_variant)] // no heap in this no_std firmware: no Box; the size is accepted
pub enum Received {
    /// From outside the subnet in force: no answer (B11.15; counted by [`OwnSubnet`]).
    Outside,
    /// Shorter than a register packet: dropped and counted (Table B11-1).
    Short,
    /// From port 7250 of another host (another G7250): dropped and counted (B8.5).
    From7250,
    /// Handled by the register map; `owner`: from the session's owner.
    Handled { owner: bool, ans: Answer },
}

/// The parts of the radio a register packet reaches. The session is shared, never mutable.
pub struct Dispatch<'a, R: Keyer> {
    pub session: &'a Session,
    pub subnet: &'a mut OwnSubnet,
    pub notices: &'a mut Notices,
    pub regs: &'a mut RegMap,
    pub tx: &'a mut TxCore,
    pub rf: &'a mut R,
    pub path: &'a mut KeyPath,
    /// The arm and key facts, as the board has them before the packet.
    pub arm: ArmContext,
    pub key: KeyContext,
    /// A firmware update is in progress (`BUSY` first, B8.4).
    pub busy: bool,
}

impl<R: Keyer> Dispatch<'_, R> {
    /// One register packet from `from`. `notice` sends one copy of the old owner's notice
    /// (A2.4), before the packet is handled.
    pub fn receive(&mut self, from: Addr, p: &[u8], now: u64, notice: impl FnOnce(&mut Notice)) -> Received {
        // B11.15: no register answer to a source outside the subnet.
        if !self.subnet.admit(SUBNET_7250, from) {
            return Received::Outside;
        }
        let owner = self.session.owner() == Some(from);
        // Table B11-1 and B8.5.
        match reggate::before(p.len(), owner, from) {
            reggate::Before::Short => return Received::Short,
            reggate::Before::From7250 => return Received::From7250,
            reggate::Before::Handle => {}
        }
        if !owner
            && let Some(n) = self.notices.old_owner_packet(from, now) {
                notice(n);
            }
        let mut c = WriteCtx { from_owner: owner, busy: self.busy, tx: &mut *self.tx, rf: &mut *self.rf, arm: self.arm, key: self.key, path: &mut *self.path, now };
        let ans = self.regs.handle(p, &mut c);
        Received::Handled { owner, ans }
    }
}

/// Where the answer goes (B8.4, B8.5).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dest {
    /// No pairs: no answer.
    Nothing,
    /// Over the record limit of B4.4 item 3: dropped and counted.
    DropRecord,
    /// Over the `NOT_OWNER` limit of B8.5: dropped and counted.
    DropNotOwner,
    /// To the owner's register destination, on the owner's counter.
    Owner(Addr),
    /// To the request's source, on the non-owner counter.
    Other(Addr),
}

/// The answer's route: `extra`, the slow-link answer to send to the source first on the
/// non-owner counter (B5.8), then `dest`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Route {
    pub extra: Option<[Pair; 2]>,
    pub dest: Dest,
}

/// The route of a handled packet's answer.
#[allow(clippy::too_many_arguments)]
pub fn route(session: &Session, refused: &mut SlowLinkAnswer, limits: &mut AnswerLimits, owner: bool, from: Addr, ans: &Answer, link_ok: bool, link_status: u32, now: u64) -> Route {
    if ans.pairs.is_empty() {
        return Route { extra: None, dest: Dest::Nothing };
    }
    let to = if owner { session.register_destination().unwrap_or(from) } else { from };
    // B5.8: on a slow link a CAP_REQUEST is answered with LINK_STATUS and STREAM_STATUS too,
    // under the run requests' limit, and in addition with the record below (B4.4).
    let extra = if ans.record_sent && !link_ok { refused.answer(from, now, link_status) } else { None };
    // B4.4 item 3 and B8.5: the limits on answers to non-owners.
    let dest = match limits.after(owner, from, now, ans.record_sent, ans.not_owner) {
        reggate::After::DropRecord => Dest::DropRecord,
        reggate::After::DropNotOwner => Dest::DropNotOwner,
        reggate::After::Send if owner => Dest::Owner(to),
        reggate::After::Send => Dest::Other(to),
    };
    Route { extra, dest }
}

#[cfg(test)]
mod tests {
    //! B4.5-a: a register (memory-mapped) packet is not C&C (B4.5; D11). It never starts a
    //! session, takes one over or feeds its watchdog, and the requesting port does not become the
    //! owner; a request-only packet is answered to its source (T-B4-04, T-B4-05, T-B4-13).
    use super::*;
    use crate::regmap::addr::{CAP_REQUEST, TX_ARM_STATE};
    use crate::session::{CnC, Event, EndReason, WATCHDOG_MS};
    use g7250_safety::tx::MEASURED;

    const A: Addr = ([192, 168, 1, 5], 50000);
    const A_REG: Addr = ([192, 168, 1, 5], 50007);
    const B: Addr = ([192, 168, 1, 6], 50001);

    struct Rf;
    impl g7250_safety::tx::RfActuator for Rf {
        fn unkey(&mut self) {}
    }
    impl Keyer for Rf {
        fn key(&mut self, _p: &g7250_safety::tx::KeyPermit<'_>) -> bool {
            false
        }
        fn cw_element(&mut self, _on: bool) {}
        fn atu_step(&mut self, _now: u64) -> Option<bool> {
            None
        }
    }

    struct Radio {
        session: Session,
        subnet: OwnSubnet,
        notices: Notices,
        regs: RegMap,
        tx: TxCore,
        path: KeyPath,
        refused: SlowLinkAnswer,
        limits: AnswerLimits,
    }

    impl Radio {
        fn new() -> Self {
            let mut subnet = OwnSubnet::new();
            subnet.set([192, 168, 1, 1], [255, 255, 255, 0]);
            let rec = crate::record::build(&crate::record::Params { fw_version: 0x0001_0001, tx_implemented: false, tx_calibrated: false, rate_384: false, rx_rates: None });
            Radio { session: Session::new(), subnet, notices: Notices::new(), regs: RegMap::new(rec), tx: TxCore::new(1, &MEASURED), path: KeyPath::new(), refused: SlowLinkAnswer::new(), limits: AnswerLimits::new() }
        }

        /// One register packet through the dispatch and its route, as P2::register_packet does.
        fn register(&mut self, from: Addr, pairs: &[Pair], now: u64) -> (Option<bool>, Dest) {
            let (owner, r) = self.register_on(from, pairs, now, true, 0);
            (owner, r.dest)
        }

        /// [`Self::register`] with the link state given: the whole route.
        fn register_on(&mut self, from: Addr, pairs: &[Pair], now: u64, link_ok: bool, link_status: u32) -> (Option<bool>, Route) {
            let mut p = std::vec![0u8, 0, 0, 1];
            for (a, v) in pairs {
                p.extend_from_slice(&a.to_be_bytes());
                p.extend_from_slice(&v.to_be_bytes());
            }
            let mut d = Dispatch { session: &self.session, subnet: &mut self.subnet, notices: &mut self.notices, regs: &mut self.regs, tx: &mut self.tx, rf: &mut Rf, path: &mut self.path, arm: ArmContext::default(), key: KeyContext::default(), busy: false };
            match d.receive(from, &p, now, |_| {}) {
                Received::Handled { owner, ans } => (Some(owner), route(&self.session, &mut self.refused, &mut self.limits, owner, from, &ans, link_ok, link_status, now)),
                _ => (None, Route { extra: None, dest: Dest::Nothing }),
            }
        }

        /// A's session: General (watchdog on, register port 50007), then a run request.
        fn start_a(&mut self, now: u64) {
            let mut g = std::vec![0u8; 60];
            g[38] = 1;
            g[31..33].copy_from_slice(&A_REG.1.to_be_bytes());
            self.session.on_cnc(A, CnC::General, &g, now, true);
            let mut hp = std::vec![0u8; 1444];
            hp[4] = 1;
            self.session.on_cnc(A, CnC::HighPriority, &hp, now, true);
            assert!(self.session.running() && self.session.owner() == Some(A));
        }
    }

    #[test]
    fn a_cap_request_on_a_slow_link_gets_the_record_and_the_status_pair_under_their_limits_t_b4_16_t_b5_12() {
        // T-B4-16, T-B5-12 (B5.8; B4.4): on a link that is not up at 100 Mbit/s a CAP_REQUEST is
        // answered with the record and with LINK_STATUS and STREAM_STATUS; the status pair at
        // most once per 100 ms per source and 10 per second in total. On a good link, no pair.
        use crate::regmap::addr::{LINK_STATUS, STREAM_STATUS};
        let slow = 10 | 1 << 24;
        let pair = Some([(LINK_STATUS, slow), (STREAM_STATUS, SlowLinkAnswer::STREAM_STATUS)]);
        let mut r = Radio::new();
        let (_, at) = r.register_on(B, &[(CAP_REQUEST, 1)], 100, false, slow);
        assert_eq!(at, Route { extra: pair, dest: Dest::Other(B) }, "the record and the pair");
        let (_, at) = r.register_on(B, &[(CAP_REQUEST, 1)], 150, false, slow);
        assert_eq!(at.extra, None, "50 ms later: no pair");
        let (_, at) = r.register_on(B, &[(CAP_REQUEST, 1)], 1_201, false, slow);
        assert_eq!(at, Route { extra: pair, dest: Dest::Other(B) }, "a second later: both again");
        // The 100 ms bound exactly: 100 ticks after is within it (a tick may be short, apart is
        // strict), 101 after is not.
        assert_eq!(r.register_on(B, &[(CAP_REQUEST, 1)], 1_301, false, slow).1.extra, None, "100 ms: held back");
        assert_eq!(r.register_on(B, &[(CAP_REQUEST, 1)], 1_302, false, slow).1.extra, pair, "101 ms: answered");
        // Twelve other sources within one second: the pair at most 10 times in total.
        let mut r = Radio::new();
        let mut pairs = 0;
        for k in 0..12u8 {
            let (_, at) = r.register_on(([192, 168, 1, 100 + k], 40000), &[(CAP_REQUEST, 1)], 5_000 + 50 * k as u64, false, slow);
            pairs += at.extra.is_some() as u32;
        }
        assert_eq!(pairs, 10, "10 per second in total");
        // A good link: the record alone.
        let mut r = Radio::new();
        let (_, at) = r.register_on(B, &[(CAP_REQUEST, 1)], 100, true, 100);
        assert_eq!(at, Route { extra: None, dest: Dest::Other(B) });
    }

    #[test]
    fn a_non_owners_write_is_answered_not_owner_to_the_writer_t_b8_06() {
        // T-B8-06 (B5.5): while A's session runs, B's write (other than CAP_REQUEST) is answered
        // NOT_OWNER to B itself, on the non-owner route; no takeover, no watchdog feed.
        let mut r = Radio::new();
        r.start_a(0);
        let (owner, dest) = r.register(B, &[(TX_ARM_STATE, 1)], 100);
        // Dest::Other is the route the board sends on the non-owner counter (Dest's doc); the
        // counter itself is the board's, not asserted here.
        assert_eq!((owner, dest), (Some(false), Dest::Other(B)), "to the writer, on the non-owner route");
        assert_eq!(r.session.owner(), Some(A), "no takeover");
        // No watchdog feed: it still runs out from A's last C&C packet at 0.
        assert_eq!(r.session.tick(WATCHDOG_MS - 1, true, true), None);
        assert!(matches!(r.session.tick(WATCHDOG_MS, true, true), Some(Event::Ended { owner: A, reason: EndReason::Watchdog })));
    }

    #[test]
    fn an_old_owners_register_write_gets_not_owner_at_its_source_and_the_notice_each_under_its_own_limit_t_a2_13() {
        // T-A2-13 (A2.4; B8.5): A (General bytes 31-32 = 50007) is taken over by B. A's register
        // writes every 30 ms within the 5 s: each answer NOT_OWNER goes to A's source port, each
        // notice to A's register destination, each at most one per 100 ms, and neither limit
        // consumes the other: both are sent for the same packets.
        let mut r = Radio::new();
        r.start_a(0);
        r.session.on_cnc(B, CnC::HighPriority, &{
            let mut hp = std::vec![0u8; 1444];
            hp[4] = 1;
            hp
        }, 10, true);
        assert_eq!(r.session.owner(), Some(B));
        // As the board does at the takeover (p2.rs): the notice to A's register destination.
        r.notices.start(A_REG, A, 0x0400_0000, 5, 10).0.sent_one();
        let (mut answered, mut noticed) = (std::vec![], std::vec![]);
        for now in (40..=400u64).step_by(30) {
            let mut p = std::vec![0u8, 0, 0, 1];
            p.extend_from_slice(&TX_ARM_STATE.to_be_bytes());
            p.extend_from_slice(&1u32.to_be_bytes());
            let mut d = Dispatch { session: &r.session, subnet: &mut r.subnet, notices: &mut r.notices, regs: &mut r.regs, tx: &mut r.tx, rf: &mut Rf, path: &mut r.path, arm: ArmContext::default(), key: KeyContext::default(), busy: false };
            let got = d.receive(A, &p, now, |n| {
                assert_eq!((n.to, n.value), (A_REG, 0x0400_0000), "the notice to A's register destination");
                n.sent_one();
                noticed.push(now);
            });
            let Received::Handled { owner, ans } = got else { panic!("handled") };
            assert!(!owner);
            assert!(ans.not_owner, "NOT_OWNER");
            match route(&r.session, &mut r.refused, &mut r.limits, owner, A, &ans, true, 0, now).dest {
                Dest::Other(to) => {
                    assert_eq!(to, A, "NOT_OWNER at A's source port");
                    answered.push(now);
                }
                Dest::DropNotOwner => {}
                d => panic!("{d:?}"),
            }
        }
        assert_eq!(answered, [40, 160, 280, 400], "NOT_OWNER: one per 100 ms");
        assert_eq!(noticed, answered, "the notice: one per 100 ms, the same packets");
    }

    impl Radio {
        /// One C&C packet as p2.rs takes it: the session's events (each end through
        /// regmap::end_session with p2.rs's drop reason, each start applying the new owner's
        /// set-up: PA enable from its General packet, its kept DUC settings), then the owner's
        /// DUC-specific settings or General PA enable.
        fn cnc(&mut self, from: Addr, kind: CnC, p: &[u8], now: u64) {
            use crate::regmap::{end_session, EndDrop};
            use g7250_safety::tx::DropReason;
            for e in self.session.on_cnc(from, kind, p, now, true) {
                match e {
                    Event::Ended { reason, .. } => {
                        let drop = match reason {
                            EndReason::Stop => EndDrop::Reason(DropReason::RunCleared),
                            EndReason::Watchdog => EndDrop::Reason(DropReason::Watchdog),
                            EndReason::Takeover => EndDrop::Takeover,
                            EndReason::LinkDown => EndDrop::Reason(DropReason::LinkDown),
                        };
                        end_session(&mut self.regs, &mut self.tx, &mut self.path, drop, &mut Rf);
                    }
                    Event::Started { .. } => {
                        let pa = self.session.general.is_some_and(|g| g.pa_enable);
                        self.path.pa_enable(pa, &mut self.tx, &mut Rf);
                        if let Some((d, c)) = self.session.duc_setup.take() {
                            self.path.set_duc(d, c);
                        }
                        self.regs.tx_state = self.path.tx_state();
                    }
                    _ => {}
                }
            }
            if self.session.owner() == Some(from) {
                match kind {
                    CnC::DucSpecific => {
                        let _ = self.path.on_duc_specific(p);
                    }
                    CnC::General => {
                        let on = self.session.general.is_some_and(|g| g.pa_enable);
                        self.path.pa_enable(on, &mut self.tx, &mut Rf);
                    }
                    _ => {}
                }
                self.regs.tx_state = self.path.tx_state();
            }
        }
    }

    #[test]
    fn after_a_high_priority_only_takeover_or_a_run_bit_restart_the_a3_6a_settings_are_the_session_start_ones_t_a2_14() {
        // T-A2-14 (A3.6a; fw-m2's A1 on a611965d), through the session and regmap::end_session
        // as p2.rs drives them: A sets PA enable (General byte 58) and, with a DUC-specific
        // packet, CW select, break-in, hang delay 500 ms, RF delay 20 ms, 20 wpm, EER and a DUC0
        // rate and size other than 192 and 24. Then (a) B takes over with a High Priority packet
        // only, or (b) A clears run and starts again with a run bit only. The mechanism of (b):
        // the owner's run 0 ends the session (EndReason::Stop), p2.rs ends it with RUN_CLEARED
        // through end_session, which calls KeyPath::session_end; the restart carries General
        // over without byte 58 bit [0] (B5.4 item 1) and carries no DUC settings. Either way:
        // the session-start DUC settings (192/24, no EER) and TX_STATE bit 4 (PA disabled).
        use g7250_safety::cw::DucSettings;
        let hp = |run: bool| {
            let mut p = std::vec![0u8; 1444];
            p[4] = run as u8;
            p
        };
        let mut general = std::vec![0u8; 60];
        general[38] = 1;
        general[58] = 1;
        let mut duc = std::vec![0u8; 60];
        duc[5] = 0x80 | 0x02 | 0x08 | 0x01;
        duc[9] = 20;
        duc[11..13].copy_from_slice(&500u16.to_be_bytes());
        duc[13] = 20;
        duc[14..16].copy_from_slice(&96u16.to_be_bytes());
        duc[16] = 16;
        for takeover in [true, false] {
            let mut r = Radio::new();
            r.cnc(A, CnC::General, &general, 0);
            r.cnc(A, CnC::HighPriority, &hp(true), 1);
            r.cnc(A, CnC::DucSpecific, &duc, 2);
            assert_eq!(r.session.owner(), Some(A));
            let a = *r.path.duc();
            assert!(a.eer && a.cw_select && a.break_in && a.hang_ms == 500 && a.rf_delay_ms == 20 && a.speed_wpm == 20 && !a.format_ok());
            assert_eq!(r.regs.tx_state & 0x10, 0, "A: PA enabled");
            if takeover {
                r.cnc(B, CnC::HighPriority, &hp(true), 10);
                assert_eq!(r.session.owner(), Some(B), "B took over");
            } else {
                r.cnc(A, CnC::HighPriority, &hp(false), 10);
                assert!(!r.session.running(), "run 0: a stop");
                r.cnc(A, CnC::HighPriority, &hp(true), 20);
                assert_eq!(r.session.owner(), Some(A), "restarted by the run bit");
                assert!(r.session.general.is_some_and(|g| !g.pa_enable), "General carried over without byte 58 bit [0]");
            }
            assert_eq!(*r.path.duc(), DucSettings::SESSION_START, "takeover {takeover}");
            assert!(r.path.duc().format_ok() && !r.path.duc().refused(), "192/24, no EER (takeover {takeover})");
            assert_eq!(r.regs.tx_state & 0x10, 0x10, "PA disabled (takeover {takeover})");
            assert_eq!(r.path.tx_state() & 0x10, 0x10);
        }
    }

    #[test]
    fn a_request_only_packet_without_a_session_starts_none_and_is_answered_to_its_source_t_b4_04() {
        let mut r = Radio::new();
        let (owner, dest) = r.register(B, &[(CAP_REQUEST, 1)], 100);
        assert_eq!(owner, Some(false));
        assert_eq!(dest, Dest::Other(B), "answered to the request's source, on the non-owner counter");
        assert!(!r.session.running() && r.session.owner().is_none(), "no session started");
    }

    #[test]
    fn a_request_from_the_future_session_socket_does_not_make_it_the_owner_t_b4_13() {
        let mut r = Radio::new();
        // The socket a host will start its session from, before its first General packet.
        let (owner, dest) = r.register(A, &[(CAP_REQUEST, 1)], 100);
        assert_eq!((owner, dest), (Some(false), Dest::Other(A)));
        assert!(r.session.owner().is_none());
        // A later register packet still finds no owner.
        assert_eq!(r.register(A, &[(TX_ARM_STATE, 0)], 200).0, Some(false));
        assert!(r.session.owner().is_none());
    }

    #[test]
    fn register_packets_never_take_over_or_feed_the_watchdog_t_b4_05() {
        let mut r = Radio::new();
        r.start_a(0);
        // Another host's request and writes, and the owner's own register packets, all within
        // the watchdog time: none takes the session over or feeds the watchdog.
        for t in [100u64, 400, 700, WATCHDOG_MS - 1] {
            let (owner, dest) = r.register(B, &[(CAP_REQUEST, 1)], t);
            assert_eq!(owner, Some(false));
            assert!(matches!(dest, Dest::Other(B) | Dest::DropRecord), "{dest:?}");
            assert_eq!(r.register(B, &[(TX_ARM_STATE, 0)], t).0, Some(false));
            assert_eq!(r.register(A, &[(CAP_REQUEST, 1)], t).0, Some(true), "the owner's packets are the owner's");
            assert_eq!(r.session.owner(), Some(A), "B did not take over");
        }
        // The watchdog runs out from A's last C&C packet at 0, as if no register packet came.
        assert_eq!(r.session.tick(WATCHDOG_MS - 1, true, true), None);
        assert!(matches!(r.session.tick(WATCHDOG_MS, true, true), Some(Event::Ended { owner: A, reason: EndReason::Watchdog })));
        // The owner's register packets go to its register destination.
        let mut r = Radio::new();
        r.start_a(0);
        assert_eq!(r.register(A, &[(CAP_REQUEST, 1)], 10), (Some(true), Dest::Owner(A_REG)));
    }

    impl Radio {
        /// The dispatch's verdict on raw packet bytes, by name (the board counts each drop on
        /// its own counter: Short, From7250; Outside on the subnet's).
        fn verdict(&mut self, from: Addr, p: &[u8]) -> &'static str {
            let mut d = Dispatch { session: &self.session, subnet: &mut self.subnet, notices: &mut self.notices, regs: &mut self.regs, tx: &mut self.tx, rf: &mut Rf, path: &mut self.path, arm: ArmContext::default(), key: KeyContext::default(), busy: false };
            match d.receive(from, p, 10, |_| {}) {
                Received::Outside => "outside",
                Received::Short => "short",
                Received::From7250 => "from 7250",
                Received::Handled { .. } => "handled",
            }
        }
    }

    #[test]
    fn packets_another_g7250_or_outside_the_subnet_send_are_dropped_before_the_register_map() {
        // fw-m2's review of 464419d: each drop by its own verdict, as the board counts them.
        let mut r = Radio::new();
        let cap: [u8; 12] = [0, 0, 0, 1, 0x01, 0x00, 0, 0, 0, 1, 0, 0];
        let one = &cap[..10];
        assert_eq!(r.verdict(B, one), "handled", "a well-formed request from the subnet");
        assert_eq!(r.verdict(([192, 168, 1, 7], 7250), one), "from 7250", "another G7250's register port (B8.5)");
        assert_eq!(r.verdict(([10, 0, 0, 1], 50000), one), "outside", "outside the subnet in force (B11.15)");
        assert_eq!(r.verdict(B, &cap[..crate::reggate::MIN_LEN - 1]), "short", "shorter than a register packet (Table B11-1)");
        // The subnet check comes first: a short packet from outside is outside, not short.
        assert_eq!(r.verdict(([10, 0, 0, 1], 50000), &cap[..2]), "outside");
        assert!(r.session.owner().is_none());
    }
}
