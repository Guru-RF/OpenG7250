// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! Gate on the FPGA bus (GPIOE PE0-PE10, [HIS] HIS 80), like the TX lock.
//!
//! HIS 80 (`6e2208a`): strobe polarity and timing and the bus turnaround (who drives D0-D7 when)
//! are not measured, bus contention is a hardware risk, and the meaning and safe values of the
//! 0x01 config frame bytes 0 and 9-18 (per-rate calibration among them) are unknown. Coordinator,
//! 2026-11-21: the image must not drive PE0-PE7 or any FPGA bus strobe unless the bus parameters
//! are set from a cleared HIS; until then the pins stay undriven and DDC0 reports reason 2.
//!
//! HIS 80 at `5292ba8` (gate review 8) answers part of it: STB and CMD are active-high pulses;
//! the MCU drives D0-D7 for commands and writes, switches them to inputs for reads, the FPGA
//! drives while STB is high, and the MCU may drive again only after STB is low; samples are
//! big-endian 24-bit, one strobe per byte, six per sample; DRDY most likely rising; f_clk
//! 122.88 MHz as the word scale (all MEDIUM). Still not known: set-up, strobe width and turnaround
//! times, I/Q order, which tuning word is DDC0, and the meaning and safe values of 0x01 byte 0 and
//! bytes 9-18. The spec names the frame P-RX-2 (0042); 0060 takes its values from the unit's
//! calibration set (rx_frame.rs), so the gate holds only the bus timing. So the parameter set stays incomplete and
//! the gate stays closed. Safety rule of HIS 80: any 0x01 write while byte 0 is not understood
//! only with the RF section in the HIS 85 safe state (byte 0 may hold a TX enable).
//!
//! The gate is in the types: every bus access takes a [`BusPermit`], and the only way to get
//! one is [`permit`], which needs a complete [`BusParams`] set from [`CLEARED`] (the radio) or,
//! with the build feature `emulator-fpga-bus`, from [`EMULATOR`] (emulator runs only; values
//! that came through the HIS as emulator observations). Both are compile-time constants:
//! nothing received over the network can open the gate. Both are `None` today.

/// Bus parameters, each from the HIS.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusParams {
    /// Level of the STB (PE9) strobe while active.
    pub strobe_active_high: bool,
    /// Level of CMD (PE8) while a command byte is latched.
    pub cmd_active_high: bool,
    /// Data set-up before the strobe edge, ns.
    pub setup_ns: u32,
    /// Strobe active width, ns.
    pub strobe_ns: u32,
    /// Time from releasing D0-D7 (MCU inputs) to the FPGA driving them, and back, ns.
    pub turnaround_ns: u32,
    /// The DRDY (PE10) edge that marks new samples: rising (HIS 80) if true.
    pub drdy_rising: bool,
}
/// The core clock the bus waits are counted in: SYSCLK is the HSI, 64 MHz, no PLL
/// (board/common console.rs `HSI_HZ`; crates/layout/tests/forbidden.rs pins the two equal).
pub const CORE_HZ: u32 = 64_000_000;

/// A wait of `ns` in core cycles, as the board's busy-wait counts it: `ns * CORE_HZ / 1e9 + 1`,
/// the same rounding the board's wait used before the permit carried the counts, so the bus
/// timing a permit states is kept exactly.
pub const fn wait_cycles(ns: u32) -> u32 {
    ((ns as u64 * CORE_HZ as u64) / 1_000_000_000 + 1) as u32
}

/// The permit's waits in core cycles, worked out once from its parameters when the permit's
/// constant is built (at compile time), so the DRDY interrupt does no u64 divide per service
/// (fw-m4's R1 note; coordinator, 10 Dec).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BusWaits {
    pub setup: u32,
    pub strobe: u32,
    pub turnaround: u32,
}

impl BusWaits {
    pub const fn of(p: &BusParams) -> BusWaits {
        BusWaits { setup: wait_cycles(p.setup_ns), strobe: wait_cycles(p.strobe_ns), turnaround: wait_cycles(p.turnaround_ns) }
    }
}

/// GPIOE MODER with D0-D7 (PE0-PE7, MODER bits 0-15) all outputs (0b01 each), every other pin's
/// bits exactly as they are: one write for the eight pins (the product's choice). [HIS] HIS 80
/// (his/next d3da8b9e, "Bus cycle", F4-Q1): inputs before the FPGA drives them, back to outputs
/// only after STB is low.
pub const fn moder_d0_d7_out(moder: u32) -> u32 {
    (moder & !0xFFFF) | 0x5555
}

