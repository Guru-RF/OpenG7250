// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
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
    /// PB14 released, the transmit bias (P-PWR-5) into DAC channels 2, 7, 8; SPI1 chain A's output
    /// enable PA10 low, chain A holding the relays' TX frame (the band's TX low-pass bit, bit 7
    /// clear: a key needs it latched, `ChainALatch::may_key`).
    BiasAndChainA,
    /// The T/R elements together (coordinator, 10 Dec; A3.9a item 4): the T/R lines to their TX
    /// levels, chain A's frame with its T/R bit 7 set latched (PA11), and the RX attenuator during
    /// TX (byte 59) to its TX position.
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

/// A bus whose devices hold RF-path state, written by a step (A3.9a item 4; [HIS] HIS 85, HIS 80).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Bus {
    /// SPI1 chain A: the TX low-pass filter bits and bit 7 (T/R), latched by PA11.
    Spi1ChainA,
    /// SPI1 chain B: the band-pass, preamp and attenuator bits, latched by PH12.
    Spi1ChainB,
    /// SPI1 into the ATU latches, strobed by PD13, PG2, PG5 (the tuned state, 0103).
    Spi1Atu,
    /// SPI2 into the PA DAC: the bias channels 2, 7, 8 (and the drive, channel 1).
    Spi2PaDac,
    /// The FPGA bus (behind `fpga_gate`).
    Fpga,
}

/// What one step moves: GPIO pins of the safe state, as (port, pin), and buses. The pins are the
/// safe state's own constants, so a step names no pin of its own (crates/layout/tests/forbidden.rs).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Moves {
    pub pins: &'static [(Port, u8)],
    pub buses: &'static [Bus],
}

const NOTHING: Moves = Moves { pins: &[], buses: &[] };
const BIAS_AND_CHAIN_A: [(Port, u8); 2] = [safe_state::PA_DAC_RESET, safe_state::CHAIN_A_OE];
const TR_AND_RX_ATTENUATOR: [(Port, u8); 7] = [
    safe_state::TR_LINES[0],
    safe_state::TR_LINES[1],
    safe_state::TR_LINES[2],
    safe_state::TR_LINES[3],
    safe_state::CHAIN_A_LATCH,
    safe_state::CHAIN_B_OE,
    safe_state::CHAIN_B_LATCH,
];
/// The unkey's T/R step, written in this order (safe_level_writes; the board drives each pin in
/// turn): chain A's output enable PA10 last, strictly after the T/R lines PF6, PC7 and PH11 (SEND
/// until P-SYS-8, spec 3f96443e) are back at RX, in a later write (T-A3-75, T-A3-76: with PA10
/// second, emu's bench read the enable going off with or before the SEND lines as a relay move
/// in the same write; the bench's key is chain A's latched bit 7 and its output enable).
const ALL_BACK: [(Port, u8); 9] = [
    BIAS_AND_CHAIN_A[0],
    TR_AND_RX_ATTENUATOR[0],
    TR_AND_RX_ATTENUATOR[1],
    TR_AND_RX_ATTENUATOR[2],
    TR_AND_RX_ATTENUATOR[3],
    TR_AND_RX_ATTENUATOR[4],
    TR_AND_RX_ATTENUATOR[5],
    TR_AND_RX_ATTENUATOR[6],
    BIAS_AND_CHAIN_A[1],
];
/// The deferred RF-path changes (A3.1b): chain A's filter bits, chain B, the ATU latches.
const DEFERRED: [(Port, u8); 6] =
    [safe_state::CHAIN_A_LATCH, safe_state::CHAIN_B_OE, safe_state::CHAIN_B_LATCH, safe_state::ATU_STROBES[0], safe_state::ATU_STROBES[1], safe_state::ATU_STROBES[2]];

/// What a key step moves, SEND aside ([`send_moves`]: it depends on [`PinFacts::send`]).
pub const fn key_moves(s: KeyStep) -> Moves {
    match s {
        KeyStep::BiasAndChainA => Moves { pins: &BIAS_AND_CHAIN_A, buses: &[Bus::Spi2PaDac] },
        KeyStep::TrAndRxAttenuator => Moves { pins: &TR_AND_RX_ATTENUATOR, buses: &[Bus::Spi1ChainA, Bus::Spi1ChainB] },
        KeyStep::Settle | KeyStep::Send | KeyStep::RfDelay => NOTHING,
        KeyStep::Rf => Moves { pins: &[], buses: &[Bus::Fpga] },
    }
}

/// What an unkey step moves, SEND aside ([`send_moves`]).
pub const fn unkey_moves(s: UnkeyStep) -> Moves {
    match s {
        UnkeyStep::RfOff => Moves { pins: &[], buses: &[Bus::Fpga] },
        UnkeyStep::RfGone | UnkeyStep::SendReleased => NOTHING,
        UnkeyStep::TrBiasChainABack => Moves { pins: &ALL_BACK, buses: &[Bus::Spi2PaDac, Bus::Spi1ChainA, Bus::Spi1ChainB] },
        UnkeyStep::DeferredApplied => Moves { pins: &DEFERRED, buses: &[Bus::Spi1ChainA, Bus::Spi1ChainB, Bus::Spi1Atu] },
    }
}

/// What SEND moves, at `KeyStep::Send` and at `UnkeyStep::SendReleased`: its pin, chain A's latch
/// with the chain, or the FPGA bus. `None` while the HIS does not say which (the sequence is then
/// refused anyway, [`PinFacts::complete`]).
pub const fn send_moves(send: Option<SendLine>) -> (Option<(Port, u8)>, Option<Bus>) {
    match send {
        None => (None, None),
        Some(SendLine::Pin(p, n, _)) => (Some((p, n)), None),
        Some(SendLine::ChainABit(_)) => (Some(safe_state::CHAIN_A_LATCH), Some(Bus::Spi1ChainA)),
        Some(SendLine::Fpga) => (None, Some(Bus::Fpga)),
    }
}

/// The pin writes of an unkey step that puts pins back at their safe levels, as (port, pin,
/// level): each pin `TrBiasChainABack` moves that the safe state drives, at its safe level (the
/// chain latches, which the safe state leaves untouched, are not written: PA10 and PH10 disable
/// their outputs). Every other unkey step writes a bus (RF off: the FPGA, behind its gate; the
/// deferred changes: the relays, S2-5) or nothing, so no pin here. The board applies these with
/// the safe state's own drive (board/common/src/safe.rs `KeySequence`), then `pins_back`.
pub fn safe_level_writes(s: UnkeyStep) -> impl Iterator<Item = (Port, u8, bool)> {
    let pins: &'static [(Port, u8)] = if s == UnkeyStep::TrBiasChainABack { unkey_moves(s).pins } else { &[] };
    pins.iter().filter_map(|&(p, n)| match safe_state::rule(p, n).map(|r| r.action) {
        Some(safe_state::Action::DriveHigh) => Some((p, n, true)),
        Some(safe_state::Action::DriveLow) => Some((p, n, false)),
        _ => None,
    })
}

/// The pin write of A3.9a item 1c's bias step (0131): PB14, the PA DAC reset, low, its safe level.
/// The bias channels' 0 writes go with it on the board (`pa_dac::write_bias_zero`).
pub fn bias_safe_writes() -> impl Iterator<Item = (Port, u8, bool)> {
    let (p, n) = FACTS.dac_reset;
    match safe_state::rule(p, n).map(|r| r.action) {
        Some(safe_state::Action::DriveLow) => Some((p, n, false)),
        Some(safe_state::Action::DriveHigh) => Some((p, n, true)),
        _ => None,
    }
    .into_iter()
}

/// The pin writes of a key step, as (port, pin, level), for `facts` (complete: `run_key` takes no
/// step otherwise). `BiasAndChainA`: PB14 high (the DAC's RESET released; the board writes the
/// bias channels 0 before it, so the first LD latches a 0, [HIS] HIS 85 "RESET and the 0 words")
/// and PA10 low (chain A's outputs enabled, a frame with bit 7 clear latched before: the relays',
/// S2-5). `TrAndRxAttenuator`: each T/R line at its TX level (HIS 85 "Keying", PROBABLE); the
/// board latches chain A's T/R bit in the same step (PA11, a pulse, not a level). The other steps
/// move no pin (buses, a wait). Each pin is one of [`key_moves`]'s for its step.
pub fn key_level_writes(facts: &PinFacts, s: KeyStep) -> impl Iterator<Item = (Port, u8, bool)> {
    let mut out: [Option<(Port, u8, bool)>; 4] = [None; 4];
    match s {
        KeyStep::BiasAndChainA => {
            out[0] = Some((facts.dac_reset.0, facts.dac_reset.1, true));
            out[1] = Some((facts.chain_a_oe.0, facts.chain_a_oe.1, false));
        }
        KeyStep::TrAndRxAttenuator => {
            if let Some(levels) = facts.tr_tx_levels {
                for (i, l) in levels.iter().enumerate() {
                    out[i] = Some((safe_state::TR_LINES[i].0, safe_state::TR_LINES[i].1, *l));
                }
            }
        }
        _ => {}
    }
    out.into_iter().flatten()
}

/// DAC channel 1 of the SPI2 PA DAC is the drive level ([HIS] HIS 85 "SPI2", channel map; an
/// 8-channel 10-bit DAC).
pub const DRIVE_CHANNEL: u8 = 1;
/// The PA DAC's full-scale code (10 bits).
pub const DAC_FULL_SCALE: u16 = 1023;

/// The P2 drive level 0-255 (byte 345, as `KeyPath::drive_in_force` gives it) to DAC channel 1's
/// code: linear, 0 to 0 and 255 to full scale, rounded to the nearest code. The law is this
/// firmware's choice: the spec leaves it open (Annex P P-PWR-1 maps the drive level to power
/// "through DAC channel 1"; measurement protocols: "the drive code's law is not assumed"). So
/// P-PWR-1 is measured through this same function, and changing it means measuring P-PWR-1 again.
/// Spec (59e4239): the spec does not record the law, this function is the reference, and the
/// measurement build and the release use the same one, so nothing here depends on the
/// measurement switch (`the_drive_law_is_the_same_in_the_release_and_the_measurement_build`).
pub const fn drive_code(level: u8) -> u16 {
    ((level as u32 * DAC_FULL_SCALE as u32 + 127) / 255) as u16
}

/// The two SPI2 bytes that set PA DAC output `channel` (1-8) to `code` (0-1023) ([HIS] HIS 85
/// "SPI2 word, clock and load", his/next 5c3fc6ce, gate review 17: the BU2505FV/BU2506FV word in
/// its REVERSE-low format, PROBABLE with the strap). Two 8-bit frames, each MSB first: two 0
/// padding bits, the 4-bit address LSB first, then data bits 9 to 0; so
/// `(reverse4(channel) << 2) | (code >> 8)`, then `code & 0xFF`. `None` for a channel outside 1-8
/// (0, 11-15 select nothing; 9 and 10 are the BU2506FV's test outputs and MUST NOT be selected)
/// or a code above 1023.
pub const fn pa_dac_word(channel: u8, code: u16) -> Option<[u8; 2]> {
    if channel < 1 || channel > 8 || code > DAC_FULL_SCALE {
        return None;
    }
    let c = channel;
    let reverse4 = ((c & 1) << 3) | ((c & 2) << 1) | ((c & 4) >> 1) | ((c & 8) >> 3);
    Some([(reverse4 << 2) | (code >> 8) as u8, (code & 0xFF) as u8])
}

/// When DAC channel 1 is written ([HIS] HIS 85 "Keying": no RF drive until the T/R lines and
/// chain A bit 7 are in transmit and the relays have settled; at the switch back to receive, the
/// drive goes first; 0085: the drive capped at every key before RF; 0086: the drive in force
/// while keyed). Never before the key sequence reaches its RF step; there, before RF, the drive
/// in force last given; while keyed, each change of it; at the unkey, 0 before RF off, and
/// nothing more until the next key's RF step. The board owns one and writes what it answers.
/// No code: what [`DriveWriter`] holds as written after a failed write (above the 10-bit scale).
const FAILED: u16 = u16::MAX;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DriveWriter {
    at_rf: bool,
    want: u16,
    written: u16,
}

impl DriveWriter {
    pub const fn new() -> Self {
        Self { at_rf: false, want: 0, written: 0 }
    }

    /// The drive in force (`Keyer::drive_level`): the code to write now, if any (only past the RF step,
    /// and only a change).
    pub fn set(&mut self, level: u8) -> Option<u16> {
        self.want = drive_code(level);
        if self.at_rf && self.want != self.written {
            self.written = self.want;
            Some(self.want)
        } else {
            None
        }
    }

