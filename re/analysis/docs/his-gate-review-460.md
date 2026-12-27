# HIS gate review 460: tb/v1.1 2668fcc2..735081f0 (with 459)

Verdict: **CLEARED**, no findings. 459 N1 is closed as asked, with one follow-up note (N1).
Cleared tb/v1.1 head: 735081f0.

## Range
- 2668fcc2 is an ancestor of origin/tb/v1.1 735081f0. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+59 -12): testbench/t_emu_b10.py and unit/test_b10_51_hang.py (now 23 tests).
- Saved in .work/clean-room/r460/.
- **Units:** I ran the full discover on a detached checkout of 735081f0, since removed: 2023 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## 459 N1, closed
- **Case (4)** is judged only where rf.log shows the relay move after the press and the release came after key-on's earliest (move + `t_settle`). Otherwise it is a part naming which: the premise unverified, or a slow run.
- **Case (2),** where rf.log shows no relay move, adds a part saying its judgement stands on the press packet's DUC0 move alone. Its no-element check still judges, which is right: with or without a move, no element may come from a release that early.
- **The PTT case,** with no relay move, is a part and returns. Otherwise it checks the plan (release before key-on), then no RF.

## Note
- **N1. These parts do not block a pass.** T-B10-51 is not declared `whole`, and the new parts do not set `ctx.no_pass`. So a run where case (4) or the PTT case went unjudged still reports T-B10-51 as **pass** on the cases that ran. That is the pattern 424 F1 closed for T-A3-81.
  - For T-B10-51, the row that found the keying fault, a pass should mean every case was judged.
  - Set `ctx.no_pass` with each of these parts, as in 425.
  - Until then, the gate's j5 list for the fix set reads T-B10-51 as passing only with **0 parts**: cases (1) to (4) and the PTT case all judged. I will read the parts in the row's detail.

## Clean-room
Judging code. No stock behaviour.
