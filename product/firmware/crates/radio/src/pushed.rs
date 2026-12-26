// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The on-change pushes of the status registers whose changes have no event of their own
//! (B8.2 "whenever data changes"; Table B8-2 "Sent"): `LINK_STATUS` and `WATCHDOG_STATE` on
//! change, `TX_ARM_TOKEN` and `TX_ARM_STATE` on every change.
//!
//! The board pushes most registers where it makes the change (TX_STATE, LIMIT_STATUS, the
//! fault set, ...). These four change in many places (a General packet, an arm or disarm, a
//! drop, the link), so instead the board notes every pair it sends to the owner
//! ([`Pushed::note`]) and, once per step, sends the ones whose value in force differs from the
//! last value the owner was sent ([`Pushed::due`]). A value already in an answer or another push
//! is not sent twice.

use crate::regmap::{addr, Pair};

/// The registers this module pushes on change.
/// STREAM_STATUS too (Table B8-2 "Sent: on change"; T-B8-01): it follows many inputs (the
/// session, the link, the key path, the measurement flag, a calibration change), so the board
/// recomputes it every step and this module sends it when it differs (fw re-audit item 12,
/// spec's answer of 2026-12-08: the push conforms, B8.2).
pub const TRACKED: [u16; 5] = [addr::LINK_STATUS, addr::TX_ARM_TOKEN, addr::TX_ARM_STATE, addr::WATCHDOG_STATE, addr::STREAM_STATUS];

/// The last value of each [`TRACKED`] register sent to the owner of the running session.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pushed {
    last: [Option<u32>; TRACKED.len()],
}

impl Pushed {
    pub const fn new() -> Self {
        Self { last: [None; TRACKED.len()] }
    }

    /// Pairs sent to the owner (an answer, a push, the session-start pairs): their values are
    /// what the owner holds now.
    pub fn note(&mut self, pairs: &[Pair]) {
        for &(a, v) in pairs {
            if let Some(i) = TRACKED.iter().position(|t| *t == a) {
                self.last[i] = Some(v);
            }
        }
    }

    /// The pairs to push now: each tracked register whose value in force (`now`, any order)
    /// differs from the last value sent. A register never sent in this session is not due: the
    /// session-start pairs send all four first. The caller sends them and notes them.
    pub fn due(&self, now: &[Pair]) -> heapless::Vec<Pair, { TRACKED.len() }> {
        let mut out = heapless::Vec::new();
        for (i, t) in TRACKED.iter().enumerate() {
            if let (Some(last), Some(&(_, v))) = (self.last[i], now.iter().find(|p| p.0 == *t))
                && v != last {
                    let _ = out.push((*t, v));
                }
        }
        out
    }

    /// The session ended: the next owner gets the session-start pairs first.
    pub fn session_end(&mut self) {
        *self = Self::new();
    }
}

/// Distinct event registers a batch holds: more than Table B8-2 has.
pub const EVENT_PAIRS: usize = 16;
/// "Event registers immediately on change, at most one packet per 1 ms" (B9.4; record field
/// `tlm_rates` [7:0]).
pub const EVENT_SPACING_MS: u64 = 1;

/// The event pushes of one step, sent as one packet at most once per [`EVENT_SPACING_MS`]
/// (B9.4). A register changed twice before its packet goes carries its latest value once. What
/// cannot go yet waits for the next step, which comes within the 5 ms of "immediately"
/// (the session's 2 ms tick).
#[derive(Clone, Debug, Default)]
pub struct Events {
    pending: heapless::Vec<Pair, EVENT_PAIRS>,
    last_ms: Option<u64>,
}

impl Events {
    pub const fn new() -> Self {
        Self { pending: heapless::Vec::new(), last_ms: None }
    }