    /// The key sequence's RF step, before RF: the code to write first.
    pub fn before_rf(&mut self) -> u16 {
        self.at_rf = true;
        self.written = self.want;
        self.want
    }

    /// The unkey sequence's RF off step, before RF off: `Some(0)` to write when the RF step was
    /// reached since the last unkey, else `None`: nothing was written, and PB14 (held by the safe
    /// state) keeps every output at VrefL, so an unkey or session end that follows no RF step
    /// writes nothing and leaves SPI2 untouched. A next key with no drive given first writes 0 at
    /// its RF step (the safe side).
    /// The write of the code last answered failed (the board raises INTERNAL_ERROR, whose fault
    /// entry unkeys: spec 5fdd109, F2): it does not count as written, so a later [`set`](Self::set)
    /// past the RF step writes again whatever the level, and the unkey still answers 0.
    /// Whether the key sequence reached its RF step since the last unkey (RF may be on).
    pub fn rf_reached(&self) -> bool {
        self.at_rf
    }

    pub fn failed(&mut self) {
        self.written = FAILED;
    }

    pub fn at_unkey(&mut self) -> Option<u16> {
        let was = self.at_rf;
        *self = Self::new();
        was.then_some(0)
    }
}

/// SPI1 chain A's frame for a relays state ([HIS] HIS 85 "SPI1": bits 0-6 select the TX
/// low-pass filter of the band, bit 7 is the T/R bit): for a TX state, the band's filter bit
/// alone, bit 7 clear (the key sequence sets bit 7 and enables PA10, never the relays). `None`
/// for a receive state (chain A's outputs stay disabled in receive, PA10) and for a band whose
/// bit is not known or not 0-6 (no frame, so no key there: the band is closed, 0123). `bits` is
/// the build's P-RF-1 (each `tx_band` entry's bit).
pub fn chain_a_frame(state: crate::relays::PathState, bits: &[Option<u8>]) -> Option<u8> {
    match state {
        crate::relays::PathState::Tx(b) => match bits.get(b).copied().flatten() {
            Some(n) if n <= 6 => Some(1 << n),
            _ => None,
        },
        crate::relays::PathState::Rx(_) => None,
    }
}

/// Whether chain A holds the frame of the TX state the relays were last commanded to (M4 S2-5):
/// a key may follow only then. A new relay state clears it; a receive state, or a TX state with
/// no frame ([`chain_a_frame`]: its bit unknown), leaves it clear; a TX state's frame sets it once
/// the board reports it latched. So a failed SPI1 transfer, or a key in a band whose bit is not
/// known, is refused at the key (fail closed).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChainALatch {
    ok: bool,
    /// The frame [`ChainALatch::on_state`] gave last (the TX state's, bit 7 clear).
    frame: Option<u8>,
}

impl ChainALatch {
    pub const fn new() -> Self {
        Self { ok: false, frame: None }
    }
    /// The relays were commanded to `state`: the frame to latch, if any.
    pub fn on_state(&mut self, state: crate::relays::PathState, bits: &[Option<u8>]) -> Option<u8> {
        self.ok = false;
        self.frame = chain_a_frame(state, bits);
        self.frame
    }
    /// The key's chain A frame (the `BiasAndChainA` step, after PA10 low): the latched TX state's
    /// frame with the T/R bit (`tx_bit`, bit 7: HIS 85, set in transmit) set; `None` unless that
    /// frame was latched.
    pub const fn key_frame(&self, tx_bit: u8) -> Option<u8> {
        match (self.ok, self.frame) {
            (true, Some(f)) => Some(f | 1 << tx_bit),
            _ => None,
        }
    }
    /// The unkey's chain A frame (`TrBiasChainABack`, after PA10 high): the same frame with the T/R
    /// bit clear, so chain A holds a frame with bit 7 clear before PA10 is enabled again (HIS 85:
    /// output enable inactive until such a frame is latched).
    pub const fn unkey_frame(&self, tx_bit: u8) -> Option<u8> {
        match self.frame {
            Some(f) => Some(f & !(1 << tx_bit)),
            None => None,
        }
    }
    /// The board latched the frame [`ChainALatch::on_state`] gave (`ok`), or failed to.
    pub fn latched(&mut self, ok: bool) {
        self.ok = ok;
    }
    /// A key may follow: chain A holds the TX state's frame.
    pub const fn may_key(&self) -> bool {
        self.ok
    }
}

const fn same(a: (Port, u8), b: (Port, u8)) -> bool {
    a.0 as u8 == b.0 as u8 && a.1 == b.1
}

const fn listed(p: (Port, u8), list: &[(Port, u8)]) -> bool {
    let mut i = 0;
    while i < list.len() {
        if same(p, list[i]) {
            return true;
        }
        i += 1;
    }
    false
}

/// The safe state's rule for `p`: `Some(watched)`, where watched means the watchdog task's hold
/// check covers it unkeyed (a safety pin it drives, outside the TX path check; `safe_state::
/// watchdog_checks`); `None` if the safe state does not list it.
const fn watched_outside_tx_path(p: (Port, u8)) -> Option<bool> {
    let mut i = 0;
    while i < safe_state::SAFE_STATE.len() {
        let r = &safe_state::SAFE_STATE[i];
        if same(p, (r.port, r.pin)) {
            let mut t = 0;
            let mut tx_path = false;
            while t < safe_state::TX_PATH_PINS.len() {
                let x = safe_state::TX_PATH_PINS[t];
                tx_path |= same(p, (x.0, x.1));
                t += 1;
            }
            return Some(r.is_safety() && !tx_path && !matches!(r.action, safe_state::Action::LeaveUntouched));
        }
        i += 1;
    }
    None
}

/// One pin a step moves: it must be in the safe state, and if the watchdog's hold check covers
/// it, in `KEY_SEQUENCE_PINS` (else the check would fault on the key sequence's own move).
const fn pin_ok(p: (Port, u8)) -> bool {
    match watched_outside_tx_path(p) {
        None => false,
        Some(true) => listed(p, &safe_state::KEY_SEQUENCE_PINS),
        Some(false) => true,
    }
}

const fn pins_ok(pins: &[(Port, u8)]) -> bool {
    let mut i = 0;
    while i < pins.len() {
        if !pin_ok(pins[i]) {
            return false;
        }
        i += 1;
    }
    true
}

const fn moved_by_a_step(p: (Port, u8), send: Option<SendLine>) -> bool {
    let mut i = 0;
    while i < KEY_ORDER.len() {
        if listed(p, key_moves(KEY_ORDER[i]).pins) {
            return true;
        }
        i += 1;
    }
    let mut i = 0;
    while i < UNKEY_ORDER.len() {
        if listed(p, unkey_moves(UNKEY_ORDER[i]).pins) {
            return true;
        }
        i += 1;
    }
    matches!(send_moves(send).0, Some(q) if same(p, q))
}

/// The pins the key and unkey steps move (SEND by `facts`) are all in the safe state, and those
/// the watchdog's hold check covers are exactly `safe_state::KEY_SEQUENCE_PINS`, no more and no
/// fewer: the condition the first assertion in `board/app/src/main.rs` names, made mechanical.
pub const fn moves_exactly_the_key_sequence_pins(facts: &PinFacts) -> bool {
    let mut i = 0;
    while i < KEY_ORDER.len() {
        if !pins_ok(key_moves(KEY_ORDER[i]).pins) {
            return false;
        }
        i += 1;
    }
    let mut i = 0;
    while i < UNKEY_ORDER.len() {
        if !pins_ok(unkey_moves(UNKEY_ORDER[i]).pins) {
            return false;
        }
        i += 1;
    }
    if let Some(p) = send_moves(facts.send).0
        && !pin_ok(p)
    {
        return false;
    }
    let mut i = 0;
    while i < safe_state::KEY_SEQUENCE_PINS.len() {
        let k = safe_state::KEY_SEQUENCE_PINS[i];
        if !matches!(watched_outside_tx_path(k), Some(true)) || !moved_by_a_step(k, facts.send) {
            return false;
        }
        i += 1;
    }
    true
}

const _: () = assert!(
    moves_exactly_the_key_sequence_pins(&FACTS) && moves_exactly_the_key_sequence_pins(&IN_FORCE),
    "the key and unkey steps (keyseq::key_moves, unkey_moves, send_moves with FACTS.send) move a pin outside the safe state, or the pins they move outside the TX path check that the watchdog holds are not exactly safe_state::KEY_SEQUENCE_PINS"
);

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
    /// The bias settle time after the transmit bias is written, µs ([HIS] HIS 85 "Keying": not
    /// known, a radio check; HIS-12). Part of the settle of A3.9a item 4, so of the key latency
    /// (0088 item 4).
    pub bias_settle_us: Option<u32>,
}

impl PinFacts {
    /// Every fact the sequence needs is known.
    pub const fn complete(&self) -> bool {
        self.tr_tx_levels.is_some()
            && self.rx_attenuator_tx.is_some()
            && self.send.is_some()
            && matches!(self.fpga_tx_enable, Some(FpgaTxEnable { bits: Some(_), .. }))
            && matches!(self.chain_a_oe_per_key, Some(true))
            && self.bias_settle_us.is_some()
    }
}

/// The settle step of A3.9a item 4 at a key, µs: `t_settle` (P-RF-2) from the T/R relay's change,
/// and the bias settle time (HIS-12) from the bias written at the first step, whichever is longer
/// (both start within the same sequence, the bias first). `None` while the bias settle time is
/// unknown.
pub fn key_settle_us(facts: &PinFacts, t: &crate::relays::Timing) -> Option<u64> {
    facts.bias_settle_us.map(|b| crate::relays::settle_in_force_us(t.t_settle_us, Some(b)))
}

/// 0088 item 4: the bias settle time joins the key latency, so B10.5's bound holds with it:
/// `t_rf_off` + the settle of [`key_settle_us`] at most 97.75 ms (`relays::KEY_BUDGET_US`; B10.5's
/// 98.75 ms less `t_step`, 0153).
/// False while the bias settle time is unknown.
pub fn within_key_latency(facts: &PinFacts, t: &crate::relays::Timing) -> bool {
    facts.bias_settle_us.is_some() && t.within_key_latency_with(facts.bias_settle_us)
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
    // HIS 85 "Keying": not known (a radio check; HIS-12).
    bias_settle_us: None,
};

/// The pin facts the board keys with ([`crate::facts_in_force`]): [`FACTS`] in every build but the
/// emulator keying build. Chosen outside this file, which holds no feature-dependent code (the
/// drive law's test).
pub use crate::facts_in_force::IN_FORCE;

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
    /// The `RfOff` step with its result: false if RF off did not reach the FPGA (fw-m2's K2). By
    /// default the step, taken as done.
    fn rf_off(&mut self) -> bool {
        self.unkey_step(UnkeyStep::RfOff);
        true
    }
    /// The time now, µs, if the actuator has a clock: [`UnkeyRun::start`] counts RF gone from it
    /// once RF off's writes have landed, not from the time it was called with (T-A3-81 (b) on
    /// 07d02618: SEND released 29.98 ms after the drive's 0, 20 us under t_rf_off, the time taken
    /// before the drive write). By default none: the time given.
    fn now_us(&mut self) -> Option<u64> {
        None
    }
    /// A3.9a item 1c (0131): PB14 (the PA DAC reset) low and the bias DAC channels 2, 7, 8 to 0,
    /// their safe levels of Table A3-6b, at once, ahead of RF gone: called once, at the first RF
    /// off that failed while RF was on. PB14 low first (HIS 85 S1's order; whether one alone is
    /// enough is asked of emu as a HIS question, so both are done).
    fn bias_safe(&mut self);
}

/// Why a key sequence did not end with RF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyStop {
    /// A pin fact is missing, or no relay timing is known: nothing moved, no pause was taken.
    FactsPending,
    /// With the bias settle time, the key latency would exceed B10.5's bound (0088 item 4):
    /// nothing moved, no pause was taken.
    LatencyOver,
    /// The actuator stopped at this step; [`run_key`] has run the whole unkey sequence already,
    /// so every pin is back and the TX path check runs again.
    Step(KeyStep),
}