/// GPIOE MODER with D0-D7 all inputs (0b00 each), every other pin's bits as they are.
pub const fn moder_d0_d7_in(moder: u32) -> u32 {
    moder & !0xFFFF
}

/// DRDY's EXTI line 10 at EXTI15_10's entry, in the handler bound before embassy's (rx.rs
/// DrdyHandler): with `pending` (the CPU pending bit of line 10) and the reader on, serve the
/// DRDY; clear the pending bit whenever it is set. Line 10 is never masked by this path, so no
/// window is left in which an edge finds it masked and is lost (fw-m4's report on the wfe
/// residual). On emu's EXTI model (Renode's STM32H7_EXTI, probed by emu) an edge on a masked line
/// sets no pending bit and is lost; the chip's behaviour (RM0468) is not relied on.
///
/// One window remains, only after an edge came during this service: embassy then masks line 10,
/// and [`drdy_after_embassy`] unmasks it after serving that edge. A further edge in that window
/// would be lost. It cannot come while one DRDY service plus embassy's run stays under the
/// shortest DRDY period, 18.9 us at the upper rate (about 1 to 2 us of margin at 192 kS/s on the
/// emulator's instruction counts; emu's trial measures it, fw-m2's T1 and C1).
///
/// The permit (rx.rs takes it in each handler) is the build's constant on a radio build, and on
/// the emulator build exists only while the emulator's identity reads true, which does not change
/// during a run; the reader is only started with a permit. If it were absent with the reader on,
/// neither DRDY handler acts: embassy's handler masks and clears line 10, which stays masked, so
/// the reader goes silent (no samples, no interrupt storm) until rx::start runs again (fw-m2's N1).
/// Returns (serve, clear).
pub const fn drdy_first(pending: bool, reader_on: bool) -> (bool, bool) {
    (pending && reader_on, pending)
}

/// Line 10 after embassy's EXTI handler, in the handler bound after it (rx.rs
/// DrdyAfterEmbassy): embassy masks every line it finds pending, so line 10 masked with the
/// reader on means a DRDY edge came during the first handler's service and embassy took it.
/// Unmask the line and serve that DRDY now. With the reader off the line stays as rx::stop left
/// it. The line is masked here from embassy's mask to this unmask, only after an edge during the
/// first service; a further edge in that span is lost, which cannot happen while one service plus
/// embassy's run stays under the shortest DRDY period ([`drdy_first`]). Returns (serve, unmask).
pub const fn drdy_after_embassy(masked: bool, reader_on: bool) -> (bool, bool) {
    (masked && reader_on, masked && reader_on)
}

/// The EXTI lines embassy's EXTI handler acts on: PR bits 0 to 15 (vendored embassy-stm32 0.6.0,
/// exti on_irq: `bits & 0x0000FFFF`).
pub const EMBASSY_EXTI_LINES: u32 = 0x0000_FFFF;

/// Whether EXTI15_10's entry runs embassy's EXTI handler (rx.rs EmbassyIfPending, bound in its
/// place; Q3 on emu's IMR1 record of tr15: about 48 000 IMR1 writes a second, one an entry): only
/// when `pr`, EXTI PR1 read once, has a line pending that the handler acts on. With none, its run
/// changes nothing: it masks IMR1 with `!0` (IMR1 written back unchanged), wakes no waker and
/// writes 0 to PR1 (no bit cleared). So skipping it leaves the same register state. An edge that
/// comes after the read sets its pending bit and pends the vector again; the next entry serves it,
/// as an edge after embassy's own read always was.
pub const fn embassy_needed(pr: u32) -> bool {
    pr & EMBASSY_EXTI_LINES != 0
}

/// GPIOE BSRR for D0-D7 (PE0-PE7) at `byte`: each pin's set bit (0-7) where its bit is 1, its
/// reset bit (16-23) where it is 0, no other pin touched. One write, without a loop over the
/// pins (fw-m4's cost trim of the DRDY handler: the bit loop was ~80 instructions a bus byte).
pub const fn bsrr_d0_d7(byte: u8) -> u32 {
    byte as u32 | ((!byte) as u32) << 16
}

// The 0x01 frame values (byte 0, bytes 9-18, the DDC0 tuning word, the I/Q order and the
// spectral inversion) are per unit: they are P-RX-2 in the unit's calibration set, not in this
// image (0060; rx_frame.rs).

/// Parameters for the radio, from a cleared HIS. Set only by a commit that cites the HIS.
pub const CLEARED: Option<BusParams> = None;

