// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The sliding 100 ms forward-power window of A3.4c, with the PEP estimate's digital crest factor
//! (0022 §62): `CF = max(I² + Q²) / mean(I² + Q²)` of the samples fed to the DUC in the window,
//! whatever the TX source: the host's DUC I&Q as the DUC takes them (zeros while the FIFO runs
//! empty), or the constant envelope the keyer's CW waveform and the tune carrier have (on or off
//! each millisecond). The mean forward power is the mean of the coupler readings in the same
//! window. `limits::FwdWindow::pep_estimate_mw` gives mean × CF; no RF in the window (every
//! sample 0): CF 0, the estimate 0.
//!
//! One bin per millisecond, [`BINS`] of them, each tagged with its millisecond: a bin older than
//! the window is overwritten when its slot comes round again and never counts. The DUC input and
//! the coupler are aligned to the millisecond: P-TIM-1 (the delay from the DUC input to the
//! coupler, HIS-18; tb's simulated value 10 ns) is far below one bin. All-zero is the empty
//! window, so the board can keep it in its zeroed DTCM section.
//!
//! The measured PEP and the carrier estimate, for a detector that delivers them (P-SEN-1's
//! detector kind, HIS-11; the forward-power row uses what its kind has, limits.rs): a PEP
//! detector's reading is taken as the PEP of its interval, so the window's PEP is the largest
//! reading in it; with envelope samples each reading is one, and the carrier estimate is the
//! square of their mean amplitude (A3.4c), rounded up (the safe side).

use g7250_safety::limits::FwdWindow;

/// The window's length, ms (A3.4c).
pub const WINDOW_MS: u64 = 100;
/// One bin per millisecond of the window.
pub const BINS: usize = WINDOW_MS as usize;
/// The bins of one block, ms: the window keeps each block's totals as its bins are written, so
/// that it adds up the blocks wholly inside it and walks only the bins of the two at its ends
/// (item 2 on emu's 1 us split on 2a89969e: the walk of all 100 bins at every safety tick was
/// about 196 us keyed at 192, 62 % of tick_limits).
pub const BLOCK_MS: u64 = 10;
/// One more block than the window holds: the window reaches into up to 11 blocks (a partial one
/// at each end), and no two of those may share a slot.
const BLOCKS: usize = BINS / BLOCK_MS as usize + 1;
const _: () = assert!(BINS.is_multiple_of(BLOCK_MS as usize));

/// The DUC's samples per millisecond (192 kHz, B10.7).
pub const SAMPLES_PER_MS: u32 = crate::duc_fifo::SAMPLES_PER_MS as u32;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Bin {
    ms: u64,
    /// Largest I² + Q² of the DUC samples of this millisecond.
    max: u64,
    /// Their sum, and how many.
    sum: u64,
    n: u32,
    /// Coupler readings of this millisecond: how many, and their sum, mW.
    fwd_n: u32,
    fwd_sum: u64,
    /// Their largest, mW, and the sum of their amplitudes, √mW × 256.
    fwd_max: u32,
    fwd_amp_sum: u64,
}

/// The totals of one block of [`BLOCK_MS`] bins ([`FwdWindows`]): the same seven quantities a walk
/// of its bins gives, kept up to date at every write to one of them. All-zero: no block.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Block {
    /// The block's first millisecond (a multiple of BLOCK_MS), valid while `used`.
    start: u64,
    used: bool,
    max: u64,
    sum: u64,
    n: u64,
    fwd_n: u64,
    fwd_sum: u64,
    fwd_max: u32,
    amp_sum: u64,
}

/// What the window adds up: max and saturating sums as the walk of the bins has always taken
/// them, n, fwd_n and fwd_sum as plain sums. Every operation is associative and commutative, so
/// any grouping of the bins (blocks, then the bins at the ends) gives the walk's result exactly.
#[derive(Clone, Copy, Default)]
struct Acc {
    max: u64,
    sum: u64,
    n: u64,
    fwd_n: u64,
    fwd_sum: u64,
    fwd_max: u32,
    amp_sum: u64,
}

impl Acc {
    fn bin(&mut self, b: &Bin) {
        self.max = self.max.max(b.max);
        self.sum = self.sum.saturating_add(b.sum);
        self.n += b.n as u64;
        self.fwd_n += b.fwd_n as u64;
        self.fwd_sum += b.fwd_sum;
        self.fwd_max = self.fwd_max.max(b.fwd_max);
        self.amp_sum = self.amp_sum.saturating_add(b.fwd_amp_sum);
    }
    fn block(&mut self, b: &Block) {
        self.max = self.max.max(b.max);
        self.sum = self.sum.saturating_add(b.sum);
        self.n += b.n;
        self.fwd_n += b.fwd_n;
        self.fwd_sum += b.fwd_sum;
        self.fwd_max = self.fwd_max.max(b.fwd_max);
        self.amp_sum = self.amp_sum.saturating_add(b.amp_sum);
    }
}

/// The window's bins (all-zero: empty).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FwdWindows {
    bins: [Bin; BINS],
    /// Each block's totals, in slot (start / BLOCK_MS) % BLOCKS, for the block whose first
    /// millisecond is `start`.
    blocks: [Block; BLOCKS],
    /// The latest millisecond written: a block's bins are all still its own while this is below
    /// its start + BINS (none of them overwritten by the ring yet).
    newest: u64,
    /// The last millisecond a constant envelope was fed up to ([`FwdWindows::constant`]).
    const_ms: u64,
    /// The key in force started at this millisecond ([`FwdWindows::keyed_at`]): the window never
    /// reaches back before it, so readings from before the key (about 0 W) never dilute a keyed
    /// window (fw-m2's W1 on e0042a37). 0 before the first key.
    key_ms: u64,
    /// Keyed at the last [`FwdWindows::track_key`].
    keyed: bool,
}

