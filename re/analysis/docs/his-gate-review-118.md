# HIS gate review 118: tb/v1.1 502b731e..7cf75fbe

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Range

The range starts at the cleared head tb 502b731e (review 117), so there is no gap. It is one commit
with no merge, by on8st, and the start is an ancestor of the end. On origin, tb/v1.1 = 7cf75fbe.

### tb 7cf75fbe (3 files, +23 -3)

Three rows get catalogue timeouts in emulated time. Before, they ended at the runner's default 30 s
(emu ek32 on 5a33f2a7-emu-keys).

| Row | Timeout (s) | Why |
|---|---|---|
| T-A1-29 | 240 | A RESTART and a FACTORY_RESET while keyed, each reached again in up to 40 s, plus 17 s after the factory reset (0069) |
| T-A3-76 | 300 | 1000 retunes at about 2 ms unkeyed and 100 ms keyed, about 102 s, plus the TX path and rf.log |
| T-A3-79 | 240 | Two DAC-failure cases, each ended by a RESTART reached in up to 40 s |

- 40 s is tb's existing wait_reachable budget (review 111). 17 s is the product's decision 0069.
- The 2 ms and 100 ms in T-A3-76 are tb's own estimate of its body's waits per retune. Its
  t_rf_off and t_settle are the simulated P-RF-3 and P-RF-2 values, not stock timings.
- New unit test_catalogue_timeouts.Ek32Timeouts checks that each timeout covers its body.
  openg7250 reports 1350 units OK.

## Checks

- Token scan (r67/scan.py): one hit, the word "DAC" in the T-A3-79 comment. That is the row's own
  spec name for the case ("DAC-failure", already in the catalogue), with no pin or register.
- No pin, register, stock sequence, timing or value, EEPROM calibration or crystal value appears.

## Verdict

CLEARED, no findings. The cleared head is now tb 7cf75fbe. No findings are open.
