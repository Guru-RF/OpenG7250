// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The RF safe state as data. The board applies [`SAFE_STATE`] before anything else at every
//! start (boot stage and application) and again whenever it leaves transmit.
//!
//! Source: [HIS] HIS 85 "Safe state at reset" (`d199d33`), with HIS 20 and decision 0029 (PH9
//! held high), HIS 70 (PD5 never low), HIS 40 (CH394 RST# held low), HIS 50 and decision 0031
//! (codec in reset), decision 0030 (PH6, PH3, PH4 not used), decision 0032 (ATU latches
//! unwritten: bypass). Since HIS `d199d33` the ATU latch strobes are driven to their inactive
//! level, high (MEDIUM), and never pulsed, so no latch is ever written.

/// GPIO port letter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Port {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
}

/// What the safe state does with a pin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// Push-pull output, driven high. The output register is written before the pin becomes an
    /// output, so the pin never glitches to the other level.
    DriveHigh,
    /// Push-pull output, driven low (same order).
    DriveLow,
    /// Input with the internal pull-up: the pin idles high and is never driven. The pull-up is
    /// set before the pin leaves its reset (analog) mode, so it never floats as an input.
    InputPullUp,
    /// The pin is not touched: it keeps its reset state (input / analog, high-impedance per
    /// [HIS] HIS 85 "Open"). Listed so that tests can prove nobody drives it.
    LeaveUntouched,
}

/// Why a pin is in the table. The RF and power pins are the safe state proper: they are held
/// at every start and whenever not transmitting, and checked by the self-test. A part held in
/// reset "until the product brings it up" ([HIS] HIS 85, CH394 and codec rows) is set at start
/// only; its driver takes the pin over later.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Rf,
    Power,
    HeldUntilUsed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PinRule {
    pub port: Port,
    pub pin: u8,
    pub action: Action,
    pub kind: Kind,
    pub what: &'static str,
}

const fn r(port: Port, pin: u8, action: Action, what: &'static str) -> PinRule {
    let kind = match (port, pin) {
        (Port::B, 5) | (Port::B, 10) => Kind::HeldUntilUsed,
        (Port::H, 9) => Kind::Power,
        _ => Kind::Rf,
    };
    PinRule { port, pin, action, kind, what }
}

impl PinRule {
    /// Part of the safe state proper (held whenever not transmitting).
    pub const fn is_safety(&self) -> bool {
        !matches!(self.kind, Kind::HeldUntilUsed)
    }
}

use Action::*;
use Port::*;

