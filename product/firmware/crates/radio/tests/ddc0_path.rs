// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The whole DDC0 path on the host, with a fake FPGA bus: session events, STREAM_STATUS, frame
//! writes, DRDY into the ring, packets out of port 1035, through session ends and takeovers (B5,
//! B6, B2.7, B11.7). It runs what p2.rs runs, `Ddc0::pass` and `Ddc0::session_event`, so it is
//! the guard for the first build with a bus permit.

use g7250_radio::ddc::{self, Ddc0, Ring, RxBoard, Setup, SAMPLES, SAMPLE_BYTES};
use g7250_radio::session::{Addr, CnC, Event, Session};
use g7250_radio::stream::{self, DdcInputs};
use g7250_safety::rx_frame::{RateFrame, RxCal};

const A: Addr = ([192, 168, 1, 5], 50000);
const B: Addr = ([192, 168, 1, 6], 50001);
const W1: u32 = 0x0ECB_1C2A; // 7.1 MHz at 122.88 MHz (B3.8)
const W2: u32 = 0x1000_0000;

/// The FPGA and its DRDY: frames written, the reader's state, and a sample counter.
struct Fake {
    frames: Vec<Setup>,
    per_drdy: usize,
    refuse: bool,
    next: i32,
}

impl RxBoard for Fake {
    fn write_frame(&mut self, w: Setup) -> bool {
        if self.refuse {
            return false;
        }
        self.frames.push(w);
        true
    }
    fn reader_start(&mut self, per_drdy: usize) {
        self.per_drdy = per_drdy;
    }
    fn reader_stop(&mut self) {
        self.per_drdy = 0;
    }
    fn reader_on(&self) -> bool {
        self.per_drdy != 0
    }
}

/// What a packet carried: owner, sequence number, first sample's I.
#[derive(Debug, PartialEq)]
struct Out {
    to: Addr,
    seq: u32,
    first: i32,
}

struct Radio {
    s: Session,
    d: Ddc0,
    fake: Fake,
    ring: Ring<{ 256 * SAMPLE_BYTES }>,
    cal: RxCal,
    out: Vec<Out>,
    now: u64,
    armed: bool,
    send_ok: bool,
    lost: bool,
    /// DDC0 offered: the FPGA bus permit and P-RX-2 in the calibration set (p2.rs ddc0_offered).
    built: bool,
    /// Keyed beside a DUC stream, and record ddc0_keyed_max (0142; p2.rs stream_status).
    keyed_beside_duc: bool,
    keyed_max_ksps: u32,
    /// DRDYs since the start, with the reader on or off (the FPGA's clock): the time of
    /// [`Radio::us`], for the keyed pause's count by time.
    drdys: u64,
}

fn s24(b: &[u8]) -> i32 {
    i32::from_be_bytes([b[0], b[1], b[2], 0]) >> 8
}

impl Radio {
    fn new() -> Self {
        // Each rate's byte 18 bits 7:6 name it, byte 23 as for the emulator's model (0060's correction).
        let r = |idx: u8| {
            let mut b = [0u8; 10];
            b[9] = idx << 6;
            Some(RateFrame { byte0: 0, bytes_9_18: b, byte23: idx })
        };
        Radio {
            s: Session::new(),
            d: Ddc0::new(),
            fake: Fake { frames: vec![], per_drdy: 0, refuse: false, next: 0 },
            ring: Ring::new(),
            // 48, 96 and 192 kS/s have a frame (index 1-3); 384 does not (P-NET-1).
            cal: RxCal { flags: 0, ddc0_offset: 1, other_word: [0; 4], word_19: [0; 4], rates: [None, r(1), r(2), r(3)] },
            out: vec![],
            now: 0,
            armed: false,
            send_ok: true,
            lost: false,
            built: true,
            keyed_beside_duc: false,
            keyed_max_ksps: 0,
            drdys: 0,
        }
    }

    /// A C&C packet, its events handled as p2.rs does for DDC0.
    fn cnc(&mut self, from: Addr, kind: CnC, p: &[u8]) -> Vec<Event> {
        self.now += 10;
        let ev = self.s.on_cnc(from, kind, p, self.now, true);
        for e in &ev {
            self.d.session_event(e);
        }
        ev.to_vec()
    }

    fn watchdog(&mut self) {
        self.now += 2000;
        if let Some(e) = self.s.tick(self.now, true, true) {
            self.d.session_event(&e);
        }
    }

    fn status(&self) -> u8 {
        stream::ddc0(&DdcInputs {
            link_ok: true,
            running: self.s.running(),
            general: self.s.general,
            ddc: self.s.ddc,
            rates: self.cal.rate_mask() & 0x07,
            ddc0_built: self.built,
            update: false,
            keyed_beside_duc: self.keyed_beside_duc,
            keyed_max_ksps: self.keyed_max_ksps,
            // Reason 16 as p2.rs stream_status computes it (0144).
            setup_waits: self.d.waits_for_safe_state(ddc::asked(self.s.ddc, self.s.ddc0_word, self.cal.rate_mask() & 0x07), !self.armed),
            duc_margin_wait: false,
        })
    }

    /// One tick of p2.rs.
    fn tick(&mut self) {
        let status = self.status();
        let want = ddc::want(status, self.s.ddc, self.s.ddc0_word);
        self.d.set_keyed_pause(ddc::keyed_pause(status), self.us());
        let owner = self.s.owner();
        let (out, ok) = (&mut self.out, self.send_ok);
        let lost = unsafe {
            self.d.pass(&mut self.fake, &self.ring, &self.cal, want, !self.armed, |p| {
                // B11.7: no packet carries samples that are not contiguous (every test here).
                let first = s24(&p[16..19]);
                for s in 0..SAMPLES {
                    assert_eq!(s24(&p[16 + 6 * s..19 + 6 * s]), first + s as i32, "packet with a gap inside, at sample {s}");
                }
                if ok {
                    out.push(Out { to: owner.unwrap(), seq: u32::from_be_bytes([p[0], p[1], p[2], p[3]]), first: s24(&p[16..19]) });
                }
                ok
            })
        };
        self.lost |= lost;
    }

    /// `n` DRDYs: while the reader is on, each pushes its samples (k, -k - 1), k counting on.
    /// The time, µs, at DRDYs 48 000 a second (ddc::DRDY_HZ).
    fn us(&self) -> u64 {
        self.drdys * 1_000_000 / ddc::DRDY_HZ as u64
    }

    fn drdy(&mut self, n: usize) {
        for _ in 0..n {
            self.drdys += 1;
            if self.fake.per_drdy == 0 {
                continue;
            }
            let mut b = vec![];
            for _ in 0..self.fake.per_drdy {
                let k = self.fake.next;
                self.fake.next += 1;
                b.extend_from_slice(&k.to_be_bytes()[1..]);
                b.extend_from_slice(&(-k - 1).to_be_bytes()[1..]);
            }
            unsafe { self.ring.push(&b) };
        }
    }

    /// Enough DRDYs and ticks for `packets` more packets at the reader's rate, ticking every 16
    /// DRDYs; a sample or few past the last packet stay in the packer.
    fn stream(&mut self, packets: usize) {
        let per = self.fake.per_drdy.max(1);
        let drdys = (packets * SAMPLES).div_ceil(per);
        for _ in 0..drdys / 16 {
            self.drdy(16);
            self.tick();
        }
        self.drdy(drdys % 16);
        self.tick();
    }

    fn take_out(&mut self) -> Vec<Out> {
        std::mem::take(&mut self.out)
    }
}

fn ddc_packet(enable: bool, ksps: u16) -> Vec<u8> {
    let mut p = vec![0u8; 1444];
    p[7] = enable as u8;
    p[18..20].copy_from_slice(&ksps.to_be_bytes());
    p[22] = 24;
    p
}

fn general() -> Vec<u8> {
    let mut p = vec![0u8; 60];
    p[37] = 0x08; // phase word (B3.8)
    p[38] = 0x01; // hardware timer
    p
}

fn hp(run: bool, word: u32) -> Vec<u8> {
    let mut p = vec![0u8; 1444];
    p[4] = run as u8;
    p[9..13].copy_from_slice(&word.to_be_bytes());
    p
}