    /// Changed event registers, in the order of their changes; a register already waiting
    /// takes the new value in its place. Not inlined: 9 callers in the board, about 70 bytes
    /// each (flash savings item 2, openg7250 on the flash at 87.7 %).
    #[inline(never)]
    pub fn add(&mut self, pairs: &[Pair]) {
        for &(a, v) in pairs {
            match self.pending.iter_mut().find(|p| p.0 == a) {
                Some(p) => p.1 = v,
                None => {
                    // Cannot fill: EVENT_PAIRS is above the number of event registers.
                    let _ = self.pending.push((a, v));
                }
            }
        }
    }

    /// The packet to send at `now`, if one is waiting and the last one went at least
    /// [`EVENT_SPACING_MS`] before.
    pub fn take(&mut self, now: u64) -> Option<heapless::Vec<Pair, EVENT_PAIRS>> {
        if self.pending.is_empty() || self.last_ms.is_some_and(|t| now.saturating_sub(t) < EVENT_SPACING_MS) {
            return None;
        }
        self.last_ms = Some(now);
        Some(core::mem::take(&mut self.pending))
    }

    /// Whether a packet is waiting (the step must come again).
    pub fn waiting(&self) -> bool {
        !self.pending.is_empty()
    }

    /// The session ended: nothing waiting goes to the next owner.
    pub fn session_end(&mut self) {
        self.pending.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use addr::*;

    fn start() -> Pushed {
        let mut p = Pushed::new();
        // The session-start pairs (regmap::session_start_pairs) carry all four.
        p.note(&[(TX_ARM_TOKEN, 0x1234), (TX_ARM_STATE, 0), (TX_STATE, 0), (WATCHDOG_STATE, 0b110), (STREAM_STATUS, 1), (LINK_STATUS, 100)]);
        p
    }

    fn now(token: u32, arm: u32, wd: u32, link: u32) -> [Pair; 4] {
        [(TX_ARM_TOKEN, token), (TX_ARM_STATE, arm), (WATCHDOG_STATE, wd), (LINK_STATUS, link)]
    }

    #[test]
    fn nothing_is_due_while_nothing_changed_t_b8_01() {
        let p = start();
        assert!(p.due(&now(0x1234, 0, 0b110, 100)).is_empty());
    }

    #[test]
    fn a_disarm_pushes_the_new_token_after_the_answer_that_carried_tx_arm_state() {
        // The answer to TX_ARM = 0 carries TX_ARM_STATE (B8.4); the token changed too (A3.2), and
        // TX_ARM_TOKEN is "sent on every change": only the token is due.
        let mut p = start();
        p.note(&[(TX_ARM_STATE, 0x0100_0000)]);
        assert_eq!(p.due(&now(0x5678, 0x0100_0000, 0b110, 100)).as_slice(), &[(TX_ARM_TOKEN, 0x5678)]);
        p.note(&[(TX_ARM_TOKEN, 0x5678)]);
        assert!(p.due(&now(0x5678, 0x0100_0000, 0b110, 100)).is_empty(), "sent once");
    }

    #[test]
    fn a_general_packet_that_changes_the_watchdog_and_a_link_change_are_pushed() {
        let p = start();
        // General byte 38 [0] written 1: WATCHDOG_STATE bits 0-2 change (B5.6).
        assert_eq!(p.due(&now(0x1234, 0, 0b011, 100)).as_slice(), &[(WATCHDOG_STATE, 0b011)]);
        // The link renegotiated at 1000 Mbit/s full duplex (B5.8).
        assert_eq!(p.due(&now(0x1234, 0, 0b110, 1000 | 1 << 16)).as_slice(), &[(LINK_STATUS, 1000 | 1 << 16)]);
        // Both, in the order of TRACKED.
        assert_eq!(p.due(&now(0x1234, 0, 0b011, 1000)).as_slice(), &[(LINK_STATUS, 1000), (WATCHDOG_STATE, 0b011)]);
    }

    #[test]
    fn an_arm_state_change_without_an_answer_is_pushed_once() {
        // An inhibit that starts while armed (state 1 -> 2) changes TX_ARM_STATE with no write.
        let mut p = start();
        p.note(&[(TX_ARM_STATE, 1)]);
        let d = p.due(&now(0x1234, 2, 0b110, 100));
        assert_eq!(d.as_slice(), &[(TX_ARM_STATE, 2)]);
        p.note(&d);
        assert!(p.due(&now(0x1234, 2, 0b110, 100)).is_empty());
    }

    #[test]
    fn before_the_session_start_pairs_and_after_the_end_nothing_is_due() {
        let mut p = Pushed::new();
        assert!(p.due(&now(1, 2, 3, 4)).is_empty(), "no session-start pairs yet");
        p = start();
        p.session_end();
        assert!(p.due(&now(1, 2, 3, 4)).is_empty(), "the next owner starts with the start pairs");
        // Other registers in a noted packet change nothing here.
        p.note(&[(TX_STATE, 9), (SENSOR_VALID, 3)]);
        assert_eq!(p, Pushed::new());
    }

    #[test]
    fn a_stream_status_change_with_no_packet_of_its_own_is_pushed_once_t_b8_01() {
        // B8-SS-c: STREAM_STATUS is "Sent: on change" (Table B8-2). The session-start pairs
        // carried 1; the measurement flag (or a calibration, the link) changes DUC0's byte with no
        // packet that carries it: due in the step that sees it (the board's step is 2 ms, within
        // T-B8-01's 5 ms), once.
        let mut p = start();
        let with = |s: u32| [(TX_ARM_TOKEN, 0x1234), (TX_ARM_STATE, 0), (WATCHDOG_STATE, 0b110), (LINK_STATUS, 100), (STREAM_STATUS, s)];
        assert!(p.due(&with(1)).is_empty(), "unchanged: nothing");
        let d = p.due(&with(0x0901));
        assert_eq!(d.as_slice(), &[(STREAM_STATUS, 0x0901)]);
        p.note(&d);
        assert!(p.due(&with(0x0901)).is_empty(), "sent once");
        // A change already carried by another push (the board's direct push on a C&C packet) is
        // not sent again.
        p.note(&[(STREAM_STATUS, 0x0909)]);
        assert!(p.due(&with(0x0909)).is_empty());
        // Before the session-start pairs: nothing, the start pairs carry it first.
        assert!(Pushed::new().due(&with(5)).is_empty());
    }

    #[test]
    fn event_pushes_of_one_step_go_as_one_packet_at_most_one_per_ms_b9_4() {
        // B9.4: event registers immediately on change, at most one packet per 1 ms.
        let mut e = Events::new();
        assert_eq!(e.take(0), None, "nothing waiting");
        // One step that changes TX_STATE, LIMIT_STATUS and TRIP_COUNT, LIMIT_INHIBIT: one packet.
        e.add(&[(TX_STATE, 1)]);
        e.add(&[(LIMIT_STATUS, 4), (TRIP_COUNT, 1)]);
        e.add(&[(LIMIT_INHIBIT, 2)]);
        let p = e.take(100).expect("one packet");
        assert_eq!(p.as_slice(), &[(TX_STATE, 1), (LIMIT_STATUS, 4), (TRIP_COUNT, 1), (LIMIT_INHIBIT, 2)]);
        assert!(!e.waiting());
        // Another change in the same ms waits for the next ms; a second change of the same
        // register before then goes once, with its latest value.
        e.add(&[(TX_STATE, 0)]);
        e.add(&[(SENSOR_VALID, 3), (TX_STATE, 0x0400_0000)]);
        assert_eq!(e.take(100), None);
        assert!(e.waiting());
        assert_eq!(e.take(101).expect("next ms").as_slice(), &[(TX_STATE, 0x0400_0000), (SENSOR_VALID, 3)]);
        // A session end drops what waits.
        e.add(&[(ATU_STATE, 5)]);
        e.session_end();
        assert_eq!(e.take(500), None);
    }
}