/// The safe state, in the order it is applied. RF parts first ([HIS] HIS 85: "before anything
/// else in the RF section"), then the other parts held in reset, then the power hold.
pub const SAFE_STATE: &[PinRule] = &[
    // PA DAC in reset first: all outputs at VrefL, so the drive and bias channels 2, 7, 8 are at
    // 0 (HIS 85 "SPI2": "drive PB14 low as the first RF-section step", his/next 5c3fc6ce; the DAC
    // has no power-on reset, so its output latches are unknown until then; gate review 18).
    r(B, 14, DriveLow, "PA bias/drive DAC RESET asserted (outputs at VrefL)"),
    // Then the T/R lines at their RX levels (HIS 85: PF4 high; PF6, PC7, PH11 low), before chain
    // A's output enable: at every return to the safe state with the TX path open the three T/R
    // lines (SEND until P-SYS-8) go before PA10, in a later write, the unexpected stop included
    // (spec 11402423, gate 383; 3ebdd170). At the start only PB14 first is HIS 85's order. PC7
    // first of the four: RESET_PLAN's ports then go B, C, F, H, A, which keeps the fault path's
    // straight-line set-up at 11 flash words, 18.8 us (check-safe-margin; B, F, C, H took 12, 19.0).
    r(C, 7, DriveLow, "T/R line, RX level"),
    r(F, 4, DriveHigh, "T/R line, RX level"),
    r(F, 6, DriveLow, "T/R line, RX level"),
    r(H, 11, DriveLow, "T/R line, RX level"),
    // Then the output enables of both shift-register chains inactive, so that whatever the chains
    // hold cannot reach the relays (HIS 85: PA10, PH10 high = outputs disabled).
    r(A, 10, DriveHigh, "SPI1 chain A (TX LPF + T/R) output enable inactive"),
    r(H, 10, DriveHigh, "SPI1 chain B (RX BPF, preamp, attenuator) output enable inactive"),
    r(D, 12, DriveLow, "unknown output, keep low (HIS 85)"),
    // ATU latch strobes inactive (high, HIS 85 `d199d33`, MEDIUM). Driven high from the
    // high-impedance reset state: the level is written before the pin becomes an output, so the
    // strobe never goes through its active level and no latch is clocked.
    r(D, 13, DriveHigh, "ATU latch strobe (network style, bypass, antenna) inactive; never pulsed (HIS 85; 0032)"),
    r(G, 2, DriveHigh, "ATU latch strobe (reactance bank) inactive; never pulsed (HIS 85; 0032)"),
    r(G, 5, DriveHigh, "ATU latch strobe (reactance bank) inactive; never pulsed (HIS 85; 0032)"),
    // Not RF, held in reset until used.
    r(B, 5, DriveLow, "CH394 RST# held (HIS 40, HIS 85)"),
    r(B, 10, DriveLow, "Main codec reset held (HIS 50, HIS 85; 0031)"),
    // Power hold (HIS 20 HYPOTHESIS; 0029 item 1).
    r(H, 9, DriveHigh, "power hold"),
    // Never driven by the safe state.
    r(A, 4, LeaveUntouched, "DAC1 OUT1 RF gain: safe level unknown (HIS 85)"),
    r(A, 12, LeaveUntouched, "unknown output, no safe level known (HIS 85)"),
    r(A, 11, LeaveUntouched, "chain A latch: outputs disabled by PA10 instead (HIS 85)"),
    r(H, 12, LeaveUntouched, "chain B latch: outputs disabled by PH10 instead (HIS 85)"),
    // USART2 TX to the controller: idle level or high-impedance, never low (HIS 70, HIS 85). An
    // input with pull-up is both: it idles high and drives nothing. Earlier builds left it in its
    // reset (analog) mode; the emulator trace showed it as level 0 (T-B10-L11, 2026-11-21).
    r(D, 5, InputPullUp, "USART2 TX to the controller: input with pull-up, idles high, never driven (HIS 70, HIS 85)"),
    r(H, 6, LeaveUntouched, "PTT input, not used in v1.0 (0030)"),
    r(H, 3, LeaveUntouched, "key contact, not used in v1.0 (0030)"),
    r(H, 4, LeaveUntouched, "key contact, not used in v1.0 (0030)"),
    r(H, 5, LeaveUntouched, "power key, ignored in v1.0 (0029 item 2)"),
    // ADC1 metering inputs (HIS 85, VERIFIED pins): analog inputs from reset; the safe state
    // never makes them outputs or gives them a pull, so no level is forced onto a detector or
    // sensor. The ADC1 driver reads them in their reset (analog) mode.
    r(F, 11, LeaveUntouched, "ADC1 forward-power detector input: analog, never driven (HIS 85)"),
    r(A, 6, LeaveUntouched, "ADC1 reflected-power detector input: analog, never driven (HIS 85)"),
    r(C, 4, LeaveUntouched, "ADC1 PA supply current (Idd) input: analog, never driven (HIS 85)"),
    r(B, 1, LeaveUntouched, "ADC1 PA temperature (NTC) input: analog, never driven (HIS 85)"),
    // PA1_C is the analog pad beside PA1; the safe state touches neither PA1 nor the SYSCFG
    // analog switch between them.
    r(A, 1, LeaveUntouched, "ADC1 supply voltage (Vext) input PA1_C: analog, never driven (HIS 85)"),
    r(C, 5, LeaveUntouched, "ADC1 EALC input: analog, never driven (HIS 85)"),
    r(A, 2, LeaveUntouched, "ADC1 ALC input: analog, never driven (HIS 85)"),
    // FPGA bus ([HIS] HIS 80): never driven until the bus parameters are cleared (fpga_gate).
    r(E, 0, LeaveUntouched, "FPGA bus D0: undriven until the FPGA bus gate opens (HIS 80)"),
    r(E, 1, LeaveUntouched, "FPGA bus D1: undriven until the FPGA bus gate opens (HIS 80)"),
    r(E, 2, LeaveUntouched, "FPGA bus D2: undriven until the FPGA bus gate opens (HIS 80)"),
    r(E, 3, LeaveUntouched, "FPGA bus D3: undriven until the FPGA bus gate opens (HIS 80)"),
    r(E, 4, LeaveUntouched, "FPGA bus D4: undriven until the FPGA bus gate opens (HIS 80)"),
    r(E, 5, LeaveUntouched, "FPGA bus D5: undriven until the FPGA bus gate opens (HIS 80)"),
    r(E, 6, LeaveUntouched, "FPGA bus D6: undriven until the FPGA bus gate opens (HIS 80)"),
    r(E, 7, LeaveUntouched, "FPGA bus D7: undriven until the FPGA bus gate opens (HIS 80)"),
    r(E, 8, LeaveUntouched, "FPGA bus CMD: undriven until the FPGA bus gate opens (HIS 80)"),
    r(E, 9, LeaveUntouched, "FPGA bus STB: undriven until the FPGA bus gate opens (HIS 80)"),
    r(E, 10, LeaveUntouched, "FPGA bus DRDY (input): untouched (HIS 80)"),
];

