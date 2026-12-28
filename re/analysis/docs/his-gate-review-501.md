# HIS gate review 501: tb/v1.1 69834bb7..dbad425d (with 500)

Verdict: **CLEARED**, no findings. 500 N1 is closed.
Cleared tb/v1.1 head: dbad425d.

## Range
- 69834bb7 is an ancestor of origin/tb/v1.1 dbad425d. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+41 -3): testbench/t_m3_b11.py and unit/test_emu_batch1.py.
- Saved in .work/clean-room/r501/.
- **Units:** I ran the full discover on a detached checkout of dbad425d, since removed: 2116 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## 500 N1, closed
- `Phases.kept` records the host time of the last keepalive that carried PTT 1.
- The next phase's keyed check names it: "a keepalive with PTT 1 was sent N s of host time before this phase's plan began, so the first edge's t_ref may be that keepalive, not the plan's last 1".
- Keepalives with PTT 0 are not named, since they do not move `t_ref`. Emulator only.
- So a failure caused by a moved `t_ref` names that cause. It adds no check and changes no verdict, which is what 500 asked.

## Clean-room
Judging code. No stock behaviour.
