# HIS gate review 102: tb/v1.1 e90d6088..fe05e096

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The cleared tb head is e90d6088 (review 101), so there is no gap. The range is one commit, fe05e096,
with no merge, in 2 files (+69 -2). e90d6088 is an ancestor of fe05e096. On origin,
tb/v1.1 = fe05e096.

- AddrTiming (T-A1-35, T-A1-30) now keeps reading sock.log until the write of another address
  comes (wait_addr_write). It stops at ADDR_WAIT_S at the latest: 2.5 s of radio time from
  hw.observe after the drop. That is t_reset_wait (2 s, A1.9) plus 0.5 s for the write. A cap of
  WALL_CAP_X times that in host time guards against a clock that stands still.
- Basis: ek26, the product image on the emulator. The address was written 6 ms after the bench
  had stopped sock.log.

## Checks

- Token scan (r67/scan.py): one hit, "bias 0" in the ek26 times. This is a cleared HIS 85 term,
  with no channel value.
- sock.log, hw.observe and the source_ip register name are cleared bench-interface names.
  t_reset_wait is the product's own parameter.
- No pin, chip register, stock sequence, timing or value, EEPROM calibration or crystal value
  appears.

## Verdict

CLEARED, no findings. The cleared tb head is now fe05e096. Review 94 N1 stays open for the next
0139 touch.