/// Owner A set up at 192 kS/s on 7.1 MHz, its first frame written, the reader on.
fn streaming() -> Radio {
    let mut r = Radio::new();
    r.cnc(A, CnC::General, &general());
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 192));
    r.tick();
    assert!(r.fake.frames.is_empty(), "no frame and no reader before the run bit (T-B6-01)");
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    assert_eq!(r.status(), stream::RUNNING);
    r.tick();
    assert_eq!(r.fake.frames, vec![Setup { ksps: 192, word: W1 }]);
    assert_eq!(r.fake.per_drdy, 4, "192 kS/s: 4 samples per DRDY (HIS 80)");
    r
}

#[test]
fn before_p_rx_2_no_ddc0_packet_is_sent_b6_1_e() {
    // B6.1-e: without the bus permit or P-RX-2 (DDC0 not offered) a session that asks for DDC0
    // reads reason 2 and gets no frame, no reader and no packet, however long it runs.
    let mut r = Radio::new();
    r.built = false;
    r.cnc(A, CnC::General, &general());
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 192));
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    assert_eq!(r.status(), 2, "reason 2: not offered");
    for _ in 0..10 {
        r.tick();
    }
    assert!(r.fake.frames.is_empty(), "no frame written");
    assert_eq!(r.fake.per_drdy, 0, "no reader");
    r.stream(3);
    assert!(r.take_out().is_empty(), "no DDC0 packet");
}

#[test]
fn ddc0_streams_to_the_owner_in_order_with_its_port_counter() {
    let mut r = streaming();
    r.stream(3);
    let out = r.take_out();
    assert_eq!(out.len(), 3);
    for (n, o) in out.iter().enumerate() {
        assert_eq!((o.to, o.seq, o.first), (A, n as u32, (n * SAMPLES) as i32));
    }
    assert!(!r.lost);
    assert_eq!(r.fake.frames.len(), 1, "no frame written while nothing changes");
}

#[test]
fn a_retune_waits_for_the_safe_state_and_a_rate_change_drops_the_partial_packet() {
    let mut r = streaming();
    r.stream(1);
    r.take_out();
    // 240 samples were read for the first packet: 2 wait in the packer.
    assert_eq!(r.fake.next, 240);
    r.tick();
    // Half a packet in the ring, then a retune while armed: no frame, the reader stops, the
    // ring is cleared (no sample of the old frequency goes out after the change).
    r.drdy(30);
    r.armed = true;
    r.cnc(A, CnC::HighPriority, &hp(true, W2));
    r.tick();
    assert_eq!(r.fake.frames.len(), 1);
    assert_eq!(r.fake.per_drdy, 0);
    assert!(r.ring.is_empty());
    r.drdy(100);
    assert!(r.ring.is_empty(), "the reader is off while the frame waits");
    // Safe again: the frame for W2, the reader back at 4 per DRDY.
    r.armed = false;
    r.tick();
    assert_eq!(r.fake.frames.last(), Some(&Setup { ksps: 192, word: W2 }));
    let at = r.fake.next;
    assert_eq!(at, 360, "the reader was off while the frame waited");
    r.stream(1);
    let out = r.take_out();
    // B11.7 (spec 568d4f0): the retune discarded, at the host's command, the 2 samples the
    // packer held (238, 239) and the 120 the ring held (240-359): 122 samples, one packet's
    // worth rounded up, so number 1 is skipped. The packet after it starts at 360, with nothing
    // of the old frequency in it (every packet's samples are contiguous, checked in tick), and
    // no overrun is reported: the loss was the host's command, not unintended.
    assert_eq!(out.iter().map(|o| (o.seq, o.first)).collect::<Vec<_>>(), [(2, 360)]);
    assert!(!r.lost, "no byte 30 bit [0] for a retune");
    // A rate change to 48 kS/s, the same rule: 2 samples in the packer (598, 599) and 40 in the
    // ring (600-639) make one packet's worth: number 3 is skipped; 1 sample per DRDY after it.
    r.drdy(10);
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 48));
    r.tick();
    assert_eq!(r.fake.frames.last(), Some(&Setup { ksps: 48, word: W2 }));
    assert_eq!(r.fake.per_drdy, 1);
    let first = r.fake.next;
    assert_eq!(first, 640);
    r.stream(1);
    let out = r.take_out();
    assert_eq!((out[0].seq, out[0].first), (4, first), "a packet never mixes two rates (B6.5, B2.7); number 3 skipped (B11.7)");
    assert!(!r.lost, "no byte 30 bit [0] for a rate change");
    // A rate P-RX-2 has no frame for (384, T-B6-10): reason 3, DDC0 stops, nothing written.
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 384));
    assert_eq!(r.status(), 3);
    r.tick();
    assert_eq!(r.fake.per_drdy, 0);
    assert_eq!(r.fake.frames.last(), Some(&Setup { ksps: 48, word: W2 }));
    // A valid rate resumes it; the counter does not restart (T-B6-24). A resume after a stop
    // that kept the counter skips nothing, also at a new rate (B11.7, spec 5c48f8e): the next
    // number, 5, and no bit 0.
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 96));
    r.tick();
    let first = r.fake.next;
    r.stream(1);
    let out = r.take_out();
    assert_eq!((out[0].seq, out[0].first), (5, first), "the next number, no skip");
    assert!(!r.lost, "no byte 30 bit [0] for a resume");
    assert_eq!(r.d.rx_lost(), 0, "a retune and a rate change are no loss for GET_STATS rx_lost (0130; T-B11-18)");
}

#[test]
fn a_stop_ends_ddc0_and_a_restart_starts_its_counter_at_zero() {
    let mut r = streaming();
    r.stream(2);
    r.take_out();
    r.drdy(20);
    r.cnc(A, CnC::HighPriority, &hp(false, W1));
    assert_eq!(r.status(), 9);
    r.tick();
    assert_eq!(r.fake.per_drdy, 0, "the reader stops with the session (T-B6-14)");
    assert!(r.ring.is_empty());
    r.drdy(200);
    r.tick();
    assert!(r.take_out().is_empty(), "nothing after a stop");
    // Restart by A: its RX settings carry over (B5.4), the frame is still in force (no new
    // write), and after a stop the counter starts at 0 (B2.7).
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    r.tick();
    assert_eq!(r.fake.frames.len(), 1, "the frame is still in force: no new write");
    assert_eq!(r.fake.per_drdy, 4, "the reader is back on");
    let first = r.fake.next;
    r.stream(1);
    let out = r.take_out();
    assert_eq!((out[0].seq, out[0].first), (0, first), "counter from 0, no sample from before the stop");
}

/// Decision 0132 (B5.4 "Bound on the stop"; T-B6-14, T-B5-08): no DDC0 packet later than 100 ms
/// after the stop. The firmware's longest path from the stop's receipt to its last DDC0 packet:
/// the stop waits in the 1027 socket at most until the next check of 1027 (at least every 2 ms
/// while a session runs, B2.3 "High Priority bursts", 0054; GET_STATS hp_gap_max_us), and the
/// session ends inside that read, before any later send. So the first pass after it sends
/// nothing: not the partial packet, and not the samples still waiting in the ring, whatever their
/// number. No sample is counted lost either (rx_lost, 0130, f63c927). The same holds when the
/// watchdog's standby or a link loss ends the session (B5.6, B5.8): the session tick that ends it
/// runs before the pass. The board sends a DDC0 packet only to `Session::owner`, which the end
/// clears at once.
#[test]
fn no_ddc0_packet_after_a_stop_the_standby_or_a_link_loss_the_first_pass_sends_nothing_0132() {
    use g7250_radio::session::EndReason;
    for end in [EndReason::Stop, EndReason::Watchdog, EndReason::LinkDown] {
        let mut r = streaming();
        r.stream(2);
        r.take_out();
        // A partial packet in the packer and a full packet's worth waiting in the ring.
        r.drdy(30);
        r.tick();
        r.drdy(62);
        assert!(r.ring.len() / SAMPLE_BYTES >= SAMPLES, "{end:?}: a whole packet waits");
        let lost_before = r.d.rx_lost();
        let ev = match end {
            EndReason::Stop => r.cnc(A, CnC::HighPriority, &hp(false, W1)),
            _ => {
                r.now += 1_100;
                let e = r.s.tick(r.now, true, end != EndReason::LinkDown).expect("the session ends");
                r.d.session_event(&e);
                vec![e]
            }
        };
        assert!(matches!(ev.as_slice(), [Event::Ended { reason, .. }] if *reason == end), "{end:?}: {ev:?}");
        assert_eq!((r.s.owner(), r.s.register_destination()), (None, None), "{end:?}: no destination left for a stream or a push");
        // The first pass after the end, with a DRDY still coming: nothing goes out (the rig's send
        // would panic without an owner), and the reader is off.
        r.drdy(1);
        r.tick();
        assert!(r.take_out().is_empty(), "{end:?}: no packet after the end");
        assert_eq!(r.fake.per_drdy, 0, "{end:?}: the reader is off");
        assert!(r.ring.is_empty(), "{end:?}: the waiting samples are discarded");
        r.drdy(200);
        r.tick();
        assert!(r.take_out().is_empty(), "{end:?}: and none later");
        assert!(!r.lost, "{end:?}: a stop is no loss (no byte 30 bit 0)");
        assert_eq!(r.d.rx_lost(), lost_before, "{end:?}: nor a count in rx_lost");
    }
}

