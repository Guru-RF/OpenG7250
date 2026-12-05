// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! DDC0 I&Q packets (spec B6.2-B6.4, Table B6-1) and the mapping to the FPGA rate index
//! ([HIS] HIS 80: rate index 0-3 → 384/192/96/48 kS/s; 8/4/2/1 samples per DRDY).
//!
//! The samples come from the FPGA bus, which stays closed until its parameters are cleared
//! (`g7250_safety::fpga_gate`). This module only formats what it is given.

/// DDC0 local port (B6.1).
pub const PORT: u16 = 1035;
/// Samples per packet (B6.4).
pub const SAMPLES: usize = 238;
/// Packet length: 16 + 238 × 6 (B6.4).
pub const LEN: usize = 16 + SAMPLES * 6;

/// FPGA rate index for an offered DDC0 rate ([HIS] HIS 80, rate index MEDIUM).
pub fn rate_index(ksps: u16) -> Option<u8> {
    match ksps {
        384 => Some(0),
        192 => Some(1),
        96 => Some(2),
        48 => Some(3),
        _ => None,
    }
}

/// Samples the FPGA delivers per DRDY at a rate index ([HIS] HIS 80).
pub fn samples_per_drdy(index: u8) -> usize {
    MAX_PER_DRDY >> index.min(3)
}

// Timing of the DDC0 path that waits on a measurement. Each value is named here, and the tests
// `timing_*` below hold the relations the path needs; when T-B6-28 or the first build with a
// bus permit measures a value, it replaces the assumption and the tests then pin it.

/// The most samples one DRDY carries: rate index 0, 384 kS/s ([HIS] HIS 80).
pub const MAX_PER_DRDY: usize = 8;
/// DRDY rate, Hz: "~48 kHz (MEDIUM; absolute rate unmeasured)" ([HIS] HIS 80). Measured: not yet.
pub const DRDY_HZ: u32 = 48_000;
/// Tolerance on `DRDY_HZ` assumed until it is measured, percent: the ring and the handler
/// budget are sized for `DRDY_HZ` plus this much.
pub const DRDY_TOLERANCE_PCT: u32 = 10;
/// The longest gap between two P2 ticks while the reader is on, ms: the net loop wakes every
/// 2 ms while P2 needs its tick (net.rs); the worst-case gap under load is not measured yet.
pub const TICK_MS: u64 = 2;
/// Tick gaps the ring bridges at every rate, 384 kS/s included: the planned tick plus one tick
/// of slack for other net work. A longer gap overruns the ring, which drops whole DRDYs and
/// sets High Priority status byte 30 bit [0] (B11.7).
pub const RING_TICKS: u64 = 2;
/// Ring size in samples (board rx.rs, in DTCM): 42 ms at 48 kS/s, 5.3 ms at 384 kS/s (nominal
/// DRDY). Two gaps at 384 kS/s and the upper DRDY rate need 1690.
pub const RING_SAMPLES: usize = 2048;
/// The DRDY handler's time for the largest DRDY (8 samples, 48 bus strobes), ns: not measured
/// yet (first permit build). Until then the budget alone is checked: the handler must end
/// within one DRDY period at the upper rate, less a quarter for the other interrupts.
pub const DRDY_HANDLER_MEASURED_NS: Option<u32> = None;

/// The highest DRDY rate assumed, Hz.
pub const fn drdy_hz_max() -> u32 {
    DRDY_HZ + DRDY_HZ * DRDY_TOLERANCE_PCT / 100
}

/// The DRDY handler budget, ns: three quarters of the shortest DRDY period.
pub const fn drdy_handler_budget_ns() -> u32 {
    1_000_000_000 / drdy_hz_max() * 3 / 4
}

/// Samples that arrive during `ms` at `per_drdy` samples per DRDY and the upper DRDY rate.
pub const fn samples_in_ms(per_drdy: usize, ms: u64) -> usize {
    (drdy_hz_max() as u64 * per_drdy as u64 * ms).div_ceil(1000) as usize
}

/// Collects I&Q samples and emits full packets.
pub struct Packer {
    buf: [u8; LEN],
    n: usize,
}

impl Default for Packer {
    fn default() -> Self {
        Self::new()
    }
}

impl Packer {
    pub const fn new() -> Self {
        Packer { buf: [0; LEN], n: 0 }
    }

    /// Drop a partial packet (rate change, stop, refusal).
    pub fn reset(&mut self) {
        self.n = 0;
    }