/// Parameters for emulator runs only (the emulator DDC0 build, feature `emulator-fpga-bus`; 0134
/// (a)), from the cleared HIS 80 and the emulator model's behaviour as cleared by gate review 36
/// (Annex P "Emulator DDC0 build"; 0134 H1): STB and CMD active-high (HIS 80, MEDIUM; the model
/// takes them so), a byte latched on STB rising with CMD high for a command (the model's choice),
/// DRDY rising (HIS 80; the model pulses rising edges). The model checks no timing (0134 H1), so
/// set-up, strobe width and turnaround are 0. These are the model's values, never the radio's
/// (F4-Q1 stays open): no other build holds this constant.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
pub const EMULATOR: Option<BusParams> = Some(BusParams { strobe_active_high: true, cmd_active_high: true, setup_ns: 0, strobe_ns: 0, turnaround_ns: 0, drdy_rising: true });

/// Permission to drive the FPGA bus. Made only by [`permit`].
// The private field seals the struct against every other module of this crate too, which
// `#[non_exhaustive]` would not (it only seals it against other crates).
#[allow(clippy::manual_non_exhaustive)]
#[derive(Debug)]
pub struct BusPermit {
    pub params: BusParams,
    /// `params`' waits in core cycles ([`BusWaits::of`]), built with the permit's constant.
    pub waits: BusWaits,
    _sealed: (),
}

/// The radio's permit's parameters with their waits, worked out at compile time (every build but
/// the emulator DDC0 build, and the host tests).
#[cfg(any(test, not(feature = "emulator-fpga-bus")))]
const CLEARED_PERMIT: Option<(BusParams, BusWaits)> = match CLEARED {
    Some(p) => Some((p, BusWaits::of(&p))),
    None => None,
};

/// The emulator DDC0 build's, likewise.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
const EMULATOR_PERMIT: Option<(BusParams, BusWaits)> = match EMULATOR {
    Some(p) => Some((p, BusWaits::of(&p))),
    None => None,
};

/// This build's one permit source: [`EMULATOR`] in the emulator DDC0 build, else [`CLEARED`],
/// as [`permit`] takes them.
#[cfg(feature = "emulator-fpga-bus")]
const BUILD_PERMIT: Option<(BusParams, BusWaits)> = EMULATOR_PERMIT;
#[cfg(not(feature = "emulator-fpga-bus"))]
const BUILD_PERMIT: Option<(BusParams, BusWaits)> = CLEARED_PERMIT;

/// The waits of this build's permit as constants, for the board's waits counted at build time
/// (P2-1; gate's view: the constants are the cleared permit's values only). Every permit
/// [`permit`] makes in this build carries exactly these waits (tests below). Without a permit
/// source no bus code runs; the constant is then the longest wait, never a short one.
pub const BUILD_WAITS: BusWaits = match BUILD_PERMIT {
    Some((_, w)) => w,
    None => BusWaits { setup: u32::MAX, strobe: u32::MAX, turnaround: u32::MAX },
};

impl BusPermit {
    /// A permit for host tests of code that needs one (the frame layout); never in a build.
    #[cfg(test)]
    pub(crate) fn for_test() -> BusPermit {
        let params = BusParams { strobe_active_high: true, cmd_active_high: true, setup_ns: 0, strobe_ns: 0, turnaround_ns: 0, drdy_rising: true };
        BusPermit { params, waits: BusWaits::of(&params), _sealed: () }
    }
}

/// The bus permit of this build, if any. Every FPGA bus access takes one, the DRDY interrupt's
/// included, so this is the bus path itself.
///
/// The emulator DDC0 build (feature `emulator-fpga-bus`, set only by the app's `emu-ddc0`; 0134
/// (a) items 2 and 3): [`EMULATOR`], and only while the emulator's identity is present, read here
/// at every call, as 0129 reads it in the key path. The Main reads 0 there ([HIS] HIS 10), so the
/// gate stays closed on a radio however the image got there (an SWD flash goes past the boot and
/// update checks). Absent, the gate stays closed and [`closed_for_identity_first`] tells the
/// build to log why.
pub fn permit() -> Option<BusPermit> {
    #[cfg(feature = "emulator-fpga-bus")]
    {
        emulator_permit(EMULATOR_PERMIT, identity_word, &CLOSED)
    }
    #[cfg(not(feature = "emulator-fpga-bus"))]
    {
        CLEARED_PERMIT.map(|(params, waits)| BusPermit { params, waits, _sealed: () })
    }
}

