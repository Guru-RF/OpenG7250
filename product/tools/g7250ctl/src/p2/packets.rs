// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Host side of the G7250-P2 packets (spec part B): the C&C packets a host sends (General,
//! DDC-specific, DUC-specific, High Priority), register packets both ways, and the packets the
//! radio sends (High Priority status, DDC0 I&Q). Byte offsets are those of Tables B6-1, B6-2,
//! B7-1, B7-2, B9-1 and B10-1. Every multi-byte field is MSB first (B2.5).

/// Radio ports (Table B2-1).
pub mod port {
    pub const GENERAL: u16 = 1024;
    pub const DDC_SPECIFIC: u16 = 1025;
    pub const DUC_SPECIFIC: u16 = 1026;
    pub const HIGH_PRIORITY: u16 = 1027;
    pub const DUC_IQ: u16 = 1029;
    pub const DDC0_IQ: u16 = 1035;
    pub const REGISTERS: u16 = 7250;
    /// The radio sends the High Priority status packet from this port (B9.2).
    pub const HP_STATUS: u16 = 1025;
}

/// Lengths: General and DUC-specific 60 bytes, DDC-specific and High Priority 1444 (\[P2\]).
pub const SHORT_LEN: usize = 60;
pub const LONG_LEN: usize = 1444;

/// The scale of the phase word (B3.8, B6.8): 2^32 per 122 880 000 Hz.
pub const PHASE_CLOCK_HZ: u64 = 122_880_000;

/// Frequency in Hz to the phase word of B3.8 (rounded to the nearest step).
pub fn phase_word(hz: u64) -> u32 {
    (((hz << 32) + PHASE_CLOCK_HZ / 2) / PHASE_CLOCK_HZ) as u32
}

/// The phase word back to Hz (rounded).
pub fn phase_hz(word: u32) -> u64 {
    ((word as u64) * PHASE_CLOCK_HZ + (1 << 31)) >> 32
}

/// Whether the frequency phase word `w` gives is below / above `hz` (exact: w x 122 880 000
/// against hz x 2^32).
fn gives_below(w: u32, hz: u64) -> bool {
    (w as u128) * (PHASE_CLOCK_HZ as u128) < (hz as u128) << 32
}

fn gives_above(w: u32, hz: u64) -> bool {
    (w as u128) * (PHASE_CLOCK_HZ as u128) > (hz as u128) << 32
}

/// The phase word for `hz` inside the range `lo..=hi`: the nearest word, one step inward if the
/// frequency it gives would fall outside. Any rounding is accepted, but every check uses the
/// frequency the word gives (B3.8; spec 071057f): at a lower edge such as 7.000 MHz the nearest
/// word gives 6 999 999.99 Hz, outside the range, so it rounds up there.
pub fn phase_word_in(hz: u64, lo: u64, hi: u64) -> u32 {
    let w = phase_word(hz);
    if gives_below(w, lo) {
        w + 1
    } else if gives_above(w, hi) {
        w - 1
    } else {
        w
    }
}

/// The DUC0 word for `hz`: inside the TX range that holds it (`ranges`, from the capability
/// record's `tx_band`), else the nearest word (a frequency outside every range does not key).
pub fn duc_word(hz: u64, ranges: &[(u64, u64)]) -> u32 {
    ranges.iter().find(|r| (r.0..=r.1).contains(&hz)).map_or(phase_word(hz), |r| phase_word_in(hz, r.0, r.1))
}

fn put_seq(p: &mut [u8], seq: u32) {
    p[0..4].copy_from_slice(&seq.to_be_bytes());
}

