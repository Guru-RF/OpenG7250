// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! CRC-32 (IEEE 802.3, reflected, polynomial 0xEDB88320, init and final XOR 0xFFFFFFFF), the
//! CRC the management channel uses for update blocks (spec A1.8).
//!
//! One 256-entry table (1 KiB, built at compile time, one copy in each image): about 8 cycles a
//! byte on the M7 against about 62 for the bitwise form it replaces (its inner loop was 7
//! instructions a bit in the 3683aa56 disassembly). The image check runs it over a whole slot,
//! inside UPDATE_VERIFY, where the IWDG is not fed (g7250_update::stage, the verify's bound).

/// The table: entry `n` is the CRC register after shifting the byte `n` through 8 steps.
static TABLE: [u32; 256] = table();

const fn table() -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        t[n] = bitwise(n as u32, &[0]);
        n += 1;
    }
    t
}

/// The bitwise form, one bit a step: builds the table, and the tests compare against it.
const fn bitwise(mut crc: u32, data: &[u8]) -> u32 {
    let mut i = 0;
    while i < data.len() {
        crc ^= data[i] as u32;
        let mut b = 0;
        while b < 8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320 & mask);
            b += 1;
        }
        i += 1;
    }
    crc
}

pub fn update(mut crc: u32, data: &[u8]) -> u32 {
    for &b in data {
        crc = (crc >> 8) ^ TABLE[((crc ^ b as u32) & 0xFF) as usize];
    }
    crc
}

pub const fn init() -> u32 {
    0xFFFF_FFFF
}

pub const fn finish(crc: u32) -> u32 {
    crc ^ 0xFFFF_FFFF
}

pub fn crc32(data: &[u8]) -> u32 {
    finish(update(init(), data))
}

#[cfg(test)]
mod tests {
    extern crate std;
    #[test]
    fn check_value() {
        // The standard check value of CRC-32/ISO-HDLC.
        assert_eq!(super::crc32(b"123456789"), 0xCBF4_3926);
        assert_eq!(super::finish(super::bitwise(super::init(), b"123456789")), 0xCBF4_3926);
    }
    #[test]
    fn incremental() {
        let c = super::update(super::init(), b"12345");
        let c = super::update(c, b"6789");
        assert_eq!(super::finish(c), 0xCBF4_3926);
    }
    #[test]
    fn table_entries() {
        // Known entries of the reflected IEEE table.
        assert_eq!(super::TABLE[0], 0);
        assert_eq!(super::TABLE[1], 0x7707_3096);
        assert_eq!(super::TABLE[128], 0xEDB8_8320);
        assert_eq!(super::TABLE[255], 0x2D02_EF8D);
    }
    /// The table form equals the bitwise one it replaced: random buffers of every length from 0
    /// to 1100 (across the image check's 512-byte chunks), from random starting registers, and
    /// split at a random point (the chunked image check).
    #[test]
    fn table_equals_bitwise() {
        let mut x = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let mut buf = [0u8; 1100];
        for len in 0..=buf.len() {
            for b in buf[..len].iter_mut() {
                *b = next() as u8;
            }
            let start = if len % 2 == 0 { super::init() } else { next() as u32 };
            let d = &buf[..len];
            assert_eq!(super::update(start, d), super::bitwise(start, d), "len {}", len);
            let cut = if len == 0 { 0 } else { (next() as usize) % (len + 1) };
            assert_eq!(super::update(super::update(start, &d[..cut]), &d[cut..]), super::bitwise(start, d), "len {} cut {}", len, cut);
        }
        // All-zero and all-ones runs, a whole 256 KiB slot's worth.
        for fill in [0x00u8, 0xFF] {
            let big = std::vec![fill; 256 * 1024];
            assert_eq!(super::crc32(&big), super::finish(super::bitwise(super::init(), &big)));
        }
    }
}
