# HIS gate review 461: tb/v1.1 735081f0..ce7c0f6d (with 460)

Verdict: **CLEARED**, no findings. 460 N1 is closed.
Cleared tb/v1.1 head: ce7c0f6d.

## Range
- 735081f0 is an ancestor of origin/tb/v1.1 ce7c0f6d. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+11 -2): testbench/t_emu_b10.py and unit/test_b10_51_hang.py.
- Saved in .work/clean-room/r461/.
- **Units:** I ran the full discover on a detached checkout of ce7c0f6d, since removed: 2023 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: one, made stricter (it now also asserts `ctx.no_pass`).

## 460 N1, closed
T-B10-51's settle-case parts now set `ctx.no_pass`, in four places:
- case (2)'s unverified premise;
- case (4) not judged;
- the PTT case without rf.log;
- the PTT case without a relay move.

A T-B10-51 pass now means every case was judged. The unit tests check `no_pass` with each part, and that it stays unset when all cases are judged.

So on the fix set's j5 list, a T-B10-51 pass at this head is enough in itself. Reading 0 parts in the detail is no longer needed.

## Clean-room
Judging code. No stock behaviour.
