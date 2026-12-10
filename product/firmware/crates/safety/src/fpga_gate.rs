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
// The 0x01 frame values (byte 0, bytes 9-18, the DDC0 tuning word, the I/Q order and the
// spectral inversion) are per unit: they are P-RX-2 in the unit's calibration set, not in this
// image (0060; rx_frame.rs).

/// Parameters for the radio, from a cleared HIS. Set only by a commit that cites the HIS.
pub const CLEARED: Option<BusParams> = None;

/// Parameters for emulator runs (feature `emulator-fpga-bus`), from the HIS as emulator
/// observations. Set only by a commit that cites the HIS.
pub const EMULATOR: Option<BusParams> = None;

/// Permission to drive the FPGA bus. Made only by [`permit`].
// The private field seals the struct against every other module of this crate too, which
// `#[non_exhaustive]` would not (it only seals it against other crates).
#[allow(clippy::manual_non_exhaustive)]
#[derive(Debug)]
pub struct BusPermit {
    pub params: BusParams,
    _sealed: (),
}

impl BusPermit {
    /// A permit for host tests of code that needs one (the frame layout); never in a build.
    #[cfg(test)]
    pub(crate) fn for_test() -> BusPermit {
        BusPermit { params: BusParams { strobe_active_high: true, cmd_active_high: true, setup_ns: 0, strobe_ns: 0, turnaround_ns: 0, drdy_rising: true }, _sealed: () }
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
/// build to log why. While [`EMULATOR`] is `None` (until HIS 80 states the emulator's bus
/// timing) nothing is read and the gate is closed as in every other build.
pub fn permit() -> Option<BusPermit> {
    #[cfg(feature = "emulator-fpga-bus")]
    {
        emulator_permit(EMULATOR, identity_word)
    }
    #[cfg(not(feature = "emulator-fpga-bus"))]
    {
        CLEARED.map(|params| BusPermit { params, _sealed: () })
    }
}

/// The emulator DDC0 build's permit, given its parameters and the identity read (0134 (a) item
/// 3). The identity is read only when there are parameters to open the gate with.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
fn emulator_permit(params: Option<BusParams>, read_identity: impl FnOnce() -> u32) -> Option<BusPermit> {
    let params = params?;
    if crate::emu_keys::may_key(read_identity()) {
        Some(BusPermit { params, _sealed: () })
    } else {
        CLOSED_FOR_IDENTITY.store(true, core::sync::atomic::Ordering::Relaxed);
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

/// A host build of the feature (its tests): never the emulator.
#[cfg(all(feature = "emulator-fpga-bus", not(target_os = "none")))]
fn identity_word() -> u32 {
    0
}

#[cfg(any(test, feature = "emulator-fpga-bus"))]
static CLOSED_FOR_IDENTITY: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
#[cfg(any(test, feature = "emulator-fpga-bus"))]
static CLOSED_REPORTED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// True once, the first time it is asked after the gate stayed closed for a missing identity: the
/// emulator DDC0 build then logs [`NO_IDENTITY`] (0134 (a) item 3: "the build logs why"), once per
/// start, not once per DRDY.
#[cfg(any(test, feature = "emulator-fpga-bus"))]
pub fn closed_for_identity_first() -> bool {
    use core::sync::atomic::Ordering::Relaxed;
    CLOSED_FOR_IDENTITY.load(Relaxed) && !CLOSED_REPORTED.swap(true, Relaxed)
}

/// The log line of a gate kept closed for a missing identity, logged as "TEST " followed by this
/// text (board/check-no-test-text.py: never in a release image).
#[cfg(any(test, feature = "emulator-fpga-bus"))]
pub const NO_IDENTITY: &str = "emu-ddc0: no emulator identity: FPGA bus gate closed";

/// Commands that MUST NOT be sent ([HIS] HIS 80).
pub const FORBIDDEN_COMMANDS: [u8; 4] = [0x05, 0x06, 0x09, 0x0A];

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
    fn the_emulator_ddc0_permit_needs_its_parameters_and_the_emulators_identity_0134() {
        // 0134 (a) items 2 and 3. The test values below are only this test's.
        let params = BusParams { strobe_active_high: true, cmd_active_high: true, setup_ns: 1, strobe_ns: 1, turnaround_ns: 1, drdy_rising: true };
        // No parameters (EMULATOR None until HIS 80 states the emulator's timing): no read at all.
        assert!(emulator_permit(None, || panic!("no identity read without parameters")).is_none());
        assert!(!closed_for_identity_first(), "nothing to log: the gate is closed by its parameters");
        // The Main reads 0 there ([HIS] HIS 10), and any other word: closed, logged once.
        for word in [0, 1, crate::emu_keys::IDENTITY ^ 1, u32::MAX] {
            assert!(emulator_permit(Some(params), || word).is_none(), "{word:#x}");
        }
        assert!(closed_for_identity_first(), "logged");
        assert!(!closed_for_identity_first(), "once per start, not once per DRDY");
        // The emulator's identity: open, with the parameters given.
        assert_eq!(emulator_permit(Some(params), || crate::emu_keys::IDENTITY).map(|p| p.params), Some(params));
        // In this build (no emulator-fpga-bus in the plain host tests) and in every image today,
        // EMULATOR is None: the gate is closed.
        assert!(EMULATOR.is_none());
    }

    #[test]
    fn gate_holds_by_default() {
        assert_eq!(CLEARED, None);
        assert_eq!(EMULATOR, None);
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