/// The TX-side outputs of A3.6 for the TX path check (A3.6b; txpath.rs), as (port, pin, safe
/// level): chain A output enable (TX path disable), the T/R lines, and the PA DAC RESET (the bias
/// channels) ([HIS] HIS 85). HIS 85 names no SEND or TUNER trigger pin.
pub const TX_PATH_PINS: [(Port, u8, bool); 6] = [(A, 10, true), (F, 4, true), (F, 6, false), (C, 7, false), (H, 11, false), (B, 14, false)];

/// The PA bias/drive DAC RESET, active low ([HIS] HIS 85, SPI2, VERIFIED): released at a key
/// for the bias channels (A3.9a item 4; `keyseq`).
pub const PA_DAC_RESET: (Port, u8) = (B, 14);

/// SPI1 chain A's output enable, active low ([HIS] HIS 85, HIGH): enabled at a key (`keyseq`).
pub const CHAIN_A_OE: (Port, u8) = (A, 10);

/// SPI1 chain B's output enable, active low ([HIS] HIS 85): the RX-side relays (band-pass,
/// preamp, attenuator). Moved by the key sequence for the RX attenuator during TX (`keyseq`).
pub const CHAIN_B_OE: (Port, u8) = (H, 10);

/// SPI1 chain B's latch ([HIS] HIS 85). Left untouched by the safe state (PH10 disables the
/// outputs instead); latched by the key sequence for the RX attenuator during TX (`keyseq`).
pub const CHAIN_B_LATCH: (Port, u8) = (H, 12);

/// SPI1 chain A's latch: the outputs take the shifted byte on a rising edge, idle high ([HIS] HIS
/// 85 at `1a0f173`, MEDIUM). Left untouched by the safe state (PA10 disables the outputs); driven
/// only by a measurement build's `RF_PATH_TEST` (0125 (a); board/app/src/rf_path.rs).
pub const CHAIN_A_LATCH: (Port, u8) = (A, 11);

/// The ATU latch strobes, in the order PD13 (control), PG2 (L bank), PG5 (C bank): inactive high,
/// a latch takes the byte on SPI1 on a rising edge ([HIS] HIS 85 at `1a0f173`, MEDIUM). Held
/// inactive and never pulsed, except by a measurement build's 5-byte `RF_PATH_TEST` (0127 (a);
/// board/app/src/rf_path.rs).
pub const ATU_STROBES: [(Port, u8); 3] = [(D, 13), (G, 2), (G, 5)];

