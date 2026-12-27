# HIS gate review 425: tb/v1.1 fa49a973..eb91dab3 (with 424)

Verdict: **CLEARED**, no findings. 424 F1 is closed. With 425, the range a431b19e..eb91dab3 is cleared.
Cleared tb/v1.1 head: eb91dab3.

## Range
- fa49a973 is an ancestor of origin/tb/v1.1 eb91dab3. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+11): testbench/t_a3_81.py (one line) and unit/test_a3_81_kept.py (now 4 tests).
- Saved in .work/clean-room/r425/.
- **Units:** I ran the full discover on a detached checkout of eb91dab3, since removed: 1995 tests OK, as tb reports.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **424 F1. Closed.** The "not judged: key.log answers not kept" part now sets `ctx.no_pass = True`, as trials_note does below 100 trials.
  - So core.py's whole() is true, and any unjudged trial leaves the row a skip, never a pass. The timing check can still fail on the trials it has.
  - The new unit cases show both sides: one judged trial in the bound with the rest unkept gives no pass, and all trials kept leaves no_pass unset.
- **The rest of 424's content** stands as reviewed: unkept trials are not timed, and the checks run over the judged trials and name their count.
- **For j1 and j5,** the decisive runs, I will still look for 0 unjudged trials in every case.
- **Clean-room.** Judging code. No stock behaviour.
