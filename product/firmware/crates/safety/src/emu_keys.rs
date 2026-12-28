// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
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

/// The CW element observation word (spec c8e72a5e, Annex P "Emulator keying build"; agreed with emu
/// through the coordinator, 15 Dec): PWR block offset 0x3F4, below the RF-off word, in the same
/// undefined space. The build STORES to it (never reads it) at each CW element's start and end,
/// each store behind a read of [`IDENTITY_ADDR`] that gives [`IDENTITY`] just before it: with the
/// identity absent nothing is stored, since on a radio the address may not exist. It carries no
/// element to the DUC; the FPGA gate stays closed.
pub const ELEMENT_ADDR: usize = 0x5802_4BF4;

/// The word stored at [`ELEMENT_ADDR`]: bit 31 1 at an element's start (its mark begins), 0 at its
/// end; bits 30..24 the element's number mod 128, counted from the image's start (0 after a
/// restart), the same in its start and its end; bits 23..0 the firmware's µs uptime mod 2^24, for
/// cross-checks only (the emulator's own stamp of the store is the evidence).
pub const fn element_word(start: bool, n: u8, us: u64) -> u32 {
    (start as u32) << 31 | ((n & 0x7F) as u32) << 24 | (us & 0x00FF_FFFF) as u32
}

/// The elements as the board stores them: each start takes the next number, its end the same one;
/// an end with no element on stores nothing (an unkey with no element on: a CW transmission in its
/// hang delay, or not a CW transmission).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Elements {
    next: u8,
    on: Option<u8>,
}

impl Elements {
    pub const fn new() -> Self {
        Self { next: 0, on: None }
    }
    /// The keyer's element went on (`true`) or off: the word to store now, if any.
    pub fn change(&mut self, on: bool, us: u64) -> Option<u32> {
        match (on, self.on) {
            (true, None) => {
                let n = self.next;
                self.next = (n + 1) & 0x7F;
                self.on = Some(n);
                Some(element_word(true, n, us))
            }
            (false, Some(n)) => {
                self.on = None;
                Some(element_word(false, n, us))
            }
            _ => None,
        }
    }
}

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

/// What the log takes of the RF off attempts (T-A3-80; emu's rerun on a0558f5b): an attempt, its
/// `rf-off` step and its FPGA no-op line, only while no failed RF off is being retried; then
/// `rf-off-failed` at a failure burst's first failure, nothing for the retries that fail (one at
/// every pass, while the unkey waits for RF gone and after, while RF off is owed), and `rf-off`
/// when a retry takes. A long RF-off failure (229 retries on the emulator) so adds no entry, and
/// the burst's step and fault entries stay in the 64-entry ring for READ_LOG; one entry per
/// retry pushed them all out.
#[cfg(any(test, feature = "emu-keys"))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RfOffNotes {
    failing: bool,
}

#[cfg(any(test, feature = "emu-keys"))]
impl RfOffNotes {
    pub const fn new() -> Self {
        Self { failing: false }
    }

    /// Before an attempt: whether it is logged (its `rf-off` step and its no-op line).
    pub const fn logs_attempt(&self) -> bool {
        !self.failing
    }

