// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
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
/// One CH394 register access by the net task, us: an SPI6 transaction by the CPU at 16 MHz
/// (g7250_ch394 `send_wait_polls`, about 10 us). Not measured on the board yet.
pub const CHIP_ACCESS_US: u64 = 10;
/// The net task's bound on a CH394 polling loop, in reads (`Ch394::poll_limit`: a command that
/// is not taken, a 16-bit counter that never reads the same twice): one tick gap, about 2 ms,
/// which the ring bridges with the planned tick ([`RING_TICKS`]), and about a thousandth of the
/// 2 s watchdog. The driver's default, 100000 reads, is about 1 s per stuck access: a few in a
/// pass stalled the executor up to the watchdog (emu's R1 on ba4165fa, openg7250 13 Dec). Not
/// shorter than udp_send's wait for SEND_OK (`send_wait_polls`, 100 reads).
pub const CHIP_POLL_LIMIT: u32 = (TICK_MS * 1000 / CHIP_ACCESS_US) as u32;

/// Record `ddc0_keyed_max` (B4.8, offset 0xCF; 0142): the highest DDC0 rate, ksps, that runs while
/// keyed beside a DUC I&Q stream; above it DDC0 pauses for the keyed interval (B10.7 "DDC0 beside
/// a DUC stream" item 1). 0 (DDC0 pauses at every rate) until a run on the emulator keying and DDC0
/// build (Annex P) has shown 48 ksps without loss; no run-time override in any build. That build
/// alone (feature emu-keys-ddc0) carries 48, its value under test (spec ad70470b).
pub const DDC0_KEYED_MAX_KSPS: u32 = if cfg!(feature = "emu-keys-ddc0") { 48 } else { 0 };

/// The SPI6 clock this budget assumes, Hz (board net.rs SPI_HZ, which checks that it is not
/// slower).
pub const SPI_HZ: u64 = 16_000_000;

/// The longest a kept SPI6 DMA transfer of `len` bytes may run before the net task stops it, us:
/// four times its wire time at [`SPI_HZ`] plus 500 us (about 3.4 ms for a 1444-byte datagram,
/// whose wire time is 722 us). Past it the transfer is taken as stuck (a DMA request or its end
/// never came): the board stops it and reports an SPI error, so a hung transfer costs one
/// datagram, not the net task and the watchdog (emu's T-B6-09 rerun b609d on 943d0290: the image
/// stopped at radio 17.27 s while streaming DDC0, then the IWDG reset it; openg7250's go).
pub const fn dma_bound_us(len: usize) -> u32 {
    let wire = (len as u64 * 8 * 1_000_000).div_ceil(SPI_HZ);
    let b = wire * 4 + 500;
    if b > u32::MAX as u64 { u32::MAX } else { b as u32 }
}

/// The most SPI6 status reads a lean transaction of `len` bytes (board net.rs lean_in_place;
/// keyed 48's (A)) may take before it is stopped as stuck: 64 a byte and 256 more. A byte is
/// 0.5 us of wire at [`SPI_HZ`], 32 core cycles at 64 MHz, a status read a few; so the bound is
/// far past any transfer that moves, and still under 1 ms for the 64 bytes a lean transaction
/// carries at most (each read about 10 cycles).
pub const fn lean_poll_bound(len: usize) -> u32 {
    let b = len as u64 * 64 + 256;
    if b > u32::MAX as u64 { u32::MAX } else { b as u32 }
}

/// Whether a kept transfer of `len` bytes started at `started_us` has overrun
/// [`dma_bound_us`] at `now_us` (the board's 32-bit microsecond clock, wrapping).
pub const fn dma_overdue(started_us: u32, now_us: u32, len: usize) -> bool {
    now_us.wrapping_sub(started_us) > dma_bound_us(len)
}
/// One DDC0 packet's SPI time, µs: its bytes with the 3-byte frame header, and the register
/// accesses of one send (TX_FSR, TX_WR read and write, Sn_CR write and read, Sn_IR read and
/// clear), CHIP_ACCESS_US each.
pub const PACKET_SPI_US: u64 = ((LEN as u64 + 3) * 8 * 1_000_000).div_ceil(SPI_HZ) + 7 * CHIP_ACCESS_US;
/// One received P2 datagram's SPI time, µs: the most the net loop reads of one (session::RX_BUF)
/// with its 8-byte header and the 3-byte frame header, and the register accesses of a read
/// (Sn_RX_RSR twice, Sn_RX_RD read and write, RECV, Sn_CR read).
pub const DATAGRAM_SPI_US: u64 = ((crate::session::RX_BUF as u64 + 8 + 3) * 8 * 1_000_000).div_ceil(SPI_HZ) + 6 * CHIP_ACCESS_US;
/// A DUC I&Q datagram read while TX is not armed, µs: its sequence number alone
/// (session::DUC_DISCARD_BYTES) with the 8-byte and 3-byte headers, and the register accesses of
/// a read; the chip moves past the rest (emu's 0142 runs: unkeyed, whole reads of a host's DUC
/// I&Q at 192 kS/s took 65 % of the SPI).
pub const DUC_DISCARD_US: u64 = ((crate::session::DUC_DISCARD_BYTES as u64 + 8 + 3) * 8 * 1_000_000).div_ceil(SPI_HZ) + 6 * CHIP_ACCESS_US;
/// The read bound of ports 1027 (0054 item 2) and 1029 (0141 item 2), µs: with packets at least
/// 1 ms apart and two held by the socket, each packet is out of its socket within 2 ms of its
/// arrival, its read included (spec bca3978f).
pub const READ_BOUND_US: u64 = 2000;
/// One High Priority read's SPI time, µs: the parsed bytes (session::HP_BYTES_USED) with the
/// 8-byte and 3-byte headers, and the register accesses of a read; once P-RF-4 is set, the tail
/// byte 1443 with its 3-byte header as one access more (session::HP_TAIL; 0101).
pub const HP_READ_US: u64 = ((crate::session::HP_BYTES_USED as u64 + 8 + 3) * 8 * 1_000_000).div_ceil(SPI_HZ)
    + 6 * CHIP_ACCESS_US
    + if crate::session::HP_TAIL.is_some() { ((1 + 3) * 8 * 1_000_000u64).div_ceil(SPI_HZ) + CHIP_ACCESS_US } else { 0 };
/// A check that finds a socket empty, µs: Sn_RX_RSR read twice.
pub const CHECK_US: u64 = 2 * CHIP_ACCESS_US;
/// DDC0 packets one DDC0 slot sends ([`Ddc0::pass_max`]): one. The net loop runs a slot only
/// right after a check of 1027 and 1029 (net.rs read_hp) that found both empty, and checks both
/// again right after it. A 1029 packet that arrives just after the empty check waits for the
/// slot and at most one 1027 packet (one can arrive in the slot, they are 1 ms apart), so it is
/// out within PACKET_SPI_US + HP_READ_US + DATAGRAM_SPI_US and the checks, inside READ_BOUND_US;
/// a 1027 packet likewise. While either socket keeps the checks busy, no slot runs: DDC0 waits
/// in the ring, and at a load the SPI cannot carry (DDC0 and DUC I&Q at 192 kS/s together) the
/// ring fills and DDC0 gives way, counted (rx_lost, byte 30 bit [0]); the read bounds hold
/// (radio tests/read_bounds.rs models the 1 ms worst cases).
pub const DDC0_PER_SLOT: usize = 1;
/// The read bound of port 1027 beside a DUC stream, µs: each High Priority packet out within
/// 10 ms of its arrival, its read included (B2.3 firmware note, where item 2 holds at 10 ms;
/// spec 4358a9a0, 0142). With no DUC stream [`READ_BOUND_US`] holds; keyed beside one, 1029 keeps
/// its 2 ms and goes first.
pub const READ_BOUND_BESIDE_DUC_US: u64 = 10_000;
/// DDC0 packets one slot sends while DDC0 is first beside a DUC stream (unkeyed; B10.7 "DDC0
/// beside a DUC stream" item 2: how many go between two reads of 1029 is the firmware's choice
/// within the 10 ms bound of 1027; spec 4358a9a0). Four: a ring that a long step left half full
/// (step_mgmt_us 3692 in emu's T-B10-55 run on 1c2f46b2, about three packets at 192 kS/s) empties
/// in one or two slots, and a 1027 packet that arrives right after a check waits for a 1029 read,
/// the slot and its own read, about 4.3 ms, well inside the bound (radio tests/read_bounds.rs,
/// Board with the run's step times).
pub const DDC0_PER_SLOT_BESIDE_DUC: usize = 4;
const _: () = assert!(DDC0_PER_SLOT_BESIDE_DUC as u64 * PACKET_SPI_US + HP_READ_US + DATAGRAM_SPI_US + 4 * CHECK_US < READ_BOUND_BESIDE_DUC_US);
/// A DUC stream has ended this long after the owner's last DUC I&Q packet that feeds the DUC
/// arrived, ms (B2.3 "Beside a DUC stream" item 2, the depth of B10.7 "DUC FIFO while unkeyed";
/// 0143).
pub const DUC_STREAM_END_MS: u64 = 25;

/// When a DUC stream runs (B2.3 "Beside a DUC stream" items 1 and 2; 0143): from the first DUC
/// I&Q packet from the owner that arrives at port 1029 while the owner's I&Q feeds the DUC, to
/// [`DUC_STREAM_END_MS`] after the last one; at once ended when the I&Q stops feeding the DUC
/// (B10.7 "DDC0 beside a DUC stream" item 3) or the owner changes. A packet has arrived when it
/// is read (whole or its header alone) or found held in the socket.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DucStream {
    /// The owner whose packet started the stream, and when its last packet arrived, ms.
    last: Option<(crate::session::Addr, u64)>,
}

impl DucStream {
    /// A DUC I&Q packet read from `from`: counts only from the owner while its I&Q feeds the DUC
    /// (`feeds`); else the stream ends at once if `from` is the owner (item 2).
    pub fn read(&mut self, from: crate::session::Addr, owner: Option<crate::session::Addr>, feeds: bool, now_ms: u64) {
        if owner != Some(from) {
            return;
        }
        self.last = feeds.then_some((from, now_ms));
    }

    /// A check found port 1029 holding a datagram: an arrival for a running stream (its sender is
    /// known only when read, so a held datagram never starts one).
    pub fn held(&mut self, owner: Option<crate::session::Addr>, feeds: bool, now_ms: u64) {
        if self.running(owner, feeds, now_ms)
            && let Some((o, _)) = self.last
        {
            self.last = Some((o, now_ms));
        }
    }

    /// Whether the stream runs now; ends it at once on an owner change or when the owner's I&Q no
    /// longer feeds the DUC, so the next one starts at a new first packet.
    // Out of line: five callers each held a copy (the flash budget; paired with 0152 (a) T3).
    #[inline(never)]
    pub fn running(&mut self, owner: Option<crate::session::Addr>, feeds: bool, now_ms: u64) -> bool {
        match self.last {
            Some((o, t)) if feeds && owner == Some(o) => now_ms.saturating_sub(t) <= DUC_STREAM_END_MS,
            Some(_) => {
                self.last = None;
                false
            }
            None => false,
        }
    }
}
// Every build, the emulator keying build included: with P-RF-4 set a High Priority read takes
// byte 1443 alone (session::HP_TAIL), 251 us, not the whole packet (788 us, over the bound).
const _: () = assert!(DDC0_PER_SLOT as u64 * PACKET_SPI_US + HP_READ_US + DATAGRAM_SPI_US + 4 * CHECK_US < READ_BOUND_US);

/// Keyed beside a DUC stream at a rate up to `ddc0_keyed_max`, a DDC0 slot may go ahead of port
/// 1029 only while the DUC FIFO holds at least this much, ms of samples (B10.7 "DDC0 beside a DUC
/// stream" item 1; 0145 (c), spec 96e2fd4a; T-B10-58): a slot of one packet then takes from the
/// FIFO's slack, never its last samples, so DDC0 causes no DUC underflow.
pub const KEYED_SLOT_DUC_MARGIN_MS: u64 = 5;

/// Whether the DUC FIFO's `duc_fifo_samples` allow a keyed DDC0 slot ahead of port 1029
/// ([`KEYED_SLOT_DUC_MARGIN_MS`] at the DUC's 192 samples a millisecond). The slot is one packet
/// ([`DDC0_PER_SLOT`]) and is taken right after a 1029 read and its 1027 check, so with the
/// assertion above it keeps the 2 ms read bound of port 1029 ("DUC I&Q bursts", firmware note).
pub fn keyed_slot_allowed(duc_fifo_samples: u64) -> bool {
    duc_fifo_samples >= KEYED_SLOT_DUC_MARGIN_MS * crate::duc_fifo::SAMPLES_PER_MS
}
/// Tick gaps the ring bridges at every rate, 384 kS/s included: the planned tick plus one tick
/// of slack for other net work. A longer gap overruns the ring, which drops whole DRDYs; the
/// packet the loss falls in is dropped, the sequence number skips the packets the loss would
/// have filled, and High Priority status byte 30 bit [0] is set (B11.7 "RX samples lost before
/// packing"; [`Ddc0::samples_lost`]).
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
        Some(self.close(seq))
    }

    /// Add the samples of `raw` (0x04 bytes, six per sample, whole samples only) as far as the
    /// packet has room, put in host order by P-RX-2's `flags` as [`RxCal::sample`] does: with
    /// no flag the bytes are the packet's as they are (two big-endian 24-bit values), so they
    /// are copied in one block; with the I/Q swap each sample's halves change places; only the
    /// spectral inversion converts Q (fw-m4: the per-sample decode and encode was about 59
    /// instructions a sample, half the net task's time per packet at 192 kS/s). Returns the
    /// samples taken, and the full packet when 238 are in, with `seq` in bytes 0-3. RxCal::sample
    /// reads only the flags of `cal` (pinned by a test, so a field it starts to read fails it).
    ///
    /// [`RxCal::sample`]: g7250_safety::rx_frame::RxCal::sample
    pub fn fill(&mut self, raw: &[u8], cal: &g7250_safety::rx_frame::RxCal, seq: u32) -> (usize, Option<&[u8; LEN]>) {
        use g7250_safety::rx_frame::{FLAG_IQ_SWAPPED, FLAG_SPECTRUM_INVERTED};
        let flags = cal.flags;
        let k = (raw.len() / SAMPLE_BYTES).min(SAMPLES - self.n);
        let at = 16 + SAMPLE_BYTES * self.n;
        let dst = &mut self.buf[at..at + SAMPLE_BYTES * k];
        let src = &raw[..SAMPLE_BYTES * k];
        let (swap, invert) = (flags & FLAG_IQ_SWAPPED != 0, flags & FLAG_SPECTRUM_INVERTED != 0);
        if !swap && !invert {
            dst.copy_from_slice(src);
        } else {
            for (d, s) in dst.as_chunks_mut::<SAMPLE_BYTES>().0.iter_mut().zip(src.as_chunks::<SAMPLE_BYTES>().0) {
                let (i, q) = if swap { (&s[3..6], &s[0..3]) } else { (&s[0..3], &s[3..6]) };
                d[0..3].copy_from_slice(i);
                if invert {
                    d[3..6].copy_from_slice(&(s24(q).wrapping_neg() as u32).to_be_bytes()[1..4]);
                } else {
                    d[3..6].copy_from_slice(q);
                }
            }
        }
        self.n += k;
        if self.n < SAMPLES {
            return (k, None);
        }
        (k, Some(self.close(seq)))
    }

    /// The full packet: its header, with `seq` in bytes 0-3; the next one starts empty.
    fn close(&mut self, seq: u32) -> &[u8; LEN] {
        self.n = 0;
        self.buf[0..4].copy_from_slice(&seq.to_be_bytes());
        self.buf[4..12].fill(0); // no time stamp (B6.6)
        self.buf[12..14].copy_from_slice(&24u16.to_be_bytes());
        self.buf[14..16].copy_from_slice(&(SAMPLES as u16).to_be_bytes());
        &self.buf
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
    /// Samples the ring held when it was cleared for the frame being written (a retune or a rate
    /// change), counted into the numbers that frame skips (B11.7; [`Ddc0::frame_written`]).
    discarded: usize,
    /// The next frame starts or resumes the stream: after a reset, a stop (DDC0 not running) or
    /// a counter restart. Its frame skips no number (B11.7, spec 5c48f8e; B2.7).
    fresh: bool,
    /// Packets missing from the sequence numbers by an unintended loss since power-on (Table M-6
    /// `rx_lost`, decision 0130; T-B11-18), each with byte 30 bit [0]: those
    /// [`Ddc0::samples_lost`] skips (a counted or an estimated loss) and those `send` reports lost
    /// in [`Ddc0::pass`] (numbered and dropped whole, a gap of one: T-B11-05's overrun; every
    /// unintended loss, spec f63c927). The board's `send` is the CH394Q's `udp_send` on port 1035,
    /// which fails in three ways, each one packet lost:
    /// - `TooLarge`: the socket's free transmit buffer is too small, and this packet is dropped;
    /// - `Busy`: the previous SEND on 1035 has not ended (an ARP under way), and this packet is
    ///   dropped;
    /// - `SendTimeout`: this packet went out, but the previous one was lost to an unanswered ARP,
    ///   so the gap is at the previous number, not this one.
    ///
    /// No owner never happens here: the session's end turns `want` to `None` in the same pass
    /// (the stream status comes from the live session), so no packet is packed for nobody (the
    /// ddc0_path test of 0132). The skips at a host's command or at a key frame are not counted.
    lost_packets: u64,
    /// DDC0 data lost since the last status packet took it (byte 30 bit [0], B11.7): set by
    /// [`Ddc0::pass`], taken by [`Ddc0::take_overrun`], and cleared at a session end, so that a
    /// loss of one session never shows in the next session's first status packet (B11.7, B2.7;
    /// fw-m4's F1).
    overrun: bool,
    /// Samples [`Ddc0::wait_drop`] dropped past its last whole packet counted: the packet they
    /// fall in, counted once at the next pass (or with more of them), so the number skips the
    /// packets the lost samples would have filled, rounded up once, not at every drop.
    wait_lost: usize,
    /// The board's count of packets lost after their send on port 1035 when
    /// [`Ddc0::failed_sends`] last saw it (Ch394::accepted_lost, wrapping).
    failed_seen: u32,
    /// The SENDs issued on port 1035 (Ch394::sends) when [`Ddc0::failed_sends`] last saw them.
    sends_seen: u32,
    /// After a session end: the SEND count then, until the next SEND on 1035. A loss found
    /// while it holds is the ended session's (a TIMEOUT of its last packets, an ARP up to 2 s
    /// past the stop): rx_lost only, never byte 30 bit [0] of the next session (fw-m2's T2 on
    /// 973e2601; fw-m4's F1).
    ended_at_sends: Option<u32>,
    /// The keyed pause is wanted on this pass (`STREAM_STATUS` DDC0 reason 15; 0142):
    /// [`Ddc0::set_keyed_pause`].
    pause_wanted: bool,
    /// The keyed pause is under way: the partial packet and every sample since its start are in
    /// `discarded`, and the first pass after it skips their packets ([`Ddc0::pause_ended`]).
    paused: bool,
    /// When the keyed pause stopped the DRDY reader, µs ([`Ddc0::set_keyed_pause`]'s time): the
    /// samples the FPGA gave while it was off count into the pause's skip by time at the rate
    /// (proposal item 2 on emu's prove run on 3e99a61f: the reader ran on through the pause and
    /// took about 47 % of the CPU from the keyed DUC I&Q).
    pause_stop_us: Option<u64>,
    /// The time [`Ddc0::set_keyed_pause`] was last given, µs.
    now_us: u64,
    /// A set-up was held back for the safe state ([`Ddc0::step`] Idle with a set-up) and its
    /// frame is not written yet: reason 16 holds until the write, also on the pass that finds
    /// the safe state (0144 item 3; [`Ddc0::waits_for_safe_state`]).
    held: bool,
}

impl Default for Ddc0 {
    fn default() -> Self {
        Self::new()
    }
}

