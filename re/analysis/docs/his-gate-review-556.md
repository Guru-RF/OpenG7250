# HIS gate review 556: tb/v1.1 a258d715..9a4a94a4 (T-A3-83, A3.10 time base stops)

Verdict: **FINDINGS** (F1), one note (N1). The cleared tb/v1.1 head stays a258d715. The row is blocked until emu's fixture, so nothing runs on it yet.

## Range
- a258d715 (cleared in 555) is an ancestor of origin/tb/v1.1 9a4a94a4. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+344 -1): t_a3_83.py and unit/test_a3_83.py (new), and `__main__.py`, where the row is registered.
- Units: 2182 OK, run by the gate on a detached worktree at 9a4a94a4.
- Saved in .work/clean-room/r556/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0. **Removed asserts:** none.

## Content
The row follows 9686ae02's text in four cases:
- **(a) unkeyed at 192 ksps:**
  - the fault (FAULT_CODE 19, FAULT_CLASS 2, SAFETY_STATE set), the log entry `dl1-cycle-counter`, one console line, fault_19 +1;
  - an arm refused, and FAULT_CLEAR 19 rejected with NOT_CLEARABLE;
  - no DDC0 packet after the 100 ms settle, with rx_lost risen; status packets arrive and GET_STATS answers;
  - held 10 s with no reset: reset_watchdog and tag 17 unchanged, and no FAULT 17, WDT_RESET_AT_START or watchdog-cause line.
- **(b) keyed on emu-keys:** as (a), plus the unkey (reason 5, drop reason 6). A part where TX is locked.
- **(c) RESTART with the fixture cleared:** the RESTART is the only reset (tag 17 then 2, reset_software +1, reset_watchdog unchanged), then SAFETY_STATE 0, DDC0 again and fault_19 kept. A stop and a RESTART with the fixture holding gives FAULT_CODE 19 again.
- **(d) no fixture:** under the DUC stream, cpu.stall's duty form at (f)'s floor, and the flood: fault_19 unchanged and FAULT_CODE not 19. A part for each load not offered.

The cases run in the order (a), (c), (b), (d), each leaving the radio clean for the next. Each RESTART is followed by a clear or a stop as the case needs. The log match is right: `raise_internal` logs "internal error <which>", so `dl1-cycle-counter` is in the entry.

## Finding
**F1. The one console line is looked for by a line the firmware no longer prints.**
- `CONSOLE_WORD = "cycle counter"` is fw-m4's earlier "dl1: cycle counter stopped".
- fw-m4's 357e1353 drops that line: the stop now goes through the fault's own paths. The fault's console line is fault.rs's `app: FAULT code 19 (class 2) entered`, which holds no "cycle counter".
- So (a) and (b) would find 0 lines and fail with the firmware right.
- **Fix:** count the fault's line, `FAULT code 19 (class 2) entered`, exactly once in the window. If 357e1353 prints the check's name on the console as well, count that line instead, by its text in 357e1353. Then pin the string with a unit against the firmware's format.

## Note
**N1. (d) and the current emulator model.**
- On emu's present model the cycle counter reads true only at a translation block's end. Under (d)'s duty load, the CYCCNT form reads zero spans with nothing stopped and would raise the fault: a false fail for the emulator's reason.
- Run (d) only on emu's read fix, or name it a part on a model that reads CYCCNT stale. Ask emu to push the time-base fixture with, or after, the read fix.

## Clean-room
Test code on our own firmware, run on the emulator. No stock behaviour.
