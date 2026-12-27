# HIS gate review 495: tb/v1.1 5e5179d8..fe1599d6 (B8, B10 TX logic and A3 fault rows on the emulator)

Verdict: **CLEARED**, no findings.
Cleared tb/v1.1 head: fe1599d6.

## Range
- 5e5179d8 (cleared in 494) is an ancestor of origin/tb/v1.1 fe1599d6. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Seven files changed (+214 -55).
- Saved in .work/clean-room/r495/.
- **Units:** I ran the full discover on a detached checkout of fe1599d6, since removed: 2107 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
The B8 and B10 TX-logic rows and the A3 fault rows also run on the emulator: T-B8-12, -20, T-B10-09, -10, -11, -21, -24, -26, -29, -34, -35, -36, -38, T-A3-04, -05, -14 and -23. The catalogue has GROUP_TX_EMU with NEEDS_EMU.
- **T-B10-34** reads SEND from hw.trace, as T-A3-81 does.
- **T-B10-34 and -35 without `duc.fifo`:** the FIFO claim is now a part, where it was a silent skip.
  - Both rows are declared `whole=True`, so a part makes the row a skip, never a pass.
  - That is the honest result, and it closes a silent gap.
- **T-B8-12's inhibit** steps through `temp_settle` on the emulator, as in 487 and 488.
- **The fault rows:**
  - `hot()` now waits for `FAULT_CODE` `PA_OVERTEMP`, armed or not. It had returned early for T-A3-23 and -14, which call it unarmed, so this is a fix that makes those rows judge what they claim.
  - `cool()` holds for 5 time constants.
  - T-A3-23 reads "condition gone" 1.5 s after entry.
  - **missing_sensor_fault** is a part on the emulator, since the raw form cannot say "missing" and no fixture stops a channel's words. It sets `no_pass` (t_m3_faults.py line 171). So T-A3-05 skips there, and T-A3-14's class-2 half is a part with `no_pass`.

## Clean-room
Judging code. No stock behaviour.
