# HIS gate review 557: tb/v1.1 9a4a94a4..b0f85336 (556 F1, N1; emu's fixture form)

Verdict: **CLEARED**, no findings. 556 F1 and N1 are closed. Cleared tb/v1.1 head: b0f85336, which clears a258d715..b0f85336 as a whole (556's 9a4a94a4 included).

## Range
- 9a4a94a4 is an ancestor of origin/tb/v1.1 b0f85336. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+83 -14): t_a3_83.py and unit/test_a3_83.py.
- Units: 2185 OK, run by the gate on a detached worktree at b0f85336.
- Saved in .work/clean-room/r557/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Content
- **556 F1:** the one console line is now `app: FAULT code 19 (class 2) entered`, counted exactly once in the window. It is matched whole, so code 190 or class 1 does not count.
  - I checked the format against fw-m4's 357e1353 itself: fault.rs line 86 prints `app: FAULT code {} (class {}) entered`, the same text.
  - rx.rs at 357e1353 prints no other line, so the earlier "dl1: cycle counter stopped" is gone, as tb now assumes.
  - A unit pins the string.
- **556 N1:** (d) runs only where endpoint.json states `emulator.core_time_reads` true, which is emu's read-fixed model. Otherwise it is a part named "stale core-time reads". (a) to (c) need the fixture, which is offered only on that model, so they are blocked without it.
- **The fixture, as emu b700013d's form:** `cpu.timebase {action: stop, in_us, keep_over_reset}`, `{action: read}` and `{action: clear}`.
  - The stop's `armed` answer is checked.
  - After the settle, the read's state, stopped_at_us, cyccnt and cyccntena_written are named as information.
  - (c)'s holding stop uses `keep_over_reset: true`, so "the fault again after the start" rests on the fixture, not on chance.

## Clean-room
Test code on our own firmware, run on the emulator. No stock behaviour.