/// Run the key sequence: with the facts incomplete, nothing at all (no pause, no step). Else
/// `pins_out` first, then each step of [`KEY_ORDER`] in order until one fails. A failed step runs
/// the whole unkey sequence before the answer (fw-m2's review of 8a65067, point 1), so no caller
/// can leave pins out and the check paused by dropping the error; the unkey steps are safe from
/// any point (RF off and RF gone are then at once).
///
/// `timing` is P-RF-2 and P-RF-3 as the relays hold them (`relays::Relays::timing`); without it,
/// or with a key latency over B10.5's bound once the bias settle time joins it
/// ([`within_key_latency`]), nothing at all either (M4 S2-4).
pub fn run_key(facts: &PinFacts, timing: Option<&crate::relays::Timing>, a: &mut impl SeqActuator) -> Result<(), KeyStop> {
    let mut run = KeyRun::new();
    match run.start(facts, timing, a, 0)? {
        KeyProgress::Keyed => Ok(()),
        // At once: the settle taken as over (the host tests' actuators wait nothing).
        KeyProgress::Pending => run.poll(a, u64::MAX).map(|_| ()),
    }
}

/// Where a key sequence carried over passes stands ([`KeyRun`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeyProgress {
    /// The settle is running: the key goes on at a later pass.
    Pending,
    /// Every step taken: the PA is keyed.
    Keyed,
}

/// The key sequence carried over passes (fw's F2 on 70b03154, fw-m2's B-2; as [`UnkeyRun`] since
/// F3): [`KeyRun::start`] takes the checks of [`run_key`], `pins_out`, `BiasAndChainA` and
/// `TrAndRxAttenuator`, and notes when the settle ends ([`key_settle_us`] from now); each later
/// [`KeyRun::poll`] answers `Pending` until then, and then takes `Settle`, `Send`, `RfDelay` and
/// `Rf`. The net task never spins on it, so it reads port 1027 and every other task runs (B2.3,
/// 0054). A failed step unkeys at once (`run_unkey`), as in [`run_key`]. A key that is given up
/// while pending ([`KeyRun::abandon`]) leaves its caller to unkey: RF never came on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KeyRun {
    /// The settle's end, µs; 0 with none (no run, or the RF step taken): 16 bytes with the flag,
    /// as `Option<u64>` alone was (the board copies the run in and out of its cell at every key).
    end_us: u64,
    /// Given up ([`KeyRun::abandon`]) before its RF step: no longer pending, its settle's end kept
    /// for the unkey (`UnkeyRun::start`'s `settled_us`; HIS-07) until the caller resets the run.
    abandoned: bool,
}

impl KeyRun {
    pub const fn new() -> Self {
        Self { end_us: 0, abandoned: false }
    }

    /// A key sequence is under way: its settle has not ended yet.
    pub const fn pending(&self) -> bool {
        self.end_us != 0 && !self.abandoned
    }

    /// When the settle ends, while pending: the net task wakes then, so the key lands at the pass
    /// right after it, not up to a sleep later (fw-m2's K2 on 1f205077; B10.5's bound).
    pub const fn settle_end_us(&self) -> Option<u64> {
        if self.end_us == 0 { None } else { Some(self.end_us) }
    }

    /// A key at `now_us`: while one is pending, it goes on ([`KeyRun::poll`]); else the checks of
    /// [`run_key`] (nothing at all when they fail), then the first two steps, and the settle's end.
    pub fn start(&mut self, facts: &PinFacts, timing: Option<&crate::relays::Timing>, a: &mut impl SeqActuator, now_us: u64) -> Result<KeyProgress, KeyStop> {
        if self.pending() {
            return self.poll(a, now_us);
        }
        let Some(t) = timing else { return Err(KeyStop::FactsPending) };
        if !facts.complete() {
            return Err(KeyStop::FactsPending);
        }
        if !within_key_latency(facts, t) {
            return Err(KeyStop::LatencyOver);
        }
        let Some(settle) = key_settle_us(facts, t) else { return Err(KeyStop::FactsPending) };
        a.pins_out();
        for s in [KeyStep::BiasAndChainA, KeyStep::TrAndRxAttenuator] {
            if !a.key_step(s) {
                run_unkey(a);
                return Err(KeyStop::Step(s));
            }
        }
        // t_settle counts from the last relay command (TrAndRxAttenuator's T/R lines and chain A's
        // latch), never from before it: the given-up key's T/R lines go back no sooner than that
        // (HIS-07; emu's T-B10-51 on 987f7d80: back 19.989 ms after the command, the time taken
        // before the bias and T/R writes), and the key's Settle step neither.
        let from = a.now_us().map_or(now_us, |t| t.max(now_us));
        self.end_us = from.saturating_add(settle).max(1);
        self.abandoned = false;
        self.poll(a, now_us)
    }

    /// A pass at `now_us` of a pending key: `Pending` before the settle's end; then the remaining
    /// steps, `Keyed`, or a failed step's unkey. Not pending: `Err(FactsPending)`, nothing taken.
    pub fn poll(&mut self, a: &mut impl SeqActuator, now_us: u64) -> Result<KeyProgress, KeyStop> {
        if !self.pending() {
            return Err(KeyStop::FactsPending);
        }
        let end = self.end_us;
        if now_us < end {
            return Ok(KeyProgress::Pending);
        }
        self.end_us = 0;
        for s in [KeyStep::Settle, KeyStep::Send, KeyStep::RfDelay, KeyStep::Rf] {
            if !a.key_step(s) {
                run_unkey(a);
                return Err(KeyStop::Step(s));
            }
        }
        Ok(KeyProgress::Keyed)
    }

    /// Give a pending key up (its request ended, the key rule failed, an unkey or a drop came):
    /// nothing more is taken; the caller unkeys (RF never came on). The settle's end stays readable
    /// for that unkey, so the T/R elements settle before going back (HIS-07).
    pub fn abandon(&mut self) {
        self.abandoned = true;
    }
}

/// Run the unkey sequence: every step of [`UNKEY_ORDER`] in order, then `pins_back`.
pub fn run_unkey(a: &mut impl SeqActuator) {
    for s in UNKEY_ORDER {
        a.unkey_step(s);
    }
    a.pins_back();
}

/// The unkey sequence carried over passes (fw-m2's review of the TX path, F3; A3.9a items 1 and
/// 4): RF off at once, then RF gone (`t_rf_off` after it, or the forward power below `P_rf_off`:
/// the relays' timing, as `run_key` has it) judged at each later pass, and only then SEND released,
/// the T/R lines, the bias and chain A back, the deferred changes and the pins back (HIS 85: no
/// switch back to receive while RF is present). The net task never spins on it. Without an RF
/// step since the last unkey, RF never went on, and the whole sequence runs at once. With RF on
/// and no timing (which no key allows: `run_key` stops at FactsPending without it), the wait is
/// `t_reset_wait`. While it runs, no key may start (the board refuses one).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UnkeyRun {
    since_us: Option<u64>,
    gone: Option<crate::relays::RfGoneBy>,
    /// The bound was reported (once).
    bound_told: bool,
    /// RF off failed while RF was on: it is tried again at each pass. The bias went safe at the
    /// first failure, and RF gone counts from then (A3.9a item 1c, 0131); nothing else moves
    /// until RF is gone (fw-m2's K2: no T/R move under RF).
    rf_off_failed: bool,
    /// The last forward reading since the unkey (fw-m2's K3a): a pass without one goes by it.
    last_mw: Option<u32>,
    /// RF off is still owed past the run (fw-m2's N1 on K2a): the run ended on RF measured gone
    /// with RF off never reaching the FPGA, so the one builder still holds the transmit bits and
    /// a retune would write them again. Tried at each pass until it succeeds (the transmit bits
    /// cleared only then); no key meanwhile.
    rf_off_owed: bool,
}

/// What a pass of [`UnkeyRun::poll`] found.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnkeyPoll {
    /// No unkey waits, or it waits on.
    Waiting,
    /// RF was found gone now, and the sequence ended.
    Ended,
    /// Threshold mode: `t_reset_wait` after the unkey with a reading still at or above `P_rf_off`
    /// (`fwd_mw`): `RF_NOT_KEYED` (A3.9a item 1a; fw-m2's K3). Told once; the run waits on (no T/R
    /// move while RF is present, HIS 85).
    AtBound { fwd_mw: u32 },
}

impl UnkeyRun {
    pub const fn new() -> Self {
        Self { since_us: None, gone: None, bound_told: false, rf_off_failed: false, last_mw: None, rf_off_owed: false }
    }

    /// RF off is still owed from an earlier run (fw-m2's N1): no key until it has succeeded.
    pub fn rf_off_owed(&self) -> bool {
        self.rf_off_owed
    }

    /// An unkey is waiting for RF to be gone.
    pub fn pending(&self) -> bool {
        self.since_us.is_some()
    }

    /// When a pending unkey's RF counts as gone by time at the earliest, µs: `t_rf_off` after its
    /// start (the guard; in threshold mode the time without a reading). `None` with no unkey
    /// pending. The board's safety tick is due then too (session::safety_tick_due; T-A3-76), so
    /// RF gone is judged at once and not up to a tick period later.
    pub fn gone_due_us(&self) -> Option<u64> {
        let (t0, g) = (self.since_us?, self.gone?);
        let t = match g {
            crate::relays::RfGoneBy::Guard { t_rf_off_us } | crate::relays::RfGoneBy::Threshold { t_rf_off_us, .. } => t_rf_off_us,
        };
        Some(t0 + t as u64)
    }

    /// The unkey at `now_us`: RF off now, the rest at once or once RF is gone. `rf_was_on`: the key
    /// sequence reached its RF step since the last unkey. Nothing new while one is pending (a
    /// fault entry during the wait unkeys again: the wait goes on as it was). False when RF off
    /// failed while RF was on (the board raises INTERNAL_ERROR with `rf-off`; A3.9a item 1c, 0131):
    /// the bias goes safe at once ([`SeqActuator::bias_safe`]), RF gone counts from that moment,
    /// and the run tries RF off again at each pass, also past its end (owed). Without RF on, a
    /// failed RF off changes nothing (no transmit bits were set: every unkey of a build whose FPGA
    /// gate is closed).
    /// `settled_us`: a key sequence given up before its RF step, the end of its settle
    /// (`KeyRun::settle_end_us`), which is `t_settle` or more after its T/R step. With RF never on
    /// and P-RF-2's `recommand_before_settled` clear, the T/R elements go back only then (HIS-07;
    /// gate on T-B10-51), the run pending meanwhile.
    pub fn start(&mut self, a: &mut impl SeqActuator, now_us: u64, timing: Option<&crate::relays::Timing>, rf_was_on: bool, settled_us: Option<u64>) -> bool {
        if self.pending() {
            return true;
        }
        let off = a.rf_off();
        if off {
            self.rf_off_owed = false;
        }
        if !rf_was_on {
            if let Some(e) = settled_us.filter(|&e| e > now_us && timing.is_some_and(|t| !t.recommand_before_settled)) {
                self.since_us = Some(now_us);
                self.gone = Some(crate::relays::RfGoneBy::Guard { t_rf_off_us: (e - now_us) as u32 });
                return true;
            }
            self.finish(a);
            return true;
        }
        if !off {
            // A3.9a item 1c (0131): the bias safe at once, before anything else; RF gone counts
            // from here. INTERNAL_ERROR is the board's (the false below).
            a.bias_safe();
        }
        // RF gone counts from RF off done (or the bias safe), never from before it.
        self.since_us = Some(a.now_us().map_or(now_us, |t| t.max(now_us)));
        self.gone = Some(timing.map_or(crate::relays::RfGoneBy::Guard { t_rf_off_us: crate::relays::T_RESET_WAIT_US as u32 }, |t| t.rf_gone));
        self.rf_off_failed = !off;
        off
    }

