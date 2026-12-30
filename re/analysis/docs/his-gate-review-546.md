# HIS gate review 546: tb/v1.1 94d9194c..8b213bf5 (T-A3-82 case (f), item 8's storm at the floor)

Verdict: **FINDINGS** (F1), and two notes (N1, N2). The cleared tb/v1.1 head stays 94d9194c.

## Range
- 94d9194c (cleared in 540) is an ancestor of origin/tb/v1.1 8b213bf5. Two commits, no merges: 590854da (case (f), 840 of 1000) and 8b213bf5 (900 of 1111, the shares).
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+223 -5): t_a3_82.py and unit/test_a3_82.py.
- Units: 2159 OK, run by the gate on a detached worktree at 8b213bf5.
- Saved in .work/clean-room/r546/.

## Scans
- Diff token scan: EXTI15_10, IPSR 56, PB14 and the DRDY name. These are cleared HIS names and the emulator's fixture form, already used in the earlier T-A3-82 cases. Message scan: PB14.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Content
Case (f) arms `cpu.stall {mode handler, exception 56, duty_us 900, period_us 1111, for_us duty_s}`: about 81 % held, about 19 % thread, which is 535 N1's form. It then runs:
1. 40 band changes under the load, with T-A3-76's lag within t_step judged by `lag_step_check`, as in T-A3-76;
2. Table A3-2's SWR trip (reverse 9 W at forward 10 W): RF off (rf.log rf 0) within 10 ms of the injected word's adc_raw entry;
3. the keyed timeout: RF off by KT + 10 ms after the last High Priority arrival from net.log. From the bench's mark only the upper bound is judged, with 2 ms more. That is the form cleared in 524;
4. no IWDG reset: no boot or reset event in hw.trace from the load's start, IDENTIFY tag 17 not 3, and no console line naming one.

The shares (held_share, and samples_thread over samples) are named as information from the duty record. A refused duty form is a part with no pass, so it counts as blocked.

These are the points of my item 8. The units pin each point's pass and fail edges (10.1 ms, 510.001 ms, a boot before the load, a missing duty field).

## Finding
**F1. Nothing shows the load was in force when the judged points happened.**
- The four points are judged, but whether the duty form was actually holding the core is information only (`share_detail`).
- An arm that went "missed", a duty that never started, or a window that ended before the keyed timeout's RF off would leave all four points passing, with no storm under them. Item 8 would then pass on an unloaded run.
- The keyed timeout comes last, about 0.5 s before the window's end at KT 500. The run's timing, not a check, puts it inside the window.
- **Fix:** make the load a precondition of the points, using the duty record. If it fails, the case is a part (blocked), not a pass:
  - state fired or ended, not missed or armed;
  - holds close to periods, with held_share at least about 0.75 for 900 of 1111;
  - the window, from the first hold to end_by (or the first hold plus window_us), covers the first retune, the SWR word's time, and the keyed timeout's RF off.

  The shares themselves stay information.

## Notes
**N1. The RF-off reference as worded and as coded.**
- The commit message, the docstring and openg7250's line say RF off is "the first of rf.log rf 0, drive 0, PB14 low".
- `first_rf_off` takes rf.log rf 0 only. That is the later or equal of the three, so the upper bounds are judged more strictly, and no false pass comes of it.
- Make the words and the code agree. Either is fine for the bounds; the code's form is the stricter.

**N2. IDENTIFY tag 17 and the earlier cases.**
- Cases (a), (b) and (e) end each cycle with the image's reset and a RESTART. If tag 17 still reads 3 from such a reset when (f) starts, (f) fails falsely. That direction is safe, but it would cost a run.
- Read tag 17 before the load as well, and judge a change to 3, or judge only the boot and reset events and the console.

## Clean-room
Test code on our own firmware, run on the emulator. No stock behaviour.
