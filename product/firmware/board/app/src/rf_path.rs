// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The board's outputs of `RF_PATH_TEST` (0125 (a); Annex P "Measurement build"): SPI1 chain A
//! and the T/R lines, unkeyed. A measurement build only (feature `measurement`); a release has
//! not this module. SPI1 itself is crate::spi1's, its one owner in every build. The rules (statuses, the test state and its ends) are
//! g7250_radio::rf_path_test's; this module drives the pins ([HIS] HIS 85 at `1a0f173`).
//!
//! - Chain A: one byte, MSB first, SPI1 mode 0 (SCK PG11, MOSI PD7, AF5); the outputs take it on
//!   a rising edge of the latch PA11, idle high. PA11 rises only directly after a chain A frame,
//!   once its last bit has left SPI1, with no other SPI1 transfer between (SCK and MOSI are shared
//!   with chain B and the ATU latches; HIS 85 "SPI1").
//! - PA10 (chain A's output enable, active low) stays high until a frame with bit 7 clear has
//!   been latched: a test state first latches 0x00 with PA10 high, then enables (HIS 85, and its
//!   radio checks: chain A cleared with PA10 high first).
//! - The T/R lines at their receive levels (PF4 high; PF6, PC7, PH11 low; VERIFIED) or their
//!   transmit levels (PF4 low; PF6, PC7, PH11 high; PROBABLE) (HIS 85 "Keying").
//! - PB14 (the PA DAC's RESET) is never touched: held low, drive and bias at VrefL, the whole
//!   time. The TX path check judges it and the bias channels alone while the state stands
//!   (g7250_board::safe::set_rf_path_test).
//! - 0127 (a), the 5-byte form: after chain A, the ATU latches PD13, PG2, PG5, one byte each on
//!   SPI1 (MSB first, mode 0) and one pulse of its strobe (inactive high, rising edge latches),
//!   directly after that byte. No safe value is known, so none is restored at the end; the
//!   strobes stay inactive (HIS 85 "ATU latch frames"). The values are written as given.
//! - The end: PA10 high first (all of chain A's outputs off), chain A cleared (0x00 latched), the
//!   T/R lines at their receive levels, PB14 last (Table A3-6b order, `TX_PATH_PINS`).

use core::cell::RefCell;
use cortex_m::interrupt::{Mutex, free};
use g7250_board::safe;
use g7250_radio::rf_path_test::{Pins, Sequencer};

/// The pins of `RF_PATH_TEST`, over SPI1 (crate::spi1, the one owner of SPI1 and its pins in
/// every build: a byte and its latch pulse in one section under its thread-mode lock). The order of their changes
/// is g7250_radio::rf_path_test::Sequencer's (host-tested).
pub struct Board;

/// The outputs of `RF_PATH_TEST`.
pub type RfPath = Sequencer<Board>;

impl Board {
    /// PA11 is driven high, its idle level, from its reset state; PA10 is still high (the safe
    /// state), so an edge there drives nothing, and every test state latches 0x00 first. `None`
    /// if the 0x00 could not be shifted out (SPI1 refused: its kernel clock mux not as main.rs set
    /// it, or TXC late): then PA11 gets no edge, which would latch chain A's unknown power-on
    /// content (bit 7 perhaps set), and RF_PATH_TEST stays off (fw-m2's R1 on a0558f5b).
    pub fn new() -> Option<Self> {
        // 0x00 shifted out first, so that even the first rising edge of PA11 (from its reset
        // state to idle high) latches a known frame with bit 7 clear (fw-m2's review, point 3).
        if !crate::spi1::shift_then(0x00, || {}) {
            return None;
        }
        safe::rf_path_chain_a_latch(true);
        Some(Board)
    }
}

impl Pins for Board {
    fn pb14_judged_only(&mut self, on: bool) {
        safe::set_rf_path_test(on);
    }

    fn chain_a_enabled(&mut self, on: bool) {
        safe::rf_path_chain_a_enabled(on);
    }

    fn chain_a(&mut self, frame: u8) -> bool {
        // Once the last bit has left SPI1 (TXC), one rising edge of PA11 (idle high), with no
        // other SPI1 transfer between; if the transfer did not end, no edge (the Sequencer
        // disables chain A).
        crate::spi1::shift_then(frame, || {
            safe::rf_path_chain_a_latch(false);
            cortex_m::asm::delay(64); // 1 us at 64 MHz
            safe::rf_path_chain_a_latch(true);
        })
    }

    fn atu_latch(&mut self, i: usize, value: u8) -> bool {
        // 0127 (a): one byte on SPI1, then one strobe pulse (active low, rising edge latches;
        // [HIS] HIS 85 "ATU latch frames"), directly after it, nothing else on SPI1 between. The
        // strobe ends inactive (high), as the safe state holds it. Unkeyed, PB14 held: no RF
        // drive while the relays switch.
        i < 3
            && crate::spi1::shift_then(value, || {
                safe::rf_path_atu_strobe(i, false);
                cortex_m::asm::delay(64); // 1 us at 64 MHz
                safe::rf_path_atu_strobe(i, true);
            })
    }

    fn tr_lines(&mut self, tx: bool) {
        safe::rf_path_tr_lines(tx);
    }

    fn tx_path_safe(&mut self) {
        safe::rf_path_tx_path_safe();
    }

    fn now_us(&mut self) -> u64 {
        crate::now().as_micros()
    }
}

/// The outputs, from main to the network task (which runs the management server).
static SLOT: crate::once::Once<RfPath> = crate::once::Once::new();
static HANDOFF: Mutex<RefCell<Option<&'static mut RfPath>>> = Mutex::new(RefCell::new(None));

/// At start (main), after crate::spi1::install: the outputs. Without chain A's 0x00 shifted
/// out ([`Board::new`] `None`) none: RF_PATH_TEST then answers 16 as without outputs
/// (g7250_radio::mgmt), and the start says why.
pub fn install() {
    let Some(b) = Board::new() else {
        g7250_board::println!("app: RF_PATH_TEST off: chain A's 0x00 not shifted out on SPI1 (refused), so PA11 given no edge");
        return;
    };
    let r = SLOT.init(Sequencer::new(b));
    free(|cs| *HANDOFF.borrow(cs).borrow_mut() = Some(r));
}

/// The outputs, once (the network task).
pub fn take() -> Option<&'static mut RfPath> {
    free(|cs| HANDOFF.borrow(cs).borrow_mut().take())
}
