// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! FPGA bus on GPIOE ([HIS] HIS 80): D0-D7 PE0-PE7 (bidirectional), CMD PE8 (pulsed with PE9 to
//! latch a command byte), STB PE9 (per-byte strobe), DRDY PE10 (input, edge = samples ready).
//!
//! The only code in the firmware that touches GPIOE (checked by crates/layout/tests/forbidden.rs).
//! Every function takes a `BusPermit` (`g7250_safety::fpga_gate`), which cannot exist until the
//! bus parameters are cleared through the HIS: until then nothing here runs and PE0-PE10 keep
//! their reset (undriven) state. The bus turnaround is explicit: the MCU drives D0-D7 only
//! between `drive` and `release`, and waits `turnaround_ns` at both changes of direction.

#![allow(dead_code)] // no permit exists in this build; the module is compiled, not called

use embassy_stm32::pac;
use embassy_stm32::pac::gpio::vals::{Moder, Ot, Ospeedr, Pupdr};
use g7250_safety::fpga_gate::{BUILD_WAITS, BusPermit, BusWaits, Command, ReadCycle, bsrr_d0_d7, bsrr_pin, moder_d0_d7_in, moder_d0_d7_out};

// The read's unrolled sample is the DDC0 sample's six bytes.
const _: () = assert!(g7250_safety::fpga_gate::SAMPLE_STROBES == g7250_radio::ddc::SAMPLE_BYTES);

const CMD: usize = 8;
const STB: usize = 9;
pub(crate) const DRDY: usize = 10;

/// The waits of this build's permit, in core cycles, as constants (fpga_gate::BUILD_WAITS; every
/// permit of the build carries exactly these, tested there). P2-1: each wait is counted at build
/// time ([`wait!`]).
const W: BusWaits = BUILD_WAITS;

/// The longest wait run as a chain; a longer one runs [`wait_loop`].
const CHAIN_MAX: u32 = 64;

/// The chain's length for a wait of `k` cycles: `k` + 1, the loop's +1 turn kept as a margin
/// (1 for a wait the chain does not take, whose code is then not used).
const fn chain_len(k: u32) -> u32 {
    if k < CHAIN_MAX { k + 1 } else { 1 }
}

/// A busy wait of `k` core cycles, `k` a constant of [`W`] (P2-1; gate's view on P2: not "k
/// instructions for k cycles", but a chain of dependent ALU operations, no NOP, the +1 kept, the
/// constants the permit's only). Up to [`CHAIN_MAX`]: `k` + 1 `adds` on one register, each using
/// the result of the one before. The M7 issues no two dependent operations together and an ALU
/// result is ready one cycle after its issue, so the chain takes at least `k` + 1 cycles; the
/// emulator runs one instruction a cycle. Nothing is loaded or saturated at run time. Longer:
/// [`wait_loop`], as before. The DSB before each wait (settle_bsrr, settle_moder) holds the chain
/// until the store is done at GPIOE.
macro_rules! wait {
    ($k:expr) => {{
        const K: u32 = $k;
        if K < CHAIN_MAX {
            // SAFETY: one register and the flags only; no memory, no stack.
            unsafe {
                core::arch::asm!(".rept {n}", "adds {r}, {r}, #1", ".endr", n = const chain_len(K), r = inout(reg) 0u32 => _, options(nomem, nostack));
            }
        } else {
            wait_loop(K);
        }
    }};
}

/// A busy wait of `cycles` core cycles: one of the permit's waits (`BusPermit::waits`), worked out
/// from its parameters when the permit's constant was built, so no u64 divide runs on the bus
/// path (fw-m4's R1 note; the DRDY interrupt does one bus cycle per sample byte).
///
/// The loop of `cortex_m::asm::delay` (0.7.10): `cycles` + 1 turns of `subs`, `bne`, the same
/// count, but without the 8-byte alignment that crate gives its loop. The count is read from
/// the disassembly, not the crate's source (no registry copy here): in 3e7b0c0d's emulator image
/// `Bus::command` loads a wait, adds 1 with saturation (`adds r0, #0x1; it hs; movhs r0, r12`,
/// r12 = 0xFFFFFFFF, at 0x08054DE8) and runs `subs r0, #0x1; bne` on it (0x08054DF0), with no
/// halving; all 11 such loops in that image and in be54bf20's start on an 8-byte boundary, after
/// up to three `nop`s. Its padding runs at every
/// call, and where it fell in the DRDY read loop it cost three `nop`s per bus byte on the
/// emulator, which runs one instruction per cycle: 18 per sample, 72 a DRDY at 192 kS/s
/// (3e7b0c0d; be54bf20 had none by chance). An unaligned turn takes no fewer cycles on the
/// radio, so the wait is never shorter.
fn wait_loop(cycles: u32) {
    let turns = cycles.saturating_add(1);
    // SAFETY: registers only; no memory and no stack are touched.
    unsafe {
        core::arch::asm!("1:", "subs {0}, #1", "bne 1b", inout(reg) turns => _, options(nomem, nostack));
    }
}

