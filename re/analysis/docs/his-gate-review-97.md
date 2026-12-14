# HIS gate review 97: image dcdf63ab-emu-keys, spec/draft 86825544..17aa837f

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## The image dcdf63ab-emu-keys

- Build log: g7250-fw-m3 .work/logs/rgate-lit-imgdcdf63ab.log.
- BUILD.txt: emu_keys_build true, build_prf3 mode1, revision dcdf63ab4f, repro yes.
- `shasum -a 256 -c EMU-SHA256SUMS` passes all 8 entries, and every hash appears in the log.
- The log has 17 "no test text" lines, one "out/ holds exactly what SHA256SUMS lists", and ends
  with "rgate: ended DONE code 0".
- Result: OK. The revision is the m3 head cleared in review 96.

## spec 17aa837f (2 files, +18 -9)

The cleared spec head is 86825544 (review 95), so there is no gap. The range is one commit with no
merge, and 86825544 is an ancestor of 17aa837f. On origin, spec/draft = 17aa837f.

- Editorial. A SET_CONFIG that drops the arm now runs in this order:
  1. unkey and disarm;
  2. wait for RF gone, bounded as in A3.9a item 1a;
  3. the store write;
  4. the reply;
  5. for C-1, the address is applied last.
- The commit touches A1.6 C-1 and C-3, A1.9, B2.3 "Flash work", A3.9a item 1a, T-A1-30 and the
  changelog. It follows fw-m3 dcdf63ab, cleared in review 96.
- RF gone is the product's own definition: forward power below `P_rf_off`, or `t_rf_off` after the
  unkey, at most `t_reset_wait`. These are product parameters, and the text gives no values.
- "A stall during that wait" refers to flash work, an MCU property as noted in review 96. It is not
  a board or stock fact.

## Checks

- Token scan (r67/scan.py): no hits.
- No pin, chip register, stock sequence, timing or value, EEPROM calibration or crystal value
  appears.

## Verdict

CLEARED, no findings. The dcdf63ab emu-keys image is OK. The cleared spec head is now 17aa837f.
Review 94 N1 stays open for the next 0139 touch.
