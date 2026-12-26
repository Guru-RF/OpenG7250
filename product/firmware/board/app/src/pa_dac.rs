// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! The PA bias and drive DAC on SPI2 ([HIS] HIS 85 "SPI2", his/next 5c3fc6ce, gate review 17;
//! M4 S2-3). The only module that names SPI2 and its pins: SCK PB13 and MOSI PB15 (transmit-only,
//! mode 0) and the load strobe LD PB12 (idle low, one high pulse after each two-byte word). The
//! DAC's RESET, PB14, stays the safe state's (board/common/src/safe.rs): this module never names it,
//! so it can write a word only while the key sequence has released PB14, and every output reads
//! VrefL otherwise.
//!
//! Nothing moves until the first [`write`]: [`install`] only keeps the peripheral and the pins,
//! so a build that never writes (every product image while TX is locked: `keyseq::DriveWriter`
//! writes nothing before a key sequence's RF step) leaves SPI2, PB12, PB13 and PB15 in their reset
//! state. The word is `g7250_safety::keyseq::pa_dac_word` (host-tested); the timing here is HIS
//! 85's: SCK at most 6.1 MHz on this link (4 MHz here), LD raised only after the transfer has
//! ended (TXC, not an empty transmit buffer), high at least 50 ns, low at least 50 ns before the
//! next word.

use core::cell::RefCell;
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::ThreadModeRawMutex;
use embassy_stm32::Peri;
use embassy_stm32::gpio::{Level, Output, Speed};
use embassy_stm32::mode::Blocking;
use embassy_stm32::peripherals;
use embassy_stm32::spi::{BitOrder, Config, MODE_0, Spi};
use embassy_stm32::time::Hertz;

/// SPI2's clock: within HIS 85's bound for this link (about 6.1 MHz until the link is measured);
/// per_ck (HSI, 64 MHz) divided by 16. One word is 4 us.
const SPI2_HZ: u32 = 4_000_000;

/// The longest wait for the end of a transfer (TXC) after the driver's write returns.
const TXC_WAIT_US: u64 = 100;

/// At least 50 ns at 64 MHz (4 cycles), with margin: LD high, and LD low before the next word.
const LD_CYCLES: u32 = 16;

/// The peripheral and pins, kept unused until the first write.
struct Parts {
    spi2: Peri<'static, peripherals::SPI2>,
    sck: Peri<'static, peripherals::PB13>,
    mosi: Peri<'static, peripherals::PB15>,
    ld: Peri<'static, peripherals::PB12>,
}

/// SPI2 and LD, set up at the first write.
struct Dac {
    spi: Spi<'static, Blocking, embassy_stm32::spi::mode::Master>,
    ld: Output<'static>,
}

enum State {
    None,
    Kept(Parts),
    Up(Dac),
}

/// A thread-mode lock, not a critical section: every caller runs in the net task, and interrupts
/// stay enabled through the word, so the DRDY interrupt (18.9 us period) is never held off by it
/// (fw-m2's integration check, I1; B11.7).
static DAC: Mutex<ThreadModeRawMutex, RefCell<State>> = Mutex::new(RefCell::new(State::None));

/// Keep SPI2 and its pins for the first write. Moves nothing.
pub fn install(spi2: Peri<'static, peripherals::SPI2>, sck: Peri<'static, peripherals::PB13>, mosi: Peri<'static, peripherals::PB15>, ld: Peri<'static, peripherals::PB12>) {
    DAC.lock(|s| *s.borrow_mut() = State::Kept(Parts { spi2, sck, mosi, ld }));
}

/// Set DAC channel 1, the drive level, to `code` (0-1023): one word, then one LD pulse. False if
/// the code is above 1023, if interrupts are masked (the caller is inside a critical section:
/// refused, so no caller holds off DRDY for the word), if nothing was installed, if SPI2 is not
/// up yet and its kernel clock mux does not read as main.rs set it (`crate::spi123_clock_ok`), or
/// if the transfer did not end within [`TXC_WAIT_US`]. Only the
/// drive channel: the bias channels (2, 7, 8) are written only with code 0, by
/// [`write_bias_zero`], whose caller records them in `safe::DAC_BIAS_LAST`, which the TX path
/// check reads (fw-m2's review of the TX path, F1), and no other channel is written at all.
/// Called only from main.rs (crates/layout/tests/forbidden.rs).
pub fn write_drive(code: u16) -> bool {
    let Some(word) = g7250_safety::keyseq::pa_dac_word(g7250_safety::keyseq::DRIVE_CHANNEL, code) else { return false };
    write_word(word)
}

