// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Stale High Priority packets (B11.6a; 0022 §35, §55, §56, §72): the order filter in front of
//! the key path. A reordered or duplicated High Priority packet can carry an old PTT or CWX value
//! and so make a false 0→1 edge.
//!
//! - Unnumbered mode (every session starts, and every takeover and resynchronisation restarts,
//!   in it): a 0→1 edge of PTT, or of the CWX request, is accepted only if it arrives 10 ms or
//!   more after `t_ref`, the latest earlier packet of the session in which that bit read 1
//!   (whether or not it keyed), else the latest arm confirmation. A failed edge is ignored and
//!   not latched; the bit then counts as 1 for the next edge.
//! - Numbered mode engages with the third of three consecutive packets whose numbers are
//!   non-zero and each newer than the one before (RFC 1982, 32 bits; 0 is never newer); until
//!   then the unnumbered rule applies, also to those three. In numbered mode a packet whose number
//!   is not newer than the last one accepted is discarded with no effect and counted
//!   (`hp_stale`).
//! - Resynchronisation: the fifth not-newer packet in a row, or a packet older than the last
//!   accepted by more than 2¹⁶, leaves numbered mode (logged, `hp_resync`); that packet is acted
//!   on, except that a 0→1 edge in it is ignored and not latched.
//! - Release in a discarded packet: a 0 of the request the radio is keyed by unkeys (reason 1,
//!   arm kept; `hp_release`); the bit then counts as 1 until an accepted packet reads 0.
//!
//! Arrival times are in ms (resolution 1 ms); the rule is applied exactly at 10 ms, which meets
//! "ignore 9 ms or less, accept 11 ms or more".

/// The least time from `t_ref` to an accepted 0→1 edge, ms (B11.6a).
pub const EDGE_MS: u64 = 10;
/// Not-newer packets in a row that resynchronise (the fifth).
pub const RESYNC_RUN: u8 = 5;
/// A packet older than the last accepted by more than this resynchronises at once.
pub const RESYNC_AGE: u32 = 1 << 16;

/// RFC 1982 serial-number arithmetic, 32 bits: whether `a` is newer than `b`; 0 is never newer.
pub fn newer(a: u32, b: u32) -> bool {
    a != 0 && a != b && a.wrapping_sub(b) < 1 << 31
}

/// One request bit (PTT, or the CWX request) as the filter sees it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Bit {
    /// The value the next edge is judged against (a failed or stale edge leaves it at 1).
    counts_as: bool,
    /// Arrival of the latest packet acted on in which the bit read 1.
    last_one_ms: Option<u64>,
}

/// What the key path does with one High Priority packet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Verdict {
    /// Act on the packet (false: discarded with no effect, B11.1).
    pub act: bool,
    /// A 0→1 edge of PTT, of the CWX request, that may key.
    pub ptt_edge: bool,
    pub cwx_edge: bool,
    /// The packet was discarded but releases the request the radio is keyed by: unkey with
    /// reason 1, arm kept.
    pub release: bool,
    /// This packet resynchronised (log it).
    pub resynced: bool,
}

/// Which request keys the radio, for the release rule.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyedBy {
    Ptt,
    Cwx,
}

/// The order filter of one session.
#[derive(Clone, Copy, Debug, Default)]
pub struct HpOrder {
    numbered: bool,
    /// Unnumbered: the last number and how many consecutive non-zero newer numbers end with it.
    run_last: Option<u32>,
    run: u8,
    /// Numbered: the last number accepted, and the not-newer packets in a row since.
    accepted: u32,
    stale_run: u8,
    /// The latest arm confirmation (`t_ref` when no packet had the bit at 1).
    armed_ms: Option<u64>,
    ptt: Bit,
    cwx: Bit,
    /// `hp_stale`, `hp_resync`, `hp_release` (Table M-6).
    pub stale: u64,
    pub resync: u64,
    pub release: u64,
}

impl HpOrder {
    pub const fn new() -> Self {
        HpOrder { numbered: false, run_last: None, run: 0, accepted: 0, stale_run: 0, armed_ms: None, ptt: Bit { counts_as: false, last_one_ms: None }, cwx: Bit { counts_as: false, last_one_ms: None }, stale: 0, resync: 0, release: 0 }
    }

