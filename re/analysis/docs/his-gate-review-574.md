# HIS gate review 574: tb/v1.1 fd361478..d03a37bc ((f) takes a calibration set; the SWR row's preconditions)

Verdict: **FINDINGS**, one finding. Cleared tb/v1.1 head stays fd361478.

## Range
- fd361478 is an ancestor of origin/tb/v1.1 d03a37bc. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+191 -13): t_a3_81.py, t_a3_82.py, t_emu_a3.py, t_m3_caps.py and two unit files.
- Units: 2222 OK, run by the gate on a detached worktree at d03a37bc.
- Saved in .work/clean-room/r574/.

## Scans
- Diff token scan: no hits. Message scan: no hits.
- stock, V1.0.1, V2.0.1, factory: 0.
- **Removed asserts:** two unit asserts, each replaced by a stricter one: the call order now starts with tx_path, and ten checks are counted.

## Content
- **(f) now calls tx_path first.** It loads tb's simulated set by SET_CALIBRATION:
  - P-SEN-1, one set for every band;
  - P-PWR-2 from the build: S1 2.0, S2 3.0, P_min 1 W.

  If TX is still locked without the set, the row is a part. This was missing: (f) ran on whatever the store held.
- **swr_row_active** judges fw-m4's conditions:
  1. S2 in force (LIMIT_SWR read by a non-owner);
  2. SENSOR_VALID bits 0 and 1;
  3. forward above P_min, with TLM_SWR non-zero.

  swr_precondition reads them keyed, with the forward word alone, before the reverse word.
- **Wiring.** T-A3-81 (b) and (c) get swr_probe before them. T-A3-72 gets the precondition before SWR 2.5, and its temperature steps are still judged.

## F1: an unreadable sensor while keyed is turned into a part
- Under cleared spec 32b32083 (Table A3-2 "Sensor plausibility", A3.9a 1b), a failed reader is detected at once. With tx bit 4 = 1 the image must enter SENSOR_IMPLAUSIBLE within 10 ms and unkey. spec 074bdf0a (in review 575) adds that the row whose input cannot be read acts as tripped, whether or not P-SEN-2 lists the sensor.
- swr_row_active's condition (2) is SENSOR_VALID showing forward or reverse invalid. Its condition (3) is TLM_SWR 0 with forward above P_min and both powers valid. Both are read **while keyed with tb's set in force**.
  - That state is not a precondition the bench failed to set up. It is the image failing open.
  - It is exactly f82g's cause: ADC1 Failed, every value None, the radio still keyed.
- But the commit makes it a part, "precondition: SWR row not active", never a fail. On today's images this hides the very finding the row was rebuilt to catch.
- **Failure:** f82g rerun on 040ac513. A preempted conversion latches ADC1 Failed. SENSOR_VALID reads 0 while keyed, (f) and T-A3-81 (b) and (c) become parts, and the run shows no fail.
- **Fix.** Split the conditions by cause:
  - **Legitimate parts:**
    - (1) no S2 in force: a build or calibration question, named;
    - the forward word tb sent at or under P_min: tb's setup;
    - tx_path not taken: TX locked.
  - **Fails, once the set is in force and the radio is keyed:**
    - (2) SENSOR_VALID not showing forward and reverse valid, without SENSOR_IMPLAUSIBLE entered and the radio unkeyed within 10 ms;
    - (3) TLM_SWR 0 with forward above P_min and both valid.

  If the image did unkey with a sensor fault, name that and judge it as the A3-2 reaction: the fault within 10 ms, the next key refused. Add a unit for each split.

## Clean-room
Test code on our own firmware, run on the emulator. The values are tb's simulated set. No stock behaviour.
