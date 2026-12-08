// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
include!("../common/build-rev.rs");
fn main() {
    // Sector 1, from 0x08020000: the boot stage's range ([HIS] HIS 90 step 4; HIS 10).
    link_memory_x("memory.x", g7250_layout::BOOT_STAGE);
}
