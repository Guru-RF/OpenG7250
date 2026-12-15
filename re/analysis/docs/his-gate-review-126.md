# HIS gate review 126: tb/v1.1 4d66d3ab..ffde7ca1

Date: 2026-12-15. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head tb 4d66d3ab (review 123), so there is no gap. It is one commit
with no merge, by on8st, and the start is an ancestor of the end. On origin, tb/v1.1 = ffde7ca1.
The commit touches 10 files, +172 -32.

### tb ffde7ca1 (the ek35 bench points)

- **rf_off_guard_us (t_reset_rf.py).** On a guard-time build (P-RF-3 mode 1, emu-keys), rf.log's
  key 0 is RF gone, which comes t_rf_off after RF off (A3.9a item 1). The timing rows T-B10-16,
  T-B10-40 and T-A3-13 therefore judge RF off as key 0 less t_rf_off. The value is 0 on the
  reference model and on other builds.
  - t_rf_off comes from the existing t_m3_rfpath.t_rf_off_us: the model's value, else params,
    else 30 ms. That is tb's simulated value for P-RF-3, which is pending, not a stock timing.
- **T-A3-13.** Keyed-at-injection is now taken from rf.log only. With no key event before the
  sample, the case is a part.
- **T-A3-68.** Where P-SEN-4 filters (filter_tau_s > 0, tau from tb's simulated set; review 120),
  the one-sample keyed case is a part. Otherwise it runs as before.
- **T-A3-72.** Keyed checks are added at each key (TX_STATE bit 0). Drive 255 is a protocol byte
  value.
- **CW element rows (t_cw.py).** NO_ELEMENTS and no_element_output make a row a skip or part where
  the FPGA bus gate is closed, read as record streams bit 0 clear (0042). These are product and
  emulator-interface terms.
- **T-A3-51.** The last High Priority packet keeps the key bits. The row then holds 0.9 s of radio
  time, more than KEYED_TIMEOUT (500 ms, the product's own).
- openg7250 reports 1394 units OK.

## Checks

- Token scan (r67/scan.py): no hits.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The cleared head is now tb ffde7ca1. No findings are open.