    /// A new session, or a takeover: unnumbered mode, nothing remembered; the counters stay.
    pub fn session_start(&mut self) {
        *self = HpOrder { stale: self.stale, resync: self.resync, release: self.release, ..HpOrder::new() };
    }

    /// An arm was confirmed at `now` (B10.2 item 4).
    pub fn arm_confirmed(&mut self, now: u64) {
        self.armed_ms = Some(now);
    }

    pub fn numbered(&self) -> bool {
        self.numbered
    }

    /// Whether [`Self::on_packet`] would discard a packet numbered `seq` now, without changing
    /// anything: numbered mode, not newer than the last one accepted, and not the packet that
    /// resynchronises (the fifth in a row, or one older by more than 2^16). The caller keeps such
    /// a packet from everything but the key path (B11.1: no effect; B5.6: it feeds no session
    /// watchdog, run and stop alike), and the key path's `on_packet` then counts it.
    pub fn discards(&self, seq: u32) -> bool {
        if !self.numbered || newer(seq, self.accepted) {
            return false;
        }
        let far = self.accepted.wrapping_sub(seq) > RESYNC_AGE && seq != 0;
        !(self.stale_run + 1 >= RESYNC_RUN || far)
    }

    /// One High Priority packet of the owner that is otherwise acted on: its number (bytes 0-3),
    /// arrival time, PTT bit and CWX request; and what the radio is keyed by now.
    pub fn on_packet(&mut self, seq: u32, now: u64, ptt: bool, cwx: bool, keyed_by: Option<KeyedBy>) -> Verdict {
        let mut resynced = false;
        if self.numbered {
            if newer(seq, self.accepted) {
                self.accepted = seq;
                self.stale_run = 0;
            } else {
                self.stale_run += 1;
                let far = self.accepted.wrapping_sub(seq) > RESYNC_AGE && seq != 0;
                if self.stale_run >= RESYNC_RUN || far {
                    // Resynchronise: back to unnumbered; this packet is acted on below.
                    self.numbered = false;
                    self.stale_run = 0;
                    self.run_last = None;
                    self.run = 0;
                    self.resync += 1;
                    resynced = true;
                } else {
                    // Discarded; a 0 of the request the radio is keyed by is a release.
                    self.stale += 1;
                    let release = matches!((keyed_by, ptt, cwx), (Some(KeyedBy::Ptt), false, _) | (Some(KeyedBy::Cwx), _, false));
                    if release {
                        self.release += 1;
                        // The bit counts as 1 until an accepted packet reads 0.
                        match keyed_by {
                            Some(KeyedBy::Ptt) => self.ptt.counts_as = true,
                            Some(KeyedBy::Cwx) => self.cwx.counts_as = true,
                            None => {}
                        }
                    }
                    return Verdict { act: false, release, ..Verdict::default() };
                }
            }
        } else if !resynced {
            // Engaging numbered mode: three consecutive non-zero, each newer than the one before.
            match self.run_last {
                Some(l) if newer(seq, l) => self.run += 1,
                _ => self.run = (seq != 0) as u8,
            }
            self.run_last = Some(seq);
        }
        let ptt_edge = self.edge(Which::Ptt, ptt, now, resynced);
        let cwx_edge = self.edge(Which::Cwx, cwx, now, resynced);
        if !self.numbered && !resynced && self.run >= 3 {
            // The third packet itself was judged by the unnumbered rule above.
            self.numbered = true;
            self.accepted = seq;
            self.stale_run = 0;
        }
        Verdict { act: true, ptt_edge, cwx_edge, release: false, resynced }
    }

    // Out of line (the flash budget; paired with 0152 (a) and (b1), openg7250's (a) on f3857a77).
    #[inline(never)]
    fn edge(&mut self, w: Which, v: bool, now: u64, resynced: bool) -> bool {
        let numbered = self.numbered;
        let armed = self.armed_ms;
        let b = match w {
            Which::Ptt => &mut self.ptt,
            Which::Cwx => &mut self.cwx,
        };
        let rising = v && !b.counts_as;
        let t_ref = b.last_one_ms.or(armed);
        let ok = rising && !resynced && (numbered || t_ref.is_none_or(|t| now.saturating_sub(t) >= EDGE_MS));
        b.counts_as = v;
        if v {
            b.last_one_ms = Some(now);
        }
        ok
    }
}