impl Default for FwdWindows {
    fn default() -> Self {
        Self::new()
    }
}

/// The DUC's power of one sample as the P2 DUC I&Q carries it: 24-bit I then 24-bit Q, signed,
/// big-endian (6 bytes, B10.7): I² + Q².
pub fn iq_power(s: &[u8]) -> u64 {
    let v = |b: &[u8]| (((b[0] as i32) << 24 | (b[1] as i32) << 16 | (b[2] as i32) << 8) >> 8) as i64;
    let (i, q) = (v(&s[0..3]), v(&s[3..6]));
    (i * i + q * q) as u64
}

/// Samples of a DUC packet (B10.7).
pub const PACKET_SAMPLES: usize = crate::duc_fifo::PACKET_SAMPLES as usize;
/// The packet's power is kept per segment of this many samples. The DUC takes 192 samples a
/// millisecond and a packet holds 240: both multiples of 48, so every run the DUC pass hands
/// the window (a millisecond's part of a packet) is whole segments, and its sum exact (fw-m2's
/// S1 on 7b9b77bd: a share in proportion could put the mean high and CF low at the window's
/// edges).
pub const SEGMENT: usize = 48;
pub const SEGMENTS: usize = PACKET_SAMPLES / SEGMENT;
const _: () = assert!(PACKET_SAMPLES.is_multiple_of(SEGMENT) && (crate::duc_fifo::SAMPLES_PER_MS as usize).is_multiple_of(SEGMENT));

/// A DUC packet's power, taken when it arrives, before the DUC FIFO's lock, so the per-sample work
/// runs with interrupts enabled (DRDY, B11.7); the FIFO keeps it with the packet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PacketPower {
    /// The packet's largest I² + Q².
    pub max: u64,
    /// The sum of I² + Q² of each segment.
    pub sum: [u64; SEGMENTS],
    /// Each segment's last non-zero sample, its index in the segment + 1; 0: all zero (the FIFO's
    /// `last_nonzero_ms`, fw-m2's C1-a: no scan of the samples under the lock).
    pub last_nz: [u8; SEGMENTS],
}

/// [`PacketPower`] of a payload of 6-byte samples ([`iq_power`]).
///
/// One pass a segment, for the DUC I&Q datagram's handling (item 3 of the proposal on emu's
/// proving rerun on 9e0edb2e: 260 us a datagram keyed at 192, the bound in radio tests/read_bounds.rs
/// wants 150 or less): no divide or remainder per sample, a plain sum (a sample's power is below
/// 2^47, so a segment's 48 stay below 2^53), and a sample is non-zero exactly when its power is
/// (I and Q are 24-bit, I² + Q² = 0 only for I = Q = 0), so no byte scan.
///
/// Two samples (12 bytes) at a time as three big-endian 32-bit words, I and Q taken out with
/// shifts (Q1 on emu's PC samples of tr15: 6 byte loads a sample from the payload in AXI SRAM, the
/// data cache off, made packet_power 8 to 10 % of the CPU at 800 datagrams a second); the same
/// values as [`iq_power`] sample by sample, so the same result bit for bit (host-tested).
pub fn packet_power(payload: &[u8]) -> PacketPower {
    let mut p = PacketPower::default();
    let n = (payload.len() / 6).min(PACKET_SAMPLES);
    for (seg, part) in payload[..n * 6].chunks(SEGMENT * 6).enumerate() {
        let (mut sum, mut max, mut last) = (0u64, 0u64, 0u8);
        let mut one = |j: usize, i: i32, q: i32| {
            let w = ((i as i64) * (i as i64) + (q as i64) * (q as i64)) as u64;
            sum += w;
            max = max.max(w);
            if w != 0 {
                last = j as u8 + 1;
            }
        };
        let (pairs, rest) = part.as_chunks::<12>();
        for (k, pr) in pairs.iter().enumerate() {
            let w = pr.as_chunks::<4>().0;
            let (a, b, c) = (u32::from_be_bytes(w[0]), u32::from_be_bytes(w[1]), u32::from_be_bytes(w[2]));
            // Bytes 0-2 I, 3-5 Q of the first sample, 6-8 I, 9-11 Q of the second: each 24-bit
            // half moved to the top of a word, then an arithmetic shift down (sign extended).
            one(2 * k, (a as i32) >> 8, ((a << 24 | b >> 8) as i32) >> 8);
            one(2 * k + 1, ((b << 16 | c >> 16) as i32) >> 8, ((c << 8) as i32) >> 8);
        }
        // A short payload's odd last sample.
        if let [smp] = rest.as_chunks::<6>().0 {
            let v = |b: &[u8]| ((b[0] as i32) << 24 | (b[1] as i32) << 16 | (b[2] as i32) << 8) >> 8;
            one(2 * pairs.len(), v(&smp[0..3]), v(&smp[3..6]));
        }
        p.sum[seg] = sum;
        p.max = p.max.max(max);
        p.last_nz[seg] = last;
    }
    p
}