/// General packet (Table B7-1): command 0x00, default ports (zero), phase word (byte 37 bit 3,
/// B3.8), the hardware timer bit (byte 38 bit 0, B5.6), Big-Endian 3-byte samples (byte 39,
/// B6.3), PA enable (byte 58 bit 0, B10.10).
pub fn general(seq: u32, hw_timer: bool, pa_enable: bool) -> Vec<u8> {
    let mut p = vec![0u8; SHORT_LEN];
    put_seq(&mut p, seq);
    p[4] = 0x00;
    p[37] = 1 << 3;
    p[38] = hw_timer as u8;
    p[39] = 0b101;
    p[58] = pa_enable as u8;
    p
}

/// DDC-specific packet (Table B6-2): one ADC, DDC0 enable (byte 7 bit 0), ADC0 for DDC0,
/// the rate in ksps (bytes 18-19), 24-bit samples (byte 22).
pub fn ddc_specific(seq: u32, enable: bool, rate_ksps: u16) -> Vec<u8> {
    let mut p = vec![0u8; LONG_LEN];
    put_seq(&mut p, seq);
    p[4] = 1;
    p[7] = enable as u8;
    p[17] = 0;
    p[18..20].copy_from_slice(&rate_ksps.to_be_bytes());
    p[22] = 24;
    p
}

/// DUC-specific packet (Table B10-1): no CW, no EER, keyer speed 0 (forms no element), DUC0 at
/// 192 ksps and 24 bits.
pub fn duc_specific(seq: u32) -> Vec<u8> {
    let mut p = vec![0u8; SHORT_LEN];
    put_seq(&mut p, seq);
    p[14..16].copy_from_slice(&192u16.to_be_bytes());
    p[16] = 24;
    p
}

/// What the High Priority packet carries (Table B7-2).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HighPriority {
    /// Byte 4 bit 0.
    pub run: bool,
    /// Byte 4 bit 1: a TX request (B10.1). Set only by a command that was given the key flag.
    pub ptt: bool,
    /// Bytes 9-12: DDC0 phase word.
    pub ddc0: u32,
    /// Bytes 329-332: DUC0 phase word.
    pub duc0: u32,
    /// Byte 345: DUC0 drive level.
    pub drive: u8,
    /// Byte 1443: step attenuator ADC0 in dB (honoured to the nearest step once P-RF-4 is set,
    /// 0101; ignored before).
    pub att0: u8,
}

pub fn high_priority(seq: u32, h: &HighPriority) -> Vec<u8> {
    let mut p = vec![0u8; LONG_LEN];
    put_seq(&mut p, seq);
    p[4] = h.run as u8 | (h.ptt as u8) << 1;
    p[9..13].copy_from_slice(&h.ddc0.to_be_bytes());
    p[329..333].copy_from_slice(&h.duc0.to_be_bytes());
    p[345] = h.drive;
    p[1443] = h.att0;
    p
}

/// DUC I&Q samples per packet (B10.7: 240 at 192 ksps, 1.25 ms).
pub const DUC_SAMPLES: usize = 240;
/// The DUC rate in samples per second (B10.6, B10.7).
pub const DUC_RATE: u32 = 192_000;

/// DUC0 I&Q packet (B10.7): sequence number, then 240 samples of 24-bit I and Q, MSB first.
/// A constant (I, Q) is a carrier at the DUC0 frequency.
pub fn duc_iq(seq: u32, i: i32, q: i32) -> Vec<u8> {
    let mut p = Vec::with_capacity(4 + 6 * DUC_SAMPLES);
    p.extend(seq.to_be_bytes());
    let (ib, qb) = (i.to_be_bytes(), q.to_be_bytes());
    for _ in 0..DUC_SAMPLES {
        p.extend(&ib[1..]);
        p.extend(&qb[1..]);
    }
    p
}

/// What a key sends as DUC0 I&Q (B10.7), at the I&Q amplitude of the key.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Signal {
    /// A constant (I, Q): a carrier at the DUC0 frequency.
    #[default]
    Cw,
    /// Two equal tones at DUC0 ± spacing / 2, each at half the amplitude, so that the peak
    /// envelope (PEP) is the amplitude, as a CW carrier's (measurement-protocols.md 2.4). The
    /// samples are I = A cos(2π (spacing / 2) t), Q = 0.
    TwoTone { spacing_hz: f64 },
}