/// The emulator DDC0 build's permit, given its parameters and the identity read (0134 (a) item
/// 3). The identity is read only when there are parameters to open the gate with.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
fn emulator_permit(permit: Option<(BusParams, BusWaits)>, read_identity: impl FnOnce() -> u32, closed: &ClosedReport) -> Option<BusPermit> {
    let (params, waits) = permit?;
    if crate::emu_keys::may_key(read_identity()) {
        Some(BusPermit { params, waits, _sealed: () })
    } else {
        closed.closed.store(true, core::sync::atomic::Ordering::Relaxed);
        None
    }
}

/// The word at the emulator's identity address ([`crate::emu_keys::IDENTITY_ADDR`]; [HIS] HIS 10:
/// undefined space that reads 0 on the Main, with no bus error).
#[cfg(all(feature = "emulator-fpga-bus", target_os = "none"))]
fn identity_word() -> u32 {
    // SAFETY: a 32-bit read of undefined space inside the PWR block, which reads 0 on the Main
    // and faults nothing ([HIS] HIS 10); the emulator answers its identity there (0129).
    unsafe { core::ptr::read_volatile(crate::emu_keys::IDENTITY_ADDR as *const u32) }
}

/// A host build of the feature (its tests): never the emulator, unless a test of this module sets
/// the word (`tests::HOST_IDENTITY`, per test thread), so that a test reaches `permit`'s open path.
#[cfg(all(feature = "emulator-fpga-bus", not(target_os = "none")))]
fn identity_word() -> u32 {
    #[cfg(test)]
    {
        tests::HOST_IDENTITY.with(|c| c.get())
    }
    #[cfg(not(test))]
    {
        0
    }
}

/// Whether the gate stayed closed for a missing identity, and whether that was reported.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
struct ClosedReport {
    closed: core::sync::atomic::AtomicBool,
    reported: core::sync::atomic::AtomicBool,
}

#[cfg(any(test, feature = "emulator-fpga-bus"))]
impl ClosedReport {
    const fn new() -> Self {
        ClosedReport { closed: core::sync::atomic::AtomicBool::new(false), reported: core::sync::atomic::AtomicBool::new(false) }
    }

    fn first(&self) -> bool {
        use core::sync::atomic::Ordering::Relaxed;
        self.closed.load(Relaxed) && !self.reported.swap(true, Relaxed)
    }
}

#[cfg(any(test, feature = "emulator-fpga-bus"))]
static CLOSED: ClosedReport = ClosedReport::new();

/// True once, the first time it is asked after the gate stayed closed for a missing identity: the
/// emulator DDC0 build then logs [`NO_IDENTITY`] (0134 (a) item 3: "the build logs why"), once per
/// start, not once per DRDY.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
pub fn closed_for_identity_first() -> bool {
    CLOSED.first()
}

/// The log line of a gate kept closed for a missing identity, logged as "TEST " followed by this
/// text (board/check-no-test-text.py: never in a release image).
#[cfg(any(test, feature = "emulator-fpga-bus"))]
pub const NO_IDENTITY: &str = "emu-ddc0: no emulator identity: FPGA bus gate closed";

/// The BSRR word that sets pin `n` (0-15) of a port high, or low (RM0468 GPIO BSRR: BSn at bit n,
/// BRn at bit n + 16).
pub const fn bsrr_pin(n: usize, high: bool) -> u32 {
    if high { 1 << n } else { 1 << (n + 16) }
}

/// The strobes of one I/Q sample in an RX I&Q read: six, one a byte ([HIS] HIS 80, F4-Q4).
pub const SAMPLE_STROBES: usize = 6;

/// One byte's bus cycle of a read, as the board does it (board/app fpga.rs): STB to its active
/// level and the strobe wait (with its read-back and DSB), the data latched from D0-D7, STB back
/// and the set-up wait. [`read_bytes`] runs it; the host tests record it.
pub trait ReadCycle {
    fn strobe_on(&self);
    fn latch(&self) -> u8;
    fn strobe_off(&self);
}

/// Read `out.len()` bytes, one bus cycle each, in order (P2-2): whole samples as six cycles
/// unrolled (no loop test between a sample's bytes), then any bytes left one at a time (a ring
/// wrap can split a sample: rx.rs Ring::push_with). The same cycles in the same order as a loop
/// over the bytes, for every length (tested 0 to 48).
#[inline(always)]
pub fn read_bytes<B: ReadCycle>(bus: &B, out: &mut [u8]) {
    let (samples, rest) = out.as_chunks_mut::<SAMPLE_STROBES>();
    for s in samples {
        // Written out: the six cycles of a sample with no loop test between them (an array
        // expression's elements are evaluated left to right).
        *s = [read_cycle(bus), read_cycle(bus), read_cycle(bus), read_cycle(bus), read_cycle(bus), read_cycle(bus)];
    }
    for b in rest {
        *b = read_cycle(bus);
    }
}

