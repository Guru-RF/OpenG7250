# HIS gate review 596: fw/v2-m4 1bec1b69..ae8bea6c (571 N2: the flash wait's bound with a stopped counter)

Verdict: **CLEARED**, no findings, one note. 571 N2 is closed. Cleared fw/v2-m4 head: ae8bea6c.

## Range
- 1bec1b69 is an ancestor of origin/fw/v2-m4 ae8bea6c. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files: board/common/src/flash.rs, crates/safety/src/flash_wait.rs (new), lib.rs and crates/layout/tests/forbidden.rs.
- Saved in .work/clean-room/r595/ (the range covers both commits).

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** B2.3-y's loop pin, rewritten with the poll count. It is stricter.

## Full line (fw-m4's log for ae8bea6c)
- ==COMMIT== ae8bea6c45b6.
- 325 "test result: ok", 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==.
- rgate: ended DONE code 0.
- Flash: A and B each 224996, +96. That is still under the old baseline (225068), so the exception's conditions are met with room to spare.

## Content
- **g7250_safety::flash_wait.**
  - `waited(cycles, polls) = max(cycles, polls × MIN_POLL_CYCLES)` and `gave_up = waited > limit`, with MIN_POLL_CYCLES 16.
  - wait_and_lock counts polls only under `!gave_up` (pinned), so the IWDG feed stops once either the counter or the poll count passes LIMIT.
- **Host tests:**
  - with the counter running, the give-up is the counter's, at each per-poll cost from 16 to 5000;
  - a frozen counter gives up by the polls, at exactly LIMIT/16 + 1 polls and not before;
  - the extremes.
- **This closes 571 N2.** A stopped CYCCNT can no longer hold the masked flash wait with the IWDG fed for ever. After the poll bound the feed stops and the watchdog resets, as B2.3 and 0081 point 2 intend.

## N1: MIN_POLL_CYCLES must be a true lower bound, and the stopped-counter bound stated in time
- The rule never gives up early with the counter running only if every poll takes at least 16 cycles. State how that is known (the loop body's instruction count with the sampler off, in RAM, masked) and pin it.
- With the counter stopped, the time to give up is LIMIT/16 polls times the real cycles per poll. The commit's figure is 21.5 s at 43 cycles a poll. The sampler-on poll is slower, so state the worst case in seconds as the bound for this fault case.
- For the next commit on this file; not blocking.

## Clean-room
Our own firmware's flash wait and host tests. No stock behaviour; no hardware value added.
