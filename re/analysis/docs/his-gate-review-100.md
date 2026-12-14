# HIS gate review 100: fw/v2-m3 dcdf63ab..7b0495ca, image 7b0495ca-emu-keys

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared m3 head is dcdf63ab (review 96), so there is no gap. The range is one commit, 7b0495ca,
with no merge, in 3 files (+46 -12). dcdf63ab is an ancestor of 7b0495ca. On origin,
fw/v2-m3 = 7b0495ca.

- This commit answers fw-m2's F1. rf_gone_wait used to return at t_reset_wait before the unkey run
  raised RF_NOT_KEYED. Now, at that bound with RF not gone, it runs up to BOUND_PASSES (10) more
  key-path passes until the fault is active or RF is gone. It then calls sync_faults to push the
  fault, and only after that does the caller's store write, reply or address change follow.
  The basis is A3.9a item 1a and spec 17aa837f.
- N1: the rf_off_pass doc in p2.rs now covers both callers.
- T1: the forbidden.rs pins follow, with a new test of the fallback and its single exit.

## The image 7b0495ca-emu-keys

- Build log: g7250-fw-m3 .work/logs/rgate-lit-img7b0495ca.log.
- BUILD.txt: emu_keys_build true, build_prf3 mode1, revision 7b0495ca8c, repro yes.
- `shasum -a 256 -c EMU-SHA256SUMS` passes all 8 entries, and every hash appears in the log.
- The log has 17 "no test text" lines, one "out/ holds exactly what SHA256SUMS lists", and ends
  with "rgate: ended DONE code 0".
- Result: OK. The revision is the m3 head cleared here.

## Checks

- Token scan (r67/scan.py): no hits.
- RF_NOT_KEYED, the fault state, t_reset_wait and the unkey run are the product's own. No pin,
  chip register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The 7b0495ca emu-keys image is OK. The cleared m3 head is now 7b0495ca.
Review 94 N1 stays open for the next 0139 touch.
