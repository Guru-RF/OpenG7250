# HIS gate review 106: tb/v1.1 fe05e096..16b1aeb4

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared tb head is fe05e096 (review 102), so there is no gap. The range is one commit, 16b1aeb4,
with no merge, in 5 files (+366 -12). fe05e096 is an ancestor of 16b1aeb4. On origin,
tb/v1.1 = 16b1aeb4.

- T-A1-86's C-3 cases with C-3 never written now run inside the row (first_generation_cases),
  in a store of their own made the way T-A1-92 makes it:
  1. both store sectors are dumped, erased with flash.fill, and the radio is power-cycled;
  2. SET_FIRST_SECRET creates the first generation, with C-3 at its built-in values;
  3. four families of power cuts run: at each word of a C-1 write and of the boot counter's write
     (up to 16 words), and at 0.1, 0.5 and 0.9 of the start check's erase and of a C-1
     compaction's erase;
  4. in a finally block, both sectors are put back from the dumps, the radio is power-cycled, and
     the secret of the start is checked.
- The cases run only where flash.dump, flash.fill and power.cycle are offered and the radio runs
  from slot A (IDENTIFY tag 23). The catalogue and the unit tests follow.

## Checks

- Token scan (r67/scan.py): the store sectors and their 0x20000 length in the unit tests. These
  belong to the product's own store map (0104, sectors 6–7), already in tb.
- Watch item from review 95: the cases use flash.dump, flash.fill and power.cycle. tb already used
  all three at fe05e096 (t_stale.py, t_store.py, t_update.py, t_a2.py, t_a3.py). From flash.log
  the cases read only op, address and result through cut_entry and in_range. same_data,
  unidentified and overwrite are not read, so the watch item stays as it is.
- IDENTIFY tag 23, SET_FIRST_SECRET, C-1, C-3, the boot counter and the built-in TX time are the
  product's own (0072, 0104).
- No pin, chip register, stock sequence, timing or value, EEPROM calibration or crystal value
  appears.

## Verdict

CLEARED, no findings. The cleared tb head is now 16b1aeb4. Review 94 N1 stays open for the next
0139 touch.