impl Ddc0 {
    pub const fn new() -> Self {
        Ddc0 { packer: Packer::new(), seq: 0, written: None, dropped_seen: 0, discarded: 0, fresh: true, lost_packets: 0, overrun: false, wait_lost: 0, failed_seen: 0, sends_seen: 0, ended_at_sends: None, pause_wanted: false, paused: false, held: false, pause_stop_us: None, now_us: 0 }
    }

    /// One pass. `want` is `Some` while the DDC0 byte of `STREAM_STATUS` is running (Table B8-3),
    /// with the set-up in force. `rf_safe`: the RF section is in the safe state of A3.6 (not
    /// armed, not keyed). A frame is written only then, because its byte 0 may hold a transmit
    /// enable (B6.1; [HIS] HIS 80, HIS 85). Until it is written no samples are read, so none
    /// are sent for a rate or frequency the FPGA has not been given.
    pub fn step(&mut self, want: Option<Setup>, rf_safe: bool) -> Step {
        let Some(w) = want else {
            // Stopped or refused: a partial packet is dropped, without a skip (B6.7: DDC0 does
            // not run; B11.7, spec 5c48f8e). The resume skips nothing either, whatever its frame.
            self.packer.reset();
            self.fresh = true;
            self.paused = false;
            self.pause_stop_us = None;
            self.held = false;
            // A stop is no loss (B6.7, B11.7): nothing waits to be counted.
            self.wait_lost = 0;
            return Step::Idle;
        };
        if self.written == Some(w) {
            self.fresh = false;
            self.held = false;
            Step::Stream
        } else if rf_safe {
            Step::WriteFrame(w)
        } else {
            self.held = true;
            Step::Idle
        }
    }

    /// The frame for `w` has been written. A retune (B6.8) or a rate change (B6.5) discards, at
    /// the host's command, the partial packet and the samples the ring held (counted by the
    /// caller's clear, [`Ddc0::frame_cleared`]): handled as a loss, the packet dropped and the
    /// sequence number advanced by at least one, without byte 30 bit [0], which marks a loss the
    /// radio did not intend (B11.7, spec 568d4f0, 77683fe, 4211d99). It advances by the packets
    /// the counted samples would have filled, rounded up, and by one when none were counted: the
    /// FPGA's samples while the frame is written are lost too, uncounted. So a packet never holds
    /// two frequencies or two rates, also at a change on a packet boundary, and consecutive
    /// numbers mean contiguous samples. A retune that waited for the safe state (Step::Idle)
    /// comes here as well, its partial packet dropped (fw-m2 I3). The counter goes on (B2.7;
    /// 0020 §19). The first frame of a stream skips nothing, nor does the frame of a resume
    /// after a stop that kept the counter, even at a new rate or frequency, nor the first frame
    /// after a counter restart, whose first packet is number 0 (B11.7, spec 5c48f8e; B2.7).
    pub fn frame_written(&mut self, w: Setup) {
        if !self.fresh && self.written.is_some_and(|x| x != w) {
            let n = self.packer.n + self.discarded;
            self.seq = self.seq.wrapping_add(n.div_ceil(SAMPLES).max(1) as u32);
        }
        self.packer.reset();
        self.discarded = 0;
        // A pause's samples were counted into this skip (or a fresh frame skips none).
        self.paused = false;
        self.pause_stop_us = None;
        self.written = Some(w);
        self.fresh = false;
        self.held = false;
    }

    /// The ring was cleared for a frame to be written, with `samples` in it (lost samples waiting
    /// included): they count when the frame is written ([`Ddc0::frame_written`]).
    pub fn frame_cleared(&mut self, samples: usize) {
        self.discarded += samples;
    }

    /// The bytes of a 0x04 read, six per sample: two big-endian 24-bit signed values ([HIS]
    /// HIS 80), put in host order by P-RX-2's flags (Table P-1). Each full packet goes to `send`
    /// with the next sequence number of port 1035; a packet counts whether or not it leaves, so
    /// a lost packet shows as a gap (B2.7). A trailing part of a sample is ignored.
    pub fn samples(&mut self, cal: &g7250_safety::rx_frame::RxCal, raw: &[u8], mut send: impl FnMut(&[u8; LEN])) {
        // Whole samples, a packet's room at a time (Packer::fill: the same bytes as
        // cal.sample and Packer::push for each sample, host-tested).
        let mut raw = &raw[..raw.len() / SAMPLE_BYTES * SAMPLE_BYTES];
        while !raw.is_empty() {
            let (k, full) = self.packer.fill(raw, cal, self.seq);
            if let Some(p) = full {
                send(p);
                self.seq = self.seq.wrapping_add(1);
            }
            raw = &raw[k * SAMPLE_BYTES..];
        }
    }

    /// `lost` samples were lost before packing (dropped DRDYs; B11.7 "RX samples lost before
    /// packing"): the packet the loss falls in is dropped, so no packet carries samples that are
    /// not contiguous; the sequence number goes on by the packets the lost samples, with those of
    /// the dropped packet, would have filled, rounded up, so the loss shows as a gap; the next
    /// packet starts with the first sample after the loss. The caller sets byte 30 bit [0].
    pub fn samples_lost(&mut self, lost: u32) {
        let packets = (self.packer.n + lost as usize).div_ceil(SAMPLES);
        self.seq = self.seq.wrapping_add(packets as u32);
        self.lost_packets = self.lost_packets.saturating_add(packets as u64);
        self.packer.reset();
    }

    /// A ring overflow that a clear other than the key or unkey sequence's or a stop's absorbs
    /// (a frame write, the Idle path while a new set-up waits): still an unintended loss, byte 30 bit [0] (by the drop count in
    /// [`Ddc0::pass`]) and rx_lost, as the packets the lost samples would have filled, rounded up
    /// (B11.7, spec f4f38b4; f63c927). The skip itself comes with the frame's or the resume's.
    fn absorbed_loss(&mut self, samples: usize) {
        self.lost_packets = self.lost_packets.saturating_add(samples.div_ceil(SAMPLES) as u64);
    }

    /// The board's count of packets lost after a send took them on port 1035 (Ch394::accepted_lost:
    /// failed deferred transfers and SENDs ended by TIMEOUT, whoever read it; wrapping),
    /// at any time: each one since the last call is a packet that went to `send` as sent, with its
    /// number, and was lost after it. Counted as a packet `send` refused is, in rx_lost and byte
    /// 30 bit [0], its number the gap (B11.7; fw-m2's E2 on 7055069e). The board calls this at
    /// every pass and before a session end's event, so a loss of the ended session is counted
    /// before [`Ddc0::session_event`] clears byte 30 bit [0] and never shows in the next
    /// session's first status packet (fw-m2's N1 on 85e3b57f; fw-m4's F1).
    ///
    /// `sends`: Ch394::sends on 1035 now. From a session end until the next SEND on 1035 a loss
    /// found is the ended session's: in rx_lost, without byte 30 bit [0] (fw-m2's T2 on
    /// 973e2601). A loss found in the same call as the next SEND counts as the new session's.
    pub fn failed_sends(&mut self, total: u32, sends: u32) {
        let n = total.wrapping_sub(self.failed_seen);
        self.failed_seen = total;
        self.sends_seen = sends;
        if self.ended_at_sends.is_some_and(|s| s != sends) {
            self.ended_at_sends = None;
        }
        if n != 0 {
            self.lost_packets = self.lost_packets.saturating_add(n as u64);
            if self.ended_at_sends.is_none() {
                self.overrun = true;
            }
        }
    }

    /// Table M-6 `rx_lost` (decision 0130): the packets an unintended loss took out of the
    /// sequence numbers since power-on (see `lost_packets`). Kept over a stop, a session end and a counter restart (B2.7 resets only the
    /// sequence number); 0 at every start, as the other counters of the table.
    pub fn rx_lost(&self) -> u64 {
        self.lost_packets
    }

    /// The frame in force streams again after the reader was off. Not `fresh` (DDC0 ran on): a new
    /// set-up waited for the safe state, or its frame write failed, and the host went back to
    /// the frame in force; the samples while the reader was off were discarded at the host's
    /// command, so the partial packet is dropped and the number skips as at a frame write, at
    /// least one, without byte 30 bit [0] (B11.7, spec 77683fe; fw-m2 F2). `fresh` (a resume
    /// after a stop or a counter restart): nothing to drop or skip (spec 5c48f8e).
    fn reader_was_off(&mut self, fresh: bool) {
        if !fresh {
            let n = self.packer.n + self.discarded;
            self.seq = self.seq.wrapping_add(n.div_ceil(SAMPLES).max(1) as u32);
        }
        self.packer.reset();
        self.discarded = 0;
    }

    /// The keyed pause beside a DUC stream for the next pass (`STREAM_STATUS` DDC0 reason 15,
    /// [`keyed_pause`]; B10.7 "DDC0 beside a DUC stream" item 1; 0142), with the time now, µs.
    /// Its first pass stops the DRDY reader and discards what the ring holds, with the partial
    /// packet, into the count of the pause: no packet goes out, nothing is read over the network
    /// bus, and the reader's service takes no CPU. The first pass without it restarts the reader
    /// and skips the sequence number by the packets those samples and the samples of the time
    /// the reader was off would have filled, at least one, as a planned discard of the key and
    /// unkey sequence: no byte 30 bit [0], neither rx_lost nor rx_late (B11.7, Table M-6). A ring
    /// overflow before the reader stopped stays a loss, as at every clear.
    pub fn set_keyed_pause(&mut self, on: bool, now_us: u64) {
        self.pause_wanted = on;
        self.now_us = now_us;
    }

    /// Whether the keyed pause is under way (p2.rs drains the ring at every tick then).
    pub fn paused(&self) -> bool {
        self.paused || self.pause_wanted
    }

    /// The keyed pause is over: the partial packet and the samples discarded since its start
    /// skip their packets, at least one (as [`Ddc0::reader_was_off`] for a pause that kept the
    /// frame; B11.7, 0142).
    fn pause_ended(&mut self) {
        // The samples of the time the reader was off for the pause, at the rate of the frame in
        // force (none read, none in `discarded`).
        let off = match (self.pause_stop_us.take(), self.written) {
            (Some(t0), Some(w)) => (self.now_us.saturating_sub(t0) * u64::from(w.ksps) / 1000) as usize,
            _ => 0,
        };
        let n = self.packer.n + self.discarded + off;
        self.seq = self.seq.wrapping_add(n.div_ceil(SAMPLES).max(1) as u32);
        self.packer.reset();
        self.discarded = 0;
        self.paused = false;
    }

    /// The counter of port 1035 back to 0: at a stop, a takeover and a session start by another
    /// host (B2.7), as the other counters of the session.
    pub fn reset_seq(&mut self) {
        self.seq = 0;
        self.fresh = true;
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

/// Whether the DDC0 byte of `STREAM_STATUS` is a planned pause keyed beside a DUC stream:
/// reason 15, above `ddc0_keyed_max` (0142), or reason 17, the DUC FIFO below the slot's margin
/// (0148 (c)). Both stop the reader and skip at their end the same way
/// ([`Ddc0::set_keyed_pause`]).
pub fn keyed_pause(ddc0_status: u8) -> bool {
    ddc0_status == crate::stream::KEYED_PAUSE || ddc0_status == crate::stream::DUC_MARGIN_WAIT
}

/// Reason 17's entry and exit (B10.7 "DDC0 beside a DUC stream" item 1; decision 0148 (c), spec
/// 06f58d88): DDC0 runs keyed beside a DUC stream at or below `ddc0_keyed_max`, and the DUC FIFO
/// holds less than [`KEYED_SLOT_DUC_MARGIN_MS`] of samples, so 0145 (c)'s slot is withheld. After
/// one DDC0 packet period of that (a shorter dip stays a wait), the pause starts. It ends when the
/// FIFO holds the margin again, or when the wait no longer applies (the unkey, the DUC stream's
/// end, DDC0 no longer running): not "at the next slot", which a stopped reader never reaches.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MarginWait {
    below_since_us: Option<u64>,
    on: bool,
}

impl MarginWait {
    pub const fn new() -> Self {
        MarginWait { below_since_us: None, on: false }
    }

    /// At each tick: `waiting`, keyed beside a running DUC stream with DDC0 running or in this
    /// pause; `margin_ok`, the FIFO at or above the margin ([`keyed_slot_allowed`]); the DDC0
    /// rate. Returns whether the pause (reason 17) stands.
    pub fn update(&mut self, now_us: u64, waiting: bool, margin_ok: bool, ksps: u16) -> bool {
        if !waiting || margin_ok {
            *self = Self::new();
            return false;
        }
        if !self.on {
            let since = *self.below_since_us.get_or_insert(now_us);
            self.on = ksps != 0 && now_us.saturating_sub(since) >= packet_period_us(ksps);
        }
        self.on
    }

    /// Whether the pause stands.
    pub fn on(&self) -> bool {
        self.on
    }
}

/// One DDC0 packet's time at `ksps`, us ([`SAMPLES`] samples; 4958 us at 48 kS/s).
pub const fn packet_period_us(ksps: u16) -> u64 {
    if ksps == 0 { u64::MAX } else { (SAMPLES as u64 * 1000).div_ceil(ksps as u64) }
}

/// The set-up DDC0 should run with: `Some` while the DDC0 byte of `STREAM_STATUS` is running,
/// in the keyed pause (reason 15) or while its set-up waits for the safe state (reason 16), with
/// the DDC-specific rate and the High Priority phase word (B6.5, B6.8).
pub fn want(ddc0_status: u8, ddc: Option<crate::session::Ddc>, word: Option<u32>) -> Option<Setup> {
    // The keyed pause (reason 15) keeps the set-up: DDC0 runs on in the radio, its packets not
    // sent ([`keyed_pause`]; 0142). Reason 16 keeps it too: [`Ddc0::step`] holds it back until
    // the safe state, so it is written then (0144).
    let kept = ddc0_status == crate::stream::RUNNING || keyed_pause(ddc0_status) || ddc0_status == crate::stream::SETUP_WAITS;
    match (kept, ddc, word) {
        (true, Some(d), Some(word)) => Some(Setup { ksps: d.rate_ksps, word }),
        _ => None,
    }
}

/// The set-up the session asks DDC0 for, if DDC0 can run with it: enabled, a rate in `rates`
/// (record `ddc_rates`, Table B4-2) and sample size 24 or 0, with a phase word. Reason 16's
/// input alone (stream::DdcInputs::setup_waits); the other reasons come from the session.
pub fn asked(ddc: Option<crate::session::Ddc>, word: Option<u32>, rates: u8) -> Option<Setup> {
    let d = ddc.filter(|d| d.enable && crate::stream::rate_offered(d.rate_ksps, rates) && (d.size == 24 || d.size == 0))?;
    Some(Setup { ksps: d.rate_ksps, word: word? })
}

impl Ddc0 {
    /// Whether `asked` ([`asked`]) waits for the safe state for its frame (`STREAM_STATUS`
    /// reason 16; B6.1; 0144 item 3): not the frame written last, and either not `rf_safe` (armed
    /// or keyed) or a set-up already held back whose frame is not written yet, so 16 holds until
    /// the pass that writes the frame (a failed write included), not only until the safe state.
    /// A change while safe never reads 16. A frame still in the FPGA from before a stop needs no
    /// write, so a resume at it does not wait.
    pub fn waits_for_safe_state(&self, asked: Option<Setup>, rf_safe: bool) -> bool {
        asked.is_some_and(|w| self.written != Some(w)) && (!rf_safe || self.held)
    }

