# HIS gate review 554: tb/v1.1 2f55661f..88781b55 (T-B10-57's rx_lost rule against the count at the shed, a unit)

Verdict: **CLEARED**, no findings. Cleared tb/v1.1 head: 88781b55.

## Range
- 2f55661f (cleared in 552) is an ancestor of origin/tb/v1.1 88781b55. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+45 -0): unit/test_0142.py only.
- Units: 2172 OK, run by the gate on a detached worktree at 88781b55.
- Saved in .work/clean-room/r554/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Content
- `ShedCountedAtTheShed` runs T-B10-57's own rule (`marked_loss` with the GET_STATS brackets) on 300 shed-heavy runs for each of two count moments. 35 % of the packets have a skip of 1 to 7, and each answer moment falls anywhere inside its bracket.
- The two moments are the count at the shed (0.05 of the way through the gap: fw-m4's new form) and the count at the next served edge (0.95: the old form). All runs pass, and an extra count still fails.
- So the rule needs no change. Both count moments fall between the gap's two packets, where the rule looks. This answers my (3) of 30 Dec.
- tb's note stands: rx_lost is taken in packets. If push_lost counted more than one per packet, rx_lost would exceed the skipped packets and the row would fail rightly. e423c215's run (rx_lost +4658 against 4653 skipped) fits a per-packet count. fw-m4's push_lost unit, which tb asked for, settles it for (A).

## Clean-room
Test code, a host unit only. No stock behaviour.