#[inline(always)]
fn read_cycle<B: ReadCycle>(bus: &B) -> u8 {
    bus.strobe_on();
    let b = bus.latch();
    bus.strobe_off();
    b
}

/// Commands that MUST NOT be sent ([HIS] HIS 80; 0x0B since his/next 7ca84726, gate review 51:
/// an 8-byte read of factory firmware V2.0.1, meaning unknown).
pub const FORBIDDEN_COMMANDS: [u8; 5] = [0x05, 0x06, 0x09, 0x0A, 0x0B];

/// The commands this firmware may send, with a permit ([HIS] HIS 80 command table).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Command {
    Loopback = 0x00,
    Config = 0x01,
    Status = 0x02,
    RxIq = 0x04,
    Version = 0x08,
}

impl Command {
    pub const fn code(self) -> u8 {
        self as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_d0_d7_direction_changes_bits_0_to_15_only_every_other_bit_kept_on_all_32() {
        // fw-m4's R1 note (coordinator, 10 Dec): one MODER read-modify-write each way. Every bit
        // 16-31 (PE8-PE15: CMD, STB, DRDY and the rest) comes through exactly; bits 0-15 become
        // 01 per pin (output) or 00 (input).
        let mut patterns = std::vec![0u32, u32::MAX, 0xA5A5_A5A5, 0x5A5A_5A5A, 0x0001_5555, 0xFFFF_0000];
        for b in 0..32 {
            patterns.push(1 << b);
            patterns.push(!(1u32 << b));
        }
        for m in patterns {
            let (o, i) = (moder_d0_d7_out(m), moder_d0_d7_in(m));
            for b in 16..32 {
                assert_eq!(o >> b & 1, m >> b & 1, "out: bit {b} of {m:#010x} kept");
                assert_eq!(i >> b & 1, m >> b & 1, "in: bit {b} of {m:#010x} kept");
            }
            for pin in 0..8 {
                assert_eq!(o >> (2 * pin) & 0b11, 0b01, "out: PE{pin} an output, from {m:#010x}");
                assert_eq!(i >> (2 * pin) & 0b11, 0b00, "in: PE{pin} an input, from {m:#010x}");
            }
        }
    }

    /// EXTI line 10 for the tests below: the CPU pending bit is set by an edge only while the
    /// line is unmasked (`latch_masked` false, as emu's EXTI model, Renode's STM32H7_EXTI, does),
    /// or always (true, the other way an EXTI block may work; the chip's behaviour, RM0468, is
    /// not relied on).
    struct Line10 {
        pr: bool,
        imr: bool,
        latch_masked: bool,
        served: u32,
    }

    impl Line10 {
        fn edge(&mut self) {
            if self.imr || self.latch_masked {
                self.pr = true;
            }
        }
        /// embassy's on_irq for line 10: mask it if pending, then clear its pending bit.
        fn embassy(&mut self) {
            if self.pr {
                self.imr = false;
                self.pr = false;
            }
        }
    }

    #[test]
    fn a_drdy_edge_during_the_entry_is_served_and_line_10_is_never_left_masked() {
        // fw-m4's report on the wfe residual: with embassy's handler first, line 10 was masked
        // from embassy's mask to the DRDY handler's rearm, and an edge in that window was lost
        // on an EXTI that does not latch a masked line. Now: DrdyHandler first (drdy_first),
        // embassy, then DrdyAfterEmbassy (drdy_after_embassy).
        let entry = |l: &mut Line10, edges_during: &[u8]| {
            let edge_during = |k| edges_during.contains(&k);
            // DrdyHandler, before embassy's.
            let (serve, clear) = drdy_first(l.pr, true);
            if clear {
                l.pr = false;
            }
            if serve {
                l.served += 1;
            }
            if edge_during(1) {
                l.edge(); // during the first handler's service
            }
            l.embassy();
            if edge_during(2) {
                l.edge(); // in embassy's handler, after its mask (if it masked)
            }
            let (serve, unmask) = drdy_after_embassy(!l.imr, true);
            if unmask {
                l.imr = true;
            }
            if serve {
                l.served += 1;
            }
        };
        for latch_masked in [false, true] {
            // The edge that starts the entry, a second edge during the first handler's service:
            // both served, the line unmasked after.
            let mut l = Line10 { pr: false, imr: true, latch_masked, served: 0 };
            l.edge();
            entry(&mut l, &[1]);
            assert_eq!((l.served, l.imr), (2, true), "latch_masked {latch_masked}");
            // One edge only: served once, never masked.
            let mut l = Line10 { pr: false, imr: true, latch_masked, served: 0 };
            l.edge();
            entry(&mut l, &[]);
            assert_eq!((l.served, l.imr, l.pr), (1, true, false));
            // An edge in embassy's own run, after it masked (if any): with nothing pending at its
            // read there is no mask, so the edge pends and the next entry serves it.
            let mut l = Line10 { pr: false, imr: true, latch_masked, served: 0 };
            l.edge();
            entry(&mut l, &[2]);
            assert!(l.imr && l.pr, "pending for the next entry");
            entry(&mut l, &[]);
            assert_eq!(l.served, 2);
        }
        // The window that remains (fw-m2's T1): an edge during the first service, then another
        // between embassy's mask and the unmask after it. On an EXTI that does not latch a masked
        // line (emu's model) the second is lost; that span is closed while one service plus
        // embassy's run stays under the shortest DRDY period (drdy_first's doc). On one that
        // latches, it pends and the next entry serves it.
        let mut l = Line10 { pr: false, imr: true, latch_masked: false, served: 0 };
        l.edge();
        entry(&mut l, &[1, 2]);
        assert_eq!((l.served, l.imr, l.pr), (2, true, false), "not latched: the third edge is lost");
        let mut l = Line10 { pr: false, imr: true, latch_masked: true, served: 0 };
        l.edge();
        entry(&mut l, &[1, 2]);
        assert_eq!((l.served, l.imr, l.pr), (2, true, true), "latched: pending for the next entry");
        entry(&mut l, &[]);
        assert_eq!(l.served, 3);
        // The old order, for the record: embassy first masks line 10, an edge before the rearm is
        // lost on an EXTI that does not latch a masked line.
        let mut l = Line10 { pr: false, imr: true, latch_masked: false, served: 0 };
        l.edge();
        l.embassy();
        l.edge(); // in the old window
        let fired = !l.imr;
        l.imr = true;
        l.served += fired as u32;
        assert_eq!((l.served, l.pr), (1, false), "the old order lost the second edge");
        // Reader off: nothing served, a stray pending bit cleared, the line left as stop left it.
        assert_eq!(drdy_first(true, false), (false, true));
        assert_eq!(drdy_after_embassy(true, false), (false, false));
    }

    /// embassy's on_irq on the registers (vendored embassy-stm32 0.6.0, exti): the lines found
    /// pending are masked, their wakers woken, their pending bits cleared (write 1 to clear).
    fn embassy_on_irq(imr: &mut u32, pr: &mut u32, woken: &mut u32) {
        let bits = *pr & 0x0000_FFFF;
        *imr &= !bits;
        *woken |= bits;
        *pr &= !bits;
    }

    #[test]
    fn embassy_runs_only_when_a_line_it_acts_on_is_pending_and_skipping_it_leaves_the_same_state_q3() {
        // Q3 on emu's IMR1 record of tr15: the decision on PR1, and that a skipped run is one that
        // would have changed nothing (IMR1, PR1, no waker).
        assert!(!embassy_needed(0));
        for line in 0..32 {
            assert_eq!(embassy_needed(1 << line), line < 16, "line {line}");
        }
        assert!(embassy_needed(1 << 10 | 1 << 13), "DRDY and the CH394 INT#");
        assert!(!embassy_needed(0xFFFF_0000), "lines 16 to 31: not embassy's");
        let mut x: u32 = 0x9E37_79B9;
        let mut rnd = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            x
        };
        for k in 0..20_000 {
            let imr0 = rnd();
            // Every fourth PR1 with lines 0 to 15 clear, so both outcomes are covered.
            let pr0 = if k % 4 == 0 { rnd() & 0xFFFF_0000 } else { rnd() };
            let (mut imr, mut pr, mut woken) = (imr0, pr0, 0u32);
            embassy_on_irq(&mut imr, &mut pr, &mut woken);
            let changed = (imr, pr, woken) != (imr0, pr0, 0);
            assert_eq!(embassy_needed(pr0), changed, "PR1 {pr0:#010x} IMR1 {imr0:#010x}");
        }
    }

