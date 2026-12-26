# HIS gate review 336: tb/v1.1 b75a0ded..5f2d18b8

Verdict: **CLEARED**, no findings. One note (N1), not blocking.
Cleared tb/v1.1 head: 5f2d18b8.

## Range
- b75a0ded is an ancestor of origin/tb/v1.1 5f2d18b8. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed: testbench/testbench/p2.py (+46 -7) and the new testbench/unit/test_reach_radio_time.py (+89).
- Saved in .work/clean-room/r336/, with core.py at the head.

## Scans
- Diff token scan: no hits. Message scan: no hits. stock, V1.0.1, V2.0.1, factory: 0.
- No assert was removed.
- The new unit file carries the joint MIT notice (0151).

## Content
- **The new helper.** `reach_state(wall, radio, limit_s, emu, k)` gives one of three states.
  - On the model (no radio clock), the wait is host time only: "missing" at limit_s, the same as before.
  - On an emulator, "missing" needs both floors: limit_s of radio time and a host floor. The host floor is limit_s, or limit_s / k for a radio faster than the host. This is the same rule as Elapsed and core.radio_poll.
  - "capped" means core.WALL_CAP (12 x limit_s + 60 s) ran out before both floors were met.
- **wait_reachable** now raises RunnerFault on "capped" and Missing on "missing". The note on a reply adds the radio seconds.
- **What the result means.** I checked core.run_one at 5f2d18b8:
  - RunnerFault becomes status "error", not a pass or a skip.
  - Missing becomes "fail".
  - So an image that never answers while the radio clock runs is still a fail. The wall cap never turns into a pass.
  - The only change in verdict: before, a wait that hit 12 x limit_s on the wall with less than limit_s of radio time was a fail. Now it is an error that names the host load and the radio seconds actually given. That matches radio_poll's "capped is the bench's give-up, not the radio's failure", cleared earlier.
- **Units.** test_reach_radio_time has 7 tests: the model's floor, both emulator floors, the cap edge, the fast-radio host floor, a slow emulator reached after the host limit, the cap as a runner fault naming the load, and no reply within both floors as Missing. The radio clock is patched on core, and the function imports it at call time, so the patch takes effect.
- **Model check.** openg7250 reports 252 results (132 pass, 104 skip, 16 blocked, 0 fail, 0 error), every status as in the 57629d6d recount. I did not rerun it.
- **Clean-room.** This is bench timing logic only. There is no hardware fact, no stock behaviour and no emulator internals; "hw.observe t_us" is the bench interface's name for the radio clock.

## Note
- **N1 (information, for whoever judges a run).** A "no discovery reply ... within the wall cap" error is a load artefact only if its text shows the radio time advancing (for example 5.0 of 20 s). If an error ever shows about 0 s of radio time, the emulator's clock stopped. That needs a look on the emu side (a stalled instance, or an image that stops emulated time) before anyone waives it as host load.
