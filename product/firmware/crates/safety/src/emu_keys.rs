// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The emulator keying build's guard (0129 (a); Annex P "Emulator keying build"; S2-6). Only the
//! `emu-keys` build uses it (and the host tests): a release and a measurement build hold none of
//! it.
//!
//! The build keys only when the emulator's identity is present, checked in the key path itself
//! at every key (0129 item 2), not only at boot: an SWD flash of the test image onto a radio passes
//! neither boot nor update. The identity is a 32-bit read of [`IDENTITY_ADDR`], undefined space
//! inside the PWR block: it reads 0 on the Main, with no bus error ([HIS] HIS 10, his/next
//! a2409b1c), and the emulator answers [`IDENTITY`] there (0129; emu's PWR model).
//!
//! T-A3-80's fixture (0131; coordinator, 10 Dec): in this build the RF off step is a no-op (the
//! FPGA gate stays closed), and it reports the word at [`RF_OFF_FAIL_ADDR`], the same undefined
//! space: 0 (the Main, and the emulator without the fixture) means RF off took; non-zero (emu's
//! `rf_off.fail`) means it did not.

/// The emulator keying build's pin facts: the HIS's ([`crate::keyseq::FACTS`]) where it gives them
/// (PB14, the bias channels, PA10, chain A's bit 7, the T/R lines' TX levels), and SIMULATED where
/// it does not (0129 (a): "simulated HIS pin facts"; coordinator, 10 Dec): PA10 per key (HIS
/// question 3), the RX attenuator during TX, SEND on the FPGA (a logged no-op step; no pin, no
/// step-table change on HIS 85's HYPOTHESIS), the FPGA's transmit enable as byte 0 bit 0 (a no-op
/// step, the gate closed), and a bias settle of 1 ms (HIS-12). None is a fact of the radio.
pub const FACTS: crate::keyseq::PinFacts = crate::keyseq::PinFacts {
    chain_a_oe_per_key: Some(true),
    rx_attenuator_tx: Some(()),
    send: Some(crate::keyseq::SendLine::Fpga),
    fpga_tx_enable: Some(crate::keyseq::FpgaTxEnable { frame_byte: 0, bits: Some(0x01) }),
    bias_settle_us: Some(1_000),
    ..crate::keyseq::FACTS
};

/// The emulator's identity word's address: PWR block 0x58024800-0x58024BFF, offset 0x3FC.
pub const IDENTITY_ADDR: usize = 0x5802_4BFC;
/// What the emulator answers there: "G7EM", little-endian ('M' 'E' '7' 'G' from bit 0). The Main
/// reads 0.
pub const IDENTITY: u32 = 0x4737_454D;
/// T-A3-80's RF-off word: PWR block offset 0x3F8, beside the identity word; undefined space that
/// reads 0 on the Main, as 0x3FC does ([HIS] HIS 10, his/next 27a96e7a, gate review 33).
pub const RF_OFF_FAIL_ADDR: usize = 0x5802_4BF8;

/// Whether a key may go on, given the word read at [`IDENTITY_ADDR`] just before it: only the
/// emulator's identity. Every other value (0 on the Main) refuses: nothing keys.
pub const fn may_key(identity_word: u32) -> bool {
    identity_word == IDENTITY
}

/// Whether the no-op RF off of this build took, given the word read at [`RF_OFF_FAIL_ADDR`]: 0
/// took; anything else did not (T-A3-80's fixture).
pub const fn rf_off_took(rf_off_word: u32) -> bool {
    rf_off_word == 0
}

/// The log line of a key refused without the identity (0129 item 2: "it keys nothing and logs
/// why"), logged as "TEST " followed by this text: the TEST mark is in each format string, where
/// board/check-no-test-text.py's source check looks; never in a release image.
pub const NOT_KEYED: &str = "emu-keys: no emulator identity at 0x58024BFC: not keyed";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_simulated_facts_complete_the_his_facts_and_keep_every_his_fact_0129() {
        use crate::keyseq::{FACTS as HIS, PinFacts};
        assert!(FACTS.complete());
        assert!(!HIS.complete());
        // Every fact the HIS gives is kept as it is.
        assert_eq!((FACTS.dac_reset, FACTS.bias_channels, FACTS.chain_a_oe, FACTS.chain_a_tx_bit, FACTS.tr_tx_levels), (HIS.dac_reset, HIS.bias_channels, HIS.chain_a_oe, HIS.chain_a_tx_bit, HIS.tr_tx_levels));
        assert_eq!(FACTS.fpga_tx_enable.map(|e| e.frame_byte), HIS.fpga_tx_enable.map(|e| e.frame_byte), "byte 0, as HIS 80");
        // SEND on the FPGA: no pin (coordinator, 10 Dec).
        assert_eq!(FACTS.send, Some(crate::keyseq::SendLine::Fpga));
        assert!(crate::keyseq::moves_exactly_the_key_sequence_pins(&FACTS));
        let _: PinFacts = FACTS;
    }

    #[test]
    fn only_the_emulators_identity_lets_a_key_go_on_0129() {
        assert!(may_key(IDENTITY));
        assert_eq!(IDENTITY.to_le_bytes(), *b"ME7G", "'G7EM' as the register reads, little-endian");
        // The Main reads 0 there (HIS 10): refused. Every other value too.
        for w in [0, 1, IDENTITY ^ 1, IDENTITY.swap_bytes(), u32::MAX, !IDENTITY] {
            assert!(!may_key(w), "{w:#x}");
        }
        assert!(NOT_KEYED.starts_with("emu-keys: ") && NOT_KEYED.contains("0x58024BFC"), "names the build and the read");
    }

    #[test]
    fn the_rf_off_word_is_0_for_took_anything_else_for_failed_t_a3_80() {
        assert!(rf_off_took(0), "the Main and the emulator without the fixture read 0");
        for w in [1, IDENTITY, u32::MAX] {
            assert!(!rf_off_took(w), "{w:#x}");
        }
    }

    #[test]
    fn both_words_sit_in_the_pwr_blocks_undefined_space_his_10() {
        // PWR block 0x58024800-0x58024BFF; its registers end at offset 0x028 (HIS 10).
        for a in [IDENTITY_ADDR, RF_OFF_FAIL_ADDR] {
            assert!((0x5802_4800 + 0x028..=0x5802_4BFC).contains(&a) && a % 4 == 0, "{a:#x}");
        }
        assert_ne!(IDENTITY_ADDR, RF_OFF_FAIL_ADDR);
    }
}
