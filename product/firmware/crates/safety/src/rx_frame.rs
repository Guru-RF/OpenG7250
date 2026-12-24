// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! P-RX-2: the DDC0 values of the 0x01 configuration frame, from the unit's calibration set
//! (A1.12; Annex P "P-RX-2 route"; decision 0060), and the frame built from them.
//!
//! The values are per unit and come from the unit's factory calibration, confirmed on the radio
//! (T-B6-28): they are never in this image. The firmware writes byte 0 and bytes 9-18 as given
//! and does not interpret them (0060 point 2).
//!
//! Frame layout ([HIS] HIS 80 at his/next 4333c01a, gate review 187): byte 0 status flags; three
//! big-endian 32-bit NCO words at offsets 1, 5 and 19 (HIGH); bytes 9-18 other fields incl.
//! per-rate calibration; byte 18 bits 7:6 most likely the rate index, 0-3 as 384/192/96/48 kS/s
//! (PROBABLE); byte 23 not the rate index, its meaning not known (the earlier line that it was is
//! withdrawn). P-RX-2 (Table P-1; 0060's correction, spec/draft 9b27f505) gives each rate's frame
//! as captured: byte 23, byte 0 and bytes 9-18, the entry's rate told by its byte 18 bits 7:6.
//!
//! A frame is built only with a [`BusPermit`](crate::fpga_gate::BusPermit): P-RX-2 alone does
//! not open the FPGA bus gate, whose timing parameters still come from a cleared HIS.

use crate::fpga_gate::BusPermit;

/// The value of P-RX-2 does not decode (A1.12 item 1: status 48).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bad;

/// The values for one offered DDC0 rate, as captured (Table P-1 P-RX-2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RateFrame {
    /// Byte 0 of the frame in receive (bit 2 clear, 0146).
    pub byte0: u8,
    /// Bytes 9-18 of the frame for this rate; byte 18 bits 7:6 the rate index ([HIS] HIS 80).
    pub bytes_9_18: [u8; 10],
    /// Byte 23 of the frame, its meaning not known ([HIS] HIS 80): written as captured. The field
    /// P-RX-2's entries once named the rate index (0060's correction).
    pub byte23: u8,
}

impl RateFrame {
    /// The frame's rate index: byte 18 bits 7:6 ([HIS] HIS 80, PROBABLE).
    pub const fn rate_index(&self) -> u8 {
        self.bytes_9_18[9] >> 6
    }
}

/// Flags byte of the P-RX-2 encoding (Table P-1).
pub const FLAG_IQ_SWAPPED: u8 = 0x01;
pub const FLAG_SPECTRUM_INVERTED: u8 = 0x02;

/// A decoded P-RX-2 value (Table P-1 encoding).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RxCal {
    pub flags: u8,
    /// Byte offset of the DDC0 tuning word: 1 or 5.
    pub ddc0_offset: u8,
    /// The other receive tuning word (at offset 5 or 1) and the word at offset 19 (transmit,
    /// HYPOTHESIS; frozen until P-TX-1), from the capture at its lowest frequency: written
    /// unchanged whatever DDC0 is tuned to, as the bytes given (big-endian in the frame).
    pub other_word: [u8; 4],
    pub word_19: [u8; 4],
    /// Per rate index 0-3 (384, 192, 96, 48 kS/s): its frame values, if offered.
    pub rates: [Option<RateFrame>; 4],
}

/// The emulator DDC0 build's simulated P-RX-2 (0134 (a) item 2; Annex P "Emulator DDC0 build"):
/// a value of the build, never of a calibration set, in no other build. Its source is the cleared
/// HIS 80 and the emulator model's behaviour as cleared by gate review 36 (0134 H2 to H6), never
/// the radio's:
/// - the rate index in byte 18 bits 7:6, as [HIS] HIS 80 at his/next 4333c01a gives it, and, for
///   H3 (the model takes byte 23 bits 0-1 as the rate index), in byte 23 too, until the model
///   follows HIS 80 (Annex P "Emulator DDC0 build"; 0134's correction, spec/draft 9b27f505);
/// - H4: byte 0, bytes 9-18 and the tuning words are ignored by the model, so byte 0, bytes 9-17,
///   byte 18's other bits, the other receive word and the word at offset 19 are 0 (P-RX-2's own
///   bytes, spec 2660af7). The host's DDC0 tuning word (B3.8)
///   goes to the offset this simulated P-RX-2 names, offset 1: the build's choice; on the radio
///   P-RX-2 says which of offsets 1 and 5 is DDC0 ([HIS] HIS 80 F4-Q3; gate review 43 W1). It is
///   written again at each retune (T-B11-17 judges that path); the model records it and ignores
///   it;
/// - H5: the first value of a sample is I, then Q, so no flag;
/// - H6: no frame value transmits; byte 0 is 0, so the transmit enable is clear whatever it is.
///
/// 384 kS/s is not offered (P-NET-1, as in every build); 192, 96 and 48 are.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
pub const EMULATOR_PRX2: RxCal = RxCal {
    flags: 0,
    ddc0_offset: 1,
    other_word: [0; 4],
    word_19: [0; 4],
    rates: [None, Some(emulator_rate(1)), Some(emulator_rate(2)), Some(emulator_rate(3))],
};