/// B11.7 (spec b7d6d47, which narrows f4f38b4): a ring overflow while DDC0 streams, absorbed by
/// the key or unkey frame's clear or by a frame write at a retune, is an unintended loss: byte 30
/// bit [0] and rx_lost, as the packets the lost samples would have filled. The key frame's own
/// pause, with the reader stopped, is the sequence's planned discard: the number skips at least
/// once, without bit [0] (7421728). Absorbed by a stop of DDC0 (the Idle path) it is no loss
/// (spec d8a4468e): no bit [0], no rx_lost, and the resume skips nothing.
#[test]
fn a_ring_overflow_absorbed_by_a_key_frame_or_retune_clear_is_a_loss_by_a_stop_none_b7d6d47_d8a4468e() {
    // At 192 kS/s (4 per DRDY) the ring holds 64 DRDYs: 74 without a pass drop 10 (40 samples).
    // Returns the number of the last packet sent before it.
    let overflow = |r: &mut Radio| -> u32 {
        r.stream(1);
        r.tick();
        assert!(!r.lost);
        let last = r.take_out().last().map(|o| o.seq).expect("a packet before the overflow");
        r.drdy(74);
        last
    };

    // The key sequence: armed, the key frame stops the reader (keyseq::write_key_frame), and the
    // next pass clears the ring and restarts it. The overflow before it is a loss.
    let mut r = streaming();
    let last = overflow(&mut r);
    let before = r.d.rx_lost();
    r.armed = true;
    r.fake.reader_stop();
    r.tick();
    assert_eq!(r.fake.per_drdy, 4, "the reader is back");
    assert!(r.ring.is_empty());
    assert!(r.lost, "the overflow ran with the reader on: byte 30 bit [0]");
    assert_eq!(r.d.rx_lost(), before + 1, "and rx_lost, 40 samples: one packet's worth");
    r.lost = false;
    let first = r.fake.next;
    r.stream(1);
    let out = r.take_out();
    assert_eq!(out[0].first, first, "the next packet starts after the pause");
    assert!(out[0].seq >= last + 2, "the number still skips: {last} then {}", out[0].seq);
    // The key frame's pause alone (no overflow): the skip, no bit [0], no rx_lost.
    let mut r = streaming();
    r.stream(1);
    r.tick();
    let last = r.take_out().last().map(|o| o.seq).unwrap();
    let before = r.d.rx_lost();
    r.armed = true;
    r.drdy(10);
    r.fake.reader_stop();
    r.tick();
    r.stream(1);
    let out = r.take_out();
    assert!(out[0].seq >= last + 2, "the pause skips: {last} then {}", out[0].seq);
    assert!(!r.lost, "the sequence's own discard: no byte 30 bit [0]");
    assert_eq!(r.d.rx_lost(), before, "and no rx_lost");

    // The same overflow, absorbed by a retune's frame write: an unintended loss.
    let mut r = streaming();
    overflow(&mut r);
    let before = r.d.rx_lost();
    r.cnc(A, CnC::HighPriority, &hp(true, W2));
    r.tick();
    assert_eq!(r.fake.frames.last(), Some(&Setup { ksps: 192, word: W2 }));
    assert!(r.lost, "byte 30 bit [0] for the overflow");
    assert_eq!(r.d.rx_lost(), before + 1, "40 lost samples: one packet's worth");

    // Absorbed by the stop's clear (the Idle path): no loss (B11.7, Table M-6 rx_lost; spec
    // d8a4468e): no byte 30 bit [0] now or at the resume, no rx_lost, and the run after it
    // starts its counter at 0 (B2.7) with nothing skipped.
    let mut r = streaming();
    overflow(&mut r);
    let before = r.d.rx_lost();
    r.cnc(A, CnC::HighPriority, &hp(false, W1));
    r.tick();
    assert!(r.ring.is_empty());
    assert!(!r.lost, "a stop is no loss: no byte 30 bit [0]");
    assert_eq!(r.d.rx_lost(), before, "and no rx_lost");
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    r.tick();
    assert!(!r.lost, "nor at the resume");
    r.stream(1);
    let out = r.take_out();
    assert_eq!(out[0].seq, 0, "the run after the stop starts at 0 (B2.7), nothing skipped");
    assert_eq!(r.d.rx_lost(), before);

    // An overflow before the key sequence began and one after it (with the reader still running)
    // are both losses (spec b7d6d47, which replaces fw-m2's P1 split by the hold's mark): the key
    // frame's clear absorbs 80 samples, bit 0 and one packet's worth in rx_lost.
    let mut r = streaming();
    r.stream(1);
    r.tick();
    r.take_out();
    r.drdy(74);
    r.drdy(10);
    let before = r.d.rx_lost();
    r.armed = true;
    r.fake.reader_stop();
    r.tick();
    assert!(r.lost, "byte 30 bit [0] for both overflows");
    assert_eq!(r.d.rx_lost(), before + 1, "rx_lost for all 80 samples: one packet's worth");
}

/// DDC0 during a key sequence that runs over passes (fw-m3's 1f205077: no spin in the net task;
/// fw-m4's settle note, part 2). While armed the pass writes no frame (rf_safe false), and over
/// a settle's length of passes the ring drains as usual: no loss, consecutive numbers. The key
/// frame then stops the reader; the next pass discards the ring and the partial packet and skips
/// at least one number without byte 30 bit [0] and without rx_lost (B11.7, spec 7421728,
/// f4f38b4). A stalled pass during the sequence that overruns the ring before the key frame's
/// clear ran with the reader on, so it is an unintended loss: bit [0] and rx_lost (spec
/// b7d6d47).
#[test]
fn ddc0_during_a_key_sequence_over_passes_drains_then_skips_once_at_the_key_frame() {
    let hold_then_settle = |r: &mut Radio| -> u32 {
        r.stream(1);
        r.tick();
        let last = r.take_out().last().map(|o| o.seq).expect("a packet before the key");
        r.armed = true;
        last
    };

    let mut r = streaming();
    let last = hold_then_settle(&mut r);
    let frames = r.fake.frames.len();
    let lost_before = r.d.rx_lost();
    // The settle over passes: 40 passes of 16 DRDYs (about 13 ms at 48 kHz), each with its pass.
    for _ in 0..40 {
        r.drdy(16);
        r.tick();
    }
    let out = r.take_out();
    assert!(!out.is_empty());
    for (k, o) in out.iter().enumerate() {
        assert_eq!(o.seq, last + 1 + k as u32, "consecutive numbers while the key sequence runs over passes");
    }
    assert!(!r.lost, "no loss during the settle");
    assert_eq!(r.fake.frames.len(), frames, "no frame write while armed (rf_safe false)");
    // The key frame (keyseq::write_key_frame, FpgaTxEnable): the reader stopped and left off.
    let before_key = out.last().unwrap().seq;
    r.drdy(10);
    r.fake.reader_stop();
    r.tick();
    assert_eq!(r.fake.per_drdy, 4, "the pass restarts the reader");
    assert!(r.ring.is_empty());
    let first = r.fake.next;
    r.stream(1);
    let out = r.take_out();
    assert_eq!(out[0].first, first, "the next packet starts after the key frame's pause");
    assert!(out[0].seq >= before_key + 2, "at least one number skipped: {before_key} then {}", out[0].seq);
    assert!(!r.lost, "a planned discard: no byte 30 bit [0]");
    assert_eq!(r.d.rx_lost(), lost_before, "and no rx_lost");

    // The twin: one stalled pass during the sequence overruns the ring (64 DRDYs fit, 10 dropped:
    // 40 samples) right before the key frame's clear.
    let mut r = streaming();
    hold_then_settle(&mut r);
    r.drdy(16);
    r.tick();
    let lost_before = r.d.rx_lost();
    r.drdy(74);
    r.fake.reader_stop();
    r.tick();
    assert!(r.lost, "a slow pass's overflow: byte 30 bit [0]");
    assert_eq!(r.d.rx_lost(), lost_before + 1, "and rx_lost, one packet's worth");
}

