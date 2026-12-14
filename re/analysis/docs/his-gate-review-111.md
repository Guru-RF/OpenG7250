# HIS gate review 111: tb/v1.1 654d87e8..db0939bc, emu/bench 85e97f47..99c7e81c

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Ranges

Both ranges start at their cleared heads, so there is no gap: tb 654d87e8 and emu/bench 85e97f47
(both review 109). Each range is one commit with no merge, and each start is an ancestor of its
end. On origin, tb/v1.1 = db0939bc and emu/bench = 99c7e81c.

### emu/bench 99c7e81c (re/emu only, 12 files, +195 -17), pre-checked 2026-12-14

- The CH394 model reports the source address when the last byte of SIPR is written, 0.0.0.0
  included. A SUBR write is reported only while SIPR is not 0.0.0.0.
- On 0.0.0.0 the bridge sets radio.ip 0.0.0.0 and makes the address the radio held radio.former.
  That address's radio.formers entry is no longer current.
- BUILD.txt "build_prf3: none" is accepted and given as emulator.build_prf3 "none".
- A row whose setup fails frees its ports, fixture server, agent and emulator at once.
- New check setup_fail_check.py is step [2zx] of m1_smoke. Smoke p22: ALL PASS, 91 ok.
- SIPR and SUBR are named only in the model, its doc and the runner, all on the RE side. This is
  emulator behaviour, kept in re/emu and out of the HIS.
- openg7250 notes that this change voided the 5a33f2a7 count; emu's fix follows. That concerns the
  count, not the gate.

### tb db0939bc (4 files, +130 -17)

- New no_prf3_build(ctx) and rf_held_part(ctx) in t_reset_rf.py. When a build states
  build_prf3 "none" and has no build.prf3 fixture, T-A1-36, -41, -49 and -51 end the row at once
  with a part. T-A1-37 does the same before its set, UPDATE_BEGIN and the 610 s.
- T-A1-51 still judges the repeat after the 0 reply.
- Catalogue timeouts in emulated time:

  | Row | Timeout (s) |
  |---|---|
  | T-A1-36 | 900 |
  | T-A1-41 | 300 |
  | T-A1-49 | 300 |
  | T-A1-51 | 300 |
  | T-A1-37 | 900 |
  | T-A3-15 | 180 |

- The T-A3-15 comment names two figures, neither a stock value:
  - 10 s is the A3.5 hold-off (HOLD_OFF_S in t_a3_emu.py).
  - 40 s is the wait_reachable budget that t_a3_emu.py already used at 654d87e8.
- New unit tests in test_reset_rf.py. openg7250 reports 1340 units OK.
- The tb text uses only spec and bench-interface terms: P-RF-3, its modes, P_rf_off, status 59,
  A1.9, and emulator.build_prf3 and model.build_prf3.

## Checks

- Token scan (r67/scan.py): no hits in tb. In emu, the only hits are inside re/emu.
- No pin, chip register in tb, stock sequence, timing or value, EEPROM calibration or crystal value
  appears.

## Verdict

CLEARED, no findings. The cleared heads are now tb db0939bc and emu/bench 99c7e81c. Review 94 N1
stays open for the next 0139 touch.
