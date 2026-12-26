# HIS gate review 355: tb/v1.1 54f353a6..cb799fb9

Verdict: **CLEARED**, no findings. One note (N1).
Cleared tb/v1.1 head: cb799fb9.

## Range
- 54f353a6 is an ancestor of origin/tb/v1.1 cb799fb9. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+138 -4):
  - testbench/testbench/t_0142.py;
  - testbench/unit/test_0142.py;
  - testbench/unit/test_b10_58_native.py (new, 4 tests).
- Saved in .work/clean-room/r355/.
- Units: I ran the full discover on a detached checkout of cb799fb9, since removed: 1895 tests OK, as tb reports.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.
- test_0142's three start filters change from "not stop" to "has seq_start", so native calls are not counted as starts. The expected lists are unchanged.

## Content
- **Drain, native path.** With pause_us offered, the drain is one duc.feed {pause_us: level − LOW_LEAD_MS}. Then the watch runs through the pause plus 50 ms, and the level is read fresh.
  - There is no stop, start or time.wait, so the host's speed (65 to 81 ms of radio time per stop and start on the untimed bus) no longer enters the gap.
  - The gap is recorded from the reply's resume_us − t_us.
- **Top-up, native path.** With ahead offered, it is one duc.feed {ahead: n, spacing_us: TOPUP_SPACING_US}, with n at most 64. That cap is far above the top-ups' own sizes (8 or fewer packets for 10 ms ahead), and the capped n is what goes into sent and top_ups.
- **The probe.**
  - It runs once. An error other than "not running" or "busy", or a reply without resume_us or last_us, marks the fields not offered, and the 6420095d path stays. That is tested, including that the probe happens exactly once.
  - "not running" and "busy" are raised as Skip: a bench order fault, never a pass.
  - Once marked offered, any later error is raised.
- **Judging unchanged.** judge_b10_58, judge_above, hold_low's criteria, t_low and NotHeld/RunnerFault are untouched. The model path (GapFeed) is untouched.
- **Dependency.** The native path depends on emu's coming duc.feed fields. Until that commit lands, the probe falls back. Emu's fixture commit is reviewed on its own; what tb asks of it is resume_us and last_us in the reply, and the busy and not-running errors.
- **Clean-room.** Bench pacing on our own emulator fixtures. No stock behaviour and no hardware fact.

## Note
- **N1. The watch runs on host time, the pause on radio time.** w.run((level − 3 ms) + 50 ms) waits in host time, while the pause runs out on the radio clock.
  - On a bus where radio time runs slower than host time, the level can be read before the pause has ended. It then reads somewhere between the start level and 3 ms.
  - The loop either drains again (at 5 ms or more) or breaks, and hold_low then checks over its own window. The pause still ends at about 3 ms, so the outcome is safe.
  - At worst there is a second pause_for against a FIFO that is still falling. A second pause called while the first runs gets "busy" and is raised.
  - Watching until radio time passes resume_us (hw.observe, where offered) would close it. 353 N1 and N2 no longer matter on the native path.