    /// Add one sample (24-bit signed values in the low bits of `i` and `q`). Returns the full
    /// packet when 238 samples are in, with `seq` in bytes 0-3.
    pub fn push(&mut self, i: i32, q: i32, seq: u32) -> Option<&[u8; LEN]> {
        let at = 16 + 6 * self.n;
        let ib = (i as u32).to_be_bytes();
        let qb = (q as u32).to_be_bytes();
        self.buf[at..at + 3].copy_from_slice(&ib[1..4]);
        self.buf[at + 3..at + 6].copy_from_slice(&qb[1..4]);
        self.n += 1;
        if self.n < SAMPLES {
            return None;
        }
        self.n = 0;
        self.buf[0..4].copy_from_slice(&seq.to_be_bytes());
        self.buf[4..12].fill(0); // no time stamp (B6.6)
        self.buf[12..14].copy_from_slice(&24u16.to_be_bytes());
        self.buf[14..16].copy_from_slice(&(SAMPLES as u16).to_be_bytes());
        Some(&self.buf)
    }
}

/// One DDC0 set-up: the rate of the DDC-specific packet (bytes 18-19, an offered rate) and the
/// phase word of High Priority bytes 9-12 (B3.8, B6.8).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Setup {
    pub ksps: u16,
    pub word: u32,
}

/// What the caller does on this pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// No samples are read: DDC0 does not run, or a frame waits for the safe state.
    Idle,
    /// Write the 0x01 frame for this set-up (`rx_frame::config_frame`), then call
    /// [`Ddc0::frame_written`]. No samples are read on this pass.
    WriteFrame(Setup),
    /// The frame in the FPGA is this set-up: read the 0x04 samples and pass them to
    /// [`Ddc0::samples`].
    Stream,
}

/// The DDC0 stream (B6): when a 0x01 frame is written, the sequence counter of port 1035 and the
/// packet being filled. It does not touch the bus: the caller holds the `BusPermit` and does
/// what [`Ddc0::step`] says.
pub struct Ddc0 {
    packer: Packer,
    seq: u32,
    /// The set-up of the last frame written; `None` after a reset (nothing written yet).
    written: Option<Setup>,
    /// `Ring::dropped` when [`Ddc0::pass`] last looked.
    dropped_seen: u32,
}

impl Default for Ddc0 {
    fn default() -> Self {
        Self::new()
    }
}

impl Ddc0 {
    pub const fn new() -> Self {
        Ddc0 { packer: Packer::new(), seq: 0, written: None, dropped_seen: 0 }
    }

    /// One pass. `want` is `Some` while the DDC0 byte of `STREAM_STATUS` is running (Table B8-3),
    /// with the set-up in force. `rf_safe`: the RF section is in the safe state of A3.6 (not
    /// armed, not keyed). A frame is written only then, because its byte 0 may hold a transmit
    /// enable (B6.1; [HIS] HIS 80, HIS 85). Until it is written no samples are read, so none
    /// are sent for a rate or frequency the FPGA has not been given.
    pub fn step(&mut self, want: Option<Setup>, rf_safe: bool) -> Step {
        let Some(w) = want else {
            // Stopped or refused: a partial packet is dropped (B6.7: DDC0 does not run).
            self.packer.reset();
            return Step::Idle;
        };
        if self.written == Some(w) {
            Step::Stream
        } else if rf_safe {
            Step::WriteFrame(w)
        } else {
            Step::Idle
        }
    }

    /// The frame for `w` has been written. A new rate drops the partial packet, so a packet never
    /// mixes two rates; a new frequency alone does not (B6.5: a rate change takes effect without
    /// a stop). The sequence counter goes on in both cases (B2.7; 0020 §19).
    pub fn frame_written(&mut self, w: Setup) {
        if self.written.map(|x| x.ksps) != Some(w.ksps) {
            self.packer.reset();
        }
        self.written = Some(w);
    }

    /// The bytes of a 0x04 read, six per sample: two big-endian 24-bit signed values ([HIS]
    /// HIS 80), put in host order by P-RX-2's flags (Table P-1). Each full packet goes to `send`
    /// with the next sequence number of port 1035; a packet counts whether or not it leaves, so
    /// a lost packet shows as a gap (B2.7). A trailing part of a sample is ignored.
    pub fn samples(&mut self, cal: &g7250_safety::rx_frame::RxCal, raw: &[u8], mut send: impl FnMut(&[u8; LEN])) {
        for s in raw.chunks_exact(6) {
            let (i, q) = cal.sample(s24(&s[0..3]), s24(&s[3..6]));
            if let Some(p) = self.packer.push(i, q, self.seq) {
                send(p);
                self.seq = self.seq.wrapping_add(1);
            }
        }
    }

    /// The counter of port 1035 back to 0: at a stop, a takeover and a session start by another
    /// host (B2.7), as the other counters of the session.
    pub fn reset_seq(&mut self) {
        self.seq = 0;
    }
}

/// The board side of the DDC0 path: the FPGA bus behind the permit and the DRDY reader
/// (board/app/src/fpga.rs, rx.rs). A host test puts a fake in its place.
pub trait RxBoard {
    /// Write the 0x01 frame for `w` (rx_frame::config_frame with P-RX-2); false if it was not
    /// written (no frame for the rate, or the bus refused the command).
    fn write_frame(&mut self, w: Setup) -> bool;
    /// The DRDY reader on, `per_drdy` samples per DRDY, or off.
    fn reader_start(&mut self, per_drdy: usize);
    fn reader_stop(&mut self);
    fn reader_on(&self) -> bool;
}

