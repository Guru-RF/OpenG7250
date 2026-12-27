# HIS gate review 400: tb/v1.1 ec22def5..6f7ffafb

Verdict: **CLEARED**, no findings. 399 N1 is closed. One note (N1) on using SEND's release as an end of the window.
Cleared tb/v1.1 head: 6f7ffafb.

## Range
- ec22def5 is an ancestor of origin/tb/v1.1 6f7ffafb. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+44 -4): testbench/trace.py (rf_gone_holds) and unit/test_rf_gone.py (now 8 tests).
- Saved in .work/clean-room/r400/.
- Units: I ran the full discover on a detached checkout of 6f7ffafb, since removed: 1970 tests OK, as tb reports.
- openg7250 reports the model rows unchanged.

## Scans
- Diff token scan: PB14 and the DAC, cleared HIS names and tb's own terms.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **399 N1. Closed.** RF gone, the end of the RF-off window, is now the first of:
  - emu's exact PA DAC reset event (kind pa_dac_reset; emu confirms it is write-logged at the edge and never sampled);
  - PB14 low;
  - SEND's release.

  A sampled event counts 50 µs earlier: PB14 when not store-exact, and the SEND lines where their port is not hooked. With none logged, the window ends at `t_rf_off` after RF off.
- **The unit tests:**
  - a PB14 sampled 50 µs late does not fail a correct unkey, with the reset event, without it, and with SEND's release first;
  - the f3857a77 finding (unkey 399, 10.6 ms after RF off) still fails.
- **Effect.** The correct T/R step's chain A 0x10 is no longer flagged by the sampler's lag. Taking a sampled event 50 µs earlier can only shorten the window by that much, which is far below the 0.3 to 29 ms of the early releases emu found, so it cannot hide one of them.
- **Clean-room.** Judging code. Cleared HIS names, no stock behaviour.

## Note
- **N1. SEND's release as an end of the window assumes SEND waits for RF gone.**
  - In a correct unkey SEND is released right after RF gone. But if a fault released SEND early, before RF gone, the window would close there, and a chain A change after that early release but before RF gone would fall outside h5.
  - 21d22d5a's item 4 check would not catch it either. It only asks that chain A wait for the release, not that the release wait for RF gone.
  - Only T-A3-76's band_change_order_lines checks "SEND released no earlier than `t_rf_off` after RF off".
  - It is not a finding, because the exact DAC reset event normally ends the window first. Still, take SEND's release as RF gone only when it comes at or after the DAC reset, or at least `t_rf_off` after RF off. Better, add to item 4's check that SEND's release does not come before RF gone, in every row it runs.
