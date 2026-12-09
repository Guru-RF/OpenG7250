// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (C) 2026 ON8ST
// G7250 PATCH (late-interrupt): our change to the vendored embassy-stm32 (vendor/README.md).
// No dependencies: `gp16.rs` uses it, and `g7250_safety` includes this same file
// (`timekeep::begin` counts with it; its host tests model the driver with it).

/// The half periods (32 768 ticks each) the time driver's interrupt counts. `over` and `half`
/// are the overflow and halfway flags it found; `upper` is whether the counter is in its upper
/// half, read consistently with them (no boundary between the reads); `period` is the count
/// before this interrupt.
///
/// One flag: one boundary since the last count. Both flags: two or more, for an interrupt held
/// off longer than a half period. The driver alone counts two; after an odd number of three or
/// more, the period's parity disagrees with the counter's half and `now()` steps back by
/// 65 536 ticks at the next boundary. So the parity is taken from the counter's half: three when
/// two would leave it wrong. The time never steps back and is never counted ahead.
///
/// It fixes the parity, not the count. Held off for k half periods (k of 3 or more), the time
/// still runs late from then on: by k - 2 half periods for k even (4 or more), and by k - 3 for k
/// odd (3: none). Only a caller that knows the span counts it whole, as `g7250_safety::timekeep`
/// does around flash operations.
pub fn half_periods(period: u32, over: bool, half: bool, upper: bool) -> u32 {
    let n = over as u32 + half as u32;
    if n == 2 && (period.wrapping_add(2) & 1 == 1) != upper { 3 } else { n }
}
