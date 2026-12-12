# HIS gate review 62: clean-room check (fw/v2-m3, fw/v2-m1, spec/draft)

- Date: 2026-12-12. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 447ddb9e.
- Ranges asked:
  - fw/v2-m3 e0042a37..7b9b77bd;
  - fw/v2-m1 7be5e861..13139e15;
  - spec/draft ef5962e4..6c5f83f1.
- Each range was checked from its last cleared head. The diffs are in
  `.work/clean-room/r62/`.

## Scope and gaps

| Branch | Cleared head | Gap | Checked |
|---|---|---|---|
| fw/v2-m3 | 7ffe8cfb (review 61) | c67f26b9 (fw-m2's review of fe0f7455: under the measurement flag, a band without a map keys at the flag's cap of at most 25) | 7ffe8cfb..7b9b77bd: c67f26b9, e0042a37, f683beb9, 7b9b77bd |
| fw/v2-m1 | 7be5e861 (review 54) | none | b6f16a78, bb81dfba, b4db9ba5, 13139e15 |
| spec/draft | ef5962e4 (review 60) | none | 499cbf99, d4002d71, 6c5f83f1 |

## fw/v2-m3

- **e0042a37: the sliding 100 ms forward-power window (A3.4c).** The PEP estimate comes from
  the digital crest factor of the DUC samples, and the coupler readings are averaged per
  millisecond.
  - The detector kind and P-TIM-1 are unit values. Their only basis is HIS-11 and HIS-18,
    which are pending (HIS 90: stock timing and calibration are not hardware facts).
  - P-TIM-1 is tb's simulated 10 ns.
  - The window lives in DTCM. The linker files change only in a comment (DTCM at
    0x20000000, RM0468; HIS 15).
- **f683beb9: Table A3-2's forward-power row.** It is built from the stored set's P-SEN-1
  detector byte (0, 1 or 2) and the build's P-PWR-2 and P-PWR-3. A release build holds no
  board value, so it has no row. These are spec encodings and test values.
- **7b9b77bd: per-sample power before the FIFO lock.** The power of each sample is computed
  when a DUC packet arrives, outside the FIFO's lock. This is product timing.
- **c67f26b9: the measurement-flag cap.** This is a spec rule.

None of these names a pin, register value or stock behaviour, and FACTS are not touched.

## fw/v2-m1

- **b6f16a78: the socket budget test (B2.3).** 8 CH394 sockets: 7 for P2 and 1 for 7251. The
  socket count is part of the spec's B2.3 and of the CH394's public datasheet (W5500-type
  map, HIS 40).
- **bb81dfba, 13139e15: TrialState.** A trial's confirmation and its 60 s limit as one state.
  This is the product's update logic.
- **b4db9ba5: the netcfg log line formatter.** Product logic.

## spec/draft

- **499cbf99: planned pauses.** Table M-6 `rx_late` and T-B11-18: the skips of a planned
  pause count in neither counter. The text cites HIS 80 F4-Q6 as before. It is a spec
  reading.
- **d4002d71: the run table.** The evidence run on c0672dec is described in bench terms.
  Byte 23 follows H3, which review 36 cleared.
- **6c5f83f1: the forward-power REDUCE reading.** Editorial.

## Verdict

**CLEARED.** All three ranges are cleared, with the gap included, and there are no
findings. Nothing in them goes beyond his/next 447ddb9e or comes from stock firmware.