#[test]
fn after_a_stop_the_reader_comes_back_without_a_new_frame() {
    // The engine streams at once when the frame in the FPGA is the set-up in force; the reader
    // must then be on again.
    let mut r = streaming();
    r.cnc(A, CnC::HighPriority, &hp(false, W1));
    r.tick();
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    r.tick();
    r.stream(1);
    let out = r.take_out();
    assert_eq!(out.len(), 1, "DDC0 resumes after a stop and run (T-B5-17: after a stop and run the counters start at 0)");
    assert_eq!(out[0].seq, 0);
}

#[test]
fn a_watchdog_standby_keeps_the_counter_and_a_takeover_restarts_it_for_the_new_owner() {
    let mut r = streaming();
    r.stream(2);
    r.take_out();
    r.watchdog();
    assert!(!r.s.running());
    r.tick();
    // Restart by the same host with its keepalive: counters go on (T-B5-17).
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    r.tick();
    r.stream(1);
    let out = r.take_out();
    assert_eq!((out.len(), out[0].to, out[0].seq), (1, A, 2));
    // B takes over with a High Priority packet alone: A's DDC0 settings stay (A2.4 step 4), the
    // stream goes to B from the next packet, its counter from 0 (B2.7).
    r.cnc(B, CnC::HighPriority, &hp(true, W1));
    assert_eq!(r.status(), stream::RUNNING);
    r.tick();
    r.stream(1);
    let out = r.take_out();
    assert_eq!((out[0].to, out[0].seq), (B, 0));
    assert_eq!(r.fake.frames.len(), 1, "same rate and frequency: no new frame");
    // Another host after a standby starts with no DDC0 settings: reason 1 (T-B5-18).
    r.watchdog();
    r.tick();
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    assert_eq!(r.status(), 1);
    r.tick();
    assert_eq!(r.fake.per_drdy, 0);
}

#[test]
fn a_takeover_with_a_new_frequency_starts_the_new_owners_counter_at_zero_b2_7() {
    // fw-m2 F1: a takeover restarts the counter (B2.7) and its new set-up needs a frame; that
    // frame skips nothing (B11.7, spec 5c48f8e), so B's first packet is number 0, not 1, with
    // nothing of A's partial packet in it.
    let mut r = streaming();
    r.stream(2);
    r.take_out();
    r.drdy(10);
    r.cnc(B, CnC::HighPriority, &hp(true, W2));
    assert_eq!(r.status(), stream::RUNNING);
    r.tick();
    assert_eq!(r.fake.frames.last(), Some(&Setup { ksps: 192, word: W2 }));
    let first = r.fake.next;
    r.stream(1);
    let out = r.take_out();
    assert_eq!((out[0].to, out[0].seq, out[0].first), (B, 0, first));
    assert!(!r.lost);
}

/// fw-m2 F2: the reader was off for a set-up that did not get its frame, and the host went back
/// to the frame in force: the samples of that time were discarded at the host's command, so the
/// partial packet is dropped and at least one number skipped, without byte 30 bit [0] (B11.7,
/// spec 77683fe). The tick checks that no packet has a gap inside.
fn back_to_the_frame_in_force(r: &mut Radio, away: impl FnOnce(&mut Radio)) {
    r.stream(1);
    let last = r.take_out().last().unwrap().seq;
    r.drdy(30);
    away(r);
    assert_eq!(r.fake.per_drdy, 0, "the reader is off");
    assert!(r.take_out().is_empty());
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    r.tick();
    assert_eq!(r.fake.per_drdy, 4, "the frame in force streams again, no new frame");
    let first = r.fake.next;
    r.stream(1);
    let out = r.take_out();
    // 2 samples in the packer and 120 cleared from the ring: one packet's worth, one skipped.
    assert_eq!((out[0].seq, out[0].first), (last + 2, first), "the partial packet dropped, one number skipped");
    assert!(!r.lost, "no byte 30 bit [0]: the host's command");
}

#[test]
fn a_retune_that_waits_for_the_safe_state_and_goes_back_drops_the_partial_packet_and_skips() {
    let mut r = streaming();
    let frames = r.fake.frames.len();
    back_to_the_frame_in_force(&mut r, |r| {
        r.armed = true;
        r.cnc(A, CnC::HighPriority, &hp(true, W2));
        r.tick();
        r.drdy(10);
        r.tick();
    });
    assert_eq!(r.fake.frames.len(), frames, "W2 was never written");
}

#[test]
fn a_frame_write_that_fails_and_goes_back_drops_the_partial_packet_and_skips() {
    let mut r = streaming();
    let frames = r.fake.frames.len();
    back_to_the_frame_in_force(&mut r, |r| {
        r.fake.refuse = true;
        r.cnc(A, CnC::HighPriority, &hp(true, W2));
        r.tick();
        r.fake.refuse = false;
    });
    assert_eq!(r.fake.frames.len(), frames, "W2 was never written");
}

#[test]
fn a_loss_right_before_a_session_end_does_not_reach_the_next_session_s_first_status_packet_f1() {
    // fw-m4's F1: byte 30 bit [0] (DDC0 data lost since the last status packet, B11.7) was taken
    // only by a status packet, so a loss right before a stop showed in the next session's first
    // one. Ddc0 now keeps the flag and clears it at Event::Ended (B11.7, B2.7).
    let mut r = streaming();
    r.send_ok = false;
    r.stream(1);
    r.send_ok = true;
    assert!(r.d.take_overrun(), "within a session the next status packet reports the loss");
    assert!(!r.d.take_overrun(), "and the one after it is clear");
    // A loss, then the owner's stop: the session ends and its loss with it.
    r.send_ok = false;
    r.stream(1);
    r.send_ok = true;
    let ev = r.cnc(A, CnC::HighPriority, &hp(false, W2));
    assert!(matches!(ev.as_slice(), [Event::Ended { .. }]), "{ev:?}");
    assert!(!r.d.take_overrun(), "no bit 0 carried past the stop");
    // The same at a watchdog end.
    let mut r = streaming();
    r.send_ok = false;
    r.stream(1);
    r.send_ok = true;
    r.watchdog();
    assert!(!r.s.running());
    assert!(!r.d.take_overrun(), "no bit 0 carried past the watchdog's end");
}

#[test]
fn lost_data_is_reported_and_a_refused_frame_is_tried_again() {
    let mut r = streaming();
    // A full ring drops DRDYs (256 samples fit): reported once, on the next pass (B11.7).
    r.drdy(100);
    r.tick();
    assert!(r.lost);
    r.lost = false;
    r.stream(1);
    assert!(!r.lost);
    // A packet the CH394 does not take.
    r.send_ok = false;
    r.stream(1);
    assert!(r.lost);
    r.send_ok = true;
    // A frame the bus refuses: not counted as written, the reader stays off, asked again.
    r.fake.refuse = true;
    r.cnc(A, CnC::HighPriority, &hp(true, W2));
    r.tick();
    r.tick();
    assert_eq!(r.fake.per_drdy, 0);
    r.fake.refuse = false;
    r.tick();
    assert_eq!(r.fake.frames.last(), Some(&Setup { ksps: 192, word: W2 }));
    assert_eq!(r.fake.per_drdy, 4);
}

fn ddc_packet_size(ksps: u16, size: u8) -> Vec<u8> {
    let mut p = ddc_packet(true, ksps);
    p[22] = size;
    p
}

