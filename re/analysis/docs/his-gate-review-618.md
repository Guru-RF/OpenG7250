# HIS gate review 618: tb/v1.1 fc080a67..e2843dee

Range: one commit on tb/v1.1 (on origin), reviewed from the last cleared
tb head fc080a67 (review 617).

Verdict: **CLEARED, no findings.** 617 N2 is closed.

## What changed

- `testbench/time_base_n1.py`, T-A3-82's second figure. It read
  "step_tick_limits_us (the longest limits-step call on the CYCCNT
  line), information". It now reads "the longest whole P2::tick_limits
  call, of which limits_step is one part; the image's own figure".
- `unit/test_time_base_n1.py`: two assertions on that wording are added
  to `test_a3_82_second_figure`. The count stays 2262, because no new
  test method is added.

No judgement, bound or parameter changed.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st, leak scan of
  the diff and the message clean, 0 stock words, no removed asserts.
- I checked fw-m4's statement against the firmware at 08fa2302 (our own
  firmware):
  - `net.rs` takes `t = crate::now()`, calls `p2.tick_limits(...)`, then
    `step(steps, STEP_TICK_LIMITS, t)`;
  - `step` stores the running maximum of `crate::since(t)`;
  - `crate::now()` is `embassy_time::Instant::now()` (`main.rs` 1268).

  So the field times the whole `P2::tick_limits` call on embassy's clock,
  not on the DWT counter. Dropping "on the CYCCNT line" makes the note
  more accurate, not less.
- In a clean worktree at e2843dee, the units in `testbench` give Ran
  2262, OK.

## Note (no finding)

N1. The purpose of `time_base_n1.py` is to name each figure's time
source. T-A3-82's second figure could say "on the image's embassy clock"
where it now says "the image's own figure". It is information only.

Cleared tb head: e2843dee.
