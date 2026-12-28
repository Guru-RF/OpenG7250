# HIS gate review 519: tb/v1.1 84bd288c..0cc74f64 (with 518)

Verdict: **CLEARED**, no findings. 518 N1 is closed.
Cleared tb/v1.1 head: 0cc74f64.

## Range
- 84bd288c is an ancestor of origin/tb/v1.1 0cc74f64. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+12 -7): testbench/t_cw.py and unit/test_skips_judged.py.
- Saved in .work/clean-room/r519/.
- **Units:** I ran the full discover on a detached checkout of 0cc74f64, since removed: 2136 tests OK.

## Scans
- Diff token scan: no hits. Message scan: PF4, PF6, PC7, PH11, cleared spec terms.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts, each checked:
  - re-indexed for the inserted information check;
  - the `no_pass` assert inverted, per 518 N1;
  - the "29 ms after RF off: no tolerance (gate 451 F2)" check, now found by name (test_skips_judged.py line 91).
  - None is loosened.

## 518 N1, closed
T-A3-51's order among the four T/R lines is now "information (not judged): the order among the four T/R lines (PF4, PF6, PC7, PH11) waits for P-SYS-8, which names SEND's line", with each line's (seq, pin, t_us) at the release, and no `no_pass`.

That is A3.6 as it stands. The three lines back before any relay, and the release no earlier than `t_rf_off` after RF off, stay judged.

## Clean-room
Judging code. No stock behaviour.
