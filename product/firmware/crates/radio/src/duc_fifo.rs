// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The DUC FIFO (spec B10.5, B10.7, B11.7): the owner's DUC I&Q on port 1029, one slot per
//! packet (240 samples of 24-bit I and Q, 1440 bytes after the 4-byte sequence number, [P2] DUC
//! I&Q Data packet).
//!
//! - While unkeyed it keeps only the latest 4800 samples (20 packets) received within the last
//!   25 ms; older or excess packets are dropped oldest first and counted (B10.7, 0022 §63).
//! - While keyed it holds what the host sends up to its capacity; a full FIFO discards whole
//!   packets (B11.7). The capacity while keyed is pending hardware (P-TIM-2; HIS-18); this
//!   firmware uses the same 20 packets until it is set.
//! - It is emptied at every unkey, session end and takeover (B10.7, 0022 §32), and at a key whose
//!   RF the CW keyer forms (break-in clear, CW selected): DUC I&Q received while that
//!   transmission is keyed is dropped and counted (B10.5b item 2.3).
//! - The DUC takes 192 samples per ms while keyed; an empty FIFO gives it zero samples, and the
//!   underflow starts at the key if the FIFO is empty then, else when it runs empty (B10.5,
//!   0022 §57). Every packet that enters ends the underflow.
//!
//! The DUC itself is behind the closed FPGA bus, so [`DucFifo::consume`] only advances the read
//! position; the caller decides what to do with the samples once a DUC exists. Whether a packet
//! may enter at all (owner, session, record `tx` bits 1 and 4, refusals) is the caller's
//! decision (B10.7).

/// I&Q bytes of one DUC I&Q packet after its sequence number.
pub const PAYLOAD: usize = 1440;
/// A DUC I&Q packet ([P2]): 4-byte sequence number and 240 samples.
pub const PACKET_LEN: usize = 4 + PAYLOAD;
pub const PACKET_SAMPLES: u64 = 240;
/// 192 ksps (B10.7).
pub const SAMPLES_PER_MS: u64 = 192;

/// A sample count as whole milliseconds and the samples into the last one, `(n / 192, n % 192)`
/// with 32-bit divides (item B; crate::udiv): the same values.
#[inline]
fn per_ms(n: u64) -> (u64, u64) {
    let (q, r) = crate::udiv::div_rem(n, SAMPLES_PER_MS as u32);
    (q, r as u64)
}
/// Unkeyed depth: 4800 samples, 20 packets (B10.7).
pub const UNKEYED_PACKETS: usize = 20;
/// Unkeyed age limit (B10.7).
pub const UNKEYED_MAX_AGE_MS: u64 = 25;

/// A time in ms, or none, whose none is all-zero bytes: the time + 1, 0 for none. So the FIFO's
/// empty state ([`DucFifo::new`]) is all-zero bytes and the board can keep it in its zeroed DTCM
/// section (openg7250 on the AXI RAM, 1594966a). Times are ms since start; u64::MAX ms (never
/// reached) would read back as none.
#[derive(Clone, Copy)]
struct Ms(u64);

impl Ms {
    const NONE: Ms = Ms(0);
    fn at(t: u64) -> Ms {
        Ms(t.wrapping_add(1))
    }
    fn get(self) -> Option<u64> {
        self.0.checked_sub(1)
    }
}

#[derive(Clone, Copy)]
struct Slot {
    at: u64,
    data: [u8; PAYLOAD],
    /// The packet's power per 48-sample segment and its last non-zero samples
    /// (fwd_window::packet_power), taken before the FIFO's lock: the crest factor's input (A3.4c)
    /// and `last_nonzero_ms`, with no per-sample work under the lock.
    power: crate::fwd_window::PacketPower,
}

pub struct DucFifo<const N: usize> {
    slots: [Slot; N],
    head: usize,
    len: usize,
    /// Samples of the head packet already taken by the DUC.
    read: u64,
    keyed: bool,
    /// The keyer forms the RF: no I&Q enters (B10.5b item 2.3).
    drop_all: bool,
    last_ms: u64,
    underflow_since: Ms,
    /// The time of the last non-zero sample the DUC took in this transmission (A3.9a item 6:
    /// with DUC I&Q, RF is commanded only up to it); none before the first one.
    last_nonzero_ms: Ms,
    /// Counted for `GET_STATS` (B10.7, B11.7).
    pub dropped_old: u64,
    pub dropped_full: u64,
    pub dropped_cw: u64,
}