/// The samples `start .. start + n` of `signal` at amplitude `amp` (counts) and `DUC_RATE`.
pub fn signal_samples(signal: Signal, amp: i32, start: u64, n: usize) -> Vec<(i32, i32)> {
    match signal {
        Signal::Cw => vec![(amp, 0); n],
        Signal::TwoTone { spacing_hz } => {
            let w = std::f64::consts::PI * spacing_hz / DUC_RATE as f64;
            (0..n as u64).map(|k| ((amp as f64 * (w * (start + k) as f64).cos()).round() as i32, 0)).collect()
        }
    }
}

/// DUC0 I&Q packet (B10.7) of the samples given (240 of them), MSB first.
pub fn duc_iq_samples(seq: u32, samples: &[(i32, i32)]) -> Vec<u8> {
    let mut p = Vec::with_capacity(4 + 6 * samples.len());
    p.extend(seq.to_be_bytes());
    for (i, q) in samples {
        p.extend(&i.to_be_bytes()[1..]);
        p.extend(&q.to_be_bytes()[1..]);
    }
    p
}

/// Register packet (B8.1): sequence number, then (address u16, value u32) pairs; 4 + 6n bytes,
/// 1 <= n <= 240.
pub fn registers(seq: u32, pairs: &[(u16, u32)]) -> Vec<u8> {
    assert!(!pairs.is_empty() && pairs.len() <= 240, "1 to 240 pairs (B8.1)");
    let mut p = Vec::with_capacity(4 + 6 * pairs.len());
    p.extend(seq.to_be_bytes());
    for (a, v) in pairs {
        p.extend(a.to_be_bytes());
        p.extend(v.to_be_bytes());
    }
    p
}

/// The pairs of a register packet; padding (address 0xFFFF, or the pair (0, 0)) and a trailing
/// incomplete pair are left out (B8.1).
pub fn parse_registers(p: &[u8]) -> Vec<(u16, u32)> {
    p.get(4..)
        .unwrap_or_default()
        .as_chunks::<6>()
        .0
        .iter()
        .map(|c| (u16::from_be_bytes([c[0], c[1]]), u32::from_be_bytes([c[2], c[3], c[4], c[5]])))
        .filter(|&(a, v)| a != 0xFFFF && (a, v) != (0, 0))
        .collect()
}

/// The High Priority status packet (Table B9-1), raw words as sent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HpStatus {
    pub seq: u32,
    /// Byte 4 bit 0.
    pub ptt_in: bool,
    /// Byte 5 bit 0.
    pub adc0_overload: bool,
    /// Bytes 6-7.
    pub exciter_power: u16,
    /// Bytes 14-15.
    pub forward_power: u16,
    /// Bytes 22-23.
    pub reverse_power: u16,
    /// Byte 30: bit 0 DDC FIFO overflow, bit 2 DUC FIFO underflow.
    pub fifo_flags: u8,
    /// Bytes 39-40.
    pub adc0_max: u16,
    /// Bytes 49-50.
    pub supply: u16,
}

/// A High Priority status packet is at least 60 bytes (Table B9-1 ends at byte 59).
pub fn parse_hp_status(p: &[u8]) -> Option<HpStatus> {
    if p.len() < 60 {
        return None;
    }
    let u16_at = |i: usize| u16::from_be_bytes([p[i], p[i + 1]]);
    Some(HpStatus {
        seq: u32::from_be_bytes([p[0], p[1], p[2], p[3]]),
        ptt_in: p[4] & 1 != 0,
        adc0_overload: p[5] & 1 != 0,
        exciter_power: u16_at(6),
        forward_power: u16_at(14),
        reverse_power: u16_at(22),
        fifo_flags: p[30],
        adc0_max: u16_at(39),
        supply: u16_at(49),
    })
}

