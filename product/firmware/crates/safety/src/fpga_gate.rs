// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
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

/// DRDY's EXTI line 10 at EXTI15_10's entry, in the handler bound first (rx.rs DrdyHandler):
/// with `pending` (the CPU pending bit of line 10) and the reader on, serve the DRDY; clear the
/// pending bit whenever it is set. Nothing on this vector masks line 10: its IMR1 bit is written
/// only by rx::start and rx::stop (fpga.rs drdy_irq), and the CH394 INT# handler bound after it
/// touches line 13's bits only ([`ch394_int_pending`]; keyed 48's M1, openg7250's go). An edge
/// while EXTI10 is masked in EXTI_CPUIMR1 sets no pending bit, so unmasking the line later gives
/// no interrupt for it ([HIS] HIS 80 at f36227a6: RM0468 §20.5, Table 144, §20.6.18; VERIFIED);
/// with no mask there is no such window. An edge during a service sets the pending bit again;
/// the handler serves it in the same entry, up to [`DRDY_SERVES_PER_ENTRY`], and one left after
/// that keeps the vector pending for the next entry. An edge while the bit is still set merges
/// with it (one bit per line, not a count; [HIS] HIS 80, RM0468 §20.6.20).
///
/// The permit (rx.rs takes it in the handler) is the build's constant on a radio build, and on
/// the emulator build exists only while the emulator's identity reads true, which does not change
/// during a run; the reader is only started with a permit. If it were absent with the reader on,
/// the handler clears line 10's pending bit without the bus and serves nothing (fw-m2's N1).
/// Returns (serve, clear).
pub const fn drdy_first(pending: bool, reader_on: bool) -> (bool, bool) {
    (pending && reader_on, pending)
}

/// The most DRDY services one EXTI15_10 entry makes (M1): the edge that caused the entry and one
/// that came during its service. A further one stays pending, and the vector is entered again.
pub const DRDY_SERVES_PER_ENTRY: u32 = 2;

/// DL1 (spec ba97dbad, A3.10: a fixed budget of DRDY work per millisecond; shed edges are
/// unintended losses of B11.7): the DRDY service's time in one 1 ms slice, us, at most. Past it
/// the slice's further edges are shed (their pending bit cleared without a serve), so thread mode
/// and the safety executor always have the rest of every millisecond, whatever the edges do. In
/// normal streaming the service takes about 10 % at 48 kS/s and 35 % at 192 kS/s of a slice
/// (emu's load lines), so nothing is shed.
pub const DRDY_BUDGET_US: u32 = 500;
/// The slice: one step of A3.6's backstop counter (1 ms; board backstop.rs), its µs from TIM6's
/// counter (0 to 999): neither on embassy's clock, which a DRDY storm holds off.
pub const DRDY_SLICE_US: u32 = 1_000;

/// DL1's time kept, `busy_us` at the slice `slice_kept`, carried to the slice `slice_now`: less the
/// budget for each slice gone, never below 0 (a leaky bucket of [`DRDY_BUDGET_US`] a slice). An
/// entry dearer than the budget is not forgotten at the next slice (emu's T-B6-09 on 987f7d80: one
/// entry about 900 us, back to back, each the first of its slice and admitted at 0): the edges
/// after it are shed until its debt is paid, so over any few slices the vector keeps to about the
/// budget's share, whatever one entry costs. A counter that went back counts as many slices gone.
pub const fn drdy_carry(slice_now: u32, slice_kept: u32, busy_us: u32) -> u32 {
    let gone = slice_now.wrapping_sub(slice_kept);
    busy_us.saturating_sub(gone.saturating_mul(DRDY_BUDGET_US))
}

/// At an EXTI15_10 entry with line 10 pending: the slice now (the backstop's counter), the slice
/// and the time the handler last kept. Returns (serve, the slice and time to keep): the time
/// carried to this slice ([`drdy_carry`]); under the budget the edge is served, else shed.
pub const fn drdy_admit(slice_now: u32, slice_kept: u32, busy_us: u32) -> (bool, u32, u32) {
    let busy = drdy_carry(slice_now, slice_kept, busy_us);
    (busy < DRDY_BUDGET_US, slice_now, busy)
}

