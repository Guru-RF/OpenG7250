# HIS gate review 401: tb/v1.1 6f7ffafb..ec78e14d

Verdict: **CLEARED**, no findings. 400 N1 is closed, by the first option I offered. One note (N1) on the threshold build.
Cleared tb/v1.1 head: ec78e14d.

## Range
- 6f7ffafb is an ancestor of origin/tb/v1.1 ec78e14d. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+32 -10): testbench/trace.py (rf_gone_holds) and unit/test_rf_gone.py (now 9 tests).
- Saved in .work/clean-room/r401/.
- **Units:** I ran the full discover on a detached checkout of ec78e14d, since removed: 1971 tests OK, as tb reports.

## Scans
- Diff token scan: the DAC and PB14, tb's own terms and a cleared HIS name.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **400 N1. Closed.** The window's end for an RF off is now chosen in this order:
  - emu's exact DAC reset, where logged;
  - else the first of PB14 low and SEND's release, the release only at or after `t_rf_off` past RF off, with a sampled event taken 50 µs earlier;
  - else `t_rf_off` after RF off.

  So a fault that released SEND early can no longer close the window early.
- **The new unit case:** an early SEND release, with and without the reset event, does not hide a chain A change.
- **Clean-room.** Judging code. No stock behaviour.

## Note
- **N1. In the threshold build without the exact reset event, a correct early RF gone could be flagged.**
  - In prf3-mode0, RF gone comes from a reading below `P_rf_off` and can come before `t_rf_off`. The T/R step, with SEND's release and chain A's 0x10, then follows early, and lawfully.
  - The window then ends at the exact DAC reset if one is logged, which is right. Without it, SEND's release before `t_rf_off` is now ignored, the window runs to `t_rf_off`, and the correct 0x10 is flagged: a false fail.
  - emu's traces carry the exact reset, so this only bites a trace without it. If a threshold-build row shows such a fail, read it this way. Or let the threshold build accept an early release as RF gone, the reading being the build's own rule.
