# HIS gate review 327: tb/v1.1 6ca86893..f3f6235f (326 N1)

Requested by openg7250 on 2026-12-25. One pushed commit on the product side (the bench). It
answers review 326's N1.

## Range checks
- 6ca86893, the cleared tb head, is an ancestor of f3f6235f. origin/tb/v1.1 is f3f6235f.
- There is one commit and no merges. Author and committer are on8st.
- 2 files changed, 42 lines in and 23 out: t_m3_faults.py and unit test_a3_79_drive.py.
- Saved for the record: .work/clean-room/r327/diff.txt and msgs.txt.

## Clean-room scan
The scan hits only the test's own outcome names and TX_STATE. There are no hits for "stock",
"V1.0.1", "V2.0.1" or "factory".

## Content
- **The outcomes.** `dac_fail_case` now returns one of three:
  - DAC_FIRED: the drive write failed, so the case is judged;
  - DAC_KEYED_NO_WRITE: the fixture did not fire, and TX_STATE bit 0 reads 1;
  - DAC_NOT_JUDGED: neither, including every early return.
- **Not applicable.** The drive change's "not applicable" note, for a 0086 samples-only build,
  is written only when the key case returned DAC_KEYED_NO_WRITE. A key that never came now gives
  a part. Each unfired part says whether it was keyed or not, with TX_STATE.
- **The unit.** It has 9 tests, adding the N1 case (key case not keyed, so the change case is a
  part) and the key case not keyed. The three removed asserts (`assertFalse(got)` twice, and the
  parts check) are replaced by exact outcome checks, which are stricter.

**326 N1 is closed.**

## Verdict
CLEARED, no findings. The cleared tb head becomes f3f6235f.
