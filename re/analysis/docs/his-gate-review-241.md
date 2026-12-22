# HIS gate review 241: tb/v1.1 383e0a14..cf500167 (T-A3-82)

Requested by openg7250 on 2026-12-22. Three commits: 9b6c5af8, 2a376219 and cf500167.

## Range checks
- 383e0a14 (the cleared tb head, review 237) is an ancestor of cf500167. The range has three
  commits and no merges. origin/tb/v1.1 is cf500167. Author and committer are on8st.
- **Spec import (9b6c5af8):** `git diff 8eb6a537 9b6c5af8 -- product/spec` and
  `git diff 8eb6a537 cf500167 -- product/spec` are both empty. 8eb6a537 was cleared in review
  236.
- **tb:** testbench/t_a3_82.py (new, 459 lines), unit/test_a3_82.py (19 units on a fake),
  __main__.py and the catalogue.
- Saved for the record: .work/clean-room/r241/tb.diff and msgs.txt.

## The change
- **T-A3-82, written against emu's cpu.stall** (as agreed with emu). It is skipped with
  "needs cpu.stall" until the fixture is offered.
- **Runs:** per KEYED_TIMEOUT (500, then 100 ms written), cases a to e. Each case runs a
  number of fired cycles (default 100), with S on the 3rd High Priority packet plus a seeded
  random 0 to 9999 us.
- **Judged per cycle:**
  - PB14 low by min(S + 20 ms, last packet + KEYED_TIMEOUT + 20 ms);
  - from PB14 low to the reset: no PA DAC write, no T/R change, no chain A frame, and no FPGA
    command other than the 0x04 reads;
  - the reset within 10 ms;
  - "restart: stop keyed-stall" before the start;
  - at the start, channels 1, 2, 7 and 8 written 0 before PB14 is released;
  - FAULT_CODE 19 with a keyed-stall hp or tick entry, drop reason 5, and an arm refused.
- **Per case:**
  - (b) released after PB14 low;
  - (e) a handler stall on exception 56 (EXTI15_10);
  - (d) a stall in the hang delay (as a) and while not keyed (no reset, no keyed-stall);
  - (c) no stall under T-A3-81's load and T-A3-13's flood: PB14 never low while keyed, unkey
    reason 2. It is a part where the flood stays below 95 % of line rate.
  
  A missed arm is re-run, and three in a row is a runner fault.

## The four checks
- **Traceability:** the pins in the tb code are all as cleared and used in tb before:
  - PB14, the T/R lines PF4, PF6, PC7 and PH11, and chain A's PA11 (HIS 85);
  - the FPGA's 0x04 read and 0x01 frame (HIS 80);
  - SPI1 (HIS 85).
  
  Exception 56 is EXTI15_10's vector (IRQ 40 + 16), a public Arm and RM0468 fact. 0x0E00 is
  a TX_ARM_STATE value in a unit. No new hardware statement.
- **Tags:** none claimed.
- **Indirect leaks:** none.
- **Safety under 0023 and 0025:** the test judges every point of A3.6 and T-A3-82 as written,
  including the controls (c) and (d). It does not judge whether PB14 low ends RF, as 0147
  says.

## Scans
- **Token scan of the added non-spec lines:** PB14, gpio, DAC, PF4, PF6, PC7, PH11, PA11,
  SPI1, EXTI, register and 0x0E00, as above.
- **Commit-message scan:** no hits.

## Note (not a finding)
- **N1:** the packet bound uses cpu.stall's last_hp_read_t_us, the time the image read the
  packet. The spec counts from the packet "acted on", which comes a little later. So the
  test's bound is stricter by the packet's processing time. In these cases it does not bind:
  S is within 10 ms of the last packet, so S + 20 ms is always the smaller bound. If a case
  ever stalls long after the last packet, judge from the acted-on time, or allow the
  processing time.

## Verdict
CLEARED, no findings. The cleared tb head is now cf500167.