impl PacketPower {
    /// Samples `lo..hi` of the packet: the largest power (the packet's, never below theirs), the
    /// sum of the segments wholly inside (exact on segment bounds, which every run of the DUC
    /// pass has; below the true sum otherwise: the mean low, CF high, the safe side), and the
    /// last non-zero sample in them (a segment only partly inside with its last non-zero sample
    /// after `hi` counts as non-zero up to `hi - 1`: RF taken as commanded the longer, the safe
    /// side for "RF while not keyed").
    pub fn range(&self, lo: usize, hi: usize) -> (u64, u64, Option<usize>) {
        let hi = hi.min(PACKET_SAMPLES);
        if lo >= hi {
            return (0, 0, None);
        }
        // The segments wholly inside (none when lo and hi fall in one segment).
        let (a, b) = (lo.div_ceil(SEGMENT), hi / SEGMENT);
        let sum = if a < b { self.sum[a..b].iter().fold(0u64, |acc, &x| acc.saturating_add(x)) } else { 0 };
        let mut nz = None;
        for s in (lo / SEGMENT..hi.div_ceil(SEGMENT)).rev() {
            if self.last_nz[s] != 0 {
                let i = s * SEGMENT + self.last_nz[s] as usize - 1;
                if i >= lo {
                    nz = Some(i.min(hi - 1));
                }
                break;
            }
        }
        (self.max, sum, nz)
    }
}

impl FwdWindows {
    pub const fn new() -> Self {
        const Z: Bin = Bin { ms: 0, max: 0, sum: 0, n: 0, fwd_n: 0, fwd_sum: 0, fwd_max: 0, fwd_amp_sum: 0 };
        const B: Block = Block { start: 0, used: false, max: 0, sum: 0, n: 0, fwd_n: 0, fwd_sum: 0, fwd_max: 0, amp_sum: 0 };
        Self { bins: [Z; BINS], blocks: [B; BLOCKS], newest: 0, const_ms: 0, key_ms: 0, keyed: false }
    }

    /// `f` on the bin of `ms` (a fresh one if its slot held another millisecond), and its block's
    /// totals brought up to date: every field of a bin only grows, so each total takes the bin's
    /// growth with the operation the walk would take it with (exact, whatever the order).
    fn with_bin(&mut self, ms: u64, f: impl FnOnce(&mut Bin)) {
        let i = self.slot(ms);
        let old = self.bins[i];
        f(&mut self.bins[i]);
        self.grown(ms, i, &old);
    }

    /// The ring's slot of `ms`, made fresh if it held another millisecond. Not inlined: the
    /// writers share it (flash).
    #[inline(never)]
    fn slot(&mut self, ms: u64) -> usize {
        let i = crate::udiv::div_rem(ms, BINS as u32).1 as usize;
        if self.bins[i].ms != ms {
            self.bins[i] = Bin { ms, ..Bin::default() };
        }
        i
    }

    /// The block of `ms` takes the growth of bin `i` from `old` (see with_bin). Not inlined: the
    /// writers share it (flash).
    #[inline(never)]
    fn grown(&mut self, ms: u64, i: usize, old: &Bin) {
        let new = self.bins[i];
        self.newest = self.newest.max(ms);
        // The block and its slot with 32-bit divides (item B; udiv), the same values as u64 / and %.
        let (block_no, off) = crate::udiv::div_rem(ms, BLOCK_MS as u32);
        let start = ms - off as u64;
        let blk = &mut self.blocks[crate::udiv::div_rem(block_no, BLOCKS as u32).1 as usize];
        if !blk.used || blk.start != start {
            // A block's slot taken by a new block: the bins of the old one in it are stale (the
            // walk skips them too) and come back fresh when written.
            *blk = Block { start, used: true, ..Block::default() };
        }
        blk.max = blk.max.max(new.max);
        blk.sum = blk.sum.saturating_add(new.sum - old.sum);
        blk.n += (new.n - old.n) as u64;
        blk.fwd_n += (new.fwd_n - old.fwd_n) as u64;
        blk.fwd_sum += new.fwd_sum - old.fwd_sum;
        blk.fwd_max = blk.fwd_max.max(new.fwd_max);
        blk.amp_sum = blk.amp_sum.saturating_add(new.fwd_amp_sum - old.fwd_amp_sum);
    }

    /// One sample the DUC took at `ms`, of power `power` (I² + Q², [`iq_power`]; a zero the DUC
    /// gets while the FIFO is empty is a sample of power 0).
    pub fn sample(&mut self, ms: u64, power: u64) {
        self.with_bin(ms, |b| {
            b.max = b.max.max(power);
            b.sum = b.sum.saturating_add(power);
            b.n = b.n.saturating_add(1);
        });
    }

    /// `n` samples taken at `ms` at once, their largest power `max` and their sum `sum` (the DUC
    /// pass sums each millisecond's run first: one bin update per run, not per sample, inside the
    /// DUC FIFO's critical section).
    pub fn run(&mut self, ms: u64, max: u64, sum: u64, n: u32) {
        self.with_bin(ms, |b| {
            b.max = b.max.max(max);
            b.sum = b.sum.saturating_add(sum);
            b.n = b.n.saturating_add(n);
        });
    }

    /// `n` samples of power 0 at `ms` (the DUC's zeros while the FIFO is empty).
    pub fn zeros(&mut self, ms: u64, n: u32) {
        self.with_bin(ms, |b| b.n = b.n.saturating_add(n));
    }