#[derive(Clone, Copy)]
enum Which {
    Ptt,
    Cwx,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serial_numbers_rfc_1982_and_0_is_never_newer() {
        assert!(newer(2, 1));
        assert!(!newer(1, 1));
        assert!(!newer(1, 2));
        assert!(newer(1, 0xFFFF_FFFF), "the wrap: 1 after 0xFFFFFFFF is newer");
        assert!(!newer(0, 0xFFFF_FFFF), "0 is never newer");
        assert!(!newer(0, 5));
        assert!(newer(0x8000_0000, 1) && !newer(0x8000_0001, 1), "half the space");
    }

    /// Unnumbered packets (number 0): (arrival, PTT) → whether the edge may key.
    fn unnumbered(o: &mut HpOrder, at: u64, ptt: bool) -> bool {
        let v = o.on_packet(0, at, ptt, false, None);
        assert!(v.act);
        v.ptt_edge
    }

    #[test]
    fn the_test_vector_of_b11_6a_t_b11_13() {
        let mut o = HpOrder::new();
        o.arm_confirmed(0);
        let vector = [(20, true, true), (25, false, false), (28, true, false), (30, true, false), (40, false, false), (42, true, true), (45, false, false), (50, true, false), (55, false, false), (60, true, true)];
        for (t, ptt, keys) in vector {
            assert_eq!(unnumbered(&mut o, t, ptt), keys, "at {t} ms");
        }
    }

    #[test]
    fn unnumbered_1_0_1_within_5_ms_keys_once_and_10_ms_later_keys_again_t_b11_11() {
        let mut o = HpOrder::new();
        o.arm_confirmed(0);
        assert!(unnumbered(&mut o, 100, true), "keys");
        assert!(!unnumbered(&mut o, 102, false));
        assert!(!unnumbered(&mut o, 105, true), "5 ms after the last 1: ignored");
        assert!(!unnumbered(&mut o, 107, false));
        assert!(!unnumbered(&mut o, 114, true), "9 ms after the ignored 1 at 105: ignored");
        assert!(!unnumbered(&mut o, 116, false));
        assert!(unnumbered(&mut o, 124, true), "10 ms after 114: a new key");
        // With no packet at 1 yet, t_ref is the arm confirmation.
        let mut o = HpOrder::new();
        o.arm_confirmed(1_000);
        assert!(!unnumbered(&mut o, 1_009, true), "9 ms after the arm");
        let mut o = HpOrder::new();
        o.arm_confirmed(1_000);
        assert!(unnumbered(&mut o, 1_010, true));
    }

    #[test]
    fn numbered_duplicates_and_older_packets_are_discarded_counted_and_never_key_t_b11_10() {
        let mut o = HpOrder::new();
        o.arm_confirmed(0);
        for (i, n) in [1u32, 2, 3].into_iter().enumerate() {
            assert!(o.on_packet(n, 100 + i as u64, false, false, None).act);
        }
        assert!(o.numbered());
        // Newer PTT 1 keys (numbered: no 10 ms rule), PTT 0 at 5 releases, then an older 1.
        assert!(o.on_packet(4, 200, true, false, None).ptt_edge);
        assert!(o.on_packet(5, 201, false, false, Some(KeyedBy::Ptt)).act);
        let v = o.on_packet(4, 202, true, false, None);
        assert_eq!((v.act, v.ptt_edge), (false, false), "older PTT 1 after a newer PTT 0: discarded");
        let v = o.on_packet(5, 203, true, false, None);
        assert_eq!((v.act, v.ptt_edge), (false, false), "duplicate: discarded");
        assert_eq!(o.stale, 2);
        // Across the wrap: 0xFFFFFFFF then 1 are newer.
        let mut o = HpOrder::new();
        for (i, n) in [0xFFFF_FFFDu32, 0xFFFF_FFFE, 0xFFFF_FFFF].into_iter().enumerate() {
            o.on_packet(n, i as u64, false, false, None);
        }
        assert!(o.numbered());
        assert!(o.on_packet(1, 10, false, false, None).act, "1 after 0xFFFFFFFF is newer");
        // 0 directly after 0xFFFFFFFF: discarded.
        let mut o = HpOrder::new();
        for (i, n) in [0xFFFF_FFFDu32, 0xFFFF_FFFE, 0xFFFF_FFFF].into_iter().enumerate() {
            o.on_packet(n, i as u64, false, false, None);
        }
        let v = o.on_packet(0, 10, true, false, None);
        assert_eq!((v.act, v.ptt_edge, o.stale), (false, false, 1), "0 after 0xFFFFFFFF is discarded");
    }

