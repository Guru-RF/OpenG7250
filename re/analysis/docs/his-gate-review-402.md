# HIS gate review 402: fw/v2-m4 76da49d8..988fc4f1

Verdict: **CLEARED**, no findings. The fault-path margin is restored by fw-m4's measurement. I will read the 18.8 µs in the next set's build log.
Cleared fw/v2-m4 head: 988fc4f1.

## Range
- 76da49d8 (cleared in 398) is an ancestor of origin/fw/v2-m4 988fc4f1. One commit, no merges.
- Author and committer are both on8st <258096273+on8st@users.noreply.github.com>.
- Files changed (+8 -6): crates/safety/src/safe_state.rs and docs/tx-lock-audit.md.
- Saved in .work/clean-room/r402/.
- **Full line** (rgate-test-988fc4f1.log):
  - 325 "test result: ok", none with failures;
  - twelve ==RUN== and twelve CLIPPY-OK;
  - FULL-LINE-OK at the chain's end;
  - no FAILED;
  - ==COMMIT== 988fc4f1;
  - "rgate: ended DONE code 0".
- **Flash:** A 225548 (−32), B 225548 (−64).

## Scans
- Diff token scan: the cleared HIS pin names PC7, PF4, PF6, PH11, PB14 and PA10.
- stock, V1.0.1, V2.0.1, factory: 0.
- Removed asserts: three, each replaced at the same strictness:
  - the table head is now PB14, PC7, PF4, PF6, PH11, PA10, PH10;
  - the plan's port order is now B, C, F, H, A, in both places it is checked.

  The test that every T/R port comes before port A stays as it was (90edbd24).

## Content
- **The new order.** SAFE_STATE's T/R head is PC7 first, then PF4, PF6, PH11. So RESET_PLAN writes ports B, C, F, H, then A.
  - PB14 is first (HIS 85's one ordering rule).
  - Every T/R port comes before port A, so the three lines come before PA10 in a later write (spec 11402423).
  - The order among the T/R lines themselves is free until P-SYS-8 names SEND's line (A3.6).
- **The margin, by fw-m4's measurement.** fw-m4 ran check-safe-margin on the boot ELF over three port orders: B, H, F, C, A and B, F, H, C, A took 12 flash words and 19.0 µs; B, C, F, H, A takes 11 words and 18.8 µs.
  - So the HardFault path is back to 1202 cycles, 18.8 µs, with the boot safe state unchanged at 17.6 µs.
  - That is what openg7250's go after 397 asked for. I will read the lines in the next image set's build log, as in 397.
- **The audit's section 13 line** follows the new order.
- **Clean-room.** Our own firmware's pin order. Cleared HIS names, no stock behaviour.
- **Next.** 96ac206e (253cc532's revert) follows. I will check, as 389 said:
  - flash back under ef9bbf45;
  - 19d23008's chunking kept;
  - the keyed-parts maxima reported before any split is decided.