/// T-B6-10, with P-RX-2 set (target:host): a DDC0 rate outside `ddc_rates` (768 and 1536
/// among them) stops DDC0, is not clamped, and is reported in STREAM_STATUS (reason 3); a valid
/// rate resumes it (B6.7; Table B8-3; 0042).
#[test]
fn t_b6_10_a_rate_outside_ddc_rates_stops_ddc0_unclamped_and_a_valid_rate_resumes_it() {
    let mut r = streaming();
    r.stream(1);
    r.take_out();
    // ddc_rates here: 48, 96, 192 (P-RX-2 has frames for those; 384 is not offered).
    for bad in [384u16, 768, 1536, 0, 100, 191] {
        r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, bad));
        assert_eq!(r.status(), 3, "{bad} kS/s: reason 3");
        let frames = r.fake.frames.len();
        r.drdy(200);
        r.tick();
        assert_eq!(r.fake.per_drdy, 0, "{bad} kS/s: DDC0 stopped");
        assert_eq!(r.fake.frames.len(), frames, "{bad} kS/s: no frame for a nearby rate (not clamped)");
        r.drdy(500);
        r.tick();
        assert!(r.take_out().is_empty(), "{bad} kS/s: no packet");
    }
    // The previous rate is not kept either: a valid rate resumes at that rate.
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 96));
    assert_eq!(r.status(), stream::RUNNING);
    r.tick();
    assert_eq!(r.fake.frames.last(), Some(&Setup { ksps: 96, word: W1 }));
    assert_eq!(r.fake.per_drdy, 2);
    r.stream(1);
    assert_eq!(r.take_out().len(), 1);
}

/// T-B6-18, with P-RX-2 set (target:host): a sample size other than 0 or 24 stops DDC0 with
/// reason 4; 0 is read as 24 (Table B6-2 byte 22; B8-3).
#[test]
fn t_b6_18_a_sample_size_other_than_0_or_24_stops_ddc0_with_a_reason() {
    let mut r = streaming();
    for bad in [16u8, 32, 8, 23, 25, 255] {
        r.cnc(A, CnC::DdcSpecific, &ddc_packet_size(192, bad));
        assert_eq!(r.status(), 4, "size {bad}: reason 4");
        r.tick();
        assert_eq!(r.fake.per_drdy, 0, "size {bad}: DDC0 stopped");
        r.drdy(500);
        r.tick();
        assert!(r.take_out().is_empty(), "size {bad}: no packet");
    }
    for good in [0u8, 24] {
        r.cnc(A, CnC::DdcSpecific, &ddc_packet_size(192, good));
        assert_eq!(r.status(), stream::RUNNING, "size {good} runs");
        r.tick();
        assert_eq!(r.fake.per_drdy, 4);
        r.stream(1);
        let out = r.take_out();
        assert_eq!(out.len(), 1, "size {good}: 24-bit packets");
    }
}

#[test]
fn after_a_link_loss_ddc0_resumes_at_its_rate_and_frequency_with_the_counter_going_on_t_b5_17() {
    // T-B5-17, its link-loss half (B5.4, B2.7): A streams DDC0 at 192 kS/s on 7.1 MHz; the link
    // goes down (the session ends, LinkDown) and comes back; A's High Priority keepalive with run
    // = 1 restarts the session: DDC0 resumes at the same set-up with no new frame written, the
    // reader back on at 192 kS/s, and the port 1035 counter going on from before the loss.
    let mut r = streaming();
    r.stream(2);
    let before = r.take_out();
    assert_eq!(before.iter().map(|o| o.seq).collect::<Vec<_>>(), [0, 1]);
    r.now += 10;
    if let Some(e) = r.s.tick(r.now, true, false) {
        r.d.session_event(&e);
    }
    assert!(!r.s.running(), "the link loss ends the session");
    r.tick();
    assert_eq!(r.fake.per_drdy, 0, "the reader stops with the session");
    r.drdy(200);
    r.tick();
    assert!(r.take_out().is_empty(), "nothing while the link is down");
    // The link is back: A's keepalive, run = 1 unchanged.
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    assert_eq!(r.status(), stream::RUNNING);
    r.tick();
    assert_eq!(r.fake.frames, vec![Setup { ksps: 192, word: W1 }], "the same set-up: no new frame");
    assert_eq!(r.fake.per_drdy, 4, "192 kS/s again");
    let first = r.fake.next;
    r.stream(1);
    let out = r.take_out();
    assert_eq!((out.len(), out[0].to, out[0].seq), (1, A, 2), "the counter goes on");
    assert_eq!(out[0].first, first, "no sample from before the loss");
}

#[test]
fn packets_the_ch394_does_not_take_are_lost_whole_the_gap_shows_in_the_sequence_numbers_and_status_byte_30_bit_0_is_set_t_b11_05() {
    // T-B11-05, the RX overrun of B11.7 (B11.6 "Outgoing"): two DDC0 packets the CH394 does not
    // take (its transmit buffer full) are dropped whole and still use their sequence numbers,
    // so the host sees 0, 1, 4, 5; the packet after the loss starts where the lost ones ended
    // (no partial packet, nothing of the lost ones later); the next High Priority status packet
    // has byte 30 bit [0] set, and the one after it clear.
    let mut r = streaming();
    r.stream(2);
    r.send_ok = false;
    r.stream(2);
    let lost = std::mem::take(&mut r.lost);
    assert!(lost, "the loss is reported");
    r.send_ok = true;
    r.stream(2);
    assert!(!r.lost, "nothing lost after it");
    let got: Vec<(u32, i32)> = r.take_out().iter().map(|o| (o.seq, o.first)).collect();
    let s = SAMPLES as i32;
    assert_eq!(got, [(0, 0), (1, s), (4, 4 * s), (5, 5 * s)], "whole packets lost, their numbers skipped");
    assert_eq!(r.d.rx_lost(), 2, "GET_STATS rx_lost: the two packets out of the numbers (0130; T-B11-18)");
    // As p2.rs: the flag goes into the next status packet and is taken (B11.7).
    use g7250_radio::telemetry::{status_packet, StatusInputs};
    let mut flag = lost;
    let b = status_packet(&StatusInputs { ddc_lost: core::mem::take(&mut flag), ..Default::default() });
    assert_eq!(b[30] & 1, 1, "byte 30 bit [0] set after the loss");
    let b = status_packet(&StatusInputs { ddc_lost: core::mem::take(&mut flag), ..Default::default() });
    assert_eq!(b[30] & 1, 0, "and clear in the next one");
}

#[test]
fn samples_the_full_ring_drops_cost_the_packet_they_fall_in_and_show_as_a_gap_b11_7_t_b11_05() {
    // B11.7 "RX samples lost before packing" (spec 09c2c4d), through the tick as p2.rs runs it:
    // at 192 kS/s (4 samples per DRDY) and a ring of 256 samples, the tick stalls while 74
    // DRDYs come: 64 fit, 10 (samples 496..536) are dropped. Packets 0 and 1 go out whole; the
    // 20 samples after packet 1 (476..496) and the 40 lost would have filled one packet, so
    // number 2 is skipped and the next packet is number 3, starting with sample 536. Every
    // packet's samples are contiguous (checked in tick), and the loss is reported.
    let mut r = streaming();
    r.stream(1); // 240 samples: packet 0 (0..238), 2 waiting
    assert_eq!(r.take_out().iter().map(|o| (o.seq, o.first)).collect::<Vec<_>>(), [(0, 0)]);
    assert!(!r.lost);
    r.drdy(74); // the tick stalls: 64 DRDYs fit, 10 are dropped
    assert_eq!(r.fake.next, 240 + 74 * 4);
    r.tick();
    assert!(r.lost, "the loss is reported at once (byte 30 bit [0])");
    r.lost = false;
    let s = SAMPLES as i32;
    // (The loss is reported once: the passes that hand it over below do not report it again.)
    assert_eq!(r.take_out().iter().map(|o| (o.seq, o.first)).collect::<Vec<_>>(), [(1, s)], "packet 1 is whole, before the loss");
    // The next DRDYs after the stall: the loss first, then the samples after it.
    r.stream(2);
    let got: Vec<(u32, i32)> = r.take_out().iter().map(|o| (o.seq, o.first)).collect();
    assert_eq!(got, [(3, 536), (4, 536 + s)], "number 2 skipped; the next packet starts with the first sample after the loss");
    assert!(!r.lost, "one loss, one report: not again where it is handed over");
    assert_eq!(r.d.rx_lost(), 1, "GET_STATS rx_lost: number 2 (0130; T-B11-18)");
    // The rounding for longer losses (several packets' worth) is pinned in ddc.rs's tests.
}