    #[test]
    fn numbered_mode_engages_on_the_third_newer_number_t_b11_14() {
        let mut o = HpOrder::new();
        o.arm_confirmed(0);
        // 1 and 2 with PTT: the unnumbered rule still applies; an edge 5 ms after a 1 is ignored.
        assert!(o.on_packet(1, 100, true, false, None).ptt_edge);
        assert!(!o.on_packet(2, 102, false, false, None).ptt_edge);
        assert!(!o.numbered());
        assert!(!o.on_packet(3, 105, true, false, None).ptt_edge, "the third is still judged unnumbered: 5 ms");
        assert!(o.numbered(), "numbered after 3");
        // A duplicate of 2: discarded and counted.
        let v = o.on_packet(2, 110, false, false, None);
        assert_eq!((v.act, o.stale), (false, 1));
        // A single packet numbered 0 after 3: discarded.
        assert!(!o.on_packet(0, 111, false, false, None).act);
        assert_eq!(o.stale, 2);
        // A 0 in the run restarts it: 1, 0, 2, 3 is not numbered yet after 3.
        let mut o = HpOrder::new();
        for (i, n) in [1u32, 0, 2, 3].into_iter().enumerate() {
            o.on_packet(n, i as u64, false, false, None);
        }
        assert!(!o.numbered());
        o.on_packet(4, 9, false, false, None);
        assert!(o.numbered(), "2, 3, 4");
    }

    #[test]
    fn a_restarting_host_resynchronises_on_the_fifth_and_its_edge_does_not_key_t_b11_15() {
        let mut o = HpOrder::new();
        o.arm_confirmed(0);
        for n in 998..=1000u32 {
            o.on_packet(n, n as u64, false, false, None);
        }
        assert!(o.numbered());
        // The host restarts at 1: 1 to 4 are discarded and counted.
        for n in 1..=4u32 {
            let v = o.on_packet(n, 2_000 + n as u64, n == 2, false, None);
            assert_eq!((v.act, v.ptt_edge), (false, false), "{n}: a 0→1 edge in a discarded packet never keys");
        }
        assert_eq!((o.stale, o.resync), (4, 0));
        // 5 resynchronises: acted on, logged, counted; its 0→1 edge does not key.
        let v = o.on_packet(5, 2_005, true, false, None);
        assert_eq!((v.act, v.resynced, v.ptt_edge), (true, true, false));
        assert_eq!((o.resync, o.numbered()), (1, false));
        // A later edge keys under the 10 ms rule.
        assert!(!o.on_packet(6, 2_006, false, false, None).ptt_edge);
        assert!(!o.on_packet(7, 2_010, true, false, None).ptt_edge, "5 ms after the 1 at 2005");
        assert!(!o.on_packet(8, 2_011, false, false, None).ptt_edge);
        assert!(o.on_packet(9, 2_020, true, false, None).ptt_edge, "10 ms after 2010");
        // Older by more than 2^16: resynchronises at once.
        let mut o = HpOrder::new();
        for n in 100_000..100_003u32 {
            o.on_packet(n, 0, false, false, None);
        }
        assert!(o.numbered());
        let v = o.on_packet(100_002 - RESYNC_AGE - 1, 10, false, false, None);
        assert_eq!((v.act, v.resynced, o.resync), (true, true, 1));
        // Older by exactly 2^16: an ordinary discard.
        let mut o = HpOrder::new();
        for n in 100_000..100_003u32 {
            o.on_packet(n, 0, false, false, None);
        }
        let v = o.on_packet(100_002 - RESYNC_AGE, 10, false, false, None);
        assert_eq!((v.act, v.resynced, o.stale), (false, false, 1));
    }