impl<const N: usize> Default for DucFifo<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> DucFifo<N> {
    pub const fn new() -> Self {
        DucFifo {
            slots: [Slot { at: 0, data: [0; PAYLOAD], power: crate::fwd_window::PacketPower { max: 0, sum: [0; crate::fwd_window::SEGMENTS], last_nz: [0; crate::fwd_window::SEGMENTS] } }; N],
            head: 0,
            len: 0,
            read: 0,
            keyed: false,
            drop_all: false,
            last_ms: 0,
            underflow_since: Ms::NONE,
            last_nonzero_ms: Ms::NONE,
            dropped_old: 0,
            dropped_full: 0,
            dropped_cw: 0,
        }
    }

    pub fn len_packets(&self) -> usize {
        self.len
    }

    /// Samples waiting for the DUC.
    pub fn len_samples(&self) -> u64 {
        (self.len as u64 * PACKET_SAMPLES).saturating_sub(self.read)
    }

    /// The arrival time of the oldest packet waiting.
    pub fn oldest_ms(&self) -> Option<u64> {
        (self.len > 0).then(|| self.slots[self.head].at)
    }

    /// Since when the DUC has had no samples while keyed (High Priority status byte 30 bit [2];
    /// the underrun check of B10.5).
    pub fn underflow_since(&self) -> Option<u64> {
        self.underflow_since.get()
    }

    fn pop(&mut self) {
        self.head = (self.head + 1) % N;
        self.len -= 1;
        self.read = 0;
    }

    fn expire(&mut self, now: u64) {
        while self.len > 0 && now.saturating_sub(self.slots[self.head].at) >= UNKEYED_MAX_AGE_MS {
            self.pop();
            self.dropped_old += 1;
        }
    }

    fn clear(&mut self) {
        self.head = 0;
        self.len = 0;
        self.read = 0;
    }

    /// A DUC I&Q packet the caller has accepted (B10.7). Returns true if it entered the FIFO.
    pub fn push(&mut self, p: &[u8], now: u64) -> bool {
        let power = crate::fwd_window::packet_power(p.get(4..PACKET_LEN).unwrap_or(&[]));
        self.push_with(p, now, power)
    }

    /// [`DucFifo::push`] with the packet's power (fwd_window::packet_power of its payload), taken
    /// by the caller before the FIFO's lock (the board: interrupts stay enabled for it).
    pub fn push_with(&mut self, p: &[u8], now: u64, power: crate::fwd_window::PacketPower) -> bool {
        if p.len() < PACKET_LEN {
            return false;
        }
        if self.drop_all {
            self.dropped_cw += 1;
            return false;
        }
        if self.keyed {
            if self.len == N {
                self.dropped_full += 1;
                return false;
            }
        } else {
            self.expire(now);
            if self.len == UNKEYED_PACKETS.min(N) {
                self.pop();
                self.dropped_old += 1;
            }
        }
        let i = (self.head + self.len) % N;
        self.slots[i].at = now;
        self.slots[i].data.copy_from_slice(&p[4..PACKET_LEN]);
        self.slots[i].power = power;
        self.len += 1;
        self.underflow_since = Ms::NONE;
        true
    }

    /// Unkeyed upkeep: drop what has aged past 25 ms (B10.7). Call often.
    pub fn idle(&mut self, now: u64) {
        if !self.keyed {
            self.expire(now);
        }
    }

    /// A key, at RF enable (`now`). `iq` false: the CW keyer forms the RF, the FIFO is emptied
    /// and no I&Q enters until the unkey (B10.5b item 2.3). With I&Q and the FIFO empty the
    /// underflow starts at `from`, the key of A3.1a (B10.5 "Start", spec 70abc7dd;
    /// `KeyPath::underflow_from`), at or before `now`.
    pub fn key(&mut self, now: u64, iq: bool, from: u64) {
        self.keyed = true;
        self.last_ms = now;
        self.last_nonzero_ms = Ms::NONE;
        if iq {
            self.expire(now);
            self.underflow_since = if self.len == 0 { Ms::at(from) } else { Ms::NONE };
        } else {
            self.clear();
            self.drop_all = true;
            self.underflow_since = Ms::NONE;
        }
    }

