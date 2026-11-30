// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The DDC0 samples on DRDY (PE10; B6, [HIS] HIS 80): the interrupt reads one DRDY's samples
//! with command 0x04 into a ring, and the P2 tick takes them, packs and sends them (p2.rs).
//!
//! DRDY comes at about 48 kHz at every rate (HIS 80: 8, 4, 2 or 1 samples per DRDY at 384,
//! 192, 96, 48 kS/s), too fast for the tick. The reader is on only while the P2 tick says so
//! (`start`), which needs the bus permit: none exists in this build, so the line stays masked
//! and the handler returns at once. The bus timing is the permit's (BusParams).

use core::sync::atomic::{AtomicU8, Ordering};
use g7250_radio::ddc::{Ring, SAMPLE_BYTES};

/// Ring size: 1024 samples, 21 ms at 48 kS/s, 2.7 ms at 384 kS/s (the tick runs at least every
/// 2 ms while a session runs).
pub const RING_BYTES: usize = 1024 * SAMPLE_BYTES;
/// The most samples one DRDY carries (rate index 0).
const MAX_PER_DRDY: usize = 8;

/// Producer: the DRDY interrupt. Consumer: the P2 tick.
pub static RING: Ring<RING_BYTES> = Ring::new();
/// Samples per DRDY at the rate of the frame in force; 0: the reader is off.
static PER_DRDY: AtomicU8 = AtomicU8::new(0);

/// Turn the reader on for `per_drdy` samples per DRDY (after the frame for that rate is
/// written), with the bus open.
pub fn start(bus: &crate::fpga::Bus, per_drdy: usize) {
    cortex_m::interrupt::free(|_| {
        PER_DRDY.store(per_drdy.min(MAX_PER_DRDY) as u8, Ordering::Relaxed);
        bus.drdy_irq(true);
    });
}

/// Turn the reader off; the line is masked.
pub fn stop(bus: &crate::fpga::Bus) {
    cortex_m::interrupt::free(|_| {
        PER_DRDY.store(0, Ordering::Relaxed);
        bus.drdy_irq(false);
    });
}

pub fn on() -> bool {
    PER_DRDY.load(Ordering::Relaxed) != 0
}

/// Bound to EXTI15_10 after embassy's EXTI handler (net.rs).
pub struct DrdyHandler;

impl embassy_stm32::interrupt::typelevel::Handler<embassy_stm32::interrupt::typelevel::EXTI15_10> for DrdyHandler {
    unsafe fn on_interrupt() {
        let n = PER_DRDY.load(Ordering::Relaxed) as usize;
        if n == 0 {
            return;
        }
        let Some(permit) = g7250_safety::fpga_gate::permit() else { return };
        let bus = crate::fpga::Bus::attach(&permit);
        if !bus.drdy_fired_rearm() {
            return;
        }
        let mut b = [0u8; MAX_PER_DRDY * SAMPLE_BYTES];
        let b = &mut b[..n * SAMPLE_BYTES];
        if bus.command(g7250_safety::fpga_gate::Command::RxIq).is_ok() {
            bus.read(b);
            // SAFETY: this handler is the ring's only producer and does not nest with itself.
            unsafe { RING.push(b) };
        }
    }
}

/// The board side of the DDC0 path (g7250_radio::ddc::RxBoard), with the bus permit and P-RX-2.
pub struct Board<'a> {
    pub permit: &'a g7250_safety::fpga_gate::BusPermit,
    pub cal: &'a g7250_safety::rx_frame::RxCal,
}

impl g7250_radio::ddc::RxBoard for Board<'_> {
    fn write_frame(&mut self, w: g7250_radio::ddc::Setup) -> bool {
        let Some(f) = g7250_safety::rx_frame::config_frame(self.permit, self.cal, w.ksps, w.word) else { return false };
        let bus = crate::fpga::Bus::open(self.permit);
        if bus.command(g7250_safety::fpga_gate::Command::Config).is_err() {
            return false;
        }
        bus.write(&f);
        true
    }

    fn reader_start(&mut self, per_drdy: usize) {
        start(&crate::fpga::Bus::attach(self.permit), per_drdy);
    }

    fn reader_stop(&mut self) {
        stop(&crate::fpga::Bus::attach(self.permit));
    }

    fn reader_on(&self) -> bool {
        on()
    }
}
