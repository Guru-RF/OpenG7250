// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! Wideband ADC0 data (spec B6.10; [P2] Wideband Data packet): fixed parameters, 512 16-bit
//! samples per packet, 8 packets per frame, one frame every 50 ms, out from local port 1027.
//!
//! Where the raw ADC0 blocks come from is not known: [HIS] HIS 80 names no FPGA command for
//! them (HIS-01, HIS-18), so wideband is not offered (reason 2) until a source is cleared. This
//! module only frames what it is given.

/// Local port (B6.10; Table B2-1).
pub const PORT: u16 = 1027;
/// Samples per packet, packets per frame, frame period (B6.10).
pub const SAMPLES: usize = 512;
pub const PACKETS: usize = 8;
pub const FRAME_MS: u64 = 50;
/// Samples per frame.
pub const FRAME: usize = SAMPLES * PACKETS;
/// Packet length: 4-byte sequence number and 512 samples of 16 bits (B6.10).
pub const LEN: usize = 4 + 2 * SAMPLES;

/// Packet `k` of a frame from its 512 samples: the sequence number is `k`, 0 in the first
/// packet of every frame and 7 in the last ([P2] Wideband Data packet; B2.7 exception; 0022
/// §21); samples big-endian (B2.6), in time order.
pub fn packet(k: usize, block: &[i16; SAMPLES], buf: &mut [u8; LEN]) {
    buf[0..4].copy_from_slice(&(k as u32).to_be_bytes());
    for (j, s) in block.iter().enumerate() {
        buf[4 + 2 * j..6 + 2 * j].copy_from_slice(&s.to_be_bytes());
    }
}

/// The packets of one frame, in order ([`packet`]).
pub fn frame(samples: &[i16; FRAME], mut send: impl FnMut(&[u8; LEN])) {
    let mut buf = [0u8; LEN];
    for (k, block) in samples.chunks_exact(SAMPLES).enumerate() {
        // chunks_exact: every block is SAMPLES long.
        if let Ok(b) = block.try_into() {
            packet(k, b, &mut buf);
            send(&buf);
        }
    }
}

/// Where the raw ADC0 blocks come from (HIS-01, HIS-18: not known yet, so the board has none
/// and wideband is not offered). A host test puts a fake in its place.
pub trait WbSource {
    /// Capture one frame of 4096 consecutive ADC0 samples; false if none could be taken.
    fn capture(&mut self) -> bool;
    /// The 512 samples of packet `k` (0-7) of the frame captured last.
    fn block(&self, k: usize) -> &[i16; SAMPLES];
}

/// The wideband stream in time (B6.10): while its `STREAM_STATUS` byte is running, one frame
/// every 50 ms from the first running pass, its 8 packets sent in order. A packet the socket does
/// not take is sent again at the next pass; a frame not finished when the next is due is cut
/// there, and a frame the source cannot give is skipped, each reported as lost (B11.7).
#[derive(Debug, Default)]
pub struct Wideband {
    /// When the next frame is due, ms; `None` while not running.
    next_ms: Option<u64>,
    /// The next packet of the frame in progress; `PACKETS` when none is.
    k: usize,
}

impl Wideband {
    pub const fn new() -> Self {
        Wideband { next_ms: None, k: PACKETS }
    }

