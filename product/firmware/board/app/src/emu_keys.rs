// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The emulator keying build's two reads (0129 (a); `g7250_safety::emu_keys`, host-tested): the
//! emulator's identity word, read at every key by `BoardRf::key`, and T-A3-80's RF-off word, read
//! by the no-op RF off. Only in the emu-keys build (main.rs's `mod` line). Both addresses are
//! undefined space inside the PWR block: a 32-bit read returns 0 on the Main, with no bus error
//! (VERIFIED), and has no side effect (HIGH) ([HIS] HIS 10, his/next a2409b1c).

/// The word at `g7250_safety::emu_keys::IDENTITY_ADDR`.
pub fn identity_word() -> u32 {
    // SAFETY: an aligned 32-bit read of undefined space inside the PWR block ([HIS] HIS 10,
    // a2409b1c: reads 0 on the Main with no bus error, VERIFIED; no side effect, HIGH).
    unsafe { core::ptr::read_volatile(g7250_safety::emu_keys::IDENTITY_ADDR as *const u32) }
}

/// The word at `g7250_safety::emu_keys::RF_OFF_FAIL_ADDR` (PWR offset 0x3F8: reads 0 on the Main,
/// [HIS] HIS 10, his/next 27a96e7a).
pub fn rf_off_word() -> u32 {
    // SAFETY: as identity_word.
    unsafe { core::ptr::read_volatile(g7250_safety::emu_keys::RF_OFF_FAIL_ADDR as *const u32) }
}

/// A key refused without the identity, not yet logged: the net task logs it (net.rs, its log
/// ring), as the fault module's entries.
static NOT_KEYED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// Told once per start (fw-m2's review of f3f844ff, K1: a held PTT would print at the pass rate).
static TOLD: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// The key path refused a key without the identity: true the first time this start, when the
/// refusal is printed and logged; later refusals are neither.
pub fn note_not_keyed() -> bool {
    let first = !TOLD.swap(true, core::sync::atomic::Ordering::Relaxed);
    if first {
        NOT_KEYED.store(true, core::sync::atomic::Ordering::Relaxed);
    }
    first
}

/// Whether a key was refused without the identity since the last call.
pub fn take_not_keyed() -> bool {
    NOT_KEYED.swap(false, core::sync::atomic::Ordering::Relaxed)
}

/// The FPGA steps this build makes no-ops (the FPGA gate closed), logged by the net task.
#[derive(Clone, Copy)]
pub enum Noop {
    Send = 0,
    SendReleased = 1,
    RfDelay = 2,
    TxEnable = 3,
    RfOff = 4,
}

impl Noop {
    pub const ALL: [Noop; 5] = [Noop::Send, Noop::SendReleased, Noop::RfDelay, Noop::TxEnable, Noop::RfOff];
    pub const fn text(self) -> &'static str {
        match self {
            Noop::Send => "SEND asserted",
            Noop::SendReleased => "SEND released",
            Noop::RfDelay => "RF delay (DUC byte 13)",
            Noop::TxEnable => "FPGA transmit enable on",
            Noop::RfOff => "RF off",
        }
    }
}

/// The no-op steps taken since the net task's last pass, one bit each.
static NOOPS: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);

/// A no-op FPGA step was taken.
pub fn note_noop(n: Noop) {
    NOOPS.fetch_or(1 << n as u8, core::sync::atomic::Ordering::Relaxed);
}

/// The no-op steps taken since the last call.
pub fn take_noops() -> u8 {
    NOOPS.swap(0, core::sync::atomic::Ordering::Relaxed)
}
