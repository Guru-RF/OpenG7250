# HIS gate review 467: tb/v1.1 bf3c1eab..f8354737 (with 465)

Verdict: **CLEARED**, no findings. 465 N1 is closed.
Cleared tb/v1.1 head: f8354737.

## Range
- bf3c1eab is an ancestor of origin/tb/v1.1 f8354737. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+45 -29): testbench/t_emu_b10.py and unit/test_b10_51_hang.py (28 tests).
- Saved in .work/clean-room/r467/.
- **Units:** I ran the full discover on a detached checkout of f8354737, since removed: 2028 tests OK.

## Scans
- Diff token scan: no hits. Message scan: "latch".
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: one, reworded to the planned count ("100 of 100 planned clean").

## 465 N1, closed
- **A repeat is planned** where rf.log shows the relay move after the press and the release came before key-on (move + `t_settle`).
- **Late or unverified repeats** are counted apart in a part, naming each (repeat, ms), and are not judged. A late release is a busy run, not the image.
- **The element, RF, latch and TX_STATE checks** run over the planned repeats: "J of P planned (of N)", with the failing repeats named.
- **Fewer than 100 planned** gives a part with `no_pass` (line 252). So a pass means at least 100 planned repeats judged clean.
- The late or unverified part does not itself set `no_pass`. That is right: those repeats are not evidence either way, and the claim rests on the 100 planned. emu may set N to 105 for margin.
- On the model with 100: 100 of 100 planned clean in U and S.

**For the 08e38ede evidence:** run T-B10-51 at tb f8354737 or later with N ≥ 100 (105 is fine). It passes only with ≥ 100 planned repeats clean. I will read P and the unjudged count in the detail.

## Clean-room
Judging code. No stock behaviour.
