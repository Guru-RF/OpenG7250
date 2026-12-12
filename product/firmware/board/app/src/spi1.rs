// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! SPI1, the one owner in every build ([HIS] HIS 85 "SPI1"; M4 S2-5): transmit-only, mode 0, MSB
//! first, 8-bit frames, SCK PG11 and MOSI PD7 (AF5). SCK and MOSI are shared by SPI1 chain A
//! (latch PA11), chain B (latch PH12) and the ATU latches (strobes PD13, PG2, PG5), so a byte
//! and the latch pulse that takes it are one section under SPI1's lock ([`shift_then`]): no other
//! SPI1 transfer can come between, whoever writes (a measurement build's `RF_PATH_TEST`, rf_path.rs,
//! or the relays). The lock is a thread-mode one, not a critical section: every caller runs in the
//! net task, and interrupts stay enabled through the transfer, so the DRDY interrupt (18.9 us
//! period) is never held off by it (fw-m2's integration check, I1; B11.7). A call with interrupts
//! masked (PRIMASK or BASEPRI) is refused, so no caller can put the transfer back inside one.
//!
//! The only module that names SPI1 and its pins. It drives no other pin: each latch pulse is
//! the caller's, through the safe state's fixed functions. Nothing moves until the first
//! [`shift_then`]: [`install`] only keeps the peripheral and the pins, so a build that never
//! writes (a release while TX is locked and P-RF-1 is unknown) leaves SPI1, PG11 and PD7 in their
//! reset state.

use core::cell::RefCell;
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::ThreadModeRawMutex;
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

static SPI1: Mutex<ThreadModeRawMutex, RefCell<State>> = Mutex::new(RefCell::new(State::None));

/// The longest wait for the end of a transfer (TXC) after the driver's write returns: one byte at
/// 1 MHz is 8 us.
const TXC_WAIT_US: u64 = 100;

/// Keep SPI1 and its pins for the first transfer. Moves nothing.
pub fn install(spi1: Peri<'static, peripherals::SPI1>, sck: Peri<'static, peripherals::PG11>, mosi: Peri<'static, peripherals::PD7>) {
    SPI1.lock(|s| *s.borrow_mut() = State::Kept(Parts { spi1, sck, mosi }));
}

/// One byte out on SPI1 to the end of the transfer (TXC), then `latch` (the caller's latch
/// pulse), under SPI1's lock, with interrupts enabled. False, and `latch` not called, if
/// interrupts are masked (the caller is inside a critical section), if nothing was installed, if
/// SPI1 is not up yet and its kernel clock mux does not read as main.rs set it
/// (`crate::spi123_clock_ok`), or if the transfer failed or did not end within [`TXC_WAIT_US`].
pub fn shift_then(byte: u8, latch: impl FnOnce()) -> bool {
    if crate::interrupts_masked() {
        return false;
    }
    SPI1.lock(|s| {
        let mut s = s.borrow_mut();
        // The first bring-up only with the kernel clock mux as main.rs set it: the driver reads it
        // back and panics otherwise (emu's trial of 23df38ce). Refused, SPI1 stays kept.
        if matches!(&*s, State::Kept(_)) && !crate::spi123_clock_ok() {
            return false;
        }
        // The state goes back as it was, unless it was only kept: then SPI1 comes up.
        *s = match core::mem::replace(&mut *s, State::None) {
            State::Kept(p) => {
                let mut c = Config::default();
                c.mode = MODE_0;
                c.bit_order = BitOrder::MsbFirst;
                c.frequency = Hertz(SPI1_HZ);
                // The pins' configuration in one short critical section (crate::pin_config), so a
                // reassert from the TX path check cannot fall between a read and its write; the
                // transfers below run with interrupts enabled (fw-m2's review of 4a88615, R1).
                State::Up(crate::pin_config(|| Spi::new_blocking_txonly(p.spi1, p.sck, p.mosi, c)))
            }
            other => other,
        };
        let State::Up(spi) = &mut *s else { return false };
        if spi.blocking_write(&[byte]).is_err() {
            return false;
        }
        // The last bit has left SPI1 (TXC), whatever end-of-transfer wait the driver made.
        // A preemption (DRDY, the TX path check) cannot fail it: g7250_safety::keyseq::bounded_wait
        // reads the time before TXC (fw-m2's review of 4a88615, N2).
        let end = embassy_time::Instant::now() + embassy_time::Duration::from_micros(TXC_WAIT_US);
        if !g7250_safety::keyseq::bounded_wait(|| embassy_time::Instant::now() > end, || embassy_stm32::pac::SPI1.sr().read().txc()) {
            return false;
        }
        latch();
        true
    })
}
