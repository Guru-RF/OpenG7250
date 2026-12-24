//! P-RX-2 (Annex P, Table P-1, spec/draft 90097d9): the FPGA configuration frame values from the
//! unit's factory calibration. Encoding: flags (u8: bit 0 I and Q swapped, bit 1 spectrum
//! inverted), tuning-word offset (u8: 1 or 5), the other receive tuning word (u32), the word at
//! offset 19 (u32), then per offered rate: byte 23 (u8), byte 0 (u8), bytes 9-18 (10 bytes), each as captured.
//! An entry's rate index is byte 18 bits 7:6 (spec 9b27f505, HIS 80: 0 to 3 for 384 to 48 ksps); byte 23, once read
//! as the rate index, is written as captured. The entries are matched to the offered rates by that index: each
//! offered rate exactly one entry; two entries naming the same rate, or an offered rate with none, do not decode
//! (spec d62e87bf; decode_offered).
//! The flags act on the 0x04 samples bit 0 first, then bit 1 (negate Q after any swap): both set
//! give (Q, -I). In every rate's entry byte 0 bit 2 (the FPGA's TX enable, HIS 80, PROBABLE) must be 0: an entry
//! with it set does not decode (0146, spec e9c8deb2), so SET_CALIBRATION gets 48 and a stored one is not held.
//!
//! MIT, Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rate {
    /// frame byte 23 as captured (read as the rate index until spec 9b27f505)
    pub index: u8,
    pub byte0: u8,
    pub bytes9_18: [u8; 10],
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Prx2 {
    pub swap_iq: bool,
    pub invert: bool,
    pub tuning_offset: u8,
    pub other_tuning_word: u32,
    pub word19: u32,
    pub rates: Vec<Rate>,
}

impl Rate {
    /// The entry's rate index: byte 18 bits 7:6 (spec 9b27f505; HIS 80 reads 0 to 3 as 384, 192, 96, 48 ksps).
    pub fn rate_index(&self) -> u8 {
        self.bytes9_18[9] >> 6
    }
}

/// A simulated P-RX-2 in this encoding, the same value as the bench's simulated_prx2(): flags 0, tuning-word offset 1,
/// the other tuning word and the word at offset 19 zero, then one entry for each rate index 0-3 (384 to 48 ksps, so
/// every rate a build may offer has its entry, spec d62e87bf), each with byte 23 the same number, byte 0 zero and
/// bytes 9-18 zero but for the rate in byte 18 bits 7:6. Not a unit's factory values: it only decodes (A1.12 item 1).
pub fn simulated() -> Vec<u8> {
    let mut v = vec![0, 1];
    v.extend_from_slice(&[0; 8]);
    for r in 0..4u8 {
        v.extend_from_slice(&[r, 0]);
        v.extend_from_slice(&[0; 9]);
        v.push(r << 6);
    }
    v
}

/// Byte 0 bit 2 of a rate's entry: the FPGA's TX enable (HIS 80; 0146).
pub const TX_ENABLE: u8 = 0b100;

/// Decode a P-RX-2 value; None if it does not have the structure above, or a rate's byte 0 has bit 2 set (0146).
pub fn decode(v: &[u8]) -> Option<Prx2> {
    if v.len() < 10 || (v.len() - 10) % 12 != 0 {
        return None;
    }
    let off = v[1];
    if off != 1 && off != 5 {
        return None;
    }
    let rd = |i: usize| u32::from_be_bytes([v[i], v[i + 1], v[i + 2], v[i + 3]]);
    let rates = v[10..]
        .chunks(12)
        .map(|c| {
            let mut b = [0u8; 10];
            b.copy_from_slice(&c[2..12]);
            Rate { index: c[0], byte0: c[1], bytes9_18: b }
        })
        .collect::<Vec<Rate>>();
    if rates.iter().any(|r| r.byte0 & TX_ENABLE != 0) {
        return None;
    }
    Some(Prx2 { swap_iq: v[0] & 1 != 0, invert: v[0] & 2 != 0, tuning_offset: off, other_tuning_word: rd(2), word19: rd(6), rates })
}

/// The ddc_rates bit of a rate index (HIS 80: 0 to 3 for 384, 192, 96, 48 ksps; ddc_rates bits 3 to 0, B4.8).
pub fn rate_bit(index: u8) -> u32 {
    3 - index.min(3) as u32
}

