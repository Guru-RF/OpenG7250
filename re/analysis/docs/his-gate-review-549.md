# HIS gate review 549: tb/v1.1 89f59edb..c4fca002 (548 N1)

Verdict: **CLEARED**, no findings. 548 N1 is closed. Cleared tb/v1.1 head: c4fca002.

## Range
- 89f59edb (cleared in 548) is an ancestor of origin/tb/v1.1 c4fca002. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+11 -7): t_a3_82.py and unit/test_a3_82.py.
- Units: 2162 OK, run by the gate on a detached worktree at c4fca002.
- Saved in .work/clean-room/r549/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Content
`rf_on_point` at `t_last` now takes the SWR check's form: rf.log's last rf entry at or before `t_last` must be rf 1, at or after `t_edge`. RF that came on and went off again before `t_last` is not RF on. A unit pins that case (rf 0 at 2.5 ms between the edge at 2 ms and `t_last` at 3 ms). The existing units for no rf 1 after the edge and for an rf 1 after `t_last` stay.

Case (f) of T-A3-82 is now as I asked for item 8:
- the load is a precondition;
- RF is shown on at the SWR word and at the keyed timeout's start;
- RF off is the first of the three references;
- tag 17 is judged on a change.

## Clean-room
Test code on our own firmware, run on the emulator. No stock behaviour.
