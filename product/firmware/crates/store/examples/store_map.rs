// SPDX-License-Identifier: MIT
// Copyright (c) 2026 Joeri Van Dooren (Guru-RF) and ON8ST
//! Print the store map of this build (0104 point 1). build.sh writes it next to the
//! packages as `g7250-store-map.txt`, for the emulator's fixtures only. Its last part,
//! `[kept_ram]`, is the RAM kept over a reset (g7250_safety::kept; T-A3-62's commanded-reset word).

fn main() {
    let mut s = String::new();
    g7250_store::write_map(&mut s).expect("the map is written to a String");
    s.push('\n');
    g7250_safety::kept::write_map(&mut s).expect("the map is written to a String");
    print!("{s}");
}
