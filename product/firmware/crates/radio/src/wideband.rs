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

/// The packets of one frame, in order. The sequence number is 0 in the first packet of every
/// frame and 7 in the last ([P2] Wideband Data packet; B2.7 exception; 0022 §21); samples
/// big-endian (B2.6), in time order.
pub fn frame(samples: &[i16; FRAME], mut send: impl FnMut(&[u8; LEN])) {
    let mut buf = [0u8; LEN];
    for (k, block) in samples.chunks_exact(SAMPLES).enumerate() {
        buf[0..4].copy_from_slice(&(k as u32).to_be_bytes());
        for (j, s) in block.iter().enumerate() {
            buf[4 + 2 * j..6 + 2 * j].copy_from_slice(&s.to_be_bytes());
        }
        send(&buf);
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
}
