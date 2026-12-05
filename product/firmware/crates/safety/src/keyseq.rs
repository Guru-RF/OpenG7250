// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The A3.9a item 4 key and unkey sequences as data, and a sequencer that runs them (M4 step 2;
//! 0088; `docs/m4-plan.md`).
//!
//! A3.9a item 4: "At a key: the PA bias (DAC channels 2, 7, 8, with PB14 released) and SPI1
//! chain A's outputs (Table A3-6b) leave their safe levels first; then T/R relay and the RX
//! attenuator during TX (DUC-specific byte 59 [P2], B10.6) to their TX position, settle (item 2;
//! the bias settle time is part of it, HIS-12), SEND, RF delay (DUC-specific byte 13), RF. The arm
//! opens none of these; the bias and chain A return to their safe levels once RF is gone at the
//! unkey, with the T/R relay (0088). [...] At an unkey: RF off, RF gone (item 1), SEND released,
//! then both back to their RX position and deferred RF-path changes applied."
//!
//! What each step does at pin level is only partly known. [HIS] HIS 85 gives the safe (RX)
//! levels of every line, the PA DAC (RESET PB14, bias channels 2, 7, 8), and SPI1 chain A (bit 7,
//! the T/R bit, set in TX; output enable PA10); its section "Keying: lines, levels and
//! constraints" (his/next 4f058e5, gate review 12) adds the T/R lines' TX levels (PROBABLE), and
//! HIS 80 that the configuration frame carries the FPGA's transmit status bits (PROBABLE, byte 0).
//! Still open: which T/R line is SEND, the chain B bits of the front end off in TX, which bits of
//! byte 0, and whether PA10 may be toggled at every key (HIS question 3, HYPOTHESIS).
//! [`PinFacts`] holds what is known and `None` for the rest; [`run_key`] moves nothing at all while
//! any fact is missing, so the image keys nothing until the facts are filled in by review. HIS 85's
//! safety constraints are the order itself: no RF drive until the T/R lines and bit 7 are in TX
//! and the relays have settled; no switch back to RX under RF (the drive first); bias 0 whenever
//! not transmitting.

use crate::safe_state::{self, Port};

/// One step of the key sequence (A3.9a item 4), in the order of [`KEY_ORDER`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyStep {
    /// PB14 released, the transmit bias (P-PWR-5) into DAC channels 2, 7, 8; SPI1 chain A's
    /// frame (the band's TX low-pass bit and bit 7) latched and its output enable PA10 low.
    BiasAndChainA,
    /// The T/R lines to their TX levels and the RX attenuator during TX (byte 59) to its TX
    /// position.
    TrAndRxAttenuator,
    /// `t_settle` (P-RF-2) from the last relay change, the bias settle time inside it (HIS-12).
    Settle,
    /// SEND asserted.
    Send,
    /// The RF delay, DUC-specific byte 13.
    RfDelay,
    /// RF enabled (through the FPGA, behind the bus gate, `fpga_gate`).
    Rf,
}

/// One step of the unkey sequence (A3.9a items 1 and 4), in the order of [`UNKEY_ORDER`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnkeyStep {
    RfOff,
    /// RF gone: below `P_rf_off` or after `t_rf_off` (P-RF-3), bounded by `t_reset_wait` (1a).
    RfGone,
    SendReleased,
    /// The T/R lines and the RX attenuator back to RX, the bias to 0 with PB14 asserted, chain A
    /// disabled (PA10 high) with bit 7 clear (0088: "with the T/R relay").
    TrBiasChainABack,
    /// The RF-path changes deferred while keyed (A3.1b).
    DeferredApplied,
}

pub const KEY_ORDER: [KeyStep; 6] = [KeyStep::BiasAndChainA, KeyStep::TrAndRxAttenuator, KeyStep::Settle, KeyStep::Send, KeyStep::RfDelay, KeyStep::Rf];
pub const UNKEY_ORDER: [UnkeyStep; 5] = [UnkeyStep::RfOff, UnkeyStep::RfGone, UnkeyStep::SendReleased, UnkeyStep::TrBiasChainABack, UnkeyStep::DeferredApplied];

/// How SEND is given: a line of its own, or a bit of a frame (chain A, the FPGA).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SendLine {
    Pin(Port, u8, bool),
    ChainABit(u8),
    Fpga,
}

