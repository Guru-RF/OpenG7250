# HIS gate review 94: tb/v1.1 8743ad3a..8ba0d7a9, fw/v2-m3 4eda4238..444bdd92, spec/draft 2ea763d3..f510a8d3

Date: 2026-12-13. Reviewer: openg7250-gate (RE side). Cleared HIS base: his/next 40d38eb1.

## Ranges

All three ranges start at the cleared heads (tb 8743ad3a, review 93; m3 4eda4238, review 91; spec
2ea763d3, review 81), so there is no gap. Each range is one commit with no merge, and each start is
an ancestor of its end. On origin: tb/v1.1 = 8ba0d7a9, fw/v2-m3 = 444bdd92, spec/draft = f510a8d3.

### tb 8ba0d7a9 (4 files, +117 -27)

- T-A1-30 and T-A1-35 (AddrTiming) now treat the moment the bias reaches 0 as RF gone, and no
  longer add t_rf_off to it. ORDER_US is 5 ms in the image's favour, besides TOL_US.
- T-A3-73 takes the UNKEY as the bias at 0 less t_rf_off on a guard-time build. The 150 W reading
  is dropped at the TX_STATE push that shows the image's own unkey.
- The basis is the unkey order in A3.9a item 1 (RF off, RF gone, SEND released, then T/R, the bias
  and chain A). That order is the product's own. The ek23 times (the bias at 0 2.1 ms after RF
  gone; the UNKEY 200 ms after the REDUCE; the bias at 0 at 232.1 ms) are the product image's
  timings on the emulator. They are not stock behaviour.
- The values come from three cleared or product sources:
  - The PA DAC bias channels 2, 7, 8 and chain A are cleared HIS 85.
  - The drive DAC channel 1 (DRIVE_CH) was already in tb and cleared earlier.
  - TX_STATE bit 0 (keyed) and bit 2 (REDUCE) are the product's Table A3-2. t_rf_off 30 ms and
    t_blank 10 ms are tb's or fw's emu-keys simulated values, not board values.

### fw-m3 444bdd92 (4 files, +44 -9)

- p2.rs status_due_us now gives the status packet's due time with an owner whether keyed or not,
  and status_keyed tests was_keyed itself. net.rs changes only a comment.
- The forbidden.rs pins follow the change. The new telemetry.rs test checks the 50 ms gap against
  T-B9-01. The ek23 figures (51.013 ms against 51.002 ms) are the product image's own on the
  emulator.
- All of it is the product's scheduling. No pin, chip register or stock behaviour appears.

### spec f510a8d3 (5 files, +119 -4)

- Decision 0139 is accepted. B9.4 gains the tolerance on the High Priority status period. T-B9-01
  is judged against it. The changelog, the checklist and the traceability row follow.
- The hardware it rests on is already cleared:
  - The CH394 SPI (HIS 40).
  - The 0.7 ms per 1444-byte transfer at the clock that works (0054, "High Priority bursts").
  - P-NET-1, with about 17 MHz seen in use, MEDIUM (HIS 40).
- "ADC overload" is the [P2] status input bit, a protocol term.

## Checks

- Token scan (r67/scan.py):
  - tb: bias and channel hits only. These are HIS 85 terms and the product's TX_STATE bits.
  - m3: no hits.
  - spec: CH394, SPI, 17 MHz and ADC overload, all covered above.
- No EEPROM calibration, crystal value, stock sequence or stock register value appears. No
  emulator internals reach tb beyond the bench-interface names already cleared (hw.trace,
  sock.log, sensor.set, the TX_STATE push).

## Findings

- N1 (nit, no change required): 0139 alternative (d) says "at the 17 MHz SPI clock". HIS 40 gives
  it as about 17 MHz seen in use, MEDIUM, and the rest of 0139 and B9.4 say "the clock that works
  (P-NET-1)". If 0139 is touched again, "about 17 MHz, P-NET-1" keeps the tag's sense. B9.4's
  normative text is not affected.

## Verdict

CLEARED, N1 nit only. The cleared heads are now tb 8ba0d7a9, m3 444bdd92 and spec f510a8d3. The
444bdd92 emu-keys image follows from openg7250 and will be recorded in the next review.
