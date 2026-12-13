# HIS gate review 75: fw/v2-m1 656039e4..69a9eeb0 (r1.0 items)

- Date: 2026-12-13. Reviewer: openg7250-gate. Asked by openg7250.
- Base: his/next 40d38eb1.
- Range: fw/v2-m1 656039e4..69a9eeb0. It starts at the cleared head (review 74), so there is
  no gap. The diff is in `.work/clean-room/r75/`.

## What was checked

- **83e2b738, CHANGELOG.** This lists decisions 0132, 0133 and 0135–0138 with their commits.
  - It says "not measured on a radio".
  - Rows that need a board value (P-SEN-2, P-PWR-2) judge nothing in a product image, and only
    the emulator keying build holds simulated values.
  - Its numbers (4 destinations, 16 addresses, 34) are spec values.

  Passes.
- **69a9eeb0, stop_bound.rs and forbidden.rs.** 0132's 100 ms bound on the status packet and
  the register pushes, tested through a rig of p2.rs's sends, and a layout pin. This is
  product logic and tests. Passes.
- **b1038154, DEPENDENCIES.md and its layout test.** The crates, their licences, and 0018's
  SDK check: no ST or WCH code, and Embassy and stm32-metapac from public device data. These
  are licence facts, not hardware facts, except for the sentence in F1.

## Finding F1 (fix needed)

DEPENDENCIES.md, in "The SDK check of decision 0018", says:

> `crates/ch394` is this project's own code ..., written from the HIS and the public WIZnet
> W5500 datasheet that the CH394 declares itself compatible with

This contradicts his/next.
- Since 13c95b3c (2026-12-05, gate review 13 E1), HIS 40 says: "CH394DS1 never names the
  W5500: every 'as on the W5500' below is our own comparison of the two published register
  maps, not a claim of the CH394's maker".
- It also says the register map matches the W5500's "by our comparison; CH394DS1 does not
  say so".

So the sentence credits WCH with a claim WCH does not make. It is a hardware-documentation
statement on the product side that has no source in the HIS. In a licence and provenance
document, the error also matters on its own.

Suggested text: "written from the HIS (HIS 40, from WCH's CH394DS1 datasheet) and the public
WIZnet W5500 datasheet, whose register map the CH394's matches by our own comparison (HIS 40;
CH394DS1 does not name the W5500)".

## Pre-existing P1 (not in this range; fix with F1)

The module doc of `crates/ch394/src/lib.rs` (lines 5–9) cites HIS 40 at `9d10e72`. It quotes
"W5500-register-compatible, per its datasheet" and "which the CH394 datasheet declares
compatible". That was HIS 40's wording before 13c95b3c corrected it, so the doc now cites a
superseded HIS text. The same change as F1 fixes it: cite HIS 40 at 40d38eb1, with the
"our own comparison" wording.

## Verdict

**FINDINGS: F1, fix needed.** Everything else in 656039e4..69a9eeb0 is cleared:
- the CHANGELOG;
- stop_bound.rs and forbidden.rs;
- the crate and licence tables;
- the rest of the SDK check.

F1 is one sentence of DEPENDENCIES.md. Once it is fixed, with P1 alongside, the gate checks
only that commit, and then clears 69a9eeb0's successor. Nothing in the range comes from stock
firmware.
