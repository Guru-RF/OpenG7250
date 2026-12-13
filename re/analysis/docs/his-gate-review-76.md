# HIS gate review 76: the F1 fix and fw/v2-m1 to 0c5ea3ce

- Date: 2026-12-13. Reviewer: openg7250-gate. Asked by openg7250 before the push.
- Base: his/next 40d38eb1.
- Head: 0c5ea3ce, local in g7250-fw-m1-a3 and g7250-fw.
- I listed every commit beyond the cleared fw/v2-m1 head. That head is still 656039e4, because
  review 75 held 69a9eeb0 for F1. The list:
  - 69a9eeb0 and its parents. Review 75 cleared all of it except F1 and P1.
  - **fd774642**: on origin's fw/v2-m1 (d7e04be8), not in the ask. **Gap.**
  - **d7e04be8**: a merge of 69a9eeb0 into fd774642, on origin. **Gap.**
  - 11b101b6, 2aa0a6aa, 488afd4e and 0c5ea3ce, as asked.
- Merges were read with `git show --remerge-diff`. The diffs are in `.work/clean-room/r76/`.

## 11b101b6: review 75's F1 and P1

DEPENDENCIES.md, the ch394 module doc and the ch394 rows of ARCHITECTURE.md and README.md now
say: "registers as the W5500's, by our own comparison (HIS 40; CH394DS1 does not name the
W5500)".
- The module doc cites HIS 40 "from WCH's CH394DS1 V1.2; wording since 13c95b3c".
- The SPI facts it keeps are all HIS 40 VERIFIED (lines 20–21): mode 0, 8-bit, MSB first;
  CS# PG15, RST# PB5, INT# PC13.

**F1 and P1 are fixed.**

## The other commits

- **2aa0a6aa.** DEPENDENCIES.md and the vendor README now name the vendored embassy-stm32's
  four local changes (Apache-2.0 4(b)): no-backup-domain, supply-once, time-over-flash and
  late-interrupt. These describe the product's own patches, which were already cleared as
  code. "PWR_CR3 on the RM0468 parts" is the reference manual's name. The CHANGELOG cite is
  corrected.
- **488afd4e.** forbidden.rs pins all seven owner send sites of p2.rs and port 7250's two
  senders. The stop_bound rig gains the unasked record: no later part goes after a stop.
  This is product logic and tests.
- **fd774642 (gap).** spec e2eef642: a built-in P-SEN-2 lists only the build's sensor
  inventory, `telemetry::SENSORS`, and a const check fails the build otherwise.
  - The inventory is the five sensors already read: forward, reflected, PA temperature 0,
    supply voltage and PA current (HIS 85). It was previously inline, so this is a refactor
    with no new sensor.
  - The test values are inputs.
- **d7e04be8 and 0c5ea3ce.** Both remerge diffs are empty, so the merges are clean.

## Verdict

**CLEARED.** This includes the gap fd774642 and d7e04be8. Review 75's F1 and P1 are fixed, and
there are no new findings. Nothing goes beyond his/next 40d38eb1 or comes from stock
firmware. After the push of 0c5ea3ce, the cleared fw/v2-m1 head is 0c5ea3ce.
