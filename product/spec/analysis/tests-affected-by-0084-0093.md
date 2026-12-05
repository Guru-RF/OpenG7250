# Tests that change once 0084–0093 are accepted

> **Update 2026-12-05:** ON8ST accepted every proposed decision 0084–0115 as the answer sheet
> recommends (spec/draft bc0335a; (a) throughout, except 0094 (b), 0113 (c), 0114 (b), 0115 (a)),
> and the 14 emulator tests are numbered (T-A3-E01..E09 → T-A3-69..77, T-B10-E01..E05 →
> T-B10-49..53). Where this file calls those decisions or tests "proposed", they are now accepted
> and in force; the proposed Annex P encodings are in Table P-1.

- Status: analysis, 2026-11-30. Changes nothing normative. For each proposed decision on
  transmit and safety (0084–0093), the tests of Annex X3 that change when it is accepted (default
  option), and the new tests it names. Tests that only touch the subject but keep their wording
  are listed as "unchanged" where a reader could expect a change.
- Scope: the T-B10 rows, the T-A3 rows, and the A1, B4, B8 and B9 rows they lean on; the Annex P
  "Tests" paragraph (the radio keying tests). There is no B10 radio drill; the drills are F1
  (P-SYS-5) and F3 (P-SYS-10), and only F3 item 5 is touched (0092).
- Source: the spec at `spec/draft` 8da4764; decisions 0084–0093 as proposed.

## Summary

| Decision | Tests that change | New tests | Unchanged, checked |
|---|---|---|---|
| 0084 band at 0 W | T-A1-28, T-A1-87, T-A3-16, T-B10-12, T-B8-16 | 1 | T-A3-09 |
| 0085 drive cap before RF | T-A3-02 (forward-power row) | 1 | T-A3-32 to T-A3-41, T-B10-06 |
| 0086 one drive path | — | 1 | T-B10-43 to T-B10-46 |
| 0087 AM at 50 MHz | T-A1-28 (once P-PWR-2 is set) | — | — |
| 0088 the arm opens nothing | T-A3-61, T-A3-21, T-B10-13 | — | T-A1-68, T-B5-22 |
| 0089 no separate self-test | T-A3-05 | 1 | T-A1-85, T-A1-68 |
| 0090 sensor plausibility | T-A3-02 (sensor row) | 1 | T-B9-06 |
| 0091 under-voltage unkeyed | T-B8-14, T-B8-12 | — | T-B8-13 |
| 0092 closing M3 | — (process; names T-A3-60 and drill F3 item 5 as evidence) | — | T-B4-18, T-B10-01 |
| 0093 P-SYS-1 gate | Annex P "Tests" (one sentence) | — | — |

## Per decision

### 0084 — A band at 0 W is closed

- **T-A1-28**: "a band limit of 50 W there gets 49 and one of 0 gets 0" stays; add: with the
  50 MHz limit at 0, a PTT edge with DUC0 at 50.1 MHz does not key and `TX_STATE` bit 3 is set.
- **T-A1-87**: "TX is closed on every band" is checked today only through `GET_CONFIG` (0 W);
  add one keying check (a PTT edge on 14 MHz while C-3 is lost does not key; T/R and SEND
  unchanged).
- **T-A3-16**: the list "with DUC0 outside the ranges" gains "or in a band whose limit in force is
  0 W".
- **T-B10-12**: "outside the transmit ranges" gains "or in a band at 0 W".
- **T-B8-16**: `ATU_TUNE` "with DUC0 outside the ranges" gains "or in a band at 0 W"
  (`NOT_KEYABLE`).
- New (0084): a retune into a band at 0 W while keyed unkeys with reason 4 and `LIMIT_TX_FREQ`.
- T-A3-09 unchanged: it already covers the unkey on a range exit; the new test covers the 0 W case.

### 0085 — Drive capped at the key