/// One rate of [`EMULATOR_PRX2`]: the index in byte 18 bits 7:6 and in byte 23, all else 0.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
const fn emulator_rate(idx: u8) -> RateFrame {
    let mut b = [0u8; 10];
    b[9] = idx << 6;
    RateFrame { byte0: 0, bytes_9_18: b, byte23: idx }
}

/// The rate of each rate index ([HIS] HIS 80), kS/s.
pub const RATE_KSPS: [u16; 4] = [384, 192, 96, 48];

const ENTRY: usize = 12;
const HEAD: usize = 10;

impl RxCal {
    /// Decode the Table P-1 encoding: flags (u8), tuning-word offset (u8: 1 or 5), the other
    /// receive tuning word (u32), the word at offset 19 (u32), then per offered rate: rate index
    /// (u8), byte 0 (u8), bytes 9-18 (10 bytes). At least one rate; no rate twice; no flag bit
    /// other than bits 0 and 1; a rate index of 0-3.
    pub fn decode(v: &[u8]) -> Result<RxCal, Bad> {
        if v.len() < HEAD {
            return Err(Bad);
        }
        let (flags, off, rest) = (&v[0], &v[1], &v[HEAD..]);
        if flags & !(FLAG_IQ_SWAPPED | FLAG_SPECTRUM_INVERTED) != 0 || !matches!(off, 1 | 5) {
            return Err(Bad);
        }
        let mut other_word = [0u8; 4];
        other_word.copy_from_slice(&v[2..6]);
        let mut word_19 = [0u8; 4];
        word_19.copy_from_slice(&v[6..10]);
        if rest.is_empty() || rest.len() % ENTRY != 0 {
            return Err(Bad);
        }
        let mut rates = [None; 4];
        // Each entry: byte 23, byte 0, bytes 9-18, as captured; its rate is byte 18 bits 7:6.
        for e in rest.as_chunks::<ENTRY>().0 {
            let mut b = [0u8; 10];
            b.copy_from_slice(&e[2..12]);
            let r = RateFrame { byte23: e[0], byte0: e[1], bytes_9_18: b };
            let i = r.rate_index() as usize;
            // 0146 (a): byte 0 bit 2, the FPGA's TX enable ([HIS] HIS 80), MUST be 0.
            if rates[i].is_some() || r.byte0 & TX_ENABLE_BIT != 0 {
                return Err(Bad);
            }
            rates[i] = Some(r);
        }
        Ok(RxCal { flags: *flags, ddc0_offset: *off, other_word, word_19, rates })
    }

    /// The `ddc_rates` bits (B4.8: bit 0 48, bit 1 96, bit 2 192, bit 3 384) of the rates that
    /// have a frame; a rate without one is not offered (0060 point 2.4).
    pub fn rate_mask(&self) -> u8 {
        let mut m = 0;
        for (i, r) in self.rates.iter().enumerate() {
            if r.is_some() {
                m |= 1 << (3 - i);
            }
        }
        m
    }

    /// The rate index of a rate in kS/s, if this set has a frame for it.
    pub fn rate_index(&self, ksps: u16) -> Option<u8> {
        let i = RATE_KSPS.iter().position(|&r| r == ksps)?;
        self.rates[i].map(|_| i as u8)
    }

    /// One 0x04 sample pair as read from the FPGA, in host order: I and Q swapped back if flag
    /// bit 0, then Q negated after any swap if flag bit 1; both give (Q, -I) (Table P-1). The
    /// flags act on the samples only, never on a tuning word.
    pub fn sample(&self, first: i32, second: i32) -> (i32, i32) {
        let (i, q) = if self.flags & FLAG_IQ_SWAPPED != 0 { (second, first) } else { (first, second) };
        if self.flags & FLAG_SPECTRUM_INVERTED != 0 { (i, q.wrapping_neg()) } else { (i, q) }
    }
}