/// The T/R lines' transmit levels, in the order of [`TR_LINES`]: PF4 low; PF6, PC7, PH11 high
/// ([HIS] HIS 85 at `1a0f173`, "Keying": PROBABLE). Used only by a measurement build's
/// `RF_PATH_TEST` (0125 (a)); the key sequence waits on `keyseq::PinFacts::tr_tx_levels`.
pub const TR_TX_LEVELS: [bool; 4] = [false, true, true, true];

/// The T/R lines, in this order ([HIS] HIS 85: levels VERIFIED, the function of each line
/// HYPOTHESIS). Their TX levels are not in the HIS (`keyseq::PinFacts::tr_tx_levels`).
pub const TR_LINES: [(Port, u8); 4] = [(F, 4), (F, 6), (C, 7), (H, 11)];

/// The safety pins other than [`TX_PATH_PINS`] that the A3.9a key sequence may move: chain B's
/// output enable PH10 (the RX-side relays) and the ATU latch strobes PD13, PG2, PG5 (the tuned
/// state recalled before RF, 0103) ([HIS] HIS 85). While the TX path check is paused (keyed, or
/// pins out; `txpath::paused`), the watchdog task's hold check leaves these out and keeps
/// checking every other safety pin (fw review F5, N2). `keyseq` checks at compile time that the
/// pins its key and unkey steps move outside [`TX_PATH_PINS`] are exactly these
/// (`keyseq::moves_exactly_the_key_sequence_pins`).
pub const KEY_SEQUENCE_PINS: [(Port, u8); 4] = [(H, 10), (D, 13), (G, 2), (G, 5)];

/// Whether the watchdog task's hold check covers `r` now: a safety pin outside the TX path
/// check's own pins (A3.6b), and, while that check is paused, outside [`KEY_SEQUENCE_PINS`].
pub fn watchdog_checks(r: &PinRule, paused: bool) -> bool {
    let tx_path = TX_PATH_PINS.iter().any(|t| t.0 == r.port && t.1 == r.pin);
    let key_seq = KEY_SEQUENCE_PINS.iter().any(|k| k.0 == r.port && k.1 == r.pin);
    r.is_safety() && !tx_path && !(paused && key_seq)
}

/// The rule for a pin, if the safe state lists it.
pub fn rule(port: Port, pin: u8) -> Option<&'static PinRule> {
    SAFE_STATE.iter().find(|r| r.port == port && r.pin == pin)
}

/// One GPIO port's part of the safe state at reset, as register masks (RM0468 GPIO: MODER and
/// PUPDR 2 bits per pin, OTYPER 1 bit, BSRR set bits 0-15 and reset bits 16-31).
///
/// Applied in this order: BSRR (levels), OTYPER (push-pull), PUPDR (pull-ups), MODER (output or
/// input). So a pin becomes an output only after its level is written, and an input only after
/// its pull-up is on, as in the per-pin order of [`Action`]. Pins outside the table, and those
/// marked [`Action::LeaveUntouched`], keep every bit (read-modify-write). The output speed and the
/// floating pull of driven pins do not change a level; the full per-pin apply right after sets
/// them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortStep {
    pub port: Port,
    pub bsrr: u32,
    pub otyper_clear: u32,
    pub pupdr_clear: u32,
    pub pupdr_set: u32,
    pub moder_clear: u32,
    pub moder_set: u32,
}

const fn port_index(p: Port) -> usize {
    p as usize
}