/// A DDC0 I&Q packet (Table B6-1).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DdcPacket {
    pub seq: u32,
    pub bits: u16,
    /// (I, Q), sign-extended from 24 bits, in time order.
    pub samples: Vec<(i32, i32)>,
}

fn i24(b: &[u8]) -> i32 {
    (u32::from_be_bytes([b[0], b[1], b[2], 0]) as i32) >> 8
}

/// Reads bytes 14-15 for the count, as B6.4 tells a host to; None if the packet is shorter than
/// that count says or the sample size is not 24 bits.
pub fn parse_ddc(p: &[u8]) -> Option<DdcPacket> {
    if p.len() < 16 {
        return None;
    }
    let bits = u16::from_be_bytes([p[12], p[13]]);
    let n = u16::from_be_bytes([p[14], p[15]]) as usize;
    if bits != 24 || p.len() < 16 + 6 * n {
        return None;
    }
    let samples = p[16..16 + 6 * n].as_chunks::<6>().0.iter().map(|c| (i24(&c[0..3]), i24(&c[3..6]))).collect();
    Some(DdcPacket { seq: u32::from_be_bytes([p[0], p[1], p[2], p[3]]), bits, samples })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_two_tone_signal() {
        let amp = 4_000_000;
        assert_eq!(signal_samples(Signal::Cw, amp, 7, 3), vec![(amp, 0); 3]);
        assert_eq!(duc_iq_samples(1, &signal_samples(Signal::Cw, 0x123456, 0, DUC_SAMPLES)), duc_iq(1, 0x123456, 0), "CW: the same bytes as before");
        // 1 kHz spacing: tones at +-500 Hz, the envelope's period 2 ms (384 samples).
        let s = signal_samples(Signal::TwoTone { spacing_hz: 1000.0 }, amp, 0, 768);
        assert_eq!(s[0], (amp, 0), "the peak is the amplitude: PEP as CW");
        assert!(s.iter().all(|x| x.0.abs() <= amp && x.1 == 0));
        assert_eq!(s[192].0, -amp, "half a period of 500 Hz later");
        // Continuous across packets: samples 240.. are the same however they are cut.
        assert_eq!(signal_samples(Signal::TwoTone { spacing_hz: 1000.0 }, amp, 240, 10), s[240..250].to_vec());
        // The mean power is half the CW power (mean = PEP / 2, 2.4).
        let p: f64 = s.iter().map(|x| (x.0 as f64 / amp as f64).powi(2)).sum::<f64>() / s.len() as f64;
        assert!((p - 0.5).abs() < 1e-3, "{p}");
    }

    #[test]
    fn phase_words() {
        // 14.1 MHz: 2^32 * 14.1e6 / 122.88e6, rounded.
        assert_eq!(phase_word(14_100_000), 492_830_720);
        assert_eq!(phase_hz(phase_word(14_100_000)), 14_100_000);
        assert_eq!(phase_word(0), 0);
        assert_eq!(phase_hz(phase_word(54_000_000)), 54_000_000);
    }

    /// The TX ranges of Table A3-0 (the record's `tx_band`).
    const RANGES: [(u64, u64); 10] = [
        (1_800_000, 2_000_000),
        (3_500_000, 3_900_000),
        (7_000_000, 7_200_000),
        (10_100_000, 10_150_000),
        (14_000_000, 14_350_000),
        (18_068_000, 18_168_000),
        (21_000_000, 21_450_000),
        (24_890_000, 24_990_000),
        (28_000_000, 29_700_000),
        (50_000_000, 54_000_000),
    ];

    #[test]
    fn duc_words_at_the_range_edges_stay_inside() {
        // The nearest word at 7.000 MHz gives a frequency just below it: the case of 071057f.
        assert!(gives_below(phase_word(7_000_000), 7_000_000));
        for (lo, hi) in RANGES {
            for hz in [lo, hi] {
                let w = duc_word(hz, &RANGES);
                assert!(!gives_below(w, lo) && !gives_above(w, hi), "{hz} Hz in {lo}..={hi}: word {w}");
                // Never more than one step from the nearest word.
                assert!(w.abs_diff(phase_word(hz)) <= 1);
            }
        }
        // Inside a range, and outside every range, the nearest word is kept.
        assert_eq!(duc_word(7_100_000, &RANGES), phase_word(7_100_000));
        assert_eq!(duc_word(5_000_000, &RANGES), phase_word(5_000_000));
    }

    #[test]
    fn layouts() {
        let g = general(7, true, false);
        assert_eq!((g.len(), &g[0..4], g[4], g[37], g[38], g[39], g[58]), (60, &[0, 0, 0, 7][..], 0, 8, 1, 5, 0));
        let d = ddc_specific(0, true, 192);
        assert_eq!((d.len(), d[4], d[7], d[17], &d[18..20], d[22]), (1444, 1, 1, 0, &[0, 192][..], 24));
        let u = duc_specific(0);
        assert_eq!((u.len(), u[5], u[9], &u[14..16], u[16]), (60, 0, 0, &[0, 192][..], 24));
        let h = high_priority(1, &HighPriority { run: true, ptt: false, ddc0: 0x01020304, duc0: 0x0a0b0c0d, drive: 9, att0: 12 });
        assert_eq!((h.len(), h[4], &h[9..13], &h[329..333], h[345], h[1443]), (1444, 1, &[1, 2, 3, 4][..], &[10, 11, 12, 13][..], 9, 12));
        assert_eq!(high_priority(0, &HighPriority { ptt: true, ..Default::default() })[4], 2);
    }

    #[test]
    fn duc_packets() {
        let p = duc_iq(5, 0x123456, -2);
        assert_eq!(p.len(), 1444);
        assert_eq!(&p[0..4], &[0, 0, 0, 5]);
        assert_eq!(&p[4..10], &[0x12, 0x34, 0x56, 0xFF, 0xFF, 0xFE]);
        assert_eq!(&p[1438..1444], &[0x12, 0x34, 0x56, 0xFF, 0xFF, 0xFE]);
    }

    #[test]
    fn register_packets() {
        let p = registers(3, &[(0x0307, 0), (0x0100, 1)]);
        assert_eq!(p.len(), 4 + 12);
        let mut with_padding = p.clone();
        with_padding.extend([0xFF, 0xFF, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0x03]);
        assert_eq!(parse_registers(&with_padding), vec![(0x0307, 0), (0x0100, 1)]);
        assert!(parse_registers(&[0, 0, 0]).is_empty());
    }

    #[test]
    fn ddc_samples_are_signed_24_bit() {
        let mut p = vec![0u8; 16];
        p[12..14].copy_from_slice(&24u16.to_be_bytes());
        p[14..16].copy_from_slice(&2u16.to_be_bytes());
        p.extend([0x7F, 0xFF, 0xFF, 0x80, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x01]);
        let d = parse_ddc(&p).unwrap();
        assert_eq!(d.samples, vec![(8_388_607, -8_388_608), (-1, 1)]);
        p.truncate(20);
        assert!(parse_ddc(&p).is_none(), "shorter than its count");
    }

    #[test]
    fn hp_status_fields() {
        let mut p = vec![0u8; 60];
        p[5] = 1;
        p[14..16].copy_from_slice(&1234u16.to_be_bytes());
        p[22..24].copy_from_slice(&56u16.to_be_bytes());
        p[49..51].copy_from_slice(&3000u16.to_be_bytes());
        let s = parse_hp_status(&p).unwrap();
        assert_eq!((s.adc0_overload, s.forward_power, s.reverse_power, s.supply), (true, 1234, 56, 3000));
        assert!(parse_hp_status(&p[..59]).is_none());
    }
}