    /// A pass at `now_us` with the forward power `fwd_mw` of the last sample. In threshold mode RF
    /// is gone below `P_rf_off`; with no reading since the unkey (the sensor lost), `t_rf_off`
    /// after the unkey, the measured decay bound (spec 7421728; 0116; the missing reading is its
    /// own fault, SENSOR_IMPLAUSIBLE, raised by the plausibility check, not here). A pass without
    /// a reading after one since the unkey goes by that last reading: one sample without a
    /// reading never ends the wait while the last one was at or above `P_rf_off` (fw-m2's K3a).
    /// With a reading at or above `P_rf_off` at `t_reset_wait`, [`UnkeyPoll::AtBound`] is told
    /// once and the run waits on (fw-m2's K3).
    pub fn poll(&mut self, a: &mut impl SeqActuator, now_us: u64, fwd_mw: Option<u32>) -> UnkeyPoll {
        let (Some(t0), Some(g)) = (self.since_us, self.gone) else {
            // RF off owed past an ended run (fw-m2's N1): tried again until it succeeds.
            if self.rf_off_owed && a.rf_off() {
                self.rf_off_owed = false;
            }
            return UnkeyPoll::Waiting;
        };
        if fwd_mw.is_some() {
            self.last_mw = fwd_mw;
        }
        let reading = self.last_mw;
        // A failed RF off is tried again at each pass (A3.9a item 1c: it stays owed). The bias went
        // safe at the first failure, and RF gone counts from that moment (`since_us`, 0131): in
        // guard mode `t_rf_off` after it, in threshold mode a reading below `P_rf_off` (fw-m2's
        // K2a), never the sensor-lost rule, which needs RF off done. A later success moves
        // nothing: RF gone already counts from the earlier moment.
        let failing = self.rf_off_failed && !a.rf_off();
        if !failing {
            self.rf_off_failed = false;
        }
        let gone = match g {
            crate::relays::RfGoneBy::Guard { t_rf_off_us } => now_us >= t0 + t_rf_off_us as u64,
            crate::relays::RfGoneBy::Threshold { p_rf_off_mw, t_rf_off_us } => match reading {
                Some(p) => p < p_rf_off_mw,
                None => !failing && now_us >= t0 + t_rf_off_us as u64,
            },
        };
        if gone {
            self.finish(a);
            if failing {
                // RF off is still owed: the builder keeps the transmit bits until it succeeds,
                // and no key (so no transmit-enable write) is taken meanwhile (fw-m2's N1).
                self.rf_off_owed = true;
            }
            return UnkeyPoll::Ended;
        }
        if let (Some(p), false) = (reading, self.bound_told)
            && now_us >= t0 + crate::relays::T_RESET_WAIT_US
        {
            self.bound_told = true;
            return UnkeyPoll::AtBound { fwd_mw: p };
        }
        UnkeyPoll::Waiting
    }

    fn finish(&mut self, a: &mut impl SeqActuator) {
        for s in UNKEY_ORDER.iter().skip(1) {
            a.unkey_step(*s);
        }
        a.pins_back();
        *self = Self::new();
    }
}

/// The board's side of a key step's 0x01 frame write (fw-m2's integration check, I2): the DDC0
/// reader and the bus write. The key steps' FPGA writes (`KeyStep::FpgaTxEnable`,
/// `UnkeyStep::RfOff`) share the FPGA bus with the DRDY reads.
pub trait FrameBus {
    /// Whether the DDC0 reader is on.
    fn reader_on(&self) -> bool;
    /// The reader off: the DRDY line masked; a read in progress has ended when this returns (the
    /// reader is an interrupt, the caller thread mode). It stays off: the DDC0 pass turns it on
    /// again at its next pass, as after any reader stop, and so sees the gap (fw-m2's K1).
    fn reader_stop(&mut self);
    /// The frame on the bus (command 0x01); false if the bus refused it.
    fn write(&mut self, frame: &[u8; 24]) -> bool;
}

/// A key step's 0x01 frame (`frame`: the one builder's, `rx_frame::ConfigFrame`) on the bus with
/// the DDC0 reader stopped first, so no DRDY read shares the bus with the write (fw-m2's I2). The
/// reader is left off: the DDC0 pass restarts it at its next pass and, finding it off with DDC0
/// running, drops the partial packet and skips at least one number, without byte 30 bit 0 (ddc's
/// `reader_was_off`): a key or unkey's own FPGA write is a planned discard (spec 7421728; A3.9a
/// item 4, B11.7; fw-m2's K1). Restarting it here would hide the gap from the DDC0 pass. False,
/// and nothing on the bus and the reader untouched, without a frame (the builder refused: no bits
/// in the HIS today).
pub fn write_key_frame(bus: &mut impl FrameBus, frame: Option<[u8; 24]>) -> bool {
    let Some(f) = frame else { return false };
    if bus.reader_on() {
        bus.reader_stop();
    }
    bus.write(&f)
}

/// Wait for `done`, bounded by `late`: true as soon as `done()` holds; false only when `done()`
/// does not hold on a read made after a `late()` that said the bound had passed. `late` is read
/// before `done` on each round, so a preemption between the two (DRDY, the TX path check) can make
/// the wait end later but never fail it (fw-m2's review of 4a88615, N2): the end-of-transfer waits
/// of board/app/src/spi1.rs and pa_dac.rs.
pub fn bounded_wait(mut late: impl FnMut() -> bool, mut done: impl FnMut() -> bool) -> bool {
    loop {
        let past = late();
        if done() {
            return true;
        }
        if past {
            return false;
        }
    }
}

#[cfg(test)]
mod tests {

    #[derive(Default)]
    struct RecSeq {
        log: std::vec::Vec<std::string::String>,
    }

    impl SeqActuator for RecSeq {
        fn pins_out(&mut self) {
            self.log.push("pins_out".into());
        }
        fn pins_back(&mut self) {
            self.log.push("pins_back".into());
        }
        fn key_step(&mut self, s: KeyStep) -> bool {
            self.log.push(std::format!("{s:?}"));
            false
        }
        fn unkey_step(&mut self, s: UnkeyStep) {
            self.log.push(std::format!("{s:?}"));
        }
        fn bias_safe(&mut self) {
            self.log.push("bias_safe".into());
        }
    }

    const REST: [&str; 5] = ["RfGone", "SendReleased", "TrBiasChainABack", "DeferredApplied", "pins_back"];

    #[test]
    fn the_unkey_turns_rf_off_at_once_and_moves_nothing_back_until_rf_is_gone_f3() {
        let guard = crate::relays::Timing { t_settle_us: 10_000, recommand_before_settled: false, rf_gone: crate::relays::RfGoneBy::Guard { t_rf_off_us: 20_000 } };
        let mut a = RecSeq::default();
        let mut u = UnkeyRun::new();
        u.start(&mut a, 1_000, Some(&guard), true, None);
        assert_eq!(a.log, ["RfOff"], "RF off at once, nothing else");
        assert!(u.pending());
        // A second unkey (a fault entry during the wait) changes nothing.
        u.start(&mut a, 5_000, Some(&guard), true, None);
        assert_eq!(a.log, ["RfOff"]);
        // Guard time: one µs short, nothing; at it, the rest in order and the pins back.
        assert_eq!(u.poll(&mut a, 20_999, None), UnkeyPoll::Waiting);
        assert_eq!(a.log.len(), 1);
        assert_eq!(u.poll(&mut a, 21_000, None), UnkeyPoll::Ended);
        assert_eq!(a.log[1..], REST);
        assert!(!u.pending());
        assert_eq!(u.poll(&mut a, 99_000, None), UnkeyPoll::Waiting, "once ended, nothing more");
        assert_eq!(a.log.len(), 6);
    }

    #[test]
    fn rf_gone_by_threshold_below_p_rf_off_or_t_rf_off_without_a_reading_and_its_bound_told_once_f3_k3() {
        let thr = crate::relays::Timing { t_settle_us: 10_000, recommand_before_settled: false, rf_gone: crate::relays::RfGoneBy::Threshold { p_rf_off_mw: 500, t_rf_off_us: 20_000 } };
        let mut a = RecSeq::default();
        let mut u = UnkeyRun::new();
        u.start(&mut a, 0, Some(&thr), true, None);
        // A reading at P_rf_off: RF is not gone, whatever the time; before t_reset_wait, nothing told.
        assert_eq!(u.poll(&mut a, 30_000, Some(500)), UnkeyPoll::Waiting);
        assert_eq!(u.poll(&mut a, crate::relays::T_RESET_WAIT_US - 1, Some(500)), UnkeyPoll::Waiting);
        // At the bound with it: told once, with the reading; the run waits on (K3, item 1a).
        assert_eq!(u.poll(&mut a, crate::relays::T_RESET_WAIT_US, Some(500)), UnkeyPoll::AtBound { fwd_mw: 500 });
        assert_eq!(u.poll(&mut a, crate::relays::T_RESET_WAIT_US + 1, Some(600)), UnkeyPoll::Waiting, "told once");
        assert!(u.pending());
        assert_eq!(a.log, ["RfOff"]);
        assert_eq!(u.poll(&mut a, 10_000_001, Some(499)), UnkeyPoll::Ended);
        assert_eq!(a.log[1..], REST);
        // The sensor lost (no reading): RF counts as gone t_rf_off after the unkey, P-RF-3's decay
        // bound (spec 7421728), and the sequence goes on; no bound told, no RF_NOT_KEYED.
        let mut a = RecSeq::default();
        let mut u = UnkeyRun::new();
        u.start(&mut a, 7, Some(&thr), true, None);
        assert_eq!(u.poll(&mut a, 7 + 19_999, None), UnkeyPoll::Waiting);
        assert_eq!(u.poll(&mut a, 7 + 20_000, None), UnkeyPoll::Ended);
        assert_eq!(a.log[1..], REST);
    }

    #[test]
    fn a_pass_without_a_reading_after_one_at_p_rf_off_does_not_end_the_wait_k3a() {
        // fw-m2's K3a: the board gives the latest sample's reading, and one sample may come
        // without one. After a reading at or above P_rf_off since the unkey, a pass without a
        // reading goes by that reading: not gone, past t_rf_off too; at t_reset_wait the bound.
        let thr = crate::relays::Timing { t_settle_us: 10_000, recommand_before_settled: false, rf_gone: crate::relays::RfGoneBy::Threshold { p_rf_off_mw: 500, t_rf_off_us: 20_000 } };
        let mut a = RecSeq::default();
        let mut u = UnkeyRun::new();
        u.start(&mut a, 0, Some(&thr), true, None);
        assert_eq!(u.poll(&mut a, 5_000, Some(800)), UnkeyPoll::Waiting);
        assert_eq!(u.poll(&mut a, 30_000, None), UnkeyPoll::Waiting, "one sample without a reading, past t_rf_off");
        assert_eq!(a.log, ["RfOff"], "the T/R lines stay in transmit");
        assert_eq!(u.poll(&mut a, crate::relays::T_RESET_WAIT_US, None), UnkeyPoll::AtBound { fwd_mw: 800 });
        // A reading below P_rf_off ends it.
        assert_eq!(u.poll(&mut a, crate::relays::T_RESET_WAIT_US + 1, Some(10)), UnkeyPoll::Ended);
        assert_eq!(a.log[1..], REST);
        // A reading below P_rf_off, then none: the last reading says gone.
        let mut a = RecSeq::default();
        let mut u = UnkeyRun::new();
        u.start(&mut a, 0, Some(&thr), true, None);
        assert_eq!(u.poll(&mut a, 1_000, Some(800)), UnkeyPoll::Waiting);
        assert_eq!(u.poll(&mut a, 2_000, Some(100)), UnkeyPoll::Ended);
    }

    #[test]
    fn without_an_rf_step_the_whole_unkey_runs_at_once_and_with_no_timing_it_waits_t_reset_wait_f3() {
        let mut a = RecSeq::default();
        let mut u = UnkeyRun::new();
        u.start(&mut a, 0, None, false, None);
        assert_eq!(a.log[..1], ["RfOff"]);
        assert_eq!(a.log[1..], REST);
        assert!(!u.pending());
        let mut a = RecSeq::default();
        u.start(&mut a, 0, None, true, None);
        assert_eq!(u.poll(&mut a, crate::relays::T_RESET_WAIT_US - 1, None), UnkeyPoll::Waiting);
        assert_eq!(u.poll(&mut a, crate::relays::T_RESET_WAIT_US, None), UnkeyPoll::Ended);
        assert_eq!(a.log[1..], REST);
    }

    /// An actuator whose RF off fails `fails` times.
    #[derive(Default)]
    struct FailOff {
        seq: RecSeq,
        fails: u32,
    }

    impl SeqActuator for FailOff {
        fn pins_out(&mut self) {
            self.seq.pins_out();
        }
        fn pins_back(&mut self) {
            self.seq.pins_back();
        }
        fn key_step(&mut self, s: KeyStep) -> bool {
            self.seq.key_step(s)
        }
        fn unkey_step(&mut self, s: UnkeyStep) {
            self.seq.unkey_step(s);
        }
        fn bias_safe(&mut self) {
            self.seq.bias_safe();
        }
        fn rf_off(&mut self) -> bool {
            self.seq.unkey_step(UnkeyStep::RfOff);
            if self.fails > 0 {
                self.fails -= 1;
                return false;
            }
            true
        }
    }