/// Where the FPGA's transmit enable is ([HIS] HIS 80): a byte of the 0x01 configuration frame
/// and its bits there, `None` while the HIS does not give them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FpgaTxEnable {
    pub frame_byte: u8,
    pub bits: Option<u8>,
}

/// The pin facts the sequence needs ([HIS] HIS 85, HIS 80). `None` where the HIS gives none.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinFacts {
    /// PA DAC RESET (PB14, active low; `safe_state::PA_DAC_RESET`) and the bias channels
    /// (2, 7, 8): HIS 85, VERIFIED.
    pub dac_reset: (Port, u8),
    pub bias_channels: [u8; 3],
    /// SPI1 chain A: output enable PA10 (active low, HIGH), bit 7 "a T/R relay or PA-enable
    /// line" (HIGH).
    pub chain_a_oe: (Port, u8),
    pub chain_a_tx_bit: u8,
    /// Whether PA10 may be enabled at every key and disabled at every unkey, as the sequence does
    /// (Table A3-6b; A3.1b): HIS question 3 asks whether disabling it drops the filter relays or
    /// bit 7. `Some(true)` lets the sequence go; `Some(false)` means the sequence must change
    /// first, so it does not go either (fw-m2's review of 8a65067, point 2).
    pub chain_a_oe_per_key: Option<bool>,
    /// The TX level of each line of `safe_state::TR_LINES`, in that order ([HIS] HIS 85
    /// "Keying: lines, levels and constraints", his/next 4f058e5: PROBABLE; each line's function
    /// HYPOTHESIS). The pins are the safe state's; only their levels are facts here.
    pub tr_tx_levels: Option<[bool; 4]>,
    /// The RX attenuator during TX (byte 59): its chain B bits are MEDIUM to HYPOTHESIS (HIS 85).
    pub rx_attenuator_tx: Option<()>,
    /// SEND: HIS 85 (4f058e5) says one of PC7, PF6 and PH11 is likely the rear SEND output,
    /// which one being open (HYPOTHESIS; a radio check). Pending.
    pub send: Option<SendLine>,
    /// The FPGA's transmit enable ([HIS] HIS 80, 4f058e5: the configuration frame carries
    /// transmit status bits, that they are the transmit enable PROBABLE, in byte 0 PROBABLE; which
    /// bits of byte 0, unknown).
    pub fpga_tx_enable: Option<FpgaTxEnable>,
}

impl PinFacts {
    /// Every fact the sequence needs is known.
    pub const fn complete(&self) -> bool {
        self.tr_tx_levels.is_some()
            && self.rx_attenuator_tx.is_some()
            && self.send.is_some()
            && matches!(self.fpga_tx_enable, Some(FpgaTxEnable { bits: Some(_), .. }))
            && matches!(self.chain_a_oe_per_key, Some(true))
    }
}

/// The facts of this build: what HIS 85 and HIS 80 give (his/next 4f058e5, gate review 12), the
/// rest pending: SEND (which T/R line), the RX attenuator's TX bits (chain B: the front end off in
/// TX is a constraint, PROBABLE, but its bits are MEDIUM to HYPOTHESIS), the FPGA transmit enable's
/// bits, and HIS question 3 (PA10 dropping all of chain A, HYPOTHESIS). So the sequence stays
/// refused.
pub const FACTS: PinFacts = PinFacts {
    dac_reset: safe_state::PA_DAC_RESET,
    bias_channels: [2, 7, 8],
    chain_a_oe: safe_state::CHAIN_A_OE,
    chain_a_tx_bit: 7,
    chain_a_oe_per_key: None,
    // PF4 low; PF6, PC7, PH11 high (HIS 85 "Keying", PROBABLE).
    tr_tx_levels: Some([false, true, true, true]),
    rx_attenuator_tx: None,
    send: None,
    fpga_tx_enable: Some(FpgaTxEnable { frame_byte: 0, bits: None }),
};

/// What runs the steps on the board: the pin writes of each step, and the TX path check's pause
/// around them (`board/common/src/safe.rs` `pins_out` and `pins_back`; 0088).
pub trait SeqActuator {
    /// Just before the first pin leaves its safe level: the TX path check pauses.
    fn pins_out(&mut self);
    /// After the last pin is back at its safe level: the check runs again.
    fn pins_back(&mut self);
    /// One key step; `false` stops the sequence (then the caller unkeys).
    fn key_step(&mut self, s: KeyStep) -> bool;
    fn unkey_step(&mut self, s: UnkeyStep);
}

