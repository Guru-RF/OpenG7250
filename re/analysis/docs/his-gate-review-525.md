# HIS gate review 525: tb/v1.1 00198b2a..61cadd2d (with 524)

Verdict: **CLEARED**, no findings. 524 N1 is closed.
Cleared tb/v1.1 head: 61cadd2d.

## Range
- 00198b2a is an ancestor of origin/tb/v1.1 61cadd2d. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+11 -4): testbench/t_b10_more.py.
- Saved in .work/clean-room/r525/.
- **Units:** I ran the full discover on a detached checkout of 61cadd2d, since removed: 2136 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## 524 N1, closed
T-B10-07 judges both bounds, not before KEYED_TIMEOUT and by + 10 ms, where the reference is net.log's arrival or the model's local host (`arrival or is_model`).
- From the bench's mark without net.log, the upper bound stays judged (+ 10 ms, a tick added).
- The lower bound is "information (not judged): not before KT ms from the bench's mark (the delivery lag unknown without net.log)".
- So the delivery lag can no longer pass an early unkey.

## Clean-room
Judging code. No stock behaviour.