const fn reset_plan(t: &[PinRule]) -> ([PortStep; 8], usize) {
    let empty = PortStep { port: Port::A, bsrr: 0, otyper_clear: 0, pupdr_clear: 0, pupdr_set: 0, moder_clear: 0, moder_set: 0 };
    let mut plan = [empty; 8];
    // Ports in the order of their first rule that acts: PB14 (the PA DAC reset) first, then the
    // output enables (PA10, PH10).
    let mut slot_of = [usize::MAX; 8];
    let mut n = 0;
    let mut i = 0;
    while i < t.len() {
        let r = t[i];
        i += 1;
        let (bsrr, ot, pu_clear, pu_set, mo_set) = match r.action {
            Action::DriveHigh => (1u32 << r.pin, 1u32 << r.pin, 0u32, 0u32, 1u32),
            Action::DriveLow => (1u32 << (r.pin + 16), 1u32 << r.pin, 0, 0, 1),
            Action::InputPullUp => (1u32 << r.pin, 0, 3u32 << (2 * r.pin), 1u32 << (2 * r.pin), 0),
            Action::LeaveUntouched => continue,
        };
        let k = port_index(r.port);
        if slot_of[k] == usize::MAX {
            slot_of[k] = n;
            plan[n].port = r.port;
            n += 1;
        }
        let s = &mut plan[slot_of[k]];
        s.bsrr |= bsrr;
        s.otyper_clear |= ot;
        s.pupdr_clear |= pu_clear;
        s.pupdr_set |= pu_set;
        s.moder_clear |= 3u32 << (2 * r.pin);
        s.moder_set |= mo_set << (2 * r.pin);
    }
    (plan, n)
}

const PLAN: ([PortStep; 8], usize) = reset_plan(SAFE_STATE);
/// The safe state at reset, one step per port ([`PortStep`]); the first [`RESET_PORTS`] are used.
/// Computed at build time, so the board applies it as straight-line code (0045: within 20 us of
/// the boot stage's first instruction).
pub const RESET_PLAN: [PortStep; 8] = PLAN.0;
pub const RESET_PORTS: usize = PLAN.1;

#[cfg(test)]
mod tests {

    #[test]
    fn the_rf_path_test_pins_are_the_safe_state_s_0125_0127() {
        // The ATU strobes are held inactive (high) by the safe state and are the key sequence's;
        // chain A's latch is left untouched there (PA10 disables its outputs instead).
        for (port, pin) in ATU_STROBES {
            assert_eq!(rule(port, pin).map(|r| r.action), Some(Action::DriveHigh), "P{port:?}{pin}");
            assert!(KEY_SEQUENCE_PINS.contains(&(port, pin)));
        }
        assert_eq!(rule(CHAIN_A_LATCH.0, CHAIN_A_LATCH.1).map(|r| r.action), Some(Action::LeaveUntouched));
        assert_eq!(rule(CHAIN_A_OE.0, CHAIN_A_OE.1).map(|r| r.action), Some(Action::DriveHigh));
    }

    #[test]
    fn a_reassert_between_a_chain_a_byte_and_its_latch_leaves_chain_a_s_outputs_disabled_i1() {
        // fw-m2's integration check, I1: spi1::shift_then runs with interrupts enabled, so the TX
        // path check's safe::reassert can come between a byte and its latch pulse. The shifted
        // byte reaches no output before the latch edge (the outputs show the storage register,
        // and only while PA10 enables them); reassert applies every rule of the safe state proper,
        // so PA10 goes high (chain A's outputs disabled, [HIS] HIS 85 HIGH), and it leaves PA11
        // as it is, so the pulse in progress ends as it began. The latch edge after the reassert
        // only loads the storage register behind disabled outputs: it cannot raise an output the
        // reassert lowered. PA10 is the safe state's (a TX-path pin) and the latch pulse drives
        // PA11 alone (crates/layout/tests/forbidden.rs): only the key sequence enables chain A.
        let oe = rule(CHAIN_A_OE.0, CHAIN_A_OE.1).expect("PA10 has a rule");
        assert!(oe.is_safety() && oe.action == Action::DriveHigh, "reassert drives PA10 high");
        let latch = rule(CHAIN_A_LATCH.0, CHAIN_A_LATCH.1).expect("PA11 has a rule");
        assert_eq!(latch.action, Action::LeaveUntouched, "reassert leaves PA11 as it is");
        assert!(TX_PATH_PINS.contains(&(CHAIN_A_OE.0, CHAIN_A_OE.1, true)), "PA10 is checked at its safe level, high");
        assert!(!TX_PATH_PINS.iter().any(|&(p, n, _)| (p, n) == CHAIN_A_LATCH), "PA11 is not a TX-path pin");
    }