    /// The session events for DDC0 (p2.rs calls it for each): every end drops the partial
    /// packet; the port 1035 counter restarts at a stop, a takeover and a start by a host other
    /// than the last owner (B2.7).
    pub fn session_event(&mut self, e: &crate::session::Event) {
        use crate::session::Event;
        if let Event::Ended { .. } = *e {
            self.packer.reset();
            // A loss of the ended session is not the next session's (fw-m4's F1), also one found
            // after the end (fw-m2's T2).
            self.overrun = false;
            self.ended_at_sends = Some(self.sends_seen);
        }
        // The 1035 counter as B2.7 says (Event::restarts_counters).
        if e.restarts_counters() {
            self.reset_seq();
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
        send: impl FnMut(&[u8; LEN]) -> bool,
    ) -> bool {
        // SAFETY: as for this function.
        unsafe { self.pass_max(board, ring, cal, want, rf_safe, usize::MAX, send) }
    }

    /// [`Ddc0::pass`], streaming at most `max_packets` packets: the samples past them stay in the
    /// ring, in order, for the next call ([`Ring::take_with_gaps_max`]), so a call costs the SPI
    /// at most `max_packets` packet writes whatever the ring holds (0054, 0141: 1027 and 1029
    /// keep their read bounds; [`DDC0_PER_SLOT`]). What the cap holds back is no loss; it becomes
    /// one only if the ring then fills (counted as any ring overflow: rx_lost, byte 30 bit [0]).
    ///
    /// # Safety
    /// As for [`Ddc0::pass`].
    #[allow(clippy::too_many_arguments)]
    pub unsafe fn pass_max<const N: usize>(
        &mut self,
        board: &mut impl RxBoard,
        ring: &Ring<N>,
        cal: &g7250_safety::rx_frame::RxCal,
        want: Option<Setup>,
        rf_safe: bool,
        max_packets: usize,
        mut send: impl FnMut(&[u8; LEN]) -> bool,
    ) -> bool {
        let mut lost = false;
        let mut unsent = 0u64;
        let fresh = self.fresh;
        self.wait_ended();
        match self.step(want, rf_safe) {
            Step::WriteFrame(w) => {
                board.reader_stop();
                // SAFETY: the caller is the only consumer.
                let (waiting, absorbed) = unsafe { ring.clear_counted() };
                self.frame_cleared(waiting + absorbed);
                self.absorbed_loss(absorbed);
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
                let (waiting, absorbed) = unsafe { ring.clear_counted() };
                if want.is_some() {
                    // A new set-up waits for the safe state: what is cleared now is discarded at
                    // the host's command too, and counts when its frame is written; a ring
                    // overflow in it is still a loss (byte 30 bit [0], rx_lost).
                    self.absorbed_loss(absorbed);
                    self.frame_cleared(waiting + absorbed);
                } else {
                    // A stop of DDC0 (a stop, a refusal, DDC0 off; B6.7) is no loss: the samples
                    // the ring held or took in until the reader stopped, and those its overflow
                    // dropped, are discarded without a skip, without byte 30 bit [0] and without
                    // rx_lost (B11.7, Table M-6 rx_lost; spec d8a4468e). So the drops seen up to
                    // now are this stop's, and nothing waits to be counted into a frame's skip.
                    self.dropped_seen = ring.dropped();
                    self.discarded = 0;
                }
            }
            Step::Stream => {
                // The frame in force is the set-up wanted, but the reader may be off: after a
                // stop, a standby or a refusal DDC0 resumes without a new frame (B5.4; T-B5-17).
                if self.pause_wanted {
                    // The keyed pause (0142): the DRDY reader stops at its first pass, so its
                    // service takes no CPU from the keyed DUC I&Q and the ring cannot overflow in
                    // it; what the ring held, and an overflow absorbed as a loss, go to the pause's
                    // count, the time it is off is counted at its end ([`Ddc0::pause_ended`]).
                    if board.reader_on() {
                        board.reader_stop();
                    }
                    if self.pause_stop_us.is_none() {
                        self.pause_stop_us = Some(self.now_us);
                    }
                    // SAFETY: the caller is the only consumer.
                    let (waiting, absorbed) = unsafe { ring.clear_counted() };
                    self.frame_cleared(waiting + absorbed);
                    self.absorbed_loss(absorbed);
                    self.paused = true;
                    let dropped = ring.dropped();
                    if dropped != self.dropped_seen {
                        self.dropped_seen = dropped;
                        lost = true;
                    }
                    self.overrun |= lost;
                    return lost;
                }
                if !board.reader_on()
                    && let Some(i) = self.written.and_then(|w| cal.rate_index(w.ksps))
                {
                    // Only when the reader starts: a frame with no P-RX-2 rate keeps it off,
                    // and would else skip a number every pass (fw-m2 N4; a lax test board).
                    // What the ring still holds was read before the reader stopped (a key
                    // frame's write, keyseq; the reader off for a set-up that went back): it
                    // is discarded with the partial packet and counted into the skip, as on
                    // the Idle path, so no packet holds samples from both sides of the pause
                    // (B11.7; fw-m2's check of K1).
                    // SAFETY: the caller is the only consumer.
                    let (waiting, absorbed) = unsafe { ring.clear_counted() };
                    self.frame_cleared(waiting + absorbed);
                    // A ring overflow this clear absorbs happened while the reader ran, so it is
                    // never the key or unkey sequence's planned discard: byte 30 bit [0] (the
                    // drop count) and rx_lost, as at every other clear. The sequence's own
                    // discard is the pause with the reader stopped: the skip of at least one
                    // number below, without bit [0] (B11.7, spec b7d6d47; 7421728).
                    self.absorbed_loss(absorbed);
                    // The pause's end skips once, its off time included; any other stop of the
                    // reader skips as before.
                    if self.paused {
                        self.pause_ended();
                    } else {
                        self.reader_was_off(fresh);
                    }
                    board.reader_start(samples_per_drdy(i));
                }
                if self.paused {
                    self.pause_ended();
                }
                // The samples in order, with each loss where it fell (B11.7), at most what fills
                // `max_packets` packets with the partial one.
                let max = max_packets.saturating_mul(SAMPLES).saturating_sub(self.packer.n).saturating_mul(SAMPLE_BYTES);
                // SAFETY: as above.
                unsafe {
                    ring.take_with_gaps_max(max, |piece| match piece {
                        Piece::Bytes(s) => self.samples(cal, s, |p| {
                            if !send(p) {
                                lost = true;
                                unsent += 1;
                            }
                        }),
                        // Reported once, by the drop count below, at the first pass after the
                        // drop (byte 30 bit [0]); here the stream skips it (B11.7).
                        Piece::Lost(n) => self.samples_lost(n),
                    })
                };
            }
        }
        self.lost_packets = self.lost_packets.saturating_add(unsent);
        let dropped = ring.dropped();
        if dropped != self.dropped_seen {
            self.dropped_seen = dropped;
            lost = true;
        }
        self.overrun |= lost;
        lost
    }

    /// A full packet waits: the ring and the partial packet hold at least one packet's samples
    /// (the net loop then makes another pass at once instead of sleeping, so the cap of
    /// [`Ddc0::pass_max`] holds the SPI back, not the stream).
    pub fn backlog<const N: usize>(&self, ring: &Ring<N>) -> bool {
        self.packer.n + ring.len() / SAMPLE_BYTES >= SAMPLES
    }

    /// While DDC0 runs keyed beside a DUC stream at or below ddc0_keyed_max and 0145 (c)'s slot is
    /// withheld (B10.7 "DDC0 beside a DUC stream" item 1; the FIFO under its 5 ms margin), no pass
    /// takes from the ring: the safety tick calls this instead. Once the ring is within a packet
    /// of full, its oldest whole packets are dropped, with the partial packet before them, so the
    /// ring keeps its newest samples and never overflows. Each is an unintended loss as it
    /// happens: rx_lost, the port 1035 number by the packets they would have filled
    /// ([`Ddc0::samples_lost`]), and byte 30 bit [0] of the next status packet; losses the ring
    /// already held among them count with them. Before this the ring overflowed unread for the
    /// whole wait, marked nowhere until the unkey, and its stale samples went out first after it
    /// (emu's proving job on 3683aa56, T-B10-58: 1.28 s, bit 0 in 0 of 834 status packets).
    /// Returns whether a loss was counted.
    ///
    /// # Safety
    /// As for [`Ddc0::pass`]: the caller is the ring's only consumer.
    pub unsafe fn wait_drop<const N: usize>(&mut self, ring: &Ring<N>) -> bool {
        let cap = N / SAMPLE_BYTES;
        let waiting = ring.len() / SAMPLE_BYTES;
        let overflowed = ring.dropped() != self.dropped_seen;
        if waiting + SAMPLES < cap && !overflowed {
            return false;
        }
        // Whole packets from the oldest, enough to leave a packet's room.
        let drop = ((waiting + SAMPLES).saturating_sub(cap)).div_ceil(SAMPLES).max(1) * SAMPLES;
        // The partial packet goes with them, and what an earlier drop left past its last packet.
        let mut lost = self.wait_lost + self.packer.n;
        self.packer.reset();
        // SAFETY: as for this function.
        unsafe {
            ring.take_with_gaps_max(drop * SAMPLE_BYTES, |piece| match piece {
                Piece::Bytes(b) => lost += b.len() / SAMPLE_BYTES,
                Piece::Lost(n) => lost += n as usize,
            })
        };
        self.dropped_seen = ring.dropped();
        // Whole packets now; the rest waits for more or for the next pass (wait_lost).
        let packets = lost / SAMPLES;
        self.seq = self.seq.wrapping_add(packets as u32);
        self.lost_packets = self.lost_packets.saturating_add(packets as u64);
        self.wait_lost = lost % SAMPLES;
        self.overrun = true;
        true
    }

    /// The packet the last samples of a wait fall in ([`Ddc0::wait_drop`]), at the first pass
    /// after it: dropped and counted, as any loss's (B11.7).
    fn wait_ended(&mut self) {
        if self.wait_lost > 0 {
            self.wait_lost = 0;
            self.seq = self.seq.wrapping_add(1);
            self.lost_packets = self.lost_packets.saturating_add(1);
            self.packer.reset();
        }
    }

    /// Byte 30 bit [0] of the next status packet (B11.7): DDC0 data lost since the last one,
    /// taken (cleared) by that packet. A session end clears it ([`Ddc0::session_event`]).
    pub fn take_overrun(&mut self) -> bool {
        core::mem::take(&mut self.overrun)
    }
}

/// The DRDY period at its nominal rate, ~48 kHz at every DDC0 rate ([HIS] HIS 80: MEDIUM, the
/// absolute rate not measured; radio check F4-Q6), in nanoseconds. The late limit and the loss
/// estimate use it; the measured period replaces it when T-B6-28 or the first permit build
/// gives one (fw-m2 N2).
pub const DRDY_PERIOD_NS: u32 = 1_000_000_000 / DRDY_HZ;

/// The shortest DRDY period assumed, ns: at the upper DRDY rate ([`drdy_hz_max`]).
pub const fn drdy_period_min_ns() -> u32 {
    1_000_000_000 / drdy_hz_max()
}

/// The longest DRDY period assumed, ns: at the nominal rate less [`DRDY_TOLERANCE_PCT`].
pub const fn drdy_period_max_ns() -> u32 {
    1_000_000_000 / (DRDY_HZ - DRDY_HZ * DRDY_TOLERANCE_PCT / 100)
}

/// Services in one measure of the DRDY period ([`DrdyWatch::period_ns`]): about 21 ms at 48 kHz.
/// The measure is the time over the services, so its error is the latency spread over this
/// count (21 µs / 1024, 21 ns).
pub const DRDY_PERIOD_BLOCK: u32 = 1024;

/// Services after which [`DrdyWatch`] moves its grid up by the least lag among them: the grid
/// follows a DRDY slower than its period estimate (the estimate's error, 21 ns a period, adds up
/// to 1.3 µs in this many services). Fewer services raise the grid by more than the lowest
/// latency (the least of fewer lags), and a fold then hides under it: 64 was the best of 16, 32,
/// 64 and 128 in fw-m4's model of this watch (periods ±10 %, latency spread up to a period
/// less 2 µs, a fold every 23 periods).
pub const DRDY_GRID_WINDOW: u32 = 64;

/// A service this long after the one before it is judged by the time alone, not by the grid:
/// the grid counts in nanoseconds modulo 2^32, which hold 2.1 s either way of the due time. The
/// reader cannot be held off this long while the watchdog runs (2 s), so in practice only a
/// paused clock reaches it.
pub const DRDY_GRID_LONG_GAP_US: u32 = 1_000_000;

/// Services after a grid start (a reader start, a long loss) that find the grid before a block
/// is taken (fw-m2 G1): a start's own service may come anywhere up to a period after its edge
/// (a masked span ends, the pending bit fires at once), and a grid set by it alone would take a
/// fold served at a lower latency right after it. Over this many services the grid comes down
/// to the lowest latency among them. 64 (1.3 ms) was the shortest of 8, 16, 32 and 64 that left
/// no fold taken in fw-m4's model of this watch (periods ±10 %, latency spreads up to a period
/// less 3 µs, a fold 3 to 5 µs after the next edge as the first block after each start). At a
/// reader start they are skipped like its first block (the stream has not begun). After a long
/// loss they are lost too, and the last of them counts them in one loss: the span since the
/// regrid service over the measured period, rounded up, or the grid's edges over them if more,
/// never fewer than spec d0d7f63's estimate, so a fold among them is counted, and a second long
/// loss among them counts that span instead (fw-m2 W1). rx_late counts such a fold when the
/// grid saw it, or the span holds two blocks more than the services; a fold the grid hid, in a
/// span that rounds to exactly 65, is in the count but not in rx_late (fw-m2 N2).
pub const DRDY_GRID_WARM: u32 = 64;

/// A late service of this many edges or more starts the grid again (with the warm-up): carried
/// over more edges, the grid's phase holds the period measure's error times the edges (21 ns a
/// period, 1.3 µs over 64), and a fold could hide under it. Fewer edges keep the phase.
pub const DRDY_REGRID_EDGES: u32 = 64;

/// Spec d0d7f63's estimate of the blocks lost over `dt_us` since the last read: the time over the
/// nominal period, rounded up, at least two (the missed one and the one read now). A late
/// service never counts fewer (fw-m2 Q1); saturated past ~89 s.
pub const fn blocks_by_time(dt_us: u32) -> u32 {
    let n = dt_us.saturating_mul(DRDY_HZ / 1000).saturating_add(999) / 1000;
    if n < 2 { 2 } else { n }
}

/// The blocks a late service counts over `dt_us` since the last read, by the time: the larger
/// of [`blocks_by_time`] and the time over the measured `period_ns`, rounded up (fw-m2 C1). A
/// DRDY up to 10 % faster than nominal would make d0d7f63's estimate short, and the grid's edges
/// can be one short in its blind zone; the measured period covers both while the latency spread
/// stays under a period. One divide, on late services only. The integer period (20 833 ns
/// nominal) can make an exact multiple one over (1 000 µs: 48.0008 periods, 49).
pub const fn blocks_in(dt_us: u32, period_ns: u32) -> u32 {
    let by_period = dt_us.saturating_mul(1_000).saturating_add(period_ns - 1) / period_ns;
    let by_time = blocks_by_time(dt_us);
    if by_period > by_time { by_period } else { by_time }
}

/// The handler's entry path, ns: the exception entry, embassy's EXTI handler and this handler up
/// to its time read. An edge in it is not seen (DrdyWatch, "what it cannot see"). Assumed
/// until the first permit build measures it: 87 instructions and the 12-cycle entry in d8b2f186's
/// emulator image (unicorn, one instruction a cycle at 64 MHz), 1.6 µs, rounded up.
pub const DRDY_ENTRY_PATH_NS: u32 = 2_000;

/// The DRDY service latency's spread, edge to `on_drdy`, worst case under load, ns: not measured
/// yet. To be measured at the first permit build (`drdy_gap_max_us` less the period bounds it),
/// with the handler's time ([`DRDY_HANDLER_MEASURED_NS`]). Below [`drdy_latency_spread_max_ns`]
/// no on-time service shows as late; a larger spread drops good blocks, with bit [0] (fw-m2 P2).
pub const DRDY_LATENCY_SPREAD_MEASURED_NS: Option<u32> = None;

/// The spread [`DrdyWatch`] takes without a false late service: the shortest period less the
/// entry path and the 1 µs tick of the time base.
pub const fn drdy_latency_spread_max_ns() -> u32 {
    drdy_period_min_ns() - DRDY_ENTRY_PATH_NS - 1_000
}

/// The most late services within `ms`: a late service comes a whole period after it was due,
/// and the next is due after it, so two late services are more than the shortest period apart.
pub const fn late_services_in_ms(ms: u64) -> usize {
    (ms * 1_000_000 / drdy_period_min_ns() as u64) as usize + 1
}

/// The DRDY interrupt's own count of late services ([HIS] HIS 80, F4-Q6). Whether the FPGA holds
/// more than one block, or flags a block not read, is not known: a read after the next DRDY edge
/// may return the newest block, an older one or a torn mix, and no flag is assumed. So a service
/// that comes after the next edge was due is late, and the block read then is not taken; the
/// missed edges and this one are lost: the grid's count, never fewer than spec d0d7f63's estimate
/// from the time ([`blocks_by_time`]; B11.7). The caller records the loss ([`Ring::push_lost`]): the packet it falls in is dropped,
/// the numbers skipped, byte 30 bit [0] set (B11.7). The count of late services is Table M-6
/// `rx_late` (decision 0130).
///
/// Late is judged against the DRDY edges, not against the service before (emu's trial of
/// be54bf20, 12 Dec): the service latency (edge to `on_drdy`) varies with what holds the
/// interrupt off, by up to about a period on the emulator (`drdy_gap_max_us` 42 µs at 192 kS/s),
/// so two services one edge apart can be 42 µs or 0 µs apart with no edge missed. The watch
/// keeps a grid: the time the next service is due at the earliest, an edge plus the lowest
/// latency seen. At each service the lag behind the grid gives the edges since the last service,
/// 1 + lag / period: one is on time, more is a late service with that many blocks lost. The grid
/// moves down to any service earlier than it (a lower latency, or a DRDY faster than the
/// estimate), and up by the least lag of every [`DRDY_GRID_WINDOW`] services (a DRDY slower than
/// the estimate). Its period is measured over every [`DRDY_PERIOD_BLOCK`] services
/// (each counted as one period: `measure_period`) and kept over restarts (the DRDY rate is the
/// same at every DDC0 rate, HIS 80); until the first measure it is the nominal period. The grid
/// starts at a reader start and after a loss of [`DRDY_REGRID_EDGES`] edges or more, then takes
/// no block for [`DRDY_GRID_WARM`] services while it finds the lowest latency (fw-m2 G1); a
/// shorter loss keeps its phase.
///
/// What it cannot see: an edge that comes after the interrupt took the service but before its
/// time read, the handler's entry path ([`DRDY_ENTRY_PATH_NS`]) plus the 1 µs tick, and a fold
/// served at a latency under the grid's (the lowest of the services since the grid started, at
/// least the warm-up's). A latency spread under [`drdy_latency_spread_max_ns`] is seen without a
/// loss; a spread of a period or more is a late service, since the next edge came before the
/// read. Before the first measure of the period, a DRDY near the slow end of the tolerance with
/// a large latency spread may also show as late services (the first 21 ms after power-on).
///
/// Edges are not counted, in hardware or here ([HIS] HIS 80 and HIS 90, F4-Q7): no timer input
/// takes PE10 and EXTI10 starts no DMA. The one hardware path, COMP2 (PE10 is COMP2_INM1) into
/// TIM2, needs a fixed level on PE11, PB0 or PB2, which is not known (a radio check). It would
/// also take EXTI10's edges away, since PE10 in analog mode shows none. While interrupts are
/// masked (a flash erase), EXTI10 keeps one pending bit, not a count. So a masked span shows
/// here as one late service, and its blocks are estimated from the grid. Times are microseconds
/// of the 1 MHz time base, modulo 2^32, kept in nanoseconds modulo 2^32 for the grid; u32
/// arithmetic only (no library divide in the handler).
///
/// It also keeps the longest time between two services of one run ([`DrdyWatch::gap_max_us`],
/// `GET_STATS` `drdy_gap_max_us`; openg7250's go, 11 Dec). That time less the DRDY period is the
/// most one service came after its due time, whatever held it off: interrupts masked, an
/// interrupt of the same or higher priority, a flash operation, or the handler of the service
/// before it. On the emulator, whose DRDY period is fixed, it is exact to the 1 µs tick; on the
/// radio it bounds the latency spread at the first permit build.
pub struct DrdyWatch {
    last_us: core::sync::atomic::AtomicU32,
    running: core::sync::atomic::AtomicBool,
    late: core::sync::atomic::AtomicU32,
    gap_max_us: core::sync::atomic::AtomicU32,
    /// When the next service is due at the earliest, ns modulo 2^32.
    due_ns: core::sync::atomic::AtomicU32,
    /// The DRDY period, ns: nominal until measured.
    period_ns: core::sync::atomic::AtomicU32,
    measured: core::sync::atomic::AtomicBool,
    /// The measure under way: its first service's time, µs, and the services since.
    block_us: core::sync::atomic::AtomicU32,
    block_n: core::sync::atomic::AtomicU32,
    /// The window under way: the least lag in it, ns, and its services.
    window_min_ns: core::sync::atomic::AtomicU32,
    window_n: core::sync::atomic::AtomicU32,
    /// Services of the warm-up still to come.
    warm: core::sync::atomic::AtomicU32,
    /// The warm-up under way follows a long loss: its regrid service's time, µs, and the grid's
    /// edges over its services so far.
    owed: core::sync::atomic::AtomicBool,
    owe_us: core::sync::atomic::AtomicU32,
    owe_edges: core::sync::atomic::AtomicU32,
    /// The ns of the shed periods not yet added to `last_us` ([`DrdyWatch::shed`]), under 1000.
    shed_ns: core::sync::atomic::AtomicU32,
}

/// What the DRDY interrupt does with the block it read ([`DrdyWatch::on_drdy`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Service {
    /// On time: push it.
    Take,
    /// The first block after a start, or one of the warm-up after it or after a long loss
    /// ([`DRDY_GRID_WARM`]): not pushed; not a loss at a start; after a long one, counted by the
    /// warm-up's last service, a `Lost`.
    Skip,
    /// A late service: not pushed; this many blocks (the missed ones and this one) are lost
    /// ([`Ring::push_lost`]).
    Lost(u32),
}

impl Default for DrdyWatch {
    fn default() -> Self {
        Self::new()
    }
}

impl DrdyWatch {
    pub const fn new() -> Self {
        use core::sync::atomic::AtomicU32;
        DrdyWatch {
            last_us: AtomicU32::new(0),
            running: core::sync::atomic::AtomicBool::new(false),
            late: AtomicU32::new(0),
            gap_max_us: AtomicU32::new(0),
            due_ns: AtomicU32::new(0),
            period_ns: AtomicU32::new(DRDY_PERIOD_NS),
            measured: core::sync::atomic::AtomicBool::new(false),
            block_us: AtomicU32::new(0),
            block_n: AtomicU32::new(0),
            window_min_ns: AtomicU32::new(u32::MAX),
            window_n: AtomicU32::new(0),
            warm: AtomicU32::new(0),
            owed: core::sync::atomic::AtomicBool::new(false),
            owe_us: AtomicU32::new(0),
            owe_edges: AtomicU32::new(0),
            shed_ns: AtomicU32::new(0),
        }
    }

