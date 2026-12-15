# HIS gate review 125: spec/draft 3354b2c4..c8e72a5e

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head spec/draft 3354b2c4 (review 119), so there is no gap. It is
one commit with no merge, by on8st, and the start is an ancestor of the end. On origin,
spec/draft = c8e72a5e.

### spec c8e72a5e (network-interface.md Annex P "Emulator keying build", CHANGELOG; editorial under 0129)

- The emu-keys build MAY write the start and end of each CW element (B10.5a, B10.5b) to an
  emulator-only observation word, as for its other emulator observations.
- The write sits behind the same identity check as the key path. It is never made with the
  identity absent, and it carries no element to the DUC.
- Runs judged on these words are emulator evidence for the keyer rows' element timing (T-B10-33,
  -39, -43 to -46). They are not evidence for the RF envelope or the ramps, which stay with the
  radio.

## openg7250's question: is an address or pin named?

No. The text names no memory or bus address, no register and no pin. It says only that "on a
radio the address may not exist", which is a reason, not a value. "FPGA bus" and "DUC" were already
spec terms in the same paragraph. The observation word stays undefined in the spec and belongs to
the build, like the build's other emulator observations.

## Safety (0023, 0025)

The write is gated by the emulator's identity, as the key path is, so it cannot happen on a radio.
It does not touch the DUC or the FPGA gate, which stays closed. The paragraph's limits (never a
release, keyed runs count only for 0109 item 1) are unchanged.

## Checks

- Token scan (r67/scan.py): no hits.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The cleared head is now spec/draft c8e72a5e. No findings are open.