/// Byte 0 bit 2 of the 0x01 frame: most likely the FPGA's TX enable ([HIS] HIS 80: PROBABLE,
/// rests on disassembly). HIS 80: new firmware MUST keep it clear in every 0x01 write outside a
/// key sequence that passed all A3 conditions. 0146 (a) (B6.1, A3.5, Table P-1 P-RX-2):
/// - a P-RX-2 entry with it set does not decode ([`RxCal::decode`]): `SET_CALIBRATION` gets 48, a
///   stored set with it is not held at start (A1.12 items 1 and 2), DDC0 not offered (reason 2);
/// - the board checks it again before each 0x01 write ([`frame_writable`]): a frame with it set is
///   not written, and the firmware enters the fault state with `INTERNAL_ERROR`.
///
/// No key overlay sets it while the HIS gives keyseq::FACTS no transmit-enable bits; a build
/// that gives a key sequence bit 2 must let [`frame_writable`] pass that key frame alone.
pub const TX_ENABLE_BIT: u8 = 1 << 2;

/// Whether a 0x01 frame may go on the bus (0146; B6.1): byte 0 bit 2 ([`TX_ENABLE_BIT`]) clear.
/// The board asks it before each write; false: the frame is not written and the firmware enters
/// the fault state with `INTERNAL_ERROR` (A3.5).
///
/// It refuses any frame with bit 2, the key frame included (gate review 189, O1). That is right
/// while keyseq::FACTS gives no transmit-enable bit, so no key sequence asks for bit 2. If the HIS
/// ever gives bit 2 to the key sequence, this must admit exactly that key frame, written by a key
/// sequence that passed all A3 conditions (HIS 80's MUST), and still refuse bit 2 in every other
/// frame.
pub const fn frame_writable(f: &[u8; 24]) -> bool {
    f[0] & TX_ENABLE_BIT == 0
}

/// The 0x01 configuration frame in receive for DDC0 at `ksps`, tuned by the phase word `word`
/// (B3.8; High Priority bytes 9-12), or `None` if P-RX-2 has no frame for that rate. The other
/// receive tuning word and the word at offset 19 are P-RX-2's, unchanged (Table P-1). Crate
/// private: the board builds every frame through [`ConfigFrame`], the one builder.
pub(crate) fn config_frame(_permit: &BusPermit, cal: &RxCal, ksps: u16, word: u32) -> Option<[u8; 24]> {
    let idx = cal.rate_index(ksps)?;
    let r = cal.rates[idx as usize]?;
    let mut f = [0u8; 24];
    // P-RX-2's byte 0 as stored: its decode refuses bit 2 (0146 (a)).
    f[0] = r.byte0;
    let o = cal.ddc0_offset as usize;
    f[o..o + 4].copy_from_slice(&word.to_be_bytes());
    let other = if o == 1 { 5 } else { 1 };
    f[other..other + 4].copy_from_slice(&cal.other_word);
    f[19..23].copy_from_slice(&cal.word_19);
    // Bytes 9-18 as captured, byte 18's bits 7:6 the rate index already; byte 23 as captured.
    f[9..19].copy_from_slice(&r.bytes_9_18);
    debug_assert!(r.rate_index() == idx, "an entry's byte 18 names its rate");
    f[23] = r.byte23;
    Some(f)
}

/// Why [`ConfigFrame::tx_enable`] built no frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TxRefused {
    /// The HIS gives no bits for the FPGA's transmit enable (keyseq::FACTS: `bits: None`).
    BitsUnknown,
    /// Not byte 0, the one byte HIS 80 names for the transmit status bits; the others hold the
    /// tuning words, the per-rate values and the rate index.
    NotByte0,
    /// No receive frame built yet: there is nothing to put the bits on.
    NoReceiveFrame,
    /// The receive frame already sets one of the bits, so taking the overlay off could not clear
    /// it: the transmit enable would stay on in receive.
    AlreadySetInReceive,
}

/// The one builder of the 0x01 configuration frame (fw-m2's integration check, I2): the receive
/// frame ([`config_frame`]: P-RX-2, the DDC0 word and rate) and, over it, the FPGA's transmit
/// enable bits (`keyseq::FpgaTxEnable`) while a key sequence has set them. Every 0x01 frame the
/// board writes comes from here, so a retune while keyed keeps the transmit bits, and RF off (the
/// bits off) keeps the receive tuning. The overlay is refused while the HIS gives no bits
/// (today), so the frame is the receive frame alone.
///
/// RF off (A3.9a item 1c; fw-m2's F1 on a7fec969): from [`ConfigFrame::tx_disable`] on, every frame
/// it gives carries the transmit bits off, a DDC0 retune or rate frame included (a free retry of
/// RF off), until a frame with them off is on the bus ([`ConfigFrame::off_written`]); only then
/// does it stop holding that the FPGA may have them ([`ConfigFrame::tx_on`]). So the transmit bits
/// reach a frame only between a `tx_enable` and the next `tx_disable`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ConfigFrame {
    rx: Option<[u8; 24]>,
    tx: Option<u8>,
    /// RF off asked for and not yet on the bus: frames carry the bits off.
    off_owed: bool,
}

