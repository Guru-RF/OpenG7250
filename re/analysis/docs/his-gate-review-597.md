# HIS gate review 597: fw/v2-m4 ae8bea6c..159afe9d (the keyed timeout's phase sweep, tests only)

Verdict: **CLEARED**, no findings. Cleared fw/v2-m4 head: 159afe9d.

The first commit of the re-picked safety stack under openg7250's flash exception. This commit adds no bytes.

## Range
- ae8bea6c is an ancestor of 159afe9d. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files: crates/safety/src/keypath.rs (a test only).
- Saved in .work/clean-room/r597/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- No asserts removed.

## Full line (fw-m4's log rgate-test-159afe9d)
- ==COMMIT== 159afe9d0087; the tested tree is the pushed tree (6fc814d2).
- 325 "test result: ok", 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==.
- rgate: ended DONE code 0.
- Flash: A and B each 224996, +0.

## Content
- **The test.** keyed_timeout_never_before_kt_after_the_read_at_any_phase_and_by_kt_plus_10_ms models the board's clocks:
  - the read stamped with its floor ms;
  - the tick called with its own floor ms;
  - read phases across a ms, tick phases across 2 ms, and tick gaps of 2, 2.5 and 5 ms;
  - KT 100 and 500.
- **What it pins:** the unkey never comes at or before KT after the read, always comes by KT + 10 ms, and gives reason KeyedTimeout.
- **The finding.** KeyPath::tick's compare cannot be early on the image's own clock. That is what led to the stamp fix in 598.

## Clean-room
Our own key path's host test. No stock behaviour; no hardware value.
