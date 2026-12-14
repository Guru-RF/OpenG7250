# HIS gate review 113: tb/v1.1 db0939bc..34d08794, emu/bench 99c7e81c..09340a16

Date: 2026-12-14. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Ranges

Both ranges start at their cleared heads, so there is no gap: tb db0939bc and emu/bench 99c7e81c
(both review 111). Neither range has a merge, and each start is an ancestor of its end. All commits
are by on8st. On origin, tb/v1.1 = 34d08794 and emu/bench = 09340a16.

### emu/bench 8baed181 and 09340a16 (re/emu only, 5 files, +88 -28), pre-checked 2026-12-14

- 8baed181: the bench agent reads a model's fields for model.state with the emulation paused. This
  fixes T-EMU-61's "Collection was modified" race on SPI6's FIFOs. It is agent mechanics.
- 09340a16: while SIPR is 0.0.0.0, radio.ip keeps the last address the radio held. radio.former
  and its entry marked current false record the give-up. This is bridge and endpoint behaviour.
- The token scan's only hit is an SPI6 comment in the bench agent, inside re/emu. Both commits are
  emulator behaviour and stay out of the HIS.

### tb 34d08794 (2 files, +95 -5)

- T-A1-103's raw_after_set asks GET_SENSORS_RAW until each judged kind's read time is later than
  the uptime of the first reply after the sensor.set. It waits at most READ_AFTER_S, 2 s of radio
  time, which is a tb budget.
- A kind not read again in that time is a part (not_read, no pass).
- sensors_raw also returns the reply's uptime and the read times, as Table M-1 gives them. P-SEN-2's
  read rates stay pending in the spec.
- The raw words 0x654 (31 degC) and 0x76c (45 degC) appear in the commit text and the unit tests.
  They come from tb's simulated calibration set (encodings.sim_raw, emu_calibrate, P-SEN-6 law),
  not from a radio's EEPROM or from stock. This keeps D2: EEPROM calibration stays on the RE side.
- openg7250 reports 1344 units OK.

## Checks

- No pin, register, stock sequence, timing or value, real calibration or crystal value reaches tb.

## Verdict

CLEARED, no findings. The cleared heads are now tb 34d08794 and emu/bench 09340a16. No findings are
open.
