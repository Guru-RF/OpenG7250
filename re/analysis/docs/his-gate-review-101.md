# HIS gate review 101: tb/v1.1 bfa67a17..e90d6088

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared tb head is bfa67a17 (review 99), so there is no gap. The range is one commit, e90d6088,
with no merge, in 2 files (+89 -29). bfa67a17 is an ancestor of e90d6088. On origin,
tb/v1.1 = e90d6088.

- This changes the start-check erase cases of T-A1-86. After each setup cut, tb checks whether
  flash.log shows only the program cut. If it does, and flash.dump reads the torn word as all ones
  (torn_unchanged), the setup cut changed no bit. tb then drops the armed erase cut and runs the
  case again with the setup cut one word earlier, up to SETUP_TRIES (3) times.
- Basis: ek24, the product image on the emulator. Word 8 of 9 was the C-3 record's second word,
  unset band limits and padding. The record layout is the product's own (0104 store map).

## Checks

- Token scan (r67/scan.py): no hits.
- Watch item from review 95: tb reads flash.dump, the 32-byte word at the torn address, and
  flash.log's result, op and torn address. tb already used flash.dump at bfa67a17 (t_flash.py).
  same_data, unidentified and overwrite are not read, so the watch item stays as it is.
- "Reads all ones" is the erased state of the MCU's flash, a chip property, not a board or stock
  fact. The addresses are the product's store map.
- No pin, chip register, stock sequence, timing or value, EEPROM calibration or crystal value
  appears.

## Verdict

CLEARED, no findings. The cleared tb head is now e90d6088. Review 94 N1 stays open for the next
0139 touch.
