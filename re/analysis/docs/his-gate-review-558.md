# HIS gate review 558: tb/v1.1 b0f85336..a8c71f05 (T-B6-09: planned pauses for store flash work)

Verdict: **FINDINGS**, one finding (F1) and one note (N1). Cleared tb/v1.1 head stays b0f85336.

## Range
- b0f85336 is an ancestor of origin/tb/v1.1 a8c71f05. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+279 -14): t_radio_bodies.py and unit/test_b6_09_flash_pause.py (11 tests).
- Units: 2196 OK, run by the gate on a detached worktree at a8c71f05.
- Saved in .work/clean-room/r558/.

## Scans
- Diff token scan: only sequence masks (0xFFFFFFFF) and the store sector addresses in units. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Content
- store_work takes erase, program and program_word entries of sectors 6 and 7 (the store, 0061) from flash.log. An erase runs t_us to t_end_us. A program runs from 1 ms before t_us (emu ed82657c's log form, a bench term) to t_last_us. Entries without a time, other sectors and other ops are left out; a unit pins each.
- A gap's span runs from net.log's send of the packet before it to the send of the packet after it. It coincides with work whose span overlaps it. Only work inside the sub-run's window (hw.observe t_us at its start and end) counts.
- Unkeyed and not armed: the gap is excused at 48 and 96 ksps (judge_span) and at 192 (marked_loss: the bit 0 rule, counted_skips and the share). An information line names it with its sequence numbers, packets skipped, span and the work.
- Armed or keyed: named, not excused (`unkeyed=mode != "armed"`; the keyed TX IQ sub-run passes unkeyed=False). This matches B2.3.
- A gap net.log cannot place while store work is in the window is named and counted as loss. Off the emulator nothing is read.

## F1: the excuse is not bounded by the work's length
- flash_gaps excuses a whole gap if its span overlaps any store work at all. The length of the gap is never compared with the length of the work.
- **Failure:** an unkeyed sub-run with a 2 s DDC0 gap from some other cause (a starved thread, a ring drop) that happens to overlap one 1 ms program_word is excused in full. The loss is then hidden from judge_span, the bit rule, rx_lost's count and the share. T-B6-09 is the test that should catch exactly that loss.
- **Fix:** excuse a gap only if its span is at most the overlapping work's span plus a stated margin. The margin should come from what follows the work (the ring's drain and the reply answered after it; b609q's thread stretch was 1.5 s against a 1.1 s erase). A gap longer than that is named, with both spans, and counted as loss. Add a unit with a long gap beside a short program.

## N1: the B2.3 breach is information only
- Store work while armed or keyed shows only as a passing information line. Its gap still counts as loss, but if the loss stays within the share, a run with a B2.3 breach passes.
- The breach is flash work *starting* while armed or keyed. Overlap alone is not a breach, because work started before arming may run on into it. So a judged check needs the work's start against the arm and key times.
- That check belongs where tb chooses (T-B6-09 or a B2.3 row). It does not block this commit.

## Clean-room
Test code on our own firmware, run on the emulator. The sector numbers come from spec 0061's store. No stock behaviour.
