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
//! d3da8b9e), and the emulator answers [`IDENTITY`] there (0129; emu's PWR model).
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
/// reads 0 on the Main, as 0x3FC does ([HIS] HIS 10, his/next d3da8b9e, gate review 33).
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

/// One step of the key or unkey sequence as the emulator keying build logs it, in the order taken,
/// for T-A3-80 (spec 2aa22ac: the order of the logged steps; coordinator, 10 Dec). Emu-keys only.
#[cfg(any(test, feature = "emu-keys"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    BiasAndChainA,
    TrAndRxAtt,
    Settle,
    Send,
    RfDelay,
    Rf,
    RfOff,
    /// The RF off write did not take (T-A3-80's fixture): logged at its first failure; retries
    /// that fail are not logged again, a retry that takes logs `rf-off`.
    RfOffFailed,
    /// A3.9a item 1c: PB14 low, then the bias DAC channels 2, 7, 8 to 0.
    BiasSafe,
    RfGone,
    SendReleased,
    /// The T/R lines, the bias, chain A to receive and chain B disabled.
    TrBiasChainABack,
    Deferred,
    PinsBack,
}

#[cfg(any(test, feature = "emu-keys"))]
impl Step {
    /// Every step, in the key's order then the unkey's.
    pub const ALL: [Step; 14] = [
        Step::BiasAndChainA,
        Step::TrAndRxAtt,
        Step::Settle,
        Step::Send,
        Step::RfDelay,
        Step::Rf,
        Step::RfOff,
        Step::RfOffFailed,
        Step::BiasSafe,
        Step::RfGone,
        Step::SendReleased,
        Step::TrBiasChainABack,
        Step::Deferred,
        Step::PinsBack,
    ];

    /// The name in the log entry "TEST emu-keys step: NAME" (coordinator, 10 Dec).
    pub const fn name(self) -> &'static str {
        match self {
            Step::BiasAndChainA => "bias-and-chain-a",
            Step::TrAndRxAtt => "tr-and-rx-att",
            Step::Settle => "settle",
            Step::Send => "send",
            Step::RfDelay => "rf-delay",
            Step::Rf => "rf",
            Step::RfOff => "rf-off",
            Step::RfOffFailed => "rf-off-failed",
            Step::BiasSafe => "bias-safe",
            Step::RfGone => "rf-gone",
            Step::SendReleased => "send-released",
            Step::TrBiasChainABack => "tr-bias-chain-a-back",
            Step::Deferred => "deferred",
            Step::PinsBack => "pins-back",
        }
    }

    /// The key step as logged.
    pub const fn of_key(s: crate::keyseq::KeyStep) -> Self {
        use crate::keyseq::KeyStep as K;
        match s {
            K::BiasAndChainA => Step::BiasAndChainA,
            K::TrAndRxAttenuator => Step::TrAndRxAtt,
            K::Settle => Step::Settle,
            K::Send => Step::Send,
            K::RfDelay => Step::RfDelay,
            K::Rf => Step::Rf,
        }
    }

    /// The unkey step as logged.
    pub const fn of_unkey(s: crate::keyseq::UnkeyStep) -> Self {
        use crate::keyseq::UnkeyStep as U;
        match s {
            U::RfOff => Step::RfOff,
            U::RfGone => Step::RfGone,
            U::SendReleased => Step::SendReleased,
            U::TrBiasChainABack => Step::TrBiasChainABack,
            U::DeferredApplied => Step::Deferred,
        }
    }
}

/// The step queue's length (coordinator, 10 Dec).
#[cfg(any(test, feature = "emu-keys"))]
pub const STEP_QUEUE_LEN: usize = 16;

/// What the queue gives back, in order.
#[cfg(any(test, feature = "emu-keys"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Logged {
    Step(Step),
    /// Steps were taken while the queue was full: how many, logged once, after the steps kept.
    Overflow(u16),
}

