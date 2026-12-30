# HIS gate review 559: tb/v1.1 a8c71f05..01980f86 (558 F1 and N1)

Verdict: **FINDINGS**. 558 F1 is closed. 558 N1 is now a judged check, but its window misses part of the armed time (F1 below). Cleared tb/v1.1 head stays b0f85336.

## Range
- a8c71f05 is an ancestor of origin/tb/v1.1 01980f86. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+97 -11): t_radio_bodies.py and unit/test_b6_09_flash_pause.py.
- Units: 2202 OK, run by the gate on a detached worktree at 01980f86.
- Saved in .work/clean-room/r559/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Changed asserts:** one assert changed only by the new `long` key (the same empty result). One fixture moved too: in test_a_gap_beside_no_work_stays_loss the work now runs from 500000 to 960000 us (it was 950000 to 960000), so that 42->60 stays within the drain bound. The test's point holds: 3->40 is still loss.

## Content
- **558 F1, closed.** A coinciding gap is excused only if its span (net.log sends) is no longer than the overlapping work's span (the first start to the last end of all the work it overlaps) plus FLASH_DRAIN_US 0.5 s. A longer gap goes to `long`, is named with both spans, and counts as loss in judge_span, the bit rule, rx_lost and the share.
  - Units: a 2 s gap touching one 1 ms program_word is not excused, and both spans are named. Against a 1.1 s erase, gaps of 1.5 and 1.6 s are excused and 1.7 s is not.
  - The 0.5 s rests on one run (b609q's 1.5 s against 1.1 s). It is a bench margin, stated as such.
- **558 N1:** work_started_while_armed fails if any store erase or program starts inside ta..tb. It is wired into the armed sub-run and the keyed session. Without flash.log or the window times it is not made.

## F1: the breach window covers only part of the armed time
- B2.3 forbids flash work starting at any time while TX is armed or keyed. The check judges only ta..tb, which are the loss window's own times:
  - **Armed sub-run:** ta is read after `alive(h, 0.2)`, about 0.2 s after armed_at returns. tb is read after s1, before disarm_before_stop. The first 0.2 s armed, and the time from tb to the disarm, are not judged.
  - **Keyed session:** ta is read after LEAD_FEED_S of armed lead, the key, and 0.2 s keyed. tb is read before the unkey. The armed lead, the key moment, and the armed time from the unkey to disarm_before_stop are not judged.
- **Failure:** a store write that firmware queues for the moment the arm lands (or for the unkey, before the disarm) starts in the unjudged span. The check passes on a B2.3 breach. Those edges are where such a write is most likely.
- **Fix:** give the breach check its own window. Read hw.observe t_us straight after armed_at returns and straight before disarm_before_stop's request, in both places. Keep ta..tb for flash_work_gaps. A unit should pin that the breach window encloses the loss window.

## On openg7250's note (the program start estimate)
- A program's true start lies between t_us - 1 ms and t_us. Judging on t_us - 1 ms misses a start just inside the window's opening edge, which is fail-open. Judging on t_us alone can fail wrongly at the edge.
- **My judgement:** use the fail-closed form. A program counts as started inside if its possible start interval [t_us - 1 ms, t_us] meets the window: t_us >= t_a and t_us - 1 ms <= t_b. When only the interval meets the window, say "start possibly inside" in the detail.
  - A false fail then needs a program within 1 ms before the arm completed. That is close enough to a breach to be worth seeing.
  - Erases carry an exact start and are unaffected.
- Fold this into F1's fix. With the breach window starting at armed_at's return, the edge sits at the arm, where fail-closed matters.

## Clean-room
Test code on our own firmware, run on the emulator. No stock behaviour.