    /// One pass. `running`: the wideband byte of `STREAM_STATUS` is running. `send` gives false
    /// when the socket did not take the packet. Returns true when data was lost.
    pub fn pass(&mut self, now_ms: u64, running: bool, src: &mut impl WbSource, mut send: impl FnMut(&[u8; LEN]) -> bool) -> bool {
        if !running {
            *self = Wideband::new();
            return false;
        }
        let mut lost = false;
        let due = *self.next_ms.get_or_insert(now_ms);
        if now_ms >= due {
            if self.k < PACKETS {
                lost = true;
            }
            self.k = PACKETS;
            // The cadence stays on the 50 ms grid; frames missed while late are not made up.
            let behind = (now_ms - due) / FRAME_MS;
            self.next_ms = Some(due + (behind + 1) * FRAME_MS);
            lost |= behind > 0;
            if src.capture() {
                self.k = 0;
            } else {
                lost = true;
            }
        }
        let mut buf = [0u8; LEN];
        while self.k < PACKETS {
            packet(self.k, src.block(self.k), &mut buf);
            if !send(&buf) {
                break;
            }
            self.k += 1;
        }
        lost
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_is_eight_packets_numbered_0_to_7() {
        let mut f = [0i16; FRAME];
        for (k, s) in f.iter_mut().enumerate() {
            *s = (k as i16).wrapping_sub(2048);
        }
        f[FRAME - 1] = i16::MIN;
        let mut out = std::vec::Vec::new();
        frame(&f, |p| out.push(p.to_vec()));
        frame(&f, |p| out.push(p.to_vec()));
        assert_eq!(out.len(), 16);
        for (n, p) in out.iter().enumerate() {
            assert_eq!(p.len(), 1028);
            assert_eq!(&p[0..4], &((n % 8) as u32).to_be_bytes(), "every frame starts again at 0");
        }
        // Sample 0 = -2048, big-endian; sample 1 of packet 3 = 3 * 512 + 1 - 2048 = -511.
        assert_eq!(&out[0][4..6], &[0xF8, 0x00]);
        assert_eq!(&out[3][6..8], &(-511i16).to_be_bytes());
        assert_eq!(&out[7][1026..1028], &[0x80, 0x00]);
    }

    /// A source whose frame n holds n in every sample; `fail` frames cannot be captured.
    struct Fake {
        n: i16,
        fail: bool,
        blocks: [[i16; SAMPLES]; PACKETS],
    }
    impl WbSource for Fake {
        fn capture(&mut self) -> bool {
            if self.fail {
                return false;
            }
            self.n += 1;
            for (k, b) in self.blocks.iter_mut().enumerate() {
                *b = [self.n * 16 + k as i16; SAMPLES];
            }
            true
        }
        fn block(&self, k: usize) -> &[i16; SAMPLES] {
            &self.blocks[k]
        }
    }
    fn fake() -> Fake {
        Fake { n: 0, fail: false, blocks: [[0; SAMPLES]; PACKETS] }
    }
    /// (sequence number, first sample) of each packet sent.
    fn heads(out: &[std::vec::Vec<u8>]) -> std::vec::Vec<(u32, i16)> {
        out.iter().map(|p| (u32::from_be_bytes([p[0], p[1], p[2], p[3]]), i16::from_be_bytes([p[4], p[5]]))).collect()
    }

    #[test]
    fn one_frame_of_eight_packets_every_50_ms_while_running_t_b6_21() {
        let mut w = Wideband::new();
        let mut src = fake();
        let mut out = std::vec::Vec::new();
        // Not running: nothing, and no capture.
        for t in 0..200 {
            assert!(!w.pass(t, false, &mut src, |p| { out.push(p.to_vec()); true }));
        }
        assert!(out.is_empty() && src.n == 0);
        // Running from 1000 ms: a frame at once, then one every 50 ms; passes every ms.
        for t in 1000..1200 {
            assert!(!w.pass(t, true, &mut src, |p| { out.push(p.to_vec()); true }));
            assert_eq!(out.len(), 8 * ((t - 1000) / 50 + 1) as usize, "t {t}");
        }
        let h = heads(&out);
        for (n, &(seq, first)) in h.iter().enumerate() {
            assert_eq!(seq, (n % 8) as u32, "0 to 7 in every frame");
            assert_eq!(first, ((n / 8 + 1) * 16 + n % 8) as i16, "packet k of frame n is block k");
        }
        assert!(out.iter().all(|p| p.len() == LEN && LEN == 1028));
        // 20 frames per second.
        assert_eq!(src.n, 4);
        // Stopped: nothing more; started again, a frame at once.
        out.clear();
        w.pass(1200, false, &mut src, |_| true);
        w.pass(1210, true, &mut src, |p| { out.push(p.to_vec()); true });
        assert_eq!(heads(&out)[0].0, 0);
        assert_eq!(out.len(), 8);
    }

    #[test]
    fn a_packet_not_taken_is_sent_again_and_a_late_or_missing_frame_counts_as_lost_b11_7() {
        let mut w = Wideband::new();
        let mut src = fake();
        let mut out = std::vec::Vec::new();
        // The socket takes three packets per pass: the frame goes out over three passes, in order.
        for t in 0..3u64 {
            let mut room = 3;
            assert!(!w.pass(t, true, &mut src, |p| {
                if room == 0 {
                    return false;
                }
                room -= 1;
                out.push(p.to_vec());
                true
            }));
        }
        assert_eq!(heads(&out).iter().map(|h| h.0).collect::<std::vec::Vec<_>>(), [0, 1, 2, 3, 4, 5, 6, 7]);
        // The socket takes nothing until the next frame is due: the frame is cut, lost.
        out.clear();
        for t in 50..99 {
            assert!(!w.pass(t, true, &mut src, |p| { out.push(p.to_vec()); false }) || t == 50);
        }
        assert!(w.pass(100, true, &mut src, |p| { out.push(p.to_vec()); true }), "frame 2 cut at 100 ms");
        assert_eq!(heads(&out).last().map(|h| h.0), Some(7));
        assert_eq!(heads(&out)[out.len() - 8], (0, 3 * 16), "frame 3 whole, from packet 0");
        // A pass more than a period late: the frames missed are not made up, and the grid holds.
        out.clear();
        assert!(w.pass(260, true, &mut src, |p| { out.push(p.to_vec()); true }), "frames due at 150, 200 and 250 missed");
        assert_eq!(out.len(), 8);
        assert!(!w.pass(299, true, &mut src, |_| true));
        assert_eq!(src.n, 4);
        assert!(!w.pass(300, true, &mut src, |_| true));
        assert_eq!(src.n, 5, "the next frame at 300 ms, on the 50 ms grid");
        // No frame from the source: skipped, lost, and nothing is sent.
        src.fail = true;
        out.clear();
        assert!(w.pass(350, true, &mut src, |p| { out.push(p.to_vec()); true }));
        assert!(out.is_empty());
    }
}