#[test]
fn clearing_byte_7_bit_0_stops_ddc0_and_setting_it_resumes_t_b6_13() {
    // T-B6-13 (B6.5), end to end: the DDC-specific enable cleared: reason 1, the reader stops, no
    // packet; set again: running, the reader on, packets to the owner again.
    let mut r = streaming();
    r.stream(2);
    assert_eq!(r.take_out().len(), 2);
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(false, 192));
    assert_eq!(r.status(), 1);
    r.tick();
    assert_eq!(r.fake.per_drdy, 0, "the reader stopped");
    r.drdy(200);
    r.tick();
    assert!(r.take_out().is_empty(), "no DDC0 data while cleared");
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 192));
    assert_eq!(r.status(), stream::RUNNING);
    r.tick();
    assert_eq!(r.fake.per_drdy, 4, "the reader on again");
    r.stream(2);
    let out = r.take_out();
    assert_eq!(out.len(), 2, "resumed");
    assert!(out.iter().all(|o| o.to == A));
}

/// `r` with a General packet whose byte `at` is `v` (phase word and timer kept).
fn general_with(r: &mut Radio, at: usize, v: u8) {
    let mut g = general();
    g[at] |= v;
    r.cnc(A, CnC::General, &g);
}

#[test]
fn a_byte_39_format_not_offered_stops_ddc0_with_reason_5_also_before_p_rx_2_t_b6_19() {
    // T-B6-19 (Table B8-3 order; 0042; B11.2): byte 39 asking for another format (any bit but 0
    // and 2) stops DDC0 with reason 5, before P-RX-2 too; 0, 0x01, 0x04 and 0x05 stream.
    for v in [0x02u8, 0x08, 0x10, 0x20, 0x40, 0x80, 0x03, 0x06] {
        let mut r = streaming();
        r.stream(1);
        r.take_out();
        general_with(&mut r, 39, v);
        assert_eq!(r.status(), 5, "byte 39 {v:#04x}");
        r.tick();
        assert_eq!(r.fake.per_drdy, 0, "{v:#04x}: stopped");
        r.drdy(200);
        r.tick();
        assert!(r.take_out().is_empty(), "{v:#04x}: no data");
        r.built = false;
        assert_eq!(r.status(), 5, "{v:#04x}: 5 also before P-RX-2");
    }
    for v in [0x01u8, 0x04, 0x05] {
        let mut r = streaming();
        general_with(&mut r, 39, v);
        assert_eq!(r.status(), stream::RUNNING, "byte 39 {v:#04x} is offered");
    }
}

#[test]
fn a_time_stamp_or_vita_request_stops_ddc0_with_reason_6_also_before_p_rx_2_t_b6_20() {
    // T-B6-20 (B6.6, B11.2): byte 37 bit 0 or 1 stops DDC0 with reason 6, before P-RX-2 too.
    for v in [0x01u8, 0x02, 0x03] {
        let mut r = streaming();
        r.stream(1);
        r.take_out();
        general_with(&mut r, 37, v);
        assert_eq!(r.status(), 6, "byte 37 {v:#04x}");
        r.tick();
        assert_eq!(r.fake.per_drdy, 0, "{v:#04x}: stopped");
        r.drdy(200);
        r.tick();
        assert!(r.take_out().is_empty(), "{v:#04x}: no data");
        r.built = false;
        assert_eq!(r.status(), 6, "{v:#04x}: 6 also before P-RX-2");
    }
}

#[test]
fn a_run_with_no_ddc_specific_packet_is_reason_1_and_one_then_starts_ddc0_t_b6_26() {
    // T-B6-26 (B5.2): a run bit from a host that sent no DDC-specific packet: reason 1, no frame,
    // no reader, no DDC0 packet; a DDC-specific packet with byte 7 bit 0 then starts DDC0.
    let mut r = Radio::new();
    r.cnc(A, CnC::General, &general());
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    assert_eq!(r.status(), 1);
    r.tick();
    assert!(r.fake.frames.is_empty() && r.fake.per_drdy == 0);
    r.stream(2);
    assert!(r.take_out().is_empty(), "no DDC0 I&Q");
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 192));
    assert_eq!(r.status(), stream::RUNNING);
    r.tick();
    assert_eq!(r.fake.frames, vec![Setup { ksps: 192, word: W1 }]);
    r.stream(2);
    assert_eq!(r.take_out().len(), 2, "DDC0 started");
}

#[test]
fn a_run_after_a_ddc_specific_packet_and_no_general_or_discovery_streams_to_the_sender_t_b5_11() {
    // T-B5-11 (B5.3): no discovery, no General packet: a DDC-specific packet enabling DDC0, then a
    // run bit: DDC0 streams to the sender.
    let mut r = Radio::new();
    r.cnc(B, CnC::DdcSpecific, &ddc_packet(true, 192));
    r.cnc(B, CnC::HighPriority, &hp(true, W1));
    assert_eq!(r.status(), stream::RUNNING);
    r.tick();
    r.stream(2);
    let out = r.take_out();
    assert_eq!(out.len(), 2);
    assert!(out.iter().all(|o| o.to == B), "to the sender");
}

#[test]
fn a_stop_packet_carrying_another_frequency_is_not_applied_and_the_restart_streams_on_the_kept_one_t_b5_24() {
    // T-B5-24 (B5.4; 0108), its host part: A streams on W1 and stops with a packet that carries W2;
    // no frame is written for W2; the restart with W1 streams on W1 without a new tuning. (The
    // relay claims are for a build with P-RF-3: none in this one.)
    let mut r = streaming();
    r.stream(1);
    r.take_out();
    r.cnc(A, CnC::HighPriority, &hp(false, W2));
    assert_eq!(r.s.ddc0_word, Some(W1), "the stop packet's W2 is not applied: W1 stays in force");
    r.tick();
    assert!(r.fake.frames.iter().all(|f| f.word == W1), "no frame for the stop packet's W2: {:?}", r.fake.frames);
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    assert_eq!(r.status(), stream::RUNNING);
    r.tick();
    assert!(r.fake.frames.iter().all(|f| f.word == W1), "the restart on W1: {:?}", r.fake.frames);
    r.stream(2);
    assert_eq!(r.take_out().len(), 2, "DDC0 streams on the kept frequency");
}

/// The numbers missing between the first and the last packet of `out` (B2.7: a gap shows a loss).
fn missing(out: &[Out]) -> u64 {
    let seqs: Vec<u32> = out.iter().map(|o| o.seq).collect();
    seqs.windows(2).map(|w| (w[1] - w[0] - 1) as u64).sum()
}

#[test]
fn rx_lost_is_never_more_than_the_numbers_missing_from_the_stream_t_b11_18() {
    // emu's T-B11-18 on 4c3d31ea counted rx_lost above the losses it forced (an overrun, late
    // reads, a retune). Through the tick as p2.rs runs it: every unintended loss (a late
    // service's own count, two in a row, a full ring) adds to rx_lost exactly the numbers it
    // takes out of the stream; a retune adds the losses its clear absorbs, never more than the
    // numbers its own skip takes, and nothing without one.
    let mut r = streaming();
    r.stream(2);
    // A late service: the watch's count of lost samples, at the head of the ring.
    unsafe { r.ring.push_lost(12) };
    r.fake.next += 12;
    r.stream(3);
    // Two late services in a row, the second a long one (a masked span, 1 000 samples).
    unsafe { r.ring.push_lost(8) };
    unsafe { r.ring.push_lost(1_000) };
    r.fake.next += 1_008;
    r.stream(3);
    // The tick stalls: the full ring drops DRDYs (256 samples of ring, 80 DRDYs of 4).
    r.drdy(80);
    r.tick();
    r.stream(3);
    let out = r.take_out();
    assert_eq!(r.d.rx_lost(), missing(&out), "rx_lost is the numbers the losses took out ({:?})", out.iter().map(|o| o.seq).collect::<Vec<_>>());
    assert!(r.d.rx_lost() >= 4, "every loss counted: {}", r.d.rx_lost());
    // A retune whose clear absorbs a full-ring loss: counted, within the numbers the retune skips.
    let before = r.d.rx_lost();
    let last = out.last().unwrap().seq;
    r.drdy(80);
    r.cnc(A, CnC::HighPriority, &hp(true, W2));
    r.tick();
    r.stream(2);
    let out = r.take_out();
    let skipped = (out[0].seq - last - 1) as u64;
    let counted = r.d.rx_lost() - before;
    assert!(counted >= 1, "the absorbed loss is a loss (spec f4f38b4)");
    assert!(counted <= skipped, "rx_lost {counted} within the retune's skip of {skipped}");
    assert_eq!(missing(&out), 0);
    // A plain retune, nothing absorbed: no loss.
    let before = r.d.rx_lost();
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    r.tick();
    r.stream(2);
    assert_eq!(r.d.rx_lost(), before, "a retune alone is no loss (0130)");
}

