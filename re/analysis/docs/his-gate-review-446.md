# HIS gate review 446: tb/v1.1 eb91dab3..19989bd9 (0153 (a) in tb)

Verdict: **FINDINGS**, one (F1), in the new duty check. The rest is right.
The cleared tb/v1.1 head stays eb91dab3, which is the head the count runs at.

## Range
- eb91dab3 (cleared in 425) is an ancestor of origin/tb/v1.1 19989bd9. Four commits, no merges.
- Author and committer are on8st <258096273+on8st@users.noreply.github.com> on all four.
- 21 files changed (+277 -77).
- Saved in .work/clean-room/r446/.
- **Units:** I ran the full discover on a detached checkout of 19989bd9, since removed: 2000 tests OK, as reported for the head.

## Scans
- Diff token scan: "DAC", our own term (the drive DAC as RF off's reference).
- stock, V1.0.1, V2.0.1, factory: 0. The scan shows only the catalogue hash.
- Removed asserts: three hold values +1 ms (0.070 to 0.071, 0.085 to 0.086) and the key-5 "never" detail rewritten for the new window. All follow 0153.

## Content
- **4e731793.** tb's product/spec tree is cfdc7581, identical to spec/draft a3714140's (cleared in 436). The catalogue has 621 ids.
- **5989ca54, T-A3-76:**
  - The hold is `t_rf_off` + `t_step` + `t_settle` + the margin.
  - Each key's window runs from the later of its edge and the unkey before it. RF off is per j4's reference (the FPGA write where traced, else the drive DAC's 0, a lower bound), and named.
  - Drops are judged against the new bound.
  - The new lag-plus-step check takes the first relay command after RF off, less RF off + `t_rf_off`, against `t_step`, with 0 tolerance on the emulator. Since RF off is a lower bound, the measured lag can only read high, the strict side.
  - Small note, not a finding: the hold now carries `t_step` for every key, including one that waits on no unkey, where item 3 keeps `t_rf_off` + `t_settle`. Inside the hold's existing margin this relaxes the envelope by 1 ms for such keys, so I accept it. The firmware's own refusal at its bound (441) is the strict check.
- **a110bda5, T-B10-32.** The underrun floor is `t_rf_off` + `t_settle` + `t_step` + 1.25 ms, with the ceiling KEYED_TIMEOUT. Right.
- **19989bd9.** The lag check is information on the model (its wall-clock ticks: 5.05 ms under host load in the a110bda5 recount) and judged on the emulator. Right: the model's ticks are not firmware timing.
- **The model recount at a110bda5:** 2 differences. T-A3-76 is fixed by 19989bd9, and T-A3-26 is a flake (4 of 4 reruns pass). Accepted.

## Finding
- **F1. The duty check can pass on fewer unkeys than it should, or on none.** In `lag_step_check`:
  1. `if not ds: return` means that when no unkey pairs with a relay command (for example, no relay event kinds in the log), the check is not recorded at all, and the row can pass without the `t_step` duty judged.
  2. An unkey whose next relay command is more than `t_rf_off` + 200 ms after it is dropped from the judged set. A badly late command, the case the duty exists for, vanishes instead of failing. The cap guards against pairing with a later event, but it should pair by the next edge or the next RF off, not by time.
  3. The detail gives "N unkeys" without saying of how many. Unkeys with no relay move after them (a retune that keeps the TX state) are rightly not judged, but they should be counted apart.
  - **Fix**, as in 424 and 425:
    - pair each RF off with the first relay command before the next RF off (or the next key edge), with no time cap;
    - name the judged count as "J of M unkeys", and the unkeys with no relay command before the next one as a count;
    - when judged (the emulator) and M > 0 but J = 0, record a part and set `ctx.no_pass`, so the row is a skip, never a pass;
    - and a unit case for each: none pairable gives no pass; a late command 250 ms past `t_rf_off` fails.
- **On the T-A3-76 rows for the 0153 reruns.** Until F1 is in, a T-A3-76 pass on the emulator does not by itself show the `t_step` duty. Read the check's detail (N and the latest) with it.

## Clean-room
Judging code and the spec import. No stock behaviour.
