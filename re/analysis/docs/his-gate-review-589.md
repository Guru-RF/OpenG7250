# HIS gate review 589: tb/v1.1 045e9b3d..7dd8bdbf (T-A3-85 (a): bit 25 timed from its push)

Verdict: **CLEARED**, no findings. 588 N1 is closed on tb's side. Cleared tb/v1.1 head: 7dd8bdbf.

## Range
- 045e9b3d is an ancestor of origin/tb/v1.1 7dd8bdbf. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+76 -7): t_a3_82.py, t_a3_85.py and unit/test_a3_85.py.
- Units: 2243 OK, run by the gate on a detached worktree at 7dd8bdbf.
- Saved in .work/clean-room/r589/.

## Scans
- Diff token scan: no hits. Message scan: 0x0220 and "register" (LIMIT_STATUS, a spec register).
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none. One source-reading assert names cap_idle where p.o.idle was.

## Content
- **The push.** LIMIT_STATUS (0x0220) is an event register, pushed on port 7250 on change in the trip's own tick, with its unkey's TX_STATE (fw-m4).
- **How tb times it, where net.log is offered:**
  - net.log is started before the adc.stall arm (pinned);
  - cap_idle keeps the received packets from the arm to the bound's end, with keepalives going on;
  - first_bit_push finds the first 7250 packet whose LIMIT_STATUS carries bit 25;
  - sends_in_order places it by net.log's emulated send time;
  - bit_time_point judges it within 10 ms of held_at_us, and a push before the hold fails.

  The send time is no earlier than the bit's setting, so a pass is never early by construction.
- **Without such a push.** With net.log offered and no such push, the row fails. Without net.log, the register read after the bound stands, with its delay named.
- It is folded into (a)'s unkey point: reason 4 with id 9 or reason 5, plus bit 25, plus the push within 10 ms.
- This closes the bench limit I accepted in 588: "within the bound" is now timed where net.log is offered.
- **588 N1.** (f)'s hw.pcgap address is now named as the limits step's entry, set by emu's job. fw-m4 has made limits_step `#[inline(never)]`, pinned, on the rebuilt stack. The probe and fw-m4's 145c3753 measure then time the same entry.

## Clean-room
Test code on our own firmware, run on the emulator. No stock behaviour.
