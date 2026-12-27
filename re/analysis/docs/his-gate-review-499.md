# HIS gate review 499: tb/v1.1 03d2f381..8be8083b (with 498)

Verdict: **CLEARED**, no findings. 498 N1 is closed.
Cleared tb/v1.1 head: 8be8083b.

## Range
- 03d2f381 is an ancestor of origin/tb/v1.1 8be8083b. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+29): testbench/t_b10_more.py (one line) and unit/test_emu_batch1.py.
- Saved in .work/clean-room/r499/.
- **Units:** I ran the full discover on a detached checkout of 8be8083b, since removed: 2113 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## 498 N1, closed
`refused_case`'s part "the host's DUC I&Q not accepted: the reference model's duc.fifo" now sets `ctx.no_pass`.
- So T-B10-17 (EER, reason 12) cannot pass on the emulator with the refusal of the I&Q itself unjudged.
- Nor can T-B10-10, which was already `whole`, for its rate and bits refusals.
- The model is unchanged.

## Clean-room
Judging code. No stock behaviour.