    #[test]
    fn the_watchdog_hold_check_pauses_only_the_key_sequence_pins_while_keyed_f5() {
        // fw review F5: while keyed (or pins out), only the pins the key sequence moves leave
        // the check; the power hold, PD12, the controller TX line stay checked.
        let checked = |paused: bool| -> std::vec::Vec<(Port, u8)> { SAFE_STATE.iter().filter(|r| watchdog_checks(r, paused)).map(|r| (r.port, r.pin)).collect() };
        let idle = checked(false);
        let keyed = checked(true);
        for k in KEY_SEQUENCE_PINS {
            let r = rule(k.0, k.1).expect("a key sequence pin is in the safe state");
            assert!(r.is_safety() && !TX_PATH_PINS.iter().any(|t| t.0 == k.0 && t.1 == k.1), "{k:?}");
            assert!(idle.contains(&k) && !keyed.contains(&k), "{k:?}: checked unkeyed, paused while keyed");
        }
        for p in [(H, 9), (D, 12), (D, 5)] {
            assert!(idle.contains(&p) && keyed.contains(&p), "{p:?}: checked while keyed too");
        }
        assert_eq!(idle.len(), keyed.len() + KEY_SEQUENCE_PINS.len());
        // The TX path check's own pins and the parts held until used are never in it.
        for t in TX_PATH_PINS {
            assert!(!idle.contains(&(t.0, t.1)));
        }
        assert!(!idle.contains(&(B, 5)) && !idle.contains(&(B, 10)));
    }

    use super::*;

    fn act(p: Port, n: u8) -> Action {
        rule(p, n).unwrap().action
    }

    #[test]
    fn his85_levels() {
        assert_eq!(act(F, 4), DriveHigh);
        assert_eq!(act(F, 6), DriveLow);
        assert_eq!(act(C, 7), DriveLow);
        assert_eq!(act(H, 11), DriveLow);
        assert_eq!(act(A, 10), DriveHigh);
        assert_eq!(act(H, 10), DriveHigh);
        assert_eq!(act(B, 14), DriveLow);
        assert_eq!(act(D, 12), DriveLow);
        assert_eq!(act(B, 5), DriveLow);
        assert_eq!(act(B, 10), DriveLow);
        // ATU strobes inactive high (HIS 85 `d199d33`).
        for (p, n) in [(D, 13), (G, 2), (G, 5)] {
            assert_eq!(act(p, n), DriveHigh, "P{p:?}{n}");
            assert_eq!(rule(p, n).unwrap().kind, Kind::Rf);
        }
    }

    #[test]
    fn fpga_bus_is_never_driven_by_the_safe_state() {
        for n in 0..=10 {
            assert_eq!(act(E, n), LeaveUntouched, "PE{n}");
        }
        assert!(!SAFE_STATE.iter().any(|r| r.port == E && r.action != LeaveUntouched));
    }

    #[test]
    fn pd5_is_never_driven_low() {
        // HIS 70 / HIS 85: high or high-impedance, never low.
        let r = rule(D, 5).unwrap();
        assert_eq!(r.action, InputPullUp);
        assert!(r.is_safety());
        // No rule anywhere drives PD5.
        assert!(!SAFE_STATE.iter().any(|x| x.port == D && x.pin == 5 && matches!(x.action, DriveLow | DriveHigh)));
    }

    #[test]
    fn power_hold_high_0029() {
        assert_eq!(act(H, 9), DriveHigh);
    }

    #[test]
    fn never_driven() {
        for (p, n) in [(A, 4), (A, 12), (H, 6), (H, 3), (H, 4), (H, 5)] {
            assert_eq!(act(p, n), LeaveUntouched, "P{p:?}{n}");
        }
    }

