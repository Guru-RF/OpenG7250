// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! A key or unkey's own 0x01 write is a planned discard (spec 7421728; A3.9a item 4, B11.7;
//! fw-m2's K1): the board's key_frame (board/app/src/rx.rs, keyseq::write_key_frame) stops the
//! DDC0 reader and leaves it off, and the next DDC0 pass, finding it off while DDC0 runs, restarts
//! it: the partial packet is dropped and the port 1035 number skips at least one, and the pass
//! reports no loss (no byte 30 bit 0). Run through `Ddc0::pass`, as p2.rs runs it.

use g7250_radio::ddc::{Ddc0, Ring, RxBoard, Setup, SAMPLES, SAMPLE_BYTES};
use g7250_safety::rx_frame::{RateFrame, RxCal};

struct Fake {
    on: bool,
}

impl RxBoard for Fake {
    fn write_frame(&mut self, _w: Setup) -> bool {
        true
    }
    fn reader_start(&mut self, _per_drdy: usize) {
        self.on = true;
    }
    fn reader_stop(&mut self) {
        self.on = false;
    }
    fn reader_on(&self) -> bool {
        self.on
    }
}

fn cal() -> RxCal {
    // Each rate's byte 18 bits 7:6 name it, byte 23 as for the emulator's model (0060's correction).
    let r = |idx: u8| {
        let mut b = [0u8; 10];
        b[9] = idx << 6;
        Some(RateFrame { byte0: 0, bytes_9_18: b, byte23: idx })
    };
    RxCal { flags: 0, ddc0_offset: 1, other_word: [0; 4], word_19: [0; 4], rates: [r(0), r(1), r(2), r(3)] }
}

/// `n` samples, sample k = (k, -k - 1) as two big-endian 24-bit values (a 0x04 read).
fn raw(from: i32, n: i32) -> Vec<u8> {
    let mut v = Vec::new();
    for k in from..from + n {
        v.extend_from_slice(&k.to_be_bytes()[1..]);
        v.extend_from_slice(&(-k - 1).to_be_bytes()[1..]);
    }
    v
}

/// One pass: the packets out (their numbers) and whether a loss was reported.
fn pass(d: &mut Ddc0, b: &mut Fake, ring: &Ring<{ 1024 * SAMPLE_BYTES }>, c: &RxCal, want: Setup) -> (Vec<u32>, bool) {
    let mut seqs = Vec::new();
    // SAFETY: this test is the ring's only consumer.
    let lost = unsafe {
        d.pass(b, ring, c, Some(want), true, |p| {
            seqs.push(u32::from_be_bytes([p[0], p[1], p[2], p[3]]));
            true
        })
    };
    (seqs, lost)
}

#[test]
fn a_key_frame_write_drops_the_partial_packet_and_skips_a_number_without_the_loss_bit_k1() {
    let c = cal();
    let a = Setup { ksps: 96, word: 7 };
    let mut d = Ddc0::new();
    let mut b = Fake { on: false };
    let ring = Ring::<{ 1024 * SAMPLE_BYTES }>::new();
    // The frame is written and the reader starts.
    assert_eq!(pass(&mut d, &mut b, &ring, &c, a), (vec![], false));
    assert!(b.on);
    // One packet and 100 samples of the next.
    // SAFETY: this test is the ring's only producer.
    assert!(unsafe { ring.push(&raw(0, SAMPLES as i32 + 100)) });
    assert_eq!(pass(&mut d, &mut b, &ring, &c, a), (vec![0], false));
    // A key or unkey's own 0x01 write: key_frame stops the reader and leaves it off.
    b.on = false;
    // The next pass restarts it: the 100 samples' packet dropped, one number skipped, no loss bit.
    assert_eq!(pass(&mut d, &mut b, &ring, &c, a), (vec![], false));
    assert!(b.on, "the DDC0 pass restarted the reader");
    // SAFETY: as above.
    assert!(unsafe { ring.push(&raw(1000, SAMPLES as i32)) });
    let (seqs, lost) = pass(&mut d, &mut b, &ring, &c, a);
    assert_eq!(seqs, [2], "number 1 skipped: the planned discard shows as a gap");
    assert!(!lost, "no byte 30 bit 0 for a planned discard");
    // Stopped with nothing packed: still at least one number skipped.
    b.on = false;
    assert_eq!(pass(&mut d, &mut b, &ring, &c, a), (vec![], false));
    // SAFETY: as above.
    assert!(unsafe { ring.push(&raw(2000, SAMPLES as i32)) });
    assert_eq!(pass(&mut d, &mut b, &ring, &c, a), (vec![4], false));
}

#[test]
fn samples_waiting_in_the_ring_at_a_key_frame_are_discarded_with_the_partial_packet() {
    // fw-m2's check of K1: samples read after the last take and before key_frame stopped the
    // reader (up to a tick's worth) wait in the ring. The pass that restarts the reader discards
    // them with the partial packet and counts them into the skip; the next packet starts with the
    // first sample read after the restart, so no packet holds samples from both sides of the pause.
    let c = cal();
    let a = Setup { ksps: 96, word: 7 };
    let mut d = Ddc0::new();
    let mut b = Fake { on: false };
    let ring = Ring::<{ 1024 * SAMPLE_BYTES }>::new();
    assert_eq!(pass(&mut d, &mut b, &ring, &c, a), (vec![], false));
    // SAFETY: this test is the ring's only producer and consumer.
    assert!(unsafe { ring.push(&raw(0, SAMPLES as i32 + 100)) });
    assert_eq!(pass(&mut d, &mut b, &ring, &c, a), (vec![0], false));
    // 300 more samples read, then the key frame's write stops the reader before the next take.
    assert!(unsafe { ring.push(&raw(SAMPLES as i32 + 100, 300)) });
    b.on = false;
    // The restart: 100 packed and 300 waiting, 400 samples, two packets' worth: numbers 1, 2.
    assert_eq!(pass(&mut d, &mut b, &ring, &c, a), (vec![], false));
    assert!(b.on);
    assert!(ring.is_empty(), "the samples from before the pause are gone");
    assert!(unsafe { ring.push(&raw(5000, SAMPLES as i32)) });
    let mut out = Vec::new();
    let lost = unsafe {
        d.pass(&mut b, &ring, &c, Some(a), true, |p| {
            out.push((u32::from_be_bytes([p[0], p[1], p[2], p[3]]), i32::from_be_bytes([0, p[16], p[17], p[18]])));
            true
        })
    };
    assert_eq!(out, [(3, 5000)], "numbers 1 and 2 skipped; the packet starts after the restart");
    assert!(!lost, "no byte 30 bit 0 for a planned discard");
}
