# HIS gate review 66: clean-room check (fw/v2-m1, fw/v2-m3, fw/v2-m4, spec/draft, ctl/review-psen2-range)

- Date: 2026-12-12. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 40d38eb1.
- Ranges asked:
  - fw/v2-m1 13139e15..54216138;
  - fw/v2-m3 0fb055e5..31498150;
  - fw/v2-m4 06ed3d1b..151cae17;
  - spec/draft 7182a8db..6924ce9c;
  - ctl/review-psen2-range 533d8abf..eca1d1f6.
- Each range was checked from its last cleared head. The diffs are in
  `.work/clean-room/r66/`.

## Scope and gaps

| Branch | Cleared head | Gap | Checked |
|---|---|---|---|
| fw/v2-m1 | 13139e15 (review 62) | none | 130bbc2a, 44bd977a, 5cf10ce1, cb570763, 54216138 |
| fw/v2-m3 | 7b9b77bd (review 62) | 0ed25e4a, 7b9e02ac, 870317ee | 7b9b77bd..31498150: those three, then 0fb055e5, 6072c7f3, 31498150 |
| fw/v2-m4 | 06ed3d1b (review 64) | none | ba4165fa, 151cae17 |
| spec/draft | 6c5f83f1 (review 62) | c9971298 (0137 proposed) | 6c5f83f1..6924ce9c: c9971298, 7182a8db, 6924ce9c |
| ctl/review-psen2-range | none before. 533d8abf is on ctl/main and is the branch's merge base with it | none in the branch | 182681ce, eca1d1f6 |

## fw/v2-m4: the CH394 destination cache

- **ba4165fa.** A deferred datagram writes Sn_DIPR and Sn_DPORT only when its destination
  changes, and reads Sn_TX_FSR once.
  - The register names and offsets (0x0C, 0x10, 0x20 in the test model) are the W5500-type
    map (HIS 40, CH394DS1).
  - The single read of Sn_TX_FSR is argued from the product's own send order. That a burst
    read takes the MSB before the LSB is the datasheet's big-endian layout. It is not a
    stock fact.
- **151cae17.** The cache's assumption is written down as fw-m2's H1: the chip never writes
  Sn_DIPR or Sn_DPORT itself in UDP mode. The comment says it is not proven, that HIS 40 is
  silent on it, and that it is open as a HIS 90 row (HIS-21, review 65, now in his/next
  40d38eb1). A layout guard keeps the two registers to `write_dest`. The cache is cleared at
  every socket open, close and soft reset, and after a failed write.

This is the right handling of an open HIS point. **Passes.**

## fw/v2-m3

- **0ed25e4a, 7b9e02ac.** The forward-power row's samples carry L and the class; the window
  starts at the key. fw-m2's review points. These are product logic.
- **870317ee, 0fb055e5.** Every row of Table A3-2 that the set and the build give. The
  starting values are 11.73–15.87 V (13.8 V ±15 %) and 23 A, both cited [G7250-MAN], the
  public user manual, already in spec Table A3-2. The under-voltage UNKEY value is HIS-12's
  and pending: it is 0 here, so the radio does not unkey on under-voltage until P-PWR-2
  gives the value. Nothing is taken from stock firmware.
- **6072c7f3.** 0137: P-SEN-2's plausible raw range, judged against the stored values. Spec
  rule.
- **31498150.** The PA temperature on P-SEN-4's first-order low-pass. The time constant is a
  board value; the emu-keys build has a simulated 5 s, and release builds have none. The
  filter is the product's own design.

## fw/v2-m1

These are B7–B11 host test rows and fw-m2's points. The values (13.8 V, 10.499 V, test
temperatures) are test inputs. HIS-08 is cited only as "the reference model's".

## spec/draft and ctl

- **c9971298, 7182a8db (0137).** P-SEN-2 gains a plausible raw-word range per sensor (low
  below high, else 48). Table A3-2's plausibility row judges missing, out of range and
  stuck against it. These are spec rules; no value is given.
- **6924ce9c, and ctl 182681ce and eca1d1f6.** Measurement protocol 3 and `g7250ctl measure
  sen2-file`: the operator enters `raw_low` and `raw_high` per sensor, "a board fact from the
  circuit and the ADC (HIS-11)"; check 3-c tests them against the raw words logged. The ctl
  test values (0..4095 and others) are test inputs, not board values.

**Remark R1 (no change required).** Protocol 3 and ctl say the ranges come "from the HIS
(HIS-11)". At 40d38eb1 the HIS gives no such range: HIS 90 keeps HIS-11's values out on
purpose, because stock calibration and limits are not hardware facts. So until a HIS change
gives the ranges, the sensor file has no source. The ranges must come through the gate,
for example from the sensor circuit or a measurement on the radio. They must never come
from limits or checks found in the stock image. Check 3-c, which compares them with
measured raw words, helps here. If ctl or the operator would like the wording sharper, a
later edit could say "from a HIS change that gives them (none yet)".

## Verdict

**CLEARED.** All five ranges are cleared, with the gaps included, and there are no
findings. Nothing in them goes beyond his/next 40d38eb1 or comes from stock firmware.
FACTS are not touched. Remark R1 needs no change.
