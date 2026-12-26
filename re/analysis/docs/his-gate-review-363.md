# HIS gate review 363: tb/v1.1 6179fd27..ffa50327

Verdict: **CLEARED**, no findings. 359 F1 is closed. One note (N1).
- 18362c60, held in 359, is now cleared together with this fix.
- With it, fe2067dd and 6179fd27 (cleared in 359) join the head.
- Cleared tb/v1.1 head: ffa50327.

## Range
- 6179fd27 is an ancestor of origin/tb/v1.1 ffa50327. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+149 -29): testbench/testbench/t_emu_a3.py and testbench/unit/test_a3_76_keys.py (now 13 tests).
- Saved in .work/clean-room/r363/.
- Units: I ran the full discover on a detached checkout of ffa50327, since removed: 1907 tests OK, as tb reports.
- openg7250 reports the model rerun at ffa50327: U twice and S pass, 1001 of 1001 keys in their windows; L skipped.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: the 18362c60 count-based asserts in test_a3_76_keys. They are replaced by window-based ones that test more: the windows, each class, the outside assertion that counts for none, and the model's 51 ms drop as a unit case.

## Content
- **359 F1. Closed.** Each key is judged in its own window.
  - **Where a key starts** (key_starts): rf.log's ptt_edge 1 on the model, else the image's key latch (rf.log key 1) on the emulator.
  - **The window** is [start, min(start + hold, next start)], with hold = t_rf_off + t_settle + 20 ms. A key needs one SEND assertion inside it, and an assertion outside every window counts for none.
  - **Missing keys** are listed by index and time and classed as:
    - late: an assertion after the window, before the next key;
    - never;
    - dropped: tr 0 inside the window with no SEND, which is A3.9a item 3's bounded wait;
    - coalesced: no RF off and no key latch release since the key before.
  - **Verdicts:**
    - late, never, and dropped before the bound (less TOL_US) fail;
    - dropped at or after the bound, and coalesced, are named parts;
    - fewer or more than n + 1 starts fails.
- **Parts are never a pass.** core.py turns a whole test with a part into "skip" (line 536), so neither part class can turn into a pass.
- **The model's 999 of 1001.** openg7250's dump showed drops about 51 ms after the edge: SEND released 32.5 ms after RF off, then t_settle 20 ms, a little past the 50 ms bound under host jitter. That is the bounded wait working as A3.9a item 3 says. It is a unit case now.
- The relay and order judging are unchanged.
- **Clean-room.** Judging code on our own fixtures. No stock behaviour, no hardware fact.

## Note
- **N1. "Coalesced" may also catch a slow unkey or a missing one.**
  - The class means no RF off and no key latch release between the previous start and this one. But B10.5 and A3.9a allow RF off up to 10 ms after the release, and the bench's release and new edge are only 2 ms apart. So a correct but slow unkey can land after the new start and be classed "coalesced".
  - Likewise, a key path that ignored the release would be classed as the bench's.
  - Neither becomes a pass: it is a part. And a retune while keyed still fails the "no relay move while SEND is asserted" check. So this is not a finding.
  - But the label names the bench as the cause. Two ways to tell the cases apart:
    - On the model, a ptt_edge 0 between the two starts shows the radio saw the release, so the key is not coalesced.
    - Look for the unkey up to 10 ms past the release, not only up to the new start.

    Only a key with no release seen is the bench's pair. A release seen with no unkey within 10 ms is a fail.
