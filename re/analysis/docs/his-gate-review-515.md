# HIS gate review 515: tb/v1.1 ae853433..63cfd7a7

Verdict: **CLEARED**, no findings. Information only, no verdict changes.
Cleared tb/v1.1 head: 63cfd7a7.

## Range
- ae853433 (cleared in 513) is an ancestor of origin/tb/v1.1 63cfd7a7. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+62): testbench/t_0142.py and unit/test_emu_batch1.py.
- Saved in .work/clean-room/r515/.
- **Units:** I ran the full discover on a detached checkout of 63cfd7a7, since removed: 2133 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **T-B10-55 at 48 ksps, keyed with the bench's feed.** In the unpaused case on the emulator, at the key, `duc.feed {ahead: 8, spacing_us: 500}` tops the DUC up by 10 ms, so the host's I&Q is at least 5 ms ahead while keyed (0148). The answer is recorded as information.
  - This sets up the case the row means: the bench's own feed had run the DUC margin low.
- **`reason17_info`** names any STREAM_STATUS DDC0 reason 17 (DUC_MARGIN_WAIT) push from the key to the unkey, as information.
- Both new checks are "information (not judged)", True. No part, no `no_pass` and no judgement changed, and the model is unchanged.

## Clean-room
Judging code. No stock behaviour.