- **T-A3-02**, forward-power row: the action is measured from the injected sample; under 0085 a
  key at a drive above the cap never produces that sample in the first window. The row gains: "the
  first 100 ms window after a key stays within *L* plus the P-PWR-3 margin".
- New (0085): *L* = 5 W, drive 255: no window above 5 W plus the margin, from the first.
- T-A3-32 to T-A3-41 and T-B10-06 unchanged: they test the closed loop at full drive, which stays
  as the backstop; with the cap, their "full drive" is capped first, and their expected values are
  bounds that still hold.

### 0086 — One drive path

- New (0086): CWX at drive 128 and at 255 gives the two powers that P-PWR-1 maps those drives to.
- T-B10-43 to T-B10-46 unchanged: they test timing only.

### 0087 — AM at 50 MHz

- **T-A1-28**: once P-PWR-2 is set, the 50 MHz entry's AM field reads min(25 W, P50 / 4) (225 for
  P50 = 90 W). Until then the test stays as it is (0 in both fields).

### 0088 — The arm opens nothing

- **T-A3-61**: the clause "armed with the TX path open, no fault" is replaced by: "armed and
  unkeyed, a forced pin gives `TX_PATH_NOT_BLOCKED` as when unarmed; keyed (and in the CW hang
  delay), no fault". Under option (b) only the bias rows (DAC channels 2, 7, 8, PB14) are exempt
  while armed.
- **T-A3-21**: the key order gains its first steps: bias and chain A before the T/R relay; at the
  unkey they return after RF is gone.
- **T-B10-13**: "SEND is asserted only while armed and keyed" stays; add "and the bias and chain A
  outputs leave their safe levels only while keyed".
- T-A1-68 and T-B5-22 unchanged: they force pins while unarmed.

### 0089 — No separate start-up self-test

- **T-A3-05**: "detected again at start-up" names the check: the first TX path check (16) or the
  first sensor read (9).
- New (0089): a sensor model missing at start gives code 9 at start-up, class 2, RX goes on.
- T-A1-85 unchanged: flash work that fails still raises 19 (0089 point 3 as amended).
- T-A1-68 unchanged: its injected class 2 fault is 16.
- No test raises code 18 (reserved).

### 0090 — Sensor plausibility

- **T-A3-02**, sensor-plausibility row: split into the three cases: missing and out of range at
  every read once `tx` bit 4 = 1 (also unarmed), stuck only while RF is commanded (forward,
  reflected) or over the P-SEN-2 time (temperature, supply).
- New (0090): `tx` bit 4 = 1, unarmed, a temperature sensor out of range gives
  `SENSOR_IMPLAUSIBLE`; with `tx` bit 4 = 0 it gives none.
- T-B9-06 unchanged (absent sensors are flagged in the record, not judged).

### 0091 — Under-voltage while unkeyed

- **T-B8-14**: add: while unkeyed, a supply below the lower value sets `LIMIT_INHIBIT` bit 5; an arm
  is rejected with `INHIBITED`; it lifts after 2 s inside the range.
- **T-B8-12**: add the under-voltage case to "with an inhibit active while armed" (state 2).
- T-B8-13 unchanged (over-voltage already holds while unkeyed).

### 0092 — Closing M3

- No test text changes. T-A3-60 (counters over a `RESTART` and a watchdog reset), drill F3 item 5
  (the bus fault) and the A3.6 20 µs scope check become named evidence.
- T-B4-18 and T-B10-01 unchanged: they test the record bits, not when a build may report them.

### 0093 — P-SYS-1 gates the first key

- **Annex P "Tests"**: "a test that keys the transmitter ... runs only once the parameters it uses
  are set" gains "and once P-SYS-1 is shown or a mitigation decided (0093)".

## Note on 0089

Writing this list showed that 0089 point 3 left out the existing use of code 19 for flash work that
fails (B2.3, 0065, T-A1-85). 0089 is amended to keep it (2026-11-30, before acceptance).