    /// Every unkey, session end and takeover (B10.7).
    pub fn unkey(&mut self) {
        self.clear();
        self.keyed = false;
        self.drop_all = false;
        self.underflow_since = Ms::NONE;
    }

    /// The time of the last non-zero sample the DUC took in this transmission, if any: with DUC
    /// I&Q the end of the RF-commanded interval, where t_blank starts (A3.9a item 6).
    pub fn last_nonzero_ms(&self) -> Option<u64> {
        self.last_nonzero_ms.get()
    }

    /// Whether the DUC has had only zero samples since `since` ms (inclusive), the zeros of an
    /// underflow included: with DUC I&Q, RF is commanded only up to the last non-zero sample
    /// (A3.9a item 6), so such a run is a gap where "RF while not keyed" runs once it is longer
    /// than `t_blank`. True while unkeyed or before the first non-zero sample.
    pub fn silent_since(&self, since: u64) -> bool {
        self.last_nonzero_ms.get().is_none_or(|t| t < since)
    }

    /// The DUC takes its samples up to `now` (192 per ms). Returns how many it took from the
    /// FIFO; the rest of the period it gets zeros.
    pub fn consume(&mut self, now: u64) -> u64 {
        self.consume_into(now, None)
    }

    /// [`DucFifo::consume`], each sample the DUC takes, and each zero it gets while the FIFO is
    /// empty, also fed to the forward-power window's crest factor (A3.4c; crate::fwd_window).
    pub fn consume_into(&mut self, now: u64, mut win: Option<&mut crate::fwd_window::FwdWindows>) -> u64 {
        if !self.keyed || self.drop_all {
            return 0;
        }
        let start = self.last_ms;
        let want = now.saturating_sub(self.last_ms) * SAMPLES_PER_MS;
        self.last_ms = now.max(self.last_ms);
        let mut taken = 0;
        // Each millisecond's pieces (across packet boundaries, and the zeros after the last
        // sample) merged into one window update: (ms, max, sum, n). The sums are of non-negative
        // terms, so merging first and saturating once gives the same bin (0152 (a) cut T6: about
        // 800 instructions a tick fewer in the window's slot and block lookups).
        let mut piece = Merge(None);
        while taken < want && self.len > 0 {
            let n = (PACKET_SAMPLES - self.read).min(want - taken);
            // From the packet's power taken at its arrival, no per-sample work here, inside the
            // FIFO's critical section (DRDY, B11.7; fw-m2's C1-a): the last non-zero sample of
            // these n and its time, and the window's runs.
            let power = self.slots[self.head].power;
            let (lo, hi) = (self.read as usize, (self.read + n) as usize);
            // 240 and 192 are multiples of 48: every range taken here is whole segments, so its
            // sum is exact (fw-m2's N1 on 7b9e02ac).
            debug_assert!(lo.is_multiple_of(crate::fwd_window::SEGMENT) && hi.is_multiple_of(crate::fwd_window::SEGMENT), "{lo}..{hi}");
            if let (_, _, Some(i)) = power.range(lo, hi) {
                self.last_nonzero_ms = Ms::at(start + per_ms(taken + (i - lo) as u64).0);
            }
            if let Some(w) = win.as_mut() {
                // One millisecond's run at a time: whole 48-sample segments, so its sum is exact
                // (fw-m2's S1), its max the packet's (never below its own: the safe side).
                let mut k = 0u64;
                while k < n {
                    let idx = taken + k;
                    let (idx_ms, idx_in) = per_ms(idx);
                    let run = (SAMPLES_PER_MS - idx_in).min(n - k);
                    let (max, sum, _) = power.range(lo + k as usize, lo + (k + run) as usize);
                    piece.put(w, start + idx_ms, max, sum, run as u32);
                    k += run;
                }
            }
            self.read += n;
            taken += n;
            if self.read == PACKET_SAMPLES {
                self.pop();
            }
        }
        // The zeros of the rest of the period, per millisecond (a zero run: n only).
        if let Some(w) = win.as_mut() {
            let mut k = taken;
            while k < want {
                let k_ms = per_ms(k).0;
                let end = ((k_ms + 1) * SAMPLES_PER_MS).min(want);
                piece.put(w, start + k_ms, 0, 0, (end - k) as u32);
                k = end;
            }
            piece.flush(w);
        }
        if taken < want && self.underflow_since.get().is_none() {
            // It ran empty inside this period, at the moment its last sample went out.
            let ran_out = now.saturating_sub(per_ms(want - taken).0);
            self.underflow_since = Ms::at(ran_out);
        }
        taken
    }