/// The set-up DDC0 should run with: `Some` only while the DDC0 byte of `STREAM_STATUS` is
/// running, with the DDC-specific rate and the High Priority phase word (B6.5, B6.8).
pub fn want(ddc0_status: u8, ddc: Option<crate::session::Ddc>, word: Option<u32>) -> Option<Setup> {
    match (ddc0_status == crate::stream::RUNNING, ddc, word) {
        (true, Some(d), Some(word)) => Some(Setup { ksps: d.rate_ksps, word }),
        _ => None,
    }
}

impl Ddc0 {
    /// The session events for DDC0 (p2.rs calls it for each): every end drops the partial
    /// packet; the port 1035 counter restarts at a stop, a takeover and a start by a host other
    /// than the last owner (B2.7).
    pub fn session_event(&mut self, e: &crate::session::Event) {
        use crate::session::{EndReason, Event};
        match *e {
            Event::Ended { reason, .. } => {
                self.packer.reset();
                if matches!(reason, EndReason::Stop | EndReason::Takeover) {
                    self.seq = 0;
                }
            }
            Event::Started { same_host: false, .. } => self.seq = 0,
            _ => {}
        }
    }

    /// One pass of the DDC0 path, every tick while a permit and P-RX-2 exist (p2.rs). Around a
    /// frame write the reader is off and the ring cleared, so no sample of the old rate or
    /// frequency goes out; the reader then runs at the new rate's samples per DRDY (HIS 80).
    /// Not running: the reader off and the ring cleared. Streaming: the ring's samples go out
    /// through `send` (false: the CH394 did not take the packet). Returns true when data was
    /// lost since the last pass, a packet not taken or a DRDY the full ring dropped (B11.7).
    ///
    /// # Safety
    /// The caller is the ring's only consumer (see [`Ring::take`]).
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn pass<const N: usize>(
        &mut self,
        board: &mut impl RxBoard,
        ring: &Ring<N>,
        cal: &g7250_safety::rx_frame::RxCal,
        want: Option<Setup>,
        rf_safe: bool,
        mut send: impl FnMut(&[u8; LEN]) -> bool,
    ) -> bool {
        let mut lost = false;
        match self.step(want, rf_safe) {
            Step::WriteFrame(w) => {
                board.reader_stop();
                // SAFETY: the caller is the only consumer.
                unsafe { ring.clear() };
                if board.write_frame(w) {
                    self.frame_written(w);
                    if let Some(i) = cal.rate_index(w.ksps) {
                        board.reader_start(samples_per_drdy(i));
                    }
                }
            }
            Step::Idle => {
                if board.reader_on() {
                    board.reader_stop();
                }
                // SAFETY: as above.
                unsafe { ring.clear() };
            }
            Step::Stream => {
                // The frame in force is the set-up wanted, but the reader may be off: after a
                // stop, a standby or a refusal DDC0 resumes without a new frame (B5.4; T-B5-17).
                if !board.reader_on() {
                    if let Some(i) = self.written.and_then(|w| cal.rate_index(w.ksps)) {
                        board.reader_start(samples_per_drdy(i));
                    }
                }
                // SAFETY: as above.
                unsafe { ring.take(usize::MAX, |s| self.samples(cal, s, |p| lost |= !send(p))) };
            }
        }
        let dropped = ring.dropped();
        if dropped != self.dropped_seen {
            self.dropped_seen = dropped;
            lost = true;
        }
        lost
    }
}

/// Bytes of one sample as read on the bus: two 24-bit values (HIS 80).
pub const SAMPLE_BYTES: usize = 6;

/// The raw 0x04 bytes between the DRDY interrupt (one producer) and the tick (one consumer):
/// whole samples only, a DRDY's samples in or dropped together. `N` is a multiple of six, so
/// a sample never wraps.
pub struct Ring<const N: usize> {
    buf: core::cell::UnsafeCell<[u8; N]>,
    /// Bytes pushed and bytes taken, counted modulo 2N (`SPAN`): `head - tail` (mod 2N) bytes
    /// wait, the position in `buf` is the counter mod N. The counters never wrap at the width of
    /// `usize`: on the target (32 bits) a free-running counter would wrap after 2^32 bytes, and
    /// as N is not a power of two the position mod N would jump there (2^32 mod 6144 = 4096;
    /// about 31 min at 384 kS/s), mixing old and new samples.
    head: core::sync::atomic::AtomicUsize,
    tail: core::sync::atomic::AtomicUsize,
    /// DRDYs whose samples found the ring full and were dropped.
    dropped: core::sync::atomic::AtomicU32,
}

// SAFETY: one producer and one consumer, each through its `unsafe` methods (see there); the
// counters are atomics, and each side touches only the bytes the counters give it.
unsafe impl<const N: usize> Sync for Ring<N> {}

