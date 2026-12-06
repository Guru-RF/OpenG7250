// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The board's outputs of `RF_PATH_TEST` (0125 (a); Annex P "Measurement build"): SPI1 chain A
//! and the T/R lines, unkeyed. A measurement build only (feature `measurement`); a release has
//! neither this module nor SPI1. The rules (statuses, the test state and its ends) are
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
use embassy_stm32::mode::Blocking;
use embassy_stm32::spi::{BitOrder, Config, MODE_0, Spi};
use embassy_stm32::time::Hertz;
use g7250_board::safe;
use g7250_radio::rf_path_test::{Pins, Sequencer};
use g7250_safety::safe_state::{ATU_STROBES, CHAIN_A_LATCH, CHAIN_A_OE, TR_LINES, TX_PATH_PINS};

/// The T/R lines' transmit levels, in the order of [`TR_LINES`] ([HIS] HIS 85 "Keying":
/// PF4 low; PF6, PC7, PH11 high; PROBABLE).
const TR_TX_LEVELS: [bool; 4] = [false, true, true, true];

/// The T/R lines' receive levels, in the same order ([HIS] HIS 85: VERIFIED; the safe state's).
const TR_RX_LEVELS: [bool; 4] = [true, false, false, false];

/// SPI1's clock: the HIS gives no rate; 1 MHz is well inside any 74HC595-kind part.
const SPI1_HZ: u32 = 1_000_000;

/// SPI1 and the pins; the order of their changes is g7250_radio::rf_path_test::Sequencer's
/// (host-tested).
pub struct Board {
    spi: Spi<'static, Blocking, embassy_stm32::spi::mode::Master>,
}

/// The outputs of `RF_PATH_TEST`.
pub type RfPath = Sequencer<Board>;

impl Board {
    /// SPI1 transmit-only, mode 0, MSB first, 8-bit frames ([HIS] HIS 85). Its kernel clock is
    /// per_ck (HSI; main.rs clock_config in a measurement build). PA11 is driven high, its idle
    /// level, from its reset state; PA10 is still high (the safe state), so an edge there drives
    /// nothing, and every test state latches 0x00 first.
    pub fn new(
        spi1: embassy_stm32::Peri<'static, embassy_stm32::peripherals::SPI1>,
        sck: embassy_stm32::Peri<'static, embassy_stm32::peripherals::PG11>,
        mosi: embassy_stm32::Peri<'static, embassy_stm32::peripherals::PD7>,
    ) -> Self {
        let mut c = Config::default();
        c.mode = MODE_0;
        c.bit_order = BitOrder::MsbFirst;
        c.frequency = Hertz(SPI1_HZ);
        let spi = Spi::new_blocking_txonly(spi1, sck, mosi, c);
        safe::drive(CHAIN_A_LATCH.0, CHAIN_A_LATCH.1, true);
        Board { spi }
    }
}

impl Pins for Board {
    fn pb14_judged_only(&mut self, on: bool) {
        safe::set_rf_path_test(on);
    }

    fn chain_a_enabled(&mut self, on: bool) {
        // PA10 active low.
        safe::drive(CHAIN_A_OE.0, CHAIN_A_OE.1, !on);
    }

    fn chain_a(&mut self, frame: u8) {
        let _ = self.spi.blocking_write(&[frame]);
        // The last bit has left SPI1 (TXC), whatever end-of-transfer wait the driver made.
        let mut n = 0u32;
        while !embassy_stm32::pac::SPI1.sr().read().txc() && n < 100_000 {
            n += 1;
        }
        // One rising edge of PA11, idle high.
        safe::drive(CHAIN_A_LATCH.0, CHAIN_A_LATCH.1, false);
        cortex_m::asm::delay(64); // 1 us at 64 MHz
        safe::drive(CHAIN_A_LATCH.0, CHAIN_A_LATCH.1, true);
    }

    fn atu_latch(&mut self, i: usize, value: u8) {
        // 0127 (a): one byte on SPI1, then one strobe pulse (active low, rising edge latches;
        // [HIS] HIS 85 "ATU latch frames"), directly after it, nothing else on SPI1 between. The
        // strobe ends inactive (high), as the safe state holds it. Unkeyed, PB14 held: no RF
        // drive while the relays switch.
        let Some(&(port, pin)) = ATU_STROBES.get(i) else { return };
        let _ = self.spi.blocking_write(&[value]);
        let mut n = 0u32;
        while !embassy_stm32::pac::SPI1.sr().read().txc() && n < 100_000 {
            n += 1;
        }
        safe::drive(port, pin, false);
        cortex_m::asm::delay(64); // 1 us at 64 MHz
        safe::drive(port, pin, true);
    }

    fn tr_lines(&mut self, tx: bool) {
        let levels = if tx { TR_TX_LEVELS } else { TR_RX_LEVELS };
        for (&(port, pin), high) in TR_LINES.iter().zip(levels) {
            safe::drive(port, pin, high);
        }
    }

    fn tx_path_safe(&mut self) {
        for (port, pin, high) in TX_PATH_PINS {
            safe::drive(port, pin, high);
        }
    }

    fn now_us(&mut self) -> u64 {
        embassy_time::Instant::now().as_micros()
    }
}

/// SPI1 for the outputs, from main to the network task (which runs the management server).
static SLOT: crate::once::Once<RfPath> = crate::once::Once::new();
static HANDOFF: Mutex<RefCell<Option<&'static mut RfPath>>> = Mutex::new(RefCell::new(None));

/// At start (main): SPI1 and its pins to the outputs.
pub fn install(
    spi1: embassy_stm32::Peri<'static, embassy_stm32::peripherals::SPI1>,
    sck: embassy_stm32::Peri<'static, embassy_stm32::peripherals::PG11>,
    mosi: embassy_stm32::Peri<'static, embassy_stm32::peripherals::PD7>,
) {
    let r = SLOT.init(Sequencer::new(Board::new(spi1, sck, mosi)));
    free(|cs| *HANDOFF.borrow(cs).borrow_mut() = Some(r));
}

/// The outputs, once (the network task).
pub fn take() -> Option<&'static mut RfPath> {
    free(|cs| HANDOFF.borrow(cs).borrow_mut().take())
}
