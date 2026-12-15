# HIS gate review 129: spec/draft c8e72a5e..eaf03572

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head spec/draft c8e72a5e (review 125), so there is no gap. It is
one commit with no merge, by on8st, and the start is an ancestor of the end. On origin,
spec/draft = eaf03572.

### spec eaf03572 (network-interface.md A3.9a item 6, CHANGELOG, traceability-auto; editorial)

A3.9a item 6 now says what "the samples fed to the DUC" (0022 §88 item 1) means:

- Where the drive acts by scaling the samples, they are the samples after that scaling.
- Where the drive acts by DAC channel 1 alone, they are the samples as received (0086; B10.8).
- The drive level never makes a sample zero. A non-zero sample at drive 0 commands RF, as P-PWR-1
  does not show that drive 0 gives no RF (HIS-12).

traceability-auto counts the new 0086 reference: A3 joins its sections, 2 -> 3.

## Traceability

- "DAC channel 1" was already in the spec at c8e72a5e: B10.8 says the drive acts by DAC channel 1,
  by sample scaling, or both. P-PWR-1 names "DAC channel 1, [HIS] HIS 85".
- HIS-12 and P-PWR-1 (pending hardware) were already cited in A1, A3 and B10.8.
- The text adds no new hardware fact. It reads existing decisions 0022 §88 item 1 and 0086 together.

## Safety (0023, 0025)

The reading is the conservative one. It never lets the drive level count as "no RF commanded", so
the A3.9a item 6 check (RF while not keyed) applies at drive 0 too. It does not assume that drive 0
gives no RF, which the HIS does not show. The change only tightens.

## Checks

- Token scan (r67/scan.py): the hits are "DAC channel 1" and "HIS-12", both already in the spec, as
  above.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The cleared head is now spec/draft eaf03572. No findings are open.
