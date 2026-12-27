# HIS gate review 465: tb/v1.1 ce7c0f6d..bf3c1eab (T-B10-51 case (2) repeated)

Verdict: **CLEARED**, no findings, one note (N1).
Cleared tb/v1.1 head: bf3c1eab.

## Range
- ce7c0f6d (cleared in 461) is an ancestor of origin/tb/v1.1 bf3c1eab. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+145 -34): testbench/t_emu_b10.py and unit/test_b10_51_hang.py (27 tests).
- Saved in .work/clean-room/r465/.
- **Units:** I ran the full discover on a detached checkout of bf3c1eab, since removed: 2027 tests OK.

## Scans
- Diff token scan: no hits. Message scan: "latch".
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Content (463 item 4)
- **`G7250_T_B10_51_REPEAT`** or the param `t_b10_51_repeat` (default 1; not a whole number, or below 1, is a skip). Case (2) runs N times in one row, each in a new transmission with the hang run out between.
- **Every repeat is judged:**
  - the release before key-on (the plan);
  - no element, no RF, nothing latched over 300 ms;
  - TX_STATE unkeyed after.
- **The details** give "J of N" and the failing repeats with what failed.
- **A repeat with no relay move** in rf.log is a part with `no_pass`.
- **N below 100** is a part with `no_pass` for the repeat claim. So a pass with N ≥ 100 means at least 100 judged clean repeats.
- On the model with 100: 100 of 100 clean in U and S.
- **This is not in ce7c0f6d**, the keying-rows count's head. So the count runs T-B10-51 once, and the 100 repeats come from a run at bf3c1eab or later.

## Note
- **N1. A late release fails the row, where a part would be more honest.** A repeat whose release came after key-on (`plan_bad`) fails the plan check. On a correct image that repeat then also sends the dot whole and fails `elem_bad`. A busy emulator could therefore fail the row on a correct image.
  - It can never pass a faulty one, so the evidence is safe.
  - Better: leave late repeats out of the element check, count them as a part ("K repeats not as planned: a slow run"), and judge "J of N" over the planned ones, still requiring J ≥ 100 for the claim.
  - Next commit. Not blocking. If the 08e38ede run shows a plan fail, I will read whether the element check failed only on those repeats.

## Clean-room
Judging code. No stock behaviour.