    /// consume_into as it was before cut T6 (one window update per piece): the test's reference.
    #[cfg(test)]
    fn consume_into_unmerged(&mut self, now: u64, mut win: Option<&mut crate::fwd_window::FwdWindows>) -> u64 {
        if !self.keyed || self.drop_all {
            return 0;
        }
        let start = self.last_ms;
        let want = now.saturating_sub(self.last_ms) * SAMPLES_PER_MS;
        self.last_ms = now.max(self.last_ms);
        let mut taken = 0;
        while taken < want && self.len > 0 {
            let n = (PACKET_SAMPLES - self.read).min(want - taken);
            // From the packet's power taken at its arrival, no per-sample work here, inside the
            // FIFO's critical section (DRDY, B11.7; fw-m2's C1-a): the last non-zero sample of
            // these n and its time, and the window's runs.
            let power = self.slots[self.head].power;
            let (lo, hi) = (self.read as usize, (self.read + n) as usize);
            // 240 and 192 are multiples of 48: every range taken here is whole segments, so its
            // sum is exact (fw-m2's N1 on 7b9e02ac).
            debug_assert!(lo.is_multiple_of(crate::fwd_window::SEGMENT) && hi.is_multiple_of(crate::fwd_window::SEGMENT), "{lo}..{hi}");
            if let (_, _, Some(i)) = power.range(lo, hi) {
                self.last_nonzero_ms = Ms::at(start + per_ms(taken + (i - lo) as u64).0);
            }
            if let Some(w) = win.as_mut() {
                // One millisecond's run at a time: whole 48-sample segments, so its sum is exact
                // (fw-m2's S1), its max the packet's (never below its own: the safe side).
                let mut k = 0u64;
                while k < n {
                    let idx = taken + k;
                    let (idx_ms, idx_in) = per_ms(idx);
                    let run = (SAMPLES_PER_MS - idx_in).min(n - k);
                    let (max, sum, _) = power.range(lo + k as usize, lo + (k + run) as usize);
                    w.run(start + idx_ms, max, sum, run as u32);
                    k += run;
                }
            }
            self.read += n;
            taken += n;
            if self.read == PACKET_SAMPLES {
                self.pop();
            }
        }
        // The zeros of the rest of the period, per millisecond (a zero run: n only).
        if let Some(w) = win.as_mut() {
            let mut k = taken;
            while k < want {
                let k_ms = per_ms(k).0;
                let end = ((k_ms + 1) * SAMPLES_PER_MS).min(want);
                w.zeros(start + k_ms, (end - k) as u32);
                k = end;
            }
        }
        if taken < want && self.underflow_since.get().is_none() {
            // It ran empty inside this period, at the moment its last sample went out.
            let ran_out = now.saturating_sub(per_ms(want - taken).0);
            self.underflow_since = Ms::at(ran_out);
        }
        taken
    }
}

/// One millisecond's pieces of a consume, merged before the window takes them (cut T6): the
/// millisecond, the largest power, the sum, the count. `FwdWindows::run` adds with saturation and
/// takes the max, so one call with the merged piece leaves the bin and its block as the calls
/// for each piece did (the terms are all non-negative).
struct Merge(Option<(u64, u64, u64, u32)>);

impl Merge {
    fn put(&mut self, w: &mut crate::fwd_window::FwdWindows, ms: u64, max: u64, sum: u64, n: u32) {
        match self.0.as_mut() {
            Some(p) if p.0 == ms => {
                p.1 = p.1.max(max);
                p.2 = p.2.saturating_add(sum);
                p.3 = p.3.saturating_add(n);
            }
            _ => {
                if let Some((m, x, s, k)) = self.0.replace((ms, max, sum, n)) {
                    w.run(m, x, s, k);
                }
            }
        }
    }

