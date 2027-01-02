# HIS gate review 633: re/emu b54aa164..57a35e82 (local, read-only)

Range: one commit on emu/timfix, local, reviewed from the last cleared
emu head b54aa164 (reviews 615 and 620). D2 ran on it. I found it myself
when checking D2's base; it had not been sent for review.

Verdict: **CLEARED, no findings.**

## What changed

G7250_PC_HOOKS reports EXTI PR1 bit 13 (`exti13_pending`) beside
bit 10. pc_hooks_check.py (m1_smoke [2zz4]) accepts 0 or 1 for it, and
PRODUCT-RUNNER.md names it. The hook already read PR1; only the
record's bit 13 is added. It is diagnostics only, off by default, and
never in a counted run.

## Checks made here

- Range: ancestor ok, 0 merges, author and committer on8st, 0 stock
  words, no removed asserts. The hits (EXTI, PE10, PC13, CH394) are
  emulator-side names and cleared HIS pins (HIS 80 and HIS 40). They
  stay in re/emu.
- The added field is `(pr >> 13) & 1` of the same PR1 read as bit 10.
  No model behaviour changes.
- The self-check's acceptance widens only by the new field's 0 or 1.
  Nothing else is loosened.

## Notes (no finding)

N1. emu's next diagnostic commit on 57a35e82 (PC and LR at every IMR1
write, the whole PR1 per entry, the int_n values, G7250_TRACE_CAP) comes
to me before D2's rerun counts as evidence for the storm-guard fix. So
does every emu commit under a run whose result the gate relies on
(N3 of 620).

Cleared emu head: 57a35e82 (local; 620 F1 still open on hw.pcgap).
