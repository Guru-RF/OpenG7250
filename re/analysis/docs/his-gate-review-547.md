# HIS gate review 547: tb/v1.1 8b213bf5..5593751e (546 F1, N1, N2)

Verdict: **CLEARED**, no findings, one note (N1). 546 F1, N1 and N2 are closed. Cleared tb/v1.1 head: 5593751e, which clears 94d9194c..5593751e as a whole (546's 590854da and 8b213bf5 included).

## Range
- 8b213bf5 is an ancestor of origin/tb/v1.1 5593751e. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed: t_a3_82.py and unit/test_a3_82.py.
- Units: 2161 OK, run by the gate on a detached worktree at 5593751e.
- Saved in .work/clean-room/r547/.

## Scans
- Diff token scan: PB14 (a cleared HIS name, already in case (e)). Message scan: PB14.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Content
**546 F1, the load as a precondition.** `load_point` reads the duty record and requires all of:
- state `fired` or `ended`;
- holds at least 0.95 of periods;
- held_share at least 0.75;
- the window from `start_t_us` (the first hold) to `end_t_us` covering the first retune (a mark taken before it), the SWR word's adc_raw entry, and the keyed timeout's RF off. A point not found (None) is outside the window. A `fired` record with no end runs to the read.

If any of these fails, the case is a part with `no_pass`. The four points and T-A3-76's lag line (`judged=False`) are then given as information, with the prefix "the load not shown in force" and the reason named. The load's result is named either way, and the shares stay information. An unloaded run can no longer pass item 8.

**546 N1, RF off in code as in words.** `first_rf_off` now goes through case (e)'s `rf_off_after`: the first of rf.log rf 0, hw.trace's drive word 0 (PA DAC channel 1) or PB14 low, with its source named in the trip and keyed-timeout lines.

**546 N2, tag 17.** `reset_cause` reads tag 17 before the load as well. A 3 standing from an earlier case's reset is no fail. A change to 3, a hw.trace boot or reset event from the load's start, or a console line naming a reset is a fail. If the reading before the load fails (None), a 3 after it fails, which is the safe direction.

**tb's question.** The lag line's own prefix is not needed: its note carries "the load not shown in force" and it is unjudged, which is clear enough.

## Note
**N1. The keyed timeout, on a radio keyed again.**
- After the SWR trip the case gives a new PTT edge, then lets the High Priority packets stop. Nothing checks that RF came on again after that edge, before `t_last`.
- Before N1's change only rf.log rf 0 counted, and that implies RF was on. Now a drive word 0 also counts, so an unkeyed radio could in principle meet the KT bounds through a drive 0 write that was not the keyed timeout's.
- The lower bound from net.log's arrival makes this unlikely, so it blocks nothing.
- When the case is next touched: require an RF on (rf.log rf 1) between the new edge and `t_last`, else a part. The same holds for the SWR trip: RF on at the word's time.

## Clean-room
Test code on our own firmware, run on the emulator. No stock behaviour.
