# HIS gate review 451: tb/v1.1 15f38fde..fa59b776

Verdict: **FINDINGS**, two (F1, F2). The cleared tb/v1.1 head stays 15f38fde, which is the head the ad40e16e runs use.

## Range
- 15f38fde is an ancestor of origin/tb/v1.1 fa59b776. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Six files changed (+302 -4).
- Saved in .work/clean-room/r451/.
- **Units:** I ran the full discover on a detached checkout of fa59b776, since removed: 2014 tests OK.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: none.

## Against the rows (spec 9834c375), as openg7250 asked
- **T-B8-01** ("pushed within 5 ms of a change", B8.2) **and the 15 ms.** The change is LIMIT_INHIBIT bit 5. That bit is the firmware's own reaction to the supply sample, and Table A3-2's supply row gives that reaction as ≤ 10 ms (design value). The bench sees only the injection, so the latest a conforming push can be sent is 10 + 5 = 15 ms after it. **Right.**
  - It is the composed upper bound, so a push 12 ms after an early change would pass. That cannot be seen without the change's own time. Accepted as the bench's limit, and named in the check.
- **T-B9-04** ("before or with the next status packet after a change", B9.5). The push must be sent no later than the first status packet sent 10 ms or more after the injection. Since the change comes at most 10 ms after the sample, that packet is at or after the change, so this is the latest bound. **Right**, on the same limit as above.
  - The model path ("at most one status packet before it, the one already on its way") is as the other cases.
  - The supply is restored and the 2 s inhibit waited out, so no later case meets it.
- **T-A3-13** ("the keyed timeout ... the unkey may come earlier, never later"). It is timed from key.log's last datagram taken, RF off from key.log's rf list, by 510 ms. No hp list gives a part with `no_pass`. **Right**, and the same basis as T-A3-81 (a).
  - Its fallback (RF off = key off less `t_rf_off`, when there is no rf list) has F2's weakness. It is only a fallback, since emu's key.log has an rf list. Prefer the rf list or hw.trace, and record which.
- **T-B11-13.** The row asks for the test vector exactly on the reference model, and **on the radio only the 8 ms and 12 ms cases** (28 ignored, 42 keys, 50 ignored).
  - The precondition: the edges as delivered into port 1027 give the vector's verdicts on arrival, else a part with `no_pass`. Right.
  - "Nothing keys between 25 and 60 ms." Right on this build: the 42 ms edge, accepted, waits for RF gone (the 25 ms unkey + `t_rf_off`, 30 ms, which is 55 ms) and the 45 ms release cancels it. So that check is consistent with a correct image, and the part for the 28, 42 and 50 ms verdicts is honest.
  - See F1 for the 20 ms and 60 ms checks.
- **T-A3-51.** SEND from hw.trace's store-exact lines, then T/R back in a later write by seq. The order check is right. See F2 for the timing.

## Findings
- **F1. T-B11-13 asks more than its row, and its 20 ms window has a rounding gap.**
  1. **"The 60 ms edge keys"** is asserted as a check. But 60 − 50 = 10 ms, and B11.6a lets the radio treat a 10 ms difference either way: it must ignore 9 ms or less and accept 11 ms or more. The reference model accepts exactly 10, and the row asks the radio only for the 8 ms and 12 ms cases.
     - On the emulator the arrival difference is also measured, not sent: 10.4 ms is in the free band.
     - Make the 60 ms outcome information (with the arrival difference in µs). Or judge it only when the measured difference is ≥ 11 ms (accept) or ≤ 9 ms (ignore), and leave 9 to 11 ms as information.
  2. **"The 20 ms edge starts its key within 4 ms"** compares ms-rounded times (`20 <= x <= 24`, with the next check `25 < x`). A start at 24.5 to 25.5 ms rounds to 25 and fails the first check while sitting in neither window. The row has no 4 ms figure: what shows acceptance is a start before the 25 ms release.
     - Judge in µs: a start after the 20 ms edge's arrival and before the 25 ms release's.
     - Likewise "nothing between" from the 25 ms release to the 60 ms edge, in µs.
- **F2. T-A3-51's SEND timing on the emulator is circular, with 2 ms slack.**
  - RF off is taken as rf.log's key 0 less the guard. On the guard-time build, key 0 is RF gone as the firmware judges it (rf_off_guard_us). So "RF off" is wherever the firmware's own RF-gone clock started, and an early clock (the j4 fault: SEND 20 µs under `t_rf_off`) moves RF off with it and passes.
  - `gap >= t_rf_off - 2000` then allows SEND 2 ms early on top of that.
  - **On the emulator,** take RF off as T-A3-81 and T-A3-76 do: `rf_off_ref` (the FPGA write where traced, else the drive DAC's 0, a lower bound, named). Judge SEND (hw.trace, store-exact) ≥ RF off + `t_rf_off`, with 0 tolerance.
  - The model path may keep its slack (its wall-clock ticks), as now.

## Clean-room
Judging code. No stock behaviour.