pub struct Bus<'p> {
    p: &'p BusPermit,
}

#[derive(Debug, PartialEq, Eq)]
pub enum BusError {
    /// A command of HIS 80's "MUST NOT be sent" list.
    Forbidden(u8),
}

/// A read's STB words, worked out once a read from the permit (a local, so kept in registers:
/// the DSB is a compiler barrier, and a field of the permit would be loaded again every byte).
struct ReadStrobe {
    on: u32,
    off: u32,
}

/// A read's bus cycle: STB to its active level (its read-back and DSB, the strobe wait), D0-D7
/// latched while STB is active (HIS 80, F4-Q1), STB back (its read-back and DSB, the set-up wait).
impl ReadCycle for ReadStrobe {
    #[inline(always)]
    fn strobe_on(&self) {
        pac::GPIOE.bsrr().write(|w| w.0 = self.on);
        settle_bsrr();
        wait!(W.strobe);
    }

    #[inline(always)]
    fn latch(&self) -> u8 {
        pac::GPIOE.idr().read().0 as u8
    }

    #[inline(always)]
    fn strobe_off(&self) {
        pac::GPIOE.bsrr().write(|w| w.0 = self.off);
        settle_bsrr();
        wait!(W.setup);
    }
}

/// After a BSRR store that starts a timed phase, before its wait: read ODR back, then a DSB.
/// On the M7 a DSB waits for a store to complete as the core sees it, and through the
/// bufferable AXI-to-AHB4 bridge that can be the bridge's early acknowledgement, not the write
/// at GPIOE (gate's view on the DSB commit). A load from GPIOE returns only after the earlier
/// store to it is done there (one AHB4 slave, in order), so with the read-back the wait starts
/// after the pin has changed. ODR reads have no side effect. Only longer, never shorter.
#[inline(always)]
fn settle_bsrr() {
    let _ = pac::GPIOE.odr().read();
    cortex_m::asm::dsb();
}

/// After a MODER change, before its wait: read MODER back, then a DSB (as `settle_bsrr`).
#[inline(always)]
fn settle_moder() {
    let _ = pac::GPIOE.moder().read();
    cortex_m::asm::dsb();
}

impl<'p> Bus<'p> {
    /// Take the bus: CMD and STB to their inactive levels as outputs (level written first), D0-D7
    /// as inputs (the FPGA side's direction is unknown until measured: the MCU does not drive).
    pub fn open(p: &'p BusPermit) -> Self {
        let g = pac::GPIOE;
        let b = Bus { p };
        b.set(CMD, !p.params.cmd_active_high);
        b.set(STB, !p.params.strobe_active_high);
        for n in [CMD, STB] {
            g.otyper().modify(|w| w.set_ot(n, Ot::PUSH_PULL));
            g.ospeedr().modify(|w| w.set_ospeedr(n, Ospeedr::LOW_SPEED));
            g.moder().modify(|w| w.set_moder(n, Moder::OUTPUT));
        }
        for n in 0..8 {
            g.pupdr().modify(|w| w.set_pupdr(n, Pupdr::FLOATING));
            g.moder().modify(|w| w.set_moder(n, Moder::INPUT));
        }
        g.moder().modify(|w| w.set_moder(DRDY, Moder::INPUT));
        b
    }

    /// The bus as `open` left it, without touching the pins: for the DRDY interrupt, which runs
    /// only while the reader is on (`drdy_irq`), after an `open`.
    pub fn attach(p: &'p BusPermit) -> Self {
        Bus { p }
    }

    /// EXTI line 10 on PE10 (DRDY), on the edge of the bus parameters, or off. The line shares
    /// EXTI15_10 with the CH394 interrupt on PC13 (net.rs Ch394IntHandler, line 13 only). Its
    /// handler (rx.rs DrdyHandler) takes line 10 by its pending bit. The only writes of line 10's
    /// IMR1 bit are here, from rx::start and rx::stop (keyed 48's M1): line 10 stays unmasked
    /// while the reader is on, as an edge on a masked line sets no pending bit and is lost
    /// ([HIS] HIS 80 at f36227a6: RM0468 §20.5, Table 144).
    pub fn drdy_irq(&self, on: bool) {
        cortex_m::interrupt::free(|_| {
            // SYSCFG EXTICR3 field 2: line 10 from port E (4).
            pac::SYSCFG.exticr(2).modify(|w| w.set_exti(2, 4));
            let rising = self.p.params.drdy_rising;
            pac::EXTI.rtsr(0).modify(|w| w.set_line(DRDY, on && rising));
            pac::EXTI.ftsr(0).modify(|w| w.set_line(DRDY, on && !rising));
            pac::EXTI.pr(0).write(|w| w.set_line(DRDY, true));
            pac::EXTI.imr(0).modify(|w| w.set_line(DRDY, on));
        });
    }