    #[test]
    fn a_stale_release_unkeys_and_only_an_accepted_0_then_1_keys_again_t_b11_16() {
        let mut o = HpOrder::new();
        o.arm_confirmed(0);
        for n in 1..=3u32 {
            o.on_packet(n, n as u64, false, false, None);
        }
        assert!(o.on_packet(4, 100, true, false, None).ptt_edge, "keys");
        assert!(o.on_packet(6, 101, true, false, Some(KeyedBy::Ptt)).act);
        // An older packet with PTT 0 while keyed by PTT: discarded, but a release.
        let v = o.on_packet(5, 102, false, false, Some(KeyedBy::Ptt));
        assert_eq!((v.act, v.release, o.release, o.stale), (false, true, 1, 1));
        // Later accepted packets with PTT 1 do not key (the bit counts as 1).
        assert!(!o.on_packet(7, 103, true, false, None).ptt_edge);
        // An accepted 0, then 1: keys.
        assert!(!o.on_packet(8, 104, false, false, None).ptt_edge);
        assert!(o.on_packet(9, 105, true, false, None).ptt_edge);
        // The same for the CWX request.
        let mut o = HpOrder::new();
        for n in 1..=3u32 {
            o.on_packet(n, n as u64, false, false, None);
        }
        assert!(o.on_packet(4, 100, false, true, None).cwx_edge);
        assert!(o.on_packet(5, 101, false, false, None).act);
        let v = o.on_packet(5, 102, false, false, Some(KeyedBy::Cwx));
        assert!(v.release, "a stale 0 of the CWX request while keyed by CWX");
        // A stale 0 of the other request is no release.
        let v = o.on_packet(5, 103, false, true, Some(KeyedBy::Cwx));
        assert!(!v.release);
    }

    #[test]
    fn a_new_session_starts_unnumbered_and_keeps_the_counters() {
        let mut o = HpOrder::new();
        for n in 1..=3u32 {
            o.on_packet(n, 0, false, false, None);
        }
        o.on_packet(1, 1, false, false, None);
        assert_eq!(o.stale, 1);
        o.session_start();
        assert!(!o.numbered());
        assert_eq!(o.stale, 1, "counters since power-on");
        assert!(o.on_packet(1, 2, false, false, None).act);
    }

    #[test]
    fn every_stale_copy_that_reaches_the_filter_is_counted_ctl_live_steps() {
        // ctl's live test (tests/live.rs, stale_high_priority_packets_are_dropped_and_five_
        // resynchronise) as the filter sees it when every datagram reaches it: numbered mode from
        // the third of three newer packets; two stale copies: +2 stale, no resync; a newer packet,
        // then five copies of an older one: four discarded and counted, the fifth resynchronises.
        // A count short of this on the radio means datagrams that never reached the filter.
        let mut o = HpOrder::new();
        for n in 1..=3 {
            assert!(o.on_packet(n, n as u64, false, false, None).act);
        }
        assert!(o.numbered());
        assert!(o.on_packet(10, 20, false, false, None).act);
        for t in [30, 31] {
            assert!(!o.on_packet(9, t, false, false, None).act);
        }
        assert_eq!((o.stale, o.resync), (2, 0));
        assert!(o.on_packet(11, 40, false, false, None).act);
        let acted: std::vec::Vec<bool> = (0..5).map(|i| o.on_packet(9, 50 + i, false, false, None).act).collect();
        assert_eq!(acted, [false, false, false, false, true], "the fifth in a row is acted on");
        assert_eq!((o.stale, o.resync), (6, 1));
        assert!(!o.numbered(), "back to unnumbered");
    }

    #[test]
    fn discards_says_what_on_packet_does_without_changing_anything() {
        // A fixed-seed walk of numbers: mostly newer, often repeated or older, sometimes far back
        // or 0, so that numbered mode engages, discards, resynchronises and engages again.
        let mut o = HpOrder::new();
        let mut x = 0x2545_F491u32;
        let mut seq = 100u32;
        let (mut discarded, mut resynced) = (0, 0);
        for t in 0..20_000u64 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            seq = match x % 10 {
                0..=4 => seq.wrapping_add(1 + x % 3),
                5 | 6 => seq,
                7 => seq.wrapping_sub(1 + x % 4),
                8 => seq.wrapping_sub(RESYNC_AGE + 1),
                _ => 0,
            };
            let before = (o.numbered, o.accepted, o.stale_run, o.stale);
            let d = o.discards(seq);
            assert_eq!(before, (o.numbered, o.accepted, o.stale_run, o.stale), "discards changes nothing");
            let v = o.on_packet(seq, t, false, false, None);
            assert_eq!(d, !v.act, "seq {seq} at {t}");
            discarded += d as u32;
            resynced += v.resynced as u32;
        }
        assert!(discarded > 1000 && resynced > 10, "the walk reaches every case: {discarded} {resynced}");
    }
}