    fn flush(&mut self, w: &mut crate::fwd_window::FwdWindows) {
        if let Some((m, x, s, k)) = self.0.take() {
            w.run(m, x, s, k);
        }
    }
}

/// Whether the TX side lets the owner's DUC I&Q in (B10.7): record `tx` bits 1 and 4, or, in a
/// measurement build while the measurement flag is set, the flag in place of bit 4 (0124 (a));
/// record bit 4 itself stays 0. `measurement_flag` is always false in a release build. The other
/// conditions (owner, update, the B10.6 refusals) are the caller's.
pub fn iq_tx_ok(tx_bit1: bool, tx_bit4: bool, measurement_flag: bool) -> bool {
    tx_bit1 && (tx_bit4 || measurement_flag)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// openg7250 on the AXI RAM (1594966a): the board keeps the FIFO in DTCM, a NOLOAD section
    /// that main zeroes at start (rx::clear_dtcm), so the empty FIFO must be all-zero bytes, and
    /// all-zero bytes the empty FIFO.
    #[test]
    fn the_empty_fifo_is_all_zero_bytes_for_its_place_in_dtcm() {
        use core::mem::{MaybeUninit, size_of};
        let mut buf = MaybeUninit::<DucFifo<20>>::zeroed();
        // SAFETY: a write of a whole value into its own buffer; the bytes are read back as u8.
        unsafe { buf.as_mut_ptr().write(DucFifo::new()) };
        let bytes = unsafe { core::slice::from_raw_parts(buf.as_ptr() as *const u8, size_of::<DucFifo<20>>()) };
        assert!(bytes.iter().all(|&b| b == 0), "new() is all-zero bytes");
        // SAFETY: every field is an integer, a bool or an array of them; all-zero is valid.
        let z = unsafe { MaybeUninit::<DucFifo<20>>::zeroed().assume_init() };
        assert_eq!((z.len_packets(), z.len_samples(), z.oldest_ms(), z.underflow_since(), z.last_nonzero_ms()), (0, 0, None, None, None));
        assert!(z.silent_since(0) && (z.dropped_old, z.dropped_full, z.dropped_cw) == (0, 0, 0));
        // The time's encoding keeps its meaning, 0 ms included.
        for t in [0u64, 1, 25, 1 << 40, u64::MAX - 1] {
            assert_eq!(Ms::at(t).get(), Some(t));
        }
        assert_eq!(Ms::NONE.get(), None);
    }

    #[test]
    fn the_measurement_flag_counts_as_tx_bit_4_for_duc_iq_and_nothing_else_does_0124() {
        assert!(iq_tx_ok(true, true, false), "a calibrated release");
        assert!(!iq_tx_ok(true, false, false), "bit 4 = 0: discarded (T-B10-42)");
        assert!(iq_tx_ok(true, false, true), "the flag in place of bit 4 (0124 (a))");
        assert!(!iq_tx_ok(false, true, true) && !iq_tx_ok(false, false, true), "bit 1 (TX implemented) still needed");
    }

    fn pkt(seq: u32) -> [u8; PACKET_LEN] {
        let mut p = [0u8; PACKET_LEN];
        p[..4].copy_from_slice(&seq.to_be_bytes());
        p[4] = seq as u8;
        p
    }

    #[test]
    fn unkeyed_keeps_at_most_20_packets_of_the_last_25_ms_t_a3_26() {
        let mut f: DucFifo<20> = DucFifo::new();
        // A host streaming without pause, one packet every 1.25 ms, for 10 s.
        let mut t_us = 0u64;
        let mut seq = 0;
        while t_us < 10_000_000 {
            f.push(&pkt(seq), t_us / 1000);
            assert!(f.len_samples() <= 4800);
            seq += 1;
            t_us += 1250;
        }
        let now = t_us / 1000;
        f.idle(now);
        assert!(f.oldest_ms().is_some_and(|o| now - o < 25), "first sample at the key at most 25 ms old");
        assert!(f.dropped_old > 7000);
        // A pause: everything ages out.
        f.idle(now + 25);
        assert_eq!(f.len_packets(), 0);
    }

    #[test]
    fn the_first_i_and_q_at_a_key_is_from_a_packet_received_after_the_last_unkey_t_a3_26() {
        // T-A3-26 (B10.7): after an unkey (the board calls the same unkey at a session end and a
        // takeover) the FIFO is empty, so the first sample the DUC takes at the next key is the
        // first sample of the first packet received after it.
        let mut f: DucFifo<20> = DucFifo::new();
        f.key(0, true, 0);
        for s in 0..5 {
            f.push(&pkt(s), 1);
        }
        f.consume(2);
        assert!(f.read > 0, "a packet half taken at the unkey");
        f.unkey();
        assert_eq!((f.len_packets(), f.len_samples()), (0, 0));
        f.push(&pkt(100), 10);
        f.push(&pkt(101), 11);
        f.key(12, true, 12);
        assert_eq!(f.len_packets(), 2, "only what came after the unkey");
        assert_eq!((f.slots[f.head].data[0], f.read), (100, 0), "the first packet after the unkey, from its first sample");
        // 2 ms: 384 samples, all 240 of packet 100, then packet 101.
        assert_eq!(f.consume(14), 384);
        assert_eq!((f.len_packets(), f.slots[f.head].data[0], f.read), (1, 101, 144));
    }

    #[test]
    fn keyed_full_fifo_discards_whole_packets_and_every_unkey_empties_it() {
        let mut f: DucFifo<20> = DucFifo::new();
        f.key(0, true, 0);
        for s in 0..25 {
            f.push(&pkt(s), 0);
        }
        assert_eq!((f.len_packets(), f.dropped_full), (20, 5));
        f.unkey();
        assert_eq!(f.len_packets(), 0);
        assert!(f.underflow_since().is_none());
    }

    #[test]
    fn a_session_end_empties_the_fifo_unkeyed_keyed_or_cw_keyed_t_a3_06() {
        // T-A3-06 (A3.6 after every session end; B10.7: emptied at every session end and
        // takeover). The board's session ends (p2.rs: the Ended event, enter_update,
        // address_changed) call unkey() right after regmap::end_session (forbidden.rs, t_a3_06).
        // Unkeyed with I&Q waiting (within its 25 ms), keyed with I&Q, and keyed by the CW keyer
        // (all I&Q dropped): after it the FIFO holds nothing, no underflow, and it takes packets
        // again unkeyed (the next session's).
        let fill = |f: &mut DucFifo<20>| {
            for s in 0..5 {
                assert!(f.push(&pkt(s), 100), "{s}");
            }
        };
        let mut unkeyed: DucFifo<20> = DucFifo::new();
        fill(&mut unkeyed);
        let mut keyed: DucFifo<20> = DucFifo::new();
        keyed.key(100, true, 100);
        fill(&mut keyed);
        let mut cw: DucFifo<20> = DucFifo::new();
        cw.key(100, false, 100);
        assert!(!cw.push(&pkt(0), 100), "CW keyed: I&Q dropped");
        for (name, mut f) in [("unkeyed", unkeyed), ("keyed", keyed), ("cw", cw)] {
            assert!(name == "cw" || f.len_packets() == 5, "{name}: I&Q waiting before the end");
            f.unkey();
            assert_eq!((f.len_packets(), f.len_samples(), f.oldest_ms(), f.underflow_since()), (0, 0, None, None), "{name}: emptied");
            assert!(f.push(&pkt(9), 110), "{name}: the next session's I&Q enters again");
            assert_eq!(f.len_packets(), 1, "{name}");
        }
    }

    #[test]
    fn underflow_starts_at_the_key_if_empty_or_when_it_runs_empty_and_ends_with_a_packet() {
        let mut f: DucFifo<20> = DucFifo::new();
        f.key(100, true, 100);
        assert_eq!(f.underflow_since(), Some(100));
        f.push(&pkt(0), 101);
        assert_eq!(f.underflow_since(), None);
        f.push(&pkt(1), 101);
        // 480 samples = 2.5 ms at 192 ksps; consumed by 102.5 ms.
        assert_eq!(f.consume(102), 384);
        assert_eq!(f.underflow_since(), None);
        assert_eq!(f.consume(104), 96);
        assert_eq!(f.underflow_since(), Some(103), "ran empty at 102.5 ms");
        // While the CW keyer forms the RF, nothing enters and there is no underflow.
        let mut f: DucFifo<20> = DucFifo::new();
        f.push(&pkt(0), 0);
        f.key(1, false, 1);
        assert_eq!(f.len_packets(), 0);
        assert!(!f.push(&pkt(1), 2));
        assert_eq!(f.dropped_cw, 1);
        assert_eq!(f.consume(50), 0);
        assert!(f.underflow_since().is_none());
    }

    #[test]
    fn a_consume_at_a_time_before_the_last_one_takes_nothing_and_does_not_panic() {
        // T-A1-85's panic: a time that steps back is no period at all.
        let mut f: DucFifo<20> = DucFifo::new();
        f.key(100, true, 100);
        f.push(&pkt(0), 101);
        f.consume(102);
        let left = f.len_samples();
        assert_eq!(f.consume(50), 0, "now < then: nothing taken");
        assert_eq!(f.len_samples(), left);
    }

    #[test]
    fn a_packet_shorter_than_table_b11_1_does_not_enter_and_changes_nothing_t_b11_01() {
        // B11.3: a DUC I&Q packet shorter than its Table B11-1 length is discarded with no
        // effect. The board drops it first (p2.rs, 13b6051b); the FIFO refuses it on its own.
        let full = pkt(9);
        for keyed in [false, true] {
            let mut f: DucFifo<20> = DucFifo::new();
            if keyed {
                f.key(0, true, 0);
            }
            let under = f.underflow_since();
            for len in [0, 4, 5, PACKET_LEN - 1] {
                assert!(!f.push(&full[..len], 1), "{len} bytes, keyed {keyed}: refused");
            }
            assert_eq!(f.len_packets(), 0, "keyed {keyed}: nothing entered");
            assert_eq!((f.dropped_old, f.dropped_full, f.dropped_cw), (0, 0, 0), "not counted as a drop");
            assert_eq!(f.underflow_since(), under, "keyed {keyed}: the underflow does not end");
            assert!(f.push(&full, 1), "the full length enters");
            assert_eq!(f.len_packets(), 1);
        }
        // Into a full unkeyed FIFO: a short packet does not push out the oldest one.
        let mut f: DucFifo<20> = DucFifo::new();
        for s in 0..UNKEYED_PACKETS as u32 {
            f.push(&pkt(s), 0);
        }
        assert!(!f.push(&full[..PACKET_LEN - 1], 0));
        assert_eq!((f.len_packets(), f.dropped_old), (UNKEYED_PACKETS, 0));
        // Control (fw-m2): a full-length packet into it pushes the oldest out.
        assert!(f.push(&full, 0));
        assert_eq!((f.len_packets(), f.dropped_old), (UNKEYED_PACKETS, 1));
    }

    /// A packet whose samples are all zero except sample `nz` (if any), I = 1.
    fn iq(seq: u32, nz: Option<usize>) -> [u8; PACKET_LEN] {
        let mut p = [0u8; PACKET_LEN];
        p[..4].copy_from_slice(&seq.to_be_bytes());
        if let Some(k) = nz {
            p[4 + k * 6 + 2] = 1;
        }
        p
    }

    #[test]
    fn the_last_non_zero_sample_marks_the_end_of_commanded_rf_a3_9a_item_6() {
        let mut f = DucFifo::<20>::new();
        f.key(1_000, true, 1_000);
        assert!(f.silent_since(1_000), "nothing taken yet");
        // Two packets: the first has its last non-zero sample at index 200, the second is all
        // zero (host CW sent as I&Q: a silence between elements).
        f.push(&iq(1, Some(200)), 1_000);
        f.push(&iq(2, None), 1_000);
        f.consume(1_002); // 384 samples: all of packet 1, 144 of packet 2
        // Sample 200 is taken 200 / 192 ms after 1000: at 1001.
        assert!(!f.silent_since(1_001));
        assert!(f.silent_since(1_002), "only zeros from 1002 on");
        // The rest of packet 2 and an underflow: still zeros.
        f.consume(1_010);
        assert!(f.silent_since(1_002));
        // A non-zero sample again ends the silence.
        f.push(&iq(3, Some(0)), 1_010);
        f.consume(1_011);
        assert!(!f.silent_since(1_005));
        // Each key starts afresh; unkeyed the DUC takes nothing.
        f.unkey();
        f.key(2_000, true, 2_000);
        assert!(f.silent_since(0));
    }

    #[test]
    fn an_empty_fifo_has_no_oldest_packet_item_22() {
        let mut f: DucFifo<20> = DucFifo::new();
        assert_eq!(f.oldest_ms(), None, "empty");
        f.push(&pkt(1), 7);
        assert_eq!(f.oldest_ms(), Some(7));
    }

    #[test]
    fn consume_into_s_merged_runs_give_the_window_sample_by_sample_0152_a_t6() {
        // Random packets consumed in irregular steps, the FIFO running empty now and then: the
        // window consume_into fed (one update per millisecond) equals the one the unmerged form
        // fed (one per piece and per zero run), at every millisecond.
        use crate::fwd_window::FwdWindows;
        let mut x = 0x243f_6a88_85a3_08d3u64;
        let mut rnd = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for run in 0..20 {
            let (mut f, mut g): (DucFifo<20>, DucFifo<20>) = (DucFifo::new(), DucFifo::new());
            f.key(0, true, 0);
            g.key(0, true, 0);
            let (mut w, mut r) = (FwdWindows::new(), FwdWindows::new());
            let mut now = 0u64;
            for _ in 0..120 {
                // Packets in: 0 to 2, each with its own random samples.
                for _ in 0..rnd() % 3 {
                    let mut p = std::vec![0u8; PACKET_LEN];
                    for c in p[4..].chunks_mut(6) {
                        let v = rnd();
                        let scale = 1 + (v >> 60) as u32;
                        let i = ((v as u32) % (1 << 22) / scale) as i32 - (1 << 21) / scale as i32;
                        let q = (((v >> 24) as u32) % (1 << 22) / scale) as i32 - (1 << 21) / scale as i32;
                        c[0..3].copy_from_slice(&i.to_be_bytes()[1..]);
                        c[3..6].copy_from_slice(&q.to_be_bytes()[1..]);
                    }
                    assert_eq!(f.push(&p, now), g.push(&p, now));
                }
                now += 1 + rnd() % 3;
                assert_eq!(f.consume_into(now, Some(&mut w)), g.consume_into_unmerged(now, Some(&mut r)));
                for m in 0..=now {
                    w.fwd(m, 1_000);
                    r.fwd(m, 1_000);
                }
                assert_eq!(w.window(now), r.window(now), "run {run}, now {now}");
            }
        }
    }

    #[test]
    fn the_samples_the_duc_takes_and_its_underflow_zeros_feed_the_crest_factor_a3_4c() {
        use crate::fwd_window::FwdWindows;
        let mut f: DucFifo<20> = DucFifo::new();
        f.key(0, true, 0);
        // One packet of 240 samples at amplitude (3, 4): power 25; then the FIFO runs empty.
        let mut p = std::vec![0u8; PACKET_LEN];
        for s in p[4..].chunks_mut(6) {
            s.copy_from_slice(&[0, 0, 3, 0, 0, 4]);
        }
        assert!(f.push(&p, 0));
        let mut w = FwdWindows::new();
        // 5 ms: 960 samples: 240 of power 25, then 720 zeros.
        assert_eq!(f.consume_into(5, Some(&mut w)), 240);
        for ms in 0..5 {
            w.fwd(ms, 1_000);
        }
        // CF = 25 / (240 * 25 / 960) = 4.
        assert_eq!(w.window(4).unwrap().crest_x1000, Some(4000));
        // The power the board took at arrival is what counts (push_with): the FIFO does no
        // per-sample work while it hands the samples out.
        let mut h: DucFifo<20> = DucFifo::new();
        h.key(0, true, 0);
        let mut given = crate::fwd_window::packet_power(&p[4..]);
        given.max = 100;
        assert!(h.push_with(&p, 0, given));
        let mut w = FwdWindows::new();
        assert_eq!(h.consume_into(5, Some(&mut w)), 240);
        for ms in 0..5 {
            w.fwd(ms, 1_000);
        }
        assert_eq!(w.window(4).unwrap().crest_x1000, Some(16_000), "the given max 100 over a mean of 6000 / 960");
        // Without a window the same FIFO behaves as before.
        let mut g: DucFifo<20> = DucFifo::new();
        g.key(0, true, 0);
        assert!(g.push(&p, 0));
        assert_eq!(g.consume(5), 240);
    }
}
