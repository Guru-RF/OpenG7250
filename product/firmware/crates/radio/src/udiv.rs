// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! A u64 by a small constant divisor with the core's 32-bit divide (item B on emu's 1 us split of
//! tick_limits: about 22 us a call in __aeabi_uldivmod, the 64-bit division routine, which the
//! target calls for every u64 `/` and `%`: the forward-power window's ring and block positions,
//! the DUC FIFO's per-millisecond runs, the millisecond clock). The results are exactly those of
//! `x / d` and `x % d` for every `x` (host-tested): while `x` fits in 32 bits one hardware divide,
//! else long division in four 16-bit steps, each remainder below `d` so every step fits 32 bits.

/// `(x / d, x % d)` for a divisor `d` of 1 to 0xFFFF. Not inlined: one copy for every caller
/// (flash; inlined at each site it cost 2.8 KB).
#[inline(never)]
pub const fn div_rem(x: u64, d: u32) -> (u64, u32) {
    debug_assert!(d != 0 && d <= 0xFFFF);
    if x >> 32 == 0 {
        let x = x as u32;
        return ((x / d) as u64, x % d);
    }
    let (mut q, mut r, mut shift) = (0u64, 0u32, 48u32);
    loop {
        // r < d <= 0xFFFF, so (r << 16) | limb < 2^32.
        let cur = (r << 16) | ((x >> shift) as u32 & 0xFFFF);
        q = (q << 16) | (cur / d) as u64;
        r = cur % d;
        if shift == 0 {
            return (q, r);
        }
        shift -= 16;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn div_rem_equals_the_64_bit_division_at_every_edge_and_at_random_for_the_firmware_s_divisors() {
        let mut x: u64 = 0x2545_F491_4F6C_DD1D;
        let mut rnd = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for d in [1u32, 2, 10, 11, 100, 192, 1000, 1001, 0x7FFF, 0xFFFF] {
            let d64 = d as u64;
            let mut xs = std::vec![0u64, 1, d64 - 1, d64, d64 + 1, u32::MAX as u64 - 1, u32::MAX as u64, 1 << 32, (1 << 32) + 1, (1 << 48) - 1, 1 << 48, u64::MAX - 1, u64::MAX];
            for k in [1u64, 1 << 16, 1 << 32, 1 << 48] {
                xs.extend([k.wrapping_mul(d64).wrapping_sub(1), k.wrapping_mul(d64), k.wrapping_mul(d64).wrapping_add(1)]);
            }
            for _ in 0..20_000 {
                let r = rnd();
                xs.extend([r, r >> 16, r >> 32, r >> 40]);
            }
            for &v in &xs {
                assert_eq!(div_rem(v, d), (v / d64, (v % d64) as u32), "{v} / {d}");
            }
        }
    }
}
