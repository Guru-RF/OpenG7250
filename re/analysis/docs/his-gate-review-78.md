# HIS gate review 78: spec/draft e2eef642..b59bf014, fw/v2-m1 0c5ea3ce..37c15733

- Date: 2026-12-13. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 40d38eb1.
- Ranges asked:
  - spec/draft e2eef642..b59bf014. This starts at the cleared head (review 74), so there is
    no gap.
  - fw/v2-m1 0c5ea3ce..37c15733. This starts at the cleared head (review 76), so there is no
    gap.
- The diffs are in `.work/clean-room/r78/`.

## spec/draft: the r1.0 release-notes draft (2738a316, b59bf014)

- **0135–0138 summary.** Each is described as its decision states it.
- **What transmit needs.** The build needs:
  - the freeze rule: the stored set, the board values, P-TX-1 and P-SYS-9;
  - the key sequence of A3.9a, which "waits for the HIS key-sequence facts";
  - P-SYS-1 shown, or a mitigation (0093), and ON8ST's go.

  This matches the gate's watch item: the key FACTS are still incomplete, so no release can
  reach a key step. No fact is claimed as known.
- **The P-SEN-2 and P-PWR-1 rows in the table.** These name the parameters and their rules
  (0136, 0137) with no values.
- **Host notes.** These cover LIMIT_SWR 1–999 and tag 9 below 100, the held REDUCE (200 ms,
  100 ms window), the A3.9c wire order, MAINTENANCE and IN_FAULT during a commanded reset,
  discovery byte 23, and the DDC0 loss note (bit [0], rx_lost, planned pauses). All are
  restatements of cleared spec rules.

Nothing here is a hardware value, a pin or a stock behaviour.

## fw/v2-m1 37c15733

This is a host test, `facts_in_force.rs`, behind `emulator-fpga-bus`. The emulator DDC0 build
holds the HIS's facts (`IN_FORCE == FACTS`, not complete) and no board value, so `run_key`
refuses with `FactsPending` before any step. The t_settle and t_rf_off timings are test inputs.
This test backs the watch item: a non-emu-keys build cannot reach a key step.

## Verdict

**CLEARED.** There are no findings. Nothing goes beyond his/next 40d38eb1 or comes from stock
firmware. After the push, the cleared heads are spec b59bf014 and m1 37c15733.