/// A FIFO of the steps taken since the net task's last pass: filled by the board's sequence,
/// drained in order into the log ring by the net task, before that pass's fault entries.
#[cfg(any(test, feature = "emu-keys"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepQueue {
    buf: [Step; STEP_QUEUE_LEN],
    head: usize,
    len: usize,
    lost: u16,
}

#[cfg(any(test, feature = "emu-keys"))]
impl StepQueue {
    pub const fn new() -> Self {
        Self { buf: [Step::PinsBack; STEP_QUEUE_LEN], head: 0, len: 0, lost: 0 }
    }

    /// A step taken now. When full, the step is counted as lost.
    pub fn push(&mut self, s: Step) {
        if self.len == STEP_QUEUE_LEN {
            self.lost = self.lost.saturating_add(1);
            return;
        }
        self.buf[(self.head + self.len) % STEP_QUEUE_LEN] = s;
        self.len += 1;
    }

    /// Every step in the order taken, then one overflow entry if any was lost; empty after.
    pub fn drain(&mut self, mut f: impl FnMut(Logged)) {
        while self.len > 0 {
            f(Logged::Step(self.buf[self.head]));
            self.head = (self.head + 1) % STEP_QUEUE_LEN;
            self.len -= 1;
        }
        if self.lost > 0 {
            f(Logged::Overflow(self.lost));
            self.lost = 0;
        }
    }
}

#[cfg(any(test, feature = "emu-keys"))]
impl Default for StepQueue {
    fn default() -> Self {
        Self::new()
    }
}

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
    fn the_step_queue_gives_the_steps_back_in_order_and_an_overflow_once_t_a3_80() {
        let mut q = StepQueue::new();
        let mut got = std::vec::Vec::new();
        q.drain(|l| got.push(l));
        assert!(got.is_empty(), "empty");
        // T-A3-80's unkey with RF off failing: the order taken.
        let unkey = [Step::RfOff, Step::RfOffFailed, Step::BiasSafe, Step::RfGone, Step::SendReleased, Step::TrBiasChainABack, Step::Deferred, Step::PinsBack];
        for s in unkey {
            q.push(s);
        }
        q.drain(|l| got.push(l));
        assert_eq!(got, unkey.map(Logged::Step));
        // Full: 16 kept in order, the rest counted, one overflow entry after them.
        let mut got = std::vec::Vec::new();
        for i in 0..20 {
            q.push(Step::ALL[i % Step::ALL.len()]);
        }
        q.drain(|l| got.push(l));
        assert_eq!(got.len(), STEP_QUEUE_LEN + 1);
        for (i, l) in got[..STEP_QUEUE_LEN].iter().enumerate() {
            assert_eq!(*l, Logged::Step(Step::ALL[i % Step::ALL.len()]));
        }
        assert_eq!(got[STEP_QUEUE_LEN], Logged::Overflow(4));
        // Drained: nothing left, no overflow again; the ring wraps.
        let mut got = std::vec::Vec::new();
        q.push(Step::Send);
        q.drain(|l| got.push(l));
        assert_eq!(got, [Logged::Step(Step::Send)]);
    }

    #[test]
    fn the_step_names_are_the_agreed_ones_each_once_and_every_sequence_step_has_one_t_a3_80() {
        let names: std::vec::Vec<&str> = Step::ALL.iter().map(|s| s.name()).collect();
        assert_eq!(names, ["bias-and-chain-a", "tr-and-rx-att", "settle", "send", "rf-delay", "rf", "rf-off", "rf-off-failed", "bias-safe", "rf-gone", "send-released", "tr-bias-chain-a-back", "deferred", "pins-back"]);
        for k in crate::keyseq::KEY_ORDER {
            assert!(Step::ALL.contains(&Step::of_key(k)));
        }
        for u in crate::keyseq::UNKEY_ORDER {
            assert!(Step::ALL.contains(&Step::of_unkey(u)));
        }
        let key: std::vec::Vec<Step> = crate::keyseq::KEY_ORDER.iter().map(|k| Step::of_key(*k)).collect();
        assert_eq!(key[..], Step::ALL[..6], "the key's order");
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
