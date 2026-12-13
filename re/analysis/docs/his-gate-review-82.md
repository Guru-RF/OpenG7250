# HIS gate review 82: tb/v1.1 832a1670..d18fde5b

Date: 2026-12-13. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared tb head is 832a1670 (review 81), so the requested range has no gap. It holds 4 commits,
no merges, and 6 files under testbench/ only. On origin, tb/v1.1 = d18fde5b.

- b5d33a3b T-A1-37: writes tb's simulated set through tx_path before the update's write session.
- 95cdee1e T-A1-50: a DHCP borrow on A's repeat costs one new t = 0 (repeat_borrowed), then a part.
- cb8a99a9 T-B9-01: the keyed gaps are taken from the status packets net.log shows as sent
  (sends_between), not only the ones the host received.
- d18fde5b guard_time_build: on a build whose P-RF-3 is the guard time (mode 1) and with no
  build.prf3 fixture, the 59 and wait-for-RF-gone cases of T-A1-36, -41, -49 and -51 become parts.

## Checks

- Token scan (r67/scan.py) of the whole diff: no hits.
- P-RF-3 mode 1, t_rf_off 30 ms (d18fde5b):
  - This is tb's simulated set: encodings.py "P-RF-3": mode byte 1, t_rf_off 30 000 us, cleared.
  - fw-m3 says the emu-keys builds 736638d5 and 37c15733 carry it. Those builds are given that set.
  - The commit text calls it "the board P-RF-3". "Board" here names the class of the parameter
    (Annex P "board" values), not a measured fact, and the code says "the build's P-RF-3". No new
    hardware statement.
  - Whether a build is mode 1 is read from the endpoint or params (build_prf3). tb assumes nothing.
- T-A1-50 and T-B9-01: changes to the bench's timing logic only. They use radio time, net.log and
  status 33. There is no hardware content.
- No pins, chip registers, stock-firmware behaviour, EEPROM calibration or crystal values.

## Verdict

CLEARED, no findings. The cleared tb head is now d18fde5b.