/// Why a key sequence did not end with RF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyStop {
    /// A pin fact is missing: nothing moved, no pause was taken.
    FactsPending,
    /// The actuator stopped at this step; [`run_key`] has run the whole unkey sequence already,
    /// so every pin is back and the TX path check runs again.
    Step(KeyStep),
}

/// Run the key sequence: with the facts incomplete, nothing at all (no pause, no step). Else
/// `pins_out` first, then each step of [`KEY_ORDER`] in order until one fails. A failed step runs
/// the whole unkey sequence before the answer (fw-m2's review of 8a65067, point 1), so no caller
/// can leave pins out and the check paused by dropping the error; the unkey steps are safe from
/// any point (RF off and RF gone are then at once).
pub fn run_key(facts: &PinFacts, a: &mut impl SeqActuator) -> Result<(), KeyStop> {
    if !facts.complete() {
        return Err(KeyStop::FactsPending);
    }
    a.pins_out();
    for s in KEY_ORDER {
        if !a.key_step(s) {
            run_unkey(a);
            return Err(KeyStop::Step(s));
        }
    }
    Ok(())
}

/// Run the unkey sequence: every step of [`UNKEY_ORDER`] in order, then `pins_back`.
pub fn run_unkey(a: &mut impl SeqActuator) {
    for s in UNKEY_ORDER {
        a.unkey_step(s);
    }
    a.pins_back();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Rec {
        log: std::vec::Vec<std::string::String>,
        fail_at: Option<KeyStep>,
    }
    impl SeqActuator for Rec {
        fn pins_out(&mut self) {
            self.log.push("pins_out".into());
        }
        fn pins_back(&mut self) {
            self.log.push("pins_back".into());
        }
        fn key_step(&mut self, s: KeyStep) -> bool {
            self.log.push(std::format!("{s:?}"));
            self.fail_at != Some(s)
        }
        fn unkey_step(&mut self, s: UnkeyStep) {
            self.log.push(std::format!("{s:?}"));
        }
    }

    /// Test values only, to run the sequencer: not HIS facts (the TX levels are unknown).
    fn known() -> PinFacts {
        PinFacts { rx_attenuator_tx: Some(()), send: Some(SendLine::Fpga), fpga_tx_enable: Some(FpgaTxEnable { frame_byte: 0, bits: Some(0x01) }), chain_a_oe_per_key: Some(true), ..FACTS }
    }

    #[test]
    fn this_build_moves_nothing_while_his_question_1_is_open() {
        assert!(!FACTS.complete());
        assert_eq!((FACTS.send, FACTS.rx_attenuator_tx), (None, None));
        assert_eq!(FACTS.fpga_tx_enable, Some(FpgaTxEnable { frame_byte: 0, bits: None }), "byte 0, its bits unknown (HIS 80)");
        let mut a = Rec::default();
        assert_eq!(run_key(&FACTS, &mut a), Err(KeyStop::FactsPending));
        assert!(a.log.is_empty(), "no pause taken, no step run: {:?}", a.log);
        // Each missing fact alone stops it.
        assert_eq!(FACTS.chain_a_oe_per_key, None, "HIS question 3 open");
        for f in [
            PinFacts { tr_tx_levels: None, ..known() },
            PinFacts { rx_attenuator_tx: None, ..known() },
            PinFacts { send: None, ..known() },
            PinFacts { fpga_tx_enable: None, ..known() },
            PinFacts { fpga_tx_enable: Some(FpgaTxEnable { frame_byte: 0, bits: None }), ..known() },
            PinFacts { chain_a_oe_per_key: None, ..known() },
            PinFacts { chain_a_oe_per_key: Some(false), ..known() },
        ] {
            let mut a = Rec::default();
            assert_eq!(run_key(&f, &mut a), Err(KeyStop::FactsPending));
            assert!(a.log.is_empty());
        }
    }

    #[test]
    fn the_key_order_is_a3_9a_item_4_inside_the_pause() {
        let mut a = Rec::default();
        assert_eq!(run_key(&known(), &mut a), Ok(()));
        assert_eq!(a.log, ["pins_out", "BiasAndChainA", "TrAndRxAttenuator", "Settle", "Send", "RfDelay", "Rf"]);
        // Each step once.
        for s in KEY_ORDER {
            assert_eq!(KEY_ORDER.iter().filter(|k| **k == s).count(), 1);
        }
    }

    #[test]
    fn the_unkey_order_ends_with_the_pins_back_and_a_stopped_key_says_where() {
        let mut a = Rec::default();
        run_unkey(&mut a);
        assert_eq!(a.log, ["RfOff", "RfGone", "SendReleased", "TrBiasChainABack", "DeferredApplied", "pins_back"]);
        // A step that fails stops the key there, no later key step runs, and the whole unkey
        // sequence runs before the answer: every pin back, the check running again.
        for fail in KEY_ORDER {
            let mut a = Rec { fail_at: Some(fail), ..Default::default() };
            assert_eq!(run_key(&known(), &mut a), Err(KeyStop::Step(fail)));
            let at = KEY_ORDER.iter().position(|s| *s == fail).unwrap();
            let mut want: std::vec::Vec<std::string::String> = std::vec!["pins_out".into()];
            want.extend(KEY_ORDER[..=at].iter().map(|s| std::format!("{s:?}")));
            want.extend(UNKEY_ORDER.iter().map(|s| std::format!("{s:?}")));
            want.push("pins_back".into());
            assert_eq!(a.log, want, "failing at {fail:?}");
        }
    }

    #[test]
    fn the_tr_levels_apply_to_exactly_the_safe_states_tr_lines_each_once() {
        // fw-m2's review of 8a65067, point 3: tr_tx_levels holds levels only, over
        // safe_state::TR_LINES in order, so its pins cannot be other lines. Those are the safe
        // state's T/R rows and the TX path check's T/R pins, each once, and every other TX path
        // pin is PA10 or PB14 (HIS 85).
        let tr = safe_state::TR_LINES;
        for (p, n) in tr.iter() {
            assert_eq!(tr.iter().filter(|t| t == &&(*p, *n)).count(), 1, "{p:?}{n} once");
            let r = safe_state::rule(*p, *n).expect("in the safe state");
            assert!(r.what.starts_with("T/R line"), "{p:?}{n}: {}", r.what);
            assert!(safe_state::TX_PATH_PINS.iter().any(|t| (t.0, t.1) == (*p, *n)), "{p:?}{n} in the TX path check");
        }
        let tr_rows = safe_state::SAFE_STATE.iter().filter(|r| r.what.starts_with("T/R line")).count();
        assert_eq!(tr_rows, tr.len(), "every T/R row of the safe state is a line here");
        for t in safe_state::TX_PATH_PINS {
            let pin = (t.0, t.1);
            assert!(tr.contains(&pin) || pin == safe_state::CHAIN_A_OE || pin == safe_state::PA_DAC_RESET, "{pin:?}");
        }
        // HIS 85 "Keying" (4f058e5): PF4 low, PF6, PC7, PH11 high in TX, each the opposite of its
        // safe (RX) level in the safe state.
        let levels = FACTS.tr_tx_levels.expect("HIS 85 gives the TX levels");
        assert_eq!(levels, [false, true, true, true]);
        for ((p, n), tx_level) in tr.iter().zip(levels) {
            let rx_high = safe_state::rule(*p, *n).map(|r| r.action) == Some(safe_state::Action::DriveHigh);
            assert_eq!(tx_level, !rx_high, "{p:?}{n}: TX level the opposite of RX");
        }
    }

    #[test]
    fn the_known_facts_are_his_85s() {
        // PB14 the PA DAC RESET, bias channels 2, 7, 8, chain A's OE PA10 and bit 7 (HIS 85), and
        // the same pins in the safe state and the TX path check.
        // The pins are named only by the safe state (crates/layout/tests/forbidden.rs).
        assert_eq!(FACTS.dac_reset, safe_state::PA_DAC_RESET);
        assert_eq!(FACTS.bias_channels, [2, 7, 8]);
        assert_eq!((FACTS.chain_a_oe, FACTS.chain_a_tx_bit), (safe_state::CHAIN_A_OE, 7));
        assert_eq!(safe_state::rule(FACTS.dac_reset.0, FACTS.dac_reset.1).map(|r| r.action), Some(safe_state::Action::DriveLow), "PB14 low");
        assert_eq!(safe_state::rule(FACTS.chain_a_oe.0, FACTS.chain_a_oe.1).map(|r| r.action), Some(safe_state::Action::DriveHigh), "PA10 high");
        for (p, n) in [FACTS.dac_reset, FACTS.chain_a_oe] {
            assert!(crate::safe_state::TX_PATH_PINS.iter().any(|t| t.0 == p && t.1 == n), "{p:?}{n}");
        }
    }
}