    #[test]
    fn the_d0_d7_bsrr_word_sets_or_resets_each_data_pin_by_its_bit_and_no_other_pin() {
        // For every byte: the word the former per-pin loop built (set bit n if bit n is 1, else
        // reset bit 16 + n), and no bit outside 0-7 and 16-23.
        for byte in 0..=255u8 {
            let mut want = 0u32;
            for n in 0..8 {
                want |= if byte & (1 << n) != 0 { 1 << n } else { 1 << (16 + n) };
            }
            let w = bsrr_d0_d7(byte);
            assert_eq!(w, want, "byte {byte:#04x}");
            assert_eq!(w & !0x00FF_00FF, 0, "byte {byte:#04x}: only PE0-PE7");
        }
    }

    #[test]
    fn the_permits_waits_are_its_parameters_in_core_cycles_as_the_board_counted_them() {
        // The same rounding as the board's former wait_ns: ns * 64 MHz / 1e9 + 1.
        assert_eq!(wait_cycles(0), 1);
        assert_eq!(wait_cycles(15), 1);
        assert_eq!(wait_cycles(16), 2);
        assert_eq!(wait_cycles(1_000), 65);
        assert_eq!(wait_cycles(u32::MAX), ((u32::MAX as u64 * 64_000_000) / 1_000_000_000 + 1) as u32);
        let p = BusParams { strobe_active_high: true, cmd_active_high: true, setup_ns: 30, strobe_ns: 100, turnaround_ns: 1_000, drdy_rising: true };
        assert_eq!(BusWaits::of(&p), BusWaits { setup: 2, strobe: 7, turnaround: 65 });
        assert_eq!(EMULATOR_PERMIT, EMULATOR.map(|e| (e, BusWaits::of(&e))));
        assert_eq!(CLEARED_PERMIT, None);
    }

