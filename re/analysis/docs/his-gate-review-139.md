# HIS gate review 139: tb/v1.1 0988b48b..3e716694

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head tb 0988b48b (review 138), so there is no gap. It is two
commits with no merge, both by on8st, and the start is an ancestor of the end. On origin,
tb/v1.1 = 3e716694. The commits touch 8 files, +132 -35.

### The commits

- **1beb3be1, the CW element rows judged from cw.log where offered.** This covers T-B10-33, -39,
  -43 to -46, T-A3-51's hang half and T-B10-51's break-in half.
  - cw_marks pairs each start (mark 1) with the end that has the same n. Entries are read page by
    page (from = next), and any dropped entries fail the test.
  - tb uses only cw.log's fields {t_us, mark, n}, cleared on the emu side in review 132. It never
    uses the raw word or its address.
- **3e716694, the T-EMU-BUSLOAD rows.** bus.load's field is renamed from spi6_busy_us to
  net_bus_busy_us. This is tb's half of review 138's N1.
- openg7250 reports 1417 units OK.

## Checks

- tb at 3e716694:
  - 0 mentions of SPI6;
  - 0 mentions of the CW word's address (58024bf4, 5802_4bf4, 0x3f4).
- Token scan (r67/scan.py): no hits.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Open items

- **Review 138 N1.** tb's half is done. The emu half, bus.load documented with net_bus_busy_us,
  follows in emu's range. N1 closes then.
- **Watch item.** bus.load is still not on cleared emu/bench (0c3fff91), and 0142 is still not in
  spec. Both are reviewed when their ranges come.

## Verdict

CLEARED, no findings. The cleared head is now tb 3e716694.