#[test]
fn keyed_beside_a_duc_stream_ddc0_pauses_with_reason_15_and_skips_exactly_the_packets_not_sent_t_b10_55() {
    // 0142 item 1 (T-B10-55): ddc0_keyed_max 0, DDC0 at 192 kS/s, keyed beside a DUC stream. The
    // pause's first pass stops the DRDY reader (its service takes no CPU from the keyed DUC I&Q;
    // emu's prove run on 3e99a61f), and the unkey skips once by the samples discarded and the
    // samples of the time the reader was off, at the rate.
    let mut r = streaming();
    r.stream(2);
    let out = r.take_out();
    let last = out.last().expect("packets before the key");
    let (last_seq, last_first) = (last.seq, last.first);
    let lost_before = r.d.rx_lost();
    r.drdy(10);
    r.keyed_beside_duc = true;
    assert_eq!(r.status(), stream::KEYED_PAUSE, "STREAM_STATUS DDC0 reason 15 while keyed");
    // Read but not sent when the pause starts: the packer's and the ring's samples.
    let read = (r.fake.next - (last_first + SAMPLES as i32)) as usize;
    let t0 = r.us();
    r.tick();
    assert!(!r.fake.reader_on(), "the pause's first pass stops the reader");
    assert!(r.ring.is_empty());
    for _ in 0..30 {
        r.drdy(16);
        r.tick();
        assert!(!r.fake.reader_on(), "off through the pause");
        assert!(r.ring.is_empty(), "nothing read while off");
    }
    assert!(r.take_out().is_empty(), "no DDC0 packet while paused");
    // The unkey: the reader starts again at the next pass, DDC0 resumes at its rate.
    r.keyed_beside_duc = false;
    assert_eq!(r.status(), stream::RUNNING);
    r.drdy(16);
    let off = ((r.us() - t0) * 192 / 1000) as usize;
    r.tick();
    assert!(r.fake.reader_on(), "on again after the pause");
    r.stream(2);
    let out = r.take_out();
    let next = &out[0];
    assert_eq!(next.seq, last_seq + 1 + (read + off).div_ceil(SAMPLES).max(1) as u32, "the numbers skip once, by the samples read and the time off");
    for (k, o) in out.iter().enumerate() {
        assert_eq!(o.seq, next.seq + k as u32, "consecutive after the pause");
        assert_eq!(o.first, next.first + (k * SAMPLES) as i32, "contiguous after the pause");
    }
    assert!(!r.lost, "a planned pause: no byte 30 bit [0]");
    assert_eq!(r.d.rx_lost(), lost_before, "and no rx_lost");
}

/// emu's prove run on 3e99a61f (T-B10-55 at 192, keyed 19.88 to 22.13 s): keyed beside a DUC
/// stream the slot runs only after a check that found 1029 empty, which never came, so the pause
/// never started in Ddc0; the ring filled with samples from the key and went out as 8 packets
/// with the old numbers after the unkey, the rest as a loss of 1790 numbers. The board's tick now
/// starts the pause from the status (P2::tick: `keyed_pause(status)`), so a pause with no slot at
/// all stops the reader at once; here a tick with no slot is a pass of the tick's drain alone.
#[test]
fn the_keyed_pause_starts_at_the_first_tick_with_no_slot_and_no_old_sample_goes_out_after_it() {
    let mut r = streaming();
    r.stream(2);
    let last = r.take_out().last().map(|o| (o.seq, o.first)).expect("packets");
    r.keyed_beside_duc = true;
    r.tick();
    assert!(!r.fake.reader_on());
    // A long keyed interval with no slot: nothing is read, nothing overflows.
    for _ in 0..200 {
        r.drdy(16);
    }
    assert!(r.ring.is_empty() && !r.lost);
    r.keyed_beside_duc = false;
    r.drdy(1);
    let at = r.fake.next;
    r.tick();
    r.stream(2);
    let out = r.take_out();
    assert!(out[0].seq > last.0 + 1, "the skip comes first");
    assert_eq!(out[0].first, at, "the first packet after the pause starts where the reader started again: no sample from before it");
    assert!(!r.lost);
}

#[test]
fn at_or_below_ddc0_keyed_max_ddc0_runs_on_while_keyed_beside_a_duc_stream_0142() {
    let mut r = streaming();
    r.keyed_max_ksps = 192;
    r.keyed_beside_duc = true;
    assert_eq!(r.status(), stream::RUNNING);
    r.stream(1);
    let before = r.take_out().last().map(|o| o.seq).expect("a packet");
    r.stream(3);
    let out = r.take_out();
    assert_eq!(out.first().map(|o| o.seq), Some(before + 1), "no pause, no skip");
    assert!(!r.lost);
}

#[test]
fn a_ring_overflow_before_the_keyed_pause_s_first_pass_is_still_a_loss_0142() {
    // The reader runs until the pause's first pass stops it, so an overflow before that pass is
    // no planned discard (B11.7); after it nothing is read, so none can follow.
    let mut r = streaming();
    r.stream(1);
    r.tick();
    let lost_before = r.d.rx_lost();
    r.keyed_beside_duc = true;
    r.drdy(74); // 64 DRDYs fit the 256-sample ring at 4 per DRDY: 10 dropped
    r.tick();
    assert!(r.lost, "byte 30 bit [0]");
    assert_eq!(r.d.rx_lost(), lost_before + 1, "rx_lost, one packet's worth");
    assert!(!r.fake.reader_on());
    r.drdy(200);
    r.tick();
    assert_eq!(r.d.rx_lost(), lost_before + 1, "nothing more while paused");
}

/// 0144 (emu's T-B10-55 run on 1c2f46b2, the 48 kS/s session: a rate change while armed stopped
/// DDC0 for good with `STREAM_STATUS` still running). A new set-up while armed waits for the safe
/// state (B6.1) and DDC0 reads reason 16 from the packet that brings it until its frame is written;
/// no packet goes, nothing counts as lost; at the disarm the frame goes and the stream goes on at
/// the new set-up, skipping at least one number, without byte 30 bit [0] or rx_lost (B11.7). Only
/// the newest held set-up takes effect: a retune after the rate change while armed is taken with it.
#[test]
fn a_rate_change_or_a_retune_while_armed_reads_reason_16_until_the_disarm_writes_its_frame_t_b6_29_0144() {
    let mut r = streaming();
    r.stream(2);
    r.take_out();
    r.armed = true;
    assert_eq!(r.status(), stream::RUNNING, "armed alone changes nothing");
    // The rate change of emu's run: 192 to 48 kS/s, frequency kept.
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 48));
    assert_eq!(r.status(), stream::SETUP_WAITS, "reason 16 from the packet on");
    for _ in 0..20 {
        r.drdy(16);
        r.tick();
        assert_eq!(r.status(), stream::SETUP_WAITS);
    }
    assert_eq!(r.fake.frames.len(), 1, "no frame while armed");
    assert!(r.take_out().is_empty(), "no packet while the set-up waits");
    // A retune while it waits: still reason 16, still no frame.
    r.cnc(A, CnC::HighPriority, &hp(true, W2));
    assert_eq!(r.status(), stream::SETUP_WAITS);
    r.tick();
    assert_eq!(r.fake.frames.len(), 1);
    // Back to the frame in force while armed: no write needed, so no reason 16.
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 192));
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    assert_eq!(r.status(), stream::RUNNING, "the set-up in force needs no frame");
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 48));
    r.cnc(A, CnC::HighPriority, &hp(true, W2));
    assert_eq!(r.status(), stream::SETUP_WAITS);
    r.tick();
    let before = r.out.len();
    // The disarm: 16 until the pass that writes the frame (0144 item 3), then running, the
    // frame for 48 kS/s at W2, and packets at 1 sample per DRDY.
    r.armed = false;
    assert_eq!(r.status(), stream::SETUP_WAITS, "16 until the frame is written, not only until the safe state");
    r.tick();
    assert_eq!(r.fake.frames.last(), Some(&Setup { ksps: 48, word: W2 }));
    assert_eq!(r.fake.per_drdy, 1);
    assert_eq!(r.status(), stream::RUNNING);
    r.stream(2);
    let out = r.take_out();
    assert_eq!(before, 0);
    assert_eq!(out.len(), 2, "DDC0 goes on after the disarm");
    assert!(out[0].seq >= 3, "numbers 0 and 1 went before; at least one skipped: {}", out[0].seq);
    assert_eq!(out[1].seq, out[0].seq + 1);
    assert!(!r.lost, "no byte 30 bit [0]: the wait was the host's command");
    assert_eq!(r.d.rx_lost(), 0, "no rx_lost (0130)");
}

