# HIS gate review 538: tb/v1.1 ae6b8f4c..c449c675 (T-A3-11: forward follows the CW element)

Verdict: **CLEARED**, no findings. Cleared tb/v1.1 head: c449c675.

## Range
- ae6b8f4c (cleared in 537) is an ancestor of origin/tb/v1.1 c449c675. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+33 -1): testbench/t_m3_caps.py and unit/test_emu_batch1.py.
- Saved in .work/clean-room/r538/.
- **Units:** I ran the full discover on a detached checkout of c449c675, since removed: 2150 tests OK.

## Scans
- Diff token scan: no hits. Message scan: "bias", bench terms.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **`element_end(ctx)` after each of the three `cwx=0` releases** sets forward and reverse to 0, before the 0.1 s idle. So in the hang delay the image reads no forward power, as on a real radio after the element.
- **`keyed_sensors(ctx, **SWR_10)` before the second and third elements** sets forward at SWR_25's power and reverse 0 again, so each element has its forward power. SWR_10 replaces `rev_power_mw=0` alone, the same values with forward named.
- **No judgement changed.** `cap_checks`' three claims, the hang-delay check and the information line are as in 537. Only the fixture's inputs follow the element.
- **No false pass.** Clearing forward at the bench's release models the real radio, and it cannot hide RF_NOT_KEYED: that fault's own rows stay, unchanged (T-B10-32's held-power case in t_m3_rfpath, t_reset_rf). A clear that came before the image's element really ended could only fail here (no forward while RF is on), never pass.
- Harmless beside emu's fourth commit (the fixture following the element itself).

My (1), the CW element as RF for keyer-fed keys in the rows' timing, comes in tb's next commit.

## Clean-room
Judging code. No stock behaviour.
