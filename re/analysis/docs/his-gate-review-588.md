# HIS gate review 588: tb/v1.1 533338e6..045e9b3d (585 F1 as settled; emu's next fixtures; spec 877b8d44 imported)

Verdict: **CLEARED**, no findings, one note. 585 F1 and 579 N1 are closed. Cleared tb/v1.1 head: 045e9b3d, which clears fd361478..045e9b3d as a whole (d03a37bc, 783cfbd8 and 533338e6 included).

## Range
- 533338e6 is an ancestor of origin/tb/v1.1 045e9b3d. Three commits (f635444b, 92b58b22, 045e9b3d), no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Units: 2242 OK, run by the gate on a detached worktree at 045e9b3d.
- Saved in .work/clean-room/r588/.

## Scans
- Diff token scan: the catalogue's sha256 line only. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** replaced by stricter ones. Reason 5 alone is now false. The tick-gap part is replaced by tick_gap_point's units.
- **The spec import is byte-equal to spec/draft 877b8d44.** I checked network-interface.md, CHANGELOG.md and register-map.yaml by SHA-256, and all three are equal.

## Content
- **585 F1 as settled (f635444b).** t_a3_85.unkey_by accepts reason 4 with id 9, or reason 5, and requires LIMIT_STATUS bit 25 either way.
  - Reason 5 without the bit is a named fail: "the fault without the limit trip".
  - Reason 4 without id 9 or the bit, or any other reason, fails.
  - swr_outcome's exception is the same, with LIMIT_STATUS returned beside FAULT_CODE and TX_STATE.
  - Units cover each case.
- **tb's stated limit.** The bit is judged at the bench's read, about 60 ms or more after the hold, and each cycle names the delay. "Within the bound" can only be timed if emu logs LIMIT_STATUS changes. That is accepted as a bench limit, stated openly. Until emu logs it, the bit's timing is not judged.
- **hw.pcgap (92b58b22).** T-A3-82 (f) arms it before the duty and reads it after the duty's end. longest_gap_us must be at most 8 ms, with its count, place and gaps over the bound named. Without the fixture, the address or a counted gap, the row is a part. step_tick_limits_us stays information.
- **T-A3-85 (c) hold_at_start.** adc.stall is armed unkeyed with keep_over_reset true, then a RESTART. SENSOR_IMPLAUSIBLE must come again from the first read, then the arm is cleared and a second RESTART follows. A fixture refusing keep_over_reset gives a part. This closes the honest part left in 585.
- **Spec 877b8d44 imported (045e9b3d)**, the catalogue rebuilt. T-A3-84 is in the catalogue, not written yet.

## N1: the probe's address and fw-m4's measure should time the same thing
- hw.pcgap's address is P2::tick_limits' entry. fw-m4's gap measure (4aad56c4) stamps first in board limits_step, which tick_limits, slot_tick and rf_off_pass all pass through. These are different functions and different step sets.
- The emu cross-check (within about 0.1 ms) can only agree if both time the same entry. Point a3_82_tick_limits_addr at limits_step, or have fw-m4 stamp in tick_limits.
- Either way the function must stay out of line (`#[inline(never)]`, pinned), or the ELF symbol's address is not the entry every step passes.

## Clean-room
Test code on our own firmware, run on the emulator, and spec text imported byte-equal. No stock behaviour.
