# HIS gate review 354: tb/v1.1 6420095d..54f353a6

Verdict: **CLEARED**, no findings.
Cleared tb/v1.1 head: 54f353a6.

## Range
- 6420095d is an ancestor of origin/tb/v1.1 54f353a6. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+142 -16):
  - testbench/testbench/t_a3_81.py;
  - testbench/unit/test_a3_81.py;
  - testbench/unit/test_a3_81_worst.py (new, 6 tests).
- Saved in .work/clean-room/r354/.
- Units: I ran the full discover on a detached checkout of 54f353a6, since removed: 1891 tests OK, as tb reports.

## Scans
- Diff token scan: only the new LABELS and keys lines in t_a3_81.py, our own names.
- Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: one, replaced by a stricter assert. test_states_read_before_the_clear's call order gains the extra hw.observe after the TX_STATE read (ts_us); the rest of the order is the same.

## Content
- **Verdicts unchanged.** In every changed ctx.check, only the detail argument changes: latest(ds) becomes worst(...). The boolean expressions are character for character the same in:
  - (a) RF off;
  - the SEND checks;
  - (b);
  - (c);
  - the information lines, which are still `True`.
- **worst().**
  - It starts from latest(ds), and with no trial measured it returns latest(ds) unchanged, which is tested.
  - It names the latest trial's index and radio times.
  - It names the earliest trial's index, with its times when that trial is below the lower bound.
  - It names up to 5 unmeasured trials, then "and more".
  - (a) adds the stop less the last packet, a pointer to keepalives that did not arrive.
  - None values are skipped. The index is the trial's place in key.log.
- **ts_us.** It adds one hw.observe per trial in (a), and in (b) and (c) where not paced. It is taken after the TX_STATE read, so it cannot shift any judged time:
  - (a)'s RF off is judged from key.log against the last packet;
  - (b) and (c) are judged from the injection.
- The paced (b) path reuses ts_us for trips, where it already read radio_us at the same place, so T-A3-81 (b)'s pacing (review 341) is unchanged.
- In (c) the injected sample stays one call longer before the clear. That changes nothing judged: the code is judged within 10 ms of the injection, and the states are read before the clear.
- **Model.** The model still skips T-A3-81.
- **Clean-room.** Test reporting on our own fixtures. No stock behaviour, no hardware fact.