    #[test]
    fn adc1_metering_inputs_never_driven() {
        // HIS 85 "ADC1 metering inputs": forward, reflected, PA current, PA temperature, supply
        // voltage (PA1_C, listed as PA1), EALC, ALC.
        const ADC1: [(Port, u8); 7] = [(F, 11), (A, 6), (C, 4), (B, 1), (A, 1), (C, 5), (A, 2)];
        for (p, n) in ADC1 {
            assert_eq!(act(p, n), LeaveUntouched, "P{p:?}{n}");
            // No step of the reset plan touches the pin: not its mode, pull, type or level.
            for st in &RESET_PLAN[..RESET_PORTS] {
                if st.port == p {
                    assert_eq!(st.moder_clear & (3 << (2 * n)), 0, "P{p:?}{n} mode");
                    assert_eq!(st.moder_set & (3 << (2 * n)), 0, "P{p:?}{n} mode");
                    assert_eq!((st.pupdr_clear | st.pupdr_set) & (3 << (2 * n)), 0, "P{p:?}{n} pull");
                    assert_eq!(st.otyper_clear & (1 << n), 0, "P{p:?}{n} type");
                    assert_eq!(st.bsrr & ((1 << n) | (1 << (n + 16))), 0, "P{p:?}{n} level");
                }
            }
            // Nor is it a TX path pin, which the TX path check drives to its safe level.
            assert!(!TX_PATH_PINS.iter().any(|t| t.0 == p && t.1 == n), "P{p:?}{n} in TX_PATH_PINS");
        }
    }

    #[test]
    fn pa_dac_reset_first_then_the_t_r_lines_then_the_output_enables_his_85_s1_11402423() {
        // PB14 first (HIS 85 S1), then the four T/R lines, then PA10 and PH10 (spec 11402423).
        let head: std::vec::Vec<_> = SAFE_STATE[..7].iter().map(|r| (r.port, r.pin)).collect();
        assert_eq!(head, [(B, 14), (C, 7), (F, 4), (F, 6), (H, 11), (A, 10), (H, 10)]);
        assert_eq!(SAFE_STATE[0].action, DriveLow);
    }

    #[test]
    fn the_reset_plan_writes_pb14_first_and_the_three_t_r_lines_before_pa10_11402423() {
        // The unexpected stop and the boot stage write one BSRR per port in RESET_PLAN's order
        // (safe::apply_at_reset): PB14's port first; every port holding PF6, PC7 or PH11 before
        // port A, so PA10 comes in a later write than the three lines (spec 11402423, 0075).
        let ports: std::vec::Vec<Port> = RESET_PLAN[..RESET_PORTS].iter().map(|s| s.port).collect();
        assert_eq!(&ports[..5], &[B, C, F, H, A], "{ports:?}");
        let at = |p: Port| ports.iter().position(|&x| x == p).unwrap();
        for (p, _) in [(F, 6), (C, 7), (H, 11)] {
            assert!(at(p) < at(A), "port {p:?} before port A");
        }
        // Each step writes its port's pins in one BSRR: PH11 and PH10 together, PA10 alone in A.
        let h = RESET_PLAN[at(H)].bsrr;
        assert!(h & (1 << (11 + 16)) != 0 && h & (1 << 10) != 0, "PH11 low and PH10 high in H's write");
        assert!(RESET_PLAN[at(A)].bsrr & (1 << 10) != 0, "PA10 high in A's write");
    }

    #[test]
    fn kinds() {
        assert_eq!(rule(B, 5).unwrap().kind, Kind::HeldUntilUsed);
        assert_eq!(rule(B, 10).unwrap().kind, Kind::HeldUntilUsed);
        assert_eq!(rule(H, 9).unwrap().kind, Kind::Power);
        for p in [(A, 10), (H, 10), (B, 14), (F, 4), (F, 6), (C, 7), (H, 11), (D, 12)] {
            assert_eq!(rule(p.0, p.1).unwrap().kind, Kind::Rf);
            assert!(rule(p.0, p.1).unwrap().is_safety());
        }
    }