    #[test]
    fn a_failed_rf_off_while_rf_was_on_takes_the_bias_safe_and_rf_gone_counts_from_it_k2_t_a3_80() {
        // A3.9a item 1c (0131): RF off fails at the unkey; the bias goes safe at once, nothing else
        // moves until RF is gone, and in guard mode RF gone is t_rf_off after the bias.
        let guard = crate::relays::Timing { t_settle_us: 10_000, recommand_before_settled: false, rf_gone: crate::relays::RfGoneBy::Guard { t_rf_off_us: 20_000 } };
        let mut a = FailOff { fails: 2, ..Default::default() };
        let mut u = UnkeyRun::new();
        assert!(!u.start(&mut a, 5_000, Some(&guard), true, None), "told: the board raises INTERNAL_ERROR rf-off");
        assert_eq!(a.seq.log, ["RfOff", "bias_safe"], "the bias safe at once, right after the failed RF off");
        // Before t_rf_off from the bias: RF off tried again, nothing else moves.
        assert_eq!(u.poll(&mut a, 24_999, None), UnkeyPoll::Waiting);
        assert_eq!(a.seq.log, ["RfOff", "bias_safe", "RfOff"]);
        // RF off succeeds at 24.999 ms + 1: it moves nothing; RF gone still counts from the bias.
        assert_eq!(u.poll(&mut a, 25_000, None), UnkeyPoll::Ended, "t_rf_off after the bias (5 ms + 20 ms)");
        assert_eq!(a.seq.log[4..], REST);
        assert!(!u.rf_off_owed(), "it succeeded on the last pass");
        // Still failing at t_rf_off after the bias: the rest follows, RF off stays owed.
        let mut a = FailOff { fails: u32::MAX, ..Default::default() };
        let mut u = UnkeyRun::new();
        u.start(&mut a, 0, Some(&guard), true, None);
        assert_eq!(u.poll(&mut a, 19_999, None), UnkeyPoll::Waiting);
        assert_eq!(u.poll(&mut a, 20_000, None), UnkeyPoll::Ended);
        assert_eq!(a.seq.log[a.seq.log.len() - 5..], REST);
        assert!(u.rf_off_owed());
        let bias = a.seq.log.iter().position(|l| l == "bias_safe").unwrap();
        let send = a.seq.log.iter().position(|l| l == "SendReleased").unwrap();
        assert!(bias < send, "the bias safe before SEND is released");
        assert_eq!(a.seq.log.iter().filter(|l| *l == "bias_safe").count(), 1, "once");
        // Without RF on, a failed RF off changes nothing: the whole sequence at once, no bias step
        // (every unkey while the FPGA gate is closed).
        let mut a = FailOff { fails: 1, ..Default::default() };
        let mut u = UnkeyRun::new();
        assert!(u.start(&mut a, 0, Some(&guard), false, None));
        assert_eq!(a.seq.log[1..], REST);
        assert!(!u.rf_off_owed());
        // RF off that succeeds at once: no bias step ahead of RF gone (item 4's order).
        let mut a = FailOff { fails: 0, ..Default::default() };
        let mut u = UnkeyRun::new();
        assert!(u.start(&mut a, 0, Some(&guard), true, None));
        assert_eq!(a.seq.log, ["RfOff"]);
    }

    #[test]
    fn in_threshold_mode_rf_measured_gone_ends_a_failing_rf_off_retry_k2a() {
        let thr = crate::relays::Timing { t_settle_us: 10_000, recommand_before_settled: false, rf_gone: crate::relays::RfGoneBy::Threshold { p_rf_off_mw: 500, t_rf_off_us: 20_000 } };
        let mut a = FailOff { fails: u32::MAX, ..Default::default() };
        let mut u = UnkeyRun::new();
        assert!(!u.start(&mut a, 0, Some(&thr), true, None));
        // RF off keeps failing; readings at or above P_rf_off, or none: the run waits on.
        assert_eq!(u.poll(&mut a, 10_000, Some(800)), UnkeyPoll::Waiting);
        assert_eq!(u.poll(&mut a, 50_000, None), UnkeyPoll::Waiting);
        assert_eq!(u.poll(&mut a, 60_000, Some(500)), UnkeyPoll::Waiting);
        assert!(a.seq.log.iter().all(|l| l == "RfOff" || l == "bias_safe"), "nothing but RF off tried again, after the bias");
        // A reading below P_rf_off: RF is gone, the rest follows although RF off never succeeded.
        assert_eq!(u.poll(&mut a, 70_000, Some(499)), UnkeyPoll::Ended);
        assert_eq!(a.seq.log[a.seq.log.len() - 5..], REST);
        assert!(!u.pending());
        assert!(u.rf_off_owed());
        // Threshold mode with no reading at all: the sensor-lost rule needs RF off done, so the
        // failing retry waits on (item 1c: a reading below P_rf_off); a reading at or above
        // P_rf_off at t_reset_wait is told once (item 1a stays).
        let mut a = FailOff { fails: u32::MAX, ..Default::default() };
        let mut u = UnkeyRun::new();
        u.start(&mut a, 0, Some(&thr), true, None);
        assert_eq!(u.poll(&mut a, 10_000_000, None), UnkeyPoll::Waiting);
        assert!(u.pending());
        let mut a = FailOff { fails: u32::MAX, ..Default::default() };
        let mut u = UnkeyRun::new();
        u.start(&mut a, 0, Some(&thr), true, None);
        assert_eq!(u.poll(&mut a, crate::relays::T_RESET_WAIT_US, Some(900)), UnkeyPoll::AtBound { fwd_mw: 900 });
        assert_eq!(u.poll(&mut a, crate::relays::T_RESET_WAIT_US + 1, Some(900)), UnkeyPoll::Waiting);
    }

    #[test]
    fn rf_off_stays_owed_past_a_run_ended_on_rf_gone_until_it_succeeds_n1() {
        let thr = crate::relays::Timing { t_settle_us: 10_000, recommand_before_settled: false, rf_gone: crate::relays::RfGoneBy::Threshold { p_rf_off_mw: 500, t_rf_off_us: 20_000 } };
        let mut a = FailOff { fails: 4, ..Default::default() };
        let mut u = UnkeyRun::new();
        assert!(!u.rf_off_owed());
        assert!(!u.start(&mut a, 0, Some(&thr), true, None));
        // K2a: RF measured gone ends the run with RF off still failing (two failures so far).
        assert_eq!(u.poll(&mut a, 10_000, Some(100)), UnkeyPoll::Ended);
        assert!(!u.pending());
        assert!(u.rf_off_owed(), "RF off is still owed past the run");
        // Each later pass tries RF off again, and only RF off; owed until it succeeds.
        let n = a.seq.log.len();
        assert_eq!(u.poll(&mut a, 20_000, None), UnkeyPoll::Waiting);
        assert!(u.rf_off_owed());
        assert_eq!(u.poll(&mut a, 30_000, Some(0)), UnkeyPoll::Waiting);
        assert!(u.rf_off_owed());
        assert_eq!(u.poll(&mut a, 40_000, None), UnkeyPoll::Waiting);
        assert!(!u.rf_off_owed(), "cleared on the first success");
        assert_eq!(a.seq.log[n..], ["RfOff", "RfOff", "RfOff"]);
        // Then nothing more is tried.
        assert_eq!(u.poll(&mut a, 50_000, None), UnkeyPoll::Waiting);
        assert_eq!(a.seq.log.len(), n + 3);
        // A later unkey whose RF off succeeds clears it too.
        let mut a = FailOff { fails: 2, ..Default::default() };
        let mut u = UnkeyRun::new();
        u.start(&mut a, 0, Some(&thr), true, None);
        u.poll(&mut a, 10_000, Some(100));
        assert!(u.rf_off_owed());
        assert!(u.start(&mut a, 20_000, Some(&thr), false, None));
        assert!(!u.rf_off_owed());
        // A run that ends with RF off succeeded owes nothing.
        let mut a = FailOff { fails: 0, ..Default::default() };
        let mut u = UnkeyRun::new();
        u.start(&mut a, 0, Some(&thr), true, None);
        assert_eq!(u.poll(&mut a, 10_000, Some(100)), UnkeyPoll::Ended);
        assert!(!u.rf_off_owed());
    }

    #[test]
    fn rf_reached_follows_the_rf_step_until_the_unkey() {
        let mut w = DriveWriter::new();
        assert!(!w.rf_reached());
        w.before_rf();
        assert!(w.rf_reached());
        w.at_unkey();
        assert!(!w.rf_reached());
    }

    #[derive(Default)]
    struct RecBus {
        on: bool,
        log: std::vec::Vec<&'static str>,
        written: std::vec::Vec<[u8; 24]>,
        refuse: bool,
    }

    impl FrameBus for RecBus {
        fn reader_on(&self) -> bool {
            self.on
        }
        fn reader_stop(&mut self) {
            self.on = false;
            self.log.push("stop");
        }
        fn write(&mut self, frame: &[u8; 24]) -> bool {
            assert!(!self.on, "no write while the reader is on");
            self.log.push("write");
            self.written.push(*frame);
            !self.refuse
        }
    }

    #[test]
    fn a_key_step_s_frame_is_written_with_the_ddc0_reader_stopped_and_left_off_for_the_ddc0_pass_i2_k1() {
        let f = [7u8; 24];
        // Reader on: stopped, the frame; the reader stays off, for the DDC0 pass to restart and
        // count the gap as a planned discard (K1). The write's result is the answer.
        let mut b = RecBus { on: true, ..Default::default() };
        assert!(write_key_frame(&mut b, Some(f)));
        assert_eq!((b.log.as_slice(), b.written.as_slice(), b.on), (&["stop", "write"][..], &[f][..], false));
        // A refused write: the same, and says so.
        let mut b = RecBus { on: true, refuse: true, ..Default::default() };
        assert!(!write_key_frame(&mut b, Some(f)));
        assert_eq!((b.log.as_slice(), b.on), (&["stop", "write"][..], false));
        // Reader off: the frame alone; the reader stays off.
        let mut b = RecBus::default();
        assert!(write_key_frame(&mut b, Some(f)));
        assert_eq!((b.log.as_slice(), b.on), (&["write"][..], false));
        // No frame (the builder refused): nothing on the bus, the reader untouched.
        let mut b = RecBus { on: true, ..Default::default() };
        assert!(!write_key_frame(&mut b, None));
        assert_eq!((b.log.len(), b.on), (0, true));
    }

