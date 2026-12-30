# HIS gate review 548: tb/v1.1 5593751e..89f59edb (547 N1, rf_on_point)

Verdict: **CLEARED**, no findings, one nit (N1). 547 N1 is closed. Cleared tb/v1.1 head: 89f59edb.

## Range
- 5593751e (cleared in 547) is an ancestor of origin/tb/v1.1 89f59edb. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+37 -2): t_a3_82.py and unit/test_a3_82.py.
- Units: 2162 OK, run by the gate on a detached worktree at 89f59edb.
- Saved in .work/clean-room/r548/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Content
`rf_on_point` checks two things:
- rf.log's last rf entry at or before the SWR word applied is rf 1;
- an rf 1 lies between `t_edge` and `t_last`, where `t_edge` is marked just before the new PTT edge.

Either failing makes the case a part with `no_pass`, like the load precondition. The points become information under "a precondition not met", and the result is named either way.

The lag line is unjudged whenever either precondition is not met. That is stricter than needed, since RF on at the trip says nothing about the retunes, but it is the safe direction.

## Nit
**N1. RF on just before t_last.**
- The second check asks for an rf 1 somewhere between the new edge and `t_last`. If RF came on and then went off again before `t_last` (an unkey of another cause), it would still pass. The keyed timeout's first RF off after `t_last` could then be an unrelated drive 0.
- The same form as the first check is tighter: the last rf entry at or before `t_last` is rf 1.
- This is unlikely: an earlier unkey would show as its own rf 0 before `t_last`, and net.log's lower bound still holds. So it blocks nothing; take it on the next touch.

## Clean-room
Test code on our own firmware, run on the emulator. No stock behaviour.