    #[test]
    fn each_pin_once() {
        for (i, a) in SAFE_STATE.iter().enumerate() {
            assert!(a.pin < 16);
            for b in &SAFE_STATE[i + 1..] {
                assert!(!(a.port == b.port && a.pin == b.pin), "P{:?}{} twice", a.port, a.pin);
            }
        }
    }

    /// GPIO registers of one port.
    #[derive(Clone, Copy, Debug, PartialEq)]
    struct Regs {
        moder: u32,
        otyper: u32,
        pupdr: u32,
        odr: u32,
    }

    fn field(v: u32, pin: u8, bits: u32) -> u32 {
        (v >> (bits * pin as u32)) & ((1 << bits) - 1)
    }

    #[test]
    fn reset_plan_gives_the_table_and_touches_nothing_else() {
        // Arbitrary start values (whatever the vendor bootloader left), several patterns.
        for seed in [0u32, 0xFFFF_FFFF, 0xA5A5_5A5A, 0x1234_5678, 0xDEAD_BEEF] {
            let mut regs = [Regs { moder: seed, otyper: seed.rotate_left(7), pupdr: seed.rotate_left(13), odr: seed.rotate_left(3) }; 8];
            let before = regs;
            let mut order = vec![];
            for st in &RESET_PLAN[..RESET_PORTS] {
                let g = &mut regs[st.port as usize];
                order.push(st.port);
                // BSRR: set bits win over reset bits (RM0468); the plan never sets both.
                assert_eq!(st.bsrr & (st.bsrr >> 16) & 0xFFFF, 0);
                g.odr = (g.odr | (st.bsrr & 0xFFFF)) & !(st.bsrr >> 16);
                g.otyper &= !st.otyper_clear;
                g.pupdr = (g.pupdr & !st.pupdr_clear) | st.pupdr_set;
                // Before MODER changes: every pin that becomes an output already has its level.
                g.moder = (g.moder & !st.moder_clear) | st.moder_set;
            }
            assert_eq!(&order[..5], &[B, C, F, H, A], "the PA DAC reset first (HIS 85 S1), then the T/R lines' ports, then PA10's (spec 11402423)");
            for p in [A, B, C, D, E, F, G, H] {
                let (g, b) = (regs[p as usize], before[p as usize]);
                for pin in 0..16u8 {
                    match rule(p, pin).map(|r| r.action) {
                        Some(DriveHigh) | Some(DriveLow) => {
                            let high = rule(p, pin).unwrap().action == DriveHigh;
                            assert_eq!(field(g.moder, pin, 2), 1, "P{p:?}{pin} output");
                            assert_eq!(field(g.otyper, pin, 1), 0, "P{p:?}{pin} push-pull");
                            assert_eq!(field(g.odr, pin, 1), high as u32, "P{p:?}{pin} level");
                            assert_eq!(field(g.pupdr, pin, 2), field(b.pupdr, pin, 2));
                        }
                        Some(InputPullUp) => {
                            assert_eq!(field(g.moder, pin, 2), 0, "P{p:?}{pin} input");
                            assert_eq!(field(g.pupdr, pin, 2), 1, "P{p:?}{pin} pull-up");
                            assert_eq!(field(g.odr, pin, 1), 1, "P{p:?}{pin} output register high");
                            assert_eq!(field(g.otyper, pin, 1), field(b.otyper, pin, 1));
                        }
                        Some(LeaveUntouched) | None => {
                            for (x, y, bits) in [(g.moder, b.moder, 2), (g.pupdr, b.pupdr, 2), (g.otyper, b.otyper, 1), (g.odr, b.odr, 1)] {
                                assert_eq!(field(x, pin, bits), field(y, pin, bits), "P{p:?}{pin} touched");
                            }
                        }
                    }
                }
            }
        }
        // Port E (FPGA bus) has no step at all.
        assert!(!RESET_PLAN[..RESET_PORTS].iter().any(|s| s.port == E));
    }
}
