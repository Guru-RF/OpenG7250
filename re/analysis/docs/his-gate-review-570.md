# HIS gate review 570: tb/v1.1 4112682b..2cc38105 (568 N1: the credited RF off tied to the SWR trip)

Verdict: **CLEARED**, no findings. 568 N1 is closed. Cleared tb/v1.1 head: 2cc38105.

## Range
- 4112682b is an ancestor of origin/tb/v1.1 2cc38105. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+66 -9): t_a3_82.py and unit/test_a3_82.py.
- Units: 2216 OK, run by the gate on a detached worktree at 2cc38105.
- Saved in .work/clean-room/r570/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** one source assert, replaced by the same assert with the new argument (swr_ts).

## Content
- **Two ties, both required:**
  - **RF held off.** From the credited point to t_reset there must be no rf.log rf 1. RF on again fails, named "not the trip".
  - **The unkey's reason.** TX_STATE is read straight after hold_until_off, with the words still held and before t_reset. Its [23:16] must be unkey reason 4 (a limit) and its [31:24] limit id LIMIT_SWR 2, as in T-A3-81 (b) and spec Table B8-3. Another reason or limit id fails with both named, and so does no read at all.
- The check's name says both ties.
- **Units** cover: held off with reason 4 and LIMIT_SWR passes; RF on again, reason 6, another limit id and no read each fail; the read sits after the hold and before t_reset, with the socket drained right before it.
- **A stale reason cannot pass.** TX_STATE could carry an earlier unkey's reason, but between sessions the retunes' releases set another reason. The trip must also show an RF off within 10 ms that is held to the reset. Together the two ties close the false credit I named in 568 N1.
- **The literal wait.** The band loop's release-to-edge wait is written as `radio_wait(ctx, 0.005, every=0.001)`, so that the static drain audit reads it as short. A unit pins it equal to RELEASE_GAP_S. The drain audit itself is unchanged, with no exemption by name. This keeps the audit honest: the value is checked, not waved through.

## Clean-room
Test code on our own firmware, run on the emulator. The TX_STATE fields come from spec's Table B8-3. No stock behaviour.