    #[cfg(feature = "emulator-fpga-bus")]
    std::thread_local! {
        /// The word `identity_word` reads in this module's host tests, per test thread.
        pub(super) static HOST_IDENTITY: core::cell::Cell<u32> = const { core::cell::Cell::new(0) };
    }

    /// The emulator DDC0 build's own path (feature emulator-fpga-bus; 0134 (a) item 3): `permit`
    /// opens with EMULATOR only while the emulator's identity reads; the Main's 0 keeps it closed.
    /// (The mutation sweep of 25b5f69d: `permit`'s body as `None` survived without it.)
    #[cfg(feature = "emulator-fpga-bus")]
    #[test]
    fn permit_opens_with_the_emulators_identity_only_in_the_emulator_ddc0_build_0134() {
        HOST_IDENTITY.with(|c| c.set(crate::emu_keys::IDENTITY));
        assert_eq!(permit().map(|p| p.params), EMULATOR, "open, with the emulator's parameters");
        HOST_IDENTITY.with(|c| c.set(0));
        assert!(permit().is_none(), "closed with the Main's 0");
    }

    #[test]
    fn the_emulator_ddc0_permit_needs_its_parameters_and_the_emulators_identity_0134() {
        // 0134 (a) items 2 and 3. The test values below are only this test's.
        let params = BusParams { strobe_active_high: true, cmd_active_high: true, setup_ns: 1, strobe_ns: 1, turnaround_ns: 1, drdy_rising: true };
        // A report of this test's own (the build's is shared with every caller of permit).
        let report = ClosedReport::new();
        // No parameters: no read at all.
        assert!(emulator_permit(None, || panic!("no identity read without parameters"), &report).is_none());
        assert!(!report.first(), "nothing to log: the gate is closed by its parameters");
        // The Main reads 0 there ([HIS] HIS 10), and any other word: closed, logged once.
        for word in [0, 1, crate::emu_keys::IDENTITY ^ 1, u32::MAX] {
            assert!(emulator_permit(Some((params, BusWaits::of(&params))), || word, &report).is_none(), "{word:#x}");
        }
        assert!(report.first(), "logged");
        assert!(!report.first(), "once per start, not once per DRDY");
        // The emulator's identity: open, with the parameters given.
        assert_eq!(emulator_permit(Some((params, BusWaits::of(&params))), || crate::emu_keys::IDENTITY, &report).map(|p| p.params), Some(params));
        // The emulator's parameters (0134 H1): active-high strobes, DRDY rising, no timing.
        assert_eq!(EMULATOR, Some(BusParams { strobe_active_high: true, cmd_active_high: true, setup_ns: 0, strobe_ns: 0, turnaround_ns: 0, drdy_rising: true }));
    }

