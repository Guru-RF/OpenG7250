# HIS gate review 560: tb/v1.1 01980f86..fdd57bf9 (559 F1)

Verdict: **CLEARED**, no findings, with two notes. 558 and 559 are closed. Cleared tb/v1.1 head: fdd57bf9, which clears b0f85336..fdd57bf9 as a whole (a8c71f05 and 01980f86 included).

## Range
- 01980f86 is an ancestor of origin/tb/v1.1 fdd57bf9. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+83 -20): t_radio_bodies.py and unit/test_b6_09_flash_pause.py.
- Units: 2205 OK, run by the gate on a detached worktree at fdd57bf9.
- Saved in .work/clean-room/r560/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** two source-reading asserts, each replaced by a stricter one: the calls now name aa and ab, and the order is pinned.

## Content
- **559 F1, closed.** The breach window aa..ab is read from hw.observe t_us at these points:
  - **Armed sub-run:** aa straight after armed_at returns, inside the try. ab straight before disarm_before_stop.
  - **Keyed session:** aa straight after armed_at returns. ab inside the finally, after the unkey and the 0.06 s idle, straight before the disarm.
  - The keyed check now runs after the finally, so the time from the unkey to the disarm is covered. ta..tb stays the loss window, for flash_work_gaps only.
  - A unit pins the order armed_at < aa < ta < tb < ab < disarm_before_stop in both sessions, with no alive or idle call between armed_at and aa or between ab and the disarm.
- **The fail-closed rule, as asked.** store_starts gives a program the possible start [t_us - 1 ms, t_us]. The program counts as started inside if that interval meets the window, and the detail says "start possibly inside" where the interval is not wholly inside. An erase is judged exactly on its t_us.
  - Units cover both edges for both kinds. A program passes only when it is wholly outside.
  - store_entries is shared with store_work, so the two cannot disagree on which entries count.

## N1: management latency at the edges
- aa is read after armed_at's answer, and ab before disarm_before_stop's request. The arm lands in the radio before its answer comes back, and the disarm lands after the request goes out. Each edge therefore leaves about one management round trip (milliseconds) unjudged.
- That is accepted as a bench limit. It should be named once in the check's text or docstring as the window's resolution.

## N2: an unread window is silent
- If emu_t_us returns None (no hw.observe, or the fixture fails), work_started_while_armed makes no check and says nothing, even where flash.log is offered.
- With flash.log present but no window, it should say so as a part: "breach window not read". A missing reading then cannot pass as "no breach".

## Clean-room
Test code on our own firmware, run on the emulator. No stock behaviour.
