# HIS gate review 108: fw/v2-m3 40dc3769..50216ddf

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared m3 head is 40dc3769 (review 107), so there is no gap. The range is one commit, 50216ddf,
with no merge, in 2 files (+4 -2). 40dc3769 is an ancestor of 50216ddf. On origin,
fw/v2-m3 = 50216ddf.

- Doc comments only (fw-m2's C2). The docs of TlmClock::due and push_telemetry now say that
  "transmitting" runs from the key to the unkey, with the relay settle and the key sequence
  included (0140 point 3). They no longer say keyed (TX_STATE bit 0).

## Checks

- Token scan (r67/scan.py): "register" in the product's fast-register and SENSOR_VALID terms only.
- No pin, chip register, stock sequence, timing or value, EEPROM calibration or crystal value
  appears.

## Verdict

CLEARED, no findings. The cleared m3 head is now 50216ddf. Review 94 N1 stays open for the next
0139 touch.
