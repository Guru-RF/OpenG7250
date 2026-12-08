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
use g7250_radio::ddc::{DrdyWatch, Ring, Service, MAX_PER_DRDY, RING_SAMPLES, SAMPLE_BYTES};

/// Ring size: `ddc::RING_SAMPLES` (its tests check it against the DRDY rate and tick gap).
pub const RING_BYTES: usize = RING_SAMPLES * SAMPLE_BYTES;

/// Zero the DTCM section (`.dtcm`, memory-slot-*.x) with word stores. Called first thing in
/// main, before any interrupt is enabled and before anything uses the ring: the section is
/// NOLOAD, and an all-zero `Ring` is `Ring::new()` (ddc tests). Word stores also leave every
/// word with a valid ECC before the reader writes it byte by byte (RM0468: TCM ECC).
pub fn clear_dtcm() {
    unsafe extern "C" {
        static mut __sdtcm: u32;
        static mut __edtcm: u32;
    }
    let mut p = &raw mut __sdtcm;
    let end = &raw mut __edtcm;
    while p < end {
        // SAFETY: inside the .dtcm section the linker script gives; nothing uses it yet.
        unsafe {
            p.write_volatile(0);
            p = p.add(1);
        }
    }
}

/// Producer: the DRDY interrupt. Consumer: the P2 tick. In DTCM (CPU only, no DMA reaches
/// it), out of the AXI RAM that holds the stack; zeroed at start by `clear_dtcm`. Kept in
/// every build (`#[used]`, KEEP in the linker script), also while no bus permit exists and
/// nothing reaches it, so that its place and size are checked now and not first in the
/// permit build (board check-dtcm.py).
#[used]
#[unsafe(link_section = ".dtcm")]
pub static RING: Ring<RING_BYTES> = Ring::new();
/// Samples per DRDY at the rate of the frame in force; 0: the reader is off.
static PER_DRDY: AtomicU8 = AtomicU8::new(0);
/// The handler's own count of late services ([HIS] HIS 80, F4-Q6; ddc::DrdyWatch).
static WATCH: DrdyWatch = DrdyWatch::new();

/// Turn the reader on for `per_drdy` samples per DRDY (after the frame for that rate is
/// written), with the bus open.
pub fn start(bus: &crate::fpga::Bus, per_drdy: usize) {
    cortex_m::interrupt::free(|_| {
        PER_DRDY.store(per_drdy.min(MAX_PER_DRDY) as u8, Ordering::Relaxed);
        WATCH.restart();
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

/// Late DRDY services since power-on (HIS 80, F4-Q6: firmware counts its own). No caller yet:
/// the count stays internal until decision 0130 (GET_STATS rx_late) is accepted.
#[allow(dead_code)] // decision 0130 pending: no status, log or debug field shows it yet
pub fn late_services() -> u32 {
    WATCH.late_services()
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
        // Late against the DRDY period: the missed blocks and this one are a loss of their own
        // count (HIS 80, F4-Q6: what a late read returns is not known; B11.7).
        let late = WATCH.on_drdy(embassy_time::Instant::now().as_micros() as u32);
        let mut b = [0u8; MAX_PER_DRDY * SAMPLE_BYTES];
        let b = &mut b[..n * SAMPLE_BYTES];
        let read = bus.command(g7250_safety::fpga_gate::Command::RxIq).is_ok();
        if read {
            bus.read(b);
        }
        // SAFETY: this handler is the ring's only producer and does not nest with itself.
        unsafe {
            match late {
                Service::Lost(blocks) => RING.push_lost(blocks.saturating_mul(n as u32)),
                Service::Skip => {}
                Service::Take if read => {
                    RING.push(b);
                }
                // A block not read is lost too, where it fell.
                Service::Take => RING.push_lost(n as u32),
            }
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