    /// A DRDY edge DL1 shed (board rx.rs, the shed path: the edge's pending bit cleared, no
    /// service). Returns the blocks to count lost now (the caller pushes them into the ring's
    /// loss: rx_lost and byte 30 bit [0] at once), so a shed block is counted at its shed, also
    /// when no service ever follows (a stopped cycle counter, a long storm). The grid moves on one
    /// period as if the edge were served on time (due, the last service's time in step with it,
    /// the period measure begun again), so the next service is on time (Take) and counts none of
    /// the shed blocks again, is neither late nor early, and gap_max_us does not grow by the shed
    /// span. A shed is one of the warm-up's edges as a service is: inside the start's warm-up it
    /// counts nothing (the stream has not begun); a post-loss warm-up that ends on a shed counts
    /// its edges, this one with them, as its last service would. Before the start's first
    /// service, nothing. Written only by the DRDY interrupt, like every other field (one
    /// producer).
    pub fn shed(&self) -> u32 {
        use core::sync::atomic::Ordering::Relaxed;
        if !self.running.load(Relaxed) {
            return 0;
        }
        let period = self.period_ns.load(Relaxed);
        self.due_ns.store(self.due_ns.load(Relaxed).wrapping_add(period), Relaxed);
        // The last service's time one period on, in us, the ns below 1 us carried (period under
        // 2^31 ns, the carry under 1000: no overflow).
        let ns = self.shed_ns.load(Relaxed).wrapping_add(period);
        let last = self.last_us.load(Relaxed).wrapping_add(ns / 1_000);
        self.last_us.store(last, Relaxed);
        self.shed_ns.store(ns % 1_000, Relaxed);
        // The period measure begins again from here, as at a service that missed an edge: a shed
        // cannot tell an edge the vector never saw before it, which would stretch the measure.
        self.block_us.store(last, Relaxed);
        self.block_n.store(0, Relaxed);
        let warm = self.warm.load(Relaxed);
        if warm == 0 {
            return 1;
        }
        self.warm.store(warm - 1, Relaxed);
        let owe_edges = self.owe_edges.load(Relaxed).wrapping_add(1);
        self.owe_edges.store(owe_edges, Relaxed);
        if warm != 1 || !self.owed.load(Relaxed) {
            return 0;
        }
        self.owed.store(false, Relaxed);
        owe_edges
    }

    /// The reader starts: the next DRDY has no service before it to be late against.
    ///
    /// A reader stop inside a post-loss warm-up drops the warm-up's count: its blocks, up to 63,
    /// go uncounted in rx_lost (fw-m2 N1). They fall in the pause the stop begins, which the
    /// DDC0 path discards anyway: at a stop of DDC0 without a loss (spec d8a4468e), around a
    /// frame write in the planned skip of at least one number. The long loss before them was
    /// counted, with byte 30 bit [0]; only the count of the blocks after it is short.
    pub fn restart(&self) {
        self.running.store(false, core::sync::atomic::Ordering::Relaxed);
    }

    /// The grid starts again at a service at `now_us` (`now_ns`): due one period on, the window
    /// and the period measure begun again (fw-m2 N1), and the next [`DRDY_GRID_WARM`] services
    /// find the grid without a block taken.
    /// `owed`: after a long loss, the warm-up's blocks are lost too, and counted at its end.
    fn regrid(&self, now_us: u32, now_ns: u32, period: u32, owed: bool) {
        use core::sync::atomic::Ordering::Relaxed;
        self.due_ns.store(now_ns.wrapping_add(period), Relaxed);
        self.window_min_ns.store(u32::MAX, Relaxed);
        self.window_n.store(0, Relaxed);
        self.block_us.store(now_us, Relaxed);
        self.block_n.store(0, Relaxed);
        self.warm.store(DRDY_GRID_WARM, Relaxed);
        self.owed.store(owed, Relaxed);
        self.owe_us.store(now_us, Relaxed);
        self.owe_edges.store(0, Relaxed);
    }

    /// The blocks since the regrid service of a post-loss warm-up, up to a service at `now_us`:
    /// the span over the measured period, rounded up, never fewer than spec d0d7f63's estimate
    /// (no block was read in it). While the latency spread stays under a period it is the edges
    /// in the span or one more (fw-m2 W1).
    fn span_blocks(&self, now_us: u32, period: u32) -> u32 {
        blocks_in(now_us.wrapping_sub(self.owe_us.load(core::sync::atomic::Ordering::Relaxed)), period)
    }

    /// A long loss at `now_us` of `blocks` (to this service): the grid starts again, with a
    /// warm-up whose blocks count at its end. Inside a post-loss warm-up the span since its
    /// regrid service counts instead, so no block is counted twice or left out (fw-m2 W1).
    fn long_loss(&self, now_us: u32, now_ns: u32, period: u32, blocks: u32) -> Service {
        use core::sync::atomic::Ordering::Relaxed;
        let in_warm_up = self.owed.load(Relaxed) && self.warm.load(Relaxed) != 0;
        let n = if in_warm_up { blocks.max(self.span_blocks(now_us, period)) } else { blocks };
        self.regrid(now_us, now_ns, period, true);
        self.late.fetch_add(1, Relaxed);
        Service::Lost(n)
    }

    /// A DRDY service at `now_us`: what the caller does with the block it reads. The interrupt
    /// is the only writer: loads and stores, no read-modify-write loop.
    pub fn on_drdy(&self, now_us: u32) -> Service {
        use core::sync::atomic::Ordering::Relaxed;
        let last = self.last_us.swap(now_us, Relaxed);
        let now_ns = now_us.wrapping_mul(1_000);
        let period = self.period_ns.load(Relaxed);
        if !self.running.swap(true, Relaxed) {
            // The first block after a start is not taken: the FPGA may hold one from before the
            // frame was written (HIS 80 F4-Q6, from the start side; fw-m2 N3). Neither are the
            // warm-up's. The stream has not begun, so nothing is lost.
            self.regrid(now_us, now_ns, period, false);
            return Service::Skip;
        }
        let dt_us = now_us.wrapping_sub(last);
        if dt_us > self.gap_max_us.load(Relaxed) {
            self.gap_max_us.store(dt_us, Relaxed);
        }
        if dt_us >= DRDY_GRID_LONG_GAP_US {
            // By the time alone.
            return self.long_loss(now_us, now_ns, period, blocks_in(dt_us, period));
        }
        let mut due = self.due_ns.load(Relaxed);
        let mut lag = now_ns.wrapping_sub(due) as i32;
        if lag < 0 {
            // Earlier than the grid: it moves down to this service.
            due = now_ns;
            lag = 0;
        }
        // Wrapping operations where nothing can overflow (lag < 2^31, the period at least
        // 18 939 ns, the window under 64): no overflow-check branches in the handler.
        let lag = lag as u32;
        let missed = lag / period;
        let edges = missed.wrapping_add(1);
        if edges >= DRDY_REGRID_EDGES {
            // The phase carried this far holds the period's error times the edges: the grid
            // starts again.
            return self.long_loss(now_us, now_ns, period, edges.max(blocks_in(dt_us, period)));
        }
        due = due.wrapping_add(edges.wrapping_mul(period));
        // The lag behind this service's own edge, for the window.
        let rest = lag.wrapping_sub(missed.wrapping_mul(period));
        let min = self.window_min_ns.load(Relaxed).min(rest);
        let n = self.window_n.load(Relaxed).wrapping_add(1);
        if n >= DRDY_GRID_WINDOW {
            due = due.wrapping_add(min);
            self.window_min_ns.store(u32::MAX, Relaxed);
            self.window_n.store(0, Relaxed);
        } else {
            self.window_min_ns.store(min, Relaxed);
            self.window_n.store(n, Relaxed);
        }
        self.due_ns.store(due, Relaxed);
        // The period measure (see `measure_period`): before the first, a service of one edge
        // missed counts too, as one period.
        if edges == 1 || (edges == 2 && !self.measured.load(Relaxed)) {
            self.measure_period(now_us);
        } else {
            self.block_us.store(now_us, Relaxed);
            self.block_n.store(0, Relaxed);
        }
        let warm = self.warm.load(Relaxed);
        if warm != 0 {
            self.warm.store(warm - 1, Relaxed);
            let owe_edges = self.owe_edges.load(Relaxed).wrapping_add(edges);
            self.owe_edges.store(owe_edges, Relaxed);
            if warm != 1 || !self.owed.load(Relaxed) {
                return Service::Skip;
            }
            // The last service of a post-loss warm-up: its blocks and this one, by the span,
            // or by the grid's edges if more; late when the grid saw an edge missed in it, or
            // the span holds two blocks more than its services (fw-m2 W1).
            self.owed.store(false, Relaxed);
            let span = self.span_blocks(now_us, period);
            if owe_edges > DRDY_GRID_WARM || span > DRDY_GRID_WARM + 1 {
                self.late.fetch_add(1, Relaxed);
            }
            return Service::Lost(span.max(owe_edges));
        }
        if edges == 1 {
            return Service::Take;
        }
        self.late.fetch_add(1, Relaxed);
        // Never fewer than the time's count (fw-m2 Q1, C1).
        Service::Lost(edges.max(blocks_in(dt_us, period)))
    }

    /// One more service in the period measure under way, at `now_us`: at
    /// [`DRDY_PERIOD_BLOCK`] services the period becomes their time over their count, within
    /// the tolerance. Each service counts as one period, whatever the grid made of it, so the
    /// grid's errors never feed back into the measure. The first measure counts the services of
    /// one edge missed too: a DRDY slower than the nominal period shows as such late services
    /// until it is measured (a real fold in it makes the measure 0.1 % long, the side the grid
    /// follows at every service). After it, a measure is 1024 on-time services in a row, and any
    /// late service starts it again: a service the grid judged wrong can stop a measure but not
    /// bend it (in fw-m4's model of this watch, counting a late service as two periods drove the
    /// period to its lower bound once the latency spread neared a period).
    fn measure_period(&self, now_us: u32) {
        use core::sync::atomic::Ordering::Relaxed;
        let n = self.block_n.load(Relaxed).wrapping_add(1);
        if n < DRDY_PERIOD_BLOCK {
            self.block_n.store(n, Relaxed);
            return;
        }
        // At most 1024 services of up to two periods each: no overflow in nanoseconds (once per
        // 1024 services, so the saturating multiply stays).
        let span_ns = now_us.wrapping_sub(self.block_us.load(Relaxed)).saturating_mul(1_000);
        let p = (span_ns / n).clamp(drdy_period_min_ns(), drdy_period_max_ns());
        self.period_ns.store(p, Relaxed);
        self.measured.store(true, Relaxed);
        self.block_us.store(now_us, Relaxed);
        self.block_n.store(0, Relaxed);
    }

    /// Late services seen since power-on.
    pub fn late_services(&self) -> u32 {
        self.late.load(core::sync::atomic::Ordering::Relaxed)
    }

    /// The longest time between two services of one run since power-on, µs; 0 before the
    /// second service. A start's first service has no service before it in its run, so the
    /// reader's pause is never counted.
    pub fn gap_max_us(&self) -> u32 {
        self.gap_max_us.load(core::sync::atomic::Ordering::Relaxed)
    }

