# HIS gate review 602: fw/v2-m4 cd201a69..b96e5127 (the limits gap on the load line; the stack's top)

Verdict: **CLEARED**, no findings, two notes. Cleared fw/v2-m4 head: b96e5127.

This is the top of the safety stack under openg7250's flash exception.

## Range
- cd201a69 is an ancestor of b96e5127. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files: board/app/src/backstop.rs, net.rs, telemetry.rs; crates/layout/tests/forbidden.rs; crates/radio/src/mgmt.rs, telemetry.rs; crates/radio/tests/mgmt.rs.
- Saved in .work/clean-room/r602/.

## Scans
- **Token hits:** TIM6. It is the backstop's timer, already a cleared name on the product side (DL1).
- stock and similar words: 0.
- **Removed asserts:** the load-line pin and the line's ending, rewritten with the new field. They are as strict as before.

## Full line
- Log rgate-test-232d7eba (old label). Its tree equals b96e5127's (33909c9b). ==COMMIT== b96e51276e8d.
- 325 ok, 0 FAILED, 12 CLIPPY-OK, FULL-LINE-OK twice, 13 ==RUN==. DONE code 0.
- **Flash:** A and B each 225748, -64 (code -104, rodata +8, padding +32).
  - By function: run's future -258, limits_step +120, load_line +38, execute -2, window -2. That sums to -104.

## The flash exception, at the top

| Condition | Met by |
|---|---|
| 1. Each commit under 1 KB, with its figure and by-function list | Largest +640 (599). Every code delta sums by function. |
| 2. The 88 % cap (230686) | 225748, 4938 under; about 4810 with TRIP_COUNT's 54339263 |
| 3. Headroom reckoning | Stated in the message, with its path. Remainder with TRIP_COUNT 1660 to 3210, corrected as I asked. |
| 4. Savings first | Taken and recorded (C +512 to +160, net_task_ends out of line, three tries dropped). |

- The top is 680 over the old baseline for A (225068) and 648 for B (225100).
- The new baseline is 225748.

## Content
- **LimitsGap.step(now_us, live)** keeps the largest wrapping gap between two consecutive live steps (armed, or keyed or keying). A non-live step ends the count; take() resets the maximum. Host-tested, including idle, arm, reset at take, disarm and the wrap.
- **backstop::now_us** reads COUNTER's ms and TIM6's us, re-reading TIM6 if the ms stepped. It is not the DWT counter, so a stopped CYCCNT gives no false small gap. Pinned.
- **limits_step** is `#[inline(never)]` (my 588 N1) and stamps first. It is the single entry for tick_limits, slot_tick and rf_off_pass.
- **The field.** It is taken right before load_line, on the line's tail only (LOAD_TAIL_NAMES five), not in GET_STATS. The line is 1804 bytes, under 1830.
- **Before it counts on a radio:** one emu run agreeing with emu's probe within 0.1 ms. That is the agreed cross-check.

## N1: the window between TIM6's update and its interrupt
- COUNTER steps in TIM6's interrupt. Between TIM6's wrap to 0 and the interrupt's increment (its entry latency), both COUNTER reads agree on the old ms while TIM6 already reads near 0.
- That reading is up to 1 ms early, so one gap can read up to 1 ms short. The window is a few cycles per ms, so it is rare, and the emu cross-check will not catch a rare case.
- Either check TIM6's update flag in now_us (pending, so add 1 ms) or state the 1 ms bound beside the field.
- Not blocking.

## N2: the gap from the arm or key to the first live step is not counted
- The sequence: an unarmed step at t0, the arm at t1, the first live step at t2. Here t2 - t1 is armed time with no limit step, and it is not recorded.
- This is just where an idle sleep could run on after the arm.
- Count the first live step's gap from the later of the previous step and the arm or key instant. Or show that the arm and the key always force a step at once.
- For the measure's next commit; not blocking.

## Clean-room
Our own firmware's measure. TIM6 is a cleared name. No stock behaviour; no hardware value.
