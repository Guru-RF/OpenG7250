// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The pin facts the board keys with (`board/app/src/main.rs`: `run_key(&IN_FORCE, ...)`), re-exported
//! as `keyseq::IN_FORCE`. Its own file, so keyseq.rs stays free of feature-dependent code
//! (`keyseq::tests::the_drive_law_is_the_same_in_the_release_and_the_measurement_build`).

use crate::keyseq::PinFacts;

/// [`crate::keyseq::FACTS`], the HIS's, in every build but the emulator keying build, which holds
/// simulated ones ([`crate::emu_keys::FACTS`]; 0129 (a)). A release's and a measurement build's are
/// incomplete, so `run_key` refuses before any step (FactsPending) and nothing moves.
#[cfg(not(feature = "emu-keys"))]
pub const IN_FORCE: PinFacts = crate::keyseq::FACTS;
#[cfg(feature = "emu-keys")]
pub const IN_FORCE: PinFacts = crate::emu_keys::FACTS;

#[cfg(test)]
mod tests {
    use super::IN_FORCE;
    use crate::keyseq::{run_key, KeyStep, KeyStop, SeqActuator, UnkeyStep, FACTS};

    /// Records every call: a key that took no step leaves it empty.
    #[derive(Default)]
    struct Rec(std::vec::Vec<&'static str>);
    impl SeqActuator for Rec {
        fn pins_out(&mut self) {
            self.0.push("pins_out");
        }
        fn pins_back(&mut self) {
            self.0.push("pins_back");
        }
        fn key_step(&mut self, _s: KeyStep) -> bool {
            self.0.push("key_step");
            true
        }
        fn unkey_step(&mut self, _s: UnkeyStep) {
            self.0.push("unkey_step");
        }
        fn bias_safe(&mut self) {
            self.0.push("bias_safe");
        }
    }

    #[test]
    fn a_release_and_a_measurement_build_never_reach_a_key_step_only_emu_keys_holds_complete_facts_0129() {
        // The facts the board keys with. In a release and a measurement build they are the HIS's,
        // incomplete: run_key refuses before any step, with the relays' timing given, so nothing
        // moves and no pause is taken. Only the emulator keying build holds complete (simulated)
        // ones, and it keys them only behind its identity check (board/app/src/main.rs).
        let t = crate::relays::Timing { t_settle_us: 10_000, recommand_before_settled: false, rf_gone: crate::relays::RfGoneBy::Guard { t_rf_off_us: 20_000 } };
        let mut a = Rec::default();
        if cfg!(feature = "emu-keys") {
            assert!(IN_FORCE.complete());
            assert_ne!(IN_FORCE, FACTS);
        } else {
            assert_eq!(IN_FORCE, FACTS);
            assert!(!IN_FORCE.complete());
            assert_eq!(run_key(&IN_FORCE, Some(&t), &mut a), Err(KeyStop::FactsPending));
            assert!(a.0.is_empty(), "no step, no pause: {:?}", a.0);
        }
    }

    /// The emulator DDC0 build keys nothing (0134 (a): DDC0 only, no transmit; r1.0 readiness
    /// A3). Without emu-keys it keys with the HIS's incomplete facts and holds no part of the
    /// freeze rule: run_key refuses before any step, and main.rs's two locks apply to it as to a
    /// release. Run by build.sh's `cargo test -p g7250-safety --features emulator-fpga-bus`. The
    /// emulator keying and DDC0 build (both features; 0142 Annex P) keys as the keying build, by
    /// the test above, behind its identity check.
    #[cfg(all(feature = "emulator-fpga-bus", not(feature = "emu-keys")))]
    #[test]
    fn the_emulator_ddc0_build_holds_no_pin_facts_and_no_board_value_so_it_never_reaches_a_key_step_0134() {
        let t = crate::relays::Timing { t_settle_us: 10_000, recommand_before_settled: false, rf_gone: crate::relays::RfGoneBy::Guard { t_rf_off_us: 20_000 } };
        assert_eq!(IN_FORCE, FACTS, "the HIS's facts, not emu-keys's simulated ones");
        assert!(!IN_FORCE.complete());
        assert!(!crate::freeze::build_holds_its_part(), "no board value: no stored set calibrates it");
        let mut a = Rec::default();
        assert_eq!(run_key(&IN_FORCE, Some(&t), &mut a), Err(KeyStop::FactsPending));
        assert!(a.0.is_empty(), "no step, no pause: {:?}", a.0);
    }
}
