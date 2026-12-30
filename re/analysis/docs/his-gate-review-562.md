# HIS gate review 562: tb/v1.1 df347ffe..b981160f (T-A3-82 (f): the duty form's keys only)

Verdict: **CLEARED**, no findings, one note. Cleared tb/v1.1 head: b981160f.

## Range
- df347ffe is an ancestor of origin/tb/v1.1 b981160f. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+18 -1): t_a3_82.py and unit/test_a3_82.py.
- Units: 2207 OK, run by the gate on a detached worktree at b981160f.
- Saved in .work/clean-room/r562/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Content
- duty_args no longer sends within_us. It sends mode handler, exception 56, duty_us 930 (16.3 %), period_us 1111, in_us 0 and for_us.
- I checked this against emu's docs/FIXTURES.md on origin/emu/bench, under the duty form:
  - within_us, release_on and release_after_us belong to the one-shot form and are refused in the duty form;
  - exactly one start (at_us, in_us or on_hp) and at most one end (for_us or release_at_us).
  The new call matches that.
- duty_args is the only builder of the duty call: t_a3_82.py (f) and t_a3_83.py (d) both use it. The one-shot calls keep within_us.
- A unit pins duty_args' keys as a subset of DUTY_KEYS, with none of the one-shot keys or delay_us, one start and one end.

## N1: DUTY_KEYS leaves out delay_us
- FIXTURES.md allows delay_us with on_hp in the duty form. DUTY_KEYS does not list it, though its comment says it names the form's keys.
- That is harmless today, because duty_args never uses on_hp. If on_hp is added, add delay_us to DUTY_KEYS too (and drop it from the unit's "none of" list).

## On the runs reported with it
- T-A3-11 on 040ac513 PASSED (counted, 17 checks).
- T-A3-82's full run ended in ERROR: the emulator stopped answering after (a)'s 34th stall-and-reset cycle, after 1098 s of radio time. That is an emu finding.
- (a) is not a pass on 040ac513 until it reruns complete. Any keying candidate needs T-A3-82 complete, (a) to (f), on its own image.
- (f) alone (a3_82_cases=f) is evidence for (f) only.

## Clean-room
Test code on our own firmware, run on the emulator. No stock behaviour.