    /// The DRDY period the grid uses, ns: the nominal period until the first measure.
    pub fn period_ns(&self) -> u32 {
        self.period_ns.load(core::sync::atomic::Ordering::Relaxed)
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
    /// Where samples were lost, in order (B11.7 "RX samples lost before packing"): a queue of
    /// [`GAPS`] entries, written by the producer, emptied by the consumer. An entry is the head
    /// position (mod 2N) at which DRDYs were dropped and the samples they held. A drop happens
    /// only on a full ring, and a full ring's head does not move until the consumer takes, so
    /// every drop of one episode has the same position and adds to one entry; a new episode
    /// needs a take in between. The consumer handles an entry once its take has passed it.
    gap_pos: [core::sync::atomic::AtomicUsize; GAPS],
    gap_samples: [core::sync::atomic::AtomicU32; GAPS],
    /// Entries written and entries handled, free-running (`GAPS` divides 2^32).
    gap_head: core::sync::atomic::AtomicU32,
    gap_tail: core::sync::atomic::AtomicU32,
    /// The queue was full at a drop (see [`GAPS`]): the next take drops everything up to the
    /// head and reports it, with the samples counted here, as one loss.
    gap_full: core::sync::atomic::AtomicBool,
    gap_full_samples: core::sync::atomic::AtomicU32,
}

/// Loss entries the ring keeps between two takes. Two kinds of loss make entries, each at the
/// head where it fell, a loss at the same head as the newest entry joining it:
/// - a DRDY the full ring drops: at most three wait at once (one the take ends at, one that
///   began during it, one after it), since after such a drop no DRDY of the same size fits until
///   a take;
/// - a late DRDY service or a block not read ([`Ring::push_lost`], [`DrdyWatch`]): the ring need
///   not be full, so the next DRDY's push moves the head and the next loss is a new entry. Two
///   late services are more than the shortest DRDY period ([`drdy_period_min_ns`]) apart, so at most
///   [`late_services_in_ms`]`(TICK_MS * RING_TICKS)` fall between two takes the ring bridges.
///
/// `GAPS` holds both, rounded up to a power of two. More (a take later than the ring bridges, or
/// a DRDY of another size refused while there is room) and the entry is not kept: the next take
/// drops everything up to the head and reports one loss of all of it (the safe answer: no packet
/// mixes samples across a loss whose place is not known).
pub const GAPS: usize = (late_services_in_ms(TICK_MS * RING_TICKS) + 3).next_power_of_two();
const _: () = assert!(GAPS.is_power_of_two());

/// What [`Ring::take_with_gaps`] hands over, in stream order.
#[derive(Debug, PartialEq, Eq)]
pub enum Piece<'a> {
    /// Ring bytes, whole samples.
    Bytes(&'a [u8]),
    /// Samples lost here, before the next bytes (dropped DRDYs; B11.7).
    Lost(u32),
}

// SAFETY: one producer and one consumer, each through its `unsafe` methods (see there); the
// counters are atomics, and each side touches only the bytes the counters give it.
unsafe impl<const N: usize> Sync for Ring<N> {}

impl<const N: usize> Default for Ring<N> {
    fn default() -> Self {
        Self::new()
    }
}

/// `x` modulo `m` for `x` below `2 m`: the ring's counters (below its SPAN) and their sums
/// with at most one SPAN or one N, as `%` gives them (host-tested against `%`).
#[inline(always)]
const fn below(x: usize, m: usize) -> usize {
    if x >= m { x - m } else { x }
}

impl<const N: usize> Ring<N> {
    const WHOLE: () = assert!(N > 0 && N.is_multiple_of(SAMPLE_BYTES) && N <= usize::MAX / 4);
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
        Ring {
            buf: core::cell::UnsafeCell::new([0; N]),
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            dropped: AtomicU32::new(0),
            gap_pos: [const { AtomicUsize::new(0) }; GAPS],
            gap_samples: [const { AtomicU32::new(0) }; GAPS],
            gap_head: AtomicU32::new(0),
            gap_tail: AtomicU32::new(0),
            gap_full: core::sync::atomic::AtomicBool::new(false),
            gap_full_samples: AtomicU32::new(0),
        }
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
        if !data.len().is_multiple_of(SAMPLE_BYTES) || data.len() > N - used {
            self.dropped.fetch_add(1, Relaxed);
            // A part of a sample counts as a lost sample.
            self.note_loss(head, data.len().div_ceil(SAMPLE_BYTES) as u32);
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

    /// [`Ring::push`] without the copy: `len` bytes written in place by `fill`, which gets the free
    /// space at the head as two parts (the second empty unless it wraps) and must fill both, in
    /// order (the DRDY service reads the FPGA bus straight into them; emu's DRDY diagnostic on
    /// 3e99a61f: memcpy about 10 % of the CPU at 192 kS/s). False, `fill` not called and the drop
    /// counted as by `push`, when `len` is not whole samples or does not fit.
    ///
    /// # Safety
    /// As [`Ring::push`]: the only producer, never concurrently with another push.
    pub unsafe fn push_with(&self, len: usize, fill: impl FnOnce(&mut [u8], &mut [u8])) -> bool {
        use core::sync::atomic::Ordering::{Acquire, Relaxed, Release};
        let head = self.head.load(Relaxed);
        // The counters stay below SPAN, so each wrap is one conditional subtraction, not a
        // division by 12288 (0149 (a1), lever (iii): the DRDY service's ring write).
        let used = below(head + Self::SPAN - self.tail.load(Acquire), Self::SPAN);
        if !len.is_multiple_of(SAMPLE_BYTES) || len > N - used {
            self.dropped.fetch_add(1, Relaxed);
            self.note_loss(head, len.div_ceil(SAMPLE_BYTES) as u32);
            return false;
        }
        let at = below(head, N);
        let first = len.min(N - at);
        // SAFETY: [head, head + len) is free: the consumer reads only [tail, head).
        let buf = unsafe { &mut *self.buf.get() };
        let (low, high) = buf.split_at_mut(at);
        fill(&mut high[..first], &mut low[..len - first]);
        self.head.store(below(head + len, Self::SPAN), Release);
        true
    }

    /// Samples lost before the next push, by the producer's own count (a late DRDY service,
    /// [`DrdyWatch`]; a block not read): a loss at the head as for a dropped DRDY, counted in
    /// `dropped`, so the stream drops the packet it falls in, skips its numbers and reports
    /// byte 30 bit [0] (B11.7).
    ///
    /// # Safety
    /// As for `push`: the producer only.
    pub unsafe fn push_lost(&self, samples: u32) {
        use core::sync::atomic::Ordering::Relaxed;
        if samples == 0 {
            return;
        }
        self.dropped.fetch_add(1, Relaxed);
        self.note_loss(self.head.load(Relaxed), samples);
    }

    /// The producer's record of a drop at `head`: added to the newest waiting entry when it is at
    /// the same position (the same episode), else a new entry; with the queue full (see
    /// [`GAPS`]), counted for the next take, which then drops everything up to the head.
    fn note_loss(&self, head: usize, samples: u32) {
        use core::sync::atomic::Ordering::{Acquire, Relaxed, Release};
        let gh = self.gap_head.load(Relaxed);
        let waiting = gh.wrapping_sub(self.gap_tail.load(Acquire)) as usize;
        let newest = gh.wrapping_sub(1) as usize % GAPS;
        if waiting > 0 && self.gap_pos[newest].load(Relaxed) == head {
            self.gap_samples[newest].fetch_add(samples, Relaxed);
            return;
        }
        if waiting == GAPS {
            self.gap_full_samples.fetch_add(samples, Relaxed);
            self.gap_full.store(true, Release);
            return;
        }
        let i = gh as usize % GAPS;
        self.gap_pos[i].store(head, Relaxed);
        self.gap_samples[i].store(samples, Relaxed);
        self.gap_head.store(gh.wrapping_add(1), Release);
    }

    /// Take everything that waits, in stream order, with the losses where they fell: bytes in
    /// whole samples (at most two pieces between losses, across the end of the buffer), and
    /// [`Piece::Lost`] at each position where DRDYs were dropped. A loss at the end of what is
    /// taken waits for the next take (its episode may still go on), and comes first there.
    ///
    /// # Safety
    /// As for `take`.
    pub unsafe fn take_with_gaps(&self, f: impl FnMut(Piece<'_>)) {
        // SAFETY: as for this function.
        unsafe { self.take_with_gaps_max(usize::MAX, f) }
    }

    /// [`Ring::take_with_gaps`], but at most `max` bytes (rounded down to whole samples) of what
    /// waits: the rest, and a loss at or after the end of what is taken, wait for the next take,
    /// in order. A loss whose place is not kept (the full queue, see [`GAPS`]) still drops
    /// everything up to the head, as in `take_with_gaps`.
    ///
    /// # Safety
    /// As for `take`.
    pub unsafe fn take_with_gaps_max(&self, max: usize, mut f: impl FnMut(Piece<'_>)) {
        use core::sync::atomic::Ordering::{Acquire, Relaxed, Release};
        let tail = self.tail.load(Relaxed);
        // The head, then the overflow flag. Flag clear: any overflow is after the swap, so at or
        // after this head, and nothing taken crosses it (fw-m2 D2). Flag set: the drop that set
        // it was before the swap, so the head read again after the Acquire swap is at or past
        // it, and everything up to there goes in the one loss (fw-m2 R1).
        let mut n = (self.head.load(Acquire) + Self::SPAN - tail) % Self::SPAN;
        // After head: every entry before the head read is visible (published before the push
        // that moved head past it), and its count is final (the head moved, the episode ended).
        let mut gh = self.gap_head.load(Acquire);
        let mut gt = self.gap_tail.load(Relaxed);
        #[cfg(test)]
        tests::hook(&tests::BEFORE);
        let full = self.gap_full.swap(false, Acquire);
        #[cfg(test)]
        tests::hook(&tests::AFTER);
        if full {
            n = (self.head.load(Acquire) + Self::SPAN - tail) % Self::SPAN;
            gh = self.gap_head.load(Acquire);
            // A loss whose place is not kept (see GAPS): everything up to the head goes, as one
            // loss with the losses among it and those not kept.
            let mut lost = n / SAMPLE_BYTES + self.gap_full_samples.swap(0, Relaxed) as usize;
            while gt != gh {
                lost += self.gap_samples[gt as usize % GAPS].load(Relaxed) as usize;
                gt = gt.wrapping_add(1);
            }
            self.tail.store((tail + n) % Self::SPAN, Release);
            self.gap_tail.store(gt, Release);
            f(Piece::Lost(lost.min(u32::MAX as usize) as u32));
            return;
        }
        // At most `max` bytes: what lies past them waits, as a loss at the end does.
        let n = n.min(max - max % SAMPLE_BYTES);
        // SAFETY: [tail, tail + n) was written before the producer's Release store of head.
        let buf = unsafe { &*self.buf.get() };
        let bytes = |from: usize, to: usize, f: &mut dyn FnMut(Piece<'_>)| {
            if from == to {
                return;
            }
            let at = (tail + from) % N;
            let len = to - from;
            let first = len.min(N - at);
            f(Piece::Bytes(&buf[at..at + first]));
            if len > first {
                f(Piece::Bytes(&buf[..len - first]));
            }
        };
        let mut done = 0;
        while gt != gh {
            let i = gt as usize % GAPS;
            let d = (self.gap_pos[i].load(Relaxed) + Self::SPAN - tail) % Self::SPAN;
            if d >= n {
                break; // at the end of what is taken: next time
            }
            bytes(done, d, &mut f);
            f(Piece::Lost(self.gap_samples[i].load(Relaxed)));
            done = d;
            gt = gt.wrapping_add(1);
        }
        bytes(done, n, &mut f);
        self.tail.store((tail + n) % Self::SPAN, Release);
        self.gap_tail.store(gt, Release);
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

    /// Drop what waits (a new frame: samples of the old rate or frequency never go out). Returns
    /// the samples dropped: those that waited and those lost among them.
    ///
    /// # Safety
    /// As for `take`.
    pub unsafe fn clear(&self) -> usize {
        // SAFETY: as for this function.
        let (waiting, lost) = unsafe { self.clear_counted() };
        waiting + lost
    }

    /// [`Ring::clear`], with the samples that waited and the samples lost among them apart: a
    /// loss the clear absorbs is still a loss unless the clear is the key or unkey sequence's own
    /// (B11.7, spec f4f38b4) or a stop of DDC0's (B11.7 and Table M-6 `rx_lost`, spec d8a4468e:
    /// what the ring held or took in until the reader stopped is discarded, its overflow
    /// included, with no byte 30 bit 0 and no `rx_lost`); [`Ddc0::pass`].
    ///
    /// # Safety
    /// As for `take`.
    pub unsafe fn clear_counted(&self) -> (usize, usize) {
        use core::sync::atomic::Ordering::{Acquire, Relaxed, Release};
        let head = self.head.load(Acquire);
        let waiting = (head + Self::SPAN - self.tail.load(Relaxed)) % Self::SPAN / SAMPLE_BYTES;
        self.tail.store(head, Release);
        // The losses among what is dropped go with it (the caller stops the reader first).
        let gh = self.gap_head.load(Acquire);
        let mut gt = self.gap_tail.load(Relaxed);
        let mut lost = 0usize;
        while gt != gh {
            lost += self.gap_samples[gt as usize % GAPS].load(Relaxed) as usize;
            gt = gt.wrapping_add(1);
        }
        self.gap_tail.store(gh, Release);
        let full = if self.gap_full.swap(false, Acquire) { self.gap_full_samples.swap(0, Relaxed) as usize } else { 0 };
        (waiting, lost + full)
    }
}

/// A big-endian 24-bit two's-complement value.
fn s24(b: &[u8]) -> i32 {
    (i32::from_be_bytes([b[0], b[1], b[2], 0])) >> 8
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0149 (a1), lever (iii): the ring's conditional subtraction is `%` for every value push_with
    /// gives it (a counter below SPAN, with at most one SPAN or one N added).
    #[test]
    fn below_is_the_modulo_for_every_counter_and_sum_the_ring_gives_it() {
        const R: usize = 12288;
        let span = 2 * R;
        for x in 0..2 * span {
            assert_eq!(below(x, span), x % span, "{x}");
            if x < 2 * R {
                assert_eq!(below(x, R), x % R, "{x}");
            }
        }
    }

    /// 0148 (c): reason 17 starts after one DDC0 packet period below the margin, not on a shorter
    /// dip; ends when the FIFO holds the margin again or the wait no longer applies.
    #[test]
    fn the_margin_wait_pauses_after_one_packet_period_and_ends_at_the_margin_0148() {
        assert_eq!((packet_period_us(48), packet_period_us(96), packet_period_us(192)), (4959, 2480, 1240));
        let mut w = MarginWait::new();
        // A dip shorter than a packet period: no pause.
        assert!(!w.update(0, true, false, 48));
        assert!(!w.update(4_000, true, false, 48));
        assert!(!w.update(4_500, true, true, 48), "the margin back: the wait clears");
        assert!(!w.update(5_000, true, false, 48));
        assert!(!w.update(9_958, true, false, 48), "one period from the new dip: not yet");
        assert!(w.update(9_959, true, false, 48), "a whole packet period below the margin: the pause");
        assert!(w.update(500_000, true, false, 48), "it stands while the FIFO stays below");
        assert!(!w.update(500_001, true, true, 48), "the margin again: the pause ends");
        // The unkey or the stream's end ends it too.
        let mut w = MarginWait::new();
        w.update(0, true, false, 192);
        assert!(w.update(1_240, true, false, 192));
        assert!(!w.update(2_000, false, false, 192), "not waiting any more");
        assert!(!w.on());
    }

    /// emu's b609d (openg7250's go): a kept SPI6 transfer is stopped past four wire times plus
    /// 500 us, never before it can have ended, across the clock's wrap, and well inside the
    /// watchdog's 2 s.
    #[test]
    fn a_kept_spi6_transfer_is_overdue_past_four_wire_times_and_500_us_b609d() {
        // 1444 bytes: 722 us of wire at 16 MHz, the bound 3388 us; 8 bytes: 4 us, 516 us.
        assert_eq!((dma_bound_us(1444), dma_bound_us(8), dma_bound_us(0)), (3388, 516, 500));
        assert!(!dma_overdue(1000, 1000 + 722, 1444), "not at its wire time");
        assert!(!dma_overdue(1000, 1000 + 3388, 1444), "not at the bound");
        assert!(dma_overdue(1000, 1000 + 3389, 1444), "past it");
        // Across the 32-bit clock's wrap (every 71.6 minutes).
        assert!(!dma_overdue(u32::MAX - 100, 2000, 1444));
        assert!(dma_overdue(u32::MAX - 100, 3300, 1444));
        // Every length a kept transfer can have (net.rs DMA_MIN 32 to DMA_BUF 1536 bytes): far
        // inside the watchdog's 2 s, and more than twice the wire time.
        for len in [32usize, 64, 512, 1444, 1536] {
            let wire = (len as u64 * 8 * 1_000_000).div_ceil(SPI_HZ) as u32;
            assert!(dma_bound_us(len) > 2 * wire && dma_bound_us(len) < 20_000, "{len}");
        }
    }

    /// Keyed 48's (A): a lean transaction's poll bound is far past its wire time (32 core cycles
    /// a byte at 16 MHz, a status read at least a few cycles) and, at about 10 cycles a read,
    /// under 1 ms for the 64 bytes it carries at most.
    #[test]
    fn a_lean_transaction_s_poll_bound_covers_its_wire_and_stays_under_a_millisecond_a() {
        assert_eq!((lean_poll_bound(0), lean_poll_bound(5), lean_poll_bound(64)), (256, 576, 4352));
        for n in [1usize, 3, 5, 8, 36, 64] {
            let wire_cycles = n as u64 * 8 * 64_000_000 / SPI_HZ;
            assert!(lean_poll_bound(n) as u64 * 4 > 2 * wire_cycles, "{n}: at 4 cycles a read, past twice the wire");
            assert!(lean_poll_bound(n) as u64 * 10 < 64_000, "{n}: under 1 ms at 10 cycles a read");
        }
    }

    #[test]
    fn the_net_task_s_chip_poll_bound_is_one_tick_gap_and_no_shorter_than_the_send_wait() {
        assert_eq!(CHIP_POLL_LIMIT, 200);
        const { assert!(CHIP_POLL_LIMIT as u64 * CHIP_ACCESS_US <= TICK_MS * 1000, "a stuck access stalls the loop at most one tick gap") };
        const { assert!(RING_TICKS >= 2, "the ring bridges the planned tick plus that stall") };
        const { assert!(CHIP_POLL_LIMIT >= 100, "no shorter than the wait for SEND_OK (send_wait_polls)") };
    }

    type Hook = std::thread::LocalKey<core::cell::RefCell<Option<std::boxed::Box<dyn FnOnce()>>>>;

    std::thread_local! {
        /// Run once by `take_with_gaps` just before and just after it swaps the overflow flag:
        /// a test's producer acting inside the take (the DRDY interrupt between its loads).
        pub(super) static BEFORE: core::cell::RefCell<Option<std::boxed::Box<dyn FnOnce()>>> = const { core::cell::RefCell::new(None) };
        pub(super) static AFTER: core::cell::RefCell<Option<std::boxed::Box<dyn FnOnce()>>> = const { core::cell::RefCell::new(None) };
    }

    pub(super) fn hook(h: &'static Hook) {
        if let Some(f) = h.with(|b| b.borrow_mut().take()) {
            f();
        }
    }

    fn set(h: &'static Hook, f: impl FnOnce() + 'static) {
        h.with(|b| *b.borrow_mut() = Some(std::boxed::Box::new(f)));
    }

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
        const { assert!(SAMPLES <= RING_SAMPLES) };
        assert_eq!(samples_per_drdy(0), MAX_PER_DRDY);
        // 384 kS/s is 8 samples per DRDY at the nominal DRDY rate (HIS 80).
        assert_eq!(DRDY_HZ as usize * MAX_PER_DRDY, 384_000);
    }

    /// A DRDY stream at `period_ns` through a fresh watch (fw-m4's model of the watch,
    /// .work/scripts/drdy_grid_model3.py there, run the same way): on-time services at a latency
    /// of 1 µs plus up to `spread_ns`; from the fourth block every 97th edge folded into the next
    /// (served 3 to 5 µs after it); interrupts masked for 20 ms in the sixth block (the service
    /// at an on-time latency after the span's last edge), with a fold as the 11th service of the
    /// warm-up after it and a second masked span (5 ms) as its 31st (fw-m2 W1); two restarts
    /// whose own service comes at 0.8 of a period after its edge. The warm-up's services must be
    /// Skips, but the last of a post-loss one is the loss of the edges since its regrid service
    /// (or one more, or the time's estimate); the first service after every warm-up is a fold
    /// served at a lower latency than the restart's service (fw-m2 G1). Returns the services
    /// judged wrong after the first two blocks (the first measure), and the watch.
    fn drdy_stream(period_ns: u64, spread_ns: u64, seed: u64) -> (std::vec::Vec<std::string::String>, DrdyWatch) {
        let mut x = seed;
        let mut rand = move || {
            x = (x * 1_103_515_245 + 12_345) % (1 << 31);
            x
        };
        let block = DRDY_PERIOD_BLOCK as u64;
        let (masked_at, masked_ns, masked2_ns) = (5 * block + 3, 20_000_000u64, 5_000_000u64);
        let restarts = [6 * block, 9 * block + 1];
        let warm = DRDY_GRID_WARM as u64;
        let w = DrdyWatch::new();
        let t0 = 7_000_000_777 + seed * 1_234;
        let us = |t: u64| (t / 1_000) as u32;
        // A service at `t` ns: what the watch says, and the µs since the last service.
        fn serve(w: &DrdyWatch, prev: &mut u32, t: u64) -> (Service, u32) {
            let now = (t / 1_000) as u32;
            let dt = now.wrapping_sub(*prev);
            *prev = now;
            (w.on_drdy(now), dt)
        }
        let mut prev = us(t0);
        assert_eq!(w.on_drdy(prev), Service::Skip);
        let mut bad = std::vec::Vec::new();
        let (mut k, mut warm_left, mut fold_next) = (1, warm, false);
        // The warm-up under way follows a long loss: its regrid service's time (µs) and last
        // edge, and where in it a fold and a second masked span come.
        let (mut owed, mut owe_t, mut owe_k) = (false, 0u32, 0u64);
        let (mut warm_fold_at, mut warm_masked_at) = (None, None);
        // The end of a post-loss warm-up, or a long loss inside one, at `t` with its last edge:
        // the edges since the regrid service, or one more, or the time's estimate (fw-m2 W1).
        let span_ok = |got: Service, true_edges: u64, span_us: u32| {
            let hi = (true_edges + 1).max(blocks_by_time(span_us) as u64);
            matches!(got, Service::Lost(n) if (true_edges..=hi).contains(&(n as u64)))
        };
        while k < 12 * block {
            let e = t0 + k * period_ns;
            let counted = k > 2 * block;
            if restarts.contains(&k) {
                w.restart();
                let (got, _) = serve(&w, &mut prev, e + period_ns * 8 / 10);
                if got != Service::Skip {
                    bad.push(std::format!("{k}: restart: {got:?}"));
                }
                (warm_left, owed) = (warm, false);
                k += 1;
            } else if warm_left > 0 {
                let i = warm - warm_left;
                if owed && warm_masked_at == Some(i) {
                    // A second long loss inside the warm-up: the span since the first counts.
                    let edges = masked2_ns / period_ns;
                    let t = e + (edges - 1) * period_ns + 1_000 + rand() % spread_ns;
                    let (got, _) = serve(&w, &mut prev, t);
                    if !span_ok(got, k + edges - 1 - owe_k, us(t).wrapping_sub(owe_t)) {
                        bad.push(std::format!("{k}: masked in a warm-up: {got:?}"));
                    }
                    (owe_t, owe_k) = (us(t), k + edges - 1);
                    k += edges;
                    (warm_left, warm_fold_at, warm_masked_at) = (warm, None, None);
                    continue;
                }
                let (t, nk) = if owed && warm_fold_at == Some(i) {
                    (e + period_ns + 3_000 + rand() % 2_000, 2)
                } else {
                    (e + 1_000 + rand() % spread_ns, 1)
                };
                let (got, _) = serve(&w, &mut prev, t);
                warm_left -= 1;
                if warm_left == 0 && owed {
                    if !span_ok(got, k + nk - 1 - owe_k, us(t).wrapping_sub(owe_t)) {
                        bad.push(std::format!("{k}: end of a post-loss warm-up: {got:?}"));
                    }
                } else if counted && got != Service::Skip {
                    bad.push(std::format!("{k}: warm-up: {got:?}"));
                }
                if warm_left == 0 {
                    (fold_next, owed) = (true, false);
                }
                k += nk;
            } else if k == masked_at {
                let edges = masked_ns / period_ns;
                let t = e + (edges - 1) * period_ns + 1_000 + rand() % spread_ns;
                let (got, dt) = serve(&w, &mut prev, t);
                // Never under the true edges (fw-m2 C1), at most one over the larger of them and
                // the time's count (T2).
                let hi = (edges as u32).max(blocks_in(dt, w.period_ns())) + 1;
                if !matches!(got, Service::Lost(n) if n as u64 >= edges && n <= hi) {
                    bad.push(std::format!("{k}: masked {masked_ns} ns, {edges} edges: {got:?}"));
                }
                (owe_t, owe_k) = (us(t), k + edges - 1);
                k += edges;
                (warm_left, owed, warm_fold_at, warm_masked_at) = (warm, true, Some(10), Some(30));
            } else if fold_next || (k > 3 * block && k % 97 == 0) {
                let low = core::mem::take(&mut fold_next);
                let (got, dt) = serve(&w, &mut prev, e + period_ns + 3_000 + rand() % 2_000);
                // Two blocks, or the time's count if more (fw-m2 T1, C1).
                if counted && got != Service::Lost(blocks_in(dt, w.period_ns()).max(2)) {
                    bad.push(std::format!("{k}: fold{}: {got:?}", if low { " after a grid start" } else { "" }));
                }
                k += 2;
            } else {
                let lat = 1_000 + rand() % spread_ns;
                let (got, _) = serve(&w, &mut prev, e + lat);
                if counted && got != Service::Take {
                    bad.push(std::format!("{k}: on time at {lat} ns: {got:?}"));
                }
                k += 1;
            }
        }
        (bad, w)
    }

    #[test]
    fn timing_drdy_late_against_the_edges_at_any_latency_spread_under_a_period() {
        // emu's trial of be54bf20 (12 Dec): services within a period of their edge, a spread of
        // ~21 µs, are on time; only a service after the next edge is late. At the shortest, the
        // emulator's (1333 instructions at 64 MHz), the nominal, a slower and the longest period
        // of the tolerance; latency spreads of 0.3 µs, 10 µs and a period less 3 µs.
        assert_eq!((drdy_period_min_ns(), DRDY_PERIOD_NS, drdy_period_max_ns()), (18_939, 20_833, 23_148));
        for period in [18_939u64, 20_828, 20_833, 22_000, 23_148] {
            for seed in 1..=3 {
                for spread in [300, 10_000, period - 3_000] {
                    let (bad, w) = drdy_stream(period, spread, seed);
                    assert!(bad.is_empty(), "period {period} ns, spread {spread} ns, seed {seed}: {bad:?}");
                    // Measured to 0.1 %, and kept over the restarts.
                    let p = w.period_ns() as u64;
                    assert!(p.abs_diff(period) <= period / 1_000, "period {period} ns measured as {p}");
                }
            }
        }
    }

    #[test]
    fn timing_late_services_between_two_takes() {
        // Two late services are more than the shortest period apart.
        assert_eq!(late_services_in_ms(1), 53);
        assert_eq!(late_services_in_ms(TICK_MS * RING_TICKS), 212);
        let w = DrdyWatch::new();
        assert_eq!(w.on_drdy(1_000), Service::Skip);
        let t = warmed(&w, 1_000);
        assert_eq!(w.on_drdy(t + 42), Service::Lost(3), "after the next edge was due; 42 µs is 2.02 periods, rounded up (Q1)");
        // One 19 µs after the late one is earlier than the grid: on time, and the grid moves
        // down to it.
        assert_eq!(w.on_drdy(t + 61), Service::Take);
        assert_eq!(w.on_drdy(t + 82), Service::Take, "one period on");
        assert_eq!(w.late_services(), 1);
    }

    /// The warm-up after a grid start whose last service was at `t` µs: [`DRDY_GRID_WARM`]
    /// services at about the nominal period (21, 21, 20 µs), each a Skip. Returns the last one's
    /// time.
    fn warmed(w: &DrdyWatch, t: u32) -> u32 {
        let mut t = t;
        for k in 0..DRDY_GRID_WARM {
            t = t.wrapping_add(if k % 3 == 2 { 20 } else { 21 });
            assert_eq!(w.on_drdy(t), Service::Skip, "warm-up service {k}");
        }
        t
    }

    #[test]
    fn a_long_loss_counts_spec_d0d7f63s_estimate_and_the_warm_up() {
        // fw-m2 P1 and Q1: the time since the last read over the nominal period, rounded up, at
        // least two; a gap of 1 s or more is judged by it alone, and the grid starts again.
        assert_eq!(blocks_by_time(0), 2);
        assert_eq!(blocks_by_time(31), 2, "1.488 periods");
        assert_eq!(blocks_by_time(32), 2, "1.536 periods");
        assert_eq!(blocks_by_time(42), 3, "2.016 periods");
        assert_eq!(blocks_by_time(1_001), 49, "48.05 periods");
        assert_eq!(blocks_by_time(1_000_000), 48_000);
        assert_eq!(blocks_by_time(1_000_001), 48_001);
        assert_eq!(blocks_by_time(u32::MAX), 4_294_967, "saturated");
        // fw-m2 C1: the larger of that and the time over the measured period, rounded up.
        assert_eq!(blocks_in(1_000, 20_833), 49, "48.0008 periods of the integer nominal period");
        assert_eq!(blocks_in(1_000, 18_939), 53, "a DRDY 10 % fast: 52.8 periods, not 48");
        assert_eq!(blocks_in(1_000, 23_148), 48, "10 % slow: d0d7f63's 48, not 43.2");
        assert_eq!(blocks_in(31, 20_833), 2);
        assert_eq!(blocks_in(1_000_000, 20_833), 48_001);
        assert_eq!(blocks_in(u32::MAX, 20_833), 4_294_967, "saturated: d0d7f63's count");
        // The nominal period until the first measure: 48 001 for both, and for 999 999 µs.
        for (gap, want) in [(1_000_000, 48_001), (1_000_001, 48_001), (999_999, 48_001)] {
            let w = DrdyWatch::new();
            assert_eq!(w.on_drdy(1_000), Service::Skip);
            let t = warmed(&w, 1_000);
            // 999 999 µs goes to the grid: 48 000 edges, a long loss, counted the same.
            assert_eq!(w.on_drdy(t + gap), Service::Lost(want), "gap {gap} µs");
            // The warm-up after it: its 64 blocks counted at its last service (fw-m2 W1).
            let (t, last) = warmed_after_loss(&w, t + gap, &[]);
            assert_eq!(last, Service::Lost(64), "gap {gap} µs");
            assert_eq!(w.on_drdy(t + 21), Service::Take, "gap {gap} µs");
            assert_eq!(w.late_services(), 1);
        }
        // A fold inside the post-loss warm-up (its 10th service two periods on) is counted in
        // the warm-up's loss, and in rx_late (fw-m2 W1).
        let w = DrdyWatch::new();
        assert_eq!(w.on_drdy(1_000), Service::Skip);
        let t = warmed(&w, 1_000);
        assert_eq!(w.on_drdy(t + 1_000_000), Service::Lost(48_001));
        let (t, last) = warmed_after_loss(&w, t + 1_000_000, &[9]);
        assert_eq!(last, Service::Lost(65), "64 services, 65 edges");
        assert_eq!(w.late_services(), 2);
        assert_eq!(w.on_drdy(t + 21), Service::Take);
    }

    #[test]
    fn a_loss_of_drdy_regrid_edges_starts_the_grid_again_and_fewer_keep_it() {
        // fw-m2 T3: the boundary of DRDY_REGRID_EDGES (64), after the warm-up of a start.
        let after = |d: u32| {
            let w = DrdyWatch::new();
            assert_eq!(w.on_drdy(1_000), Service::Skip);
            let t = warmed(&w, 1_000);
            (w.on_drdy(t + d), w, t + d)
        };
        // 1 302 µs: 62 edges; 62.5 periods by time, rounded up.
        let (got, w, t) = after(1_302);
        assert_eq!(got, Service::Lost(63));
        assert_eq!(w.on_drdy(t + 20), Service::Take, "the grid kept: no warm-up");
        // 1 323 µs: 63 edges, still kept; 63.5 periods by time.
        let (got, w, t) = after(1_323);
        assert_eq!(got, Service::Lost(64));
        assert_eq!(w.on_drdy(t + 20), Service::Take, "the grid kept: no warm-up");
        // 1 344 µs: 64 edges, the grid starts again; 64.5 periods by time.
        let (got, w, t) = after(1_344);
        assert_eq!(got, Service::Lost(65));
        let (t, last) = warmed_after_loss(&w, t, &[]);
        assert_eq!(last, Service::Lost(64), "the warm-up's 64 blocks");
        assert_eq!(w.on_drdy(t + 21), Service::Take);
        assert_eq!(w.late_services(), 1);
    }

    /// The warm-up after a long loss at `t` µs: 63 Skips at about the nominal period (two
    /// periods on at the places in `folds`), then its last service, returned with its time.
    fn warmed_after_loss(w: &DrdyWatch, t: u32, folds: &[u32]) -> (u32, Service) {
        let mut t = t;
        for k in 0..DRDY_GRID_WARM {
            t = t.wrapping_add(if folds.contains(&k) { 42 } else if k % 3 == 2 { 20 } else { 21 });
            let got = w.on_drdy(t);
            if k + 1 == DRDY_GRID_WARM {
                return (t, got);
            }
            assert_eq!(got, Service::Skip, "warm-up service {k}");
        }
        unreachable!()
    }

    #[test]
    fn timing_drdy_latency_spread_the_watch_takes() {
        // fw-m2 P2: the first-permit hook for the spread the grid takes without a false late
        // service (the shortest period less the entry path and the 1 µs tick).
        assert_eq!(drdy_latency_spread_max_ns(), 15_939);
        if let Some(s) = DRDY_LATENCY_SPREAD_MEASURED_NS {
            assert!(s < drdy_latency_spread_max_ns(), "measured spread {s} ns: on-time services show as late");
        }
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
    fn packer_fill_gives_the_bytes_of_cal_sample_and_push_for_every_flag_and_any_split() {
        // fw-m4's packing cost trim: Packer::fill's block copy, half swap and Q negation are
        // RxCal::sample then Packer::push, sample by sample, for each P-RX-2 flag combination,
        // with the raw bytes split at every size against the packet's room.
        use g7250_safety::rx_frame::{RxCal, FLAG_IQ_SWAPPED, FLAG_SPECTRUM_INVERTED};
        let mut x = 0x1234_5678u32;
        let mut raw = std::vec::Vec::new();
        for _ in 0..(3 * SAMPLES + 17) * SAMPLE_BYTES {
            x = x.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            raw.push((x >> 16) as u8);
        }
        // The extremes too: -2^23 (its negation wraps to itself) and 2^23 - 1.
        raw[..6].copy_from_slice(&[0x80, 0, 0, 0x80, 0, 0]);
        raw[6..12].copy_from_slice(&[0x7F, 0xFF, 0xFF, 0x7F, 0xFF, 0xFF]);
        for flags in [0, FLAG_IQ_SWAPPED, FLAG_SPECTRUM_INVERTED, FLAG_IQ_SWAPPED | FLAG_SPECTRUM_INVERTED] {
            let cal = RxCal { flags, ddc0_offset: 1, other_word: [0; 4], word_19: [0; 4], rates: [None; 4] };
            let mut want = std::vec::Vec::new();
            let mut p = Packer::new();
            for s in raw.as_chunks::<SAMPLE_BYTES>().0 {
                let (i, q) = cal.sample(s24(&s[0..3]), s24(&s[3..6]));
                if let Some(b) = p.push(i, q, 0) {
                    want.push(b.to_vec());
                }
            }
            for step in [1, 2, 5, 237, 238, 239, 1000] {
                let mut got = std::vec::Vec::new();
                let mut p = Packer::new();
                for chunk in raw.chunks(step * SAMPLE_BYTES) {
                    let mut c = chunk;
                    while !c.is_empty() {
                        let (n, full) = p.fill(c, &cal, 0);
                        if let Some(b) = full {
                            got.push(b.to_vec());
                        }
                        c = &c[n * SAMPLE_BYTES..];
                    }
                }
                assert_eq!(got, want, "flags {flags:#x}, step {step}");
            }
        }
    }

    #[test]
    fn packet_layout_table_b6_1_t_b6_20() {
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
        let r = Some(RateFrame { byte0: 0, bytes_9_18: [0; 10], byte23: 0 });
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
    fn a_retune_or_a_rate_change_drops_the_partial_packet_and_skips_its_numbers_b11_7() {
        // B11.7 (spec 568d4f0, 77683fe, 4211d99): samples discarded at a host's command (a
        // retune, B6.8; a rate change, B6.5) are handled as a loss without byte 30 bit [0]: the
        // partial packet is dropped and the counter advances by the packets they, with the
        // samples the ring held, would have filled, rounded up, and by at least one. The first
        // frame skips nothing.
        let mut d = Ddc0::new();
        let c = cal(0);
        d.frame_written(A);
        assert_eq!(run(&mut d, &c, &raw(0, SAMPLES as i32)).len(), 1);
        assert!(run(&mut d, &c, &raw(0, 100)).is_empty());
        // A new frequency: the 100 samples are dropped, number 1 is skipped.
        d.frame_written(Setup { word: 1, ..A });
        let out = run(&mut d, &c, &raw(500, SAMPLES as i32));
        assert_eq!(out.len(), 1);
        assert_eq!(&out[0][0..4], &[0, 0, 0, 2]);
        assert_eq!(&out[0][16..19], &[0, 0x01, 0xF4], "the packet starts with the first sample at the new frequency");
        // A new rate: the same rule (B2.7; 0020 §19: the counter goes on).
        assert!(run(&mut d, &c, &raw(0, 100)).is_empty());
        d.frame_written(Setup { ksps: 48, word: 1 });
        let out = run(&mut d, &c, &raw(1000, SAMPLES as i32));
        assert_eq!(out.len(), 1);
        assert_eq!(&out[0][0..4], &[0, 0, 0, 4]);
        assert_eq!(&out[0][16..19], &[0, 0x03, 0xE8], "the packet starts with the first sample at the new rate");
        // The ring's samples count too: none packed, 300 cleared, rounded up to 2 numbers.
        d.frame_cleared(300);
        d.frame_written(Setup { ksps: 48, word: 2 });
        assert_eq!(&run(&mut d, &c, &raw(0, SAMPLES as i32))[0][0..4], &[0, 0, 0, 7]);
        // Nothing counted (a change on a packet boundary, an empty ring): still one number
        // skipped, for the samples lost uncounted while the frame was written (77683fe).
        d.frame_written(Setup { ksps: 48, word: 3 });
        assert_eq!(&run(&mut d, &c, &raw(0, SAMPLES as i32))[0][0..4], &[0, 0, 0, 9]);
        // A rate change on a packet boundary: nothing to drop, one number skipped (4211d99).
        d.frame_written(Setup { ksps: 96, word: 3 });
        assert_eq!(&run(&mut d, &c, &raw(0, SAMPLES as i32))[0][0..4], &[0, 0, 0, 11]);
        // Rounding: 238 counted samples are one number, 239 two.
        d.frame_cleared(SAMPLES);
        d.frame_written(Setup { ksps: 96, word: 4 });
        assert_eq!(&run(&mut d, &c, &raw(0, SAMPLES as i32))[0][0..4], &[0, 0, 0, 13]);
        d.frame_cleared(SAMPLES + 1);
        d.frame_written(Setup { ksps: 96, word: 5 });
        assert_eq!(&run(&mut d, &c, &raw(0, SAMPLES as i32))[0][0..4], &[0, 0, 0, 16]);
        // The same frame again is no change: nothing skipped.
        d.frame_written(Setup { ksps: 96, word: 5 });
        assert_eq!(&run(&mut d, &c, &raw(0, SAMPLES as i32))[0][0..4], &[0, 0, 0, 17]);
        // A stop drops the partial packet too; a stop's counter reset is the caller's (B2.7).
        assert!(run(&mut d, &c, &raw(0, 10)).is_empty());
        assert_eq!(d.step(None, true), Step::Idle);
        d.reset_seq();
        assert_eq!(d.step(Some(Setup { ksps: 96, word: 5 }), true), Step::Stream, "the frame is still in the FPGA");
        let out = run(&mut d, &c, &raw(7, SAMPLES as i32));
        assert_eq!(&out[0][0..4], &[0, 0, 0, 0]);
        assert_eq!(&out[0][16..19], &[0, 0, 7]);
        // A trailing part of a sample is ignored.
        assert!(run(&mut d, &c, &[1, 2, 3, 4, 5]).is_empty());
    }

    #[test]
    fn a_resume_after_a_stop_or_a_counter_restart_skips_nothing_b11_7_b2_7() {
        // B11.7 (spec 5c48f8e): no skip across a stop that keeps the counter, also when the rate
        // or the frequency changed during the stop; the packet left partial at the stop is
        // discarded without a skip. After a counter restart the first packet is number 0 (B2.7),
        // whatever frame comes first (fw-m2 F1). A change while running still skips.
        let mut d = Ddc0::new();
        let c = cal(0);
        assert_eq!(d.step(Some(A), true), Step::WriteFrame(A));
        d.frame_written(A);
        assert_eq!(run(&mut d, &c, &raw(0, SAMPLES as i32 + 100)).len(), 1);
        // A stop (byte 7 bit 0 cleared, a refusal, a standby) with 100 samples packed.
        assert_eq!(d.step(None, true), Step::Idle);
        let b = Setup { ksps: 96, word: 9 };
        assert_eq!(d.step(Some(b), true), Step::WriteFrame(b), "a new rate and frequency at the resume");
        d.frame_cleared(40);
        d.frame_written(b);
        let out = run(&mut d, &c, &raw(3, SAMPLES as i32));
        assert_eq!(&out[0][0..4], &[0, 0, 0, 1], "the next number: the partial packet dropped, nothing skipped");
        assert_eq!(&out[0][16..19], &[0, 0, 3]);
        // The same frame at the resume: the next number as well.
        assert_eq!(d.step(None, true), Step::Idle);
        assert_eq!(d.step(Some(b), true), Step::Stream);
        assert_eq!(&run(&mut d, &c, &raw(0, SAMPLES as i32))[0][0..4], &[0, 0, 0, 2]);
        // While running, a change skips at least one number again.
        let e = Setup { ksps: 96, word: 10 };
        assert_eq!(d.step(Some(e), true), Step::WriteFrame(e));
        d.frame_written(e);
        assert_eq!(&run(&mut d, &c, &raw(0, SAMPLES as i32))[0][0..4], &[0, 0, 0, 4]);
        // A counter restart (a stop, a takeover, another host's start: Ddc0::session_event)
        // while running, then a new frame: number 0, not 1.
        assert!(run(&mut d, &c, &raw(0, 50)).is_empty());
        d.reset_seq();
        let f = Setup { ksps: 192, word: 10 };
        assert_eq!(d.step(Some(f), true), Step::WriteFrame(f));
        d.frame_written(f);
        let out = run(&mut d, &c, &raw(11, SAMPLES as i32));
        assert_eq!(&out[0][0..4], &[0, 0, 0, 0], "the first packet after a counter restart is number 0");
        assert_eq!(&out[0][16..19], &[0, 0, 11], "nothing of before the restart in it");
        // A frame that waited for the safe state after the restart: number 0 as well.
        assert!(run(&mut d, &c, &raw(0, SAMPLES as i32)).len() == 1);
        d.reset_seq();
        let g = Setup { ksps: 192, word: 11 };
        assert_eq!(d.step(Some(g), false), Step::Idle);
        d.frame_cleared(300);
        assert_eq!(d.step(Some(g), true), Step::WriteFrame(g));
        d.frame_written(g);
        assert_eq!(&run(&mut d, &c, &raw(0, SAMPLES as i32))[0][0..4], &[0, 0, 0, 0]);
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
    fn a_take_that_ends_at_the_end_of_the_buffer_is_one_piece_not_two() {
        // Boundary sweep of 6e5b7896 (ddc.rs:765, n > first): what waits ends exactly at the end
        // of the buffer, so it is one piece; a second, empty piece would be handed over at >=.
        let r = Ring::<48>::new();
        assert!(unsafe { r.push(&[7; 48]) });
        assert_eq!(taken(&r, usize::MAX), (std::vec![7; 48], 1));
        // From the middle to the end: one piece as well.
        assert!(unsafe { r.push(&[1; 24]) });
        assert_eq!(taken(&r, usize::MAX), (std::vec![1; 24], 1));
        assert!(unsafe { r.push(&[2; 24]) });
        assert_eq!(taken(&r, usize::MAX), (std::vec![2; 24], 1), "bytes 24..48, up to the end");
        // Across the end: two pieces.
        assert!(unsafe { r.push(&[5; 36]) });
        assert_eq!(taken(&r, usize::MAX).1, 1);
        assert!(unsafe { r.push(&[6; 24]) });
        assert_eq!(taken(&r, usize::MAX), (std::vec![6; 24], 2), "bytes 36..48 and 0..12");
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

    /// `n` samples numbered from `k`: the I value is the number (24 bits), Q its negation.
    fn numbered(k: u32, n: u32) -> std::vec::Vec<u8> {
        raw(k as i32, n as i32)
    }

    /// Everything a take hands over, as (sample numbers, losses) in order.
    #[derive(Debug, PartialEq)]
    enum Got {
        S(i32),
        Lost(u32),
    }

    fn got_of(piece: Piece<'_>, out: &mut std::vec::Vec<Got>) {
        match piece {
            Piece::Bytes(b) => {
                assert_eq!(b.len() % SAMPLE_BYTES, 0, "whole samples");
                out.extend(b.as_chunks::<SAMPLE_BYTES>().0.iter().map(|s| Got::S(s24(&s[0..3]))));
            }
            Piece::Lost(n) => out.push(Got::Lost(n)),
        }
    }

    fn samples_from(k: i32, n: i32) -> std::vec::Vec<Got> {
        (k..k + n).map(Got::S).collect()
    }

    #[test]
    fn a_keyed_slot_needs_5_ms_of_duc_samples_ahead_0145() {
        assert!(!keyed_slot_allowed(0));
        assert!(!keyed_slot_allowed(5 * 192 - 1));
        assert!(keyed_slot_allowed(5 * 192));
        assert!(keyed_slot_allowed(u64::MAX));
    }

    #[test]
    fn push_with_fills_in_place_as_push_copies_across_the_wrap_and_drops_alike_when_full() {
        // The DRDY service's push without the copy (emu's DRDY diagnostic on 3e99a61f): the same
        // ring state, samples and losses as push, the wrap split into two parts in order.
        let a = Ring::<48>::new(); // 8 samples
        let b = Ring::<48>::new();
        let take = |r: &Ring<48>| {
            let mut v = std::vec::Vec::new();
            unsafe { r.take_with_gaps(|p| got_of(p, &mut v)) };
            v
        };
        let with = |r: &Ring<48>, data: &[u8]| unsafe {
            r.push_with(data.len(), |x, y| {
                assert_eq!(x.len() + y.len(), data.len());
                x.copy_from_slice(&data[..x.len()]);
                y.copy_from_slice(&data[x.len()..]);
            })
        };
        // 3 samples, take them, then 4 and 4: the second push wraps (head at 7 of 8).
        let mut k = 0;
        for n in [3u32, 4, 4] {
            let d = numbered(k, n);
            assert_eq!(unsafe { a.push(&d) }, with(&b, &d), "push {k}");
            k += n;
            if n == 3 {
                assert_eq!(take(&a), take(&b));
            }
        }
        assert_eq!(take(&a), take(&b), "the same samples across the wrap");
        // Full: both drop and count the same, and `fill` is not called.
        for _ in 0..2 {
            assert!(unsafe { a.push(&numbered(k, 4)) });
            assert!(with(&b, &numbered(k, 4)));
            k += 4;
        }
        assert!(!unsafe { a.push(&numbered(k, 4)) });
        assert!(!unsafe { b.push_with(24, |_, _| panic!("not called when full")) });
        assert_eq!(a.dropped(), b.dropped());
        assert_eq!(take(&a), take(&b), "the same samples and the same loss after them");
        // A part of a sample is refused as by push.
        assert!(!unsafe { b.push_with(5, |_, _| panic!("not called")) });
    }

    #[test]
    fn a_loss_is_handed_over_where_it_fell_and_one_at_the_end_of_a_take_waits_for_the_next_b11_7() {
        // B11.7 "RX samples lost before packing": the ring reports each loss at its place in the
        // stream, with the samples the dropped DRDYs held.
        let r = Ring::<48>::new(); // 8 samples
        let take = |r: &Ring<48>| {
            let mut v = std::vec::Vec::new();
            unsafe { r.take_with_gaps(|p| got_of(p, &mut v)) };
            v
        };
        // Full after 0..8; 8..12 and 12..13 dropped: one loss of 5 at the end. The take hands
        // over the 8 samples; the loss waits (the episode might go on).
        assert!(unsafe { r.push(&numbered(0, 4)) } && unsafe { r.push(&numbered(4, 4)) });
        assert!(!unsafe { r.push(&numbered(8, 4)) } && !unsafe { r.push(&numbered(12, 1)) });
        assert_eq!(r.dropped(), 2);
        assert_eq!(take(&r), samples_from(0, 8));
        // Taken: the next DRDY goes in; the loss comes first, then it.
        assert!(unsafe { r.push(&numbered(13, 2)) });
        let mut want = std::vec![Got::Lost(5)];
        want.extend(samples_from(13, 2));
        assert_eq!(take(&r), want);
        // A loss in the middle of a take: during a take (as from the DRDY interrupt) the ring
        // fills and drops; after the next DRDYs, the take after that has it between them.
        assert!(unsafe { r.push(&numbered(15, 4)) });
        let mut first = std::vec::Vec::new();
        unsafe {
            r.take_with_gaps(|p| {
                got_of(p, &mut first);
                // The free 4 samples fill, then 23..25 is dropped.
                assert!(r.push(&numbered(19, 4)));
                assert!(!r.push(&numbered(23, 2)));
            })
        };
        assert_eq!(first, samples_from(15, 4), "the head was read before the interrupt");
        assert!(unsafe { r.push(&numbered(25, 3)) });
        let mut want = samples_from(19, 4);
        want.push(Got::Lost(2));
        want.extend(samples_from(25, 3));
        assert_eq!(take(&r), want);
        // Two losses wait at once: one where a take ended (36), and one after it, when the ring
        // filled again (45..48); each comes at its place, the second one with the next DRDY.
        assert!(unsafe { r.push(&numbered(28, 4)) } && unsafe { r.push(&numbered(32, 4)) });
        assert!(!unsafe { r.push(&numbered(36, 1)) });
        assert_eq!(take(&r), samples_from(28, 8));
        assert!(unsafe { r.push(&numbered(37, 8)) });
        assert!(!unsafe { r.push(&numbered(45, 3)) });
        let mut want = std::vec![Got::Lost(1)];
        want.extend(samples_from(37, 8));
        assert_eq!(take(&r), want);
        assert!(unsafe { r.push(&numbered(48, 1)) });
        assert_eq!(take(&r), std::vec![Got::Lost(3), Got::S(48)]);
        // Cleared: the losses waiting go with the samples.
        assert!(unsafe { r.push(&numbered(49, 8)) });
        assert!(!unsafe { r.push(&numbered(57, 1)) });
        unsafe { r.clear() };
        assert!(unsafe { r.push(&numbered(58, 1)) });
        assert_eq!(take(&r), samples_from(58, 1), "no loss after a clear");
    }

    #[test]
    fn every_sample_comes_out_once_in_order_and_every_lost_one_is_counted_where_it_fell_b11_7() {
        // From every whole-sample start of the counters, with DRDYs of 1 to 8 samples and the
        // producer also running inside takes (an interrupt during the tick), the samples that
        // come out and the losses reported account for every sample made, in order.
        const N: usize = 48;
        for start in (0..2 * N).step_by(SAMPLE_BYTES) {
            let r = Ring::<N>::starting_at(start);
            let mut rng = 0x2545_F491_4F6C_DD1Du64 ^ start as u64;
            let mut next = || {
                rng ^= rng >> 12;
                rng ^= rng << 25;
                rng ^= rng >> 27;
                rng.wrapping_mul(0x2545_F491_4F6C_DD1D)
            };
            let made = core::cell::Cell::new(0u32);
            let push = |n: u32| {
                let k = made.get();
                made.set(k + n);
                let _ = unsafe { r.push(&numbered(k, n)) };
            };
            let mut want = 0i32; // the next sample number expected
            let check = |g: Got, want: &mut i32| match g {
                Got::S(k) => {
                    assert_eq!(k, *want, "start {start}: out of order or lost without a report");
                    *want += 1;
                }
                Got::Lost(n) => {
                    assert!(n > 0);
                    *want += n as i32;
                }
            };
            for _ in 0..300 {
                for _ in 0..next() % 4 {
                    push(1 + (next() % 8) as u32);
                }
                let during = (next() % 3) as u32;
                let mut v = std::vec::Vec::new();
                let mut fired = false;
                unsafe {
                    r.take_with_gaps(|p| {
                        got_of(p, &mut v);
                        if !fired {
                            fired = true;
                            for _ in 0..during {
                                push(1 + (next() % 8) as u32);
                            }
                        }
                    })
                };
                for g in v {
                    check(g, &mut want);
                }
            }
            // Drain: a loss at the end comes with the next sample, which fits in the empty ring.
            let mut v = std::vec::Vec::new();
            unsafe { r.take_with_gaps(|p| got_of(p, &mut v)) };
            push(1);
            unsafe { r.take_with_gaps(|p| got_of(p, &mut v)) };
            for g in v {
                check(g, &mut want);
            }
            assert_eq!(want as u32, made.get(), "start {start}: every sample made is out or counted lost");
        }
    }

    #[test]
    fn a_loss_drops_the_packet_it_falls_in_and_advances_the_counter_by_the_packets_rounded_up_b11_7() {
        // B11.7 "RX samples lost before packing": (samples of the dropped packet, lost samples)
        // -> the numbers skipped, the dropped packet's own number included.
        let c = cal(0);
        let s = SAMPLES as u32;
        for (k, lost, skipped) in [(0, 1, 1), (0, s, 1), (0, s + 1, 2), (20, 40, 1), (20, 1000, 5), (s - 1, 1, 1), (s - 1, 2, 2), (100, 3 * s, 4)] {
            let mut d = Ddc0::new();
            d.frame_written(A);
            d.seq = 7;
            assert!(run(&mut d, &c, &raw(0, k as i32)).is_empty(), "{k} samples: no packet yet");
            d.samples_lost(lost);
            // The next packet starts with the first sample after the loss.
            let first = (k + lost) as i32;
            let out = run(&mut d, &c, &raw(first, SAMPLES as i32));
            assert_eq!(out.len(), 1, "({k}, {lost})");
            assert_eq!(u32::from_be_bytes([out[0][0], out[0][1], out[0][2], out[0][3]]), 7 + skipped, "({k}, {lost}): the gap");
            assert_eq!(s24(&out[0][16..19]), first, "({k}, {lost}): nothing of the dropped packet, nothing lost");
            assert_eq!(d.rx_lost(), skipped as u64, "({k}, {lost}): Table M-6 rx_lost counts the skip (0130)");
        }
    }

    #[test]
    fn packets_lost_after_their_send_count_in_rx_lost_and_byte_30_bit_0_fw_m2_e2_n1_n2() {
        // A deferred data transfer to the CH394 that failed (Ch394::failed_deferred): the
        // packets used their numbers, so the gap is theirs; counted as a refused send is, from
        // the board's wrapping count, each failure once.
        let mut d = Ddc0::new();
        d.failed_sends(0, 0);
        assert_eq!((d.rx_lost(), d.take_overrun()), (0, false), "none: nothing counted");
        d.failed_sends(2, 0);
        assert_eq!(d.rx_lost(), 2);
        assert!(d.take_overrun(), "byte 30 bit [0] in the next status packet");
        assert!(!d.take_overrun(), "taken once");
        d.failed_sends(2, 0);
        assert_eq!((d.rx_lost(), d.take_overrun()), (2, false), "the same count again: nothing new");
        // Across the count's wrap.
        let mut d = Ddc0::new();
        d.failed_sends(u32::MAX, 0);
        d.failed_sends(1, 0);
        assert_eq!(d.rx_lost(), u32::MAX as u64 + 2, "2 more across the wrap");
        // N1: a failure counted before a session end's event (as p2 does) stays in rx_lost, but
        // its byte 30 bit [0] goes with the ended session (F1).
        let mut d = Ddc0::new();
        d.failed_sends(1, 0);
        d.session_event(&crate::session::Event::Ended { owner: ([10, 0, 0, 1], 1), reason: crate::session::EndReason::Stop });
        assert_eq!(d.rx_lost(), 1, "kept over the session end (0130)");
        assert!(!d.take_overrun(), "not in the next session's first status packet");
        // fw-m2's T1 on a9384502: a TIMEOUT the send watch read first is in the board's running
        // count (Ch394::accepted_lost = failed_deferred + timeouts): one more packet lost, with
        // byte 30 bit [0], as a failed transfer.
        let mut d = Ddc0::new();
        let (failed_deferred, mut timeouts) = (3u32, 0u32);
        d.failed_sends(failed_deferred.wrapping_add(timeouts), 0);
        let _ = d.take_overrun();
        let before = d.rx_lost();
        timeouts += 1;
        d.failed_sends(failed_deferred.wrapping_add(timeouts), 0);
        assert_eq!(d.rx_lost(), before + 1);
        assert!(d.take_overrun(), "byte 30 bit [0]");
        // fw-m2's T2 on 973e2601: the ended session's last packet times out after the end (its
        // ARP), found before the next session's first SEND: rx_lost, but no byte 30 bit [0] in
        // the next session's first status packet.
        let mut d = Ddc0::new();
        let owner = ([10, 0, 0, 1], 1);
        d.failed_sends(0, 40);
        d.session_event(&crate::session::Event::Ended { owner, reason: crate::session::EndReason::Stop });
        d.failed_sends(1, 40);
        d.session_event(&crate::session::Event::Started { owner, restart: false, takeover: false, same_host: true });
        d.failed_sends(1, 40);
        assert_eq!(d.rx_lost(), 1, "counted (M-6)");
        assert!(!d.take_overrun(), "not the new session's");
        // Once the new session has sent, a loss is its own again.
        d.failed_sends(2, 41);
        assert_eq!(d.rx_lost(), 2);
        assert!(d.take_overrun(), "the new session's loss");
    }

    #[test]
    fn rx_cal_sample_reads_only_the_flags_so_packer_fill_may_take_them_alone_fw_m2_n3() {
        // Packer::fill applies RxCal's flags only; RxCal::sample must not depend on any other
        // field, or fill would differ from it.
        use g7250_safety::rx_frame::{RateFrame, RxCal, FLAG_IQ_SWAPPED, FLAG_SPECTRUM_INVERTED};
        let r = Some(RateFrame { byte0: 0xA1, bytes_9_18: [7; 10], byte23: 0 });
        for flags in [0, FLAG_IQ_SWAPPED, FLAG_SPECTRUM_INVERTED, FLAG_IQ_SWAPPED | FLAG_SPECTRUM_INVERTED] {
            let plain = RxCal { flags, ddc0_offset: 1, other_word: [0; 4], word_19: [0; 4], rates: [None; 4] };
            let other = RxCal { flags, ddc0_offset: 9, other_word: [1, 2, 3, 4], word_19: [5, 6, 7, 8], rates: [r, r, None, r] };
            for (a, b) in [(0, 0), (1, -1), (-8_388_608, 8_388_607), (12_345, -54_321)] {
                assert_eq!(plain.sample(a, b), other.sample(a, b), "flags {flags:#x}: only the flags count");
            }
        }
    }

    #[test]
    fn rx_lost_counts_only_the_loss_rule_skips_and_is_kept_over_a_counter_restart_0130() {
        // Decision 0130: rx_lost counts the packets B11.7's loss rule skips, not the skips at a
        // host's command (a retune, a rate change). A packet the CH394Q does not take counts in
        // Ddc0::pass (see the ddc0_path test).
        let c = cal(0);
        let mut d = Ddc0::new();
        assert_eq!(d.rx_lost(), 0, "0 at every start");
        d.frame_written(A);
        run(&mut d, &c, &raw(0, 100));
        d.samples_lost(SAMPLES as u32);
        assert_eq!(d.rx_lost(), 2, "the dropped packet and the one the loss would have filled");
        // A retune and a rate change while running skip numbers, but at the host's command.
        let seq = d.seq;
        run(&mut d, &c, &raw(0, 50));
        d.frame_written(Setup { word: A.word + 1, ..A });
        d.frame_written(Setup { ksps: 96, ..A });
        assert!(d.seq > seq, "the command skips");
        assert_eq!(d.rx_lost(), 2, "no count for a skip at the host's command");
        // A packet packed and numbered is no loss here.
        let seq = d.seq;
        let mut sent = 0;
        d.samples(&c, &raw(0, SAMPLES as i32), |_| sent += 1);
        assert_eq!((sent, d.seq, d.rx_lost()), (1, seq + 1, 2));
        // A counter restart (B2.7) resets the number, not the count.
        d.reset_seq();
        assert_eq!((d.seq, d.rx_lost()), (0, 2));
        d.samples_lost(1);
        assert_eq!(d.rx_lost(), 3);
    }

    #[test]
    fn a_late_drdy_service_is_a_loss_of_the_missed_blocks_and_the_one_read_his_80_f4_q6() {
        // HIS 80 (F4-Q6): no assumption on what a read after the next edge returns. A service
        // that comes a period or more after it was due (the grid: an edge plus the lowest
        // latency seen): the missed DRDYs and the block read now are lost.
        use Service::{Lost, Skip, Take};
        let w = DrdyWatch::new();
        assert_eq!(w.on_drdy(1_000), Skip, "the first block after a start is not taken (N3), not a loss");
        // The warm-up's blocks are not taken either (fw-m2 G1).
        let t = warmed(&w, 1_000);
        assert_eq!(w.late_services(), 0);
        assert_eq!(w.on_drdy(t + 21), Take, "one period");
        assert_eq!(w.on_drdy(t + 62), Take, "held off 20 µs, 41 µs after the last: still before the next edge");
        assert_eq!(w.on_drdy(t + 63), Take, "the next at its usual latency, 1 µs after");
        assert_eq!(w.late_services(), 0);
        assert_eq!(w.on_drdy(t + 105), Lost(3), "21.7 µs after it was due: the next edge came first; 42 µs since the last read is 2.02 periods, rounded up (d0d7f63, Q1)");
        assert_eq!(w.on_drdy(t + 125), Take);
        assert_eq!(w.on_drdy(t + 1_125), Lost(49), "1 ms on: 48 edges, 47 of them missed; 48.0008 periods of 20 833 ns, rounded up (C1)");
        assert_eq!(w.on_drdy(t + 1_146), Take);
        assert_eq!(w.late_services(), 2);
        w.restart();
        assert_eq!(w.on_drdy(0), Skip, "after a restart");
        // Across the wrap of the microsecond counter.
        assert!(matches!(w.on_drdy(u32::MAX - 5), Lost(n) if n > 4_000_000), "71 minutes on: a big loss (saturated), not 0");
        let (t, last) = warmed_after_loss(&w, u32::MAX - 5, &[]);
        assert!(t < 2_000, "the warm-up crossed the wrap");
        assert_eq!(last, Service::Lost(64), "the warm-up's blocks, counted across the wrap");
        assert_eq!(w.on_drdy(t + 21), Take, "on time after the wrap");
        // A restart (the reader stopped and started): no lateness against the old service.
        w.restart();
        assert_eq!(w.on_drdy(1_000_000), Skip);
        let t = warmed(&w, 1_000_000);
        assert_eq!(w.on_drdy(t + 21), Take);
        assert_eq!(w.late_services(), 3);
    }

    #[test]
    fn drdy_gap_max_us_is_the_longest_time_between_two_services_of_one_run() {
        // GET_STATS drdy_gap_max_us (openg7250's go, 11 Dec): less the DRDY period, the most a
        // service came after its due time, late or not; a start's pause never counts.
        use Service::{Lost, Skip, Take};
        let w = DrdyWatch::new();
        assert_eq!(w.gap_max_us(), 0, "none before the first service");
        assert_eq!(w.on_drdy(1_000), Skip);
        assert_eq!(w.gap_max_us(), 0, "the first service of a run has no service before it");
        let t = warmed(&w, 1_000);
        assert_eq!(w.gap_max_us(), 21, "the warm-up's services count");
        assert_eq!(w.on_drdy(t + 31), Take, "held off 10 µs, still on time");
        assert_eq!(w.gap_max_us(), 31, "an on-time service raises it too");
        assert_eq!(w.on_drdy(t + 52), Take);
        assert_eq!(w.gap_max_us(), 31, "a shorter gap keeps the maximum");
        assert!(matches!(w.on_drdy(t + 52 + 45), Lost(_)));
        assert_eq!(w.gap_max_us(), 45, "a late service's gap");
        // The reader stopped for a second and started again: its pause is not a gap.
        w.restart();
        assert_eq!(w.on_drdy(2_000_000), Skip);
        assert_eq!(w.on_drdy(2_000_021), Skip, "the warm-up");
        assert_eq!(w.gap_max_us(), 45, "kept over a restart; the pause not counted");
        // Across the wrap of the microsecond counter: 21 µs, not 2^32 - 21 (the warm-up's first
        // service is at 10 after the wrap).
        w.restart();
        assert_eq!(w.on_drdy(u32::MAX - 10), Skip);
        let t = warmed(&w, u32::MAX - 10);
        assert_eq!(w.gap_max_us(), 45, "21 µs across the wrap");
        assert!(matches!(w.on_drdy(t + 60), Lost(_)));
        assert_eq!(w.gap_max_us(), 60);
    }

    #[test]
    fn a_loss_the_producer_counts_drops_the_packet_and_skips_like_a_dropped_drdy_b11_7() {
        // Ring::push_lost: a loss at the head, counted in dropped, handed over where it fell.
        let r = Ring::<{ 64 * SAMPLE_BYTES }>::new();
        assert!(unsafe { r.push(&numbered(0, 8)) });
        unsafe { r.push_lost(0) };
        assert_eq!(r.dropped(), 0, "nothing lost, nothing counted");
        unsafe { r.push_lost(16) };
        assert_eq!(r.dropped(), 1);
        assert!(unsafe { r.push(&numbered(24, 8)) });
        let mut v = std::vec::Vec::new();
        unsafe { r.take_with_gaps(|p| got_of(p, &mut v)) };
        let mut want = samples_from(0, 8);
        want.push(Got::Lost(16));
        want.extend(samples_from(24, 8));
        assert_eq!(v, want);
    }

    #[test]
    fn a_capped_take_hands_over_at_most_its_bytes_and_the_rest_with_its_losses_waits_in_order() {
        // Ring::take_with_gaps_max (ddc::DDC0_PER_SLOT; 0054, 0141): what lies past the cap, a
        // loss at the cap included, comes at the next take, in stream order.
        let r = Ring::<{ 64 * SAMPLE_BYTES }>::new();
        assert!(unsafe { r.push(&numbered(0, 8)) });
        unsafe { r.push_lost(16) };
        assert!(unsafe { r.push(&numbered(24, 8)) });
        let mut v = std::vec::Vec::new();
        // A cap that is not whole samples is rounded down.
        unsafe { r.take_with_gaps_max(4 * SAMPLE_BYTES + 2, |p| got_of(p, &mut v)) };
        assert_eq!(v, samples_from(0, 4));
        v.clear();
        // Up to the loss: the loss at the end of what is taken waits.
        unsafe { r.take_with_gaps_max(4 * SAMPLE_BYTES, |p| got_of(p, &mut v)) };
        assert_eq!(v, samples_from(4, 4));
        v.clear();
        unsafe { r.take_with_gaps_max(5 * SAMPLE_BYTES, |p| got_of(p, &mut v)) };
        let mut want = std::vec![Got::Lost(16)];
        want.extend(samples_from(24, 5));
        assert_eq!(v, want);
        v.clear();
        unsafe { r.take_with_gaps_max(0, |p| got_of(p, &mut v)) };
        assert!(v.is_empty(), "a cap of nothing takes nothing");
        unsafe { r.take_with_gaps(|p| got_of(p, &mut v)) };
        assert_eq!(v, samples_from(29, 3));
        assert!(r.is_empty());
    }

    #[test]
    fn a_send_blocked_then_timed_out_and_the_sends_refused_behind_it_count_every_gap_in_rx_lost_t_b11_18() {
        // emu's T-B11-18 run 2 on 0cec9687-dd, the overrun case: 1035's transmit blocked 50 ms.
        // Packet 1 (786 there) was handed to the CH394 and its SEND held under way; the 20 behind
        // it were refused (Ch394::udp_send_deferred: Busy, the closure's false), and the held SEND
        // then ended. Ended by INT_TIMEOUT (HIS 40's one loss signal of a SEND; the model now ends
        // it so) it is in Ch394::accepted_lost, and rx_lost counts all 21 the receiver never got,
        // with byte 30 bit [0]. (The model had ended it with SEND_OK: nothing the image can count.)
        let ring: Ring<{ 4 * SAMPLES * SAMPLE_BYTES }> = Ring::new();
        let c = cal(0);
        let w = Setup { ksps: 192, word: 7 };
        let mut d = Ddc0::new();
        let mut b = LaxBoard::default();
        let mut got: std::vec::Vec<u32> = std::vec::Vec::new();
        let mut slot = |d: &mut Ddc0, got: &mut std::vec::Vec<u32>| unsafe {
            d.pass_max(&mut b, &ring, &c, Some(w), true, DDC0_PER_SLOT, |p| {
                let n = u32::from_be_bytes([p[0], p[1], p[2], p[3]]);
                match n {
                    // Taken by the chip: 0 goes out; 1's SEND is held, then times out.
                    0 => {
                        got.push(n);
                        true
                    }
                    1 => true,
                    // Behind the held SEND: refused.
                    2..=21 => false,
                    _ => {
                        got.push(n);
                        true
                    }
                }
            })
        };
        let _ = slot(&mut d, &mut got);
        let (mut timeouts, sends) = (0u32, 0u32);
        for k in 0..23u32 {
            assert!(unsafe { ring.push(&numbered(k * SAMPLES as u32, SAMPLES as u32)) });
            if k == 22 {
                // The held SEND ends by TIMEOUT before packet 22's send (the board's
                // accepted_lost, read at the start of the pass: p2.rs ddc0 pass).
                timeouts += 1;
            }
            d.failed_sends(timeouts, sends);
            let _ = slot(&mut d, &mut got);
        }
        assert_eq!(got, std::vec![0, 22], "the receiver got 0 and 22: 21 numbers skipped");
        assert_eq!(d.rx_lost(), 21, "rx_lost counts every skipped number: 20 refused and the timed-out one");
        assert!(d.take_overrun(), "byte 30 bit [0] in the next status packet");
    }

    #[test]
    fn a_ddc0_slot_sends_at_most_its_cap_and_the_rest_goes_at_the_next_with_no_gap_and_no_loss() {
        // ddc::DDC0_PER_SLOT (0054, 0141): a slot puts at most one packet on the SPI whatever
        // the ring holds (spec on fw-m4's keyed budget: a pass after a full ring sent up to 8.6
        // packets, about 6.6 ms, past the 2 ms read bounds of 1027 and 1029). What the cap holds
        // back goes at the next slots, numbered on without a gap, no loss counted, and backlog
        // says when a packet's worth waits.
        assert_eq!(DDC0_PER_SLOT, 1);
        let ring: Ring<{ 4 * SAMPLES * SAMPLE_BYTES }> = Ring::new();
        let c = cal(0);
        let w = Setup { ksps: 192, word: 7 };
        let mut d = Ddc0::new();
        let mut b = LaxBoard::default();
        let mut sent: std::vec::Vec<(u32, i32)> = std::vec::Vec::new();
        let mut slot = |d: &mut Ddc0, sent: &mut std::vec::Vec<(u32, i32)>| unsafe {
            d.pass_max(&mut b, &ring, &c, Some(w), true, DDC0_PER_SLOT, |p| {
                sent.push((u32::from_be_bytes([p[0], p[1], p[2], p[3]]), s24(&p[16..19])));
                true
            })
        };
        assert!(!slot(&mut d, &mut sent), "the frame written, the reader on");
        assert!(sent.is_empty());
        // Three packets and a half wait, pushed 4 samples a DRDY.
        let all = (3 * SAMPLES + SAMPLES / 2) as u32;
        for k in (0..all).step_by(4) {
            assert!(unsafe { ring.push(&numbered(k, 4.min(all - k))) });
        }
        let mut backlog = std::vec::Vec::new();
        for _ in 0..4 {
            assert!(!slot(&mut d, &mut sent), "no loss");
            backlog.push(d.backlog(&ring));
        }
        let s = SAMPLES as i32;
        assert_eq!(sent, std::vec![(0, 0), (1, s), (2, 2 * s)], "one a slot, numbered on, samples contiguous");
        assert_eq!(backlog, std::vec![true, true, false, false], "half a packet is no backlog");
        // The other half arrives: a packet's worth waits again, and goes at the next slot.
        let rest = all + (SAMPLES / 2) as u32;
        for k in (all..rest).step_by(4) {
            assert!(unsafe { ring.push(&numbered(k, 4.min(rest - k))) });
        }
        assert!(d.backlog(&ring));
        assert!(!slot(&mut d, &mut sent));
        assert_eq!(sent.last(), Some(&(3, 3 * s)));
        assert!(!d.backlog(&ring));
        assert_eq!((d.rx_lost(), d.take_overrun(), ring.dropped()), (0, false, 0), "a cap is no loss");
        // The uncapped pass sends everything at once, as before.
        let mut e = Ddc0::new();
        let mut n = 0;
        let mut b2 = LaxBoard::default();
        let _ = unsafe { e.pass(&mut b2, &ring, &c, Some(w), true, |_| true) };
        for k in (0..all).step_by(4) {
            assert!(unsafe { ring.push(&numbered(k, 4.min(all - k))) });
        }
        let _ = unsafe { e.pass(&mut b2, &ring, &c, Some(w), true, |_| {
            n += 1;
            true
        }) };
        assert_eq!(n, 3);
    }

    #[test]
    fn a_ddc0_slot_and_what_arrives_in_it_are_out_within_the_2_ms_read_bound_at_16_mhz_0054_0141() {
        // 1447 bytes at 16 MHz is 724 us, with 7 register accesses 794 us; a 1029 read of 1455
        // bytes 728 us, with 6 accesses 788 us; a 1027 read of 357 bytes 179 us, with 6 accesses
        // 239 us. A 1029 packet arriving just after the empty check: the slot, one 1027 read, its
        // own read and the checks, 1901 us, under 2000 (spec bca3978f).
        // With P-RF-4 (the emulator keying build) byte 1443 adds 2 us and one access: 251 us.
        let hp = if crate::session::HP_TAIL.is_some() { 251 } else { 239 };
        assert_eq!((PACKET_SPI_US, DATAGRAM_SPI_US, HP_READ_US, CHECK_US), (794, 788, hp, 20));
        const { assert!(DDC0_PER_SLOT as u64 * PACKET_SPI_US + HP_READ_US + DATAGRAM_SPI_US + 4 * CHECK_US < READ_BOUND_US) };
        // Two packets in one slot would not.
        const { assert!(2 * PACKET_SPI_US + DATAGRAM_SPI_US > READ_BOUND_US) };
    }

    /// A ring with room for every loss test below, numbered samples and losses on it.
    struct Lossy {
        r: &'static Ring<{ (GAPS + 32) * SAMPLE_BYTES }>,
        k: std::rc::Rc<core::cell::Cell<u32>>,
    }

    impl Lossy {
        fn new() -> Self {
            Lossy { r: std::boxed::Box::leak(std::boxed::Box::new(Ring::new())), k: Default::default() }
        }
        /// `n` samples pushed (numbered on), true if they fit.
        fn push(&self, n: u32) -> bool {
            let ok = unsafe { self.r.push(&numbered(self.k.get(), n)) };
            self.k.set(self.k.get() + n);
            ok
        }
        /// `n` samples lost by the producer's own count (a late service).
        fn lose(&self, n: u32) {
            unsafe { self.r.push_lost(n) };
            self.k.set(self.k.get() + n);
        }
        fn take(&self) -> std::vec::Vec<Got> {
            let mut v = std::vec::Vec::new();
            unsafe { self.r.take_with_gaps(|p| got_of(p, &mut v)) };
            v
        }
        fn another(&self) -> Self {
            Lossy { r: self.r, k: self.k.clone() }
        }
    }

    #[test]
    fn gaps_holds_the_late_services_between_two_takes_and_the_full_ring_drops() {
        // fw-m2 D2: push_lost makes entries without a full ring. Two late services are more than
        // the shortest DRDY period apart: 212 within the 4 ms the ring bridges, plus 3 drops.
        assert_eq!(drdy_period_min_ns(), 18_939);
        assert_eq!(late_services_in_ms(TICK_MS * RING_TICKS), 212);
        assert!(GAPS >= late_services_in_ms(TICK_MS * RING_TICKS) + 3);
        assert_eq!(GAPS, 256);
        // GAPS late services, a DRDY pushed after each, then one take: every loss where it fell.
        let l = Lossy::new();
        assert!(l.push(10));
        let mut want = samples_from(0, 10);
        for _ in 0..GAPS {
            l.lose(2);
            want.push(Got::Lost(2));
            want.push(Got::S(l.k.get() as i32));
            assert!(l.push(1));
        }
        assert_eq!(l.take(), want);
        assert_eq!(l.r.dropped(), GAPS as u32);
    }

    #[test]
    fn an_overflow_drop_inside_a_take_is_dropped_with_everything_before_it() {
        // fw-m2 R1: the queue is full, and between the take's head load and its flag swap the
        // DRDY interrupt pushes a sample and then loses more: the entry not kept sets the overflow
        // flag. The take must drop up to that loss's head: one loss of all of it, and no sample
        // from before the loss left to come out after it.
        let l = Lossy::new();
        assert!(l.push(10));
        for _ in 0..GAPS {
            l.lose(8);
            assert!(l.push(1));
        }
        let p = l.another();
        set(&BEFORE, move || {
            assert!(p.push(1));
            p.lose(8);
        });
        // 10 + GAPS + 1 samples waiting, (GAPS + 1) × 8 lost: one loss of all of it.
        let all = 10 + 9 * (GAPS as u32 + 1);
        assert_eq!(l.take(), std::vec![Got::Lost(all)]);
        assert_eq!(l.k.get(), all);
        assert!(l.take().is_empty(), "no sample from before the loss after it");
        assert!(l.push(1));
        assert_eq!(l.take(), samples_from(all as i32, 1));
    }

    #[test]
    fn an_overflow_drop_after_the_flag_swap_waits_for_the_next_take() {
        // fw-m2 D2 (the mirror of R1): after the swap found the flag clear, the interrupt loses
        // with the queue full (the flag set at head h) and pushes (head h'). The take ends at the
        // head it read before the swap, with every kept loss in place; the next take drops from
        // there to h' as one loss. No packet gets samples across the loss.
        let l = Lossy::new();
        assert!(l.push(10));
        let mut want = samples_from(0, 10);
        for _ in 0..GAPS {
            l.lose(8);
            want.push(Got::Lost(8));
            want.push(Got::S(l.k.get() as i32));
            assert!(l.push(1));
        }
        let p = l.another();
        set(&AFTER, move || {
            p.lose(5);
            assert!(p.push(1));
        });
        assert_eq!(l.take(), want, "up to the head read before the swap");
        assert_eq!(l.take(), std::vec![Got::Lost(5 + 1)], "then the overflow, as one loss");
        assert!(l.take().is_empty());
        assert!(l.push(1));
        assert_eq!(l.take(), samples_from(l.k.get() as i32 - 1, 1));
    }

    #[test]
    fn with_more_losses_than_the_queue_keeps_the_next_take_drops_up_to_the_head_as_one_loss() {
        // More losses between two takes than GAPS (a take later than the ring bridges): the one
        // not kept sets the overflow flag; the next take drops everything up to the head and
        // reports one loss of all of it (the safe answer), so no packet mixes samples across a
        // loss whose place is lost.
        let l = Lossy::new();
        let cap = (GAPS + 32) as u32;
        assert!(l.push(10));
        for _ in 0..=GAPS {
            l.lose(8);
            assert!(l.push(1));
        }
        assert_eq!(l.r.dropped(), GAPS as u32 + 1);
        let all = 10 + 9 * (GAPS as u32 + 1);
        assert_eq!(l.take(), std::vec![Got::Lost(all)]);
        assert_eq!(l.k.get(), all);
        // Back to normal: the next samples come out, and losses are kept again, a full ring's
        // drop among them.
        assert!(l.push(2));
        assert_eq!(l.take(), samples_from(all as i32, 2));
        assert!(l.push(cap) && !l.push(3) && l.push(0));
        assert_eq!(l.take(), samples_from(all as i32 + 2, cap as i32), "a loss at the end waits");
        assert!(l.push(1));
        assert_eq!(l.take(), std::vec![Got::Lost(3), Got::S((all + 2 + cap + 3) as i32)]);
        // A clear with the queue overflowed counts every sample it drops and resets it.
        assert!(l.push(10));
        for _ in 0..=GAPS {
            l.lose(8);
            assert!(l.push(1));
        }
        assert_eq!(unsafe { l.r.clear() }, (10 + GAPS + 1) + 8 * (GAPS + 1));
        assert!(l.push(1));
        assert_eq!(l.take(), samples_from(l.k.get() as i32 - 1, 1), "nothing left of the overflow");
    }

    /// The shed-loss count (gate on DL1's shed path; DrdyWatch::shed): a watch started and
    /// past its warm-up, every edge on time at the nominal period with a little lateness.
    fn shed_watch(t0: u64) -> (DrdyWatch, u64) {
        let w = DrdyWatch::new();
        let p = DRDY_PERIOD_NS as u64;
        let us = |t: u64| (t / 1_000) as u32;
        assert_eq!(w.on_drdy(us(t0)), Service::Skip, "the start's first");
        for k in 1..=DRDY_GRID_WARM as u64 {
            assert_eq!(w.on_drdy(us(t0 + k * p)), Service::Skip, "the warm-up");
        }
        (w, DRDY_GRID_WARM as u64)
    }

    /// Gate's (i): against a plain reference, every block taken or counted lost, whatever the
    /// order of served, shed and missed edges (no service and no shed: an edge the vector never
    /// saw): exactly once when no edge is missed; with missed edges, each late service counts by
    /// spec d0d7f63's estimate, rounded up, at most one over (as before sheds were counted).
    #[test]
    fn every_block_is_taken_or_counted_lost_once_whatever_the_order_of_served_shed_and_missed_edges() {
        let p = DRDY_PERIOD_NS as u64;
        let us = |t: u64| (t / 1_000) as u32;
        let mut x = 0x1357_9bdfu64;
        let mut rnd = |n: u64| {
            x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            (x >> 33) % n
        };
        for run in 0..20u64 {
            let t0 = 3_000_000_000 + run * 17_777;
            let (w, mut k) = shed_watch(t0);
            let (mut taken, mut lost, mut edges) = (0u64, 0u64, 0u64);
            let (mut sheds, mut missed) = (0u64, 0u64);
            let mut last_missed = false;
            for i in 0..60_000u64 {
                k += 1;
                edges += 1;
                // A little late, at most an eighth of a period; a missed edge never twice running
                // past a few, so the grid's short path counts it (long losses: their own test).
                let t = t0 + k * p + rnd(p / 8);
                // Odd runs: served and shed edges only; even runs: some missed too.
                let what = if i + 1 == 60_000 { 0 } else { rnd(if run % 2 == 1 { 9 } else { 10 }) };
                match what {
                    0..=5 => match w.on_drdy(us(t)) {
                        Service::Take => taken += 1,
                        Service::Lost(b) => lost += b as u64,
                        Service::Skip => panic!("run {run}: a skip after the warm-up"),
                    },
                    6..=8 => {
                        let b = w.shed();
                        assert_eq!(b, 1, "a shed past the warm-up counts its block");
                        lost += b as u64;
                        sheds += 1;
                    }
                    _ if !last_missed => missed += 1,
                    _ => match w.on_drdy(us(t)) {
                        Service::Take => taken += 1,
                        Service::Lost(b) => lost += b as u64,
                        Service::Skip => panic!("run {run}: a skip after the warm-up"),
                    },
                }
                last_missed = what >= 9 && !last_missed;
            }
            // A late service (an edge missed before it) counts by spec d0d7f63's estimate, rounded
            // up, never fewer: at most one block over its edges (blocks_in). Served and shed edges
            // are counted exactly; with no edge missed, exactly once.
            let late = w.late_services() as u64;
            assert!(taken + lost >= edges && taken + lost <= edges + late, "run {run}: {taken} taken + {lost} lost against {edges} edges ({sheds} shed, {missed} missed, {late} late)");
            if run % 2 == 1 {
                assert_eq!(missed, 0);
                assert_eq!(taken + lost, edges, "run {run}, no edge missed: every block exactly once");
            } else {
                assert!(missed > 0);
            }
            assert!(sheds > 0);
        }
    }

    /// Gate's (ii) and (iii): after a run of sheds the next service is on time (Take, the phase
    /// where the reference has it); a run of sheds past DRDY_GRID_LONG_GAP_US counts nothing by
    /// time on top; with no edge missed no service is late and gap_max_us stays one period's.
    #[test]
    fn after_sheds_the_next_service_is_on_time_and_neither_late_nor_a_long_gap() {
        let p = DRDY_PERIOD_NS as u64;
        let us = |t: u64| (t / 1_000) as u32;
        let t0 = 9_000_000_321u64;
        for sheds in [1u64, 2, 7, 63, 64, 65, 1_000, (DRDY_GRID_LONG_GAP_US as u64 * 1_000 / p) + 100] {
            let (w, mut k) = shed_watch(t0);
            let gap0 = w.gap_max_us();
            let mut counted = 0u64;
            for _ in 0..sheds {
                k += 1;
                counted += w.shed() as u64;
            }
            k += 1;
            assert_eq!(w.on_drdy(us(t0 + k * p + 300)), Service::Take, "{sheds} sheds, then on time");
            assert_eq!(counted, sheds, "each shed block once");
            assert_eq!(w.late_services(), 0, "a shed is not late");
            assert!(w.gap_max_us() <= gap0.max((p / 1_000) as u32 + 2), "no long gap from {sheds} sheds: {}", w.gap_max_us());
            // On again, on time: the grid's phase kept.
            for _ in 0..10 {
                k += 1;
                assert_eq!(w.on_drdy(us(t0 + k * p + 300)), Service::Take);
            }
        }
    }

    /// Gate's (iv): the never-served state (the start's first service, then every edge shed: a
    /// stopped cycle counter's fail-safe) counts every block after the warm-up's, so rx_lost
    /// rises; before the start nothing counts; a post-loss warm-up ending on a shed counts its
    /// edges once.
    #[test]
    fn with_every_edge_shed_after_the_first_service_every_block_past_the_warm_up_is_counted() {
        let w = DrdyWatch::new();
        assert_eq!(w.shed(), 0, "before the start's first service: the stream has not begun");
        assert_eq!(w.on_drdy(5_000_000), Service::Skip);
        let counted: u32 = (0..DRDY_GRID_WARM + 1000).map(|_| w.shed()).sum();
        assert_eq!(counted, 1000, "the warm-up's {} edges not counted, every one after", DRDY_GRID_WARM);
        // A post-loss warm-up (owed) that ends on sheds: its edges counted once, at its end.
        let p = DRDY_PERIOD_NS as u64;
        let (w, k) = shed_watch(7_000_000_000);
        let t = 7_000_000_000 + (k + 1) * p + DRDY_GRID_LONG_GAP_US as u64 * 1_000 + 5_000;
        assert!(matches!(w.on_drdy((t / 1_000) as u32), Service::Lost(_)), "a long loss: by time");
        let after: u32 = (0..DRDY_GRID_WARM).map(|_| w.shed()).sum();
        assert_eq!(after, DRDY_GRID_WARM, "the post-loss warm-up's edges, counted at its last");
        assert_eq!(w.shed(), 1, "then each shed");
    }

}