    /// The keyer's CW waveform or the tune carrier, a constant envelope (`on`, or off in a CW
    /// gap), for every millisecond after the last call up to `now`, at most the window: each
    /// millisecond [`SAMPLES_PER_MS`] samples of power 1 or 0 (the scale does not change CF).
    pub fn constant(&mut self, now: u64, on: bool) {
        let from = (self.const_ms + 1).max((now + 1).saturating_sub(WINDOW_MS));
        for ms in from..=now {
            self.with_bin(ms, |b| {
                if on {
                    b.max = b.max.max(1);
                    b.sum = b.sum.saturating_add(SAMPLES_PER_MS as u64);
                }
                b.n = b.n.saturating_add(SAMPLES_PER_MS);
            });
        }
        self.const_ms = self.const_ms.max(now);
    }

    /// A key at `now`: the window starts here (nothing from before the key counts), and so does
    /// the constant envelope.
    pub fn keyed_at(&mut self, now: u64) {
        self.const_ms = now.saturating_sub(1);
        self.key_ms = now;
    }

    /// Whether the key path is keyed now: at the keyed edge the window starts ([`Self::keyed_at`]).
    /// The board calls it first in its sensor step, so that step's window already starts at the
    /// key (fw-m2's K1 on 7b9e02ac: the edge seen later in the pass left that step diluted).
    pub fn track_key(&mut self, keyed: bool, now: u64) {
        if keyed && !self.keyed {
            self.keyed_at(now);
        }
        self.keyed = keyed;
    }

    /// One forward-power reading of the coupler at `ms`, mW.
    pub fn fwd(&mut self, ms: u64, mw: u32) {
        self.with_bin(ms, |b| {
            b.fwd_n = b.fwd_n.saturating_add(1);
            b.fwd_sum = b.fwd_sum.saturating_add(mw as u64);
            b.fwd_max = b.fwd_max.max(mw);
            b.fwd_amp_sum = b.fwd_amp_sum.saturating_add(((mw as u64) << 16).isqrt());
        });
    }

    /// The window ending at `now` (the last [`WINDOW_MS`] milliseconds): `None` without a coupler
    /// reading in it. The crest factor ×1000 is `None` without a sample fed to the DUC in it (a
    /// path with no estimate) and 0 when every sample was 0 (no RF).
    pub fn window(&self, now: u64) -> Option<FwdWindow> {
        // The last 100 ms, never before the key in force (W1).
        let first = (now + 1).saturating_sub(WINDOW_MS).max(self.key_ms);
        // The blocks wholly inside first..=now from their totals, the bins of the rest one by one
        // (at most 2 * BLOCK_MS - 2 of them): the walk of every bin in the window, regrouped.
        let mut a = Acc::default();
        let mut ms = first;
        // The bin's slot, the offset in its block and the block's slot, divided once and then
        // stepped with `ms` (item B: a u64 / or % is the 64-bit division routine on the target).
        let (block_no, off) = crate::udiv::div_rem(first, BLOCK_MS as u32);
        let (mut i, mut off) = (crate::udiv::div_rem(first, BINS as u32).1 as usize, off as u64);
        let mut k = crate::udiv::div_rem(block_no, BLOCKS as u32).1 as usize;
        while ms <= now {
            let blk = &self.blocks[k];
            if off == 0 && ms + BLOCK_MS - 1 <= now && blk.used && blk.start == ms && self.newest < ms + BINS as u64 {
                a.block(blk);
                ms += BLOCK_MS;
                i += BLOCK_MS as usize;
                if i >= BINS {
                    i -= BINS;
                }
                k = if k + 1 == BLOCKS { 0 } else { k + 1 };
            } else {
                if self.bins[i].ms == ms {
                    a.bin(&self.bins[i]);
                }
                ms += 1;
                i = if i + 1 == BINS { 0 } else { i + 1 };
                off += 1;
                if off == BLOCK_MS {
                    off = 0;
                    k = if k + 1 == BLOCKS { 0 } else { k + 1 };
                }
            }
        }
        let Acc { max, sum, n, fwd_n, fwd_sum, fwd_max, amp_sum } = a;
        if fwd_n == 0 {
            return None;
        }
        let crest_x1000 = match (n, sum) {
            (0, _) => None,
            (_, 0) => Some(0),
            _ => Some(crest_x1000(max, n, sum)),
        };
        // The mean amplitude rounded up, squared, rounded up: never below the carrier.
        let amp = amp_sum.div_ceil(fwd_n) as u128;
        let carrier = (amp * amp).div_ceil(1 << 16).min(u32::MAX as u128) as u32;
        Some(FwdWindow { mean_mw: (fwd_sum / fwd_n).min(u32::MAX as u64) as u32, pep_mw: Some(fwd_max), carrier_mw: Some(carrier), crest_x1000 })
    }
}