    /// After the attempt (`took`: the RF off word read 0): the step to log, if any.
    pub fn result(&mut self, took: bool) -> Option<Step> {
        let was = self.failing;
        self.failing = !took;
        match (took, was) {
            (false, false) => Some(Step::RfOffFailed),
            (true, true) => Some(Step::RfOff),
            _ => None,
        }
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

    /// main.rs's BoardSequence as the log sees it: the steps through the queue, the FPGA no-op
    /// lines one bit each per pass, both gated by [`RfOffNotes`]; RF off fails while `fail_left`
    /// is above 0, one attempt each.
    struct LoggedBoard {
        q: StepQueue,
        notes: RfOffNotes,
        noop_rf_off: bool,
        fail_left: u32,
        reads: u32,
    }

    impl crate::keyseq::SeqActuator for LoggedBoard {
        fn pins_out(&mut self) {}
        fn pins_back(&mut self) {
            self.q.push(Step::PinsBack);
        }
        fn key_step(&mut self, _s: crate::keyseq::KeyStep) -> bool {
            true
        }
        fn unkey_step(&mut self, s: crate::keyseq::UnkeyStep) {
            if s == crate::keyseq::UnkeyStep::RfOff {
                if self.notes.logs_attempt() {
                    self.q.push(Step::RfOff);
                }
            } else {
                self.q.push(Step::of_unkey(s));
            }
        }
        fn bias_safe(&mut self) {
            self.q.push(Step::BiasSafe);
        }
        fn rf_off(&mut self) -> bool {
            self.unkey_step(crate::keyseq::UnkeyStep::RfOff);
            if self.notes.logs_attempt() {
                self.noop_rf_off = true;
            }
            self.reads += 1;
            let took = self.fail_left == 0;
            self.fail_left = self.fail_left.saturating_sub(1);
            if let Some(s) = self.notes.result(took) {
                self.q.push(s);
            }
            took
        }
    }

    #[test]
    fn a_long_rf_off_failure_logs_its_steps_and_fault_once_and_keeps_them_in_the_ring_t_a3_80() {
        use crate::keyseq::UnkeyRun;
        // The net task's log, as net.rs writes it at each pass: the steps (and one overflow entry
        // per drain), the no-op lines, then the pass's fault entries.
        let mut log: std::vec::Vec<std::string::String> = std::vec::Vec::new();
        let mut b = LoggedBoard { q: StepQueue::new(), notes: RfOffNotes::new(), noop_rf_off: false, fail_left: 229, reads: 0 };
        let mut faulted = false;
        let pass = |b: &mut LoggedBoard, log: &mut std::vec::Vec<std::string::String>, fault_now: bool| {
            b.q.drain(|l| match l {
                Logged::Step(s) => log.push(std::format!("step {}", s.name())),
                Logged::Overflow(n) => log.push(std::format!("overflow {n}")),
            });
            if core::mem::take(&mut b.noop_rf_off) {
                log.push("noop rf-off".into());
            }
            if fault_now {
                log.push("fault 19".into());
                log.push("internal error rf-off".into());
            }
        };
        // Keyed, RF on; the unkey with RF off failing: the board raises INTERNAL_ERROR rf-off.
        let mut u = UnkeyRun::new();
        let t = crate::relays::Timing { t_settle_us: 20_000, recommand_before_settled: true, rf_gone: crate::relays::RfGoneBy::Guard { t_rf_off_us: 30_000 } };
        assert!(!u.start(&mut b, 0, Some(&t), true, None), "RF off failed");
        // A pass every ms: the run waits t_rf_off, ends with RF off owed, and the owed RF off is
        // tried again at every pass until the fixture is cleared (229 failed reads in all).
        for ms in 1..400u64 {
            pass(&mut b, &mut log, !core::mem::replace(&mut faulted, true));
            let _ = u.poll(&mut b, ms * 1000, None);
        }
        pass(&mut b, &mut log, false);
        assert_eq!(b.reads, 229 + 1, "229 failed reads, then the one that took");
        assert!(!u.rf_off_owed() && !u.pending());
        let want = ["step rf-off", "step rf-off-failed", "step bias-safe", "noop rf-off", "fault 19", "internal error rf-off", "step rf-gone", "step send-released", "step tr-bias-chain-a-back", "step deferred", "step pins-back", "step rf-off"];
        assert_eq!(log, want, "each entry once, in item 1c's order, none per retry");
        assert!(log.len() <= crate::logring::ENTRIES as usize / 4, "the burst fits the ring many times over");
        assert!(!log.iter().any(|l| l.starts_with("overflow")));
        // A second burst logs the same again (the notes start over after a retry took).
        let mut n = RfOffNotes::new();
        for took in [false, false, true, false, true, true] {
            let _ = n.logs_attempt();
            let _ = n.result(took);
        }
        assert_eq!(n, RfOffNotes::new());
        assert_eq!(RfOffNotes::new().result(false), Some(Step::RfOffFailed));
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
        for a in [IDENTITY_ADDR, RF_OFF_FAIL_ADDR, ELEMENT_ADDR] {
            assert!((0x5802_4800 + 0x028..=0x5802_4BFC).contains(&a) && a % 4 == 0, "{a:#x}");
        }
        assert_ne!(IDENTITY_ADDR, RF_OFF_FAIL_ADDR);
        const { assert!(ELEMENT_ADDR != IDENTITY_ADDR && ELEMENT_ADDR != RF_OFF_FAIL_ADDR) };
    }

    #[test]
    fn the_element_word_carries_start_or_end_the_number_and_the_us_clock_c8e72a5e() {
        assert_eq!(element_word(true, 0, 0), 0x8000_0000);
        assert_eq!(element_word(false, 5, 0x1234_5678), 0x0534_5678, "µs mod 2^24");
        assert_eq!(element_word(true, 0x7F, 0xFF_FFFF), 0xFFFF_FFFF);
        assert_eq!(element_word(true, 0x80, 0), 0x8000_0000, "the number mod 128");
        // Start and end pair by number; numbers count on and wrap at 128; a lone end stores nothing.
        let mut e = Elements::new();
        assert_eq!(e.change(false, 1), None, "an end with no element on");
        assert_eq!(e.change(true, 10), Some(element_word(true, 0, 10)));
        assert_eq!(e.change(true, 11), None, "already on");
        assert_eq!(e.change(false, 70), Some(element_word(false, 0, 70)));
        assert_eq!(e.change(false, 71), None);
        for k in 1..=128u32 {
            let w = e.change(true, 0).unwrap();
            assert_eq!(w >> 24 & 0x7F, k % 128);
            assert_eq!(e.change(false, 0).unwrap() >> 24, k % 128, "its end, the same number");
        }
    }
}