    /// In the DRDY interrupt: line 10's CPU pending bit.
    pub fn drdy_pending(&self) -> bool {
        pac::EXTI.pr(0).read().line(DRDY)
    }

    /// Clear line 10's pending bit (write 1 to it only; the other lines are untouched).
    pub fn drdy_clear_pending(&self) {
        pac::EXTI.pr(0).write(|w| w.set_line(DRDY, true));
    }

    fn set(&self, n: usize, high: bool) {
        pac::GPIOE.bsrr().write(|w| if high { w.set_bs(n, true) } else { w.set_br(n, true) });
    }

    /// Drive D0-D7 with `byte` (after the turnaround from FPGA-driven).
    fn drive(&self, byte: u8) {
        let g = pac::GPIOE;
        // One word for the eight pins (fpga_gate::bsrr_d0_d7, host-tested on every byte).
        g.bsrr().write(|w| w.0 = bsrr_d0_d7(byte));
        settle_bsrr();
        wait!(W.turnaround);
        // D0-D7 to outputs: one write for the eight pins (the product's choice); [HIS] HIS 80
        // (his/next d3da8b9e, "Bus cycle", F4-Q1): inputs before the FPGA drives them, back to
        // outputs only after STB is low. Every other pin of GPIOE keeps its mode
        // (fpga_gate::moder_d0_d7_out, host-tested on all 32 bits).
        g.moder().modify(|w| w.0 = moder_d0_d7_out(w.0));
        settle_moder();
        wait!(W.setup);
    }

    /// Stop driving D0-D7 and wait the turnaround before the FPGA may drive them.
    fn release(&self) {
        let g = pac::GPIOE;
        // D0-D7 to inputs: one write for the eight pins (the product's choice); [HIS] HIS 80
        // (d3da8b9e): inputs before the FPGA drives them, back to outputs only after STB is low.
        g.moder().modify(|w| w.0 = moder_d0_d7_in(w.0));
        settle_moder();
        wait!(W.turnaround);
    }

    fn pulse(&self, with_cmd: bool) {
        let p = self.p.params;
        if with_cmd {
            self.set(CMD, p.cmd_active_high);
        }
        self.set(STB, p.strobe_active_high);
        settle_bsrr();
        wait!(W.strobe);
        self.set(STB, !p.strobe_active_high);
        if with_cmd {
            self.set(CMD, !p.cmd_active_high);
        }
    }

    /// Latch a command byte. The HIS 80 "MUST NOT be sent" codes are refused by the type
    /// (`Command` has none of them) and again here, by the list's mask (fpga_gate::forbidden_command).
    pub fn command(&self, c: Command) -> Result<(), BusError> {
        if g7250_safety::fpga_gate::forbidden_command(c.code()) {
            return Err(BusError::Forbidden(c.code()));
        }
        self.drive(c.code());
        self.pulse(true);
        self.release();
        Ok(())
    }

    /// Write data bytes after a command (for example the 0x01 config frame).
    pub fn write(&self, bytes: &[u8]) {
        for &b in bytes {
            self.drive(b);
            self.pulse(false);
        }
        self.release();
    }

    /// Read data bytes after a command; the FPGA drives D0-D7 (the MCU has released them). One
    /// bus cycle a byte ([`ReadCycle`] below), whole samples unrolled (P2-2;
    /// fpga_gate::read_bytes, host-tested against the byte loop for 0 to 48 bytes).
    pub fn read(&self, out: &mut [u8]) {
        let p = self.p.params;
        let s = ReadStrobe { on: bsrr_pin(STB, p.strobe_active_high), off: bsrr_pin(STB, !p.strobe_active_high) };
        g7250_safety::fpga_gate::read_bytes(&s, out);
    }

    /// DRDY level.
    pub fn drdy(&self) -> bool {
        pac::GPIOE.idr().read().0 & (1 << DRDY) != 0
    }

    /// Give the bus back: everything to analog (undriven), as at reset.
    pub fn close(self) {
        let g = pac::GPIOE;
        for n in 0..=DRDY {
            g.moder().modify(|w| w.set_moder(n, Moder::ANALOG));
        }
    }
}

/// B2.3 "during flash work" (0065; [HIS] HIS 80 F4-Q1): called with interrupts masked just
/// before every erase and program (main.rs `keep_time`, the flash hook). With the gate open,
/// any cycle is ended and the bus is held as [`Bus::open`] leaves it: CMD and STB written to
/// their inactive level, which is low (`fpga_gate::flash_hold_level_low`, asserted at build
/// time for every permit's set), then D0-D7 released, after STB is low. It stays so until
/// the operation ends: interrupts stay masked across it, so no DRDY service starts a cycle.
/// With the gate closed (no permit) nothing is touched: the MCU drives none of PE0-PE10.
pub fn hold_for_flash() {
    if let Some(p) = g7250_safety::fpga_gate::permit() {
        Bus::open(&p);
    }
}