impl<const N: usize> Default for Ring<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Ring<N> {
    const WHOLE: () = assert!(N > 0 && N % SAMPLE_BYTES == 0 && N <= usize::MAX / 4);
    /// The counters run modulo 2N (see `head`).
    const SPAN: usize = 2 * N;

    /// A ring whose counters start at `at` (mod 2N), to test the turn of the counters.
    #[cfg(test)]
    fn starting_at(at: usize) -> Self {
        let r = Self::new();
        let at = at % Self::SPAN;
        r.head.store(at, core::sync::atomic::Ordering::Relaxed);
        r.tail.store(at, core::sync::atomic::Ordering::Relaxed);
        r
    }

    /// All bytes zero (the board places its ring in a section the start code zeroes).
    pub const fn new() -> Self {
        #[allow(clippy::let_unit_value)]
        let _ = Self::WHOLE;
        use core::sync::atomic::{AtomicU32, AtomicUsize};
        Ring { buf: core::cell::UnsafeCell::new([0; N]), head: AtomicUsize::new(0), tail: AtomicUsize::new(0), dropped: AtomicU32::new(0) }
    }

    /// Bytes waiting.
    pub fn len(&self) -> usize {
        use core::sync::atomic::Ordering::Acquire;
        (self.head.load(Acquire) + Self::SPAN - self.tail.load(Acquire)) % Self::SPAN
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// DRDYs dropped because the ring was full.
    pub fn dropped(&self) -> u32 {
        self.dropped.load(core::sync::atomic::Ordering::Relaxed)
    }

    /// Put one DRDY's samples in, whole or not at all (counted in `dropped`). Bytes that are not
    /// whole samples are refused the same way.
    ///
    /// # Safety
    /// Only one context calls `push` (the DRDY interrupt), never at the same time as another
    /// `push`.
    pub unsafe fn push(&self, data: &[u8]) -> bool {
        use core::sync::atomic::Ordering::{Acquire, Relaxed, Release};
        let head = self.head.load(Relaxed);
        let used = (head + Self::SPAN - self.tail.load(Acquire)) % Self::SPAN;
        if data.len() % SAMPLE_BYTES != 0 || data.len() > N - used {
            self.dropped.fetch_add(1, Relaxed);
            return false;
        }
        let at = head % N;
        let first = data.len().min(N - at);
        // SAFETY: [head, head + len) is free: the consumer reads only [tail, head).
        let buf = unsafe { &mut *self.buf.get() };
        buf[at..at + first].copy_from_slice(&data[..first]);
        buf[..data.len() - first].copy_from_slice(&data[first..]);
        self.head.store((head + data.len()) % Self::SPAN, Release);
        true
    }

    /// Take what waits, up to `max` bytes (rounded down to whole samples), in at most two pieces
    /// in order, each whole samples.
    ///
    /// # Safety
    /// Only one context calls `take` and `clear` (the tick), never at the same time.
    pub unsafe fn take(&self, max: usize, mut f: impl FnMut(&[u8])) {
        use core::sync::atomic::Ordering::{Acquire, Relaxed, Release};
        let tail = self.tail.load(Relaxed);
        let n = ((self.head.load(Acquire) + Self::SPAN - tail) % Self::SPAN).min(max - max % SAMPLE_BYTES);
        if n == 0 {
            return;
        }
        let at = tail % N;
        let first = n.min(N - at);
        // SAFETY: [tail, tail + n) was written before the producer's Release store of head.
        let buf = unsafe { &*self.buf.get() };
        f(&buf[at..at + first]);
        if n > first {
            f(&buf[..n - first]);
        }
        self.tail.store((tail + n) % Self::SPAN, Release);
    }

    /// Drop what waits (a new frame: samples of the old rate or frequency never go out).
    ///
    /// # Safety
    /// As for `take`.
    pub unsafe fn clear(&self) {
        use core::sync::atomic::Ordering::{Acquire, Release};
        self.tail.store(self.head.load(Acquire), Release);
    }
}

/// A big-endian 24-bit two's-complement value.
fn s24(b: &[u8]) -> i32 {
    (i32::from_be_bytes([b[0], b[1], b[2], 0])) >> 8
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timing_ring_bridges_the_tick_gaps() {
        // Every rate, 384 kS/s (8 per DRDY) included: two gaps of 2 ms at 52.8 kHz.
        for index in 0..4 {
            let need = samples_in_ms(samples_per_drdy(index), TICK_MS * RING_TICKS);
            assert!(need <= RING_SAMPLES, "index {index}: ring {RING_SAMPLES} < {need} samples for {RING_TICKS} gaps of {TICK_MS} ms");
        }
        assert_eq!(samples_in_ms(MAX_PER_DRDY, TICK_MS * RING_TICKS), 1690);
        assert_eq!(samples_in_ms(samples_per_drdy(1), TICK_MS * RING_TICKS), 845);
        // One whole packet's worth of samples fits too, so a packet never waits on the ring.
        assert!(SAMPLES <= RING_SAMPLES);
        assert_eq!(samples_per_drdy(0), MAX_PER_DRDY);
        // 384 kS/s is 8 samples per DRDY at the nominal DRDY rate (HIS 80).
        assert_eq!(DRDY_HZ as usize * MAX_PER_DRDY, 384_000);
    }

    #[test]
    fn timing_drdy_handler_budget() {
        // Shortest period at 52.8 kHz: 18 939 ns; the budget is three quarters, 14 204 ns.
        assert_eq!(drdy_hz_max(), 52_800);
        assert_eq!(drdy_handler_budget_ns(), 14_204);
        if let Some(t) = DRDY_HANDLER_MEASURED_NS {
            assert!(t <= drdy_handler_budget_ns(), "measured {t} ns over the budget");
        }
    }

    #[test]
    fn packet_layout_table_b6_1() {
        let mut p = Packer::new();
        for k in 0..SAMPLES as i32 - 1 {
            assert!(p.push(k, -k, 7).is_none());
        }
        let b = p.push(-1, 0x7F_FFFF, 7).unwrap();
        assert_eq!(b.len(), 1444);
        assert_eq!(&b[0..4], &[0, 0, 0, 7]);
        assert!(b[4..12].iter().all(|&x| x == 0));
        assert_eq!(&b[12..16], &[0, 24, 0, 238]);
        // Sample 1: I = 1, Q = -1 (two's complement, MSB first, I before Q).
        assert_eq!(&b[22..28], &[0, 0, 1, 0xFF, 0xFF, 0xFF]);
        // Sample 237.
        assert_eq!(&b[1438..1444], &[0xFF, 0xFF, 0xFF, 0x7F, 0xFF, 0xFF]);
    }

    #[test]
    fn rates() {
        assert_eq!(rate_index(384), Some(0));
        assert_eq!(rate_index(192), Some(1));
        assert_eq!(rate_index(96), Some(2));
        assert_eq!(rate_index(48), Some(3));
        assert_eq!(rate_index(768), None);
        assert_eq!(rate_index(0), None);
        assert_eq!((samples_per_drdy(0), samples_per_drdy(1), samples_per_drdy(2), samples_per_drdy(3)), (8, 4, 2, 1));
        assert_eq!(samples_per_drdy(9), 1, "an index past 3 reads as 48 kS/s");
    }

    /// A board whose bus takes every frame, also one P-RX-2 has no rate for (as a faulty
    /// caller might): the reader must still not start at a rate P-RX-2 does not know.
    #[derive(Default)]
    struct LaxBoard {
        frames: std::vec::Vec<Setup>,
        on: Option<usize>,
        starts: usize,
    }

    impl RxBoard for LaxBoard {
        fn write_frame(&mut self, w: Setup) -> bool {
            self.frames.push(w);
            true
        }
        fn reader_start(&mut self, per_drdy: usize) {
            self.on = Some(per_drdy);
            self.starts += 1;
        }
        fn reader_stop(&mut self) {
            self.on = None;
        }
        fn reader_on(&self) -> bool {
            self.on.is_some()
        }
    }

    #[test]
    fn no_reader_at_a_rate_p_rx_2_has_no_frame_for() {
        let mut c = cal(0);
        c.rates[2] = None; // no 96 kS/s frame
        let ring: Ring<{ 16 * SAMPLE_BYTES }> = Ring::new();
        let mut d = Ddc0::new();
        let mut b = LaxBoard::default();
        let w = Setup { ksps: 96, word: 7 };
        // Pass 1 writes the frame; pass 2 streams, and finds the reader off: neither starts it.
        for _ in 0..2 {
            let lost = unsafe { d.pass(&mut b, &ring, &c, Some(w), true, |_| true) };
            assert!(!lost);
        }
        assert_eq!(b.frames, std::vec![w]);
        assert_eq!((b.on, b.starts), (None, 0));
        // A rate it has: the reader starts at 4 samples per DRDY, once.
        let w = Setup { ksps: 192, word: 7 };
        for _ in 0..3 {
            let _ = unsafe { d.pass(&mut b, &ring, &c, Some(w), true, |_| true) };
        }
        assert_eq!((b.on, b.starts), (Some(4), 1));
    }

    use g7250_safety::rx_frame::{RateFrame, RxCal, FLAG_IQ_SWAPPED, FLAG_SPECTRUM_INVERTED};

    fn cal(flags: u8) -> RxCal {
        let r = Some(RateFrame { byte0: 0, bytes_9_18: [0; 10] });
        RxCal { flags, ddc0_offset: 1, other_word: [0; 4], word_19: [0; 4], rates: [r; 4] }
    }

    /// `n` samples of a 0x04 read, sample k = (k, -k - 1) as two big-endian 24-bit values.
    fn raw(from: i32, n: i32) -> std::vec::Vec<u8> {
        let mut v = std::vec::Vec::new();
        for k in from..from + n {
            v.extend_from_slice(&k.to_be_bytes()[1..]);
            v.extend_from_slice(&(-k - 1).to_be_bytes()[1..]);
        }
        v
    }

    fn run(d: &mut Ddc0, c: &RxCal, bytes: &[u8]) -> std::vec::Vec<std::vec::Vec<u8>> {
        let mut out = std::vec::Vec::new();
        d.samples(c, bytes, |p| out.push(p.to_vec()));
        out
    }

    const A: Setup = Setup { ksps: 192, word: 0x0ECB_1C2A };

    #[test]
    fn a_frame_is_written_only_in_the_safe_state_and_before_any_sample() {
        let mut d = Ddc0::new();
        assert_eq!(d.step(None, true), Step::Idle);
        assert_eq!(d.step(Some(A), false), Step::Idle, "not in the safe state: no frame, no samples");
        assert_eq!(d.step(Some(A), true), Step::WriteFrame(A));
        assert_eq!(d.step(Some(A), true), Step::WriteFrame(A), "asked again until written");
        d.frame_written(A);
        assert_eq!(d.step(Some(A), true), Step::Stream);
        assert_eq!(d.step(Some(A), false), Step::Stream, "a written frame streams while armed or keyed");
        let b = Setup { word: 0x1000_0000, ..A };
        assert_eq!(d.step(Some(b), false), Step::Idle, "a new frequency waits for the safe state");
        assert_eq!(d.step(Some(b), true), Step::WriteFrame(b));
        assert_eq!(d.step(None, true), Step::Idle, "stopped");
        assert_eq!(d.step(Some(A), true), Step::Stream, "b was never written: A is still in the FPGA");
        d.frame_written(b);
        assert_eq!(d.step(Some(A), false), Step::Idle);
    }

    #[test]
    fn samples_are_packed_in_host_order_with_the_port_counter() {
        let mut d = Ddc0::new();
        d.frame_written(A);
        let out = run(&mut d, &cal(0), &raw(0, 2 * SAMPLES as i32 + 5));
        assert_eq!(out.len(), 2);
        assert_eq!((&out[0][0..4], &out[1][0..4]), (&[0u8, 0, 0, 0][..], &[0u8, 0, 0, 1][..]));
        // Sample 1 of packet 0: I = 1, Q = -2.
        assert_eq!(&out[0][22..28], &[0, 0, 1, 0xFF, 0xFF, 0xFE]);
        // Sample 0 of packet 1 is sample 238 of the read.
        assert_eq!(&out[1][16..22], &[0, 0, 238, 0xFF, 0xFF, 0x11]);
        // P-RX-2 flags: swapped, then Q negated (Table P-1): (Q, -I) for both set.
        for (flags, want) in [(FLAG_IQ_SWAPPED, [0xFFu8, 0xFF, 0xFE, 0, 0, 1]), (FLAG_SPECTRUM_INVERTED, [0, 0, 1, 0, 0, 2]), (FLAG_IQ_SWAPPED | FLAG_SPECTRUM_INVERTED, [0xFF, 0xFF, 0xFE, 0xFF, 0xFF, 0xFF])] {
            let mut d = Ddc0::new();
            let out = run(&mut d, &cal(flags), &raw(0, SAMPLES as i32));
            assert_eq!(&out[0][22..28], &want, "flags {flags}");
        }
        // Full scale both ways keeps its sign: 0x7FFFFF and 0x800000.
        let mut d = Ddc0::new();
        let mut v = std::vec![0x7F, 0xFF, 0xFF, 0x80, 0x00, 0x00];
        v.extend_from_slice(&raw(1, SAMPLES as i32 - 1));
        let out = run(&mut d, &cal(0), &v);
        assert_eq!(&out[0][16..22], &[0x7F, 0xFF, 0xFF, 0x80, 0x00, 0x00]);
        assert_eq!(s24(&[0x80, 0, 0]), -0x80_0000);
        assert_eq!(s24(&[0xFF, 0xFF, 0xFF]), -1);
    }

    #[test]
    fn a_rate_change_drops_the_partial_packet_and_the_counter_goes_on() {
        let mut d = Ddc0::new();
        let c = cal(0);
        d.frame_written(A);
        assert_eq!(run(&mut d, &c, &raw(0, SAMPLES as i32)).len(), 1);
        assert!(run(&mut d, &c, &raw(0, 100)).is_empty());
        // A new frequency alone keeps the 100 samples: 138 more fill the packet.
        d.frame_written(Setup { word: 1, ..A });
        let out = run(&mut d, &c, &raw(500, 138));
        assert_eq!(out.len(), 1);
        assert_eq!(&out[0][0..4], &[0, 0, 0, 1]);
        assert_eq!(&out[0][16..19], &[0, 0, 0], "the first sample is still sample 0 of the earlier read");
        // A new rate drops a partial packet; the counter goes on (B2.7; 0020 §19).
        assert!(run(&mut d, &c, &raw(0, 100)).is_empty());
        d.frame_written(Setup { ksps: 48, word: 1 });
        let out = run(&mut d, &c, &raw(1000, SAMPLES as i32));
        assert_eq!(out.len(), 1);
        assert_eq!(&out[0][0..4], &[0, 0, 0, 2]);
        assert_eq!(&out[0][16..19], &[0, 0x03, 0xE8], "the packet starts with the first sample at the new rate");
        // A stop drops the partial packet too; a stop's counter reset is the caller's (B2.7).
        assert!(run(&mut d, &c, &raw(0, 10)).is_empty());
        assert_eq!(d.step(None, true), Step::Idle);
        d.reset_seq();
        assert_eq!(d.step(Some(Setup { ksps: 48, word: 1 }), true), Step::Stream, "the frame is still in the FPGA");
        let out = run(&mut d, &c, &raw(7, SAMPLES as i32));
        assert_eq!(&out[0][0..4], &[0, 0, 0, 0]);
        assert_eq!(&out[0][16..19], &[0, 0, 7]);
        // A trailing part of a sample is ignored.
        assert!(run(&mut d, &c, &[1, 2, 3, 4, 5]).is_empty());
    }

    #[test]
    fn a_ddc0_disable_and_enable_keeps_the_counter_which_wraps_to_0_b6_5_b2_7() {
        // DDC-specific byte 7 bit 0 cleared then set again within a session: DDC0 stops (no set-up
        // wanted) and resumes with the frame in force; no session event, so the counter of port
        // 1035 goes on (B6.5; B2.7: only a stop, a takeover or another host's start resets it).
        let mut d = Ddc0::new();
        let c = cal(0);
        d.frame_written(A);
        assert_eq!(run(&mut d, &c, &raw(0, 2 * SAMPLES as i32)).len(), 2);
        assert_eq!(d.step(None, true), Step::Idle, "bit 0 cleared");
        assert_eq!(d.step(Some(A), true), Step::Stream, "bit 0 set again: the frame is still in the FPGA");
        let out = run(&mut d, &c, &raw(0, SAMPLES as i32));
        assert_eq!(&out[0][0..4], &[0, 0, 0, 2]);
        // The 32-bit counter wraps from 0xFFFFFFFF to 0 (B2.7).
        d.seq = u32::MAX;
        let out = run(&mut d, &c, &raw(0, 2 * SAMPLES as i32));
        assert_eq!((&out[0][0..4], &out[1][0..4]), (&[0xFFu8, 0xFF, 0xFF, 0xFF][..], &[0u8, 0, 0, 0][..]));
    }

    fn taken<const N: usize>(r: &Ring<N>, max: usize) -> (std::vec::Vec<u8>, usize) {
        let mut v = std::vec::Vec::new();
        let mut pieces = 0;
        unsafe { r.take(max, |s| {
            assert_eq!(s.len() % SAMPLE_BYTES, 0, "pieces are whole samples");
            v.extend_from_slice(s);
            pieces += 1;
        }) };
        (v, pieces)
    }

    #[test]
    fn the_ring_keeps_whole_drdys_in_order_and_counts_what_it_drops() {
        // Room for 8 samples: one DRDY at 384 kS/s.
        let r = Ring::<48>::new();
        let block = |k: u8, n: usize| std::vec![k; n * SAMPLE_BYTES];
        assert!(unsafe { r.push(&block(1, 4)) });
        assert!(unsafe { r.push(&block(2, 2)) });
        assert_eq!(r.len(), 36);
        assert!(!unsafe { r.push(&block(3, 4)) }, "a DRDY that does not fit is dropped whole");
        assert_eq!((r.len(), r.dropped()), (36, 1));
        assert!(!unsafe { r.push(&[0; 5]) }, "not whole samples");
        assert_eq!(r.dropped(), 2);
        // Taken up to a limit, rounded down to whole samples.
        let (v, _) = taken(&r, 29);
        assert_eq!(v, block(1, 4));
        // Wrap: 2 samples wait at 24..36; 4 more go to 36..48 and 0..12.
        assert!(unsafe { r.push(&block(4, 4)) });
        let (v, pieces) = taken(&r, usize::MAX);
        assert_eq!(pieces, 2, "across the end in two pieces");
        let mut want = block(2, 2);
        want.extend_from_slice(&block(4, 4));
        assert_eq!(v, want);
        assert!(r.is_empty());
        // Clear drops what waits.
        assert!(unsafe { r.push(&block(5, 3)) });
        unsafe { r.clear() };
        assert!(r.is_empty());
        assert_eq!(taken(&r, usize::MAX).1, 0);
        // A full ring takes a DRDY again once read.
        assert!(unsafe { r.push(&block(6, 8)) });
        assert!(!unsafe { r.push(&block(7, 1)) });
        taken(&r, usize::MAX);
        assert!(unsafe { r.push(&block(7, 8)) });
        assert_eq!(r.dropped(), 3);
    }

    #[test]
    fn an_all_zero_ring_is_a_new_empty_ring() {
        // The board's ring lives in a NOLOAD section that the start code clears with zero words
        // (rx.rs clear_dtcm): all-zero bytes must be exactly Ring::new().
        let mut m = core::mem::MaybeUninit::<Ring<48>>::uninit();
        let r = unsafe {
            m.as_mut_ptr().write_bytes(0, 1);
            m.assume_init_ref()
        };
        assert!(r.is_empty());
        assert_eq!((r.len(), r.dropped()), (0, 0));
        assert!(unsafe { r.push(&[7; 48]) });
        assert!(!unsafe { r.push(&[7; 6]) });
        let (v, _) = taken(r, usize::MAX);
        assert_eq!(v, std::vec![7; 48]);
        assert_eq!(r.dropped(), 1);
    }

    #[test]
    fn the_ring_counters_turn_without_a_jump() {
        // The counters run modulo 2N, never at the width of usize. Start at every position
        // near the turn and push and take more than 2N bytes in uneven pieces: every byte comes
        // out once, in order, and len never exceeds N.
        const N: usize = 48;
        // The counters move in whole samples from 0, and 2N is a multiple of six, so every
        // position they reach is a whole-sample one: start at each of those.
        for start in (0..2 * N).step_by(SAMPLE_BYTES) {
            let r = Ring::<N>::starting_at(start);
            let (mut next_in, mut next_out) = (0u8, 0u8);
            for round in 0..40usize {
                let samples = 1 + round % 5;
                let mut d = std::vec::Vec::new();
                for _ in 0..samples * SAMPLE_BYTES {
                    d.push(next_in);
                    next_in = next_in.wrapping_add(1);
                }
                if !unsafe { r.push(&d) } {
                    next_in = next_in.wrapping_sub(d.len() as u8); // dropped whole
                }
                assert!(r.len() <= N);
                let (v, _) = taken(&r, (round % 3 + 1) * 2 * SAMPLE_BYTES);
                for b in v {
                    assert_eq!(b, next_out, "start {start} round {round}");
                    next_out = next_out.wrapping_add(1);
                }
            }
            let (v, _) = taken(&r, usize::MAX);
            for b in v {
                assert_eq!(b, next_out);
                next_out = next_out.wrapping_add(1);
            }
            assert_eq!(next_out, next_in, "start {start}: all out");
            assert!(r.is_empty());
            // Full and empty stay apart at every position: N bytes fit, N + 6 do not.
            assert!(unsafe { r.push(&[1; N]) });
            assert_eq!(r.len(), N);
            assert!(!unsafe { r.push(&[1; SAMPLE_BYTES]) });
            unsafe { r.clear() };
            assert!(r.is_empty());
        }
        // The old free-running counter on a 32-bit target: 2^32 is not a multiple of the ring's
        // N, so the position jumps at the turn (the reason for the modulo-2N counters).
        assert_ne!((1u64 << 32) % (crate::ddc::RING_SAMPLES * SAMPLE_BYTES) as u64, 0);
    }

    #[test]
    fn the_ring_feeds_the_packer_across_drdys_and_threads() {
        // One producer thread, one consumer: every sample arrives once and in order, and the
        // packets carry consecutive numbers.
        static R: Ring<{ 64 * SAMPLE_BYTES }> = Ring::new();
        const DRDYS: i32 = 2000;
        let producer = std::thread::spawn(|| {
            let mut k = 0i32;
            let mut sent = 0;
            while sent < DRDYS {
                let mut b = std::vec::Vec::new();
                for j in 0..4 {
                    b.extend_from_slice(&(k + j).to_be_bytes()[1..]);
                    b.extend_from_slice(&(-(k + j) - 1).to_be_bytes()[1..]);
                }
                if unsafe { R.push(&b) } {
                    k += 4;
                    sent += 1;
                } else {
                    std::thread::yield_now();
                }
            }
        });
        let mut d = Ddc0::new();
        d.frame_written(A);
        let c = cal(0);
        let mut packets = std::vec::Vec::new();
        let mut got = 0usize;
        while got < (DRDYS as usize) * 4 * SAMPLE_BYTES {
            unsafe { R.take(usize::MAX, |s| {
                got += s.len();
                d.samples(&c, s, |p| packets.push(p.to_vec()));
            }) };
        }
        producer.join().unwrap();
        assert_eq!(packets.len(), (DRDYS as usize * 4) / SAMPLES);
        for (n, p) in packets.iter().enumerate() {
            assert_eq!(u32::from_be_bytes([p[0], p[1], p[2], p[3]]), n as u32);
            for s in 0..SAMPLES {
                let k = (n * SAMPLES + s) as i32;
                let at = 16 + 6 * s;
                assert_eq!(s24(&p[at..at + 3]), k);
                assert_eq!(s24(&p[at + 3..at + 6]), -k - 1);
            }
        }
        // Drops counted by the producer's full-ring retries are not data losses here.
    }
}