/// Decode a P-RX-2 value against the offered rates (record ddc_rates, B4.8): as decode, and its entries matched to
/// them by byte 18 bits 7:6, each offered rate exactly one entry; two entries naming the same rate, or an offered rate
/// with none, do not decode (spec d62e87bf). An entry for a rate not offered is taken as captured.
pub fn decode_offered(v: &[u8], ddc_rates: u32) -> Option<Prx2> {
    let p = decode(v)?;
    let mut seen = 0u32;
    for r in &p.rates {
        let b = 1 << rate_bit(r.rate_index());
        if seen & b != 0 {
            return None;
        }
        seen |= b;
    }
    (ddc_rates & 0x0F & !seen == 0).then_some(p)
}

impl Prx2 {
    /// One 0x04 sample (I, Q) as DDC0 delivers it: bit 0 first (swap), then bit 1 (negate Q).
    pub fn apply(&self, i: i32, q: i32) -> (i32, i32) {
        let (i, q) = if self.swap_iq { (q, i) } else { (i, q) };
        if self.invert { (i, -q) } else { (i, q) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(flags: u8, off: u8, rates: u8) -> Vec<u8> {
        let mut v = vec![flags, off];
        v.extend_from_slice(&0x1122_3344u32.to_be_bytes());
        v.extend_from_slice(&0x5566_7788u32.to_be_bytes());
        for r in 0..rates {
            v.push(r);
            v.push(0xA0 + r);
            v.extend_from_slice(&[r; 9]);
            v.push(r << 6 | r); // byte 18: the rate in bits 7:6
        }
        v
    }

    #[test]
    fn decodes_the_encoding() {
        let p = decode(&value(3, 5, 3)).unwrap();
        assert!(p.swap_iq && p.invert);
        assert_eq!((p.tuning_offset, p.other_tuning_word, p.word19), (5, 0x1122_3344, 0x5566_7788));
        assert_eq!(p.rates.len(), 3);
        assert_eq!(p.rates[2], Rate { index: 2, byte0: 0xA2, bytes9_18: [2, 2, 2, 2, 2, 2, 2, 2, 2, 0x82] });
        assert_eq!(p.rates.iter().map(Rate::rate_index).collect::<Vec<_>>(), vec![0, 1, 2]);
    }

    #[test]
    fn the_simulated_value_names_each_rate_once_in_byte_18() {
        let p = decode(&simulated()).unwrap();
        assert_eq!(p.rates.iter().map(Rate::rate_index).collect::<Vec<_>>(), vec![0, 1, 2, 3]);
        assert_eq!(p.rates.iter().map(|r| r.index).collect::<Vec<_>>(), vec![0, 1, 2, 3]);
        assert!(decode_offered(&simulated(), 0x0F).is_some(), "every rate a build may offer");
    }

    #[test]
    fn each_offered_rate_exactly_one_entry_d62e87bf() {
        let v = value(0, 1, 3); // rate indexes 0, 1, 2: 384, 192, 96 ksps
        assert!(decode_offered(&v, 0b1110).is_some()); // 96, 192, 384 offered
        assert!(decode_offered(&v, 0b0110).is_some(), "an entry for a rate not offered is taken");
        assert!(decode_offered(&v, 0b0111).is_none(), "48 offered, no entry for it");
        let mut d = v.clone();
        d[10 + 2 * 12 + 11] = 1 << 6; // the third entry names 192 too
        assert!(decode(&d).is_some(), "the structure alone decodes");
        assert!(decode_offered(&d, 0b0100).is_none(), "two entries naming the same rate");
        assert_eq!((rate_bit(0), rate_bit(3)), (3, 0));
    }

    #[test]
    fn rejects_bad_structure() {
        assert!(decode(&value(0, 2, 1)).is_none()); // offset neither 1 nor 5
        assert!(decode(&value(0, 1, 1)[..15]).is_none()); // a rate entry cut short
        assert!(decode(&[1]).is_none());
    }

    #[test]
    fn byte0_bit2_does_not_decode_bit0_does() {
        let mut v = value(0, 1, 3);
        v[10 + 12 + 1] = 0b101; // the second rate's byte 0: TX enable and RX enable
        assert!(decode(&v).is_none());
        v[10 + 12 + 1] = 0b001; // RX enable only: taken as captured
        assert_eq!(decode(&v).unwrap().rates[1].byte0, 1);
        v[10 + 12 + 1] = 0xFB; // every bit but 2
        assert!(decode(&v).is_some());
    }

    #[test]
    fn flag_order_bit0_then_bit1() {
        let p = |f| decode(&value(f, 1, 0)).unwrap();
        assert_eq!(p(0).apply(3, 7), (3, 7));
        assert_eq!(p(1).apply(3, 7), (7, 3));
        assert_eq!(p(2).apply(3, 7), (3, -7));
        assert_eq!(p(3).apply(3, 7), (7, -3)); // (Q, -I)
    }
}
