# HIS gate review 572: tb/v1.1 2cc38105..fd361478 (T-A3-82 (f): the keyed timeout's reference from net.log)

Verdict: **CLEARED**, no findings. Cleared tb/v1.1 head: fd361478.

## Range
- 2cc38105 is an ancestor of origin/tb/v1.1 fd361478. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+56 -4): t_a3_82.py and unit/test_a3_82.py.
- Units: 2218 OK, run by the gate on a detached worktree at fd361478.
- Saved in .work/clean-room/r572/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Content
- **The cause.** (f) never started net.log, so last_hp_arrival found nothing and fell back to the bench's mark, read after its last idle. That mark comes about one HP interval after the last packet delivered: emu's 22.5 and 25.0 ms.
- **Now, where net.log is offered,** (f) starts net.log before the last keyed stretch, runs 30 ms of HP packets, then marks t_last.
- **The reference is last_hp_send:** net.log's last to_radio entry on port 1027 with t_us before RF off, on the radio's clock. The owner's port comes first, else any peer, and the source is named. A packet after RF off is excluded.
- **The fallback.** The bench's mark is used only without net.log or without an entry. It is then judged on the upper bound only, with the reason named.
- **The lower bound** "not before KEYED_TIMEOUT" applies to every net.log source. A unit pins f82g's 99.414 ms as a fail and 100.586 and 110.586 ms as passes.
- **The any-peer case** can only make RF off look early, never late: it fails, never passes falsely. It is named.
- **Other rows, checked by tb and unchanged.** T-B10-07 (net.log's arrival), T-A3-81 (a) (key.log or net.log, else a part), the CW hang row (key.log's HP list), T-A3-13 and the flood row (rf.log or key.log).
- **Spec's answer on the lower side,** given since: B10.5's bounds are exact. The radio MUST NOT unkey before KEYED_TIMEOUT, counted from the owner's last HP packet's arrival, and all slack is on the late side (0020 section 16). 0153 (a)'s step allowance does not apply. So tb's strict lower bound is right, and f82g's 99.414 ms is an early unkey: a firmware point (see the answer sent with this review).

## Clean-room
Test code on our own firmware, run on the emulator. No stock behaviour.
