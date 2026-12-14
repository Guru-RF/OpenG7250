# HIS gate review 120: tb/v1.1 3a24eb2f..61c685c2 (11 commits)

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head tb 3a24eb2f (review 119), so there is no gap. It is 11 commits
with no merge, all by on8st, and the start is an ancestor of the end. On origin, tb/v1.1 =
61c685c2. The range touches 26 files, +690 -68.

## PA10 naming (openg7250's question)

ea980da4 makes hw.observe's spi1_a.oe_PA10, and the model's pins.PA10, the pin level. Before, the
reference model reported it as an enable flag. Now 1 (high) means chain A's outputs are disabled,
and 0 (low) appears only while RF_PATH_TEST's test state drives them.

- T-A1-109 and its unit fakes follow the change. T-A3-70 (2e1e15e9) judges PA10 high while
  unkeyed.

Against HIS 85 (his/next 40d38eb1):

- his/85-rf-control.md line 24: chain A's output enable is PA10, inactive (PA10 high) until a
  frame with bit 7 clear has been latched. Tagged HIGH.
- Line 37: "The output-enable lines PA10 and PH10 are active low: high disables".
- his/90-needs-hardware.md: PA10 is the active-low output enable. Tagged HIGH.

So "PA10 high = disabled = safe level" is a cleared HIS fact, and the new reading matches it. The
old enable-flag reading was the inconsistent one.

PA10 is not new to the product side:

- At 3a24eb2f, tb already names it in testlist-format.md (hw.observe "oe_PA10"), trace.py,
  t_a3.py, t_m3_rfpath.py, t_proposed.py and the catalogue. The refmodel also names it.
- The spec names it with its HIS 85 tag in A3.1b and Table A3-6b.

No new pin is introduced. The frame 0x41 in T-A1-109 was already there at 3a24eb2f.

## The other commits

- **Spec import (7d7554bd).** product/spec's network-interface.md, CHANGELOG.md and 0139 are
  byte-identical to spec/draft 3354b2c4 (review 119). The catalogue row T-A3-70 follows it.
- **69edc009, T-B10-47.** The row is skipped on ATU_STATE 5 (P-ATU-1 not set; Table B8 group 4;
  0122).
- **c0f16059, T-B10-16.** The unkey is judged from rf.log's key 0 against the radio time of the
  last High Priority packet.
- **bad1225c, T-A3-13.** "Keyed at the injection" is decided from rf.log's key events.
- **14d58707, T-B10-40, and c266205a, T-B10-39.** The waits are in radio time. T-B10-40's 10 s TX
  time limit is the product's own.
- **78f54e0a, T-A3-68 and T-A3-72.** The rows wait for the filtered PA temperature to cross
  (P-SEN-4). The time constant is read from tb's simulated set (encodings.simulated, 5 s), not
  from a radio or stock. The reference model takes 0.
- **2e1e15e9, T-A3-70.** The row follows spec 3354b2c4. The chain B part is judged only where the
  build holds P-RF-1; otherwise it is a part.
- **62dfecf7, the CW keyer rows and T-A3-51, and 61c685c2, T-B3-36.** The schedules are placed in
  emulated time with net.inject.
- net.inject, rf.log's key and keyed_timeout events, ATU_STATE and P-SEN-4 were all used by tb
  before this range.
- openg7250 reports 1373 units OK. ea980da4 reports cargo 201 tests each, debug and release, all
  passing.

## Checks

- Token scan (r67/scan.py) hits:
  - PA10, discussed above;
  - the 17 MHz line from the identical spec import (review 112);
  - DDC0 and DUC0 frequencies, which are amateur band test values.
- No pin beyond those already cleared, no register, stock sequence, timing or value, EEPROM
  calibration or crystal value appears.

## Verdict

CLEARED, no findings. The PA10 naming in tb matches HIS 85 (active low, high = disabled, HIGH). The
cleared head is now tb 61c685c2. No findings are open.