/// A3.9a item 1c (0131; T-A3-80): the bias channels (2, 7, 8, `keyseq::FACTS.bias_channels`) to
/// code 0, their safe level, and nothing else: one word each, each with its LD pulse. Called only
/// by main.rs's `BoardSequence`: `bias_safe` after PB14 is low, the key's `BiasAndChainA` before
/// PB14 is released (the shift register then holds a 0 for the first LD, [HIS] HIS 85), and the
/// unkey's `TrBiasChainABack` after PB14 is low again; the 0s are recorded in
/// `safe::DAC_BIAS_LAST` (crates/layout/tests/forbidden.rs). False if any word failed.
pub fn write_bias_zero() -> bool {
    let mut ok = true;
    for ch in g7250_safety::keyseq::FACTS.bias_channels {
        ok &= g7250_safety::keyseq::pa_dac_word(ch, 0).is_some_and(write_word);
    }
    ok
}

/// The transmit bias for this key (P-PWR-5, `KeyPermit::bias`): `codes` to the bias channels
/// (2, 7, 8, `keyseq::FACTS.bias_channels`, in that order), one word each, each with its LD pulse.
/// Called only by main.rs's `BoardSequence::key_step` at `BiasAndChainA`, after the 0 words and
/// PB14 high, which records the codes in `safe::DAC_BIAS_LAST` before it looks at the result
/// (crates/layout/tests/forbidden.rs). False if a code is above 1023 or any word failed.
pub fn write_bias(codes: [u16; 3]) -> bool {
    let mut ok = true;
    for (ch, code) in g7250_safety::keyseq::FACTS.bias_channels.into_iter().zip(codes) {
        ok &= g7250_safety::keyseq::pa_dac_word(ch, code).is_some_and(write_word);
    }
    ok
}

/// One word, then one LD pulse (the drive word, a bias word or a bias 0 word: the only callers).
fn write_word(word: [u8; 2]) -> bool {
    if crate::interrupts_masked() {
        return false;
    }
    DAC.lock(|s| {
        let mut s = s.borrow_mut();
        // The first bring-up only with the kernel clock mux as main.rs set it: the driver reads it
        // back and panics otherwise (emu's trial of 23df38ce). Refused, SPI2 stays kept.
        if matches!(&*s, State::Kept(_)) && !crate::spi123_clock_ok() {
            return false;
        }
        // The state goes back as it was, unless it was only kept: then SPI2 and LD come up.
        *s = match core::mem::replace(&mut *s, State::None) {
            State::Kept(p) => {
                // LD low first (its idle level), then SPI2 transmit-only, mode 0, MSB first. The
                // pins' configuration in one short critical section (crate::pin_config), so a
                // reassert from the TX path check cannot fall between a read and its write; the
                // word below goes with interrupts enabled (fw-m2's review of 4a88615, R1).
                let mut c = Config::default();
                c.mode = MODE_0;
                c.bit_order = BitOrder::MsbFirst;
                c.frequency = Hertz(SPI2_HZ);
                let (ld, spi) = crate::pin_config(|| (Output::new(p.ld, Level::Low, Speed::Low), Spi::new_blocking_txonly(p.spi2, p.sck, p.mosi, c)));
                State::Up(Dac { spi, ld })
            }
            other => other,
        };
        let State::Up(d) = &mut *s else { return false };
        // The failure the image detects as "the drive DAC write failed" (T-A3-79): the driver's
        // write returns an error, which the vendored embassy SPI driver gives when SPI2's status
        // register shows MODF (mode fault), TIFRE or CRCE while it waits to put a word in the
        // FIFO (check_error_flags; OVR is ignored on a transmit-only write). Also a TXC still
        // clear 100 us after the driver returns (bounded_wait below), but the driver itself
        // spins on TXC with no bound first (N1), so a TXC that never comes hangs there until the
        // IWDG resets the board: not an INTERNAL_ERROR. There is no read-back.
        if d.spi.blocking_write(&word).is_err() {
            return false;
        }
        // The end of the transfer (TXC), so CLK no longer changes when LD rises.
        // A preemption cannot fail it: keyseq::bounded_wait reads the time before TXC (N2).
        let end = crate::now() + embassy_time::Duration::from_micros(TXC_WAIT_US);
        if !g7250_safety::keyseq::bounded_wait(|| crate::now() > end, || embassy_stm32::pac::SPI2.sr().read().txc()) {
            return false;
        }
        // A3.6 "Stall while keyed" (0147 (b); gate's N2 on 226): no word is latched once the
        // backstop acted. Its mark is read and the LD pulse made in one critical section, so the
        // backstop (on the safety executor, which preempts this) cannot set the mark and drop
        // PB14 between the check and LD: PB14 stays low until the reset. 50 ns high is 4 cycles;
        // the section is about LD_CYCLES long.
        let latched = cortex_m::interrupt::free(|_| {
            if crate::backstop::stalled() {
                return false;
            }
            d.ld.set_high();
            cortex_m::asm::delay(LD_CYCLES);
            d.ld.set_low();
            true
        });
        cortex_m::asm::delay(LD_CYCLES);
        latched
    })
}
