// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! SPI1, the one owner in every build ([HIS] HIS 85 "SPI1"; M4 S2-5): transmit-only, mode 0, MSB
//! first, 8-bit frames, SCK PG11 and MOSI PD7 (AF5). SCK and MOSI are shared by SPI1 chain A
//! (latch PA11), chain B (latch PH12) and the ATU latches (strobes PD13, PG2, PG5), so a byte
//! and the latch pulse that takes it are one critical section ([`shift_then`]): no other SPI1
//! transfer can come between, whoever writes (a measurement build's `RF_PATH_TEST`, rf_path.rs,
//! or the relays).
//!
//! The only module that names SPI1 and its pins. It drives no other pin: each latch pulse is
//! the caller's, through the safe state's fixed functions. Nothing moves until the first
//! [`shift_then`]: [`install`] only keeps the peripheral and the pins, so a build that never
//! writes (a release while TX is locked and P-RF-1 is unknown) leaves SPI1, PG11 and PD7 in their
//! reset state.

use core::cell::RefCell;
use cortex_m::interrupt::{Mutex, free};
use embassy_stm32::Peri;
use embassy_stm32::mode::Blocking;
use embassy_stm32::peripherals;
use embassy_stm32::spi::{BitOrder, Config, MODE_0, Spi};
use embassy_stm32::time::Hertz;

/// SPI1's clock: the HIS gives no rate; 1 MHz is well inside any 74HC595-kind part. Its kernel
/// clock is per_ck (HSI; main.rs clock_config).
const SPI1_HZ: u32 = 1_000_000;

/// The peripheral and pins, kept unused until the first transfer.
struct Parts {
    spi1: Peri<'static, peripherals::SPI1>,
    sck: Peri<'static, peripherals::PG11>,
    mosi: Peri<'static, peripherals::PD7>,
}

enum State {
    None,
    Kept(Parts),
    Up(Spi<'static, Blocking, embassy_stm32::spi::mode::Master>),
}

static SPI1: Mutex<RefCell<State>> = Mutex::new(RefCell::new(State::None));

/// Keep SPI1 and its pins for the first transfer. Moves nothing.
pub fn install(spi1: Peri<'static, peripherals::SPI1>, sck: Peri<'static, peripherals::PG11>, mosi: Peri<'static, peripherals::PD7>) {
    free(|cs| *SPI1.borrow(cs).borrow_mut() = State::Kept(Parts { spi1, sck, mosi }));
}

/// One byte out on SPI1 to the end of the transfer (TXC), then `latch` (the caller's latch
/// pulse), in one critical section. False, and `latch` not called, if nothing was installed or
/// the transfer failed or did not end.
// A release calls it from the relay wiring of M4 S2-5, the next commit; a measurement build from
// rf_path.rs already.
#[cfg_attr(not(feature = "measurement"), allow(dead_code))]
pub fn shift_then(byte: u8, latch: impl FnOnce()) -> bool {
    free(|cs| {
        let mut s = SPI1.borrow(cs).borrow_mut();
        // The state goes back as it was, unless it was only kept: then SPI1 comes up.
        *s = match core::mem::replace(&mut *s, State::None) {
            State::Kept(p) => {
                let mut c = Config::default();
                c.mode = MODE_0;
                c.bit_order = BitOrder::MsbFirst;
                c.frequency = Hertz(SPI1_HZ);
                State::Up(Spi::new_blocking_txonly(p.spi1, p.sck, p.mosi, c))
            }
            other => other,
        };
        let State::Up(spi) = &mut *s else { return false };
        if spi.blocking_write(&[byte]).is_err() {
            return false;
        }
        // The last bit has left SPI1 (TXC), whatever end-of-transfer wait the driver made.
        let mut n = 0u32;
        while !embassy_stm32::pac::SPI1.sr().read().txc() {
            n += 1;
            if n >= 100_000 {
                return false;
            }
        }
        latch();
        true
    })
}