    #[test]
    fn a_preemption_past_the_bound_cannot_fail_a_wait_that_has_ended_n2() {
        use core::cell::Cell;
        // The bound passes while the wait is preempted, and the transfer ends meanwhile: the read
        // after it sees the end, so the wait holds.
        let t = Cell::new(101u32); // already past the bound of 100 at the first time read
        let ended_at = 150;
        let ok = bounded_wait(
            || {
                let late = t.get() > 100;
                t.set(t.get() + 200); // preempted for 200 between the time read and the done read
                late
            },
            || t.get() >= ended_at,
        );
        assert!(ok);
        // Ends before the bound: true at the first read that sees it.
        let n = Cell::new(0);
        assert!(bounded_wait(|| false, || {
            n.set(n.get() + 1);
            n.get() == 3
        }));
        assert_eq!(n.get(), 3);
        // Never ends: false, and only after a done read that followed the late time read.
        let reads = Cell::new(0);
        let t = Cell::new(0u32);
        assert!(!bounded_wait(
            || {
                t.set(t.get() + 10);
                t.get() > 100
            },
            || {
                reads.set(reads.get() + 1);
                false
            }
        ));
        assert_eq!(reads.get(), 11, "one done read per round, the last after the bound");
    }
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
        fn bias_safe(&mut self) {
            self.log.push("bias_safe".into());
        }
    }

    /// Test values only, to run the sequencer: not HIS facts (the TX levels are unknown).
    fn known() -> PinFacts {
        PinFacts { rx_attenuator_tx: Some(()), send: Some(SendLine::Fpga), fpga_tx_enable: Some(FpgaTxEnable { frame_byte: 0, bits: Some(0x01) }), chain_a_oe_per_key: Some(true), bias_settle_us: Some(5_000), ..FACTS }
    }

    /// Simulated P-RF-2 and P-RF-3 (test values only): `t_settle` 10 ms, guard 20 ms.
    fn timing(t_settle_us: u32, t_rf_off_us: u32) -> crate::relays::Timing {
        crate::relays::Timing { t_settle_us, recommand_before_settled: false, rf_gone: crate::relays::RfGoneBy::Guard { t_rf_off_us } }
    }
    const T: Option<&crate::relays::Timing> = Some(&crate::relays::Timing { t_settle_us: 10_000, recommand_before_settled: false, rf_gone: crate::relays::RfGoneBy::Guard { t_rf_off_us: 20_000 } });

    #[test]
    fn this_build_moves_nothing_while_his_question_1_is_open() {
        assert!(!FACTS.complete());
        assert_eq!((FACTS.send, FACTS.rx_attenuator_tx), (None, None));
        assert_eq!(FACTS.fpga_tx_enable, Some(FpgaTxEnable { frame_byte: 0, bits: None }), "byte 0, its bits unknown (HIS 80)");
        let mut a = Rec::default();
        assert_eq!(run_key(&FACTS, T, &mut a), Err(KeyStop::FactsPending));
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
            PinFacts { bias_settle_us: None, ..known() },
        ] {
            let mut a = Rec::default();
            assert_eq!(run_key(&f, T, &mut a), Err(KeyStop::FactsPending));
            assert!(a.log.is_empty());
        }
    }

    #[test]
    fn the_key_order_is_a3_9a_item_4_inside_the_pause() {
        let mut a = Rec::default();
        assert_eq!(run_key(&known(), T, &mut a), Ok(()));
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
            assert_eq!(run_key(&known(), T, &mut a), Err(KeyStop::Step(fail)));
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
    fn each_step_moves_its_pins_once_and_the_unkey_moves_back_all_the_key_moved_s2_1() {
        let all = |m: &[Moves]| -> std::vec::Vec<(Port, u8)> { m.iter().flat_map(|m| m.pins.iter().copied()).collect() };
        let key: std::vec::Vec<Moves> = KEY_ORDER.iter().map(|s| key_moves(*s)).collect();
        let unkey: std::vec::Vec<Moves> = UNKEY_ORDER.iter().map(|s| unkey_moves(*s)).collect();
        // Each pin once in a step, and once over the key sequence.
        for m in key.iter().chain(unkey.iter()) {
            for p in m.pins {
                assert_eq!(m.pins.iter().filter(|q| *q == p).count(), 1, "{p:?}");
            }
        }
        let k = all(&key);
        for p in &k {
            assert_eq!(k.iter().filter(|q| *q == p).count(), 1, "{p:?} once over the key steps");
        }
        // Every pin and bus the key moves, the unkey's TrBiasChainABack moves back.
        let back = unkey_moves(UnkeyStep::TrBiasChainABack);
        for p in &k {
            assert!(back.pins.contains(p), "{p:?} back at the unkey");
        }
        for b in key.iter().flat_map(|m| m.buses.iter()) {
            assert!(*b == Bus::Fpga || back.buses.contains(b), "{b:?} back at the unkey");
        }
        // RF itself is the FPGA's, and only RF and RF off touch the FPGA bus (SEND aside).
        for s in KEY_ORDER {
            assert_eq!(key_moves(s).buses.contains(&Bus::Fpga), s == KeyStep::Rf, "{s:?}");
        }
        for s in UNKEY_ORDER {
            assert_eq!(unkey_moves(s).buses.contains(&Bus::Fpga), s == UnkeyStep::RfOff, "{s:?}");
        }
        // The waits move nothing; SEND's step moves only what send_moves says.
        for s in [KeyStep::Settle, KeyStep::Send, KeyStep::RfDelay] {
            assert_eq!(key_moves(s), NOTHING);
        }
        assert_eq!((unkey_moves(UnkeyStep::RfGone), unkey_moves(UnkeyStep::SendReleased)), (NOTHING, NOTHING));
        // The T/R lines move at TrAndRxAttenuator and nowhere else in the key, so their TX levels
        // apply only there; the bias and chain A first (A3.9a item 4).
        for t in safe_state::TR_LINES {
            let at: std::vec::Vec<KeyStep> = KEY_ORDER.iter().copied().filter(|s| key_moves(*s).pins.contains(&t)).collect();
            assert_eq!(at, [KeyStep::TrAndRxAttenuator], "{t:?}");
        }
        assert!(key_moves(KeyStep::BiasAndChainA).pins.contains(&FACTS.dac_reset));
        assert!(key_moves(KeyStep::BiasAndChainA).pins.contains(&FACTS.chain_a_oe));
        // The ATU latches move only with the deferred changes, after every pin is back (0103).
        for a in safe_state::ATU_STROBES {
            assert!(!k.contains(&a) && !back.pins.contains(&a) && unkey_moves(UnkeyStep::DeferredApplied).pins.contains(&a), "{a:?}");
        }
    }

    /// What the watchdog task's hold check judges unkeyed: `watchdog_checks`, less the pins the
    /// safe state leaves untouched (the chain latches: the board's `rule_holds` passes those at
    /// any level, board/common/src/safe.rs).
    fn holds_a_level(r: &safe_state::PinRule) -> bool {
        safe_state::watchdog_checks(r, false) && r.action != safe_state::Action::LeaveUntouched
    }

    #[test]
    fn the_steps_move_exactly_the_key_sequence_pins_outside_the_tx_path_check_s2_1() {
        assert!(moves_exactly_the_key_sequence_pins(&FACTS));
        // Every moved pin is in the safe state; those the watchdog holds are KEY_SEQUENCE_PINS.
        let moved: std::vec::Vec<(Port, u8)> = KEY_ORDER.iter().flat_map(|s| key_moves(*s).pins.iter().copied()).chain(UNKEY_ORDER.iter().flat_map(|s| unkey_moves(*s).pins.iter().copied())).collect();
        let held = |p: &(Port, u8)| {
            let r = safe_state::rule(p.0, p.1).expect("a moved pin is in the safe state");
            holds_a_level(r)
        };
        let mut watched: std::vec::Vec<(Port, u8)> = moved.iter().copied().filter(held).collect();
        watched.sort_by_key(|p| (p.0 as u8, p.1));
        watched.dedup();
        let mut want = safe_state::KEY_SEQUENCE_PINS.to_vec();
        want.sort_by_key(|p| (p.0 as u8, p.1));
        assert_eq!(watched, want);
        // The const helper agrees with the watchdog's hold check on every safe-state pin.
        for r in safe_state::SAFE_STATE {
            assert_eq!(watched_outside_tx_path((r.port, r.pin)), Some(holds_a_level(r)), "{:?}{}", r.port, r.pin);
        }
        // SEND on a T/R line or on chain A keeps it; on a pin the watchdog holds outside
        // KEY_SEQUENCE_PINS (the power hold, PD12), or outside the safe state, it fails.
        for t in safe_state::TR_LINES {
            assert!(moves_exactly_the_key_sequence_pins(&PinFacts { send: Some(SendLine::Pin(t.0, t.1, true)), ..FACTS }));
        }
        for send in [SendLine::ChainABit(6), SendLine::Fpga] {
            assert!(moves_exactly_the_key_sequence_pins(&PinFacts { send: Some(send), ..FACTS }));
        }
        let hold = safe_state::SAFE_STATE.iter().find(|r| r.what == "power hold").unwrap();
        let pd12 = safe_state::SAFE_STATE.iter().find(|r| r.what.starts_with("unknown output, keep low")).unwrap();
        for r in [hold, pd12] {
            assert!(!moves_exactly_the_key_sequence_pins(&PinFacts { send: Some(SendLine::Pin(r.port, r.pin, true)), ..FACTS }), "{}", r.what);
        }
        let off_table = (safe_state::TR_LINES[0].0, 15);
        assert!(safe_state::rule(off_table.0, off_table.1).is_none());
        assert!(!moves_exactly_the_key_sequence_pins(&PinFacts { send: Some(SendLine::Pin(off_table.0, off_table.1, true)), ..FACTS }));
    }

    #[test]
    fn the_unkey_puts_the_tx_path_pins_and_chain_b_s_enable_back_at_their_safe_levels_s2_2() {
        let w: std::vec::Vec<(Port, u8, bool)> = safe_level_writes(UnkeyStep::TrBiasChainABack).collect();
        // Every TX path pin at the TX path check's safe level, and PH10 high (chain B disabled).
        for t in safe_state::TX_PATH_PINS {
            assert!(w.contains(&t), "{t:?}");
        }
        let b = safe_state::CHAIN_B_OE;
        assert!(w.contains(&(b.0, b.1, true)));
        assert_eq!(w.len(), safe_state::TX_PATH_PINS.len() + 1, "{w:?}");
        // Each at its safe-state level; the latches never written.
        for (p, n, level) in &w {
            let a = safe_state::rule(*p, *n).unwrap().action;
            assert_eq!(a == safe_state::Action::DriveHigh, *level, "{p:?}{n}");
        }
        for l in [safe_state::CHAIN_A_LATCH, safe_state::CHAIN_B_LATCH] {
            assert!(!w.iter().any(|x| (x.0, x.1) == l), "{l:?}");
        }
        // No other unkey step writes a pin.
        for s in UNKEY_ORDER.into_iter().filter(|s| *s != UnkeyStep::TrBiasChainABack) {
            assert_eq!(safe_level_writes(s).count(), 0, "{s:?}");
        }
    }

    #[test]
    fn rf_gone_counts_from_rf_off_done_not_from_before_its_writes_t_a3_81_b() {
        // T-A3-81 (b) on 07d02618: SEND came 29.98 ms after the drive's 0, 20 us under t_rf_off:
        // the run's time was taken before RF off's writes. With a clock, RF gone counts from RF
        // off done: the drive write takes 25 us here, so SEND waits t_rf_off after it.
        struct Slow {
            t: u64,
            log: std::vec::Vec<(UnkeyStep, u64)>,
        }
        impl SeqActuator for Slow {
            fn pins_out(&mut self) {}
            fn pins_back(&mut self) {}
            fn key_step(&mut self, _s: KeyStep) -> bool {
                true
            }
            fn unkey_step(&mut self, s: UnkeyStep) {
                if s == UnkeyStep::RfOff {
                    self.t += 25;
                }
                self.log.push((s, self.t));
            }
            fn bias_safe(&mut self) {}
            fn now_us(&mut self) -> Option<u64> {
                Some(self.t)
            }
        }
        let t = crate::relays::Timing { t_settle_us: 20_000, recommand_before_settled: true, rf_gone: crate::relays::RfGoneBy::Guard { t_rf_off_us: 30_000 } };
        let mut a = Slow { t: 1_000_000, log: std::vec::Vec::new() };
        let mut u = UnkeyRun::new();
        assert!(u.start(&mut a, 1_000_000, Some(&t), true, None));
        let off = a.log.iter().find(|e| e.0 == UnkeyStep::RfOff).unwrap().1;
        assert_eq!(off, 1_000_025, "RF off's writes landed 25 us after the call");
        assert_eq!(u.gone_due_us(), Some(off + 30_000), "RF gone from RF off done");
        a.t = off + 29_999;
        assert_eq!(u.poll(&mut a, off + 29_999, None), UnkeyPoll::Waiting, "not 1 us before t_rf_off after RF off");
        a.t = off + 30_000;
        assert_eq!(u.poll(&mut a, off + 30_000, None), UnkeyPoll::Ended);
        let send = a.log.iter().find(|e| e.0 == UnkeyStep::SendReleased).unwrap().1;
        assert!(send >= off + 30_000, "SEND {send} not before t_rf_off after RF off {off}");
    }

    #[test]
    fn the_settle_counts_from_the_last_relay_command_at_every_tick_phase_his_07_t_b10_51() {
        // T-B10-51 on 987f7d80 (emu, p_rf2_recommand 0): a key given up in its settle moved T and
        // R back 19.989 ms after their command, t_settle 20 ms: the settle's end was taken from the
        // time before the bias and T/R writes. With those writes taking time, at every phase of
        // the call within a tick and on every pass grid: (1) a give-up's T/R lines go back no
        // sooner than t_settle after its own T/R command (P-RF-2's flag clear); (2) a key's
        // Settle, Send and Rf come no sooner than t_settle after the last relay command
        // (TrAndRxAttenuator: the T/R lines, then chain A's latch with bit 7).
        struct Slow {
            t: u64,
            write_us: u64,
            tr_at: Option<u64>,
            log: std::vec::Vec<(std::string::String, u64)>,
        }
        impl SeqActuator for Slow {
            fn pins_out(&mut self) {}
            fn pins_back(&mut self) {}
            fn key_step(&mut self, s: KeyStep) -> bool {
                if matches!(s, KeyStep::BiasAndChainA | KeyStep::TrAndRxAttenuator) {
                    self.t += self.write_us;
                }
                if s == KeyStep::TrAndRxAttenuator {
                    self.tr_at = Some(self.t);
                }
                self.log.push((std::format!("{s:?}"), self.t));
                true
            }
            fn unkey_step(&mut self, s: UnkeyStep) {
                self.log.push((std::format!("{s:?}"), self.t));
            }
            fn bias_safe(&mut self) {}
            fn now_us(&mut self) -> Option<u64> {
                Some(self.t)
            }
        }
        fn at(a: &Slow, step: &str) -> u64 {
            a.log.iter().find(|e| e.0 == step).unwrap_or_else(|| panic!("{step} taken: {:?}", a.log)).1
        }
        let f = known();
        let t = timing(20_000, 30_000);
        assert!(!t.recommand_before_settled, "P-RF-2 forbids a re-command (p_rf2_recommand 0)");
        let settle = key_settle_us(&f, &t).unwrap();
        let t_settle = t.t_settle_us as u64;
        let mut cases = 0;
        for phase in (0..2_000u64).step_by(7) {
            for write_us in [0u64, 5, 11, 300] {
                // Passes at the settle's end (the net task's wake), on a 1 ms and a 2 ms grid.
                for grid in [None, Some(1_000u64), Some(2_000)] {
                    let call = 1_000_000 + phase;
                    // The passes after `from` up to past `due`: the wake at `due` (and 1 us before
                    // it), or every grid point.
                    let passes = |from: u64, due: u64| -> std::vec::Vec<u64> {
                        match grid {
                            None => std::vec![due - 1, due],
                            Some(g) => (1..).map(|k| (from / g + k) * g).take_while(|&p| p <= due + g).collect(),
                        }
                    };
                    // (2) The key.
                    let mut a = Slow { t: call, write_us, tr_at: None, log: std::vec::Vec::new() };
                    let mut r = KeyRun::new();
                    assert_eq!(r.start(&f, Some(&t), &mut a, call), Ok(KeyProgress::Pending));
                    let tr = a.tr_at.unwrap();
                    assert_eq!(tr, call + 2 * write_us);
                    let end = r.settle_end_us().unwrap();
                    assert_eq!(end, tr + settle, "phase {phase} write {write_us}: from the last relay command");
                    for now in passes(tr, end) {
                        a.t = now;
                        if r.poll(&mut a, now) == Ok(KeyProgress::Keyed) {
                            break;
                        }
                        assert!(now < end, "pending past its end at {now}");
                    }
                    for s in ["Settle", "Send", "Rf"] {
                        assert!(at(&a, s) >= tr + t_settle, "phase {phase} write {write_us} grid {grid:?}: {s} at {}, last relay command at {tr}", at(&a, s));
                    }
                    // (1) The give-up: at a pass inside the settle, the unkey holds T/R until
                    // settled, then puts them back.
                    let mut a = Slow { t: call, write_us, tr_at: None, log: std::vec::Vec::new() };
                    let mut r = KeyRun::new();
                    assert_eq!(r.start(&f, Some(&t), &mut a, call), Ok(KeyProgress::Pending));
                    let tr = a.tr_at.unwrap();
                    let give_up = grid.map_or(tr + 1 + phase % 997, |g| (tr / g + 1 + phase % 3) * g);
                    a.t = give_up;
                    r.abandon();
                    let mut u = UnkeyRun::new();
                    assert!(u.start(&mut a, give_up, Some(&t), false, r.settle_end_us()));
                    assert!(u.pending(), "held until settled");
                    let due = u.gone_due_us().unwrap();
                    for now in passes(give_up, due) {
                        a.t = now;
                        u.poll(&mut a, now, None);
                        if !u.pending() {
                            break;
                        }
                        assert!(now < due, "pending past its due at {now}");
                    }
                    assert!(!u.pending());
                    let back = at(&a, "TrBiasChainABack");
                    assert!(back >= tr + t_settle, "phase {phase} write {write_us} grid {grid:?}: T/R back at {back}, commanded at {tr}");
                    cases += 1;
                }
            }
        }
        assert!(cases > 3_000);
        // An actuator without a clock: the time given, as before.
        let mut a = Rec::default();
        let mut r = KeyRun::new();
        assert_eq!(r.start(&f, Some(&t), &mut a, 3_000), Ok(KeyProgress::Pending));
        assert_eq!(r.settle_end_us(), Some(3_000 + settle));
    }

    #[test]
    fn a_pending_unkey_s_rf_gone_is_due_t_rf_off_after_its_start_t_a3_76() {
        assert_eq!(UnkeyRun::new().gone_due_us(), None, "no unkey pending");
        let t = crate::relays::Timing { t_settle_us: 20_000, recommand_before_settled: true, rf_gone: crate::relays::RfGoneBy::Guard { t_rf_off_us: 30_000 } };
        let mut a = RecSeq::default();
        let mut u = UnkeyRun::new();
        assert!(u.start(&mut a, 1_000_300, Some(&t), true, None));
        assert_eq!(u.gone_due_us(), Some(1_030_300));
        assert_eq!(u.poll(&mut a, 1_030_299, None), UnkeyPoll::Waiting, "not before");
        assert_eq!(u.poll(&mut a, 1_030_300, None), UnkeyPoll::Ended, "at the due time, to the us");
        assert_eq!(u.gone_due_us(), None, "ended");
    }

    #[test]
    fn at_the_unkey_chain_a_s_enable_goes_off_last_after_the_three_send_lines_t_a3_75_t_a3_76() {
        // T-A3-75, T-A3-76 on 660a2a4e (emu): PA10 went off with or before PF6, PC7 and PH11, which
        // the bench reads as a relay move in the same write as SEND's release. PA10 is now the
        // step's last write, each T/R line (SEND until P-SYS-8, spec 3f96443e) an earlier one.
        let w: std::vec::Vec<(Port, u8)> = safe_level_writes(UnkeyStep::TrBiasChainABack).map(|(p, n, _)| (p, n)).collect();
        let oe = w.iter().position(|&x| x == safe_state::CHAIN_A_OE).expect("PA10 put back");
        assert_eq!(oe, w.len() - 1, "PA10 last: {w:?}");
        for t in safe_state::TR_LINES {
            assert!(w.iter().position(|&x| x == t).expect("each T/R line put back") < oe, "{t:?} before PA10");
        }
        assert_eq!(w.first(), Some(&safe_state::PA_DAC_RESET), "PB14 low first, as before");
    }

    #[test]
    fn the_drive_code_is_linear_0_to_full_scale_and_monotonic_s2_3() {
        assert_eq!((drive_code(0), drive_code(1), drive_code(128), drive_code(254), drive_code(255)), (0, 4, 514, 1019, DAC_FULL_SCALE));
        for l in 0..255u8 {
            assert!(drive_code(l) < drive_code(l + 1), "{l}");
            // Nearest code: within half a step of the exact value.
            let exact = l as f64 * 1023.0 / 255.0;
            assert!((drive_code(l) as f64 - exact).abs() <= 0.5, "{l}");
        }
        assert_eq!(DRIVE_CHANNEL, 1);
    }

    #[test]
    fn the_drive_law_is_the_same_in_the_release_and_the_measurement_build() {
        // Spec 59e4239: P-PWR-1 is measured in a measurement build and used in a release, through
        // drive_code, so both builds have the same law. build.sh and the full test run this test
        // with and without the feature `measurement`; the values are fixed here, so a law that
        // differed in either build fails it.
        let golden: [(u8, u16); 12] = [(0, 0), (1, 4), (2, 8), (3, 12), (25, 100), (64, 257), (100, 401), (128, 514), (191, 766), (200, 802), (254, 1019), (255, 1023)];
        for (l, c) in golden {
            assert_eq!(drive_code(l), c, "drive level {l}");
        }
        let sum: u32 = (0..=255u8).map(|l| drive_code(l) as u32).sum();
        assert_eq!(sum, 130_944, "every code of the law");
        assert_eq!((DRIVE_CHANNEL, DAC_FULL_SCALE), (1, 1023));
        // No code in this file depends on a cargo feature, the measurement switch included.
        let src = include_str!("keyseq.rs");
        let cfg_feature = ["cfg", "(feature"].concat();
        let cfg_macro = ["cfg", "!(feature"].concat();
        assert!(!src.contains(&cfg_feature) && !src.contains(&cfg_macro), "keyseq.rs has feature-dependent code");
    }

    #[test]
    fn a_failed_drive_write_does_not_count_as_written_t_a3_79_f2() {
        let mut w = DriveWriter::new();
        let c = w.before_rf();
        assert_eq!(c, 0);
        assert_eq!(w.set(128), Some(drive_code(128)));
        w.failed();
        // The same level again: written again, since the failed one does not count.
        assert_eq!(w.set(128), Some(drive_code(128)));
        assert_eq!(w.set(128), None, "once written, no change no write");
        // A failure at the RF step itself: the next set writes even its own code again.
        let mut w = DriveWriter::new();
        w.set(64);
        assert_eq!(w.before_rf(), drive_code(64));
        w.failed();
        assert_eq!(w.set(64), Some(drive_code(64)));
        // The unkey after a failure still writes 0 first.
        w.failed();
        assert_eq!(w.at_unkey(), Some(0));
        assert!(drive_code(255) < FAILED, "no drive code is the failed mark");
    }

    #[test]
    fn dac_channel_1_is_written_only_from_the_rf_step_to_the_unkey_and_0_first_there_s2_3() {
        let mut w = DriveWriter::new();
        // Before the key sequence reaches RF: nothing, whatever the drive given.
        assert_eq!((w.set(200), w.set(255)), (None, None));
        // The RF step: the drive last given, before RF.
        assert_eq!(w.before_rf(), drive_code(255));
        // Keyed: a change is written, the same drive is not.
        assert_eq!(w.set(255), None);
        assert_eq!(w.set(100), Some(drive_code(100)));
        assert_eq!(w.set(100), None);
        assert_eq!(w.set(0), Some(0));
        // The unkey: 0 first, and nothing more until the next RF step.
        assert_eq!(w.at_unkey(), Some(0));
        assert_eq!(w.set(255), None);
        // An unkey with no RF step since the last one writes nothing.
        assert_eq!(w.at_unkey(), None);
        assert_eq!(DriveWriter::new().at_unkey(), None, "every unkey of a build that never keys");
        // A next key with no drive given writes 0 at its RF step.
        assert_eq!(w.before_rf(), 0);
        assert_eq!(w.at_unkey(), Some(0));
    }

    #[test]
    fn the_bias_settle_joins_the_key_latency_and_the_bound_holds_with_it_s2_4() {
        // 0088 item 4, B10.5: t_rf_off + max(t_settle, bias settle) <= 97.75 ms (98.75 less t_step,
        // 0153).
        assert_eq!(FACTS.bias_settle_us, None, "HIS-12 open");
        assert_eq!(key_settle_us(&FACTS, &timing(10_000, 20_000)), None);
        assert!(!within_key_latency(&FACTS, &timing(1, 1)), "unknown bias settle: never within");
        let f = |b: u32| PinFacts { bias_settle_us: Some(b), ..known() };
        // The longer of the two settles.
        assert_eq!(key_settle_us(&f(5_000), &timing(10_000, 0)), Some(10_000));
        assert_eq!(key_settle_us(&f(30_000), &timing(10_000, 0)), Some(30_000));
        // The bound: at it, one below, one above, with the bias the longer and with t_settle.
        let bound = crate::relays::KEY_BUDGET_US as u32;
        for (b, s) in [(40_000, 10_000), (10_000, 40_000)] {
            let rf_off = bound - 40_000;
            assert!(within_key_latency(&f(b), &timing(s, rf_off)));
            assert!(within_key_latency(&f(b), &timing(s, rf_off - 1)));
            assert!(!within_key_latency(&f(b), &timing(s, rf_off + 1)), "{b} {s}");
        }
        // A bias settle that pushes timing within B10.5 alone over the bound.
        let t = timing(10_000, 80_000);
        assert!(t.within_key_latency());
        assert!(within_key_latency(&f(17_750), &t) && !within_key_latency(&f(17_751), &t));
        // run_key: without a timing, or over the bound, nothing moves.
        let mut a = Rec::default();
        assert_eq!(run_key(&known(), None, &mut a), Err(KeyStop::FactsPending));
        assert_eq!(run_key(&f(17_751), Some(&t), &mut a), Err(KeyStop::LatencyOver));
        assert!(a.log.is_empty(), "{:?}", a.log);
        assert_eq!(run_key(&f(17_750), Some(&t), &mut a), Ok(()));
    }

    #[test]
    fn a_tx_state_s_chain_a_frame_is_its_filter_bit_alone_with_bit_7_clear_s2_5() {
        use crate::relays::PathState;
        let bits = [Some(0), Some(6), Some(7), None];
        assert_eq!(chain_a_frame(PathState::Tx(0), &bits), Some(0x01));
        assert_eq!(chain_a_frame(PathState::Tx(1), &bits), Some(0x40));
        assert_eq!(chain_a_frame(PathState::Tx(2), &bits), None, "bit 7 is the T/R bit, never a filter");
        assert_eq!(chain_a_frame(PathState::Tx(3), &bits), None, "not known");
        assert_eq!(chain_a_frame(PathState::Tx(4), &bits), None, "no such band");
        assert_eq!(chain_a_frame(PathState::Rx(0), &bits), None, "receive: chain A not written");
        for n in 0..=6u8 {
            let f = chain_a_frame(PathState::Tx(0), &[Some(n)]).unwrap();
            assert_eq!((f.count_ones(), f & 0x80), (1, 0), "bit {n}");
        }
    }

    #[test]
    fn the_pa_dac_word_is_his_85_s_reverse_low_format_with_two_padding_bits() {
        // HIS 85 (5c3fc6ce): channel 1 is 0x20 | (code >> 8), then code & 0xFF.
        assert_eq!(pa_dac_word(DRIVE_CHANNEL, 0), Some([0x20, 0x00]));
        assert_eq!(pa_dac_word(DRIVE_CHANNEL, 1023), Some([0x23, 0xFF]));
        assert_eq!(pa_dac_word(1, 0x155), Some([0x21, 0x55]));
        // On the wire after the two 0 bits: the address LSB first, then data bits 9 to 0.
        for ch in 1..=8u8 {
            for code in [0u16, 1, 0x2AA, 0x155, 1023] {
                let [a, b] = pa_dac_word(ch, code).unwrap();
                let bits: std::vec::Vec<u8> = (0..16).map(|i| if i < 8 { a >> (7 - i) & 1 } else { b >> (15 - i) & 1 }).collect();
                assert_eq!(&bits[..2], &[0, 0], "padding");
                let addr: std::vec::Vec<u8> = (0..4).map(|i| ch >> i & 1).collect();
                assert_eq!(&bits[2..6], &addr[..], "address LSB first, channel {ch}");
                let data: std::vec::Vec<u8> = (0..10).rev().map(|i| (code >> i & 1) as u8).collect();
                assert_eq!(&bits[6..], &data[..], "data MSB first, code {code}");
            }
        }
        // The bias channels and nothing that selects no output or a test output.
        assert!(FACTS.bias_channels.iter().all(|c| pa_dac_word(*c, 0).is_some()));
        for ch in [0u8, 9, 10, 11, 15, 255] {
            assert_eq!(pa_dac_word(ch, 0), None, "channel {ch}");
        }
        assert_eq!(pa_dac_word(1, 1024), None);
    }

    #[test]
    fn a_key_may_follow_only_a_latched_tx_frame_and_every_new_state_clears_it_s2_5() {
        use crate::relays::PathState;
        let bits = [Some(3), None];
        let mut l = ChainALatch::new();
        assert!(!l.may_key(), "nothing latched at start");
        assert_eq!(l.on_state(PathState::Tx(0), &bits), Some(0x08));
        assert!(!l.may_key(), "not before the board reports it");
        l.latched(true);
        assert!(l.may_key());
        // A failed transfer: refused.
        assert_eq!(l.on_state(PathState::Tx(0), &bits), Some(0x08));
        l.latched(false);
        assert!(!l.may_key());
        // A receive state, or a band whose bit is unknown: no frame, refused.
        l.on_state(PathState::Tx(0), &bits);
        l.latched(true);
        assert_eq!(l.on_state(PathState::Rx(1), &bits), None);
        assert!(!l.may_key());
        assert_eq!(l.on_state(PathState::Tx(1), &bits), None);
        assert!(!l.may_key());
    }

    #[test]
    fn a_key_run_settles_over_passes_never_in_a_spin_and_keeps_run_keys_order_f2() {
        // fw's F2: the first two steps at once, then Pending until t_settle (or the bias settle,
        // the longer) has passed, then the rest; the steps' order is run_key's.
        let f = known();
        let t = timing(10_000, 20_000);
        let settle = key_settle_us(&f, &t).unwrap();
        let mut a = Rec::default();
        let mut r = KeyRun::new();
        assert!(!r.pending());
        assert_eq!(r.start(&f, Some(&t), &mut a, 1_000), Ok(KeyProgress::Pending));
        assert!(r.pending());
        assert_eq!(r.settle_end_us(), Some(1_000 + settle), "the net task wakes then (K2)");
        assert_eq!(a.log, ["pins_out", "BiasAndChainA", "TrAndRxAttenuator"]);
        // Passes before the settle's end take nothing.
        assert_eq!(r.poll(&mut a, 1_000 + settle - 1), Ok(KeyProgress::Pending));
        assert_eq!(r.start(&f, Some(&t), &mut a, 1_000 + settle - 1), Ok(KeyProgress::Pending), "a key while pending goes on, nothing new");
        assert_eq!(a.log.len(), 3);
        assert_eq!(r.poll(&mut a, 1_000 + settle), Ok(KeyProgress::Keyed));
        assert!(!r.pending());
        let order: std::vec::Vec<std::string::String> = KEY_ORDER.iter().map(|s| std::format!("{s:?}")).collect();
        assert_eq!(a.log[1..], order[..], "run_key's order");
        // Not pending: poll takes nothing.
        assert_eq!(r.poll(&mut a, u64::MAX), Err(KeyStop::FactsPending));
        assert_eq!(a.log.len(), 7);
    }

    #[test]
    fn a_key_run_unkeys_at_a_failed_step_and_abandon_leaves_the_unkey_to_the_caller_f2() {
        let f = known();
        let t = timing(10_000, 20_000);
        // A step that fails after the settle: the whole unkey at once.
        let mut a = Rec { fail_at: Some(KeyStep::Send), ..Default::default() };
        let mut r = KeyRun::new();
        assert_eq!(r.start(&f, Some(&t), &mut a, 0), Ok(KeyProgress::Pending));
        assert_eq!(r.poll(&mut a, u64::MAX), Err(KeyStop::Step(KeyStep::Send)));
        assert_eq!(a.log.last().map(|s| s.as_str()), Some("pins_back"));
        assert!(!r.pending());
        // A step that fails before the settle: the same, no pending run left.
        let mut a = Rec { fail_at: Some(KeyStep::TrAndRxAttenuator), ..Default::default() };
        let mut r = KeyRun::new();
        assert_eq!(r.start(&f, Some(&t), &mut a, 0), Err(KeyStop::Step(KeyStep::TrAndRxAttenuator)));
        assert!(!r.pending());
        assert_eq!(a.log.last().map(|s| s.as_str()), Some("pins_back"));
        // Given up while pending: nothing more is taken; the caller's unkey follows.
        let mut a = Rec::default();
        let mut r = KeyRun::new();
        r.start(&f, Some(&t), &mut a, 0).unwrap();
        r.abandon();
        assert!(!r.pending());
        assert_eq!(r.poll(&mut a, u64::MAX), Err(KeyStop::FactsPending));
        assert_eq!(a.log, ["pins_out", "BiasAndChainA", "TrAndRxAttenuator"]);
        // The checks fail: nothing at all, as run_key.
        let mut a = Rec::default();
        assert_eq!(KeyRun::new().start(&FACTS, Some(&t), &mut a, 0), Err(KeyStop::FactsPending));
        assert_eq!(KeyRun::new().start(&f, None, &mut a, 0), Err(KeyStop::FactsPending));
        assert!(a.log.is_empty());
    }

    #[test]
    fn the_key_frame_sets_the_t_r_bit_only_on_a_latched_tx_frame_and_the_unkey_frame_clears_it() {
        use crate::relays::PathState;
        let bits = [Some(3), None];
        let mut l = ChainALatch::new();
        assert_eq!((l.key_frame(7), l.unkey_frame(7)), (None, None), "nothing at start");
        l.on_state(PathState::Tx(0), &bits);
        assert_eq!(l.key_frame(7), None, "not before the board reports it latched");
        assert_eq!(l.unkey_frame(7), Some(0x08));
        l.latched(true);
        assert_eq!(l.key_frame(7), Some(0x88), "bit 7 set, the band's bit kept");
        assert_eq!(l.unkey_frame(7), Some(0x08), "bit 7 clear");
        l.latched(false);
        assert_eq!(l.key_frame(7), None, "a failed transfer: no key frame");
        l.on_state(PathState::Rx(1), &bits);
        l.latched(true);
        assert_eq!((l.key_frame(7), l.unkey_frame(7)), (None, None), "a receive state holds no TX frame");
    }

    #[test]
    fn each_key_step_writes_only_its_own_pins_the_bias_reset_released_pa10_low_and_the_t_r_lines_at_tx() {
        let f = PinFacts { rx_attenuator_tx: Some(()), send: Some(SendLine::Fpga), fpga_tx_enable: Some(FpgaTxEnable { frame_byte: 0, bits: Some(0x01) }), chain_a_oe_per_key: Some(true), bias_settle_us: Some(1_000), ..FACTS };
        for s in KEY_ORDER {
            for (p, n, high) in key_level_writes(&f, s) {
                assert!(key_moves(s).pins.contains(&(p, n)), "{s:?} writes P{p:?}{n}, not one of its pins");
                // Each write leaves the pin's safe level: what the unkey puts back.
                let safe = safe_state::rule(p, n).map(|r| r.action);
                assert!(matches!((safe, high), (Some(safe_state::Action::DriveLow), true) | (Some(safe_state::Action::DriveHigh), false)), "{s:?}: P{p:?}{n} to {high}, its safe level {safe:?}");
            }
        }
        let bias: std::vec::Vec<_> = key_level_writes(&f, KeyStep::BiasAndChainA).collect();
        assert_eq!(bias, [(f.dac_reset.0, f.dac_reset.1, true), (f.chain_a_oe.0, f.chain_a_oe.1, false)], "PB14 released, PA10 enabled");
        let tr: std::vec::Vec<_> = key_level_writes(&f, KeyStep::TrAndRxAttenuator).collect();
        let levels = f.tr_tx_levels.unwrap();
        assert_eq!(tr, (0..4).map(|i| (safe_state::TR_LINES[i].0, safe_state::TR_LINES[i].1, levels[i])).collect::<std::vec::Vec<_>>());
        for s in [KeyStep::Settle, KeyStep::Send, KeyStep::RfDelay, KeyStep::Rf] {
            assert_eq!(key_level_writes(&f, s).count(), 0, "{s:?} moves no pin");
        }
        // The unkey puts every one of them back (TrBiasChainABack's safe levels).
        let back: std::vec::Vec<_> = safe_level_writes(UnkeyStep::TrBiasChainABack).map(|(p, n, _)| (p, n)).collect();
        for s in KEY_ORDER {
            for (p, n, _) in key_level_writes(&f, s) {
                assert!(back.contains(&(p, n)), "P{p:?}{n} not put back at the unkey");
            }
        }
    }

    #[test]
    fn a_pin_no_step_moves_is_looked_for_through_every_key_and_unkey_step_boundary() {
        // Boundary mutation (keyseq.rs, the UNKEY_ORDER loop of moved_by_a_step, < to <=): every
        // pin of KEY_SEQUENCE_PINS is found before the loop's end, so only a pin no step moves
        // runs it to the last index. PD12 (the safe state's "unknown output") and the power hold
        // are moved by no step, with or without a SEND pin; a T/R line as SEND is found.
        let unknown = safe_state::SAFE_STATE.iter().find(|r| r.what.starts_with("unknown output, keep low")).unwrap();
        let hold = safe_state::SAFE_STATE.iter().find(|r| r.what == "power hold").unwrap();
        for r in [unknown, hold] {
            assert!(!moved_by_a_step((r.port, r.pin), None), "{}", r.what);
            assert!(!moved_by_a_step((r.port, r.pin), Some(SendLine::Fpga)), "{}", r.what);
        }
        let tr = safe_state::TR_LINES[1];
        assert!(moved_by_a_step(tr, None), "a T/R line moves at TrAndRxAttenuator");
        let (p, n) = (unknown.port, unknown.pin);
        assert!(moved_by_a_step((p, n), Some(SendLine::Pin(p, n, true))), "SEND's own pin");
        for k in safe_state::KEY_SEQUENCE_PINS {
            assert!(moved_by_a_step(k, None), "{k:?}");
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