/// Inside an entry, before its second serve (board rx.rs; [`DRDY_SERVES_PER_ENTRY`]): the time the
/// entry was admitted with, `busy_us`, and its own time so far, `entry_us` (ExtiEnter's TIM6 time
/// to now). The second block is read only while both together stay under the budget, so one
/// entry is at most one block past it (emu's T-B6-09 on 987f7d80: an entry about 900 us).
pub const fn drdy_serve_again(busy_us: u32, entry_us: u32) -> bool {
    busy_us.saturating_add(entry_us) < DRDY_BUDGET_US
}

/// The service's time from TIM6's counter at entry `t0` to exit `t1` (each 0 to 999, counting up
/// and wrapping each ms), us: a service is far shorter than a slice.
pub const fn drdy_spent_us(t0: u32, t1: u32) -> u32 {
    (t1 + DRDY_SLICE_US - t0) % DRDY_SLICE_US
}

/// At EXTI15_10's leave (board rx.rs dl1_leave, from ExtiLeave): the entry's whole time `spent_us`
/// (ExtiEnter's TIM6 time to ExtiLeave's) added to the slice the handler keeps, for every entry,
/// served, shed or line 13's alone, so DL1's budget bounds the vector, not only its services
/// (emu's T-B6-09 on 987f7d80). The time kept is carried to the slice the entry ends in
/// ([`drdy_carry`]), and the entry counts there whole. Returns the slice and time to keep.
pub const fn drdy_leave(slice_now: u32, slice_kept: u32, busy_us: u32, spent_us: u32) -> (u32, u32) {
    let busy = drdy_carry(slice_now, slice_kept, busy_us);
    (slice_now, busy.saturating_add(spent_us))
}

/// The CH394 INT#'s EXTI line: PC13, line 13 (net.rs Ch394Int).
pub const CH394_INT_LINE: u32 = 13;

/// Whether EXTI15_10's entry wakes the net task's INT# wait (net.rs Ch394IntHandler, bound after
/// DrdyHandler in place of embassy's EXTI handler; M1): line 13 pending in `pr`, EXTI PR1 read
/// once. The handler then clears [`ch394_int_clear_word`] only; it never masks a line.
pub const fn ch394_int_pending(pr: u32) -> bool {
    pr & ch394_int_clear_word() != 0
}

