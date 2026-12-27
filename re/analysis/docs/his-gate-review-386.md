# HIS gate review 386: tb/v1.1 501de915..d9f8a062

Verdict: **CLEARED**, no findings.
Cleared tb/v1.1 head: d9f8a062.

## Range
- 501de915 is an ancestor of origin/tb/v1.1 d9f8a062. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+93 -3): testbench/t_a3_81.py and unit/test_a3_81_trials.py (new, 6 tests).
- Saved in .work/clean-room/r386/.
- Units: I ran the full discover on a detached checkout of d9f8a062, since removed: 1937 tests OK, as tb reports.

## Scans
- Diff token scan: no hits beyond tb's own words. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content
- **Where the count comes from.** trials_of reads the parameter t_a3_81_trials, else the environment's G7250_T_A3_81_TRIALS, else 100.
  - A value that is not a whole number, or one below 1, is a Skip that names it.
  - Every case's loop (run_timeout, run_swr) uses it.
- **trials_note.**
  - A non-default count is named in the notes.
  - Below 100, the row gets a part ("a diagnostic run, not evidence; no pass") and no_pass is set, so it can never pass.
  - Above 100, the count is named with no part. More trials than the row asks are still evidence.
- **No verdict leans on the constant.** After the change, TRIALS is used only as the default and the threshold in these two functions; no check compares against it.
- **At the default** nothing changes, as the unit tests show.
- **The environment variable** can change the count without a parameter. But below 100 it can only make a part, never a pass, and the count is named in the notes. So a stray setting on a host cannot pass the row short.
- **Clean-room.** Bench parameters. No stock behaviour, no hardware fact.