/// T-B6-09's armed sub-run in tb's order (spec 7a312051; emu's r3 on 6185106c-kd): a session
/// streams at 48 unarmed, stops, a new session asks the same rate, and the arm follows. DDC0
/// streams on through the arm with no new frame (its frame is in force; RUNNING, not 16). A later
/// session at another rate while the arm still holds waits (16) until the disarm writes it.
#[test]
fn an_armed_session_at_the_frame_in_force_streams_and_one_at_another_rate_waits_for_the_disarm_t_b6_09() {
    let mut r = Radio::new();
    r.cnc(A, CnC::General, &general());
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 48));
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    r.tick();
    assert_eq!(r.status(), stream::RUNNING);
    r.stream(2);
    assert!(!r.take_out().is_empty(), "streams unarmed");
    // The stop, then a new session from another port at the same rate, then the arm.
    r.cnc(A, CnC::HighPriority, &hp(false, W1));
    r.tick();
    r.cnc(B, CnC::General, &general());
    r.cnc(B, CnC::DdcSpecific, &ddc_packet(true, 48));
    r.cnc(B, CnC::HighPriority, &hp(true, W1));
    r.armed = true;
    r.tick();
    assert_eq!(r.status(), stream::RUNNING, "the frame in force: no wait while armed");
    let frames = r.fake.frames.len();
    r.stream(3);
    let out = r.take_out();
    assert!(out.len() >= 2 && out.iter().all(|o| o.to == B), "the new session streams armed: {} packets", out.len());
    assert_eq!(r.fake.frames.len(), frames, "no frame write while armed");
    // A later session at another rate, the arm still holding: reason 16 until the disarm.
    r.cnc(B, CnC::HighPriority, &hp(false, W1));
    r.tick();
    r.cnc(A, CnC::General, &general());
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 96));
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    assert_eq!(r.status(), stream::SETUP_WAITS);
    r.tick();
    assert_eq!(r.fake.frames.len(), frames, "still no write armed");
    r.armed = false;
    r.tick();
    assert_eq!(r.status(), stream::RUNNING);
    assert_eq!(r.fake.frames.last(), Some(&Setup { ksps: 96, word: W1 }));
}

/// 0144: the first set-up of a session while armed waits too, with reason 16; DDC0 starts at the
/// disarm, its first packet number 0.
#[test]
fn a_first_ddc0_set_up_while_armed_reads_reason_16_and_starts_at_the_disarm_0144() {
    let mut r = Radio::new();
    r.armed = true;
    r.cnc(A, CnC::General, &general());
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 96));
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    assert_eq!(r.status(), stream::SETUP_WAITS);
    r.tick();
    assert!(r.fake.frames.is_empty());
    r.armed = false;
    assert_eq!(r.status(), stream::SETUP_WAITS, "until the frame write");
    r.tick();
    assert_eq!(r.status(), stream::RUNNING);
    assert_eq!(r.fake.frames, vec![Setup { ksps: 96, word: W1 }]);
    r.stream(1);
    let out = r.take_out();
    assert_eq!((out[0].to, out[0].seq), (A, 0));
    assert!(!r.lost);
    // A rate DDC0 cannot run with, while armed: reason 3, not 16 (16 applies only to a set-up
    // DDC0 can run with); an offered one: 16 again.
    r.armed = true;
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 384));
    assert_eq!(r.status(), 3);
    r.tick();
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 48));
    assert_eq!(r.status(), stream::SETUP_WAITS);
    // A change while safe never reads 16: its frame goes at the next pass.
    r.armed = false;
    r.tick();
    assert_eq!(r.status(), stream::RUNNING);
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 192));
    assert_eq!(r.status(), stream::RUNNING, "unarmed: no reason 16 before the frame write");
    r.tick();
    assert_eq!(r.fake.frames.last(), Some(&Setup { ksps: 192, word: W1 }));
    // A frame write that fails at the disarm keeps 16 until a write succeeds.
    r.armed = true;
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 96));
    r.tick();
    r.armed = false;
    r.fake.refuse = true;
    r.tick();
    assert_eq!(r.status(), stream::SETUP_WAITS, "the frame not written yet");
    r.fake.refuse = false;
    r.tick();
    assert_eq!(r.status(), stream::RUNNING);
    assert_eq!(r.fake.frames.last(), Some(&Setup { ksps: 96, word: W1 }));
}

/// A run at 48 kS/s, then `keyed beside a DUC stream at ddc0_keyed_max 48` for `drdys` DRDYs with
/// no pass (0145 (c)'s slot withheld, as p2.rs while the DUC FIFO is under its 5 ms margin),
/// with `wait_drop` at every 128 DRDYs (the safety tick, about 2.7 ms) or not, then the unkey
/// and passes again. Returns the last number before, the packets after, the losses counted, and
/// whether byte 30 bit 0 was taken by a status packet during the wait; and the sample counter
/// at the wait's end.
fn keyed_wait_at_48(drdys: usize, wait_drop: bool) -> (u32, Vec<Out>, u64, bool, i32) {
    let mut r = Radio::new();
    r.cnc(A, CnC::General, &general());
    r.cnc(A, CnC::DdcSpecific, &ddc_packet(true, 48));
    r.cnc(A, CnC::HighPriority, &hp(true, W1));
    r.tick();
    r.stream(20);
    let last = r.take_out().last().unwrap().seq;
    let lost0 = r.d.rx_lost();
    let _ = r.d.take_overrun();
    r.keyed_beside_duc = true;
    r.keyed_max_ksps = 48;
    assert_eq!(r.status(), stream::RUNNING, "at or below ddc0_keyed_max: no reason 15");
    let mut bit0 = false;
    for _ in 0..drdys / 128 {
        r.drdy(128);
        if wait_drop {
            let _ = unsafe { r.d.wait_drop(&r.ring) };
        }
        bit0 |= r.d.take_overrun();
    }
    let end = r.fake.next;
    r.keyed_beside_duc = false;
    r.stream(10);
    (last, r.take_out(), r.d.rx_lost() - lost0, bit0, end)
}

/// B10.7 "DDC0 beside a DUC stream" item 1 (0145 (c)); emu's proving job on 3683aa56, T-B10-58:
/// while DDC0 waits for the keyed slot, a sample it loses is an unintended loss, marked while it
/// happens. Over 1.28 s at 48 kS/s (258 packet periods) with the waiting pass, byte 30 bit 0
/// goes out during the wait; the losses counted are the periods less what the ring keeps (within
/// one), and the port 1035 number skips exactly the counted losses; the first packet after the
/// wait carries samples from its last ring's worth, not stale ones. Without it (as up to
/// 3683aa56) nothing is marked during the wait and the stale samples go out.
#[test]
fn while_ddc0_waits_for_the_keyed_slot_its_losses_are_marked_as_they_happen_and_no_stale_sample_goes_out_0145_c() {
    let drdys = 61_440;
    let periods = (drdys / SAMPLES) as u64;
    let ring = 256;
    let (last, after, lost, bit0, end) = keyed_wait_at_48(drdys, true);
    assert!(bit0, "byte 30 bit 0 during the wait");
    let first = &after[0];
    let skip = (first.seq - last - 1) as u64;
    assert_eq!(skip, lost, "the number skips the counted losses: {skip} against {lost}");
    let kept = (ring / SAMPLES) as u64;
    assert!(lost + 1 >= periods - kept && lost <= periods + 1, "losses {lost} against {periods} periods");
    assert!(first.first >= end - ring as i32 - SAMPLES as i32, "no stale sample: first {} against the wait's end {end}", first.first);
    // In order after it, with no gap inside a packet (the rig's own check) and none between.
    for w in after.windows(2) {
        assert_eq!(w[1].seq, w[0].seq + 1);
    }
    // As up to 3683aa56: nothing marked while waiting, and the oldest samples first after it.
    let (last, after, _, bit0, end) = keyed_wait_at_48(drdys, false);
    assert!(!bit0, "without the waiting pass nothing is marked during the wait");
    assert_eq!(after[0].seq, last + 1);
    assert!(after[0].first < end - drdys as i32 + ring as i32, "and the samples from the wait's start, over a second old, go out first");
}