impl ConfigFrame {
    pub const fn new() -> Self {
        Self { rx: None, tx: None, off_owed: false }
    }

    /// The frame to write now: the receive frame, with the transmit bits while they are on and
    /// no RF off is owed.
    pub fn frame(&self) -> Option<[u8; 24]> {
        let mut f = self.rx?;
        let keyed = match (self.tx, self.off_owed) {
            (Some(bits), false) => {
                f[0] |= bits;
                true
            }
            // While RF off is owed the frame is the RF off: the bits off whatever the receive
            // frame holds (fw-m2's M1 on 6c96b03f).
            (Some(bits), true) => {
                f[0] &= !bits;
                false
            }
            (None, _) => false,
        };
        // HIS 80's MUST: TX enable only under the key overlay (TX_ENABLE_BIT).
        debug_assert!(keyed || f[0] & TX_ENABLE_BIT == 0, "a receive or RF-off frame with the TX enable");
        Some(f)
    }

    /// Whether the FPGA may hold the transmit bits: set by a key, until a frame with them off is
    /// on the bus.
    pub fn tx_on(&self) -> bool {
        self.tx.is_some()
    }

    /// Whether RF off is owed: asked for, its frame not yet on the bus.
    pub fn off_owed(&self) -> bool {
        self.off_owed
    }

    /// A frame of this builder is on the bus: if RF off was owed, its frame (every frame carries
    /// the bits off then) has reached the FPGA, so the bits are off.
    pub fn off_written(&mut self) {
        if self.off_owed {
            (self.tx, self.off_owed) = (None, false);
        }
    }

    /// A new receive setting (DDC0 at `ksps`, tuned by `word`): the frame to write, the transmit
    /// bits kept if they are on. `None`, and nothing changed, if P-RX-2 has no frame for the rate,
    /// or if the transmit bits are on and the new receive frame already sets one of them.
    pub fn receive(&mut self, permit: &BusPermit, cal: &RxCal, ksps: u16, word: u32) -> Option<[u8; 24]> {
        let f = config_frame(permit, cal, ksps, word)?;
        // A receive frame setting a transmit bit is refused while the bits are on or RF off is
        // owed (fw-m2's M1 on 6c96b03f): it would be the key's frame or the RF off frame.
        if let Some(bits) = self.tx
            && f[0] & bits != 0
        {
            return None;
        }
        self.rx = Some(f);
        self.frame()
    }

    /// The transmit enable on (a key sequence's `KeyStep::FpgaTxEnable`): the frame to write,
    /// or why there is none (nothing changed then).
    pub fn tx_enable(&mut self, _permit: &BusPermit, en: crate::keyseq::FpgaTxEnable) -> Result<[u8; 24], TxRefused> {
        let bits = en.bits.ok_or(TxRefused::BitsUnknown)?;
        if en.frame_byte != 0 {
            return Err(TxRefused::NotByte0);
        }
        let rx = self.rx.ok_or(TxRefused::NoReceiveFrame)?;
        if rx[0] & bits != 0 {
            return Err(TxRefused::AlreadySetInReceive);
        }
        (self.tx, self.off_owed) = (Some(bits), false);
        Ok(self.frame().unwrap_or(rx))
    }

