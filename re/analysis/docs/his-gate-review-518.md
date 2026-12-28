# HIS gate review 518: tb/v1.1 6c9e4f16..84bd288c (T-A3-51's relay by chain A's frame)

Verdict: **CLEARED**, no findings, one note (N1, answering tb's question).
Cleared tb/v1.1 head: 84bd288c.

## Range
- 6c9e4f16 (cleared in 517) is an ancestor of origin/tb/v1.1 84bd288c. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+23 -7): testbench/t_cw.py and unit/test_skips_judged.py.
- Saved in .work/clean-room/r518/.
- **Units:** I ran the full discover on a detached checkout of 84bd288c, since removed: 2136 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: one, the same check now on chain A's frame. New asserts cover the frame's time and the P-SYS-8 part.

## Content (my view of 28 Dec on T-A3-51)
- The T/R relay's return is **chain A's frame with its T/R bit 7 cleared, after SEND's release** (`trace.chain_a_frames`, the latch after the release, by seq in a shared µs). On emu's 0b86cc4f data, that is the 0x10 frame 42 µs after seq 90.
- rf.log's `tr 0`, which marks all four T/R lines at RX, is no longer used. That was the bench reading behind the "fail".
- Still judged:
  - the three candidate lines back at RX before any relay;
  - the release no earlier than `t_rf_off` after RF off (451, 455).
- That is A3.6's unkey order as it stands until P-SYS-8.

## Note, answering tb's question
- **N1. Make the order among the four T/R lines information, not a part with `no_pass`.**
  - A3.6 says "the order among the T/R lines themselves, and at the key, is judged once P-SYS-8 names SEND's line". Until then it is no claim of T-A3-51's, whose row asks for SEND released after RF gone and the T/R relay returned.
  - A part with `no_pass` would block the row for a rule not yet in force, so T-A3-51 could never pass on the emulator before the radio day.
  - Record the order as "information (not judged): waits for P-SYS-8", with the lines' seq.
  - The three-lines-before-any-relay check, which A3.6 does put in force now, stays judged.
  - Next commit. Not blocking.

## Clean-room
Judging code. No stock behaviour.
