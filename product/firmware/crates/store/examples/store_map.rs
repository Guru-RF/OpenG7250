// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 ON8ST
//! Print the store map of this build (proposed 0104 point 1). build.sh writes it next to the
//! packages as `g7250-store-map.txt`, for the emulator's fixtures only.

fn main() {
    let mut s = String::new();
    g7250_store::write_map(&mut s).expect("the map is written to a String");
    print!("{s}");
}
