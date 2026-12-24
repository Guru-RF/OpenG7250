// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Whether the emulator's identity is present (0129 (a) item 2): for the boot stage and the update
//! path, which refuse a test-marked image without it (`g7250_update::image::check_for`), in every
//! build. A 32-bit read of undefined space inside the PWR block: 0 on the Main, with no bus error
//! (VERIFIED) and no side effect (HIGH) ([HIS] HIS 10, his/next d3da8b9e); the emulator answers
//! `g7250_safety::emu_keys::IDENTITY` there.

/// The emulator's identity word is present now.
pub fn present() -> bool {
    // SAFETY: an aligned 32-bit read of undefined space inside the PWR block ([HIS] HIS 10).
    let w = unsafe { core::ptr::read_volatile(g7250_safety::emu_keys::IDENTITY_ADDR as *const u32) };
    g7250_safety::emu_keys::may_key(w)
}
