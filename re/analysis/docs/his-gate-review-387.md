# HIS gate review 387: fw/v2-m4 ae240c9c..90edbd24

Verdict: **CLEARED**, no findings. 383 N1 is met in the code: the stop's and every reassert's order. One note (N1): the 20 µs margin check was not visible in the log.
Cleared fw/v2-m4 head: 90edbd24.

## Range
- ae240c9c (cleared in 385) is an ancestor of origin/fw/v2-m4 90edbd24. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+61 -10):
  - crates/safety/src/safe_state.rs;
  - crates/layout/tests/forbidden.rs;
  - docs/tx-lock-audit.md.
- Saved in .work/clean-room/r387/.
- **Full line** (rgate-test-90edbd24.log):
  - 325 "test result: ok", none with failures;
  - FULL-LINE-OK 2;
  - eleven ==RUN== and eleven CLIPPY-OK;
  - no FAILED;
  - ==COMMIT== 90edbd24;
  - "rgate: ended DONE code 0".
- **Flash:** A 224588 (+32) and B 224620 (+64). That is still more than 450 under ef9bbf45, and openg7250 accepts it.

## Scans
- Diff token scan: the pin names PB14, PF4, PF6, PC7, PH11, PA10 and PH10, all cleared HIS names.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: four, each replaced by a stricter one. The old head checks (B, A, H) become the head PB14, PF4, PF6, PC7, PH11, PA10, PH10, and the port order B, F, C, H, A with each T/R port before A.

## Content
- **SAFE_STATE's head** is now PB14, then the T/R lines (PF4, PF6, PC7, PH11), then PA10 and PH10. The rest is unchanged, and every pin still goes to its safe level. Only the order changes.
- **RESET_PLAN,** built from SAFE_STATE, now writes ports B, F, C, H, then A.
  - apply_at_reset runs it for the unexpected stop, the fault vectors and the boot stage.
  - PA10 is now in a later write than PF6, PC7 and PH11. PH11 is written with PH10 in port H's write, which is harmless, since chain B is not in the order rule.
  - PB14 stays first everywhere, which is HIS 85's one ordering rule.
- **Every run-time reassert** walks SAFE_STATE in order.
- **The tests.**
  - Host tests pin the table head and the reset plan's port order.
  - Host tests also check the H and A writes' bits: PH11 low and PH10 high in H's write, PA10 high in A's.
  - A layout test pins that apply_at_reset runs RESET_PLAN's steps in order, that reassert walks SAFE_STATE, and that stop.rs moves pins only through apply_at_reset.
  - Together with ae240c9c's test for every unkey entry, each run-time return to the safe state is covered.
- **Matches spec 11402423** (A3.6 after Table A3-6b) for the stop and the found-out reassert, and spec's checklist open item (b998af1f).
- **At the boot stage** the order is free under the corrected text. The new order holds PA10's enable a few writes longer than before, but PB14 is low first, so the drive and the bias are at VrefL and nothing can transmit. That is lawful and harmless.
- **The audit.** Section 13 gains a paragraph naming the tests (ae240c9c, 90edbd24). So the cd9a22ac row's gap is closed in the audit too. Spec can close its checklist items, citing 90edbd24 and ae240c9c, once emu's store-exact T-A3-81 rerun (check (d)) confirms the order on the emulator.
- **Clean-room.** Our own firmware's pin order. Cleared HIS names, no stock behaviour, no new hardware fact.

## Note
- **N1. The 20 µs margin check was not visible in the log.** openg7250 reports check-safe-margin passed (20 µs). That check bounds the stop's straight-line path, which now has a different port order. The full-line log and fw-m4's full-line report do not show the check's output, because it runs in build.sh, the image build, not in the test line. Please show its line from the next image set's build log, and I will read it there.