    /// P2-1: the board counts its waits from BUILD_WAITS at build time, so every permit of the
    /// build must carry the same waits. In the emulator DDC0 build they are EMULATOR's; in every
    /// other build CLEARED's, and while that is None the longest.
    #[test]
    fn the_build_waits_are_the_waits_of_every_permit_of_this_build_p2_1() {
        #[cfg(feature = "emulator-fpga-bus")]
        {
            assert_eq!(BUILD_WAITS, BusWaits::of(&EMULATOR.unwrap()));
            assert_eq!(BUILD_WAITS, BusWaits { setup: 1, strobe: 1, turnaround: 1 });
            HOST_IDENTITY.with(|c| c.set(crate::emu_keys::IDENTITY));
            assert_eq!(permit().map(|p| p.waits), Some(BUILD_WAITS));
            HOST_IDENTITY.with(|c| c.set(0));
        }
        #[cfg(not(feature = "emulator-fpga-bus"))]
        {
            assert_eq!(BUILD_WAITS, CLEARED.map_or(BusWaits { setup: u32::MAX, strobe: u32::MAX, turnaround: u32::MAX }, |c| BusWaits::of(&c)));
            if let Some(p) = permit() {
                assert_eq!(p.waits, BUILD_WAITS);
            }
        }
    }

    /// P2-2: the unrolled read makes the same bus cycles in the same order as a loop over the
    /// bytes, and puts each latched byte where that loop would, for every length 0 to 48 (up to
    /// eight samples, the most a DRDY brings), split anywhere as a ring wrap splits it.
    #[test]
    fn the_unrolled_read_is_the_byte_loops_bus_sequence_for_0_to_48_bytes_p2_2() {
        use std::cell::{Cell, RefCell};
        #[derive(Debug, PartialEq, Clone, Copy)]
        enum Op {
            On,
            Latch(u8),
            Off,
        }
        struct Rec {
            ops: RefCell<Vec<Op>>,
            next: Cell<u8>,
        }
        impl ReadCycle for Rec {
            fn strobe_on(&self) {
                self.ops.borrow_mut().push(Op::On);
            }
            fn latch(&self) -> u8 {
                let v = self.next.get();
                self.next.set(v.wrapping_mul(29).wrapping_add(7));
                self.ops.borrow_mut().push(Op::Latch(v));
                v
            }
            fn strobe_off(&self) {
                self.ops.borrow_mut().push(Op::Off);
            }
        }
        let rec = || Rec { ops: RefCell::new(Vec::new()), next: Cell::new(3) };
        for n in 0..=48usize {
            for split in 0..=n {
                let r = rec();
                let mut out = vec![0xEEu8; n];
                let (x, y) = out.split_at_mut(split);
                read_bytes(&r, x);
                read_bytes(&r, y);
                // The reference: a plain loop over the bytes, as Bus::read was.
                let reference = rec();
                let mut want = vec![0xEEu8; n];
                for b in want.iter_mut() {
                    reference.strobe_on();
                    *b = reference.latch();
                    reference.strobe_off();
                }
                assert_eq!(*r.ops.borrow(), *reference.ops.borrow(), "n {n} split {split}");
                assert_eq!(out, want, "n {n} split {split}");
                assert_eq!(r.ops.borrow().len(), 3 * n);
            }
        }
        assert_eq!(SAMPLE_STROBES, 6);
    }

    #[test]
    fn bsrr_pin_sets_or_resets_one_pin() {
        for n in 0..16 {
            assert_eq!(bsrr_pin(n, true), 1 << n);
            assert_eq!(bsrr_pin(n, false), 1 << (n + 16));
        }
        assert_eq!(bsrr_pin(9, true), 0x0000_0200);
        assert_eq!(bsrr_pin(9, false), 0x0200_0000);
    }

    #[test]
    fn gate_holds_by_default() {
        assert_eq!(CLEARED, None);
        // EMULATOR exists only in the emulator DDC0 build and its host tests; without
        // emulator-fpga-bus permit() takes CLEARED alone.
        assert!(permit().is_none(), "no FPGA bus permit may exist in this build");
    }

    #[test]
    fn forbidden_commands_are_not_sendable() {
        for c in [Command::Loopback, Command::Config, Command::Status, Command::RxIq, Command::Version] {
            assert!(!FORBIDDEN_COMMANDS.contains(&c.code()), "{c:?}");
        }
        // TX I&Q (0x03) is not in the list either: no TX path in this build.
        for code in 0u8..=0xFF {
            if FORBIDDEN_COMMANDS.contains(&code) {
                assert!(![0x00, 0x01, 0x02, 0x04, 0x08].contains(&code));
            }
        }
    }
}