/// The crest factor ×1000: max × 1000 × n / sum, at most `u32::MAX`. In u64 when the product
/// fits (every window but one of full-scale peaks over thousands of samples), else in u128: the
/// same quotient (0152 (a) cut T3: a u128 division is an inline loop of about 800 instructions on
/// the target, and the window takes it at every tick while keyed).
fn crest_x1000(max: u64, n: u64, sum: u64) -> u32 {
    match max.checked_mul(1000).and_then(|p| p.checked_mul(n)) {
        Some(p) => (p / sum).min(u32::MAX as u64) as u32,
        None => (max as u128 * 1000 * n as u128 / sum as u128).min(u32::MAX as u128) as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_crest_factor_in_u64_is_the_u128_quotient_0152_a_t3() {
        let reference = |max: u64, n: u64, sum: u64| (max as u128 * 1000 * n as u128 / sum as u128).min(u32::MAX as u128) as u32;
        let mut cases = std::vec::Vec::new();
        for max in [1u64, 2, 999, 1 << 20, 1 << 32, 1 << 40, 1 << 47, (1 << 47) - 1, u64::MAX / 1000, u64::MAX / 1000 + 1, u64::MAX] {
            // n is a window's sample count (about 19 200 at most); below 2^32 the u128 form cannot
            // overflow, the range where the two must agree.
            for n in [1u64, 2, 48, 192, 19_200, 1 << 20, u32::MAX as u64] {
                for sum in [1u64, 2, max, max.saturating_mul(n / 2).max(1), max.saturating_mul(n).max(1), u64::MAX] {
                    cases.push((max, n, sum));
                }
            }
        }
        let mut x = 0x853c_49e6_748f_ea9bu64;
        for _ in 0..100_000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            let max = x >> (x % 40);
            let n = (x >> 50) + 1;
            cases.push((max, n, (max.saturating_mul(n) >> (x % 5)).max(1)));
        }
        for (max, n, sum) in cases {
            assert_eq!(crest_x1000(max, n, sum), reference(max, n, sum), "{max} {n} {sum}");
        }
    }

    /// FwdWindows::window as it was before item 2's blocks: every bin walked. The reference the
    /// block form must match exactly.
    fn window_ref(w: &FwdWindows, now: u64) -> Option<FwdWindow> {
        let first = (now + 1).saturating_sub(WINDOW_MS).max(w.key_ms);
        let (mut max, mut sum, mut n, mut fwd_n, mut fwd_sum) = (0u64, 0u64, 0u64, 0u64, 0u64);
        let (mut fwd_max, mut amp_sum) = (0u32, 0u64);
        for b in w.bins.iter().filter(|b| (first..=now).contains(&b.ms)) {
            max = max.max(b.max);
            sum = sum.saturating_add(b.sum);
            n += b.n as u64;
            fwd_n += b.fwd_n as u64;
            fwd_sum += b.fwd_sum;
            fwd_max = fwd_max.max(b.fwd_max);
            amp_sum = amp_sum.saturating_add(b.fwd_amp_sum);
        }
        if fwd_n == 0 {
            return None;
        }
        let crest_x1000 = match (n, sum) {
            (0, _) => None,
            (_, 0) => Some(0),
            _ => Some((max as u128 * 1000 * n as u128 / sum as u128).min(u32::MAX as u128) as u32),
        };
        let amp = amp_sum.div_ceil(fwd_n) as u128;
        let carrier = (amp * amp).div_ceil(1 << 16).min(u32::MAX as u128) as u32;
        Some(FwdWindow { mean_mw: (fwd_sum / fwd_n).min(u32::MAX as u64) as u32, pep_mw: Some(fwd_max), carrier_mw: Some(carrier), crest_x1000 })
    }

    /// Item 2 on emu's 1 us split (2a89969e): the window from its block totals equals the walk of
    /// every bin, after every step of random runs of the writers the board uses (the DUC's runs and
    /// zeros, single samples, the constant envelope, coupler readings, keys and unkeys), with time
    /// moving on by 0 to 30 ms a step (gaps past whole blocks and the window, the ring's wrap,
    /// keys inside a block), late writes to earlier milliseconds, values from 0 to full scale (and
    /// near u64::MAX, where the saturating sums saturate), and window asked at now and before it.
    #[test]
    fn the_window_from_its_block_totals_equals_the_walk_of_every_bin_item_2() {
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut rnd = move || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        for run in 0..300u64 {
            let mut w = FwdWindows::new();
            let mut now = rnd() % 5_000;
            let big = run % 7 == 0;
            for _ in 0..400 {
                now += rnd() % 31;
                let ms = now.saturating_sub(rnd() % 4);
                let v = if big { u64::MAX - rnd() % 1000 } else { rnd() % (1u64 << 49) };
                match rnd() % 9 {
                    0 | 1 => w.run(ms, v, v.saturating_mul(rnd() % 3 + 1), (rnd() % 240) as u32),
                    2 => w.zeros(ms, (rnd() % 192) as u32),
                    3 => w.sample(ms, v),
                    4 => w.constant(now, rnd() % 2 == 0),
                    5 | 6 => w.fwd(ms, (rnd() % 200_000) as u32),
                    7 => w.track_key(rnd() % 3 != 0, now),
                    _ => w.keyed_at(now.saturating_sub(rnd() % 15)),
                }
                for at in [now, now.saturating_sub(rnd() % 120), now + rnd() % 3] {
                    assert_eq!(w.window(at), window_ref(&w, at), "run {run}, now {now}, at {at}");
                }
            }
        }
    }

    /// Item 2: with a full window of 100 ms keyed, window() walks at most 18 bins and merges at
    /// most 10 blocks, against 100 bins before.
    #[test]
    fn a_full_window_walks_at_most_eighteen_bins_item_2() {
        for now in 1_000..1_200u64 {
            let first = (now + 1).saturating_sub(WINDOW_MS);
            let (mut bins, mut blocks, mut ms) = (0, 0, first);
            while ms <= now {
                if ms.is_multiple_of(BLOCK_MS) && ms + BLOCK_MS - 1 <= now {
                    blocks += 1;
                    ms += BLOCK_MS;
                } else {
                    bins += 1;
                    ms += 1;
                }
            }
            assert!(bins <= 18 && blocks <= 10, "now {now}: {bins} bins, {blocks} blocks");
        }
    }
    /// packet_power as it was before item 3 (one sample at a time, a byte scan for non-zero): the
    /// reference the one-pass form must match.
    fn packet_power_ref(payload: &[u8]) -> super::PacketPower {
        let mut p = super::PacketPower::default();
        for (i, smp) in payload.as_chunks::<6>().0.iter().take(super::PACKET_SAMPLES).enumerate() {
            let w = super::iq_power(smp);
            let seg = i / super::SEGMENT;
            p.max = p.max.max(w);
            p.sum[seg] = p.sum[seg].saturating_add(w);
            if smp.iter().any(|&b| b != 0) {
                p.last_nz[seg] = (i % super::SEGMENT + 1) as u8;
            }
        }
        p
    }

    #[test]
    fn the_one_pass_packet_power_equals_the_sample_by_sample_one_on_every_kind_of_packet() {
        // Item 3 on emu's proving rerun on 9e0edb2e: the same max, segment sums and last non-zero
        // samples as before, on random packets, full scale, all zero, sparse ones, single bytes
        // set, and payloads shorter and longer than a packet.
        let mut x: u64 = 0x2545_F491_4F6C_DD1D;
        let mut rnd = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let full = super::PACKET_SAMPLES * 6;
        let mut cases: std::vec::Vec<std::vec::Vec<u8>> = std::vec::Vec::new();
        for _ in 0..200 {
            cases.push((0..full).map(|_| rnd() as u8).collect());
        }
        cases.push(std::vec![0u8; full]);
        cases.push(std::vec![0x7Fu8; full]);
        cases.push(std::vec![0x80u8; full]);
        for k in [0usize, 1, 2, 3, 5, 6, 287, 288, full - 1] {
            let mut v = std::vec![0u8; full];
            v[k] = 1;
            cases.push(v);
            let mut v = std::vec![0u8; full];
            v[k] = 0xFF;
            cases.push(v);
        }
        for _ in 0..50 {
            let mut v = std::vec![0u8; full];
            for _ in 0..(rnd() % 8) {
                let at = (rnd() as usize) % full;
                v[at] = rnd() as u8;
            }
            cases.push(v);
        }
        for len in [0usize, 5, 6, 47 * 6, 48 * 6 + 3, full + 6, full + 100] {
            cases.push((0..len).map(|_| rnd() as u8).collect());
        }
        for c in &cases {
            assert_eq!(super::packet_power(c), packet_power_ref(c), "length {}", c.len());
        }
    }

    #[test]
    fn the_word_load_packet_power_equals_the_reference_bit_for_bit_q1() {
        // Q1 on emu's tr15: random payloads, the edge values in every I and Q, a lone non-zero
        // byte at every index, and every length from 0 to past a packet.
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut rnd = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            x
        };
        let full = super::PACKET_SAMPLES * 6;
        let check = |c: &[u8]| assert_eq!(super::packet_power(c), packet_power_ref(c), "length {}: {:?}", c.len(), &c[..c.len().min(24)]);
        for _ in 0..500 {
            let v: std::vec::Vec<u8> = (0..full).map(|_| rnd() as u8).collect();
            check(&v);
        }
        const EDGES: [i32; 7] = [-8_388_608, -8_388_607, -1, 0, 1, 8_388_606, 8_388_607];
        for _ in 0..300 {
            let mut v = std::vec::Vec::with_capacity(full);
            for _ in 0..super::PACKET_SAMPLES {
                v.extend_from_slice(&iq(EDGES[(rnd() % 7) as usize], EDGES[(rnd() % 7) as usize]));
            }
            check(&v);
        }
        for &e in &EDGES {
            for &f in &EDGES {
                let v: std::vec::Vec<u8> = (0..super::PACKET_SAMPLES).flat_map(|_| iq(e, f)).collect();
                check(&v);
            }
        }
        for k in 0..full {
            for b in [0x01u8, 0x80, 0xFF] {
                let mut v = std::vec![0u8; full];
                v[k] = b;
                check(&v);
            }
        }
        for len in 0..=full + 13 {
            let v: std::vec::Vec<u8> = (0..len).map(|_| rnd() as u8).collect();
            check(&v);
        }
    }

    fn iq(i: i32, q: i32) -> [u8; 6] {
        let (i, q) = (i.to_be_bytes(), q.to_be_bytes());
        [i[1], i[2], i[3], q[1], q[2], q[3]]
    }

    #[test]
    fn the_power_of_a_sample_is_i2_plus_q2_of_its_signed_24_bit_halves() {
        assert_eq!(iq_power(&iq(3, 4)), 25);
        assert_eq!(iq_power(&iq(-3, -4)), 25);
        assert_eq!(iq_power(&iq(-8_388_608, 8_388_607)), 8_388_608u64 * 8_388_608 + 8_388_607u64 * 8_388_607, "full scale");
        assert_eq!(iq_power(&[0; 6]), 0);
    }

    #[test]
    fn a_packets_power_is_kept_per_48_sample_segment_with_its_last_non_zero_sample() {
        // 240 samples: segment 0 holds (3, 4) at 0 and (-6, 8) at 47; segment 2 (1, 0) at 100;
        // the rest zero.
        let mut p = std::vec![0u8; 240 * 6];
        p[0..6].copy_from_slice(&iq(3, 4));
        p[47 * 6..48 * 6].copy_from_slice(&iq(-6, 8));
        p[100 * 6..101 * 6].copy_from_slice(&iq(1, 0));
        let w = packet_power(&p);
        assert_eq!((w.max, w.sum, w.last_nz), (100, [125, 0, 1, 0, 0], [48, 0, 5, 0, 0]));
        // Whole segments: exact sums and the last non-zero sample.
        assert_eq!(w.range(0, 240), (100, 126, Some(100)));
        assert_eq!(w.range(0, 48), (100, 125, Some(47)));
        assert_eq!(w.range(48, 96), (100, 0, None));
        assert_eq!(w.range(96, 240), (100, 1, Some(100)));
        assert_eq!(w.range(144, 240), (100, 0, None));
        // Off segment bounds (never on the DUC pass): the sum of the whole segments only (a lower
        // bound), the last non-zero sample of a partly covered segment up to the range's end.
        assert_eq!(w.range(10, 60), (100, 0, Some(47)));
        assert_eq!(w.range(96, 99), (100, 0, Some(98)), "segment 2's non-zero sample at 100 lies after: up to 98");
        assert_eq!(w.range(101, 144), (100, 0, None), "after segment 2's last non-zero sample");
        assert_eq!(w.range(5, 5), (0, 0, None));
        assert_eq!(packet_power(&[]), PacketPower::default());
    }

    #[test]
    fn the_window_starts_at_the_key_so_readings_from_before_it_never_dilute_it_w1() {
        // fw-m2's W1: unkeyed 0 W readings for 80 ms, then a key at 1080 with 3x the bound: the
        // first keyed window sees only the keyed readings.
        let mut w = FwdWindows::new();
        for ms in 1000..1080 {
            w.fwd(ms, 0);
        }
        w.keyed_at(1080);
        w.sample(1080, 400);
        w.fwd(1080, 150_000);
        let f = w.window(1080).unwrap();
        assert_eq!((f.mean_mw, f.pep_mw, f.crest_x1000), (150_000, Some(150_000), Some(1000)));
        // 20 ms in: still only keyed readings.
        for ms in 1081..1100 {
            w.sample(ms, 400);
            w.fwd(ms, 150_000);
        }
        assert_eq!(w.window(1099).unwrap().mean_mw, 150_000);
        // Without the key the same window would have averaged in the 0 W readings.
        let mut v = FwdWindows::new();
        for ms in 1000..1100 {
            v.fwd(ms, if ms < 1080 { 0 } else { 150_000 });
        }
        assert_eq!(v.window(1099).unwrap().mean_mw, 30_000);
    }

    #[test]
    fn a_constant_envelope_has_cf_1_and_the_pep_estimate_is_the_mean_a3_4c() {
        let mut w = FwdWindows::new();
        for ms in 1000..1100 {
            for _ in 0..SAMPLES_PER_MS {
                w.sample(ms, iq_power(&iq(1_000_000, 0)));
            }
            w.fwd(ms, 50_000);
        }
        let f = w.window(1099).unwrap();
        assert_eq!((f.mean_mw, f.crest_x1000, f.pep_estimate_mw()), (50_000, Some(1000), Some(50_000)));
    }

    #[test]
    fn a_two_tone_has_cf_2_so_the_estimate_is_twice_the_mean_a3_4c() {
        // Two equal tones: the envelope's power goes 0 to 4 A² and averages 2 A²: CF 2.
        let mut w = FwdWindows::new();
        let a = 100_000.0f64;
        for ms in 0..100u64 {
            for k in 0..SAMPLES_PER_MS as u64 {
                let t = (ms * SAMPLES_PER_MS as u64 + k) as f64;
                let (f1, f2) = (2.0 * core::f64::consts::PI * t / 192.0, 2.0 * core::f64::consts::PI * t * 3.0 / 192.0);
                let (i, q) = (a * (f1.cos() + f2.cos()), a * (f1.sin() + f2.sin()));
                w.sample(ms, iq_power(&iq(i.round() as i32, q.round() as i32)));
            }
            w.fwd(ms, 40_000);
        }
        let f = w.window(99).unwrap();
        let cf = f.crest_x1000.unwrap();
        assert!((1990..=2010).contains(&cf), "{cf}");
        assert!((79_600..=80_400).contains(&f.pep_estimate_mw().unwrap()));
    }

    #[test]
    fn the_window_slides_over_the_last_100_ms_and_old_bins_never_count() {
        let mut w = FwdWindows::new();
        // A loud first 50 ms, then a quiet constant carrier.
        for ms in 0..50 {
            w.sample(ms, 400);
            w.fwd(ms, 10_000);
        }
        let quiet = |w: &mut FwdWindows, r: core::ops::Range<u64>| {
            for ms in r {
                w.sample(ms, 100);
                w.fwd(ms, 2_000);
            }
        };
        quiet(&mut w, 50..100);
        // At 99: half and half: max 400, mean 250: CF 1.6; mean power 6 W.
        let f = w.window(99).unwrap();
        assert_eq!((f.crest_x1000, f.mean_mw), (Some(1600), 6_000));
        // At 149: the loud part has left the window.
        quiet(&mut w, 100..150);
        let f = w.window(149).unwrap();
        assert_eq!((f.crest_x1000, f.mean_mw), (Some(1000), 2_000));
        quiet(&mut w, 150..200);
        // At 250: the bins of 151-199 and 250 (whose slot held 150, now forgotten).
        w.sample(250, 100);
        w.fwd(250, 1);
        let f = w.window(250).unwrap();
        assert_eq!((f.mean_mw, f.crest_x1000), ((49 * 2_000 + 1) / 50, Some(1000)));
        // At 400: every other bin is older than the window: 400 alone.
        w.sample(400, 5);
        w.fwd(400, 7);
        let f = w.window(400).unwrap();
        assert_eq!((f.mean_mw, f.crest_x1000), (7, Some(1000)));
    }

    #[test]
    fn the_window_gives_the_largest_reading_as_pep_and_the_mean_amplitude_squared_as_the_carrier_a3_4c() {
        // AM, 25 W carrier, 100 % sine modulation, envelope samples: amplitude √25 W × (1 + sin):
        // power 0 to 100 W, mean 37.5 W, PEP 100 W, carrier estimate 25 W (A3.4c's example).
        let mut w = FwdWindows::new();
        let n = 1000u64;
        for k in 0..n {
            let a = 1.0 + (2.0 * core::f64::consts::PI * k as f64 / 40.0).sin();
            w.fwd(k / 10, (25_000.0 * a * a).round() as u32);
        }
        let f = w.window(99).unwrap();
        assert_eq!(f.pep_mw, Some(100_000));
        assert!((37_400..=37_600).contains(&f.mean_mw), "{}", f.mean_mw);
        let c = f.carrier_mw.unwrap();
        assert!((25_000..=25_100).contains(&c), "the carrier, never below it: {c}");
        // A constant reading: PEP, mean and carrier the same, the carrier not below it.
        let mut w = FwdWindows::new();
        for ms in 0..100 {
            w.fwd(ms, 40_000);
        }
        let f = w.window(99).unwrap();
        assert_eq!((f.pep_mw, f.mean_mw), (Some(40_000), 40_000));
        assert!((40_000..=40_001).contains(&f.carrier_mw.unwrap()));
    }

    #[test]
    fn track_key_starts_the_window_at_the_keyed_edge_and_only_there_k1() {
        let mut w = FwdWindows::new();
        for ms in 1000..1080 {
            w.track_key(false, ms);
            w.fwd(ms, 0);
        }
        // The sensor step of the key's millisecond: the edge first, then the reading and the window.
        w.track_key(true, 1080);
        w.fwd(1080, 150_000);
        w.sample(1080, 1);
        assert_eq!(w.window(1080).unwrap().mean_mw, 150_000, "the first keyed step undiluted");
        // Still keyed: the start stays.
        w.track_key(true, 1090);
        w.fwd(1090, 50_000);
        assert_eq!(w.window(1090).unwrap().mean_mw, 100_000);
        // Unkeyed and keyed again: a new start.
        w.track_key(false, 1100);
        w.track_key(true, 1200);
        w.fwd(1200, 7);
        assert_eq!(w.window(1200).unwrap().mean_mw, 7);
    }

    #[test]
    fn no_rf_gives_cf_0_no_sample_no_estimate_no_reading_no_window() {
        let mut w = FwdWindows::new();
        w.zeros(10, SAMPLES_PER_MS);
        w.fwd(10, 0);
        let f = w.window(10).unwrap();
        assert_eq!((f.crest_x1000, f.pep_estimate_mw()), (Some(0), Some(0)), "every sample 0: no RF, the estimate 0");
        let mut w = FwdWindows::new();
        w.fwd(10, 5_000);
        assert_eq!(w.window(10).unwrap().crest_x1000, None, "no sample fed to the DUC: no estimate (A3.4c: must not key)");
        let mut w = FwdWindows::new();
        w.sample(10, 7);
        assert_eq!(w.window(10), None, "no coupler reading");
        assert_eq!(FwdWindows::new().window(0), None);
    }

    #[test]
    fn underflow_zeros_and_cw_gaps_raise_the_crest_factor() {
        // DUC I&Q at constant power for 50 ms, then the FIFO runs empty: zeros for 50 ms.
        let mut w = FwdWindows::new();
        for ms in 0..100 {
            if ms < 50 {
                for _ in 0..SAMPLES_PER_MS {
                    w.sample(ms, 9);
                }
            } else {
                w.zeros(ms, SAMPLES_PER_MS);
            }
            w.fwd(ms, 1_000);
        }
        assert_eq!(w.window(99).unwrap().crest_x1000, Some(2000));
        // The keyer's CW: on 25 ms of every 100: CF 4 (a constant envelope keyed a quarter of the time).
        let mut w = FwdWindows::new();
        w.keyed_at(1000);
        for ms in 1000..1100u64 {
            w.constant(ms, (ms - 1000) < 25);
            w.fwd(ms, 1_000);
        }
        assert_eq!(w.window(1099).unwrap().crest_x1000, Some(4000));
        // The tune carrier: always on: CF 1, fed per pass with gaps between passes.
        let mut w = FwdWindows::new();
        w.keyed_at(500);
        for ms in (500..600u64).step_by(7) {
            w.constant(ms, true);
            w.fwd(ms, 10_000);
        }
        w.constant(599, true);
        assert_eq!(w.window(599).unwrap().crest_x1000, Some(1000));
    }
}