    /// The transmit enable off (RF off, `UnkeyStep::RfOff`): the receive frame alone, or `None`
    /// if none was built (then the FPGA never had the bits from here either). RF off is owed from
    /// here until [`ConfigFrame::off_written`]: the caller keeps this state even when its write
    /// fails, so no later frame carries the bits again.
    pub fn tx_disable(&mut self, _permit: &BusPermit) -> Option<[u8; 24]> {
        if self.tx.is_some() {
            self.off_owed = true;
        }
        self.frame()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 0146 (a), T-A1-112's decode and write cases (B6.1, Table P-1 P-RX-2; [HIS] HIS 80): for
    /// every byte 0, an entry with bit 2 set does not decode, and one without it decodes and goes
    /// into the frame as stored (bit 0 included). frame_writable refuses exactly the frames with
    /// bit 2 set; every frame the builder gives from a decoded P-RX-2 (receive, RF off, a retune)
    /// is writable.
    #[test]
    fn p_rx_2_with_byte_0_bit_2_does_not_decode_and_no_frame_with_it_is_writable_0146() {
        let p = BusPermit::for_test();
        for v in 0..=255u8 {
            let decoded = RxCal::decode(&value(0, 1, &[entry(1, v, 0)]));
            let mut f = [0u8; 24];
            f[0] = v;
            assert_eq!(frame_writable(&f), v & TX_ENABLE_BIT == 0, "byte 0 {v:#04x}");
            if v & TX_ENABLE_BIT != 0 {
                assert_eq!(decoded, Err(Bad), "bit 2 set, byte 0 {v:#04x}: does not decode");
                continue;
            }
            let c = decoded.expect("bit 2 clear: decodes");
            let f = config_frame(&p, &c, 192, 0x0ECB_1C2A).unwrap();
            assert_eq!(f[0], v, "byte 0 {v:#04x} as stored");
            let mut b = ConfigFrame::new();
            assert!(frame_writable(&b.receive(&p, &c, 192, 0x0ECB_1C2A).unwrap()), "receive, byte 0 {v:#04x}");
            assert!(frame_writable(&b.tx_disable(&p).unwrap()), "RF off, byte 0 {v:#04x}");
            assert!(frame_writable(&b.receive(&p, &c, 192, 0x1000_0000).unwrap()), "a retune, byte 0 {v:#04x}");
        }
        // One bad entry among good ones refuses the whole P-RX-2 (the set gets 48).
        assert_eq!(RxCal::decode(&value(0, 1, &[entry(1, 0x01, 0), entry(2, 0x04, 0)])), Err(Bad));
        assert_eq!(TX_ENABLE_BIT, 0x04);
    }

    #[test]
    fn the_emulator_prx2_frame_carries_the_rate_in_byte_18_and_byte_23_the_hosts_word_and_never_transmits_0134() {
        // 0134 H2 to H6 with 0134's correction (spec/draft 9b27f505): per offered rate, the rate
        // index in byte 18 bits 7:6 ([HIS] HIS 80 at his/next 4333c01a) and in byte 23 for the
        // model's H3, the DDC0 word the host's, every other byte 0 (H4), samples I then Q (H5),
        // byte 0 clear of any transmit bit (H6).
        let p = BusPermit::for_test();
        let c = EMULATOR_PRX2;
        assert_eq!(c.rate_mask(), 0b0111, "192, 96, 48 kS/s; not 384 (P-NET-1)");
        assert_eq!(c.sample(5, -6), (5, -6), "I then Q, no swap, no inversion");
        let word = 0x0ECB_1C2A;
        for (idx, ksps) in [(1u8, 192u16), (2, 96), (3, 48)] {
            let f = config_frame(&p, &c, ksps, word).unwrap();
            let mut want = [0u8; 24];
            want[1..5].copy_from_slice(&word.to_be_bytes());
            want[18] = idx << 6;
            want[23] = idx;
            assert_eq!(f, want, "{ksps} kS/s");
            assert_eq!(c.rates[idx as usize].unwrap().rate_index(), idx);
            // Through the one builder, with every byte-0 bit as a possible transmit enable: the
            // receive frame is taken and byte 0 holds none of them.
            let mut b = ConfigFrame::new();
            let r = b.receive(&p, &c, ksps, word).expect("taken");
            assert_eq!(r[0], 0);
        }
        assert_eq!(config_frame(&p, &c, 384, word), None);
    }

    /// An entry for rate `idx`: byte 23 = idx (any value is data), byte 0 `b0`, bytes 9-17 `fill`,
    /// byte 18 `fill`'s low six bits with the index in bits 7:6.
    fn entry(idx: u8, b0: u8, fill: u8) -> [u8; 12] {
        let mut e = [fill; 12];
        e[0] = idx;
        e[1] = b0;
        e[11] = (fill & 0x3F) | idx << 6;
        e
    }

    /// Bytes 9-18 as [`entry`] gives them.
    fn bytes(idx: u8, fill: u8) -> [u8; 10] {
        let mut b = [fill; 10];
        b[9] = (fill & 0x3F) | idx << 6;
        b
    }

    fn value(flags: u8, off: u8, entries: &[[u8; 12]]) -> std::vec::Vec<u8> {
        let mut v = std::vec![flags, off, 0xA1, 0xA2, 0xA3, 0xA4, 0xB1, 0xB2, 0xB3, 0xB4];
        for e in entries {
            v.extend_from_slice(e);
        }
        v
    }

    #[test]
    fn table_p1_decode() {
        let v = value(0x03, 5, &[entry(3, 0x40, 0x11), entry(1, 0x41, 0x22)]);
        let c = RxCal::decode(&v).unwrap();
        assert_eq!((c.flags, c.ddc0_offset), (3, 5));
        assert_eq!((c.other_word, c.word_19), ([0xA1, 0xA2, 0xA3, 0xA4], [0xB1, 0xB2, 0xB3, 0xB4]));
        assert_eq!(c.rates[3], Some(RateFrame { byte0: 0x40, bytes_9_18: bytes(3, 0x11), byte23: 3 }));
        assert_eq!(c.rates[1], Some(RateFrame { byte0: 0x41, bytes_9_18: bytes(1, 0x22), byte23: 1 }));
        assert_eq!((c.rates[0], c.rates[2]), (None, None));
        // 48 (index 3) and 192 (index 1): ddc_rates bits 0 and 2.
        assert_eq!(c.rate_mask(), 0b0101);
        assert_eq!(c.rate_index(48), Some(3));
        assert_eq!(c.rate_index(96), None, "a rate without a frame is not offered");
        assert_eq!(c.rate_index(1536), None);
    }

    #[test]
    fn table_p1_rejects() {
        let e = entry(3, 0, 0);
        assert_eq!(RxCal::decode(&[]), Err(Bad));
        assert_eq!(RxCal::decode(&[0, 1]), Err(Bad), "no words");
        assert_eq!(RxCal::decode(&value(0, 1, &[])), Err(Bad), "no rate");
        assert_eq!(RxCal::decode(&value(0, 1, &[e])[..13]), Err(Bad), "short entry after the words");
        assert_eq!(RxCal::decode(&value(0x04, 1, &[e])), Err(Bad), "unknown flag bit");
        for off in [0u8, 2, 4, 6, 19] {
            assert_eq!(RxCal::decode(&value(0, off, &[e])), Err(Bad), "offset {off}");
        }
        // The rate is byte 18 bits 7:6: two entries naming one rate are refused, whatever byte 23.
        let mut other = entry(3, 0, 0);
        other[0] = 0x7E;
        assert_eq!(RxCal::decode(&value(0, 1, &[e, other])), Err(Bad), "byte 18 names rate 3 twice");
        assert_eq!(RxCal::decode(&value(0, 1, &[e, e])), Err(Bad), "a rate twice");
        let mut v = value(0, 1, &[e]);
        v.pop();
        assert_eq!(RxCal::decode(&v), Err(Bad), "short entry");
        v.extend_from_slice(&[0, 0]);
        assert_eq!(RxCal::decode(&v), Err(Bad), "trailing bytes");
        assert!(RxCal::decode(&value(0, 1, &[entry(0, 0, 0), entry(1, 0, 0), entry(2, 0, 0), entry(3, 0, 0)])).is_ok());
        // Byte 23 is data (0060's correction): any value decodes and goes into the frame.
        let mut any = entry(1, 0, 0);
        any[0] = 0xFF;
        let c = RxCal::decode(&value(0, 1, &[any])).unwrap();
        assert_eq!((c.rates[1].unwrap().byte23, c.rate_index(192)), (0xFF, Some(1)));
        assert_eq!(config_frame(&BusPermit::for_test(), &c, 192, 0).unwrap()[23], 0xFF);
    }

    #[test]
    fn samples_follow_the_flags() {
        let mut c = RxCal::decode(&value(0, 1, &[entry(3, 0, 0)])).unwrap();
        assert_eq!(c.sample(10, -20), (10, -20));
        c.flags = FLAG_IQ_SWAPPED;
        assert_eq!(c.sample(10, -20), (-20, 10));
        c.flags = FLAG_SPECTRUM_INVERTED;
        assert_eq!(c.sample(10, -20), (10, 20));
        c.flags = FLAG_IQ_SWAPPED | FLAG_SPECTRUM_INVERTED;
        assert_eq!(c.sample(10, -20), (-20, -10));
    }

    #[test]
    fn frame_layout() {
        // No permit can exist in this build (gate closed); the layout is checked with a
        // test-only permit.
        let p = BusPermit::for_test();
        // 0xA1: bit 0 set, bit 2 clear (an entry with bit 2 does not decode, 0146).
        let mut e = entry(2, 0xA1, 0);
        e[2..12].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 0x8A]); // byte 18: rate 2 in bits 7:6
        for off in [1u8, 5] {
            let c = RxCal::decode(&value(0, off, &[e])).unwrap();
            let f = config_frame(&p, &c, 96, 0x1234_5678).unwrap();
            assert_eq!(f[0], 0xA1, "byte 0 as stored");
            assert_eq!(&f[off as usize..off as usize + 4], &[0x12, 0x34, 0x56, 0x78]);
            let other = if off == 1 { 5 } else { 1 };
            assert_eq!(&f[other..other + 4], &[0xA1, 0xA2, 0xA3, 0xA4], "the other receive word unchanged");
            assert_eq!(&f[9..19], &[1, 2, 3, 4, 5, 6, 7, 8, 9, 0x8A], "bytes 9-18 as captured, byte 18 with the rate");
            assert_eq!(&f[19..23], &[0xB1, 0xB2, 0xB3, 0xB4], "the offset-19 word unchanged");
            // Unchanged whatever DDC0 is tuned to; the flags never touch a word.
            let g = config_frame(&p, &RxCal { flags: 3, ..c }, 96, 0).unwrap();
            assert_eq!((&g[other..other + 4], &g[19..23]), (&f[other..other + 4], &f[19..23]));
            assert_eq!(f[23], 2, "byte 23 as captured");
            assert_eq!(config_frame(&p, &c, 48, 0), None);
        }
    }

    fn cal_96() -> RxCal {
        // 0xA0: bit 2 clear (0146).
        let mut e = entry(2, 0xA0, 0);
        e[2..12].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 0x8A]); // byte 18: rate 2 in bits 7:6
        RxCal::decode(&value(0, 1, &[e])).unwrap()
    }

    const TX: crate::keyseq::FpgaTxEnable = crate::keyseq::FpgaTxEnable { frame_byte: 0, bits: Some(0x01) };

    #[test]
    fn the_one_builder_keeps_every_receive_byte_under_the_transmit_bits_i2() {
        let p = BusPermit::for_test();
        let c = cal_96();
        let mut b = ConfigFrame::new();
        let rx = b.receive(&p, &c, 96, 0x1111_2222).unwrap();
        assert_eq!(rx, config_frame(&p, &c, 96, 0x1111_2222).unwrap(), "in receive, the receive frame exactly");
        let tx = b.tx_enable(&p, TX).unwrap();
        assert_eq!(tx[0], rx[0] | 0x01);
        assert_eq!(&tx[1..], &rx[1..], "every other byte is the receive frame's");
        // A retune while the bits are on keeps them, and takes the new word.
        let tx2 = b.receive(&p, &c, 96, 0x3333_4444).unwrap();
        assert_eq!(tx2[0], rx[0] | 0x01);
        assert_eq!(&tx2[1..5], &[0x33, 0x33, 0x44, 0x44]);
        // RF off: the receive frame of the word in force, the bits gone.
        assert_eq!(b.tx_disable(&p).unwrap(), config_frame(&p, &c, 96, 0x3333_4444).unwrap());
        assert!(b.tx_on() && b.off_owed(), "until the RF off frame is on the bus (F1)");
        b.off_written();
        assert!(!b.tx_on());
    }

    #[test]
    fn the_transmit_bits_are_refused_while_the_his_gives_none_and_in_every_unsafe_case_i2() {
        let p = BusPermit::for_test();
        let c = cal_96();
        let mut b = ConfigFrame::new();
        assert_eq!(b.tx_enable(&p, TX), Err(TxRefused::NoReceiveFrame));
        let rx = b.receive(&p, &c, 96, 7).unwrap();
        // Today: keyseq::FACTS gives byte 0 with no bits.
        assert_eq!(b.tx_enable(&p, crate::keyseq::FACTS.fpga_tx_enable.unwrap()), Err(TxRefused::BitsUnknown));
        assert_eq!(b.tx_enable(&p, crate::keyseq::FpgaTxEnable { frame_byte: 23, bits: Some(1) }), Err(TxRefused::NotByte0));
        // P-RX-2's byte 0 is 0xA0: bit 7 is set in the receive frame, so a bit-7 overlay could
        // never come off.
        assert_eq!(rx[0], 0xA0);
        assert_eq!(b.tx_enable(&p, crate::keyseq::FpgaTxEnable { frame_byte: 0, bits: Some(0x80) }), Err(TxRefused::AlreadySetInReceive));
        assert_eq!((b.frame(), b.tx_on()), (Some(rx), false), "a refusal changes nothing");
        // A rate without a frame changes nothing either.
        assert_eq!(b.receive(&p, &c, 48, 9), None);
        assert_eq!(b.frame(), Some(rx));
    }

    #[test]
    fn after_rf_off_no_frame_carries_the_transmit_bits_a_retune_retries_it_and_only_a_written_frame_ends_it_f1() {
        // fw-m2's F1 on a7fec969 (A3.9a item 1c): a failed RF off keeps the FPGA's bits assumed on,
        // but a DDC0 retune frame written while RF off is owed carries them off.
        let p = BusPermit::for_test();
        let c = cal_96();
        let mut b = ConfigFrame::new();
        let rx = b.receive(&p, &c, 96, 7).unwrap();
        assert_eq!(rx[0] & 0x01, 0);
        assert_eq!(b.tx_enable(&p, TX).unwrap()[0] & 0x01, 0x01, "keyed: the bits on");
        assert_eq!(b.receive(&p, &c, 96, 8).unwrap()[0] & 0x01, 0x01, "a retune while keyed keeps them");
        // RF off asked for; its write fails (the board keeps the state anyway).
        assert_eq!(b.tx_disable(&p).unwrap()[0] & 0x01, 0);
        assert!(b.tx_on() && b.off_owed(), "the FPGA may still hold the bits");
        // Retunes while owed: their frames carry the bits off.
        assert_eq!(b.receive(&p, &c, 96, 9).unwrap()[0] & 0x01, 0, "a retune is a free retry of RF off");
        assert_eq!(b.receive(&p, &c, 96, 10).unwrap()[0] & 0x01, 0);
        assert_eq!(b.frame().unwrap()[0] & 0x01, 0);
        // One of them on the bus: the bits are off, nothing owed.
        b.off_written();
        assert!(!b.tx_on() && !b.off_owed());
        assert_eq!(b.receive(&p, &c, 96, 11).unwrap()[0] & 0x01, 0);
        // A new key sets them again; off_written without an owed RF off changes nothing.
        b.tx_enable(&p, TX).unwrap();
        b.off_written();
        assert!(b.tx_on());
        assert_eq!(b.frame().unwrap()[0] & 0x01, 0x01);
        // tx_disable with nothing on owes nothing.
        let mut q = ConfigFrame::new();
        q.receive(&p, &c, 96, 1).unwrap();
        q.tx_disable(&p);
        assert!(!q.off_owed());
    }

    #[test]
    fn the_transmit_bits_reach_a_frame_only_between_a_tx_enable_and_the_next_tx_disable_f1() {
        // Every sequence of six builder steps: a frame carries the bits exactly when the last of
        // tx_enable and tx_disable was tx_enable.
        let p = BusPermit::for_test();
        let c = cal_96();
        for seq in 0u32..(1 << 12) {
            let mut b = ConfigFrame::new();
            b.receive(&p, &c, 96, 1).unwrap();
            let mut enabled = false;
            for k in 0..6 {
                match seq >> (2 * k) & 3 {
                    0 => {
                        b.tx_enable(&p, TX).unwrap();
                        enabled = true;
                    }
                    1 => {
                        b.tx_disable(&p);
                        enabled = false;
                    }
                    2 => {
                        b.receive(&p, &c, 96, k as u32);
                    }
                    _ => b.off_written(),
                }
                assert_eq!(b.frame().unwrap()[0] & 0x01 != 0, enabled, "{seq:#x} step {k}");
            }
        }
    }

    #[test]
    fn while_rf_off_is_owed_a_receive_frame_setting_a_transmit_bit_is_refused_m1() {
        // fw-m2's M1 on 6c96b03f: a frame setting a TX bit itself would go out as the RF off.
        let p = BusPermit::for_test();
        let c = cal_96();
        let mut b = ConfigFrame::new();
        b.receive(&p, &c, 96, 7).unwrap();
        // The same calibration with byte 0 carrying bit 0 (TX's bit).
        let bad = {
            let mut e = entry(2, 0xA1, 0);
            e[2..12].copy_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8, 9, 0x8A]); // byte 18: rate 2 in bits 7:6
            RxCal::decode(&value(0, 1, &[e])).unwrap()
        };
        assert_eq!(config_frame(&p, &bad, 96, 7).unwrap()[0] & 0x01, 0x01, "the bad frame sets TX's bit");
        b.tx_enable(&p, TX).unwrap();
        assert_eq!(b.receive(&p, &bad, 96, 7), None, "keyed: refused");
        b.tx_disable(&p);
        assert!(b.off_owed());
        assert_eq!(b.receive(&p, &bad, 96, 7), None, "owed: refused");
        assert_eq!(b.frame().unwrap()[0] & 0x01, 0, "the frame in force stays the RF off");
        b.off_written();
        assert!(b.receive(&p, &bad, 96, 7).is_some(), "with nothing on or owed, the bit is the receive frame's own");
    }
}