/// The INT# handler's PR1 write (write 1 to clear): line 13's bit alone, never line 10's.
pub const fn ch394_int_clear_word() -> u32 {
    1 << CH394_INT_LINE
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

/// B2.3 "during flash work" (0065; [HIS] HIS 80 F4-Q1, MEDIUM: STB and CMD active-high): once the
/// gate is open, STB and CMD are driven low across every erase and program. The board's hold
/// (fpga.rs `hold_for_flash`) drives them to their inactive level, so that level must be low:
/// both strobes active-high. Asserted below for every parameter set a permit can carry, so a
/// set of the other polarity stops the build: the hold would then strobe, and F4-Q1 changed.
pub const fn flash_hold_level_low(p: &BusParams) -> bool {
    p.strobe_active_high && p.cmd_active_high
}

const _: () = assert!(match CLEARED {
    Some(p) => flash_hold_level_low(&p),
    None => true,
});
#[cfg(any(test, feature = "emulator-fpga-bus"))]
const _: () = assert!(match EMULATOR {
    Some(p) => flash_hold_level_low(&p),
    None => true,
});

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

/// [`FORBIDDEN_COMMANDS`] as a bit mask over the codes 0 to 31, built at compile time (every
/// listed code is below 32, asserted here), so the check before every command is a shift and a
/// test, not a search of the list (0149 (a1), lever (iv): about 30 instructions a DRDY service).
pub const FORBIDDEN_MASK: u32 = {
    let mut m = 0u32;
    let mut i = 0;
    while i < FORBIDDEN_COMMANDS.len() {
        assert!(FORBIDDEN_COMMANDS[i] < 32);
        m |= 1 << FORBIDDEN_COMMANDS[i];
        i += 1;
    }
    m
};

/// Whether `code` is on HIS 80's "MUST NOT be sent" list: exactly [`FORBIDDEN_COMMANDS`]'s codes
/// (host-tested on all 256), by [`FORBIDDEN_MASK`].
#[inline(always)]
pub const fn forbidden_command(code: u8) -> bool {
    code < 32 && (FORBIDDEN_MASK >> code) & 1 != 0
}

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
mod dl1_tests {
    use super::*;

    /// DL1: the budget per 1 ms slice; a new slice starts at 0; services in budget are served,
    /// edges past it shed; TIM6's counter wraps each ms.
    #[test]
    fn the_drdy_service_keeps_to_its_budget_per_slice_and_sheds_past_it_dl1() {
        // Normal 192 kS/s: 48 services of about 7 us in a slice, 336 us: never shed.
        let (mut slice, mut busy) = (5u32, 0u32);
        for _ in 0..48 {
            let (serve, s, b) = drdy_admit(5, slice, busy);
            assert!(serve);
            slice = s;
            busy = b + 7;
        }
        assert_eq!(busy, 336);
        // A storm: services of 20 us back to back. Served until 500 us, then shed for the rest of
        // the slice; the next slice serves again.
        let (mut slice, mut busy, mut served, mut shed) = (9u32, 0u32, 0, 0);
        for _ in 0..200 {
            let (serve, s, b) = drdy_admit(9, slice, busy);
            slice = s;
            busy = b;
            if serve {
                served += 1;
                busy += 20;
            } else {
                shed += 1;
            }
        }
        assert_eq!((served, shed), (25, 175), "500 us of service, the rest shed");
        assert_eq!(drdy_admit(10, slice, busy), (true, 10, 0), "the next slice serves again");
        // TIM6's counter: 0 to 999, wrapping each ms.
        assert_eq!((drdy_spent_us(100, 107), drdy_spent_us(995, 3), drdy_spent_us(0, 0)), (7, 8, 0));
    }

    /// How DL1 counts, for the model: as on 987f7d80 (the service's middle only, a slice's time
    /// from 0), as on 52fcfaa7 (the whole vector, a slice's time from 0, no test before a second
    /// block), or as now (the whole vector carried over slices, drdy_serve_again).
    #[derive(Clone, Copy, PartialEq)]
    enum Count {
        Middle,
        WholePerSlice,
        Carried,
    }

    /// What the model gives: thread mode's cycles per 1 ms slice, and its longest gap, cycles.
    struct Run {
        thread: std::vec::Vec<u64>,
        gap_max: u64,
    }

    /// The vector at 64 MHz with DRDY edges at 48 kHz (1333 cycles a period), entries back to back
    /// while one is pending, as the NVIC tail-chains them; up to DRDY_SERVES_PER_ENTRY blocks an
    /// entry, the second while an edge came during the first. `serve`: a block's cycles; `shed`: a
    /// shed entry's; `middle`: the part of a serve 987f7d80 counted.
    fn model(count: Count, serve: u64, shed: u64, middle: u64, slices: u64) -> Run {
        const HZ: u64 = 64_000_000;
        const SLICE: u64 = HZ / 1_000;
        // Stacking before ExtiEnter's time, and the return after ExtiLeave's: in each entry's cost.
        const PRE: u64 = 12;
        const POST: u64 = 10;
        let end_all = slices * SLICE;
        let edge = |k: u64| k * HZ / 48_000;
        let us = |c: u64| ((c / 64) % 1_000) as u32;
        let ctr = |c: u64| (c / SLICE) as u32;
        let reset = |now: u32, kept: u32, busy: u32| if now != kept { 0 } else { busy };
        let (mut slice, mut busy) = (0u32, 0u32);
        let mut thread = std::vec![0u64; slices as usize];
        let (mut t, mut k, mut pending) = (0u64, 0u64, false);
        let (mut gap_from, mut gap_max) = (0u64, 0u64);
        while t < end_all {
            if !pending {
                // Thread mode runs to the next edge.
                let e = edge(k).max(t);
                if e > t {
                    gap_max = gap_max.max(t - gap_from);
                    gap_from = e.min(end_all);
                }
                let mut c = t;
                while c < e.min(end_all) {
                    let stop = ((c / SLICE + 1) * SLICE).min(e);
                    thread[(c / SLICE) as usize] += stop - c;
                    c = stop;
                }
                t = e;
                k += 1;
                pending = true;
                continue;
            }
            t += PRE;
            let t0 = t;
            let (ok, s, b) = match count {
                Count::Carried => drdy_admit(ctr(t), slice, busy),
                _ => {
                    let b = reset(ctr(t), slice, busy);
                    (b < DRDY_BUDGET_US, ctr(t), b)
                }
            };
            slice = s;
            busy = b;
            if ok {
                let mut served = 0;
                while pending && served < DRDY_SERVES_PER_ENTRY {
                    if served != 0 && count == Count::Carried && !drdy_serve_again(busy, drdy_spent_us(us(t0), us(t))) {
                        break;
                    }
                    pending = false;
                    t += serve;
                    if count == Count::Middle {
                        busy = busy.wrapping_add(drdy_spent_us(us(t0), us(t0 + middle)));
                    }
                    served += 1;
                    while edge(k) <= t {
                        k += 1;
                        pending = true;
                    }
                }
            } else {
                pending = false;
                t += shed;
            }
            match count {
                Count::Carried => (slice, busy) = drdy_leave(ctr(t), slice, busy, drdy_spent_us(us(t0), us(t))),
                Count::WholePerSlice => {
                    busy = reset(ctr(t), slice, busy).saturating_add(drdy_spent_us(us(t0), us(t)));
                    slice = ctr(t);
                }
                Count::Middle => {}
            }
            t += POST;
            while edge(k) <= t {
                k += 1;
                pending = true;
            }
        }
        Run { thread, gap_max: gap_max.max(t.min(end_all) - gap_from) }
    }

    #[test]
    fn dl1_counts_the_whole_vector_so_a_drdy_storm_at_48_khz_leaves_thread_mode_its_share_t_b6_09() {
        // emu's T-B6-09 on 987f7d80 (kd, armed): every sample for 2 ms inside EXTI15_10 at 48 kHz,
        // serves and late losses, the IWDG's reset. Here a block costs more than a period (1 400
        // cycles against 1 333) and a shed entry 400 (the floor's figure, rounded up); only 300
        // cycles of a serve lie between 987f7d80's t0 and t1.
        let (serve, shed, middle) = (1_400u64, 400u64, 300u64);
        let old = model(Count::Middle, serve, shed, middle, 20);
        assert!(old.thread[2..].iter().all(|&c| c == 0), "as on 987f7d80: thread mode never runs: {:?}", old.thread);
        for count in [Count::WholePerSlice, Count::Carried] {
            let r = model(count, serve, shed, middle, 20);
            // The floor: 1 ms less the budget, two blocks past it, and every other edge shed.
            let floor = 64_000 - DRDY_BUDGET_US as u64 * 64 - 2 * (serve + 22) - 48 * (shed + 22);
            for (i, &c) in r.thread.iter().enumerate().skip(1) {
                assert!(c >= floor, "slice {i}: {c} cycles to thread mode, floor {floor}: {:?}", r.thread);
            }
            assert!(floor >= 64_000 / 10, "the floor is a real share: {floor}");
        }
        // Normal streaming (a block about 10 % of a period): nothing shed, as before.
        let calm = model(Count::Carried, 130, shed, 100, 10);
        assert!(calm.thread[1..].iter().all(|&c| c > 64_000 * 85 / 100), "{:?}", calm.thread);
        // The leave: within a slice the time adds up; carried to the next, less the budget.
        assert_eq!(drdy_leave(5, 5, 480, 30), (5, 510));
        assert_eq!(drdy_leave(6, 5, 480, 30), (6, 30));
        assert_eq!(drdy_leave(6, 5, 900, 30), (6, 430));
        assert_eq!(drdy_leave(5, 5, u32::MAX, 30), (5, u32::MAX));
    }

    #[test]
    fn an_entry_dearer_than_the_budget_is_paid_for_by_sheds_after_it_so_thread_mode_keeps_its_share_t_b6_09() {
        // emu's T-B6-09 on 987f7d80, its snapshot: one entry about 900 us, entered about once per
        // 0.9 ms, back to back; each the first of its slice, admitted at 0 by 52fcfaa7 too. A
        // block here costs 900 us (57 600 cycles); a shed entry 400 cycles.
        let (serve, shed) = (57_600u64, 400u64);
        let per_slice = model(Count::WholePerSlice, serve, shed, 0, 40);
        let starved: u64 = per_slice.thread[2..].iter().sum();
        assert!(starved < 38 * 64_000 / 4, "as on 52fcfaa7: thread mode under a quarter: {:?}", per_slice.thread);
        let r = model(Count::Carried, serve, shed, 0, 40);
        // Thread mode keeps at least 35 % of every 8 ms and 25 % of every 4 ms: a 900 us block
        // about every 2 to 3 ms (the bucket lets one block past the budget, so two may fall in
        // adjacent slices), and the free slices' edges shed. With sheds of 400 cycles (the
        // floor's figure, far above emu's measured entry) a free slice loses about 31 % to them,
        // and the debt is paid more slowly; with 100, blocks come more often.
        for (shed, run) in [(shed, &r), (100, &model(Count::Carried, serve, 100, 0, 40))] {
            for (len, pct) in [(8usize, 35u64), (4, 25)] {
                for w in run.thread[2..].windows(len) {
                    let sum: u64 = w.iter().sum();
                    assert!(sum >= len as u64 * 64_000 * pct / 100, "shed {shed}: {sum} in {len} ms: {:?}", run.thread);
                }
            }
        }
        // No gap longer than one block, its entry's frame and one shed entry: the second block is
        // never read past the budget (drdy_serve_again).
        assert!(r.gap_max <= serve + 2 * (shed + 22) + 22, "gap {} cycles", r.gap_max);
        // The carry: a slice's debt less the budget for each slice gone, never below 0, and a
        // counter that went back counts as many slices gone.
        assert_eq!((drdy_carry(7, 7, 900), drdy_carry(8, 7, 900), drdy_carry(9, 7, 900)), (900, 400, 0));
        assert_eq!(drdy_carry(6, 7, 900), 0);
        assert_eq!(drdy_admit(8, 7, 900), (true, 8, 400), "under the budget once paid down to it");
        assert_eq!(drdy_admit(8, 7, 1_000), (false, 8, 500));
        // The second block: only while the entry's time and the admitted time stay under it.
        assert!(drdy_serve_again(0, 499) && !drdy_serve_again(0, 500) && !drdy_serve_again(400, 100) && drdy_serve_again(400, 99));
        assert!(!drdy_serve_again(u32::MAX, 1));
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

    /// EXTI line 10 for the test below: the CPU pending bit is set by an edge only while the line
    /// is unmasked ([HIS] HIS 80 at f36227a6: RM0468 §20.5, Table 144; emu's model alike), one bit
    /// per line (an edge while it is set merges).
    struct Line10 {
        pr: bool,
        imr: bool,
        served: u32,
    }

    impl Line10 {
        fn edge(&mut self) {
            if self.imr {
                self.pr = true;
            }
        }
        /// One EXTI15_10 entry as rx.rs DrdyHandler and net.rs Ch394IntHandler make it: up to
        /// DRDY_SERVES_PER_ENTRY services, `edges_during[k]` edges during service k, then the INT#
        /// handler on PR1 (line 13 only). IMR1 is never written.
        fn entry(&mut self, edges_during: &[u32], int_pr: &mut u32) {
            for k in 0..DRDY_SERVES_PER_ENTRY {
                let (serve, clear) = drdy_first(self.pr, true);
                if clear {
                    self.pr = false;
                }
                if !serve {
                    break;
                }
                self.served += 1;
                for _ in 0..edges_during.get(k as usize).copied().unwrap_or(0) {
                    self.edge();
                }
            }
            if ch394_int_pending(*int_pr) {
                *int_pr &= !ch394_int_clear_word();
            }
        }
    }

    #[test]
    fn every_drdy_edge_is_served_line_10_is_never_masked_and_at_most_two_per_entry_m1() {
        let mut int_pr = 0;
        // One edge: served once, nothing left.
        let mut l = Line10 { pr: false, imr: true, served: 0 };
        l.edge();
        l.entry(&[], &mut int_pr);
        assert_eq!((l.served, l.pr, l.imr), (1, false, true));
        // A second edge during the first service: served in the same entry.
        let mut l = Line10 { pr: false, imr: true, served: 0 };
        l.edge();
        l.entry(&[1], &mut int_pr);
        assert_eq!((l.served, l.pr, l.imr), (2, false, true));
        // A third during the second service: left pending, the next entry serves it.
        let mut l = Line10 { pr: false, imr: true, served: 0 };
        l.edge();
        l.entry(&[1, 1], &mut int_pr);
        assert_eq!((l.served, l.pr, l.imr), (2, true, true), "pending for the next entry");
        l.entry(&[], &mut int_pr);
        assert_eq!((l.served, l.pr), (3, false));
        // Two edges in one service merge (one bit): served once more, not twice.
        let mut l = Line10 { pr: false, imr: true, served: 0 };
        l.edge();
        l.entry(&[2], &mut int_pr);
        assert_eq!(l.served, 2, "a merge, as on the chip");
        // The INT# on line 13 in the same entry: its bit cleared, line 10's untouched.
        let mut l = Line10 { pr: false, imr: true, served: 0 };
        l.edge();
        int_pr = 1 << 13 | 1 << 10;
        l.entry(&[], &mut int_pr);
        assert_eq!(int_pr, 1 << 10, "the INT# handler clears line 13 only");
        assert!(l.imr, "no handler on the vector masks line 10");
        // Reader off: nothing served, a stray pending bit cleared.
        assert_eq!(drdy_first(true, false), (false, true));
        assert_eq!(drdy_first(false, true), (false, false));
        assert_eq!(DRDY_SERVES_PER_ENTRY, 2);
    }

    #[test]
    fn the_ch394_int_handler_acts_on_line_13_alone_m1() {
        assert_eq!(ch394_int_clear_word(), 1 << 13);
        assert_eq!(ch394_int_clear_word() & 1 << 10, 0, "never line 10's bit");
        for line in 0..32 {
            assert_eq!(ch394_int_pending(1 << line), line == 13, "line {line}");
        }
        assert!(ch394_int_pending(0xFFFF_FFFF));
        assert!(!ch394_int_pending(!(1 << 13)));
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

    /// B2.3 "during flash work" (HIS 80 F4-Q1): the hold's inactive level is low only with both
    /// strobes active-high; every parameter set of a permit is so (asserted at build time).
    #[test]
    fn the_flash_hold_level_low_only_with_f4_q1_s_polarity_and_every_permit_s_set_has_it_b2_3() {
        let p = |s, c| BusParams { strobe_active_high: s, cmd_active_high: c, setup_ns: 0, strobe_ns: 0, turnaround_ns: 0, drdy_rising: true };
        assert!(flash_hold_level_low(&p(true, true)));
        assert!(!flash_hold_level_low(&p(false, true)) && !flash_hold_level_low(&p(true, false)) && !flash_hold_level_low(&p(false, false)));
        assert!(EMULATOR.is_some_and(|e| flash_hold_level_low(&e)));
        assert!(CLEARED.is_none_or(|c| flash_hold_level_low(&c)));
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
        // The mask the board checks is exactly the list (0149 (a1), lever (iv)).
        for code in 0u8..=0xFF {
            assert_eq!(forbidden_command(code), FORBIDDEN_COMMANDS.contains(&code), "{code:#x}");
        }
        // TX I&Q (0x03) is not in the list either: no TX path in this build.
        for code in 0u8..=0xFF {
            if FORBIDDEN_COMMANDS.contains(&code) {
                assert!(![0x00, 0x01, 0x02, 0x04, 0x08].contains(&code));
            }
        }
    }
}
