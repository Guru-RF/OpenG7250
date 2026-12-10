// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! The emulator keying build's two reads (0129 (a); `g7250_safety::emu_keys`, host-tested): the
//! emulator's identity word, read at every key by `BoardRf::key`, and T-A3-80's RF-off word, read
//! by the no-op RF off. Only in the emu-keys build (main.rs's `mod` line). Both addresses are
//! undefined space inside the PWR block: a 32-bit read returns 0 on the Main, with no bus error and
//! no side effect ([HIS] HIS 10, his/next a2409b1c).

/// The word at `g7250_safety::emu_keys::IDENTITY_ADDR`.
pub fn identity_word() -> u32 {
    // SAFETY: an aligned 32-bit read of undefined space inside the PWR block (HIS 10: reads 0 on
    // the Main, no bus error, no side effect).
    unsafe { core::ptr::read_volatile(g7250_safety::emu_keys::IDENTITY_ADDR as *const u32) }
}

/// The word at `g7250_safety::emu_keys::RF_OFF_FAIL_ADDR`.
#[allow(dead_code)] // read by the no-op RF off, with the key steps (S2-6)
pub fn rf_off_word() -> u32 {
    // SAFETY: as identity_word.
    unsafe { core::ptr::read_volatile(g7250_safety::emu_keys::RF_OFF_FAIL_ADDR as *const u32) }
}

/// A key refused without the identity since the net task's last pass: the net task logs it
/// (net.rs, its log ring), as the fault module's entries.
static NOT_KEYED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// The key path refused a key without the identity.
pub fn note_not_keyed() {
    NOT_KEYED.store(true, core::sync::atomic::Ordering::Relaxed);
}

/// Whether a key was refused without the identity since the last call.
pub fn take_not_keyed() -> bool {
    NOT_KEYED.swap(false, core::sync::atomic::Ordering::Relaxed)
}
