# HIS gate review 69: clean-room check (fw/v2-m3, tb/v1.1), decision 0138

- Date: 2026-12-13. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 40d38eb1.
- Ranges asked:
  - fw/v2-m3 1878dd3d..736638d5;
  - tb/v1.1 12a44275..12842f5d.
- Both start at their last cleared heads (review 68), so there are no gaps. The diffs are in
  `.work/clean-room/r69/`.

## Scope

| Branch | Cleared head | Gap | Checked |
|---|---|---|---|
| fw/v2-m3 | 1878dd3d (review 68) | none | 736638d5 |
| tb/v1.1 | 12a44275 (review 68) | none | 0b0c3e42, 54f7ba6a, 12842f5d |

## fw/v2-m3

- **736638d5.** keypath applies 0138 (a). The T2 in force becomes the lower of T2 and T3; the
  T1 in force becomes the lower of T1 and that T2. T4 is unchanged and nothing is stored.
  This is two `min` operations: a spec rule.
- The test values (50, 60, 70 and 80 °C; a 5 °C hysteresis; 40 W) are test inputs. They are
  not board values.

## tb/v1.1

- **0b0c3e42.** Syncs spec/draft 38640c0a into tb. That spec range was cleared in review 68.
- **54f7ba6a.** The reference model applies 0138 (a). The T1 and T2 rows are judged before the
  T3 trip.
- **12842f5d.** T-A3-03 gains a case with T3 between T1 and T2:
  - WARN, REDUCE and the unkey come in order, and no row is skipped;
  - writing 0 restores T1 and T2.
- T1 50 °C and T2 60 °C are labelled as the model's simulated values. LIMIT_STATUS 0x0220 and
  limit id 3 come from spec Tables B8-2 and B8-3.

None of this touches hardware, and nothing comes from stock firmware.

## Verdict

**CLEARED.** There are no findings. Nothing goes beyond his/next 40d38eb1, and the key FACTS
are not touched.
