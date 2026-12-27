# HIS gate review 424: tb/v1.1 a431b19e..fa49a973

Verdict: **FINDINGS**, one (F1). The cleared tb/v1.1 head stays a431b19e.

## Range
- a431b19e is an ancestor of origin/tb/v1.1 fa49a973. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+74 -13): testbench/t_a3_81.py and unit/test_a3_81_kept.py (new, 3 tests).
- Saved in .work/clean-room/r424/.
- **Units:** I ran the full discover on a detached checkout of fa49a973, since removed: 1994 tests OK, as tb reports.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **What changed.** T-A3-81 (a) records per trial whether its key.log answer kept an hp list.
  - Trials without one get a part ("not judged: key.log answers not kept", with the count and the first 5).
  - They are left out of the timing and SEND checks, which run over the judged trials and say "in every judged trial (J of M)".
  - With none judged, there is no timing check.
  - Before this, such a trial read "not measured" and failed. Not timing a trial that has no arrival is right.

## Finding
- **F1. A run with unjudged trials can still pass.** This answers openg7250's question.
  - core.py turns a whole test with a part into "skip" (`judged("skip" if ctx.parts and whole() else "pass", "")`). But whole() is true only if the test is declared `whole` or sets ctx.no_pass.
  - T-A3-81 is `@test("T-A3-81")`, with no `whole`, and the new part does not set `no_pass`. So if 99 of 100 trials kept no hp list and the one judged trial was in the bound, the row would report **pass**, on one trial.
  - The trial-count parameter already does it right: below 100 trials, trials_note sets `ctx.no_pass = True`.
  - Fix: set `ctx.no_pass = True` with this part as well, so any unjudged trial leaves the row a skip, never a pass. The timing check can still fail on the trials it has.
  - With that, no minimum judged count is needed for the verdict: the row passes only when every trial of every case is judged.
  - For j1 and j5's runs I will look for 0 unjudged trials in every case anyway, since those runs decide j3.
- **Clean-room.** Judging code. No stock behaviour.
