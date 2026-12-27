# HIS gate review 403: tb/v1.1 ec78e14d..82070d88

Verdict: **CLEARED**, no findings. 401 N1 is closed.
Cleared tb/v1.1 head: 82070d88.

## Range
- ec78e14d is an ancestor of origin/tb/v1.1 82070d88. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+19 -3): testbench/item4.py, testbench/trace.py and unit/test_rf_gone.py (now 10 tests).
- Saved in .work/clean-room/r403/.
- Units: I ran the full discover on a detached checkout of 82070d88, since removed: 1972 tests OK, as tb reports.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **401 N1. Closed.**
  - rf_gone_holds gains release_floor_us. item4's rf_gone_window passes `t_rf_off` on a guard-time build, and 0 on a threshold build (build_prf3 none or mode 0, by the existing guard_time_build that T-A3-81, T-B5-28 and T-A3-e use).
  - So on a threshold build, SEND's release counts as RF gone from RF off on, since there RF gone comes by reading and may be earlier. On a guard-time build it counts only from `t_rf_off`, as 401 made it.
  - The unit test covers both.
- **The cost, which I accept.** On a threshold build, a fault that released SEND early would again close h5's window early, as in 400 N1. tb cannot see the build's reading, so it cannot tell a lawful early RF gone from an early release there. emu's exact DAC reset still ends the window first wherever it is logged, which is every emulator trace, so the gap is only for traces without it.
- **Which builds count as guard-time.** guard_time_build is true only where the endpoint states build_prf3 mode1 and offers no build.prf3 fixture. An endpoint that states nothing is treated as a threshold build here, with floor 0, which is the lenient side for h5. emu's emu-keys builds state mode1 (fw-m3, 13 Dec), so the emulator rows get the stricter floor. Endpoints should keep stating it.
- **Clean-room.** Judging code. No stock behaviour.
